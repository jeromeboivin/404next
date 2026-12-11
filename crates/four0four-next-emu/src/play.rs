//! The play window: the SP-404A as drawn in `assets/panel.svg`, running at once, with sound.
//!
//! - Click a pad or button to press it while the mouse button is down; right-click to keep it
//!   held until the next right-click (held buttons stay down through a power cycle, for the
//!   power-on combinations).
//! - Drag a knob up or down; double-click it to centre it. VOLUME sets the host output level.
//! - The back panel: POWER switches the unit off and on (the flash and the card keep their
//!   contents), MIDI IN picks a host MIDI port, LINE IN and LINE OUT show what is connected.
//! - The front edge: the SD slot pulls the card out or puts it back.
//! - Keys: pads on Q W E R / A S D F / Z X C V, effects on 1–5, banks on 6–0.
//!
//! The machine is paced by the wall clock, as in the debugger.

use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2,
};
use four0four_next_machine::card::Card;
use four0four_next_machine::clock::{CPU_HZ, ms};
use four0four_next_machine::panel::{BUTTONS, Button, KNOBS};
use four0four_next_machine::{Machine, Options, Stop, midi};

use crate::audio_out::AudioOut;
use crate::debugger::{Capture, Inputs, boot};
use crate::midi_port::MidiPort;
use crate::panel_art::{Art, button_id};

