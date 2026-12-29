//! The play window: the SP-404A as drawn in `assets/panel.svg`, running at once, with sound.
//!
//! - Click a pad or button to press it while the mouse button is down; right-click to keep it
//!   held until the next right-click (held buttons stay down through a power cycle, for the
//!   power-on combinations).
//! - Drag a knob up or down; double-click it to centre it. VOLUME sets the host output level.
//! - The back panel: POWER switches the unit off and on (the flash and the card keep their
//!   contents), LINE IN shows what is connected, MIDI IN, LINE OUT and PHONES open the settings.
//! - Settings (the button at the bottom, or Ctrl or ⌘ and a comma): the host's audio output and
//!   MIDI port ([`SettingsWindow`]).
//! - The front edge: the SD slot pulls the card out or puts it back. With the card out, WAV or
//!   AIFF files dropped on a pad go on the card as a computer would put them there: on that pad
//!   of the bank that was lit when the card came out, or the one chosen with the bank buttons
//!   since (twice for F to J), and several fill the pads from there on. Put the card back and
//!   switch off and on: 1.07 reads the card's pads when it starts.
//! - Keys: pads on Q W E R / A S D F / Z X C V, effects on 1–5, banks on 6–0.
//!
//! The machine runs on a thread of its own, paced by the wall clock, and hands its sound to the
//! audio output there: drawing the window takes no time from it, and a window the host stops
//! drawing doesn't stop the sound. Once per frame the window takes the machine for a moment, to
//! press and release what the pointer and the keys hold and to read the LEDs and the display.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Rgba, Sense, Shape, Stroke,
    StrokeKind, Vec2,
};
use four0four_next_machine::card::Card;
use four0four_next_machine::clock::{CPU_HZ, ms};
use four0four_next_machine::panel::{BUTTONS, Button, KNOBS};
use four0four_next_machine::{Machine, Options, Stop, midi};
use four0four_next_pads::{PADS_PER_BANK, PadId, Pads};

use crate::audio_out::AudioFeed;
use crate::debugger::{Capture, Inputs, boot};
use crate::midi_port;
use crate::panel_art::{Art, button_id};
use crate::settings::Settings;
use crate::settings_window::{Counters, SettingsWindow};

/// Instructions per run between two chances for the window to take the machine (a few ms of
/// host time).
const SLICE: u64 = 100_000;
/// How far the machine may fall behind the wall clock before the time it lost is given up, so
/// that after a hold-up it doesn't race to catch up.
const MAX_LAG: u64 = CPU_HZ / 10;
/// How long the window waits before drawing again when nothing happens: about 30 frames a second
/// come of it (egui draws at once for the pointer and the keys). Each frame takes some of the CPU
/// time the machine runs on, even on its own thread (a graphics chip on the CPU's die shares
/// its cache and power budget): at 75 frames a second the machine needs about 10 % more.
const FRAME_INTERVAL: Duration = Duration::from_millis(50);
/// How often the speed is measured.
const SPEED_EVERY: Duration = Duration::from_millis(250);

/// The machine and what goes with it, shared by the window and the thread that runs it.
struct Engine {
    /// `None` only while switching on.
    machine: Option<Machine>,
    powered: bool,
    /// Why the machine stopped, if it did.
    stopped: Option<String>,
    audio: AudioFeed,
    capture: Option<Capture>,
    /// Machine seconds per host second, measured by the runner.
    speed: f64,
    /// Set when the machine was switched off or replaced: the runner starts its pacing again.
    restart: bool,
}

struct Shared {
    engine: Mutex<Engine>,
    /// The window is waiting for the engine: the runner lets it go first.
    waiting: AtomicBool,
    /// The window is closing: the runner returns.
    quit: AtomicBool,
}

impl Shared {
    /// The engine, for the window: the runner lets go of it after its current slice.
    fn lock(&self) -> MutexGuard<'_, Engine> {
        self.waiting.store(true, Ordering::Release);
        let guard = self.engine.lock().unwrap_or_else(|e| e.into_inner());
        self.waiting.store(false, Ordering::Release);
        guard
    }
}

