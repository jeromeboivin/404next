//! The stuck `POL` note reported upstream (`firmware/docs/DEV_NOTES.md`, "Stuck POL note"): one note of a chord went on
//! after its key was up. Here chords are played under as much load as the emulator can make: in reverse, two octaves up,
//! on a long stereo source, by hand, by MIDI and by a pattern, over other pads, the drums and a resample, on a slow card.
//! Every key goes up and the pattern stops; then nothing may be left in 1.07's voice slots. The quick test has a few such
//! sessions; the search, `#[ignore]`d, has as many as `POL_SEEDS` says (`from..to`). Skipped without the stock file,
//! python3 or the SH cross compiler (see `common`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

mod common;
#[path = "common/render_kit.rs"]
mod render_kit;
use common::{Build, build};
use four0four_next_machine::Machine;
use four0four_next_machine::card::Card;
use four0four_next_machine::clock::ms;
use four0four_next_machine::midi::{note_off, note_on};
use four0four_next_machine::operate::{display, lit, wait};
use render_kit::*;

/// 1.07's twelve voice slots (`roland.h`, SLOTS): +12 the pad, +15 the list it is on, +22 the side, +23 the voice.
const SLOTS: u32 = 0x0CCB_7B14;
const PLAYING: u8 = 3;
/// The sample task's queue of blocks to make (`roland.h`, BLKQ): where it is written, where it is read.
const BLOCKS: u32 = 0x0C13_7930;

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }
    fn chance(&mut self, of: u64, n: u64) -> bool {
        self.below(n) < of
    }
}

/// What a session loads the machine with.
#[derive(Debug, Clone, Copy)]
struct Load {
    /// The source on A1: its length in seconds, GATE, LOOP, REVERSE, and the bank's octave.
    seconds: u64,
    gate: bool,
    looped: bool,
    reverse: bool,
    octave: u8,
    /// The card's delay for each block of data, in microseconds.
    card: u64,
    resample: bool,
    drums: bool,
    pattern: bool,
    /// Pads of other banks and notes by MIDI, played meanwhile.
    others: bool,
}

impl Load {
    fn of(r: &mut Rng) -> Load {
        let gate = r.chance(5, 6);
        Load {
            seconds: [4, 12, 20][r.below(3) as usize],
            gate,
            looped: gate && r.chance(4, 5),
            reverse: r.chance(4, 5),
            octave: if r.chance(4, 5) { 4 } else { 3 },
            card: [0, 300, 1500, 4000, 8000][r.below(5) as usize],
            resample: r.chance(3, 4),
            drums: r.chance(1, 2),
            pattern: r.chance(2, 3),
            others: r.chance(1, 2),
        }
    }
}

/// The card: the source on A1 with its bank `POL`, long and short pads on bank B, and pattern A1, two bars of chords of
/// the source over pads of bank B.
fn loaded(build: &Build, l: Load) -> Card {
    static SOUNDS: OnceLock<Mutex<Vec<(u64, four0four_next_pads::Audio)>>> = OnceLock::new();
    let long = |seconds: u64| {
        let mut made = SOUNDS.get_or_init(Mutex::default).lock().unwrap();
        if let Some((_, a)) = made.iter().find(|(s, _)| *s == seconds) {
            return a.clone();
        }
        let a = sound(seconds as u32, 220.0, seconds as f64, 2, 3000.0);
        made.push((seconds, a.clone()));
        a
    };
    let source = Sound {
        gate: l.gate,
        looped: l.looped,
        reverse: l.reverse,
        ..Sound::new("A1", long(l.seconds))
    };
    let held = |pad| Sound {
        gate: true,
        looped: true,
        ..Sound::new(pad, long(12))
    };
    let modified = Sound {
        modify: Some(1400),
        ..held("B2")
    };
    let short = Sound::new("B3", sound(9, 500.0, 0.3, 1, 3000.0));
    let mut card = card(build, &[source, held("B1"), modified, short], &[]);
    let info = card.read_file("ROLAND/SP-404SX/SMPL/PAD_INFO.BIN").unwrap();
    let mut chroma = [b"CHR1".as_slice(), &[0; 40]].concat();
    chroma[4..8].copy_from_slice(&[1, 4, 8 | l.octave, fingerprint(&info[..32])]);
    card.write_file("ROLAND/SP-404SX/SMPL/CHROMA.BIN", &chroma)
        .unwrap();
    // A chord of four on each beat and between, held for most of it; a pad of bank B on each beat.
    let mut records = Vec::new();
    for half in 0..16u8 {
        if half % 2 == 0 {
            records.push([0, 59 + half / 2 % 3, 0x40, 0, 100, 64, 0, 40]);
        }
        for (i, up) in [0u8, 4, 7, 11].into_iter().enumerate() {
            let next = if i == 3 { 48 } else { 0 };
            records.push([next, 72 + up + half % 5, 0x42, 0, 100, 64, 0, 44]);
        }
    }
    records.push([0, 0x8C, 0, 0, 0, 0, 0, 0]);
    records.push([0, 2, 0, 0, 0, 0, 0, 0]);
    put_records(&mut card, 1, &records);
    card
}

