//! The SP-404SX/A front panel as the I/O ports see it (`docs/hardware/panel.md`).
//!
//! - **Keys**: an 8 × 6 matrix. A 3-to-8 decoder (TC74VHC238, active-high outputs) drives the row
//!   picked by PE14, PE15 and PB8; a pressed key pulls its column, PE8–PE13, high. One more button
//!   sits alone on PB1, low while pressed.
//! - **Display and pad LEDs**: a second decoder on PF17–PF19 picks one of six rows, and PF0–PF7
//!   drive that row's eight LEDs. Rows 0–2 are the three 7-segment digits (segments a–g on bits
//!   0–6, the dot on bit 7), rows 3–5 button LEDs. The firmware moves to the next row every 2 ms,
//!   so what a viewer sees is each LED's share of the time: [`Panel::light`] measures it.
//! - **Other button LEDs**: two 12-bit serial chains share a clock, PB9, with data on PB10 and PB11.
//!   A rising clock shifts in one bit per chain (a low line is an LED on). The firmware pulls both
//!   lines low before each falling clock, except after a word's last bit, where it pulls them
//!   high: a clock falling while a line is high latches that chain's 12 bits onto its LEDs.
//! - **Knobs**: CTRL 1, 2 and 3 on AN2, AN1 and AN0; the supply voltage on AN3.

use std::fmt;

/// Positions in the key matrix, plus the button on PB1.
pub const INPUTS: usize = 8 * 6 + 1;
/// The button on PB1, as an input index.
pub const PB1: usize = 48;

/// How a panel LED is driven.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Light {
    /// Row 0–7 of the port F matrix, bit 0–7.
    Matrix { row: u8, bit: u8 },
    /// Serial chain 0 (PB10) or 1 (PB11), bit 0–11 in the order shifted out.
    Chain { chain: u8, bit: u8 },
}

/// A button: its name on the panel, its input and its LED.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Button {
    pub name: &'static str,
    /// Matrix position `row * 6 + column`, or [`PB1`].
    pub input: usize,
    pub light: Option<Light>,
    /// A shortcut for the debugger window's keyboard.
    pub key: Option<char>,
}

/// The input of the key at matrix `row` and `column` (PE8 + column).
const fn k(row: usize, column: usize) -> usize {
    row * 6 + column
}

const fn m(row: u8, bit: u8) -> Option<Light> {
    Some(Light::Matrix { row, bit })
}

const fn c(chain: u8, bit: u8) -> Option<Light> {
    Some(Light::Chain { chain, bit })
}

const fn b(name: &'static str, input: usize, light: Option<Light>, key: Option<char>) -> Button {
    Button {
        name,
        input,
        light,
        key,
    }
}

/// Every button, its wiring and its LED.
pub const BUTTONS: [Button; 45] = [
    // Pads.
    b("1", k(3, 1), m(3, 3), Some('q')),
    b("2", k(3, 2), m(4, 3), Some('w')),
    b("3", k(3, 3), m(3, 0), Some('e')),
    b("4", k(2, 4), m(4, 0), Some('r')),
    b("5", k(2, 1), m(3, 6), Some('a')),
    b("6", k(2, 2), m(4, 6), Some('s')),
    b("7", k(2, 3), m(3, 5), Some('d')),
    b("8", k(1, 4), m(4, 5), Some('f')),
    b("9", k(1, 1), m(3, 2), Some('z')),
    b("10", k(1, 2), m(4, 2), Some('x')),
    b("11", k(1, 3), m(3, 7), Some('c')),
    b("12", k(0, 4), m(4, 7), Some('v')),
    b("HOLD", k(3, 5), m(3, 1), None),
    b("EXT SOURCE", k(2, 5), m(4, 1), None),
    b("SUB PAD", k(0, 5), m(4, 4), None),
    // Banks: their LEDs also show the battery gauge.
    b("BANK A/F", k(4, 2), c(0, 10), Some('6')),
    b("BANK B/G", k(4, 3), c(0, 11), Some('7')),
    b("BANK C/H", k(3, 4), c(1, 2), Some('8')),
    b("BANK D/I", k(4, 4), c(1, 1), Some('9')),
    b("BANK E/J", k(4, 5), c(1, 0), Some('0')),
    b("FUNC", k(5, 5), c(1, 11), None),
    b("MIC", k(1, 5), m(5, 3), None),
    b("PATTERN SELECT", k(1, 0), c(0, 3), None),
    b("LENGTH", k(7, 2), c(0, 2), None),
    b("QUANTIZE", k(7, 3), c(0, 7), None),
    // Effects.
    b("FX 1", k(2, 0), c(0, 6), Some('1')),
    b("FX 2", k(3, 0), c(0, 5), Some('2')),
    b("FX 3", k(4, 0), c(0, 4), Some('3')),
    b("FX 4", k(7, 0), c(1, 7), Some('4')),
    b("FX 5", k(6, 0), c(1, 8), Some('5')),
    b("MFX", k(5, 0), c(1, 9), None),
    b("DEL", k(7, 1), m(5, 5), None),
    b("REC", k(6, 1), m(5, 4), None),
    b("RESAMPLE", k(6, 2), c(0, 1), None),
    b("CANCEL", k(5, 1), None, None),
    b("REMAIN", k(4, 1), None, None),
    b("MARK", k(5, 2), c(0, 0), None),
    // Sampling and pad settings.
    b("LO-FI", k(5, 3), c(0, 8), None),
    b("STEREO", k(6, 3), c(0, 9), None),
    b("START/END/LEVEL", k(6, 4), c(1, 6), None),
    b("TIME/BPM", k(7, 4), c(1, 5), None),
    b("GATE", k(5, 4), c(1, 4), None),
    b("LOOP", k(6, 5), c(1, 3), None),
    b("REVERSE", k(7, 5), c(1, 10), None),
    b("TAP TEMPO", PB1, m(5, 2), None),
];