/// Runs the machine against the wall clock until the window closes, a slice at a time, handing
/// what the WSP played to the audio output and what MIDI IN received to the machine between
/// slices.
fn runner(shared: Arc<Shared>, midi_in: Receiver<Vec<u8>>) {
    // The wall clock and machine time the pacing counts from, and the speed's.
    let mut anchor: Option<(Instant, u64)> = None;
    let mut measure: Option<(Instant, u64)> = None;
    while !shared.quit.load(Ordering::Acquire) {
        while shared.waiting.load(Ordering::Acquire) {
            thread::yield_now();
        }
        let mut guard = shared.engine.lock().unwrap_or_else(|e| e.into_inner());
        let e = &mut *guard;
        if std::mem::take(&mut e.restart) {
            anchor = None;
            measure = None;
        }
        let running = e.powered && e.stopped.is_none();
        let Some(m) = e.machine.as_mut().filter(|_| running) else {
            anchor = None;
            measure = None;
            drop(guard);
            while midi_in.try_recv().is_ok() {} // nobody hears it
            thread::sleep(Duration::from_millis(10));
            continue;
        };
        let now = Instant::now();
        let (t0, c0) = *anchor.get_or_insert((now, m.bus.now));
        let target = c0 + (now.duration_since(t0).as_secs_f64() * CPU_HZ as f64) as u64;
        if m.bus.now >= target {
            drop(guard);
            thread::sleep(Duration::from_millis(1));
            continue;
        }
        if target - m.bus.now > MAX_LAG {
            // Half of it stays to be made up. The machine is late, so it must not wait here.
            anchor = Some((now, m.bus.now + MAX_LAG / 2));
        }
        let (w0, c0) = *measure.get_or_insert((now, m.bus.now));
        midi_port::feed(&midi_in, m);
        // Nothing here shows what ran, and the time goes to the sound.
        m.set_recording(false);
        match m.run(SLICE, &[]) {
            Stop::Limit => {}
            stop => e.stopped = Some(stop.to_string()),
        }
        let frames = m.bus.wsp.take_output();
        let reached = m.bus.now;
        e.audio.push(&frames, m.bus.wsp.rate);
        if let Some(c) = &mut e.capture {
            c.frames.extend_from_slice(&frames);
        }
        let wall = w0.elapsed();
        if wall >= SPEED_EVERY {
            e.speed = (reached - c0) as f64 / CPU_HZ as f64 / wall.as_secs_f64();
            measure = Some((Instant::now(), reached));
        }
    }
}

/// The bank buttons, A to E; each also selects one of F to J.
const BANK_BUTTONS: [&str; 5] = ["BANK A/F", "BANK B/G", "BANK C/H", "BANK D/I", "BANK E/J"];
/// A bank LED that was dark this recently is blinking, which is how 1.07 shows F to J.
const BLINK: u64 = ms(1000);

/// The bank that dropped files go to. With the card out 1.07 turns the bank LEDs off, so it is
/// remembered from them while the card is in, and follows the bank buttons after that.
#[derive(Default)]
struct BankChoice {
    /// 0 for A or F, to 4 for E or J.
    button: usize,
    /// F to J.
    second: bool,
    /// When the LED of `button` was last dark.
    dark_at: Option<u64>,
    /// The bank buttons held at the last frame.
    held: [bool; 5],
}

impl BankChoice {
    fn letter(&self) -> char {
        let first = if self.second { b'F' } else { b'A' };
        char::from(first + self.button as u8)
    }

    /// Follows the bank LEDs, of which `lit` is on at `now` (in machine cycles).
    fn lit(&mut self, lit: Option<usize>, now: u64) {
        match lit {
            Some(i) => {
                if i != self.button {
                    self.button = i;
                    self.dark_at = None;
                }
                self.second = self.dark_at.is_some_and(|t| now.saturating_sub(t) < BLINK);
            }
            None => self.dark_at = Some(now),
        }
    }

    /// Takes the bank buttons held now, the LEDs being dark: a press selects the button's bank
    /// among A to E, and a second one among F to J, as on the unit.
    fn pressed(&mut self, held: [bool; 5]) {
        for (i, (&down, was)) in held.iter().zip(self.held).enumerate() {
            if down && !was {
                self.second = i == self.button && !self.second;
                self.button = i;
            }
        }
        self.held = held;
    }
}

/// What the window shows of the machine, read once per frame.
#[derive(Default)]
struct View {
    powered: bool,
    stopped: Option<String>,
    speed: f64,
    card_in: bool,
    /// Each control's LED level and whether it is held, in the order of the controls.
    lights: Vec<(f32, bool)>,
    segments: [u8; 3],
    /// The red and blue duties of the illumination around the display.
    illumination: [u8; 2],
    /// CTRL 1–3, by index in [`KNOBS`], 0 to 1.
    knobs: Vec<f32>,
    /// The popups' counters.
    midi: String,
    line_in: String,
    dropouts: String,
}

/// Something on the drawing that does something.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Control {
    Button(&'static Button),
    /// CTRL 1–3, by index in [`KNOBS`].
    Ctrl(usize),
    Volume,
    MicLevel,
    Power,
    CardSlot,
    MidiIn,
    LineIn,
    LineOut,
    Phones,
}

impl Control {
    fn id(self) -> String {
        match self {
            Control::Button(b) => button_id(b.name),
            Control::Ctrl(k) => format!("knob-ctrl-{}", k + 1),
            Control::Volume => "knob-volume".into(),
            Control::MicLevel => "knob-mic-level".into(),
            Control::Power => "switch-power".into(),
            Control::CardSlot => "slot-sd".into(),
            Control::MidiIn => "jack-midi-in".into(),
            Control::LineIn => "jack-line-in".into(),
            Control::LineOut => "jack-line-out".into(),
            Control::Phones => "jack-phones".into(),
        }
    }

