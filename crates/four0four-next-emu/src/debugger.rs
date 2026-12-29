//! The debugger window: registers, disassembly with breakpoints, memory, the recent trace, the
//! unknown-access log and the stop report, next to the live front panel ([`PanelView`]), MIDI
//! IN ([`MidiPort`], and a MIDI file replayed at each power-on) and the audio output
//! ([`AudioOut`], and a WAV file played into the line input at each power-on).
//!
//! While running, the machine is paced by the wall clock: each frame runs the machine time
//! that has passed since the last, as far as the host keeps up.

use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText, Sense};
use four0four_next_machine::card::Card;
use four0four_next_machine::clock::{CPU_HZ, ms};
use four0four_next_machine::midi::{self, Event};
use four0four_next_machine::{Machine, Options, Stop, Symbols, UnknownAccess, report, wav, wsp};

use crate::audio_out::AudioOut;
use crate::midi_port::{self, MidiPort};
use crate::panel_view::PanelView;
use crate::settings::Settings;

/// Instructions per run call while running (a breakpoint check costs nothing; this only bounds
/// how long one call takes).
const SLICE: u64 = 300_000;
/// Host time a frame may spend running the machine.
const FRAME_BUDGET: Duration = Duration::from_millis(25);
/// Machine time a frame may catch up at most, when the window was held up.
const MAX_CATCH_UP: u64 = CPU_HZ / 10;
/// Disassembly lines shown.
const LINES: usize = 48;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Trace,
    Unknown,
    Memory,
    Report,
}

/// What goes into the machine at each power-on.
pub struct Inputs {
    /// The card put in the slot, as it was at the start.
    pub card: Option<Card>,
    /// A MIDI file played into MIDI IN, from the given time in ms.
    pub midi_file: Option<(Vec<Event>, u64)>,
    /// Line input played into the WSP, from the given time in ms.
    pub line_in: Option<(Vec<[i16; 2]>, u64)>,
    /// Whether the effect that is on runs on the WSP core model ([`Wsp::set_effects`]).
    ///
    /// [`Wsp::set_effects`]: four0four_next_machine::wsp::Wsp::set_effects
    pub effects: bool,
}

pub struct Debugger {
    file: Vec<u8>,
    inputs: Inputs,
    name: String,
    symbols: Symbols,
    latch: bool,
    machine: Machine,
    running: bool,
    stop: Option<Stop>,
    breakpoints: Vec<u32>,
    goto: String,
    memory_input: String,
    memory_addr: u32,
    tab: Tab,
    message: String,
    panel: PanelView,
    midi_port: MidiPort,
    /// What the MIDI IN port received.
    midi_in: std::sync::mpsc::Receiver<Vec<u8>>,
    audio: AudioOut,
    capture: Option<Capture>,
    /// When the last frame ran, for the pacing.
    last_frame: Option<Instant>,
    /// Machine seconds per host second over the last frames.
    speed: f64,
}

/// `--audio-out`: everything played, written when the window closes.
pub struct Capture {
    pub path: String,
    pub frames: Vec<[i16; 2]>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        let bytes = wav::write_frames(wsp::RATE_1_07, &self.frames);
        match std::fs::write(&self.path, bytes) {
            Ok(()) => eprintln!(
                "{}: {:.2} s of audio",
                self.path,
                self.frames.len() as f64 / wsp::RATE_1_07 as f64
            ),
            Err(e) => eprintln!("{}: {e}", self.path),
        }
    }
}

impl Debugger {
    pub fn new(
        file: Vec<u8>,
        name: String,
        symbols: Symbols,
        latch: bool,
        inputs: Inputs,
        capture: Option<Capture>,
    ) -> Result<Debugger, String> {
        let machine = boot(&file, latch, &inputs)?;
        // What the play window's settings keep; what is changed here is not kept.
        let settings = Settings::load();
        let (midi_port, midi_in) = MidiPort::new(settings.midi_in);
        Ok(Debugger {
            file,
            inputs,
            name,
            symbols,
            latch,
            machine,
            running: false,
            stop: None,
            breakpoints: vec![],
            goto: String::new(),
            memory_input: "0C080000".into(),
            memory_addr: 0x0C08_0000,
            tab: Tab::Trace,
            message: String::new(),
            panel: PanelView::default(),
            midi_port,
            midi_in,
            audio: AudioOut::open(&settings.audio),
            capture,
            last_frame: None,
            speed: 0.0,
        })
    }

    fn reset(&mut self) {
        match boot(&self.file, self.latch, &self.inputs) {
            Ok(mut m) => {
                // The knobs stay where they were; buttons held with a right-click stay held, so
                // they are down at power-on.
                m.bus.adc.inputs = self.machine.bus.adc.inputs;
                self.panel.apply(&mut m);
                self.machine = m;
                self.stop = None;
                self.running = false;
                self.message = "reset (direct boot)".into();
            }
            Err(e) => self.message = e,
        }
    }