/// The slots in use: the pad (from 0), the list, the side and the voice of each.
fn slots(m: &Machine) -> Vec<(u32, u8, u8, u8)> {
    (0..12)
        .map(|i| SLOTS + 32 * i)
        .map(|s| {
            let byte = |o| m.bus.peek(s + o, 1).unwrap() as u8;
            (m.bus.peek(s + 12, 2).unwrap(), byte(15), byte(22), byte(23))
        })
        .filter(|s| s.1 != 0)
        .collect()
}

/// Watches the slots as time goes on: a stereo voice that keeps one side only, a slot that stays between playing and
/// free. Both were what upstream suspected.
#[derive(Default)]
struct Watch {
    alone: u32,
    leaving: u32,
    most: usize,
    alone_longest: u32,
    leaving_longest: u32,
}
impl Watch {
    fn wait(&mut self, m: &mut Machine, t: u64) {
        for _ in 0..t.div_ceil(5) {
            wait(m, ms(5)).unwrap();
            let s = slots(m);
            let playing: Vec<_> = s.iter().filter(|s| s.1 == PLAYING).collect();
            self.most = self.most.max(playing.len());
            // Every pad but B3 (mono) is stereo.
            let alone = playing.iter().any(|a| {
                a.0 != 14
                    && !playing
                        .iter()
                        .any(|b| (b.0, b.3) == (a.0, a.3) && a.2 != b.2)
            });
            let leaving = s.iter().any(|s| s.1 == 7 || s.1 == 8);
            self.alone = if alone { self.alone + 5 } else { 0 };
            self.leaving = if leaving { self.leaving + 5 } else { 0 };
            self.alone_longest = self.alone_longest.max(self.alone);
            self.leaving_longest = self.leaving_longest.max(self.leaving);
        }
    }
}