    fn is_knob(self) -> bool {
        matches!(self, Control::Ctrl(_) | Control::Volume | Control::MicLevel)
    }

    /// What the pointer shows over it.
    fn hint(self) -> String {
        match self {
            Control::Button(b) => {
                let name = match b.name {
                    "FUNC" => "SHIFT",
                    "FX 1" => "FILTER+DRIVE",
                    "FX 2" => "VOICE TRANS",
                    "FX 3" => "DELAY",
                    "FX 4" => "ISOLATOR",
                    "FX 5" => "DJFX LOOPER",
                    "PATTERN SELECT" => "SELECT",
                    "QUANTIZE" => "QTZ",
                    n => n,
                };
                match b.key {
                    Some(k) => format!("{name}  (key {})", k.to_ascii_uppercase()),
                    None => name.to_string(),
                }
            }
            Control::Ctrl(k) => format!("{}: drag up or down, double-click to centre", KNOBS[k].0),
            Control::Volume => "VOLUME: the host output level".into(),
            Control::MicLevel => "MIC LEVEL: no microphone is emulated".into(),
            Control::Power => "POWER: switch off or on".into(),
            Control::CardSlot => "SD card: pull it out or put it back".into(),
            Control::MidiIn => "MIDI IN: the host MIDI port that plays into it".into(),
            Control::LineIn => "LINE IN: what plays into the input".into(),
            Control::LineOut | Control::Phones => "Output: the host audio device".into(),
        }
    }
}

pub struct Player {
    file: Vec<u8>,
    inputs: Inputs,
    line_in_name: Option<String>,
    shared: Arc<Shared>,
    runner: Option<JoinHandle<()>>,
    view: View,
    /// What the window changed since the last frame, for the machine: knob positions, and
    /// clicks on POWER and on the card slot.
    knob_moves: Vec<(usize, u16)>,
    power_clicked: bool,
    card_clicked: bool,
    /// The card while it is out of the slot.
    removed: Option<Card>,
    /// The bank that dropped files go to.
    bank: BankChoice,
    card_out: Option<String>,
    art: Art,
    controls: Vec<(Control, Rect)>,
    /// Held by right-click, by name.
    sticky: Vec<&'static str>,
    /// Held by the mouse or the keyboard now.
    pressed: Vec<&'static str>,
    dragging: Option<Control>,
    mic_level: f32,
    /// Whether what LINE IN plays is shown.
    line_in_shown: bool,
    settings: SettingsWindow,
    /// What the status line shows, so it changes calmly: the speed, refreshed twice a second, and whether the
    /// sound has gaps, on below 95 % and off again only above 98 %.
    shown_speed: f64,
    shown_at: Option<Instant>,
    slow: bool,
    /// What the last drop of files did, shown for a while.
    note: Option<(String, Instant)>,
}

impl Player {
    pub fn new(
        file: Vec<u8>,
        inputs: Inputs,
        line_in_name: Option<String>,
        card_out: Option<String>,
        capture: Option<Capture>,
    ) -> Result<Player, String> {
        let mut art = Art::load_dark()?;
        let mut controls = Vec::new();
        let all = BUTTONS
            .iter()
            .map(Control::Button)
            .chain((0..KNOBS.len()).map(Control::Ctrl))
            .chain([
                Control::Volume,
                Control::MicLevel,
                Control::Power,
                Control::CardSlot,
                Control::MidiIn,
                Control::LineIn,
                Control::LineOut,
                Control::Phones,
            ]);
        for c in all {
            let r = art
                .rect(&c.id())
                .ok_or_else(|| format!("panel drawing: no element with id {}", c.id()))?;
            controls.push((c, r));
        }
        let machine = boot(&file, false, &inputs)?;
        let (settings, feed, midi_in) = SettingsWindow::new(Settings::load());
        let shared = Arc::new(Shared {
            engine: Mutex::new(Engine {
                machine: Some(machine),
                powered: true,
                stopped: None,
                audio: feed,
                capture,
                speed: 0.0,
                restart: false,
            }),
            waiting: AtomicBool::new(false),
            quit: AtomicBool::new(false),
        });
        let runner = {
            let shared = shared.clone();
            thread::Builder::new()
                .name("machine".into())
                .spawn(move || runner(shared, midi_in))
                .map_err(|e| format!("starting the machine's thread: {e}"))?
        };
        Ok(Player {
            file,
            inputs,
            line_in_name,
            shared,
            runner: Some(runner),
            view: View::default(),
            knob_moves: vec![],
            power_clicked: false,
            card_clicked: false,
            note: None,
            removed: None,
            bank: BankChoice::default(),
            card_out,
            art,
            controls,
            sticky: vec![],
            pressed: vec![],
            dragging: None,
            mic_level: 0.5,
            line_in_shown: false,
            settings,
            shown_speed: 0.0,
            shown_at: None,
            slow: false,
        })
    }