    fn step(&mut self) {
        self.stop = self.machine.step();
        if self.stop.is_some() {
            self.tab = Tab::Report;
        }
    }

    /// Runs the machine time that has passed since the last frame, as far as the host keeps up
    /// within [`FRAME_BUDGET`], then hands what the WSP played to the audio output.
    fn run_frame(&mut self) {
        let started = Instant::now();
        let wall = self
            .last_frame
            .map_or(Duration::from_millis(16), |t| started - t);
        self.last_frame = Some(started);
        let due = (wall.as_secs_f64() * CPU_HZ as f64) as u64;
        let from = self.machine.bus.now;
        let target = from + due.min(MAX_CATCH_UP);
        while self.machine.bus.now < target && started.elapsed() < FRAME_BUDGET {
            match self.machine.run(SLICE, &self.breakpoints) {
                Stop::Limit => {}
                stop => {
                    self.running = false;
                    self.last_frame = None;
                    if !matches!(stop, Stop::Breakpoint(_)) {
                        self.tab = Tab::Report;
                    }
                    self.stop = Some(stop);
                    break;
                }
            }
        }
        let ran = (self.machine.bus.now - from) as f64 / CPU_HZ as f64;
        if wall.as_secs_f64() > 0.0 {
            let now = ran / wall.as_secs_f64();
            self.speed = if self.speed == 0.0 {
                now
            } else {
                0.9 * self.speed + 0.1 * now
            };
        }
        self.take_audio();
    }

    /// Hands what the WSP played to the audio output and the capture.
    fn take_audio(&mut self) {
        let frames = self.machine.bus.wsp.take_output();
        self.audio.push(&frames, self.machine.bus.wsp.rate);
        if let Some(c) = &mut self.capture {
            c.frames.extend_from_slice(&frames);
        }
    }

