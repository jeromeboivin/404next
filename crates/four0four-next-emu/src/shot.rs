//! Screenshots of the panel for the user manual: what a script's `screenshot` step saves. The same
//! drawing as the play window (`assets/panel.svg`) with the LEDs and the display as the firmware
//! drives them, cut to the top panel.
//!
//! - A lit LED shows lit; a blinking one shows lit with a dashed outline.
//! - A blue frame marks what the step's `mark` names: the controls to use.

use std::path::{Path, PathBuf};

use four0four_next_machine::Machine;
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::wait;
use four0four_next_machine::panel::{BUTTONS, KNOBS};
use four0four_next_machine::script::Shot;
use resvg::tiny_skia::{
    Color, FillRule, FilterQuality, IntRect, Paint, Path as SkPath, PathBuilder, Pixmap,
    PixmapPaint, Rect as SkRect, Stroke, StrokeDash, Transform,
};

use crate::panel_art::{Art, Box2, button_id};

/// What a step's `crop` cuts out of the drawing, in SVG units: x, y, width, height. `panel` is the whole top
/// panel; the others are close-ups: the knobs and the display, the buttons, the pads, or both of the last two.
fn area(crop: &str) -> [f32; 4] {
    let (y, bottom) = match crop {
        "display" => (290.0, 810.0),
        "buttons" => (805.0, 1100.0),
        "pads" => (1105.0, 1500.0),
        "lower" => (805.0, 1500.0),
        _ => (220.0, 1520.0),
    };
    [0.0, y, 948.0, bottom - y]
}

/// Pixels per SVG unit.
const SCALE: f32 = 0.6;
/// How long the LEDs are watched to tell a blinking one from a lit one.
const WATCH: u64 = ms(1100);
const LOOK: u64 = ms(20);

/// Saves a PNG for each `screenshot` step into `dir`.
pub fn saver(dir: PathBuf) -> impl Fn(&mut Machine, &Shot) -> Result<(), String> + Sync {
    move |m, shot| save(m, shot, &dir)
}

fn paint(r: u8, g: u8, b: u8, a: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(Color::from_rgba8(r, g, b, a));
    p.anti_alias = true;
    p
}

/// A rounded rectangle.
fn rounded(r: Box2, radius: f32) -> Option<SkPath> {
    let Box2 { x, y, w, h } = r;
    let radius = radius.min(w / 2.0).min(h / 2.0);
    let mut p = PathBuilder::new();
    p.move_to(x + radius, y);
    p.line_to(x + w - radius, y);
    p.quad_to(x + w, y, x + w, y + radius);
    p.line_to(x + w, y + h - radius);
    p.quad_to(x + w, y + h, x + w - radius, y + h);
    p.line_to(x + radius, y + h);
    p.quad_to(x, y + h, x, y + h - radius);
    p.line_to(x, y + radius);
    p.quad_to(x, y, x + radius, y);
    p.close();
    p.finish()
}