    /// Hands the window's input to the machine and reads what the window shows, under one lock.
    fn sync(&mut self) {
        let want: Vec<(&'static Button, bool)> = BUTTONS
            .iter()
            .map(|b| {
                (
                    b,
                    self.sticky.contains(&b.name) || self.pressed.contains(&b.name),
                )
            })
            .collect();
        let shared = self.shared.clone();
        let mut guard = shared.lock();
        let e = &mut *guard;
        if std::mem::take(&mut self.power_clicked) {
            self.switch_power(e);
        }
        if std::mem::take(&mut self.card_clicked) {
            self.toggle_card(e);
        }
        if self.runner.as_ref().is_some_and(|t| t.is_finished()) {
            e.stopped
                .get_or_insert_with(|| "the machine's thread ended".into());
        }
        e.audio.volume = self.settings.settings.volume;
        e.audio.muted = self.settings.settings.muted;
        let powered = e.powered;
        let m = e.machine.as_mut().expect("a machine");
        for (k, v) in self.knob_moves.drain(..) {
            m.bus.knob(k, v);
        }
        if powered {
            for &(b, down) in &want {
                if down != m.bus.ports.panel.is_held(b) {
                    m.bus.button(b, down);
                }
            }
        }

        // What the firmware drives: each button's LED and whether it is down, and the display.
        let now = m.bus.now;
        let panel = &mut m.bus.ports.panel;
        let v = &mut self.view;
        v.lights = self
            .controls
            .iter()
            .map(|(c, _)| match c {
                Control::Button(b) => (
                    match b.light {
                        Some(l) if powered => panel.light(now, l).clamp(0.0, 1.0),
                        _ => 0.0,
                    },
                    panel.is_held(b),
                ),
                _ => (0.0, false),
            })
            .collect();
        v.segments = if powered { panel.segments(now) } else { [0; 3] };
        v.illumination = if powered {
            m.bus.iic3.illumination.levels()
        } else {
            [0; 2]
        };
        v.knobs = KNOBS
            .iter()
            .map(|(_, i)| m.bus.adc.inputs[*i] as f32 / 1023.0)
            .collect();
        v.card_in = m.bus.sdhi.card.is_some();
        let s = &m.bus.scif;
        v.midi = format!(
            "{} bytes received, {} lost (receiver off), {} overruns",
            s.received, s.dropped, s.overruns
        );
        v.line_in = format!(
            "{} frames played in, {} to come",
            m.bus.wsp.stats.line_in,
            m.bus.wsp.line_in_pending()
        );
        v.dropouts = format!("{} dropouts", m.bus.wsp.stats.underruns);
        v.powered = powered;
        v.stopped = e.stopped.clone();
        v.speed = e.speed;

        // With the card in, the bank is the one the firmware's LED shows; with it out the LEDs
        // are dark, and the bank buttons choose it here.
        let buttons = |i: usize| want.iter().find(|(b, _)| b.name == BANK_BUTTONS[i]);
        let held = std::array::from_fn(|i| buttons(i).is_some_and(|(_, down)| *down));
        let lit = (0..BANK_BUTTONS.len()).find(|&i| {
            self.controls
                .iter()
                .zip(&v.lights)
                .any(|((c, _), &(level, _))| {
                    matches!(c, Control::Button(b) if b.name == BANK_BUTTONS[i]) && level > 0.5
                })
        });
        if self.removed.is_some() {
            self.bank.pressed(held);
        } else if powered {
            self.bank.lit(lit, now);
            self.bank.held = held;
        }
    }

    fn switch_power(&mut self, e: &mut Engine) {
        e.restart = true;
        if e.powered {
            e.powered = false;
            return;
        }
        let old = e.machine.take().expect("a machine");
        let knobs = old.bus.adc.inputs;
        match old.power_cycle(&Options::default()) {
            Ok(mut m) => {
                m.bus.adc.inputs = knobs;
                if let Some((events, at)) = &self.inputs.midi_file {
                    midi::schedule(&mut m.bus, events, ms(*at));
                }
                if let Some((frames, at)) = &self.inputs.line_in {
                    m.bus.wsp.line_in_at(ms(*at), frames.iter().copied());
                }
                e.machine = Some(m);
                e.powered = true;
                e.stopped = None;
            }
            Err(err) => {
                // The flash holds no application to start: start the file again, as at launch.
                e.stopped = Some(format!("{err}; started from the update file again"));
                e.machine = Some(boot(&self.file, false, &self.inputs).expect("it booted before"));
                e.powered = true;
            }
        }
    }

    fn toggle_card(&mut self, e: &mut Engine) {
        let m = e.machine.as_mut().expect("a machine");
        match self.removed.take() {
            Some(card) => m.bus.sdhi.insert(card),
            None => self.removed = m.bus.sdhi.remove(),
        }
    }

    /// Updates what the status line shows of the speed: twice a second, so it reads calmly.
    fn update_status(&mut self) {
        if self
            .shown_at
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(500))
        {
            self.shown_at = Some(Instant::now());
            self.shown_speed = self.view.speed;
            self.slow = if self.slow {
                self.view.speed < 0.98
            } else {
                self.view.speed < 0.95
            };
        }
    }

