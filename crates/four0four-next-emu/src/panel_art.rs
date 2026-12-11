//! The SP-404A drawn as an SVG (`assets/sp-404a.svg`): the art behind the play window.
//!
//! The SVG is rendered twice: as it is, and with every button cap and pad lit. The window shows
//! the lit render inside a control's box in proportion to its LED. Controls are found by their
//! ids in the SVG (`btn-*`, `knob-*`, `digit-*`, `switch-power`, `slot-sd`, `jack-*`), so the
//! drawing alone decides where everything is.

use std::collections::HashMap;

use eframe::egui::{self, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use resvg::{tiny_skia, usvg};

const SVG: &str = include_str!("../assets/sp-404a.svg");
const FONTS: [&[u8]; 2] = [
    include_bytes!("../assets/fonts/RobotoCondensed-Regular.ttf"),
    include_bytes!("../assets/fonts/RobotoCondensed-Bold.ttf"),
];

/// Fills that have a lit variant (`url(#cap)` lit is `url(#cap-lit)`).
const LIT: [&str; 5] = ["cap", "capdark", "round", "pad", "padrim"];

pub struct Art {
    normal: usvg::Tree,
    lit: usvg::Tree,
    /// The drawing's size, in SVG units.
    pub size: Vec2,
    boxes: HashMap<String, Rect>,
    /// The two renders, and the pixel size they were made at.
    textures: Option<([usize; 2], TextureHandle, TextureHandle)>,
}

fn tree(svg: &str) -> Result<usvg::Tree, String> {
    let mut options = usvg::Options {
        font_family: "Roboto Condensed".into(),
        ..Default::default()
    };
    for font in FONTS {
        options.fontdb_mut().load_font_data(font.to_vec());
    }
    usvg::Tree::from_str(svg, &options).map_err(|e| format!("panel drawing: {e}"))
}

impl Art {
    pub fn load() -> Result<Art, String> {
        let mut lit_svg = SVG.to_string();
        for fill in LIT {
            lit_svg = lit_svg.replace(&format!("url(#{fill})"), &format!("url(#{fill}-lit)"));
        }
        let normal = tree(SVG)?;
        let lit = tree(&lit_svg)?;
        let s = normal.size();
        Ok(Art {
            size: Vec2::new(s.width(), s.height()),
            normal,
            lit,
            boxes: HashMap::new(),
            textures: None,
        })
    }

    /// The box of the element with this id, in SVG units.
    pub fn rect(&mut self, id: &str) -> Option<Rect> {
        if let Some(r) = self.boxes.get(id) {
            return Some(*r);
        }
        let b = self.normal.node_by_id(id)?.abs_bounding_box();
        let r = Rect::from_min_max(
            Pos2::new(b.left(), b.top()),
            Pos2::new(b.right(), b.bottom()),
        );
        self.boxes.insert(id.to_string(), r);
        Some(r)
    }

    /// The plain and lit renders at `pixels` (width, height), made again when the size changes.
    pub fn textures(
        &mut self,
        ctx: &egui::Context,
        pixels: [usize; 2],
    ) -> (egui::TextureId, egui::TextureId) {
        let stale = self.textures.as_ref().is_none_or(|(p, _, _)| *p != pixels);
        if stale {
            let normal = render(&self.normal, pixels);
            let lit = render(&self.lit, pixels);
            let options = TextureOptions::LINEAR;
            self.textures = Some((
                pixels,
                ctx.load_texture("panel", normal, options),
                ctx.load_texture("panel lit", lit, options),
            ));
        }
        let (_, normal, lit) = self.textures.as_ref().unwrap();
        (normal.id(), lit.id())
    }
}

fn render(tree: &usvg::Tree, [w, h]: [usize; 2]) -> ColorImage {
    let (w, h) = (w.max(1), h.max(1));
    let mut pixmap = tiny_skia::Pixmap::new(w as u32, h as u32).expect("non-zero size");
    let size = tree.size();
    let transform =
        tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
    resvg::render(tree, transform, &mut pixmap.as_mut());
    ColorImage::from_rgba_premultiplied([w, h], pixmap.data())
}

/// The id of a panel button in the drawing: `btn-` and its name in lower case, with each run of
/// other characters made one `-` ("BANK A/F" is `btn-bank-a-f`).
pub fn button_id(name: &str) -> String {
    let mut id = String::from("btn-");
    let mut dash = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            if dash && !id.ends_with('-') {
                id.push('-');
            }
            dash = false;
            id.push(c.to_ascii_lowercase());
        } else {
            dash = true;
        }
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;
    use four0four_next_machine::panel::BUTTONS;

    #[test]
    fn every_button_knob_and_digit_is_in_the_drawing() {
        let mut art = Art::load().unwrap();
        assert_eq!(button_id("BANK A/F"), "btn-bank-a-f");
        assert_eq!(button_id("START/END/LEVEL"), "btn-start-end-level");
        let mut missing: Vec<String> = BUTTONS
            .iter()
            .map(|b| button_id(b.name))
            .chain(
                [
                    "knob-volume",
                    "knob-ctrl-1",
                    "knob-ctrl-2",
                    "knob-ctrl-3",
                    "knob-mic-level",
                    "digit-0",
                    "digit-1",
                    "digit-2",
                    "switch-power",
                    "slot-sd",
                    "jack-midi-in",
                    "jack-line-in",
                    "jack-line-out",
                    "jack-phones",
                ]
                .map(String::from),
            )
            .filter(|id| art.rect(id).is_none())
            .collect();
        missing.sort();
        assert!(missing.is_empty(), "not in the drawing: {missing:?}");
        // Buttons do not overlap, so a click finds one.
        let rects: Vec<Rect> = BUTTONS
            .iter()
            .map(|b| art.rect(&button_id(b.name)).unwrap())
            .collect();
        for (i, a) in rects.iter().enumerate() {
            for (j, b) in rects.iter().enumerate().skip(i + 1) {
                assert!(
                    !a.shrink(1.0).intersects(b.shrink(1.0)),
                    "{} overlaps {}",
                    BUTTONS[i].name,
                    BUTTONS[j].name
                );
            }
        }
    }

    #[test]
    fn the_lit_render_differs() {
        let art = Art::load().unwrap();
        let a = render(&art.normal, [237, 425]);
        let b = render(&art.lit, [237, 425]);
        assert_ne!(a.pixels, b.pixels);
    }
}