fn save(m: &mut Machine, shot: &Shot, dir: &Path) -> Result<(), String> {
    // The display as it is now; the LEDs over the next second.
    let now = m.bus.now;
    let segments = m.bus.ports.panel.segments(now);
    let knobs: Vec<f32> = KNOBS
        .iter()
        .map(|(_, i)| f32::from(m.bus.adc.inputs[*i]) / 1023.0)
        .collect();
    let mut seen = vec![(0u32, 0u32, 0.0f32); BUTTONS.len()];
    let end = now + WATCH;
    while m.bus.now < end {
        wait(m, LOOK)?;
        let now = m.bus.now;
        for (b, (on, off, level)) in BUTTONS.iter().zip(&mut seen) {
            let Some(l) = b.light else { continue };
            let v = m.bus.ports.panel.light(now, l).clamp(0.0, 1.0);
            if v > 0.25 {
                *on += 1;
                *level = level.max(v);
            } else {
                *off += 1;
            }
        }
    }

    let mut art = Art::load()?;
    let full = [
        (art.size.x * SCALE).round() as u32,
        (art.size.y * SCALE).round() as u32,
    ];
    let normal = art.pixmap(false, full);
    let lit = art.pixmap(true, full);
    let mut image = normal.clone();
    let scaled = |r: Box2| Box2 {
        x: r.x * SCALE,
        y: r.y * SCALE,
        w: r.w * SCALE,
        h: r.h * SCALE,
    };
    let stroke = |width: f32, dash: Option<[f32; 2]>| Stroke {
        width: width * SCALE,
        dash: dash.and_then(|[a, b]| StrokeDash::new(vec![a * SCALE, b * SCALE], 0.0)),
        ..Default::default()
    };
    let id = Transform::identity();

    for (b, &(on, off, level)) in BUTTONS.iter().zip(&seen) {
        let Some(r) = art.box2(&button_id(b.name)) else {
            continue;
        };
        if on > 0 {
            let r = scaled(r.expand(1.0));
            let part = IntRect::from_xywh(
                r.x.round() as i32,
                r.y.round() as i32,
                r.w.round() as u32,
                r.h.round() as u32,
            )
            .and_then(|i| lit.as_ref().clone_rect(i).map(|p| (i, p)));
            if let Some((i, part)) = part {
                let paint = PixmapPaint {
                    opacity: level,
                    quality: FilterQuality::Nearest,
                    ..Default::default()
                };
                image.draw_pixmap(i.x(), i.y(), part.as_ref(), &paint, id, None);
            }
        }
        // Blinking: seen both lit and dark.
        if on > 2
            && off > 2
            && let Some(p) = rounded(scaled(r.expand(4.0)), 8.0 * SCALE)
        {
            image.stroke_path(
                &p,
                &paint(255, 190, 40, 255),
                &stroke(4.0, Some([9.0, 7.0])),
                id,
                None,
            );
        }
        if shot.mark.iter().any(|s| s.eq_ignore_ascii_case(b.name))
            && let Some(p) = rounded(scaled(r.expand(12.0)), 14.0 * SCALE)
        {
            image.stroke_path(&p, &paint(60, 170, 255, 255), &stroke(7.0, None), id, None);
        }
    }

    for (i, bits) in segments.iter().enumerate() {
        if let Some(r) = art.box2(&format!("digit-{i}")) {
            digit(&mut image, scaled(r), *bits);
        }
    }

    // Knob pointers, and the frames of the marked knobs.
    let knob_ids = ["knob-volume", "knob-ctrl-1", "knob-ctrl-2", "knob-ctrl-3"];
    for (k, knob) in knob_ids.iter().enumerate() {
        let Some(r) = art.box2(knob) else { continue };
        let r = scaled(r);
        let (cx, cy, cap) = (r.x + r.w / 2.0, r.y + r.h / 2.0, r.w / 4.0);
        let v = if k == 0 { 0.5 } else { knobs[k - 1] };
        let angle = (-150.0 + 300.0 * v).to_radians();
        let (dx, dy) = (angle.sin(), -angle.cos());
        let mut p = PathBuilder::new();
        p.move_to(cx + dx * cap * 0.3, cy + dy * cap * 0.3);
        p.line_to(cx + dx * cap * 0.95, cy + dy * cap * 0.95);
        if let Some(p) = p.finish() {
            image.stroke_path(&p, &paint(30, 30, 30, 255), &stroke(5.0, None), id, None);
        }
        let marked = k > 0
            && shot
                .mark
                .iter()
                .any(|s| s.eq_ignore_ascii_case(KNOBS[k - 1].0));
        if marked && let Some(p) = PathBuilder::from_circle(cx, cy, r.w / 2.0 + 6.0 * SCALE) {
            image.stroke_path(&p, &paint(60, 170, 255, 255), &stroke(7.0, None), id, None);
        }
    }

    let [x, y, w, h] = area(&shot.crop).map(|v| (v * SCALE).round());
    let crop = IntRect::from_xywh(x as i32, y as i32, w as u32, h as u32)
        .and_then(|r| image.as_ref().clone_rect(r))
        .ok_or("the crop is outside the drawing")?;
    let path = dir.join(format!("{}.png", shot.name));
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    crop.save_png(&path)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Draws a 7-segment digit (segments a–g on bits 0–6, the dot on bit 7) in `r`, slanted, as the
/// play window does.
fn digit(image: &mut Pixmap, r: Box2, bits: u8) {
    let (w, h) = (r.w * 0.78, r.h);
    let t = w * 0.2;
    let at = |x: f32, y: f32| (r.x + x + (h - y) * 0.05, r.y + y);
    let horizontal = |y: f32| {
        [
            at(t * 0.6, y),
            at(t * 1.1, y - t / 2.0),
            at(w - t * 1.1, y - t / 2.0),
            at(w - t * 0.6, y),
            at(w - t * 1.1, y + t / 2.0),
            at(t * 1.1, y + t / 2.0),
        ]
    };
    let vertical = |x: f32, y0: f32, y1: f32| {
        [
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
    let colour = |on: bool| {
        if on {
            paint(255, 38, 24, 255)
        } else {
            paint(52, 10, 8, 255)
        }
    };
    let id = Transform::identity();
    for (i, points) in segments.into_iter().enumerate() {
        let mut p = PathBuilder::new();
        p.move_to(points[0].0, points[0].1);
        for &(x, y) in &points[1..] {
            p.line_to(x, y);
        }
        p.close();
        if let Some(p) = p.finish() {
            image.fill_path(&p, &colour(bits >> i & 1 != 0), FillRule::Winding, id, None);
        }
    }
    let (x, y) = at(w + t * 0.5, bottom);
    let dot = SkRect::from_xywh(x - t * 0.55, y - t * 0.55, t * 1.1, t * 1.1)
        .and_then(PathBuilder::from_oval);
    if let Some(p) = dot {
        image.fill_path(&p, &colour(bits >> 7 != 0), FillRule::Winding, id, None);
    }
}