    /// Puts files dropped on the window on the pads of the card that is out of the slot: from
    /// the pad under the pointer (pad 1 if none is), in the chosen bank.
    fn drop_files(&mut self, files: Vec<egui::DroppedFile>, at: Option<Control>) {
        let note = |text: String| Some((text, Instant::now()));
        let bank = self.bank.letter();
        let Some(card) = self.removed.as_mut() else {
            self.note = note("pull the card out (the SD slot) to put samples on it".into());
            return;
        };
        let first: u8 = match at {
            Some(Control::Button(b)) => b.name.parse().ok().filter(|n| (1..=12).contains(n)),
            _ => None,
        }
        .unwrap_or(1);
        let mut pads = match Pads::open(card) {
            Ok(p) => p,
            Err(e) => {
                self.note = note(format!("card: {e}"));
                return;
            }
        };
        let mut done = Vec::new();
        let mut number = first;
        for f in files {
            if usize::from(number) > PADS_PER_BANK {
                self.note = note(format!("{}; no pad left in bank {bank}", done.join(", ")));
                return;
            }
            let name = f
                .path
                .as_ref()
                .and_then(|p| p.file_name())
                .map_or(f.name.clone(), |n| n.to_string_lossy().into_owned());
            let bytes = match (&f.bytes, &f.path) {
                (Some(b), _) => Ok(b.to_vec()),
                (None, Some(path)) => std::fs::read(path).map_err(|e| e.to_string()),
                (None, None) => Err("no contents".into()),
            };
            let id = PadId::new(bank, number).expect("a pad of the bank");
            let result =
                bytes.and_then(|b| pads.import_file_bytes(id, &b).map_err(|e| e.to_string()));
            match result {
                Ok(()) => done.push(format!("{name} on {id}")),
                Err(e) => {
                    done.push(format!("{name}: {e}"));
                    continue;
                }
            }
            number += 1;
        }
        self.note = note(format!(
            "{}; put the card back and switch off and on to play",
            done.join(", ")
        ));
    }

    fn under(&self, p: Pos2) -> Option<Control> {
        self.controls
            .iter()
            .find(|(_, r)| r.contains(p))
            .map(|(c, _)| *c)
    }

    fn knob_value(&self, c: Control) -> f32 {
        match c {
            Control::Ctrl(k) => self.view.knobs.get(k).copied().unwrap_or(0.5),
            Control::Volume => self.settings.settings.volume,
            Control::MicLevel => self.mic_level,
            _ => 0.0,
        }
    }

    fn set_knob(&mut self, c: Control, v: f32) {
        let v = v.clamp(0.0, 1.0);
        match c {
            Control::Ctrl(k) => {
                if let Some(shown) = self.view.knobs.get_mut(k) {
                    *shown = v;
                }
                self.knob_moves.push((k, (v * 1023.0).round() as u16));
            }
            Control::Volume => self.settings.settings.volume = v,
            Control::MicLevel => self.mic_level = v,
            _ => {}
        }
    }

