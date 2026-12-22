//! Pattern files: `ROLAND/SP-404SX/PTN/PTN000nn.BIN`, one for each pad in pattern mode (nn = 1 for
//! pad A1 … 120 for J12), as worked out in the emulator from patterns 1.07 records and plays.
//!
//! A file is a list of 8-byte records, then an end record and a trailer record:
//!
//! - byte 0: the ticks from this record to the next one (96 ticks to a quarter note);
//! - byte 1: the pad, as its MIDI note (47 for pad 1 of banks A and F … 106 for pad 12 of banks E
//!   and J), or 0x80 for a record that only takes up time, or 0x8C for the end;
//! - byte 2: the low four bits are the MIDI channel less one (0 for banks A–E, 1 for F–J); 1.07
//!   sets bit 6 on the hits it records;
//! - byte 3: 0; byte 4: the velocity; byte 5: the release velocity (64);
//! - bytes 6–7: how long the pad is held, in ticks, big-endian.
//!
//! The trailer's first big-endian word is the pattern's length in bars; its other words are 0.
//! The tempo is not in the file.

use std::fmt;

use crate::PadId;

/// Ticks in a quarter note.
pub const TICKS_PER_BEAT: u32 = 96;
/// Ticks in a 4/4 bar.
pub const TICKS_PER_BAR: u32 = 4 * TICKS_PER_BEAT;
/// The longest pattern 1.07 makes, in bars.
pub const MAX_BARS: u16 = 99;
/// The pattern files' folder, from the card's root.
pub const PATTERN_DIR: &str = "ROLAND/SP-404SX/PTN";
pub const RECORD: usize = 8;

const REST: u8 = 0x80;
const END: u8 = 0x8C;
/// The bit 1.07 sets in byte 2 of the hits it records.
const RECORDED: u8 = 0x40;
const RELEASE_VELOCITY: u8 = 0x40;
const FIRST_NOTE: u8 = 47;

/// A pad struck at a time in the pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    /// When, in ticks from the pattern's start.
    pub tick: u32,
    pub pad: PadId,
    /// 1 to 127.
    pub velocity: u8,
    /// How long the pad is held, in ticks.
    pub length: u16,
}

/// A pattern: its length and its hits in time order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    pub bars: u16,
    pub hits: Vec<Hit>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PatternError {
    /// The file stops before its end record and trailer.
    Truncated,
    /// A record names no pad: its offset in the file.
    BadRecord(usize),
    /// The trailer gives no bars, or more than 99.
    BadBars(u16),
    /// A hit is past the pattern's end, or its velocity is 0 or over 127.
    BadHit(Hit),
}

impl fmt::Display for PatternError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PatternError::Truncated => write!(f, "the pattern file stops before its end"),
            PatternError::BadRecord(at) => write!(f, "the record at byte {at} names no pad"),
            PatternError::BadBars(b) => write!(f, "a pattern of {b} bars (1 to {MAX_BARS})"),
            PatternError::BadHit(h) => write!(
                f,
                "a hit of {} at tick {} with velocity {} is outside the pattern",
                h.pad, h.tick, h.velocity
            ),
        }
    }
}

impl std::error::Error for PatternError {}

/// The length a hit written without one is given: a sixteenth note.
pub const DEFAULT_LENGTH: u16 = 24;