/// Instructions per run call.
const SLICE: u64 = 300_000;
/// Host time a frame may spend running the machine.
const FRAME_BUDGET: Duration = Duration::from_millis(25);
/// Machine time a frame may catch up at most, when the window was held up.
const MAX_CATCH_UP: u64 = CPU_HZ / 10;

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
            Control::MidiIn => "MIDI IN: connect a host MIDI port".into(),
            Control::LineIn => "LINE IN: what plays into the input".into(),
            Control::LineOut | Control::Phones => "Output: the host audio device".into(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Popup {
    Midi,
    LineIn,
    Output,
}

pub struct Player {
    file: Vec<u8>,
    inputs: Inputs,
    line_in_name: Option<String>,
    /// `None` only while switching on.
    machine: Option<Machine>,
    powered: bool,
    /// Why the machine stopped, if it did.
    stopped: Option<String>,
    /// The card while it is out of the slot.
    removed: Option<Card>,
    card_out: Option<String>,
    art: Art,
    controls: Vec<(Control, Rect)>,
    /// Held by right-click, by name.
    sticky: Vec<&'static str>,
    /// Held by the mouse or the keyboard now.
    pressed: Vec<&'static str>,
    dragging: Option<Control>,
    volume: f32,
    mic_level: f32,
    popup: Option<Popup>,
    midi_port: MidiPort,
    audio: AudioOut,
    capture: Option<Capture>,
    last_frame: Option<Instant>,
    speed: f64,
    /// What the status line shows, so it changes calmly: the speed, refreshed twice a second, and whether the
    /// sound has gaps, on below 95 % and off again only above 98 %.
    shown_speed: f64,
    shown_at: Option<Instant>,
    slow: bool,
}

impl Player {
    pub fn new(
        file: Vec<u8>,
        inputs: Inputs,
        line_in_name: Option<String>,
        card_out: Option<String>,
        capture: Option<Capture>,
    ) -> Result<Player, String> {
        let mut art = Art::load()?;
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
        Ok(Player {
            file,
            inputs,
            line_in_name,
            machine: Some(machine),
            powered: true,
            stopped: None,
            removed: None,
            card_out,
            art,
            controls,
            sticky: vec![],
            pressed: vec![],
            dragging: None,
            volume: 0.8,
            mic_level: 0.5,
            popup: None,
            midi_port: MidiPort::default(),
            audio: AudioOut::open(),
            capture,
            last_frame: None,
            speed: 0.0,
            shown_speed: 0.0,
            shown_at: None,
            slow: false,
        })
    }

    fn machine(&mut self) -> &mut Machine {
        self.machine.as_mut().expect("a machine")
    }

    /// Presses and releases buttons so the machine's panel matches what is held here.
    fn apply_buttons(&mut self) {
        let want: Vec<(&'static Button, bool)> = BUTTONS
            .iter()
            .map(|b| {
                (
                    b,
                    self.sticky.contains(&b.name) || self.pressed.contains(&b.name),
                )
            })
            .collect();
        let m = self.machine();
        for (b, down) in want {
            if down != m.bus.ports.panel.is_held(b) {
                m.bus.button(b, down);
            }
        }
    }

    fn switch_power(&mut self) {
        if self.powered {
            self.powered = false;
            self.last_frame = None;
            return;
        }
        let old = self.machine.take().expect("a machine");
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
                self.machine = Some(m);
                self.powered = true;
                self.stopped = None;
                self.apply_buttons();
            }
            Err(e) => {
                // The flash holds no application to start: start the file again, as at launch.
                self.stopped = Some(format!("{e}; started from the update file again"));
                self.machine =
                    Some(boot(&self.file, false, &self.inputs).expect("it booted before"));
                self.powered = true;
            }
        }
    }

    fn toggle_card(&mut self) {
        let removed = self.removed.take();
        let m = self.machine();
        match removed {
            Some(card) => m.bus.sdhi.insert(card),
            None => {
                let card = m.bus.sdhi.remove();
                self.removed = card;
            }
        }
    }

    fn card_in(&self) -> bool {
        self.machine
            .as_ref()
            .is_some_and(|m| m.bus.sdhi.card.is_some())
    }

    /// Runs the machine time that has passed since the last frame, as far as the host keeps up.
    fn run_frame(&mut self) {
        let started = Instant::now();
        let wall = self
            .last_frame
            .map_or(Duration::from_millis(16), |t| started - t);
        self.last_frame = Some(started);
        let due = (wall.as_secs_f64() * CPU_HZ as f64) as u64;
        let m = self.machine.as_mut().expect("a machine");
        self.midi_port.feed(m);
        let from = m.bus.now;
        let target = from + due.min(MAX_CATCH_UP);
        while m.bus.now < target && started.elapsed() < FRAME_BUDGET {
            match m.run(SLICE, &[]) {
                Stop::Limit => {}
                stop => {
                    self.stopped = Some(stop.to_string());
                    break;
                }
            }
        }
        let ran = (m.bus.now - from) as f64 / CPU_HZ as f64;
        let frames = m.bus.wsp.take_output();
        let rate = m.bus.wsp.rate;
        if wall.as_secs_f64() > 0.0 {
            let now = ran / wall.as_secs_f64();
            self.speed = if self.speed == 0.0 {
                now
            } else {
                0.9 * self.speed + 0.1 * now
            };
        }
        if self
            .shown_at
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(500))
        {
            self.shown_at = Some(Instant::now());
            self.shown_speed = self.speed;
            self.slow = if self.slow {
                self.speed < 0.98
            } else {
                self.speed < 0.95
            };
        }
        self.audio.volume = self.volume;
        self.audio.push(&frames, rate);
        if let Some(c) = &mut self.capture {
            c.frames.extend_from_slice(&frames);
        }
    }

    fn under(&self, p: Pos2) -> Option<Control> {
        self.controls
            .iter()
            .find(|(_, r)| r.contains(p))
            .map(|(c, _)| *c)
    }

    fn knob_value(&self, c: Control) -> f32 {
        match c {
            Control::Ctrl(k) => self
                .machine
                .as_ref()
                .map_or(0.5, |m| m.bus.adc.inputs[KNOBS[k].1] as f32 / 1023.0),
            Control::Volume => self.volume,
            Control::MicLevel => self.mic_level,
            _ => 0.0,
        }
    }

    fn set_knob(&mut self, c: Control, v: f32) {
        let v = v.clamp(0.0, 1.0);
        match c {
            Control::Ctrl(k) => {
                self.machine().bus.knob(k, (v * 1023.0).round() as u16);
            }
            Control::Volume => self.volume = v,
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
        if response.clicked() {
            match target {
                Some(Control::Power) => self.switch_power(),
                Some(Control::CardSlot) => self.toggle_card(),
                Some(Control::MidiIn) => self.popup = Some(Popup::Midi),
                Some(Control::LineIn) => self.popup = Some(Popup::LineIn),
                Some(Control::LineOut | Control::Phones) => self.popup = Some(Popup::Output),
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
        if self.powered {
            self.apply_buttons();
        }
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
        // What the firmware drives: each button's LED and whether it is down, and the display.
        let powered = self.powered;
        let m = self.machine.as_mut().expect("a machine");
        let now = m.bus.now;
        let panel = &mut m.bus.ports.panel;
        let states: Vec<(f32, bool)> = self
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
        let segments = if powered { panel.segments(now) } else { [0; 3] };

        let corner = CornerRadius::same((6.0 * scale).round() as u8);
        for ((c, r), (level, held)) in self.controls.iter().zip(states) {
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

        // The display.
        for (i, bits) in segments.iter().enumerate() {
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
            let lever = if self.powered {
                Rect::from_min_max(r.min, Pos2::new(r.center().x, r.max.y))
            } else {
                Rect::from_min_max(Pos2::new(r.center().x, r.min.y), r.max)
            };
            p.rect_filled(lever, 2.0 * scale, Color32::from_gray(200));
        }
        if self.card_in()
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
        if let Some(why) = &self.stopped {
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                format!("stopped: {why}"),
                FontId::proportional(14.0),
                Color32::LIGHT_RED,
            );
        }
    }

    fn popups(&mut self, ctx: &egui::Context) {
        let Some(which) = self.popup else { return };
        let mut open = true;
        let title = match which {
            Popup::Midi => "MIDI IN",
            Popup::LineIn => "LINE IN",
            Popup::Output => "LINE OUT and PHONES",
        };
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_TOP, [0.0, 60.0])
            .show(ctx, |ui| match which {
                Popup::Midi => {
                    self.midi_port.ui(ui);
                    if let Some(m) = &self.machine {
                        let s = &m.bus.scif;
                        ui.label(format!(
                            "{} bytes received, {} lost (receiver off), {} overruns",
                            s.received, s.dropped, s.overruns
                        ));
                    }
                }
                Popup::LineIn => {
                    match &self.line_in_name {
                        Some(n) => ui.label(format!(
                            "{n}: plays into the input at each power-on (--line-in)"
                        )),
                        None => {
                            ui.label("Nothing: start with --line-in <file.wav> to sample a file.")
                        }
                    };
                    if let Some(m) = &self.machine {
                        ui.label(format!(
                            "{} frames played in, {} to come",
                            m.bus.wsp.stats.line_in,
                            m.bus.wsp.line_in_pending()
                        ));
                    }
                }
                Popup::Output => {
                    ui.label(&self.audio.description);
                    ui.checkbox(&mut self.audio.muted, "mute");
                    ui.add(egui::Slider::new(&mut self.volume, 0.0..=1.0).text("VOLUME"));
                    if let Some(m) = &self.machine {
                        ui.label(format!("{} dropouts", m.bus.wsp.stats.underruns));
                    }
                }
            });
        if !open {
            self.popup = None;
        }
    }

    fn status(&self, ui: &mut egui::Ui) {
        // One line that doesn't wrap, so the panel above keeps its size whatever the text says.
        ui.horizontal(|ui| {
            let small = |t: String| egui::RichText::new(t).small();
            if !self.powered {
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
                if self.card_in() { "in" } else { "out" }
            )));
            ui.label(small(format!("MIDI {} messages", self.midi_port.count)));
            if !self.sticky.is_empty() {
                ui.label(small(format!("held: {}", self.sticky.join(", "))));
            }
            ui.label(small(
                "right-click holds a button · keys: pads Q–V, effects 1–5, banks 6–0".into(),
            ));
        });
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.powered && self.stopped.is_none() {
            self.run_frame();
        } else {
            self.last_frame = None;
        }
        ui.ctx().request_repaint();
        egui::Panel::bottom("status").show(ui, |ui| self.status(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::from_gray(12)))
            .show(ui, |ui| self.panel(ui));
        self.popups(ui.ctx());
    }
}

impl eframe::App for Player {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        Player::ui(self, ui, frame);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let Some(path) = &self.card_out else { return };
        let card = self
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