    fn panel(&mut self, ui: &mut egui::Ui) {
        // The drawing, as large as fits, centred.
        let avail = ui.available_rect_before_wrap();
        let scale = (avail.width() / self.art.size.x).min(avail.height() / self.art.size.y);
        let size = self.art.size * scale;
        let rect = Rect::from_center_size(avail.center(), size);
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let to_screen = |p: Pos2| rect.min + p.to_vec2() * scale;
        let screen_rect = |r: Rect| Rect::from_min_max(to_screen(r.min), to_screen(r.max));
        let to_art = |p: Pos2| ((p - rect.min) / scale).to_pos2();

        // Input.
        self.pressed.clear();
        let pointer = response
            .interact_pointer_pos()
            .or(response.hover_pos())
            .map(to_art);
        let target = pointer.and_then(|p| self.under(p));
        let primary_down = ui.input(|i| i.pointer.primary_down());
        if response.drag_started_by(egui::PointerButton::Primary) {
            self.dragging = target.filter(|c| c.is_knob());
        }
        if !primary_down {
            self.dragging = None;
        }
        if let Some(knob) = self.dragging {
            let dy = response.drag_delta().y / scale;
            let v = self.knob_value(knob) - dy / 250.0;
            self.set_knob(knob, v);
        } else if primary_down
            && response.is_pointer_button_down_on()
            && let Some(Control::Button(b)) = target
        {
            self.pressed.push(b.name);
        }
        if response.double_clicked()
            && let Some(c) = target.filter(|c| c.is_knob())
        {
            self.set_knob(c, 0.5);
        }
        let dropped = ui.input(|i| i.raw.dropped_files.clone());
        if !dropped.is_empty() {
            let at = ui
                .input(|i| i.pointer.latest_pos())
                .map(to_art)
                .and_then(|p| self.under(p));
            self.drop_files(dropped, at);
        }
        if response.clicked() {
            match target {
                Some(Control::Power) => self.power_clicked = true,
                Some(Control::CardSlot) => self.card_clicked = true,
                Some(Control::LineIn) => self.line_in_shown = true,
                Some(Control::MidiIn | Control::LineOut | Control::Phones) => {
                    self.settings.open = true;
                }
                _ => {}
            }
        }
        if response.secondary_clicked()
            && let Some(Control::Button(b)) = target
        {
            match self.sticky.iter().position(|n| *n == b.name) {
                Some(i) => {
                    self.sticky.remove(i);
                }
                None => self.sticky.push(b.name),
            }
        }
        if !ui.ctx().egui_wants_keyboard_input() {
            ui.input(|i| {
                for b in BUTTONS.iter() {
                    if let Some(key) = b.key.and_then(|c| egui::Key::from_name(&c.to_string()))
                        && i.key_down(key)
                    {
                        self.pressed.push(b.name);
                    }
                }
            });
        }
        self.sync();
        if let Some(c) = target.filter(|_| self.dragging.is_none()) {
            response.on_hover_text_at_pointer(c.hint());
        }

        // Drawing: the plain render, then each LED's share of the lit one.
        let ppp = ui.ctx().pixels_per_point();
        let pixels = [
            (size.x * ppp).round() as usize,
            (size.y * ppp).round() as usize,
        ];
        let (normal, lit) = self.art.textures(ui.ctx(), pixels);
        let p = ui.painter_at(rect);
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        p.image(normal, rect, whole, Color32::WHITE);
        let uv = |r: Rect| {
            Rect::from_min_max(
                (r.min.to_vec2() / self.art.size).to_pos2(),
                (r.max.to_vec2() / self.art.size).to_pos2(),
            )
        };
        let corner = CornerRadius::same((6.0 * scale).round() as u8);
        for ((c, r), &(level, held)) in self.controls.iter().zip(&self.view.lights) {
            let Control::Button(b) = c else { continue };
            let r = r.expand(1.0);
            if level > 0.02 {
                let a = (level * 255.0) as u8;
                p.image(lit, screen_rect(r), uv(r), Color32::from_white_alpha(a));
            }
            if held || self.pressed.contains(&b.name) {
                p.rect_filled(screen_rect(r), corner, Color32::from_black_alpha(70));
            }
            if self.sticky.contains(&b.name) {
                p.rect_stroke(
                    screen_rect(r),
                    corner,
                    Stroke::new(2.0, Color32::from_rgb(110, 190, 255)),
                    StrokeKind::Outside,
                );
            }
        }

        // The illumination around the display.
        if let Some(colour) = glow(self.view.illumination)
            && let (Some(disc), Some(display)) =
                (self.art.rect("illumination"), self.art.rect("display"))
        {
            let (disc, display) = (screen_rect(disc), screen_rect(display));
            p.add(halo(disc.center(), disc.width() / 2.0, display, colour));
        }

        // The display.
        for (i, bits) in self.view.segments.iter().enumerate() {
            if let Some(r) = self.art.rect(&format!("digit-{i}")) {
                draw_digit(&p, screen_rect(r), *bits);
            }
        }

        // Knob pointers.
        for (c, r) in &self.controls {
            if !c.is_knob() || *c == Control::MicLevel {
                continue;
            }
            let v = self.knob_value(*c);
            let centre = to_screen(r.center());
            let cap = r.width() / 4.0 * scale;
            let angle = (-150.0 + 300.0 * v).to_radians();
            let dir = Vec2::new(angle.sin(), -angle.cos());
            p.line_segment(
                [centre + dir * cap * 0.3, centre + dir * cap * 0.95],
                Stroke::new((3.0 * scale).max(1.5), Color32::from_gray(30)),
            );
        }

        // The power lever and the card.
        if let Some(r) = self.art.rect("switch-power") {
            let r = screen_rect(r).shrink(3.0 * scale);
            let lever = if self.view.powered {
                Rect::from_min_max(r.min, Pos2::new(r.center().x, r.max.y))
            } else {
                Rect::from_min_max(Pos2::new(r.center().x, r.min.y), r.max)
            };
            p.rect_filled(lever, 2.0 * scale, Color32::from_gray(200));
        }
        if self.view.card_in
            && let Some(r) = self.art.rect("slot-sd")
        {
            let r = screen_rect(r);
            let card =
                Rect::from_center_size(r.center(), Vec2::new(r.width() * 0.8, r.height() * 0.3));
            p.rect_filled(card, 2.0 * scale, Color32::from_rgb(40, 70, 160));
            p.text(
                card.center(),
                Align2::CENTER_CENTER,
                "SD",
                FontId::proportional((12.0 * scale).max(7.0)),
                Color32::WHITE,
            );
        }
        if let Some(why) = &self.view.stopped {
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                format!("stopped: {why}"),
                FontId::proportional(14.0),
                Color32::LIGHT_RED,
            );
        }
    }

    fn windows(&mut self, ctx: &egui::Context) {
        let counters = Counters {
            midi: &self.view.midi,
            dropouts: &self.view.dropouts,
        };
        if let Some(feed) = self.settings.show(ctx, counters) {
            self.shared.lock().audio = feed;
        }
        let mut open = self.line_in_shown;
        egui::Window::new("LINE IN")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_TOP, [0.0, 60.0])
            .show(ctx, |ui| {
                match &self.line_in_name {
                    Some(n) => ui.label(format!(
                        "{n}: plays into the input at each power-on (--line-in)"
                    )),
                    None => ui.label("Nothing: start with --line-in <file.wav> to sample a file."),
                };
                ui.label(&self.view.line_in);
            });
        self.line_in_shown = open;
    }

    fn status(&mut self, ui: &mut egui::Ui) {
        // One line that doesn't wrap, so the panel above keeps its size whatever the text says.
        ui.horizontal(|ui| {
            if ui
                .small_button(egui::RichText::new("⚙ Settings").small())
                .on_hover_text("audio output and MIDI input")
                .clicked()
            {
                self.settings.open = !self.settings.open;
            }
            let small = |t: String| egui::RichText::new(t).small();
            if !self.view.powered {
                ui.label(small("power off".into()));
            } else if self.slow {
                ui.colored_label(
                    Color32::YELLOW,
                    small(format!(
                        "speed {:.0}%: the sound has gaps",
                        100.0 * self.shown_speed
                    )),
                );
            } else {
                ui.label(small(format!("speed {:.0}%", 100.0 * self.shown_speed)));
            }
            ui.label(small(format!(
                "card {}",
                if self.view.card_in {
                    "in".to_string()
                } else {
                    format!(
                        "out: drop WAV/AIFF files on a pad of bank {}",
                        self.bank.letter()
                    )
                }
            )));
            if let Some((text, at)) = &self.note
                && at.elapsed() < Duration::from_secs(8)
            {
                ui.colored_label(Color32::LIGHT_BLUE, small(text.clone()));
            }
            ui.label(small(format!(
                "MIDI {} messages",
                self.settings.midi.count()
            )));
            if !self.sticky.is_empty() {
                ui.label(small(format!("held: {}", self.sticky.join(", "))));
            }
            ui.label(small(
                "right-click holds a button · keys: pads Q–V, effects 1–5, banks 6–0".into(),
            ));
        });
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.update_status();
        let comma = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Comma);
        if ui.input_mut(|i| i.consume_shortcut(&comma)) {
            self.settings.open = !self.settings.open;
        }
        ui.ctx().request_repaint_after(FRAME_INTERVAL);
        egui::Panel::bottom("status").show(ui, |ui| self.status(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::from_gray(12)))
            .show(ui, |ui| self.panel(ui));
        self.windows(ui.ctx());
    }
}