/// The session of this seed. What is wrong at its end, if anything, and what it was.
fn session(build: &Build, seed: u64) -> (Option<String>, String) {
    let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let l = Load::of(&mut r);
    let mut m = power(build, loaded(build, l));
    let mut w = Watch::default();
    wait(&mut m, ms(2500)).unwrap(); // the bank's cache fills
    m.bus.sdhi.latency = ms(1) * l.card / 1000;
    if l.drums {
        m.bus.knob(0, 0);
        holding(&mut m, "FUNC", &["SUB PAD"]);
        wait(&mut m, ms(1500)).unwrap();
        m.bus.knob(0, 716);
        until(&mut m, "drU", 1000);
        press(&mut m, &["REC"]);
        wait(&mut m, ms(500)).unwrap();
        press(&mut m, &["SUB PAD", "CANCEL", "CANCEL"]);
        wait(&mut m, ms(300)).unwrap();
    }
    if l.pattern {
        press(&mut m, &["PATTERN SELECT", "1", "PATTERN SELECT"]);
    }
    if l.resample {
        // Each screen in its time: with a pattern on the slowest card they come seconds late.
        press(&mut m, &["RESAMPLE", "BANK E/J"]);
        let mut started = false;
        for name in ["REC", "1", "REC"] {
            let before = display(&mut m);
            press(&mut m, &[name]);
            started = (0..50).any(|_| {
                w.wait(&mut m, 100);
                display(&mut m) != before
            });
        }
        if !started || !lit(&mut m, b("REC")) {
            return (Some("the resample didn't start".into()), format!("{l:?}"));
        }
        press(&mut m, &["BANK A/F"]);
    }
    // By hand and by MIDI: chords of up to twelve notes, let go together or one after the other, for some 12 s.
    let mut held: Vec<u8> = Vec::new();
    let mut by_midi: Vec<(u8, u8)> = Vec::new();
    let t0 = m.bus.now;
    let key = |n: u8| {
        b([
            "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12",
        ][n as usize])
    };
    while m.bus.now - t0 < ms(12_000) {
        let together = r.chance(1, 2);
        for _ in 0..3 + r.below(10) {
            let n = r.below(12) as u8;
            if !held.contains(&n) {
                m.bus.button(key(n), true);
                held.push(n);
            }
            if !together {
                let t = r.below(60);
                w.wait(&mut m, t);
            }
        }
        if l.others {
            for _ in 0..r.below(6) {
                let (ch, note) = if r.chance(1, 2) {
                    (5, 72 + r.below(24) as u8)
                } else {
                    (1, 59 + r.below(3) as u8)
                };
                m.bus.midi_in(&note_on(ch, note, 30 + r.below(98) as u8));
                by_midi.push((ch, note));
            }
        }
        let t = [20, 90, 400, 1500][r.below(4) as usize];
        w.wait(&mut m, t);
        let all = r.chance(2, 3);
        while !held.is_empty() && (all || r.chance(3, 4)) {
            let n = held.swap_remove(r.below(held.len() as u64) as usize);
            m.bus.button(key(n), false);
            if !together {
                let t = r.below(40);
                w.wait(&mut m, t);
            }
        }
        for (ch, note) in by_midi.drain(..) {
            m.bus.midi_in(&note_off(ch, note));
        }
        let t = r.below(150);
        w.wait(&mut m, t);
    }
    // Everything up, the pattern stopped, before or after the resample's end.
    for n in held.drain(..) {
        m.bus.button(key(n), false);
    }
    let first = r.chance(1, 2);
    if l.resample && first {
        press(&mut m, &["REC"]);
        w.wait(&mut m, 4000);
    }
    if l.pattern {
        press(&mut m, &["PATTERN SELECT", "1"]);
        w.wait(&mut m, 200);
        press(&mut m, &["PATTERN SELECT"]);
    }
    // Without GATE a note by hand goes on to the source's end by itself, at twice its speed or more.
    w.wait(&mut m, if l.gate { 1000 } else { 1000 + l.seconds * 500 });
    let in_use = |m: &Machine| {
        let mut s = slots(m);
        s.retain(|s| (1..=8).contains(&s.1));
        s
    };
    // Behind, or stuck? A machine that is only behind gets there: 1.07 makes notes and reads the card in one task.
    let mut late = 0;
    while !in_use(&m).is_empty() && late < 20_000 {
        w.wait(&mut m, 200);
        late += 200;
    }
    let left = in_use(&m);
    let told = format!(
        "seed {seed}: {l:?}; over {late} ms late; {} slots at most, one side alone {} ms, leaving {} ms; shows {}",
        w.most,
        w.alone_longest,
        w.leaving_longest,
        display(&mut m)
    );
    // Overloaded, or stuck? Blocks still wait to be made in the first case, and none in the second.
    let waiting =
        |m: &Machine| m.bus.peek(BLOCKS, 2).unwrap() != m.bus.peek(BLOCKS + 2, 2).unwrap();
    let busy = (0..10).all(|_| {
        w.wait(&mut m, 50);
        waiting(&m)
    });
    let wrong = if !left.is_empty() && busy {
        // The way out the guide gives: CTRL 2 to OFF in the chromatic menu.
        if l.resample && !first {
            press(&mut m, &["REC"]);
            w.wait(&mut m, 4000);
        }
        press(&mut m, &["BANK A/F"]);
        holding(&mut m, "FUNC", &["TIME/BPM"]);
        w.wait(&mut m, 500);
        let menu = display(&mut m).to_string();
        for at in [900, 500, 0] {
            m.bus.knob(1, at);
            w.wait(&mut m, 300);
        }
        let mut off = 0;
        while !in_use(&m).is_empty() && off < 20_000 {
            w.wait(&mut m, 200);
            off += 200;
        }
        let end = in_use(&m).len();
        Some(format!(
            "overloaded, {} slots; OFF (from {menu:?}, shows {}) leaves {end} after {off} ms",
            left.len(),
            display(&mut m)
        ))
    } else if !left.is_empty() {
        Some(format!("still there: {left:?}"))
    } else if w.alone_longest > 200 {
        Some("one side alone".into())
    } else if w.leaving_longest > 1000 {
        Some("a slot that isn't given back".into())
    } else {
        None
    };
    (wrong, told)
}