    fn audio_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Audio out").strong());
            ui.checkbox(&mut self.audio.feed.muted, "mute");
        });
        ui.label(&self.audio.device.description);
        if let Some(e) = &self.audio.device.error {
            ui.colored_label(Color32::LIGHT_RED, e);
        }
        let w = &self.machine.bus.wsp;
        ui.label(format!(
            "WSP: {:.2} s at {} Hz, {} dropouts, {} line input frames ({} to come)",
            w.stats.frames as f64 / w.rate.max(1) as f64,
            w.rate,
            w.stats.underruns,
            w.stats.line_in,
            w.line_in_pending()
        ));
        if self.running {
            let speed = format!("speed {:.0}% of real time", 100.0 * self.speed);
            if self.speed < 0.97 {
                ui.colored_label(Color32::YELLOW, format!("{speed}: the sound has gaps"));
            } else {
                ui.label(speed);
            }
        }
    }

    fn address(&self, text: &str) -> Option<u32> {
        let t = text.trim();
        self.symbols
            .get(t)
            .or_else(|| u32::from_str_radix(t.trim_start_matches("0x"), 16).ok())
    }

    fn toggle_breakpoint(&mut self, addr: u32) {
        match self.breakpoints.iter().position(|b| *b == addr) {
            Some(i) => {
                self.breakpoints.remove(i);
            }
            None => self.breakpoints.push(addr),
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let run_label = if self.running { "⏸ Pause (F5)" } else { "▶ Run (F5)" };
            if ui.button(run_label).clicked() {
                self.running = !self.running;
            }
            ui.add_enabled_ui(!self.running, |ui| {
                if ui.button("Step (F10)").clicked() {
                    self.step();
                }
                if ui.button("Step 1000").clicked() {
                    self.stop = (0..1000).find_map(|_| self.machine.step());
                    if self.stop.is_some() {
                        self.tab = Tab::Report;
                    }
                }
            });
            if ui.button("⟲ Reset").clicked() {
                self.reset();
            }
            ui.separator();
            if ui
                .checkbox(&mut self.latch, "Latch unknown accesses")
                .on_hover_text("Log unknown accesses and carry on, instead of stopping at each (applies now and after reset)")
                .changed()
            {
                self.machine.bus.unknown =
                    if self.latch { UnknownAccess::Latch } else { UnknownAccess::Stop };
            }
            ui.separator();
            ui.label("Break at");
            let edit = ui.add(egui::TextEdit::singleline(&mut self.goto).desired_width(140.0).hint_text("address or symbol"));
            if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) || ui.button("Add").clicked() {
                match self.address(&self.goto.clone()) {
                    Some(a) if !self.breakpoints.contains(&a) => self.breakpoints.push(a),
                    Some(_) => {}
                    None => self.message = format!("{}: not an address or a known symbol", self.goto),
                }
            }
            for b in self.breakpoints.clone() {
                if ui.small_button(format!("{b:08X} ✕")).on_hover_text(self.symbols.describe(b)).clicked() {
                    self.toggle_breakpoint(b);
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new(&self.name).strong());
            ui.label(format!(
                "{} instructions   {:.3} ms   trace hash {:016x}",
                self.machine.cpu.instructions,
                self.machine.bus.now as f64 * 1000.0 / four0four_next_machine::clock::CPU_HZ as f64,
                self.machine.trace_hash()
            ));
            if let Some(stop) = &self.stop {
                ui.colored_label(Color32::LIGHT_RED, format!("stopped: {stop}"));
            } else if self.running {
                ui.colored_label(Color32::LIGHT_GREEN, "running");
            }
            if !self.message.is_empty() {
                ui.label(&self.message);
            }
        });
    }

    fn registers(&self, ui: &mut egui::Ui) {
        ui.heading("Registers");
        let regs = RichText::new(report::registers(&self.machine, &self.symbols)).monospace();
        ui.add(egui::Label::new(regs).wrap_mode(egui::TextWrapMode::Extend));
        let c = &self.machine.cpu;
        ui.label(
            RichText::new(format!(
                "T={} S={} Q={} M={} IMASK={}\nFPSCR {:08X}  FPUL {:08X}{}",
                c.sr & 1,
                c.sr >> 1 & 1,
                c.sr >> 8 & 1,
                c.sr >> 9 & 1,
                c.sr >> 4 & 15,
                c.fpscr,
                c.fpul,
                if c.sleeping { "\nsleeping" } else { "" }
            ))
            .monospace(),
        );
        ui.collapsing("FPU registers", |ui| {
            let fr: Vec<String> = (0..16)
                .map(|i| {
                    format!(
                        "fr{i:<2} {:08X} {:>12.5e}",
                        c.fr[i],
                        f32::from_bits(c.fr[i])
                    )
                })
                .collect();
            ui.label(RichText::new(fr.join("\n")).monospace());
        });
    }

    fn disassembly(&mut self, ui: &mut egui::Ui) {
        ui.heading("Disassembly");
        ui.label("Click a line to toggle a breakpoint.");
        let pc = self.machine.cpu.pc;
        // Start a little before the PC. Instructions are 2 or 4 bytes, so a start that is not an
        // instruction boundary can misread the first lines; the PC line is always right.
        let mut addr = pc.wrapping_sub(16) & !1;
        let mut shown_pc = false;
        let mut toggle = None;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for _ in 0..LINES {
                    // A 32-bit misreading that straddles the PC: resynchronise on it.
                    if addr == pc.wrapping_add(2) && addr.wrapping_sub(pc) < 4 && !shown_pc {
                        addr = pc;
                    }
                    shown_pc |= addr == pc;
                    let (text, len) = self.machine.disassemble(addr);
                    if let Some((name, 0)) = self.symbols.lookup(addr) {
                        ui.label(
                            RichText::new(format!("{name}:"))
                                .monospace()
                                .color(Color32::LIGHT_BLUE),
                        );
                    }
                    let bp = self.breakpoints.contains(&addr);
                    let marker = match (addr == pc, bp) {
                        (true, true) => "●▶",
                        (true, false) => " ▶",
                        (false, true) => "● ",
                        _ => "  ",
                    };
                    let mut line =
                        RichText::new(format!("{marker} {addr:08X}  {text}")).monospace();
                    if addr == pc {
                        line = line.background_color(Color32::from_rgb(60, 60, 20));
                    }
                    if bp {
                        line = line.color(Color32::LIGHT_RED);
                    }
                    if ui
                        .add(egui::Label::new(line).sense(Sense::click()))
                        .clicked()
                    {
                        toggle = Some(addr);
                    }
                    addr = addr.wrapping_add(len);
                }
            });
        if let Some(a) = toggle {
            self.toggle_breakpoint(a);
        }
    }

    fn bottom(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, Tab::Trace, "Trace");
            ui.selectable_value(
                &mut self.tab,
                Tab::Unknown,
                format!("Unknown accesses ({})", self.machine.bus.log.len()),
            );
            ui.selectable_value(&mut self.tab, Tab::Memory, "Memory");
            ui.selectable_value(&mut self.tab, Tab::Report, "Report");
        });
        ui.separator();
        egui::ScrollArea::both()
            .auto_shrink(false)
            .stick_to_bottom(self.tab == Tab::Trace)
            .show(ui, |ui| match self.tab {
                Tab::Trace => {
                    let mut text = String::new();
                    for r in self.machine.history() {
                        text.push_str(&report::history_line(&self.machine, &self.symbols, r));
                        text.push('\n');
                    }
                    ui.label(RichText::new(text).monospace());
                }
                Tab::Unknown => {
                    let log = report::access_log(&self.machine.bus.log, &self.symbols);
                    ui.label(
                        RichText::new(if log.is_empty() {
                            "none yet".into()
                        } else {
                            log
                        })
                        .monospace(),
                    );
                }
                Tab::Memory => self.memory(ui),
                Tab::Report => {
                    let text = match &self.stop {
                        Some(stop) => report::report(&self.machine, stop, &self.symbols),
                        None => "No stop yet.".into(),
                    };
                    ui.label(RichText::new(text).monospace());
                }
            });
    }

    fn memory(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Address");
            let edit =
                ui.add(egui::TextEdit::singleline(&mut self.memory_input).desired_width(140.0));
            if edit.changed()
                && let Some(a) = self.address(&self.memory_input)
            {
                self.memory_addr = a & !15;
            }
            if ui.small_button("−0x100").clicked() {
                self.memory_addr = self.memory_addr.wrapping_sub(0x100);
            }
            if ui.small_button("+0x100").clicked() {
                self.memory_addr = self.memory_addr.wrapping_add(0x100);
            }
            if ui.small_button("@r15").clicked() {
                self.memory_addr = self.machine.cpu.r[15] & !15;
            }
        });
        let mut text = String::new();
        for row in 0..32u32 {
            let base = self.memory_addr.wrapping_add(row * 16);
            let bytes: Vec<Option<u8>> = (0..16)
                .map(|i| {
                    self.machine
                        .bus
                        .peek(base.wrapping_add(i), 1)
                        .map(|b| b as u8)
                })
                .collect();
            let hex: Vec<String> = bytes
                .iter()
                .map(|b| b.map_or("--".into(), |b| format!("{b:02X}")))
                .collect();
            let ascii: String = bytes
                .iter()
                .map(|b| match b {
                    Some(c @ 0x20..=0x7E) => *c as char,
                    Some(_) => '.',
                    None => ' ',
                })
                .collect();
            text.push_str(&format!(
                "{base:08X}  {}  {}  {ascii}\n",
                hex[..8].join(" "),
                hex[8..].join(" ")
            ));
        }
        ui.label(RichText::new(text).monospace());
        ui.label("Peripheral registers are not shown: reading them can have side effects.");
    }
}