impl eframe::App for Player {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        Player::ui(self, ui, frame);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.quit.store(true, Ordering::Release);
        if let Some(t) = self.runner.take() {
            drop(t.join());
        }
        let Some(path) = &self.card_out else { return };
        let engine = self.shared.lock();
        let card = engine
            .machine
            .as_ref()
            .and_then(|m| m.bus.sdhi.card.as_ref().map(|c| &c.contents))
            .or(self.removed.as_ref());
        let Some(card) = card else { return };
        let result = std::fs::File::create(path).and_then(|f| card.write_image_file(f));
        match result {
            Ok(()) => eprintln!("{path}: card written"),
            Err(e) => eprintln!("{path}: {e}"),
        }
    }
}

/// The light the illumination adds at its brightest, from the red and blue duties; `None` when
/// both are off. The duties are shares of light, mixed before the screen's gamma. The red LEDs
/// look orange-red on the unit.
fn glow([red, blue]: [u8; 2]) -> Option<Rgba> {
    if red == 0 && blue == 0 {
        return None;
    }
    let (red, blue) = (f32::from(red) / 255.0, f32::from(blue) / 255.0);
    Some(
        Rgba::from(Color32::from_rgb(255, 70, 20)) * red
            + Rgba::from(Color32::from_rgb(50, 90, 255)) * blue,
    )
}

