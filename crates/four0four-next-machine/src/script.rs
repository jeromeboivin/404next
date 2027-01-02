//! Scripted panel sessions (milestone step E10): what an SP-404's owner does with it, written down
//! in TOML so the flash gate can repeat it on every build. A script switches the SP-404 on with a
//! card in the slot, runs its steps in order and stops at the first one that fails, saying why.
//! Expectations are written in the script; nothing recorded from a firmware is compared.
//!
//! `tests/scripts/README.md` describes the format. In short:
//!
//! ```toml
//! name = "FUNC + pad 3 with an empty IMPORT folder shows EMP"
//! card = "sp404"     # sp404 (formatted by the build under test), pc or none
//!
//! [[step]]
//! until_display = "---"
//! within = "4s"
//!
//! [[step]]
//! hold = "FUNC"
//! ```

use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::Deserialize;
use toml::Spanned;

use crate::card::{Card, DEFAULT_SIZE};
use crate::clock::{CPU_HZ, ms};
use crate::machine::{Machine, Options};
use crate::operate::{display, format_card, lit, power_on, wait};
use crate::panel::{Button, Display, KNOBS, button};
use crate::timeline::Timeline;
use crate::wav;
use crate::wsp::RATE_1_07;
use four0four_next_pads::{Hit, PadId, Pads, Pattern, parse_hit, pattern_path};

/// How long `tap`, `hold`, `release` and `turn` take: long enough for the key scan, which
/// debounces over two 1 ms passes, and the knob scan to see them.
const ACTION: u64 = ms(100);
/// How often `until_display` looks at the display.
const LOOK: u64 = ms(10);
/// How long `expect_blinking` and `expect_steady` watch the LEDs: more than one blink of 1.07's.
const BLINK_WATCH: u64 = ms(1500);
/// How far `expect_sound`'s length may be off, in seconds.
const SOUND_SLACK: f64 = 0.02;

/// `within` when a step gives none.
const WITHIN: u64 = ms(5000);
/// Frames 1.07 may fade in or out at either end of a sample.
const FADE: usize = 128;
/// The default amplitude of a sound: twelve at once stay clear of clipping in the mix.
const AMPLITUDE: f64 = 2000.0;

/// What a `screenshot` step asks for.
#[derive(Debug, Clone)]
pub struct Shot {
    /// The image's name, without extension.
    pub name: String,
    /// Controls to mark in the image: button names, or `CTRL 1`–`CTRL 3`.
    pub mark: Vec<String>,
    /// The part of the panel to keep: `panel`, `display`, `buttons`, `pads` or `lower`.
    pub crop: String,
}

/// Saves a `screenshot` step's image. Without one the step only lets the machine run.
pub type Shooter<'a> = &'a (dyn Fn(&mut Machine, &Shot) -> Result<(), String> + Sync);

/// A script, checked and ready to run.
#[derive(Debug, Clone)]
pub struct Script {
    /// Where it came from, for messages: a file name.
    pub file: String,
    /// What it checks, for the report.
    pub name: String,
    card: Option<Source>,
    held: Vec<&'static Button>,
    /// Whether the effects are heard, or bypassed.
    effects: bool,
    sounds: BTreeMap<String, Sound>,
    /// Files put on the card before power-on: path, sound.
    files: Vec<(String, String)>,
    /// Pads given a sound before power-on, as a computer would put it there: pad, sound.
    pads: Vec<(PadId, String)>,
    /// The build's own files put on the card before power-on: path, the file's name next to the
    /// update file, and its bytes once [`Script::load_build_files`] found them.
    build_files: Vec<(String, String, Option<Vec<u8>>)>,
    /// Patterns put on the card before power-on: the pad in pattern mode, the pattern.
    patterns: Vec<(PadId, Pattern)>,
    steps: Vec<Step>,
}

/// Where a card comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    /// Formatted by the build under test, as its owner would.
    Sp404,
    /// Formatted on a computer: no SP-404 files.
    Pc,
    /// The card the last `remove_card` took out.
    Removed,
}

#[derive(Debug, Clone)]
struct Sound {
    /// At `rate`, 16-bit; the file holds them at `bits`.
    frames: Vec<[i16; 2]>,
    stereo: bool,
    rate: u32,
    bits: u16,
    aiff: bool,
}

#[derive(Debug, Clone)]
struct Step {
    /// The line of its `[[step]]`.
    line: usize,
    action: Action,
}

