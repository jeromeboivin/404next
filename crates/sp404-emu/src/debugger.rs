//! The debugger window: registers, disassembly with breakpoints, memory, the recent trace, the
//! unknown-access log and the stop report, next to the (still inert) panel view.

use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Vec2};
use sp404_machine::card::Card;
use sp404_machine::{Machine, Options, Stop, Symbols, UnknownAccess, report};

/// Instructions per frame while running: about 10 ms of emulation.
const SLICE: u64 = 300_000;
/// Disassembly lines shown.
const LINES: usize = 48;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Trace,
    Unknown,
    Memory,
    Report,
}

pub struct Debugger {
    file: Vec<u8>,
    /// The card put in the slot at each power-on, as it was at the start.
    card: Option<Card>,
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
}

impl Debugger {
    pub fn new(
        file: Vec<u8>,
        name: String,
        symbols: Symbols,
        latch: bool,
        card: Option<Card>,
    ) -> Result<Debugger, String> {
        let machine = boot(&file, latch, card.clone())?;
        Ok(Debugger {
            file,
            card,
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
        })
    }

    fn reset(&mut self) {
        match boot(&self.file, self.latch, self.card.clone()) {
            Ok(m) => {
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

    fn run_slice(&mut self) {
        match self.machine.run(SLICE, &self.breakpoints) {
            Stop::Limit => {}
            stop => {
                self.running = false;
                if !matches!(stop, Stop::Breakpoint(_)) {
                    self.tab = Tab::Report;
                }
                self.stop = Some(stop);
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
                self.machine.bus.now as f64 * 1000.0 / sp404_machine::clock::CPU_HZ as f64,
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
        if self.running {
            self.stop = None;
            self.run_slice();
            ui.ctx().request_repaint();
        }

        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        egui::Panel::left("registers")
            .default_size(450.0)
            .show(ui, |ui| self.registers(ui));
        egui::Panel::right("panel")
            .default_size(380.0)
            .show(ui, panel_view);
        egui::Panel::bottom("tabs")
            .resizable(true)
            .default_size(300.0)
            .show(ui, |ui| self.bottom(ui));
        egui::CentralPanel::default().show(ui, |ui| self.disassembly(ui));
    }
}

fn boot(file: &[u8], latch: bool, card: Option<Card>) -> Result<Machine, String> {
    let options = Options {
        unknown: if latch {
            UnknownAccess::Latch
        } else {
            UnknownAccess::Stop
        },
        ..Options::default()
    };
    let mut m = Machine::direct_boot(file, &options).map_err(|e| e.to_string())?;
    if let Some(c) = card {
        m.bus.sdhi.insert(c);
    }
    Ok(m)
}

/// The SP-404SX/A front panel, drawn but not wired yet (milestone step E7): the 3-character
/// display, the three CTRL knobs, the function buttons and the 12 pads.
fn panel_view(ui: &mut egui::Ui) {
    ui.heading("Panel");
    ui.label("Not connected yet (E7).");
    let width = ui.available_width().min(360.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, width * 1.45), Sense::hover());
    let p = ui.painter_at(rect);
    let s = width / 360.0;
    let at = |x: f32, y: f32| rect.min + Vec2::new(x * s, y * s);
    let dim = Color32::from_gray(90);
    let text = Color32::from_gray(170);
    p.rect_filled(rect, 8.0 * s, Color32::from_gray(28));

    // Display
    let display = egui::Rect::from_min_size(at(20.0, 20.0), Vec2::new(120.0, 48.0) * s);
    p.rect_filled(display, 4.0 * s, Color32::from_rgb(25, 5, 5));
    p.text(
        display.center(),
        Align2::CENTER_CENTER,
        "- - -",
        FontId::monospace(26.0 * s),
        Color32::from_rgb(120, 30, 30),
    );

    // Knobs
    for (i, label) in ["CTRL 1", "CTRL 2", "CTRL 3"].iter().enumerate() {
        let c = at(185.0 + i as f32 * 60.0, 44.0);
        p.circle(
            c,
            20.0 * s,
            Color32::from_gray(50),
            Stroke::new(1.5 * s, dim),
        );
        p.line_segment(
            [c, c + Vec2::new(0.0, -16.0 * s)],
            Stroke::new(2.0 * s, text),
        );
        p.text(
            c + Vec2::new(0.0, 30.0 * s),
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(10.0 * s),
            text,
        );
    }

    // Function buttons: two rows.
    let rows: [&[&str]; 2] = [
        &["FILTER", "PITCH", "DELAY", "ISOLATOR", "VINYL", "BANK"],
        &["REC", "PATTERN", "HOLD", "SUB PAD", "DEL", "CANCEL"],
    ];
    for (r, row) in rows.iter().enumerate() {
        for (i, label) in row.iter().enumerate() {
            let b = egui::Rect::from_min_size(
                at(20.0 + i as f32 * 55.0, 100.0 + r as f32 * 42.0),
                Vec2::new(48.0, 26.0) * s,
            );
            p.rect_stroke(
                b,
                3.0 * s,
                Stroke::new(1.0 * s, dim),
                egui::StrokeKind::Inside,
            );
            p.text(
                b.center(),
                Align2::CENTER_CENTER,
                *label,
                FontId::proportional(9.0 * s),
                text,
            );
        }
    }

    // Pads: 3 rows of 4.
    for row in 0..3 {
        for col in 0..4 {
            let n = row * 4 + col + 1;
            let pad = egui::Rect::from_min_size(
                at(20.0 + col as f32 * 82.0, 200.0 + row as f32 * 98.0),
                Vec2::new(74.0, 88.0) * s,
            );
            p.rect_filled(pad, 6.0 * s, Color32::from_gray(55));
            p.text(
                pad.center(),
                Align2::CENTER_CENTER,
                n.to_string(),
                FontId::proportional(14.0 * s),
                text,
            );
        }
    }
}