pub fn button(name: &str) -> Option<&'static Button> {
    BUTTONS.iter().find(|b| b.name.eq_ignore_ascii_case(name))
}

/// The knobs, by A/D input.
pub const KNOBS: [(&str, usize); 3] = [("CTRL 1", 2), ("CTRL 2", 1), ("CTRL 3", 0)];
/// The A/D input for the supply voltage. 1.07 reads the batteries' charge from it and takes
/// 1016 or more as the AC adaptor.
pub const SUPPLY: usize = 3;

/// How long each measurement of the LED matrix lasts: several full scans.
const WINDOW: u64 = crate::clock::ms(48);

#[derive(Debug, Clone)]
pub struct Panel {
    held: [bool; INPUTS],
    /// Port F decoder input (the row lit) and data.
    row: u8,
    data: u8,
    /// Time accounted for so far.
    since: u64,
    window_start: u64,
    on: [[u64; 8]; 8],
    /// Each matrix LED's share of the last full window, 0–1.
    share: [[f32; 8]; 8],
    clock: bool,
    lines: [bool; 2],
    shifting: [u16; 2],
    chains: [u16; 2],
}

impl Default for Panel {
    fn default() -> Self {
        Panel::new()
    }
}

impl Panel {
    pub fn new() -> Panel {
        Panel {
            held: [false; INPUTS],
            row: 0,
            data: 0,
            since: 0,
            window_start: 0,
            on: [[0; 8]; 8],
            share: [[0.0; 8]; 8],
            clock: false,
            lines: [false; 2],
            shifting: [0; 2],
            chains: [0; 2],
        }
    }

    pub fn press(&mut self, b: &Button) {
        self.held[b.input] = true;
    }

    pub fn release(&mut self, b: &Button) {
        self.held[b.input] = false;
    }

    pub fn is_held(&self, b: &Button) -> bool {
        self.held[b.input]
    }

    /// Column inputs PE8–PE13 for the row the decoder picks from PE14, PE15 and PB8.
    pub fn port_e_inputs(&self, pb: u16, pe: u16) -> u16 {
        let row = (pe >> 14 & 3 | (pb >> 8 & 1) << 2) as usize;
        (0..6)
            .filter(|&col| self.held[row * 6 + col])
            .fold(0, |v, col| v | 1 << (8 + col))
    }

    /// PB1: low while its button is pressed.
    pub fn port_b_inputs(&self) -> u16 {
        if self.held[PB1] { 0 } else { 2 }
    }

    /// Port B pins changed: the serial LED chains.
    pub fn port_b(&mut self, pb: u16) {
        let clock = pb & 1 << 9 != 0;
        let lines = [pb & 1 << 10 != 0, pb & 1 << 11 != 0];
        if clock && !self.clock {
            for (s, &line) in self.shifting.iter_mut().zip(&lines) {
                *s = *s >> 1 | u16::from(!line) << 11;
            }
        }
        if !clock && self.clock {
            for ((chain, &s), &line) in self.chains.iter_mut().zip(&self.shifting).zip(&lines) {
                if line {
                    *chain = s;
                }
            }
        }
        self.clock = clock;
        self.lines = lines;
    }