/// `colour` as light added over a disc of `radius` around `centre`, outside the `display`,
/// fading towards the rim.
fn halo(centre: Pos2, radius: f32, display: Rect, colour: Rgba) -> Shape {
    const STEPS: u32 = 96;
    // How much of the light there is at each share of the way from the display to the rim.
    const RINGS: [(f32, f32); 4] = [(0.0, 0.9), (0.4, 0.75), (0.75, 0.4), (1.0, 0.08)];
    let mut mesh = Mesh::default();
    for step in 0..STEPS {
        let angle = step as f32 / STEPS as f32 * std::f32::consts::TAU;
        let dir = Vec2::new(angle.cos(), angle.sin());
        let half = display.size() / 2.0;
        let edge = (half.x / dir.x.abs().max(1e-6)).min(half.y / dir.y.abs().max(1e-6));
        for (at, share) in RINGS {
            let [r, g, b, _] = Color32::from(colour * share).to_array();
            let distance = edge + (radius - edge) * at;
            mesh.colored_vertex(centre + dir * distance, Color32::from_rgb_additive(r, g, b));
        }
    }
    let rings = RINGS.len() as u32;
    for step in 0..STEPS {
        let (here, next) = (step * rings, (step + 1) % STEPS * rings);
        for i in 0..rings - 1 {
            mesh.add_triangle(here + i, here + i + 1, next + i);
            mesh.add_triangle(next + i, here + i + 1, next + i + 1);
        }
    }
    Shape::mesh(mesh)
}

/// Draws a 7-segment digit (segments a–g on bits 0–6, the dot on bit 7) in `r`, slanted.
fn draw_digit(p: &egui::Painter, r: Rect, bits: u8) {
    let (w, h) = (r.width() * 0.78, r.height());
    let t = w * 0.2;
    let slant = 0.1;
    let at = |x: f32, y: f32| Pos2::new(r.min.x + x + (h - y) * slant * 0.5, r.min.y + y);
    let horizontal = |y: f32| {
        vec![
            at(t * 0.6, y),
            at(t * 1.1, y - t / 2.0),
            at(w - t * 1.1, y - t / 2.0),
            at(w - t * 0.6, y),
            at(w - t * 1.1, y + t / 2.0),
            at(t * 1.1, y + t / 2.0),
        ]
    };
    let vertical = |x: f32, y0: f32, y1: f32| {
        vec![
            at(x, y0 + t * 0.6),
            at(x + t / 2.0, y0 + t * 1.1),
            at(x + t / 2.0, y1 - t * 1.1),
            at(x, y1 - t * 0.6),
            at(x - t / 2.0, y1 - t * 1.1),
            at(x - t / 2.0, y0 + t * 1.1),
        ]
    };
    let (top, mid, bottom) = (t / 2.0, h / 2.0, h - t / 2.0);
    let (left, right) = (t / 2.0, w - t / 2.0);
    let segments = [
        horizontal(top),
        vertical(right, top, mid),
        vertical(right, mid, bottom),
        horizontal(bottom),
        vertical(left, mid, bottom),
        vertical(left, top, mid),
        horizontal(mid),
    ];
    for (i, points) in segments.into_iter().enumerate() {
        let on = bits >> i & 1 != 0;
        let colour = if on {
            Color32::from_rgb(255, 38, 24)
        } else {
            Color32::from_rgb(52, 10, 8)
        };
        p.add(Shape::convex_polygon(points, colour, Stroke::NONE));
    }
    let on = bits >> 7 & 1 != 0;
    p.circle_filled(
        at(w + t * 0.5, bottom),
        t * 0.55,
        if on {
            Color32::from_rgb(255, 38, 24)
        } else {
            Color32::from_rgb(52, 10, 8)
        },
    );
}

/// The file name of `--line-in`, for the LINE IN popup.
pub fn line_in_name(path: Option<&str>) -> Option<String> {
    path.map(|p| {
        std::path::Path::new(p)
            .file_name()
            .map_or(p.to_string(), |n| n.to_string_lossy().into_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(bank: &mut BankChoice, i: usize) {
        bank.pressed(std::array::from_fn(|k| k == i));
        bank.pressed([false; 5]);
    }

    #[test]
    fn a_steady_led_is_a_to_e_and_stays_when_the_leds_go_dark() {
        let mut bank = BankChoice::default();
        bank.lit(Some(2), 0);
        assert_eq!(bank.letter(), 'C');
        bank.lit(None, ms(10));
        assert_eq!(bank.letter(), 'C');
    }

    #[test]
    fn a_blinking_led_is_f_to_j() {
        let mut bank = BankChoice::default();
        bank.lit(Some(1), 0);
        bank.lit(None, ms(200));
        bank.lit(Some(1), ms(400));
        bank.lit(None, ms(600));
        assert_eq!(bank.letter(), 'G');
        // Steady again: the first page.
        bank.lit(Some(1), ms(2000));
        assert_eq!(bank.letter(), 'B');
    }

    #[test]
    fn the_buttons_choose_with_the_card_out() {
        let mut bank = BankChoice::default();
        press(&mut bank, 1);
        assert_eq!(bank.letter(), 'B');
        press(&mut bank, 1);
        assert_eq!(bank.letter(), 'G');
        press(&mut bank, 4);
        assert_eq!(bank.letter(), 'E');
        // A button held over several frames is one press.
        bank.pressed([true, false, false, false, false]);
        bank.pressed([true, false, false, false, false]);
        assert_eq!(bank.letter(), 'A');
    }
}
