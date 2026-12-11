//! The front panel in the debugger window, wired to the emulated machine: the display and LEDs as
//! the firmware drives them, buttons and pads to press, knobs to turn.
//!
//! - Click a button or pad to press it for as long as the mouse button is down.
//! - Right-click to hold it down until the next right-click: buttons held this way stay held
//!   across Reset, for power-on combinations (MARK shows the version, CANCEL turns protection off).
//! - Drag a knob up or down; double-click it to centre it.
//! - Keys: pads 1–12 on Q W E R / A S D F / Z X C V, effects on 1–5, banks on 6–0 (when no text
//!   field has the focus).

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use four0four_next_machine::Machine;
use four0four_next_machine::panel::{BUTTONS, Button, KNOBS, button};

/// The panel's layout: rows of buttons, top to bottom, in a 360-unit-wide frame.
const ROWS: [&[&str]; 5] = [
    &["FX 1", "FX 2", "FX 3", "FX 4", "FX 5", "MFX"],
    &[
        "PATTERN SELECT",
        "LENGTH",
        "QUANTIZE",
        "TAP TEMPO",
        "DEL",
        "REC",
        "RESAMPLE",
    ],
    &["FUNC", "CANCEL", "REMAIN", "MARK", "MIC"],
    &[
        "START/END/LEVEL",
        "TIME/BPM",
        "LO-FI",
        "STEREO",
        "GATE",
        "LOOP",
        "REVERSE",
    ],
    &["BANK A/F", "BANK B/G", "BANK C/H", "BANK D/I", "BANK E/J"],
];
const PADS: [[&str; 4]; 3] = [
    ["1", "2", "3", "4"],
    ["5", "6", "7", "8"],
    ["9", "10", "11", "12"],
];
const PAD_SIDE: [&str; 3] = ["HOLD", "SUB PAD", "EXT SOURCE"];

const KNOB_Y: f32 = 44.0;
const ROW_Y: f32 = 96.0;
const ROW_STEP: f32 = 36.0;
const PAD_Y: f32 = ROW_Y + 5.0 * ROW_STEP + 8.0;

#[derive(Default)]
pub struct PanelView {
    /// Held by right-click, by name.
    pub sticky: Vec<&'static str>,
    /// Held by the mouse or the keyboard now.
    pressed: Vec<&'static str>,
    knob_drag: Option<usize>,
}

/// Where each button sits, in layout units.
fn layout() -> Vec<(&'static Button, Rect)> {
    let mut v = Vec::new();
    for (r, row) in ROWS.iter().enumerate() {
        let w = 340.0 / row.len() as f32;
        for (i, name) in row.iter().enumerate() {
            let min = Pos2::new(10.0 + i as f32 * w, ROW_Y + r as f32 * ROW_STEP);
            v.push((
                button(name).unwrap(),
                Rect::from_min_size(min, Vec2::new(w - 6.0, 26.0)),
            ));
        }
    }
    for (r, row) in PADS.iter().enumerate() {
        for (c, name) in row.iter().enumerate() {
            let min = Pos2::new(10.0 + c as f32 * 66.0, PAD_Y + r as f32 * 70.0);
            v.push((
                button(name).unwrap(),
                Rect::from_min_size(min, Vec2::new(60.0, 62.0)),
            ));
        }
    }
    for (r, name) in PAD_SIDE.iter().enumerate() {
        let min = Pos2::new(280.0, PAD_Y + r as f32 * 70.0);
        v.push((
            button(name).unwrap(),
            Rect::from_min_size(min, Vec2::new(70.0, 62.0)),
        ));
    }
    v
}

fn knob_centre(k: usize) -> Pos2 {
    Pos2::new(190.0 + k as f32 * 60.0, KNOB_Y)
}

/// The corners of the segments a–g and the dot of a digit in a `w` × `h` box at `o`.
fn segment_lines(o: Pos2, w: f32, h: f32) -> [(Pos2, Pos2); 8] {
    let (l, r, t, m, b) = (o.x, o.x + w, o.y, o.y + h / 2.0, o.y + h);
    let p = Pos2::new;
    [
        (p(l, t), p(r, t)),
        (p(r, t), p(r, m)),
        (p(r, m), p(r, b)),
        (p(l, b), p(r, b)),
        (p(l, m), p(l, b)),
        (p(l, t), p(l, m)),
        (p(l, m), p(r, m)),
        (p(r + w * 0.25, b), p(r + w * 0.3, b)),
    ]
}