/// These sessions, `at_once` at a time. The ones that go wrong.
fn sessions(build: &Build, seeds: std::ops::Range<u64>, at_once: usize) -> Vec<String> {
    let next = AtomicU64::new(seeds.start);
    let wrong = Mutex::new(Vec::new());
    std::thread::scope(|t| {
        for _ in 0..at_once {
            t.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    if seed >= seeds.end {
                        return;
                    }
                    let (bad, told) = session(build, seed);
                    match bad {
                        Some(bad) => {
                            println!("WRONG {bad}: {told}");
                            wrong.lock().unwrap().push(format!("{bad}: {told}"));
                        }
                        None => println!("ok {told}"),
                    }
                }
            });
        }
    });
    wrong.into_inner().unwrap()
}

#[test]
fn no_note_is_left_after_chords_under_load() {
    let Some(build) = build() else { return };
    let wrong = sessions(build, 3..5, 2);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Sessions, 9 and 11, that 1.07's nested drains used to hold for good (`chr_fillbrk`): notes, REC and pads went unanswered until
/// power-off, because a voice's start waited for a queue that fast chords on a slow card never let run empty.
#[test]
fn fast_chords_on_a_slow_card_end_with_their_keys() {
    let Some(build) = build() else { return };
    let wrong = sessions(build, 9..12, 3);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
#[ignore = "a search of many minutes, by hand: POL_SEEDS=5..45 cargo test --release --test pol_load -- --ignored --nocapture"]
fn search_for_a_stuck_note() {
    let Some(build) = build() else { return };
    let seeds = std::env::var("POL_SEEDS").unwrap_or("5..45".into());
    let (from, to) = seeds.split_once("..").unwrap();
    let threads = std::env::var("POL_THREADS").map_or(4, |n| n.parse().unwrap());
    let wrong = sessions(build, from.parse().unwrap()..to.parse().unwrap(), threads);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A key held while the page changes: its note still stops when it goes up, in a `POL` bank and in a `MON` one.
#[test]
fn a_key_let_go_on_another_page_stops_its_note() {
    let Some(build) = build() else { return };
    let l = Load {
        seconds: 4,
        gate: true,
        looped: true,
        reverse: true,
        octave: 4,
        card: 0,
        resample: false,
        drums: false,
        pattern: false,
        others: false,
    };
    for poly in [true, false] {
        let mut card = loaded(build, l);
        let path = "ROLAND/SP-404SX/SMPL/CHROMA.BIN";
        let mut chroma = card.read_file(path).unwrap();
        chroma[6] = l.octave | if poly { 8 } else { 0 };
        card.write_file(path, &chroma).unwrap();
        let mut m = power(build, card);
        wait(&mut m, ms(2500)).unwrap();
        for other in ["PATTERN SELECT", "RESAMPLE", "MARK", "TIME/BPM"] {
            let mut m = m.clone();
            m.bus.button(b("5"), true);
            wait(&mut m, ms(300)).unwrap();
            assert_eq!(slots(&m).iter().filter(|s| s.1 == PLAYING).count(), 2);
            press(&mut m, &[other]);
            m.bus.button(b("5"), false);
            wait(&mut m, ms(500)).unwrap();
            m.bus.wsp.take_output();
            wait(&mut m, ms(200)).unwrap();
            let heard = m.bus.wsp.take_output().iter().any(|f| *f != [0, 0]);
            assert!(!heard, "poly {poly}, {other}: the note goes on");
        }
    }
}