#[derive(Debug, Clone)]
enum Action {
    Tap(Vec<&'static Button>),
    Hold(Vec<&'static Button>),
    Release(Vec<&'static Button>),
    Turn {
        knob: usize,
        to: u16,
        /// How long it takes to get there; 0 at once.
        over: u64,
    },
    /// Names this time in the record of the session.
    Cue(String),
    InsertCard(Source),
    RemoveCard,
    PowerCycle(Vec<&'static Button>),
    Wait(u64),
    UntilDisplay {
        text: String,
        within: u64,
    },
    UntilEmpty {
        folder: String,
        within: u64,
    },
    ExpectDisplay(String),
    ExpectLit(Vec<&'static Button>),
    ExpectDark(Vec<&'static Button>),
    ExpectBlinking(Vec<&'static Button>),
    ExpectSteady(Vec<&'static Button>),
    LineIn {
        sound: String,
        after: u64,
    },
    Midi(Vec<u8>),
    Capture,
    ExpectPlays(String),
    ExpectSilence,
    ExpectSound(u64),
    ExpectPeak(f64, f64),
    ExpectSample {
        pad: String,
        sound: String,
        played: bool,
    },
    /// The pattern file of a pad in pattern mode: its bars and hits; a hit's length is checked
    /// only where it was written.
    ExpectPattern {
        pad: PadId,
        bars: u16,
        hits: Vec<(Hit, bool)>,
    },
    PutOnPad {
        pad: PadId,
        sound: String,
    },
    Screenshot(Shot),
}

fn names(bs: &[&Button]) -> String {
    match bs {
        [b] => format!("{:?}", b.name),
        _ => {
            let all: Vec<_> = bs.iter().map(|b| format!("{:?}", b.name)).collect();
            format!("[{}]", all.join(", "))
        }
    }
}

fn duration(t: u64) -> String {
    let secs = t as f64 / CPU_HZ as f64;
    if secs < 1.0 {
        format!("{}ms", (secs * 1000.0).round())
    } else {
        format!("{secs}s")
    }
}

fn source(s: Source) -> &'static str {
    match s {
        Source::Sp404 => "sp404",
        Source::Pc => "pc",
        Source::Removed => "removed",
    }
}

/// A step as the script writes it, for messages.
impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Action::Tap(bs) => write!(f, "tap = {}", names(bs)),
            Action::Hold(bs) => write!(f, "hold = {}", names(bs)),
            Action::Release(bs) => write!(f, "release = {}", names(bs)),
            Action::Turn { knob, to, .. } => write!(f, "turn = {:?}, to = {to}", KNOBS[*knob].0),
            Action::Cue(name) => write!(f, "cue = {name:?}"),
            Action::InsertCard(s) => write!(f, "insert_card = {:?}", source(*s)),
            Action::RemoveCard => write!(f, "remove_card = true"),
            Action::PowerCycle(held) if held.is_empty() => write!(f, "power_cycle = true"),
            Action::PowerCycle(held) => write!(f, "power_cycle = true, held = {}", names(held)),
            Action::Wait(t) => write!(f, "wait = {:?}", duration(*t)),
            Action::UntilDisplay { text, within } => {
                write!(
                    f,
                    "until_display = {text:?}, within = {:?}",
                    duration(*within)
                )
            }
            Action::UntilEmpty { folder, within } => {
                write!(
                    f,
                    "until_empty = {folder:?}, within = {:?}",
                    duration(*within)
                )
            }
            Action::ExpectDisplay(text) => write!(f, "expect_display = {text:?}"),
            Action::ExpectLit(bs) => write!(f, "expect_lit = {}", names(bs)),
            Action::ExpectDark(bs) => write!(f, "expect_dark = {}", names(bs)),
            Action::ExpectBlinking(bs) => write!(f, "expect_blinking = {}", names(bs)),
            Action::ExpectSteady(bs) => write!(f, "expect_steady = {}", names(bs)),
            Action::LineIn { sound, after } => {
                write!(f, "line_in = {sound:?}, after = {:?}", duration(*after))
            }
            Action::Midi(bytes) => {
                let all: Vec<_> = bytes.iter().map(|b| format!("0x{b:02X}")).collect();
                write!(f, "midi = [{}]", all.join(", "))
            }
            Action::Capture => write!(f, "capture = true"),
            Action::ExpectPlays(sound) => write!(f, "expect_plays = {sound:?}"),
            Action::ExpectSilence => write!(f, "expect_silence = true"),
            Action::ExpectSound(t) => write!(f, "expect_sound = {:?}", duration(*t)),
            Action::ExpectPeak(lo, hi) => write!(f, "expect_peak = [\"{lo} dB\", \"{hi} dB\"]"),
            Action::Screenshot(s) => write!(f, "screenshot = {:?}", s.name),
            Action::PutOnPad { pad, sound } => {
                write!(f, "put_on_pad = \"{pad}\", holds = {sound:?}")
            }
            Action::ExpectPattern { pad, bars, hits } => {
                write!(
                    f,
                    "expect_pattern = \"{pad}\", bars = {bars}, {} hits",
                    hits.len()
                )
            }
            Action::ExpectSample { pad, sound, played } => {
                write!(f, "expect_sample = {pad:?}, holds = {sound:?}")?;
                if *played {
                    write!(f, ", as_played = true")?;
                }
                Ok(())
            }
        }
    }
}

// The TOML as written. Unknown keys are errors, so a misspelt key cannot pass unnoticed.

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawScript {
    name: String,
    card: Option<String>,
    #[serde(default)]
    held: Vec<String>,
    #[serde(default)]
    effects: bool,
    #[serde(default)]
    sounds: BTreeMap<String, RawSound>,
    #[serde(default)]
    files: BTreeMap<String, String>,
    #[serde(default)]
    pads: BTreeMap<String, String>,
    #[serde(default)]
    build_files: BTreeMap<String, String>,
    #[serde(default)]
    patterns: BTreeMap<String, RawPattern>,
    step: Vec<Spanned<RawStep>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPattern {
    bars: u16,
    #[serde(default)]
    hits: Vec<String>,
}

fn hits(texts: &[String]) -> Result<Vec<(Hit, bool)>, String> {
    texts.iter().map(|t| parse_hit(t)).collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSound {
    tone: Option<f64>,
    #[serde(default)]
    noise: bool,
    /// A WAV file, by its path from the script's folder.
    file: Option<String>,
    seconds: Option<f64>,
    #[serde(default)]
    stereo: bool,
    amplitude: Option<f64>,
    rate: Option<u32>,
    bits: Option<u16>,
    #[serde(default)]
    aiff: bool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Names {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStep {
    tap: Option<Names>,
    hold: Option<Names>,
    release: Option<Names>,
    turn: Option<String>,
    to: Option<u16>,
    over: Option<String>,
    cue: Option<String>,
    insert_card: Option<String>,
    remove_card: Option<bool>,
    power_cycle: Option<bool>,
    held: Option<Names>,
    wait: Option<String>,
    until_display: Option<String>,
    until_empty: Option<String>,
    within: Option<String>,
    expect_display: Option<String>,
    expect_lit: Option<Names>,
    expect_dark: Option<Names>,
    expect_blinking: Option<Names>,
    expect_steady: Option<Names>,
    line_in: Option<String>,
    after: Option<String>,
    midi: Option<Vec<u8>>,
    capture: Option<bool>,
    expect_plays: Option<String>,
    expect_silence: Option<bool>,
    expect_sound: Option<String>,
    expect_peak: Option<Vec<String>>,
    expect_sample: Option<String>,
    put_on_pad: Option<String>,
    holds: Option<String>,
    as_played: Option<bool>,
    expect_pattern: Option<String>,
    bars: Option<u16>,
    hits: Option<Vec<String>>,
    screenshot: Option<String>,
    mark: Option<Names>,
    crop: Option<String>,
}

fn buttons(names: Names) -> Result<Vec<&'static Button>, String> {
    let list = match names {
        Names::One(n) => vec![n],
        Names::Many(ns) if ns.is_empty() => return Err("no button named".into()),
        Names::Many(ns) => ns,
    };
    list.iter()
        .map(|n| button(n).ok_or_else(|| format!("no button {n:?} on the panel")))
        .collect()
}

fn lights(names: Names) -> Result<Vec<&'static Button>, String> {
    let bs = buttons(names)?;
    match bs.iter().find(|b| b.light.is_none()) {
        Some(b) => Err(format!("{:?} has no LED", b.name)),
        None => Ok(bs),
    }
}

/// `"100ms"` or `"1.5s"`, in Iφ cycles.
/// A level such as "-20 dB", in dB of full scale.
fn parse_db(text: &str) -> Result<f64, String> {
    text.trim()
        .strip_suffix("dB")
        .and_then(|n| n.trim().parse::<f64>().ok())
        .ok_or_else(|| format!("{text:?} is not a level such as \"-20 dB\""))
}

fn parse_duration(text: &str) -> Result<u64, String> {
    let secs = if let Some(n) = text.strip_suffix("ms") {
        n.trim().parse::<f64>().map(|v| v / 1000.0)
    } else if let Some(n) = text.strip_suffix('s') {
        n.trim().parse::<f64>()
    } else {
        return Err(format!(
            "{text:?}: a duration is written \"100ms\" or \"1.5s\""
        ));
    };
    match secs {
        Ok(s) if (0.0..=600.0).contains(&s) => Ok((s * CPU_HZ as f64).round() as u64),
        _ => Err(format!("{text:?}: a duration from 0 to 600 s")),
    }
}

fn shown(text: String) -> Result<String, String> {
    match Display::of(&text) {
        Some(_) => Ok(text),
        None => Err(format!(
            "{text:?}: not something the three digits can show (one character a digit, a `.` \
             after a character for its dot)"
        )),
    }
}

fn card_source(text: &str, removed: bool) -> Result<Source, String> {
    match text {
        "sp404" => Ok(Source::Sp404),
        "pc" => Ok(Source::Pc),
        "removed" if removed => Ok(Source::Removed),
        _ if removed => Err(format!("card {text:?}: sp404, pc or removed")),
        _ => Err(format!("card {text:?}: sp404, pc or none")),
    }
}

fn yes(set: Option<bool>, key: &str) -> Result<(), String> {
    match set {
        Some(true) => Ok(()),
        _ => Err(format!("write `{key} = true`")),
    }
}

/// A pad as `C1`: its bank A–J and its number 1–12.
fn pad(text: &str) -> Result<String, String> {
    let mut chars = text.chars();
    let bank = chars.next().map(|c| c.to_ascii_uppercase());
    let number: Option<u32> = chars.as_str().parse().ok();
    match (bank, number) {
        (Some(b @ 'A'..='J'), Some(n @ 1..=12)) => Ok(format!("{b}{n}")),
        _ => Err(format!(
            "{text:?}: a pad is a bank A–J and a number 1–12, as \"C1\""
        )),
    }
}

impl RawStep {
    fn action(self, sounds: &BTreeMap<String, Sound>) -> Result<Action, String> {
        let actions = [
            ("tap", self.tap.is_some()),
            ("hold", self.hold.is_some()),
            ("release", self.release.is_some()),
            ("turn", self.turn.is_some()),
            ("cue", self.cue.is_some()),
            ("insert_card", self.insert_card.is_some()),
            ("remove_card", self.remove_card.is_some()),
            ("power_cycle", self.power_cycle.is_some()),
            ("wait", self.wait.is_some()),
            ("until_display", self.until_display.is_some()),
            ("until_empty", self.until_empty.is_some()),
            ("expect_display", self.expect_display.is_some()),
            ("expect_lit", self.expect_lit.is_some()),
            ("expect_dark", self.expect_dark.is_some()),
            ("expect_blinking", self.expect_blinking.is_some()),
            ("expect_steady", self.expect_steady.is_some()),
            ("line_in", self.line_in.is_some()),
            ("midi", self.midi.is_some()),
            ("capture", self.capture.is_some()),
            ("expect_plays", self.expect_plays.is_some()),
            ("expect_silence", self.expect_silence.is_some()),
            ("expect_sound", self.expect_sound.is_some()),
            ("expect_peak", self.expect_peak.is_some()),
            ("expect_sample", self.expect_sample.is_some()),
            ("put_on_pad", self.put_on_pad.is_some()),
            ("expect_pattern", self.expect_pattern.is_some()),
            ("screenshot", self.screenshot.is_some()),
        ];
        let given: Vec<&str> = actions.iter().filter(|a| a.1).map(|a| a.0).collect();
        let action = match given[..] {
            [one] => one,
            [] => return Err("a step needs an action, such as `tap` or `wait`".into()),
            _ => return Err(format!("one action a step, not {}", given.join(" and "))),
        };
        let modifiers = [
            ("to", self.to.is_some(), &["turn"][..]),
            ("over", self.over.is_some(), &["turn"]),
            ("held", self.held.is_some(), &["power_cycle"]),
            (
                "within",
                self.within.is_some(),
                &["until_display", "until_empty"],
            ),
            ("after", self.after.is_some(), &["line_in"]),
            (
                "holds",
                self.holds.is_some(),
                &["expect_sample", "put_on_pad"],
            ),
            ("as_played", self.as_played.is_some(), &["expect_sample"]),
            ("bars", self.bars.is_some(), &["expect_pattern"]),
            ("hits", self.hits.is_some(), &["expect_pattern"]),
            ("mark", self.mark.is_some(), &["screenshot"]),
            ("crop", self.crop.is_some(), &["screenshot"]),
        ];
        for (key, set, owners) in modifiers {
            if set && !owners.contains(&action) {
                return Err(format!("`{key}` goes with {}", owners.join(" or ")));
            }
        }
        let sound = |name: String| match sounds.contains_key(&name) {
            true => Ok(name),
            false => Err(format!("no sound {name:?} in [sounds]")),
        };
        // Line input and pads' samples are 44.1 kHz, 16-bit.
        let plain = |name: String, key: &str| {
            let name = sound(name)?;
            let s = &sounds[&name];
            match s.rate == RATE_1_07 && s.bits == 16 {
                true => Ok(name),
                false => Err(format!(
                    "`{key}` takes a sound at 44.1 kHz and 16 bits, not {name:?}"
                )),
            }
        };
        let within = |w: Option<String>| w.map_or(Ok(WITHIN), |w| parse_duration(&w));
        Ok(if let Some(name) = self.screenshot {
            let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
            if name.is_empty() || !name.chars().all(plain) {
                return Err(format!(
                    "{name:?}: a screenshot's name is letters, digits, - and _"
                ));
            }
            let mark = match self.mark {
                None => Vec::new(),
                Some(Names::One(n)) => vec![n],
                Some(Names::Many(ns)) => ns,
            };
            if let Some(n) = mark
                .iter()
                .find(|n| button(n).is_none() && !KNOBS.iter().any(|k| k.0.eq_ignore_ascii_case(n)))
            {
                return Err(format!("mark: no control {n:?} on the panel"));
            }
            let crop = self.crop.unwrap_or_else(|| "panel".into());
            if !["panel", "display", "buttons", "pads", "lower"].contains(&crop.as_str()) {
                return Err(format!(
                    "crop {crop:?}: panel, display, buttons, pads or lower"
                ));
            }
            Action::Screenshot(Shot { name, mark, crop })
        } else if let Some(n) = self.tap {
            Action::Tap(buttons(n)?)
        } else if let Some(n) = self.hold {
            Action::Hold(buttons(n)?)
        } else if let Some(n) = self.release {
            Action::Release(buttons(n)?)
        } else if let Some(name) = self.turn {
            let knob = KNOBS
                .iter()
                .position(|k| k.0.eq_ignore_ascii_case(&name))
                .ok_or_else(|| format!("no knob {name:?}: CTRL 1, CTRL 2 or CTRL 3"))?;
            let over = self.over.map_or(Ok(0), |t| parse_duration(&t))?;
            match self.to {
                Some(to @ 0..=1023) => Action::Turn { knob, to, over },
                _ => return Err("`turn` needs `to`, from 0 to 1023".into()),
            }
        } else if let Some(name) = self.cue {
            Action::Cue(name)
        } else if let Some(c) = self.insert_card {
            Action::InsertCard(card_source(&c, true)?)
        } else if self.remove_card.is_some() {
            yes(self.remove_card, "remove_card")?;
            Action::RemoveCard
        } else if self.power_cycle.is_some() {
            yes(self.power_cycle, "power_cycle")?;
            Action::PowerCycle(self.held.map_or(Ok(Vec::new()), buttons)?)
        } else if let Some(t) = self.wait {
            Action::Wait(parse_duration(&t)?)
        } else if let Some(text) = self.until_display {
            Action::UntilDisplay {
                text: shown(text)?,
                within: within(self.within)?,
            }
        } else if let Some(folder) = self.until_empty {
            Action::UntilEmpty {
                folder,
                within: within(self.within)?,
            }
        } else if let Some(text) = self.expect_display {
            Action::ExpectDisplay(shown(text)?)
        } else if let Some(n) = self.expect_lit {
            Action::ExpectLit(lights(n)?)
        } else if let Some(n) = self.expect_dark {
            Action::ExpectDark(lights(n)?)
        } else if let Some(n) = self.expect_blinking {
            Action::ExpectBlinking(lights(n)?)
        } else if let Some(n) = self.expect_steady {
            Action::ExpectSteady(lights(n)?)
        } else if let Some(name) = self.line_in {
            Action::LineIn {
                sound: plain(name, "line_in")?,
                after: self.after.map_or(Ok(0), |a| parse_duration(&a))?,
            }
        } else if let Some(bytes) = self.midi {
            if bytes.is_empty() {
                return Err("`midi` needs at least one byte".into());
            }
            Action::Midi(bytes)
        } else if self.capture.is_some() {
            yes(self.capture, "capture")?;
            Action::Capture
        } else if let Some(name) = self.expect_plays {
            let name = sound(name)?;
            let s = &sounds[&name];
            if s.rate != RATE_1_07 || s.bits == 8 {
                return Err(format!(
                    "`expect_plays` compares sounds at 44.1 kHz of 16 or 24 bits, not {name:?}; \
                     `expect_sound` checks the others"
                ));
            }
            Action::ExpectPlays(name)
        } else if self.expect_silence.is_some() {
            yes(self.expect_silence, "expect_silence")?;
            Action::ExpectSilence
        } else if let Some(t) = self.expect_sound {
            Action::ExpectSound(parse_duration(&t)?)
        } else if let Some(range) = self.expect_peak {
            let [lo, hi] = &range[..] else {
                return Err(
                    "`expect_peak` takes two levels, such as [\"-30 dB\", \"-20 dB\"]".into(),
                );
            };
            let (lo, hi) = (parse_db(lo)?, parse_db(hi)?);
            if lo > hi {
                return Err(format!("`expect_peak`: {lo} dB is above {hi} dB"));
            }
            Action::ExpectPeak(lo, hi)
        } else if let Some(p) = self.expect_sample {
            let name = self.holds.ok_or("`expect_sample` needs `holds`")?;
            Action::ExpectSample {
                pad: pad(&p)?,
                sound: plain(name, "holds")?,
                played: self.as_played.unwrap_or(false),
            }
        } else if let Some(p) = self.put_on_pad {
            let name = self.holds.ok_or("`put_on_pad` needs `holds`")?;
            Action::PutOnPad {
                pad: pad(&p)?.parse().map_err(|e| format!("{e}"))?,
                sound: sound(name)?,
            }
        } else if let Some(p) = self.expect_pattern {
            Action::ExpectPattern {
                pad: pad(&p)?.parse().map_err(|e| format!("{e}"))?,
                bars: self.bars.ok_or("`expect_pattern` needs `bars`")?,
                hits: hits(&self.hits.unwrap_or_default())?,
            }
        } else {
            unreachable!("one action was given")
        })
    }
}

impl Sound {
    /// As its file: WAV or AIFF, at its rate and bits.
    fn file(&self) -> Vec<u8> {
        let samples: Vec<i16> = if self.stereo {
            self.frames.as_flattened().to_vec()
        } else {
            self.frames.iter().map(|f| f[0]).collect()
        };
        let channels = if self.stereo { 2 } else { 1 };
        if self.aiff {
            wav::write_aiff(self.rate, channels, self.bits, &samples)
        } else {
            wav::write_bits(self.rate, channels, self.bits, &samples)
        }
    }
}

impl RawSound {
    /// `dir` is the script's folder.
    fn make(&self, dir: &Path) -> Result<Sound, String> {
        if let Some(file) = &self.file {
            let own = self.tone.is_some() || self.noise || self.seconds.is_some();
            if own || self.amplitude.is_some() || self.rate.is_some() || self.bits.is_some() {
                return Err("a `file` has its own length, level, rate and bits".into());
            }
            let path = dir.join(file);
            let sound = std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|b| wav::read(&b))
                .map_err(|e| format!("{}: {e}", path.display()))?;
            if sound.frames.len() <= 2 * FADE {
                return Err(format!("{}: too short", path.display()));
            }
            return Ok(Sound {
                frames: sound.frames,
                stereo: self.stereo,
                rate: sound.rate,
                bits: 16,
                aiff: self.aiff,
            });
        }
        let seconds = self.seconds.ok_or("`seconds` is missing")?;
        let rate = self.rate.unwrap_or(RATE_1_07);
        if !(8_000..=192_000).contains(&rate) {
            return Err("`rate`: from 8000 to 192000 Hz".into());
        }
        let bits = self.bits.unwrap_or(16);
        if ![8, 16, 24].contains(&bits) {
            return Err("`bits`: 8, 16 or 24".into());
        }
        let frames = (seconds * f64::from(rate)).round();
        if !(frames > 2.0 * FADE as f64 && seconds <= 60.0) {
            return Err(format!(
                "`seconds`: from {} ms to 60 s",
                2 * FADE * 1000 / 44_100 + 1
            ));
        }
        let amplitude = self.amplitude.unwrap_or(AMPLITUDE);
        if !(0.0..=32_767.0).contains(&amplitude) {
            return Err("`amplitude`: from 0 to 32767".into());
        }
        let frames = frames as usize;
        let frames = match (self.tone, self.noise) {
            (Some(hz), false) if hz > 0.0 && hz < f64::from(rate) / 2.0 => (0..frames)
                .map(|n| {
                    let v = (n as f64 * hz * TAU / f64::from(rate)).sin() * amplitude;
                    [
                        v as i16,
                        if self.stereo {
                            (v / 2.0) as i16
                        } else {
                            v as i16
                        },
                    ]
                })
                .collect(),
            (Some(_), false) => return Err("`tone`: a frequency in Hz below half the rate".into()),
            (None, true) => {
                let mut x: u32 = 1;
                let mut next = move || {
                    x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (f64::from((x >> 16) as u16 as i16) / 32_768.0 * amplitude) as i16
                };
                (0..frames)
                    .map(|_| {
                        let l = next();
                        [l, if self.stereo { next() } else { l }]
                    })
                    .collect()
            }
            _ => return Err("a sound is a `tone` (Hz), `noise = true` or a `file`".into()),
        };
        Ok(Sound {
            frames,
            stereo: self.stereo,
            rate,
            bits,
            aiff: self.aiff,
        })
    }
}

impl Script {
    /// Reads `text`, the script in `file`. The error gives the file, the line and the reason.
    pub fn parse(file: &str, text: &str) -> Result<Script, String> {
        let raw: RawScript = toml::from_str(text).map_err(|e| format!("{file}: {e}"))?;
        let line_at = |offset: usize| text[..offset.min(text.len())].matches('\n').count() + 1;
        let card = match raw.card.as_deref() {
            None => Some(Source::Sp404),
            Some("none") => None,
            Some(c) => Some(card_source(c, false).map_err(|e| format!("{file}: {e}"))?),
        };
        let held = buttons(Names::Many(raw.held.clone()))
            .or_else(|e| match raw.held.is_empty() {
                true => Ok(Vec::new()),
                false => Err(e),
            })
            .map_err(|e| format!("{file}: held: {e}"))?;
        let mut sounds = BTreeMap::new();
        let dir = Path::new(file).parent().unwrap_or(Path::new("."));
        for (name, s) in &raw.sounds {
            let sound = s
                .make(dir)
                .map_err(|e| format!("{file}: sound {name:?}: {e}"))?;
            sounds.insert(name.clone(), sound);
        }
        let mut files = Vec::new();
        for (path, sound) in raw.files {
            if !sounds.contains_key(&sound) {
                return Err(format!("{file}: files: no sound {sound:?} in [sounds]"));
            }
            if card.is_none() {
                return Err(format!("{file}: files: there is no card to put {path} on"));
            }
            files.push((path, sound));
        }
        let mut pads = Vec::new();
        for (p, sound) in raw.pads {
            if !sounds.contains_key(&sound) {
                return Err(format!("{file}: pads: no sound {sound:?} in [sounds]"));
            }
            if card != Some(Source::Sp404) {
                return Err(format!(
                    "{file}: pads: pads need a card the SP-404 formatted"
                ));
            }
            let id = pad(&p)
                .and_then(|p| p.parse::<PadId>().map_err(|e| e.to_string()))
                .map_err(|e| format!("{file}: pads: {e}"))?;
            pads.push((id, sound));
        }
        let mut build_files = Vec::new();
        for (path, name) in raw.build_files {
            if card.is_none() {
                return Err(format!(
                    "{file}: build_files: there is no card to put {path} on"
                ));
            }
            build_files.push((path, name, None));
        }
        let mut patterns = Vec::new();
        for (p, raw) in raw.patterns {
            if card != Some(Source::Sp404) {
                return Err(format!(
                    "{file}: patterns: patterns need a card the SP-404 formatted"
                ));
            }
            let id = pad(&p)
                .and_then(|p| p.parse::<PadId>().map_err(|e| e.to_string()))
                .map_err(|e| format!("{file}: patterns: {e}"))?;
            let pattern = Pattern {
                bars: raw.bars,
                hits: hits(&raw.hits)
                    .map_err(|e| format!("{file}: patterns: {id}: {e}"))?
                    .into_iter()
                    .map(|h| h.0)
                    .collect(),
            };
            pattern
                .encode()
                .map_err(|e| format!("{file}: patterns: {id}: {e}"))?;
            patterns.push((id, pattern));
        }
        let mut steps = Vec::new();
        for s in raw.step {
            let line = line_at(s.span().start);
            let action = s
                .into_inner()
                .action(&sounds)
                .map_err(|e| format!("{file}:{line}: {e}"))?;
            steps.push(Step { line, action });
        }
        Ok(Script {
            file: file.to_string(),
            name: raw.name,
            card,
            held,
            effects: raw.effects,
            sounds,
            files,
            pads,
            build_files,
            patterns,
            steps,
        })
    }

    /// Reads the build's files the script puts on the card: `read` gets a name from
    /// `build_files` and gives the file of that name next to the update file, if there is one.
    pub fn load_build_files(&mut self, read: impl Fn(&str) -> Option<Vec<u8>>) {
        for (_, name, bytes) in &mut self.build_files {
            *bytes = read(name);
        }
    }
}

/// Keeps the record of a session.
pub type Keeper<'a> = &'a (dyn Fn(&Script, &Timeline) -> Result<(), String> + Sync);

/// Runs scripts on one build. The card the build formats is made once and shared.
pub struct Runner<'a> {
    build: &'a [u8],
    shooter: Option<Shooter<'a>>,
    recorder: Option<Keeper<'a>>,
    sp404_card: OnceLock<Result<Card, String>>,
}

/// What a session keeps between steps besides the machine.
#[derive(Default)]
struct Session {
    removed: Option<Card>,
    /// What the WSP played since `capture`.
    captured: Option<Vec<[i16; 2]>>,
    underruns: u64,
}

fn secs(t: u64) -> String {
    format!("{:.2} s", t as f64 / CPU_HZ as f64)
}

/// The value 1.07 plays for sample value `s` from a pad at level 127, its default, with no
/// effects: its mixer scales by 127/1024 and the WSP stand-in by 8.
fn at_level_127(s: i16) -> i16 {
    ((i32::from(s) * 127) >> 10) as i16 * 8
}

fn find(whole: &[[i16; 2]], part: &[[i16; 2]]) -> Option<usize> {
    whole.windows(part.len()).position(|w| w == part)
}

impl<'a> Runner<'a> {
    pub fn new(build: &'a [u8]) -> Runner<'a> {
        Runner {
            build,
            shooter: None,
            recorder: None,
            sp404_card: OnceLock::new(),
        }
    }

    /// Saves the scripts' screenshots with `shooter`.
    pub fn shooter(mut self, shooter: Option<Shooter<'a>>) -> Runner<'a> {
        self.shooter = shooter;
        self
    }

    /// Records the sessions, and gives `keep` each one's record, whether it passed or not.
    pub fn recorder(mut self, keep: Option<Keeper<'a>>) -> Runner<'a> {
        self.recorder = keep;
        self
    }

    fn card(&self, source: Source) -> Result<Card, String> {
        let pc = || Card::formatted_on_pc(DEFAULT_SIZE).map_err(|e| format!("card: {e}"));
        match source {
            Source::Pc => pc(),
            Source::Sp404 => self
                .sp404_card
                .get_or_init(|| {
                    format_card(self.build, pc()?)
                        .map_err(|e| format!("the build could not format a card: {e}"))
                })
                .clone(),
            Source::Removed => Err("no card was removed".into()),
        }
    }

    /// Runs `script` from power-on. `Ok` says how long it took in machine time; `Err` gives the
    /// file, the line and the step that failed, and why.
    pub fn run(&self, script: &Script) -> Result<String, String> {
        let card = match script.card {
            Some(s) => {
                let mut card = self.card(s).map_err(|e| format!("{}: {e}", script.file))?;
                for (path, sound) in &script.files {
                    card.write_file(path, &script.sounds[sound].file())
                        .map_err(|e| format!("{}: files: {path}: {e}", script.file))?;
                }
                if !script.pads.is_empty() {
                    let mut pads =
                        Pads::open(&mut card).map_err(|e| format!("{}: pads: {e}", script.file))?;
                    for (id, sound) in &script.pads {
                        pads.import_file_bytes(*id, &script.sounds[sound].file())
                            .map_err(|e| format!("{}: pads: {id}: {e}", script.file))?;
                    }
                }
                for (path, name, bytes) in &script.build_files {
                    let bytes = bytes.as_ref().ok_or_else(|| {
                        format!(
                            "{}: build_files: the build has no {name} next to its update file",
                            script.file
                        )
                    })?;
                    card.write_file(path, bytes)
                        .map_err(|e| format!("{}: build_files: {path}: {e}", script.file))?;
                }
                for (id, pattern) in &script.patterns {
                    let file = pattern.encode().expect("checked when parsed");
                    card.write_file(&format!("/{}", pattern_path(*id)), &file)
                        .map_err(|e| format!("{}: patterns: {id}: {e}", script.file))?;
                }
                Some(card)
            }
            None => None,
        };
        let mut m = power_on(self.build, card, &script.held)
            .map_err(|e| format!("{}: {e}", script.file))?;
        m.bus.wsp.set_effects(script.effects);
        if self.recorder.is_some() {
            m.timeline = Some(Box::default());
            m.set_recording(false); // its hash and last steps, which nobody reads here
        }
        let mut m = Some(m);
        let result = self.steps(&mut m, script);
        if let (Some(keep), Some(t)) = (self.recorder, m.and_then(|m| m.timeline)) {
            keep(script, &t).map_err(|e| format!("{}: its record: {e}", script.file))?;
        }
        Ok(format!(
            "{} steps in {} of machine time",
            script.steps.len(),
            secs(result?)
        ))
    }

    /// Runs the steps on the machine in `on`, which a power cycle replaces; gives the machine time they took.
    fn steps(&self, on: &mut Option<Machine>, script: &Script) -> Result<u64, String> {
        let mut session = Session::default();
        let mut elapsed = 0;
        for s in &script.steps {
            let failed = |why: String| format!("{}:{}: {}: {why}", script.file, s.line, s.action);
            let m = on.as_mut().expect("a power cycle puts one back");
            if m.timeline.is_some() && matches!(s.action, Action::PowerCycle(_) | Action::Capture) {
                return Err(failed("not in a session that is recorded".into()));
            }
            if let Action::PowerCycle(held) = &s.action {
                if let Some(c) = &mut session.captured {
                    c.extend(m.bus.wsp.take_output());
                }
                elapsed += m.bus.now;
                let off = on.take().expect("it was there");
                let m = on.insert(
                    off.power_cycle(&Options::default())
                        .map_err(|e| failed(e.to_string()))?,
                );
                session.underruns = 0;
                for b in held {
                    m.bus.button(b, true);
                }
                wait(m, ACTION).map_err(failed)?;
            } else {
                self.step(m, &mut session, script, &s.action)
                    .map_err(failed)?;
            }
        }
        Ok(elapsed + on.as_ref().map_or(0, |m| m.bus.now))
    }

    fn step(
        &self,
        m: &mut Machine,
        session: &mut Session,
        script: &Script,
        action: &Action,
    ) -> Result<(), String> {
        match action {
            Action::Tap(bs) => {
                bs.iter().for_each(|b| m.bus.button(b, true));
                wait(m, ACTION)?;
                bs.iter().for_each(|b| m.bus.button(b, false));
                wait(m, ACTION)
            }
            Action::Hold(bs) => {
                bs.iter().for_each(|b| m.bus.button(b, true));
                wait(m, ACTION)
            }
            Action::Release(bs) => {
                bs.iter().for_each(|b| m.bus.button(b, false));
                wait(m, ACTION)
            }
            Action::Turn { knob, to, over } => {
                let from = f64::from(m.bus.adc.inputs[KNOBS[*knob].1]);
                for i in 1..=over / LOOK {
                    let part = i as f64 / (over / LOOK) as f64;
                    let eased = part * part * (3.0 - 2.0 * part);
                    m.bus.knob(
                        *knob,
                        (from + (f64::from(*to) - from) * eased).round() as u16,
                    );
                    wait(m, LOOK)?;
                }
                m.bus.knob(*knob, *to);
                wait(m, ACTION)
            }
            Action::Cue(name) => {
                let now = m.bus.now;
                if let Some(t) = &mut m.timeline {
                    t.cue(now, name);
                }
                Ok(())
            }
            Action::InsertCard(source) => {
                if m.bus.sdhi.card.is_some() {
                    return Err("a card is in the slot already".into());
                }
                let card = match source {
                    Source::Removed => session.removed.take().ok_or("no card was removed")?,
                    s => self.card(*s)?,
                };
                m.bus.sdhi.insert(card);
                Ok(())
            }
            Action::RemoveCard => {
                session.removed = Some(m.bus.sdhi.remove().ok_or("no card in the slot")?);
                Ok(())
            }
            Action::PutOnPad { pad, sound } => {
                // As a computer does it, with the card out of the SP-404.
                let card = session
                    .removed
                    .as_mut()
                    .ok_or("the card is in the slot: `remove_card` first")?;
                Pads::open(card)
                    .and_then(|mut p| p.import_file_bytes(*pad, &script.sounds[sound].file()))
                    .map_err(|e| format!("{pad}: {e}"))
            }
            Action::PowerCycle(_) => unreachable!("run() power cycles"),
            Action::Screenshot(shot) => match self.shooter {
                Some(save) => save(m, shot),
                None => Ok(()),
            },
            Action::Wait(t) => wait(m, *t),
            Action::UntilDisplay { text, within } => {
                let end = m.bus.now + within;
                let mut seen: Vec<Display> = Vec::new();
                loop {
                    let d = display(m);
                    if d.reads(text) {
                        return Ok(());
                    }
                    if seen.last() != Some(&d) {
                        seen.push(d);
                    }
                    if m.bus.now >= end {
                        // The last few, in order.
                        let from = seen.len().saturating_sub(12);
                        let texts: Vec<_> =
                            seen[from..].iter().map(|d| format!("\"{d}\"")).collect();
                        return Err(format!(
                            "not shown within {}; the display showed {}",
                            secs(*within),
                            texts.join(", ")
                        ));
                    }
                    wait(m, LOOK)?;
                }
            }
            Action::UntilEmpty { folder, within } => {
                let end = m.bus.now + within;
                loop {
                    let left = match m.bus.sdhi.card.as_mut() {
                        Some(c) => c.contents.list(folder).map(|f| f.len()),
                        None => return Err("no card in the slot".into()),
                    };
                    match left {
                        Ok(0) => return Ok(()),
                        Ok(n) if m.bus.now >= end => {
                            return Err(format!("{n} entries left after {}", secs(*within)));
                        }
                        Err(e) if m.bus.now >= end => return Err(format!("{folder}: {e}")),
                        _ => wait(m, ACTION)?,
                    }
                }
            }
            Action::ExpectDisplay(text) => {
                let d = display(m);
                match d.reads(text) {
                    true => Ok(()),
                    false => Err(format!("the display shows \"{d}\"")),
                }
            }
            Action::ExpectLit(bs) => match bs.iter().find(|b| !lit(m, b)) {
                Some(b) => Err(format!("{:?} is dark", b.name)),
                None => Ok(()),
            },
            Action::ExpectDark(bs) => match bs.iter().find(|b| lit(m, b)) {
                Some(b) => Err(format!("{:?} is lit", b.name)),
                None => Ok(()),
            },
            Action::ExpectBlinking(bs) | Action::ExpectSteady(bs) => {
                // How often each was seen lit, and dark.
                let mut seen = vec![(0u32, 0u32); bs.len()];
                let end = m.bus.now + BLINK_WATCH;
                while m.bus.now < end {
                    wait(m, LOOK)?;
                    for (b, (on, off)) in bs.iter().zip(&mut seen) {
                        if lit(m, b) {
                            *on += 1;
                        } else {
                            *off += 1;
                        }
                    }
                }
                let blinking = matches!(action, Action::ExpectBlinking(_));
                let wrong = bs.iter().zip(seen).find(|&(_, (on, off))| {
                    if blinking {
                        on == 0 || off == 0
                    } else {
                        off > 0
                    }
                });
                match wrong {
                    None => Ok(()),
                    Some((b, (on, off))) => {
                        let how = match (on, off) {
                            (_, 0) => "steadily lit",
                            (0, _) => "dark",
                            _ => "blinking",
                        };
                        Err(format!("{:?} is {how}", b.name))
                    }
                }
            }
            Action::LineIn { sound, after } => {
                let at = m.bus.now + after;
                m.bus
                    .wsp
                    .line_in_at(at, script.sounds[sound].frames.iter().copied());
                Ok(())
            }
            Action::Midi(bytes) => {
                m.bus.midi_in(bytes);
                Ok(())
            }
            Action::Capture => {
                m.bus.wsp.take_output();
                session.captured = Some(Vec::new());
                session.underruns = m.bus.wsp.stats.underruns;
                Ok(())
            }
            Action::ExpectPlays(sound) => {
                let captured = session
                    .captured
                    .as_mut()
                    .ok_or("no `capture` step before")?;
                captured.extend(m.bus.wsp.take_output());
                let dropouts = m.bus.wsp.stats.underruns - session.underruns;
                if dropouts > 0 {
                    return Err(format!("{dropouts} dropouts since the capture"));
                }
                let frames = &script.sounds[sound].frames;
                let want: Vec<[i16; 2]> = frames[FADE..frames.len() - FADE]
                    .iter()
                    .map(|f| [at_level_127(f[0]), at_level_127(f[1])])
                    .collect();
                match find(captured, &want) {
                    Some(_) => Ok(()),
                    None => Err(format!(
                        "not in the {:.2} s played since the capture",
                        captured.len() as f64 / f64::from(RATE_1_07)
                    )),
                }
            }
            Action::ExpectSilence => {
                let captured = session
                    .captured
                    .as_mut()
                    .ok_or("no `capture` step before")?;
                captured.extend(m.bus.wsp.take_output());
                match captured.iter().position(|f| *f != [0, 0]) {
                    None => Ok(()),
                    Some(i) => Err(format!(
                        "sound at {:.3} s since the capture",
                        i as f64 / f64::from(RATE_1_07)
                    )),
                }
            }
            Action::ExpectSound(t) => {
                let captured = session
                    .captured
                    .as_mut()
                    .ok_or("no `capture` step before")?;
                captured.extend(m.bus.wsp.take_output());
                let dropouts = m.bus.wsp.stats.underruns - session.underruns;
                if dropouts > 0 {
                    return Err(format!("{dropouts} dropouts since the capture"));
                }
                let first = captured.iter().position(|f| *f != [0, 0]);
                let last = captured.iter().rposition(|f| *f != [0, 0]);
                let want = *t as f64 / CPU_HZ as f64;
                match first.zip(last) {
                    None => Err("silence since the capture".into()),
                    Some((a, z)) => {
                        let got = (z + 1 - a) as f64 / f64::from(RATE_1_07);
                        if (got - want).abs() <= SOUND_SLACK {
                            Ok(())
                        } else {
                            Err(format!("sound for {got:.3} s since the capture"))
                        }
                    }
                }
            }
            Action::ExpectPeak(lo, hi) => {
                let captured = session
                    .captured
                    .as_mut()
                    .ok_or("no `capture` step before")?;
                captured.extend(m.bus.wsp.take_output());
                let dropouts = m.bus.wsp.stats.underruns - session.underruns;
                if dropouts > 0 {
                    return Err(format!("{dropouts} dropouts since the capture"));
                }
                let peak = captured
                    .iter()
                    .flat_map(|f| f.iter())
                    .map(|&v| i32::from(v).unsigned_abs())
                    .max()
                    .unwrap_or(0);
                let db = 20.0 * (f64::from(peak) / 32768.0).log10();
                if (*lo..=*hi).contains(&db) {
                    Ok(())
                } else if peak == 0 {
                    Err("silence since the capture".into())
                } else {
                    Err(format!("the peak since the capture is {db:.1} dB"))
                }
            }
            Action::ExpectPattern { pad, bars, hits } => {
                let card = &mut m
                    .bus
                    .sdhi
                    .card
                    .as_mut()
                    .ok_or("no card in the slot")?
                    .contents;
                let path = format!("/{}", pattern_path(*pad));
                let file = card
                    .read_file(&path)
                    .map_err(|_| format!("no {path} on the card"))?;
                let got = Pattern::decode(&file).map_err(|e| format!("{path}: {e}"))?;
                let mut want = hits.clone();
                want.sort_by_key(|(h, _)| (h.tick, h.pad.index()));
                let mut have = got.hits.clone();
                have.sort_by_key(|h| (h.tick, h.pad.index()));
                let same = have.len() == want.len()
                    && have.iter().zip(&want).all(|(h, (w, length))| {
                        h.tick == w.tick
                            && h.pad == w.pad
                            && h.velocity == w.velocity
                            && (!length || h.length == w.length)
                    });
                if got.bars != *bars || !same {
                    let list = |hs: Vec<String>| hs.join(" ");
                    return Err(format!(
                        "{path} holds {} bars: {}; expected {bars} bars: {}",
                        got.bars,
                        list(have.iter().map(Hit::to_string).collect()),
                        list(want.iter().map(|w| w.0.to_string()).collect()),
                    ));
                }
                Ok(())
            }
            Action::ExpectSample { pad, sound, played } => {
                let card = &mut m
                    .bus
                    .sdhi
                    .card
                    .as_mut()
                    .ok_or("no card in the slot")?
                    .contents;
                let (bank, number) = pad.split_at(1);
                let stem = format!("/ROLAND/SP-404SX/SMPL/{bank}{number:0>7}");
                let frames = match card.read_file(&format!("{stem}.WAV")) {
                    Ok(f) => wav::read(&f).map(|s| s.frames),
                    Err(_) => match card.read_file(&format!("{stem}.AIF")) {
                        Ok(f) => wav::read_aiff(&f),
                        Err(_) => return Err(format!("no {stem}.WAV or .AIF on the card")),
                    },
                }?;
                let sound_frames = &script.sounds[sound].frames;
                let want: Vec<[i16; 2]> = match played {
                    // A resample records the sound as a pad at level 127 plays it, without the fades.
                    true => sound_frames[FADE..sound_frames.len() - FADE]
                        .iter()
                        .map(|f| [at_level_127(f[0]), at_level_127(f[1])])
                        .collect(),
                    false => sound_frames.clone(),
                };
                match find(&frames, &want) {
                    Some(_) => Ok(()),
                    None => Err(format!("the pad's sample does not hold {sound:?}")),
                }
            }
        }
    }
}

/// Runs `scripts` on `build`, as many at once as the host has cores; the results are in the
/// order of `scripts`.
pub fn run_all<'a>(
    build: &'a [u8],
    scripts: &[Script],
    shooter: Option<Shooter<'a>>,
    recorder: Option<Keeper<'a>>,
) -> Vec<Result<String, String>> {
    let runner = Runner::new(build).shooter(shooter).recorder(recorder);
    let next = AtomicUsize::new(0);
    let results = Mutex::new(vec![None; scripts.len()]);
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(scripts.len());
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(script) = scripts.get(i) else { break };
                    let result = runner.run(script);
                    results.lock().unwrap()[i] = Some(result);
                }
            });
        }
    });
    results
        .into_inner()
        .unwrap()
        .into_iter()
        .map(|r| r.unwrap_or_else(|| Err("not run".into())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn error(text: &str) -> String {
        Script::parse("t.toml", text).unwrap_err()
    }

    #[test]
    fn a_script_reads_into_its_steps() {
        let s = Script::parse(
            "t.toml",
            r#"
name = "all"
card = "pc"
held = ["MARK"]
effects = true

[sounds.tone]
tone = 330.0
seconds = 0.5

[sounds.noise]
noise = true
stereo = true
seconds = 1

[files]
"/ROLAND/IMPORT/T.WAV" = "tone"

[[step]]
until_display = "P.oF"
within = "4s"

[[step]]
tap = ["1", "bank c/h"]

[[step]]
turn = "CTRL 3"
to = 1023

[[step]]
midi = [0x90, 47, 100]

[[step]]
expect_sample = "c1"
holds = "noise"
"#,
        )
        .unwrap();
        assert_eq!(
            (s.name.as_str(), s.card, s.held.len()),
            ("all", Some(Source::Pc), 1)
        );
        assert!(
            s.effects
                && !Script::parse("t.toml", "name = \"x\"\nstep = []")
                    .unwrap()
                    .effects
        );
        assert_eq!(s.sounds["tone"].frames.len(), 22_050);
        assert_eq!(
            s.files,
            [("/ROLAND/IMPORT/T.WAV".to_string(), "tone".to_string())]
        );
        assert_ne!(
            s.sounds["noise"].frames[0][0],
            s.sounds["noise"].frames[0][1]
        );
        let steps: Vec<_> = s
            .steps
            .iter()
            .map(|s| (s.line, s.action.to_string()))
            .collect();
        assert_eq!(
            steps,
            [
                (19, r#"until_display = "P.oF", within = "4s""#.into()),
                (23, r#"tap = ["1", "BANK C/H"]"#.into()),
                (26, r#"turn = "CTRL 3", to = 1023"#.into()),
                (30, "midi = [0x90, 0x2F, 0x64]".into()),
                (33, r#"expect_sample = "C1", holds = "noise""#.into()),
            ]
        );
    }

    #[test]
    fn mistakes_are_reported_with_their_line() {
        let head = "name = \"x\"\n\n[[step]]\n";
        assert!(error(&format!("{head}tap = \"FUN\"\n")).contains("t.toml:3: no button \"FUN\""));
        assert!(error(&format!("{head}tap = \"1\"\nwait = \"1s\"\n")).contains("not tap and wait"));
        assert!(
            error(&format!("{head}wait = \"-1s\"\n"))
                .contains("t.toml:3: \"-1s\": a duration from 0")
        );
        assert!(error(&format!("{head}wait = \"2min\"\n")).contains("a duration is written"));
        assert!(error(&format!("{head}until_display = \"EMPTY\"\n")).contains("three digits"));
        assert!(error(&format!("{head}expect_lit = \"CTRL 1\"\n")).contains("no button"));
        assert!(error(&format!("{head}expect_plays = \"x\"\n")).contains("no sound \"x\""));
        assert!(error(&format!("{head}tap = \"1\"\nwithin = \"1s\"\n")).contains("goes with"));
        assert!(error(&format!("{head}tapp = \"1\"\n")).contains("unknown field"));
        assert!(error(&format!("{head}remove_card = false\n")).contains("remove_card = true"));
        assert!(error(&format!("{head}expect_sample = \"K1\"\nholds = \"x\"\n")).contains("A–J"));
        assert!(error("name = \"x\"\ncard = \"sd\"\n[[step]]\nwait = \"1s\"\n").contains("none"));
        assert!(error("name = \"x\"\n").contains("missing field `step`"));
        assert!(
            error("name = \"x\"\ncard = \"none\"\n[build_files]\n\"/A.BIN\" = \"A.BIN\"\n[[step]]\nwait = \"1s\"\n")
                .contains("build_files: there is no card to put /A.BIN on")
        );
    }

    #[test]
    fn patterns_are_read_and_checked() {
        let head =
            "name = \"x\"\n[patterns.f2]\nbars = 2\nhits = [\"A1@1.1.1\", \"J12@2.4.4:12*90\"]\n";
        let s = Script::parse(
            "t.toml",
            &format!("{head}[[step]]\nexpect_pattern = \"F2\"\nbars = 2\n"),
        )
        .unwrap();
        assert_eq!(s.patterns.len(), 1);
        let (pad, p) = &s.patterns[0];
        assert_eq!(pad.to_string(), "F2");
        assert_eq!(p.bars, 2);
        assert_eq!(p.hits[1].tick, 384 + 3 * 96 + 72);
        assert_eq!((p.hits[1].length, p.hits[1].velocity), (12, 90));
        assert!(
            matches!(&s.steps[0].action, Action::ExpectPattern { bars: 2, hits, .. } if hits.is_empty())
        );
        assert!(
            error("name = \"x\"\n[patterns.A1]\nbars = 0\n[[step]]\nwait = \"1s\"\n")
                .contains("bars")
        );
        assert!(error("name = \"x\"\n[patterns.A1]\nbars = 1\nhits = [\"A1@2.1.1\"]\n[[step]]\nwait = \"1s\"\n").contains("outside"));
        assert!(
            error(
                "name = \"x\"\ncard = \"pc\"\n[patterns.A1]\nbars = 1\n[[step]]\nwait = \"1s\"\n"
            )
            .contains("SP-404 formatted")
        );
        assert!(
            error("name = \"x\"\n[[step]]\nexpect_pattern = \"A1\"\n").contains("needs `bars`")
        );
        assert!(
            error("name = \"x\"\n[[step]]\nwait = \"1s\"\nbars = 1\n")
                .contains("goes with expect_pattern")
        );
    }

    #[test]
    fn build_files_are_read_by_name() {
        let text = "name = \"x\"\n[build_files]\n\"/404NEXT/A.BIN\" = \"A.BIN\"\n[[step]]\nwait = \"1s\"\n";
        let mut s = Script::parse("t.toml", text).unwrap();
        assert_eq!(
            s.build_files,
            [("/404NEXT/A.BIN".into(), "A.BIN".into(), None)]
        );
        s.load_build_files(|name| (name == "A.BIN").then(|| vec![1, 2]));
        assert_eq!(s.build_files[0].2, Some(vec![1, 2]));
    }

    #[test]
    fn a_sound_can_be_a_file_and_a_turn_can_take_time() {
        let dir = std::env::temp_dir().join(format!("script-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let samples: Vec<i16> = (0..600).collect();
        std::fs::write(dir.join("beat.wav"), wav::write(44_100, 1, &samples)).unwrap();
        let file = dir.join("s.toml");
        let read = |more: &str| {
            let text = format!(
                "name = \"x\"\nstep = [{{ turn = \"CTRL 3\", to = 5, over = \"1s\" }}, {{ cue = \"here\" }}]\n\
                 [sounds.beat]\nfile = \"beat.wav\"\n{more}"
            );
            Script::parse(file.to_str().unwrap(), &text)
        };
        let s = read("").unwrap();
        assert_eq!(s.sounds["beat"].frames.len(), 600);
        assert_eq!(s.sounds["beat"].frames[7], [7, 7]);
        assert!(matches!(s.steps[0].action, Action::Turn { over, .. } if over == ms(1000)));
        assert!(matches!(&s.steps[1].action, Action::Cue(name) if name == "here"));
        assert!(
            read("seconds = 1.0\n")
                .unwrap_err()
                .contains("its own length")
        );
        assert!(
            read("[sounds.no]\nfile = \"no.wav\"\n")
                .unwrap_err()
                .contains("no.wav")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("100ms"), Ok(ms(100)));
        assert_eq!(parse_duration("1.5s"), Ok(ms(1500)));
        assert_eq!(duration(ms(1500)), "1.5s");
        assert_eq!(duration(ms(100)), "100ms");
    }

    #[test]
    fn levels() {
        assert_eq!(parse_db("-20 dB"), Ok(-20.0));
        assert_eq!(parse_db("-6.5dB"), Ok(-6.5));
        assert!(parse_db("-20").is_err());
    }
}