    /// Port F pins changed: the decoder input (PF17–PF19) or the row's data (PF0–PF7).
    pub fn port_f(&mut self, now: u64, pfdrh: u16, pfdrl: u16) {
        self.account(now);
        self.row = (pfdrh >> 1 & 7) as u8;
        self.data = pfdrl as u8;
    }

    fn account(&mut self, now: u64) {
        let dt = now.saturating_sub(self.since);
        for bit in 0..8 {
            if self.data & 1 << bit != 0 {
                self.on[self.row as usize][bit] += dt;
            }
        }
        self.since = now;
        let span = now.saturating_sub(self.window_start);
        if span >= WINDOW {
            for (share, on) in self.share.iter_mut().zip(&mut self.on) {
                for (s, t) in share.iter_mut().zip(on.iter_mut()) {
                    *s = *t as f32 / span as f32;
                    *t = 0;
                }
            }
            self.window_start = now;
        }
    }

    /// How bright an LED looks, 0–1: for the matrix, its share of the time against the 1/6 it
    /// gets when always on.
    pub fn light(&mut self, now: u64, light: Light) -> f32 {
        match light {
            Light::Matrix { row, bit } => {
                self.account(now);
                (self.share[row as usize][bit as usize] * 6.0).min(1.0)
            }
            Light::Chain { chain, bit } => f32::from(self.chains[chain as usize] >> bit & 1),
        }
    }

    /// The segments lit in each digit (a–g on bits 0–6, the dot on bit 7).
    pub fn segments(&mut self, now: u64) -> [u8; 3] {
        let mut digits = [0u8; 3];
        for (row, d) in digits.iter_mut().enumerate() {
            for bit in 0..8 {
                if self.light(
                    now,
                    Light::Matrix {
                        row: row as u8,
                        bit,
                    },
                ) >= 0.5
                {
                    *d |= 1 << bit;
                }
            }
        }
        digits
    }

    /// The display as text: one character per digit, then `.` if its dot is lit.
    pub fn display(&mut self, now: u64) -> Display {
        Display(self.segments(now))
    }
}

/// The three digits' segments; formats as text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Display(pub [u8; 3]);

impl fmt::Display for Display {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for &d in &self.0 {
            write!(f, "{}", glyph(d & 0x7F))?;
            if d & 0x80 != 0 {
                write!(f, ".")?;
            }
        }
        Ok(())
    }
}

impl Display {
    /// Whether the display shows `text`: one character per digit, a `.` after a character for its
    /// dot. Letters that 1.07 draws alike (M and N, S and 5, O and 0) match either way.
    pub fn reads(&self, text: &str) -> bool {
        Display::of(text) == Some(*self)
    }

    /// The display that shows `text`, if the three digits can (see [`Display::reads`]).
    pub fn of(text: &str) -> Option<Display> {
        let mut digits = Vec::new();
        for ch in text.chars() {
            if ch == '.' {
                *digits.last_mut()? |= 0x80;
            } else {
                digits.push(segments_of(ch)?);
            }
        }
        Some(Display(digits.try_into().ok()?))
    }
}

/// The segments for `ch` in 1.07's font, as far as it is known.
fn segments_of(ch: char) -> Option<u8> {
    let ch = match ch {
        'N' => 'M',
        'S' => '5',
        'O' => '0',
        'I' => 'i',
        'o' => 'o',
        c if c.is_ascii_lowercase() && !"bcdhinortuy".contains(c) => c.to_ascii_uppercase(),
        c => c,
    };
    (0..=0x7F).find(|&s| glyph(s) == ch)
}