/// A hit written as text: `A1@1.2.3` (the pad, then bar, beat and sixteenth from 1) or `A1@120`
/// (in ticks), then `:24` for its length in ticks and `*100` for its velocity, either optional
/// (a sixteenth, 127). The flag says whether the length was given.
pub fn parse_hit(text: &str) -> Result<(Hit, bool), String> {
    let bad = || {
        format!("{text:?}: a hit is written `A1@1.1.1`, `A1@96`, then `:length` and `*velocity`")
    };
    let (pad, rest) = text.trim().split_once('@').ok_or_else(bad)?;
    let pad: PadId = pad.trim().parse().map_err(|e| format!("{text:?}: {e}"))?;
    let (rest, velocity) = match rest.split_once('*') {
        Some((r, v)) => (r, v.trim().parse::<u8>().map_err(|_| bad())?),
        None => (rest, 127),
    };
    let (at, length) = match rest.split_once(':') {
        Some((a, l)) => (a, Some(l.trim().parse::<u16>().map_err(|_| bad())?)),
        None => (rest, None),
    };
    let at = at.trim();
    let tick = if at.contains('.') {
        let n: Vec<u32> = at
            .split('.')
            .map(|x| x.parse().map_err(|_| bad()))
            .collect::<Result<_, _>>()?;
        match n[..] {
            [bar, beat @ 1..=4, step @ 1..=4] if bar >= 1 => {
                (bar - 1) * TICKS_PER_BAR
                    + (beat - 1) * TICKS_PER_BEAT
                    + (step - 1) * TICKS_PER_BEAT / 4
            }
            _ => return Err(bad()),
        }
    } else {
        at.parse().map_err(|_| bad())?
    };
    if !(1..=127).contains(&velocity) {
        return Err(format!("{text:?}: velocity from 1 to 127"));
    }
    let hit = Hit {
        tick,
        pad,
        velocity,
        length: length.unwrap_or(DEFAULT_LENGTH),
    };
    Ok((hit, length.is_some()))
}

impl fmt::Display for Hit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}@{}:{}*{}",
            self.pad, self.tick, self.length, self.velocity
        )
    }
}

/// The pad's MIDI note and channel less one, as a record holds them.
pub fn note(pad: PadId) -> (u8, u8) {
    let i = pad.index() as u8;
    (FIRST_NOTE + i % 60, i / 60)
}

/// The pad a record's note and channel name.
pub fn pad(note: u8, channel: u8) -> Option<PadId> {
    let i = note.checked_sub(FIRST_NOTE)?;
    (i < 60 && channel < 2)
        .then(|| PadId::from_index(usize::from(channel) * 60 + usize::from(i)))
        .flatten()
}

/// The file of the pattern on a pad in pattern mode, from the card's root.
pub fn pattern_path(pad: PadId) -> String {
    format!("{PATTERN_DIR}/PTN{:05}.BIN", pad.index() + 1)
}

impl Pattern {
    pub fn new(bars: u16) -> Pattern {
        Pattern {
            bars,
            hits: Vec::new(),
        }
    }

    pub fn ticks(&self) -> u32 {
        u32::from(self.bars) * TICKS_PER_BAR
    }

    /// The file 1.07 reads. Hits are written in time order.
    pub fn encode(&self) -> Result<Vec<u8>, PatternError> {
        if self.bars == 0 || self.bars > MAX_BARS {
            return Err(PatternError::BadBars(self.bars));
        }
        let mut hits = self.hits.clone();
        hits.sort_by_key(|h| (h.tick, h.pad.index()));
        if let Some(h) = hits
            .iter()
            .find(|h| h.tick >= self.ticks() || h.velocity == 0 || h.velocity > 127)
        {
            return Err(PatternError::BadHit(*h));
        }
        let mut out = Vec::with_capacity((hits.len() + 4) * RECORD);
        let rest = |out: &mut Vec<u8>, mut gap: u32| {
            while gap > 0 {
                let d = gap.min(255);
                out.extend_from_slice(&[d as u8, REST, 0, 0, 0, 0, 0, 0]);
                gap -= d;
            }
        };
        rest(&mut out, hits.first().map_or(self.ticks(), |h| h.tick));
        for (i, h) in hits.iter().enumerate() {
            let next = hits.get(i + 1).map_or(self.ticks(), |n| n.tick);
            let gap = next - h.tick;
            let (n, channel) = note(h.pad);
            let [hi, lo] = h.length.to_be_bytes();
            let d = gap.min(255);
            out.extend_from_slice(&[
                d as u8,
                n,
                RECORDED | channel,
                0,
                h.velocity,
                RELEASE_VELOCITY,
                hi,
                lo,
            ]);
            rest(&mut out, gap - d);
        }
        out.extend_from_slice(&[0, END, 0, 0, 0, 0, 0, 0]);
        let [hi, lo] = self.bars.to_be_bytes();
        out.extend_from_slice(&[hi, lo, 0, 0, 0, 0, 0, 0]);
        Ok(out)
    }