impl eframe::App for Debugger {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if ui.input(|i| i.key_pressed(egui::Key::F5)) {
            self.running = !self.running;
        }
        if !self.running && ui.input(|i| i.key_pressed(egui::Key::F10)) {
            self.step();
        }
        self.midi_port.watch();
        if self.running {
            self.stop = None;
            midi_port::feed(&self.midi_in, &mut self.machine);
            self.run_frame();
            ui.ctx().request_repaint();
        } else {
            self.last_frame = None;
            // Steps can make audio too; keep it out of the next run's way.
            self.take_audio();
        }

        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        egui::Panel::left("registers")
            .default_size(450.0)
            .show(ui, |ui| self.registers(ui));
        egui::Panel::right("panel")
            .default_size(380.0)
            .show(ui, |ui| {
                self.panel.ui(ui, &mut self.machine);
                ui.separator();
                self.midi_port.ui(ui);
                let s = &self.machine.bus.scif;
                ui.label(format!(
                    "SCIF0: {} bytes received, {} lost (receiver off), {} overruns, {} to come",
                    s.received,
                    s.dropped,
                    s.overruns,
                    s.pending()
                ));
                ui.separator();
                self.audio_ui(ui);
            });
        egui::Panel::bottom("tabs")
            .resizable(true)
            .default_size(300.0)
            .show(ui, |ui| self.bottom(ui));
        egui::CentralPanel::default().show(ui, |ui| self.disassembly(ui));
    }
}

/// Direct boot with what goes into the machine at each power-on.
pub fn boot(file: &[u8], latch: bool, inputs: &Inputs) -> Result<Machine, String> {
    let options = Options {
        unknown: if latch {
            UnknownAccess::Latch
        } else {
            UnknownAccess::Stop
        },
    };
    let mut m = Machine::direct_boot(file, &options).map_err(|e| e.to_string())?;
    m.bus.wsp.set_effects(inputs.effects);
    if let Some(c) = &inputs.card {
        m.bus.sdhi.insert(c.clone());
    }
    if let Some((events, at)) = &inputs.midi_file {
        midi::schedule(&mut m.bus, events, ms(*at));
    }
    if let Some((frames, at)) = &inputs.line_in {
        m.bus.wsp.line_in_at(ms(*at), frames.iter().copied());
    }
    Ok(m)
}