/// The character a 7-segment pattern shows (a = bit 0 … g = bit 6); `?` if none.
pub fn glyph(segments: u8) -> char {
    const FONT: [(u8, char); 41] = [
        (0x00, ' '),
        (0x3F, '0'),
        (0x06, '1'),
        (0x5B, '2'),
        (0x4F, '3'),
        (0x66, '4'),
        (0x6D, '5'),
        (0x7D, '6'),
        (0x07, '7'),
        (0x7F, '8'),
        (0x6F, '9'),
        (0x77, 'A'),
        (0x7C, 'b'),
        (0x39, 'C'),
        (0x58, 'c'),
        (0x5E, 'd'),
        (0x79, 'E'),
        (0x71, 'F'),
        (0x3D, 'G'),
        (0x76, 'H'),
        (0x74, 'h'),
        // 1.07's I, J and X (as in `Lib`, `EJC`, `SP-404SX`): its I is the lower right segment alone.
        (0x04, 'i'),
        (0x0E, 'J'),
        (0x38, 'L'),
        // 1.07 draws M and N alike.
        (0x37, 'M'),
        (0x54, 'n'),
        (0x5C, 'o'),
        (0x73, 'P'),
        (0x67, 'q'),
        (0x50, 'r'),
        (0x78, 't'),
        (0x3E, 'U'),
        (0x1C, 'u'),
        (0x6E, 'y'),
        (0x0F, 'X'),
        (0x40, '-'),
        (0x08, '_'),
        (0x01, '~'),
        // Step entry's ratchets: an upper circle, the same over a dash, and two dashes.
        (0x63, '°'),
        (0x6B, 'ō'),
        (0x48, '='),
    ];
    FONT.iter()
        .find(|&&(s, _)| s == segments)
        .map_or('?', |&(_, ch)| ch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_input_and_light_is_used_once() {
        let mut inputs: Vec<_> = BUTTONS.iter().map(|b| b.input).collect();
        inputs.sort();
        inputs.dedup();
        assert_eq!(inputs.len(), BUTTONS.len());
        let mut lights: Vec<_> = BUTTONS.iter().filter_map(|b| b.light).collect();
        let n = lights.len();
        lights.sort_by_key(|l| format!("{l:?}"));
        lights.dedup();
        assert_eq!(lights.len(), n);
    }

    #[test]
    fn key_matrix_and_pb1() {
        let mut p = Panel::new();
        p.press(button("9").unwrap());
        // Row 1: PE14 = 1, PE15 = 0, PB8 = 0; column 1.
        assert_eq!(p.port_e_inputs(0, 1 << 14), 1 << 9);
        assert_eq!(p.port_e_inputs(1 << 8, 1 << 14), 0);
        assert_eq!(p.port_b_inputs(), 2);
        p.press(button("TAP TEMPO").unwrap());
        assert_eq!(p.port_b_inputs(), 0);
    }

    #[test]
    fn serial_chains_shift_on_the_clock_and_latch_on_a_data_rise() {
        let mut p = Panel::new();
        let word: [u16; 2] = [0b1010_0000_0011, 0b0000_1111_0000];
        // As 1.07 sends them (0x0C0ADA00): data, clock up, data low (high after the last bit),
        // clock down.
        for bit in 0..12 {
            let line = |c: usize| if word[c] >> bit & 1 != 0 { 0 } else { 1 };
            let data = line(0) << 10 | line(1) << 11;
            let after = if bit == 11 { 3 << 10 } else { 0 };
            p.port_b(data);
            p.port_b(data | 1 << 9);
            p.port_b(after | 1 << 9);
            assert_eq!(p.chains, [0, 0], "not latched yet");
            p.port_b(after);
        }
        assert_eq!(p.chains, word);
        assert_eq!(p.light(0, Light::Chain { chain: 0, bit: 11 }), 1.0);
        assert_eq!(p.light(0, Light::Chain { chain: 1, bit: 0 }), 0.0);
    }

    #[test]
    fn matrix_brightness_is_the_share_of_the_scan() {
        let mut p = Panel::new();
        let step = WINDOW / 60;
        let mut now = 0;
        for i in 0..120 {
            let row = i % 6;
            // Row 0 shows "-" (segment g); row 4 has bit 3 on half the time.
            let data = match row {
                0 => 0x40,
                4 if i % 12 == 4 => 0x08,
                _ => 0,
            };
            p.port_f(now, (row as u16) << 1, data);
            now += step;
        }
        assert_eq!(p.light(now, Light::Matrix { row: 0, bit: 6 }), 1.0);
        let half = p.light(now, Light::Matrix { row: 4, bit: 3 });
        assert!((0.4..0.6).contains(&half), "{half}");
        assert_eq!(p.display(now).to_string(), "-  ");
    }

    #[test]
    fn glyphs() {
        assert_eq!(Display([0x06, 0xBF, 0x07]).to_string(), "10.7");
        assert_eq!(glyph(0x7F), '8');
        assert_eq!(glyph(0x2A), '?');
        assert!(Display([0x79, 0x37, 0x73]).reads("EMP"));
        assert!(Display([0x71, 0x37, 0x78]).reads("FMt"));
        assert!(Display([0x86, 0x3F, 0x07]).reads("1.07"));
        assert!(Display([0x40, 0x40, 0x40]).reads("---"));
        assert!(Display([0x79, 0x0E, 0x39]).reads("EJC"));
        assert_eq!(glyph(0x0F), 'X');
        assert!(!Display([0x40, 0x40, 0x40]).reads("--"));
    }
}