    pub fn decode(file: &[u8]) -> Result<Pattern, PatternError> {
        let mut tick = 0u32;
        let mut hits = Vec::new();
        for (i, r) in file.chunks(RECORD).enumerate() {
            if r.len() < RECORD {
                break;
            }
            match r[1] {
                END => {
                    let t = file
                        .get((i + 1) * RECORD..(i + 2) * RECORD)
                        .ok_or(PatternError::Truncated)?;
                    let bars = u16::from_be_bytes([t[0], t[1]]);
                    if bars == 0 || bars > MAX_BARS {
                        return Err(PatternError::BadBars(bars));
                    }
                    return Ok(Pattern { bars, hits });
                }
                REST => {}
                n => {
                    let pad = pad(n, r[2] & 15).ok_or(PatternError::BadRecord(i * RECORD))?;
                    hits.push(Hit {
                        tick,
                        pad,
                        velocity: r[4],
                        length: u16::from_be_bytes([r[6], r[7]]),
                    });
                }
            }
            tick += u32::from(r[0]);
        }
        Err(PatternError::Truncated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PadId {
        s.parse().unwrap()
    }

    fn hit(tick: u32, pad: &str) -> Hit {
        Hit {
            tick,
            pad: p(pad),
            velocity: 127,
            length: 24,
        }
    }

    #[test]
    fn pads_are_notes_on_two_channels() {
        assert_eq!(note(p("A1")), (47, 0));
        assert_eq!(note(p("E12")), (106, 0));
        assert_eq!(note(p("F1")), (47, 1));
        assert_eq!(note(p("J12")), (106, 1));
        for i in 0..120 {
            let id = PadId::from_index(i).unwrap();
            let (n, c) = note(id);
            assert_eq!(pad(n, c), Some(id));
        }
        assert_eq!(pad(46, 0), None);
        assert_eq!(pad(107, 0), None);
        assert_eq!(pad(47, 2), None);
    }

    #[test]
    fn hits_are_written_as_text() {
        assert_eq!(parse_hit("A1@1.1.1"), Ok((hit(0, "A1"), false)));
        assert_eq!(
            parse_hit(" f12 @ 2.3.4 "),
            Ok((hit(384 + 192 + 72, "F12"), false))
        );
        assert_eq!(
            parse_hit("A2@96:17*100"),
            Ok((
                Hit {
                    velocity: 100,
                    length: 17,
                    ..hit(96, "A2")
                },
                true
            ))
        );
        for bad in [
            "A1", "K1@0", "A1@1.5.1", "A1@0.1.1", "A1@1.1", "A1@0*0", "A1@0*200", "A1@x",
        ] {
            assert!(parse_hit(bad).is_err(), "{bad}");
        }
        assert_eq!(hit(96, "A2").to_string(), "A2@96:24*127");
    }

    #[test]
    fn files_are_numbered_from_a1() {
        assert_eq!(pattern_path(p("A1")), "ROLAND/SP-404SX/PTN/PTN00001.BIN");
        assert_eq!(pattern_path(p("E1")), "ROLAND/SP-404SX/PTN/PTN00049.BIN");
        assert_eq!(pattern_path(p("J12")), "ROLAND/SP-404SX/PTN/PTN00120.BIN");
    }

    #[test]
    fn an_empty_bar_is_rests_then_the_end() {
        let f = Pattern::new(1).encode().unwrap();
        // 384 ticks: 255 then 129.
        assert_eq!(f.len(), 4 * RECORD);
        assert_eq!(&f[0..2], &[255, REST]);
        assert_eq!(&f[8..10], &[129, REST]);
        assert_eq!(&f[16..18], &[0, END]);
        assert_eq!(&f[24..26], &[0, 1]);
        assert_eq!(Pattern::decode(&f).unwrap(), Pattern::new(1));
    }

    #[test]
    fn a_hit_holds_its_gap_to_the_next() {
        let mut pat = Pattern::new(1);
        pat.hits = vec![hit(96, "A2"), hit(0, "A1"), hit(192, "F1")];
        let f = pat.encode().unwrap();
        // A1 at 0, A2 at 96, F1 at 192 then 192 ticks to the end.
        assert_eq!(&f[0..8], &[96, 47, 0x40, 0, 127, 64, 0, 24]);
        assert_eq!(&f[8..16], &[96, 48, 0x40, 0, 127, 64, 0, 24]);
        assert_eq!(&f[16..24], &[192, 47, 0x41, 0, 127, 64, 0, 24]);
        assert_eq!(&f[24..26], &[0, END]);
        let back = Pattern::decode(&f).unwrap();
        pat.hits.sort_by_key(|h| (h.tick, h.pad.index()));
        assert_eq!(back, pat);
    }

    #[test]
    fn long_gaps_take_rests() {
        let mut pat = Pattern::new(4);
        pat.hits = vec![
            hit(1000, "C5"),
            Hit {
                velocity: 60,
                length: 400,
                ..hit(1535, "J12")
            },
        ];
        let f = pat.encode().unwrap();
        assert_eq!(&f[0..2], &[255, REST]);
        assert_eq!(Pattern::decode(&f).unwrap(), pat);
        // Records add up to the pattern's ticks.
        let total: u32 = f
            .chunks(RECORD)
            .take_while(|r| r[1] != END)
            .map(|r| u32::from(r[0]))
            .sum();
        assert_eq!(total, 4 * TICKS_PER_BAR);
    }

    #[test]
    fn hits_at_the_same_tick_have_no_gap() {
        let mut pat = Pattern::new(1);
        pat.hits = vec![hit(0, "A1"), hit(0, "A3")];
        let f = pat.encode().unwrap();
        assert_eq!(f[0], 0);
        assert_eq!(f[8], 255);
        assert_eq!(Pattern::decode(&f).unwrap(), pat);
    }

    #[test]
    fn bad_patterns_are_refused() {
        assert_eq!(Pattern::new(0).encode(), Err(PatternError::BadBars(0)));
        assert_eq!(Pattern::new(100).encode(), Err(PatternError::BadBars(100)));
        let mut pat = Pattern::new(1);
        pat.hits = vec![hit(384, "A1")];
        assert!(matches!(pat.encode(), Err(PatternError::BadHit(_))));
        pat.hits = vec![Hit {
            velocity: 0,
            ..hit(0, "A1")
        }];
        assert!(matches!(pat.encode(), Err(PatternError::BadHit(_))));
        let f = Pattern::new(1).encode().unwrap();
        assert_eq!(Pattern::decode(&f[..20]), Err(PatternError::Truncated));
        assert_eq!(Pattern::decode(&f[..24]), Err(PatternError::Truncated));
        let mut bad = f.clone();
        bad[1] = 20;
        assert_eq!(Pattern::decode(&bad), Err(PatternError::BadRecord(0)));
    }

    #[test]
    fn records_1_07_writes_are_read() {
        // As 1.07 writes a recording: a rest ending in 0xFF, byte 2 with bit 6 set.
        let mut f = vec![55, REST, 0, 0, 0, 0, 0, 0xFF];
        f.extend_from_slice(&[98, 47, 0x40, 0, 127, 64, 0, 17]);
        f.extend_from_slice(&[231, 48, 0x40, 0, 127, 64, 0, 17]);
        f.extend_from_slice(&[0, END, 0, 0, 0, 0, 0, 0]);
        f.extend_from_slice(&[0, 1, 0, 0, 0, 0, 0, 0]);
        let pat = Pattern::decode(&f).unwrap();
        assert_eq!(pat.hits.len(), 2);
        assert_eq!(
            pat.hits[1],
            Hit {
                tick: 153,
                pad: p("A2"),
                velocity: 127,
                length: 17
            }
        );
    }
}