impl PanelView {
    /// Presses and releases buttons so the machine's panel matches what is held here.
    pub fn apply(&self, m: &mut Machine) {
        for b in BUTTONS.iter() {
            let want = self.sticky.contains(&b.name) || self.pressed.contains(&b.name);
            if want != m.bus.ports.panel.is_held(b) {
                m.bus.button(b, want);
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, m: &mut Machine) {
        ui.heading("Panel");
        let width = ui.available_width().min(360.0);
        let s = width / 360.0;
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(width, (PAD_Y + 3.0 * 70.0) * s),
            Sense::click_and_drag(),
        );
        let to_screen = |p: Pos2| rect.min + p.to_vec2() * s;
        let to_layout = |p: Pos2| ((p - rect.min) / s).to_pos2();
        let buttons = layout();
        let now = m.bus.now;

        // Input: mouse, then keyboard.
        self.pressed.clear();
        let pointer = response.interact_pointer_pos().map(to_layout);
        let under = |p: Pos2| {
            buttons
                .iter()
                .find(|(_, r)| r.contains(p))
                .map(|(b, _)| b.name)
        };
        if ui.input(|i| i.pointer.primary_down())
            && let Some(p) = pointer
        {
            if response.drag_started() {
                self.knob_drag = (0..3).find(|&k| knob_centre(k).distance(p) < 22.0);
            }
            if self.knob_drag.is_none()
                && let Some(name) = under(p)
            {
                self.pressed.push(name);
            }
        } else {
            self.knob_drag = None;
        }
        if let Some(k) = self.knob_drag {
            let input = KNOBS[k].1;
            let dy = response.drag_delta().y / s;
            let v = (m.bus.adc.inputs[input] as f32 - dy * 4.0).clamp(0.0, 1023.0);
            m.bus.knob(k, v as u16);
        }
        if response.double_clicked()
            && let Some(p) = pointer
            && let Some(k) = (0..3).find(|&k| knob_centre(k).distance(p) < 22.0)
        {
            m.bus.knob(k, 512);
        }
        if response.secondary_clicked()
            && let Some(name) = pointer.and_then(under)
        {
            match self.sticky.iter().position(|n| *n == name) {
                Some(i) => {
                    self.sticky.remove(i);
                }
                None => self.sticky.push(name),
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
        self.apply(m);

        // Drawing.
        let p = ui.painter_at(rect);
        let text = Color32::from_gray(170);
        p.rect_filled(rect, 8.0 * s, Color32::from_gray(28));

        let display =
            Rect::from_min_size(to_screen(Pos2::new(10.0, 14.0)), Vec2::new(130.0, 58.0) * s);
        p.rect_filled(display, 4.0 * s, Color32::from_rgb(20, 4, 4));
        let segments = m.bus.ports.panel.segments(now);
        for (d, &bits) in segments.iter().enumerate() {
            let o = to_screen(Pos2::new(24.0 + d as f32 * 40.0, 24.0));
            for (i, (a, b)) in segment_lines(o, 20.0 * s, 38.0 * s).iter().enumerate() {
                let on = bits >> i & 1 != 0;
                let colour = if on {
                    Color32::from_rgb(255, 60, 40)
                } else {
                    Color32::from_rgb(45, 12, 10)
                };
                p.line_segment([*a, *b], Stroke::new(4.0 * s, colour));
            }
        }

        for (k, (label, input)) in KNOBS.iter().enumerate() {
            let c = to_screen(knob_centre(k));
            let v = m.bus.adc.inputs[*input] as f32 / 1023.0;
            p.circle(
                c,
                20.0 * s,
                Color32::from_gray(50),
                Stroke::new(1.5 * s, Color32::from_gray(90)),
            );
            let angle = (-135.0 + 270.0 * v).to_radians();
            let tip = c + Vec2::new(angle.sin(), -angle.cos()) * 16.0 * s;
            p.line_segment([c, tip], Stroke::new(2.0 * s, text));
            p.text(
                c + Vec2::new(0.0, 30.0 * s),
                Align2::CENTER_CENTER,
                format!("{label}  {}", m.bus.adc.inputs[*input]),
                FontId::proportional(9.0 * s),
                text,
            );
        }

        for (b, r) in &buttons {
            let r = Rect::from_min_max(to_screen(r.min), to_screen(r.max));
            let held = m.bus.ports.panel.is_held(b);
            let light = b.light.map_or(0.0, |l| m.bus.ports.panel.light(now, l));
            let base = if b.name.len() <= 2 { 55 } else { 40 };
            let fill = Color32::from_rgb(
                base + (200.0 * light) as u8,
                base + (90.0 * light) as u8,
                base,
            );
            p.rect_filled(r, 4.0 * s, fill);
            let edge = if self.sticky.contains(&b.name) {
                Stroke::new(2.5 * s, Color32::LIGHT_BLUE)
            } else if held {
                Stroke::new(2.0 * s, Color32::WHITE)
            } else {
                Stroke::new(1.0 * s, Color32::from_gray(90))
            };
            p.rect_stroke(r, 4.0 * s, edge, egui::StrokeKind::Inside);
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                b.name,
                FontId::proportional(if b.name.len() <= 2 { 14.0 } else { 8.0 } * s),
                text,
            );
        }
        if self.sticky.is_empty() {
            ui.label("Right-click a button to hold it (kept across Reset).");
        } else {
            ui.label(format!("Held: {}", self.sticky.join(", ")));
        }
    }
}
