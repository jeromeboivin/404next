//! The pattern render (see `render.rs`) where something else is going on: a slow card, a full one, a pattern playing, the
//! drums, the sidechain, MIDI, and pads that clip. Skipped without the stock file, python3 or the SH cross compiler.

use std::sync::{Mutex, OnceLock};

mod common;
#[path = "common/render_kit.rs"]
mod render_kit;
use common::{Build, build};
use four0four_next_machine::Machine;
use four0four_next_machine::card::Card;
use four0four_next_machine::clock::ms;
use four0four_next_machine::midi::{note_off, note_on};
use four0four_next_machine::operate::{display, wait};
use render_kit::*;

/// Streamed sounds (their heads in memory are about 0.7 s long), a pad struck again while it sounds, notes together.
const HITS: [&str; 7] = [
    "A1@1.1.1", "A2@1.1.3", "A1@1.2.1", "A3@1.2.1", "A1@1.2.3", "A2@1.3.1", "A3@1.4.3",
];

fn sounds() -> Vec<Sound<'static>> {
    let s = |pad, seed, seconds| {
        Sound::new(
            pad,
            sound(seed, 100.0 * f64::from(seed), seconds, 2, 5000.0),
        )
    };
    vec![s("A1", 1, 1.5), s("A2", 2, 2.2), s("A3", 3, 0.4)]
}

/// A sixteenth apart, all through its two bars.
const BUSY: [&str; 8] = [
    "A3@1.1.1", "A1@1.1.3", "A2@1.2.1", "A3@1.3.1", "A1@1.4.1", "A2@2.1.1", "A1@2.2.3", "A3@2.4.1",
];

fn kit(build: &Build) -> Card {
    card(build, &sounds(), &[(1, &HITS), (2, &BUSY)])
}

/// Switched on with it, once for all the tests.
fn on(build: &Build) -> Machine {
    static M: OnceLock<Mutex<Machine>> = OnceLock::new();
    let m = M.get_or_init(|| Mutex::new(power(build, kit(build))));
    m.lock().unwrap().clone()
}

/// The last REC, then to the end of it: what the display showed at last, the time taken and the least heap free.
fn go(m: &mut Machine) -> (String, f64, u32) {
    let t0 = m.bus.now;
    let mut free = u32::MAX;
    press(m, &["REC"]);
    loop {
        wait(m, ms(20)).unwrap();
        free = free.min(heap_free(m));
        let d = display(m).to_string().to_lowercase();
        if ["don", "ful", "ejc", "err"].contains(&d.as_str()) {
            return (d, (m.bus.now - t0) as f64 / ms(1000) as f64, free);
        }
        assert!(m.bus.now - t0 < ms(60_000), "never over: {d}");
    }
}

/// A card that takes its time changes nothing, the start included: not at any phase of the audio interrupt either.
#[test]
fn a_slow_card_changes_nothing() {
    let Some(build) = build() else { return };
    let mut m = on(build);
    let mut slow = m.clone();
    let fast = rendered(&mut m, 1, 1, "B1");
    for (i, (micros, phase)) in [(300, 0), (1500, 137), (6000, 411)].into_iter().enumerate() {
        slow.bus.sdhi.latency = ms(1) * micros / 1000;
        wait(&mut slow, ms(1) * phase / 1000).unwrap();
        let v = rendered(&mut slow, 1, 1, &format!("B{}", i + 1));
        let n = fast.len();
        assert_eq!(
            (v.len(), alike(&v, &fast, n)),
            (n, n),
            "{micros} us a block"
        );
    }
}

#[test]
fn it_is_silent_and_quicker_than_the_pattern() {
    let Some(build) = build() else { return };
    let mut m = on(build);
    let before = heap_free(&m);
    ready(&mut m, 1, 8, false, "B1");
    m.bus.wsp.take_output();
    let (last, took, free) = go(&mut m);
    assert_eq!(last, "don");
    // Neither meanwhile, nor as it ends.
    wait(&mut m, ms(500)).unwrap();
    assert!(m.bus.wsp.take_output().iter().all(|f| *f == [0, 0]));
    eprintln!("16 s in {took:.1} s; heap {before}, {free} at the least");
    assert!(took < 11.0);
    assert!(free > 100_000);
    close(&mut m);
    // All it took is back, but for the pad's file: 1.07 keeps every pad's open, 592 bytes each.
    assert_eq!(heap_free(&m), before - 592);
    // Every pass from the second on is the same: the first has nothing of the pass before.
    let r = held(&mut m, "B1");
    assert_eq!(r.len(), 32 * BEAT);
}

/// The average of the two sides, and the same as in stereo else.
#[test]
fn mono_is_both_sides() {
    let Some(build) = build() else { return };
    let mut m = on(build);
    let stereo = rendered(&mut m, 1, 1, "B1");
    ready(&mut m, 1, 1, true, "B2");
    assert_eq!(go(&mut m).0, "don");
    let pads = four0four_next_pads::Pads::open(contents(&mut m))
        .unwrap()
        .sample(pad("B2"))
        .unwrap();
    assert_eq!(pads.channels, 1);
    let mono = pads.samples();
    assert_eq!(mono.len(), stereo.len());
    // What is wrapped onto the start is averaged by itself, so a frame may be one off there.
    let off = |i: usize| {
        let both = (i32::from(stereo[i][0]) + i32::from(stereo[i][1])) >> 1;
        (both - i32::from(mono[i])).abs()
    };
    assert!((0..mono.len()).all(|i| off(i) <= 1));
    let r = record(&mut m, "B2");
    assert_eq!((r[21], r[22]), (1, 1));
}

/// Louder than 16 bits go: it stops at the ends of the scale, as 1.07 does.
#[test]
fn it_saturates() {
    let Some(build) = build() else { return };
    let loud = |pad, seed| Sound::new(pad, sound(seed, 300.0, 0.4, 2, 60_000.0));
    let card = card(
        build,
        &[loud("A1", 1), loud("A2", 2), loud("A3", 3)],
        &[
            (1, &["A1@1.1.1", "A2@1.1.1", "A3@1.1.1"]),
            (1, &["A1@1.1.1"]),
            (1, &["A2@1.1.1"]),
            (1, &["A3@1.1.1"]),
        ],
    );
    let mut m = power(build, card);
    let v = [1, 2, 3, 4].map(|n| rendered(&mut m, n, 1, &format!("B{n}")));
    let sum = |i: usize| {
        [0, 1].map(|c| {
            let s: i32 = v[1..].iter().map(|v| i32::from(v[i][c])).sum();
            s.clamp(-32768, 32767) as i16
        })
    };
    let clipped = v[0].iter().filter(|f| f[0].unsigned_abs() >= 32767).count();
    assert!(clipped > 100, "{clipped}");
    assert!((0..v[0].len()).all(|i| v[0][i] == sum(i)));
}

/// A pattern that plays is stopped, and what it left ringing isn't in the render. It plays again after.
#[test]
fn while_a_pattern_plays() {
    let Some(build) = build() else { return };
    let mut m = on(build);
    let mut n = m.clone();
    let alone = rendered(&mut n, 1, 1, "B1");
    for (phase, to) in [(700, "B1"), (713, "B2"), (731, "B3")] {
        press(&mut m, &["PATTERN SELECT"]);
        wait(&mut m, ms(500)).unwrap();
        press(&mut m, &["2"]);
        wait(&mut m, ms(phase)).unwrap();
        press(&mut m, &["PATTERN SELECT"]);
        wait(&mut m, ms(500)).unwrap();
        let v = rendered(&mut m, 1, 1, to);
        let same = alike(&v, &alone, alone.len());
        assert_eq!((v.len(), same), (alone.len(), alone.len()), "{phase}");
    }
    m.bus.wsp.take_output();
    wait(&mut m, ms(3000)).unwrap();
    assert!(
        m.bus.wsp.take_output().iter().all(|f| *f == [0, 0]),
        "it goes on"
    );
    assert!(played(&mut m, 1, 1.0).iter().any(|f| *f != [0, 0]));
}

/// MIDI: with SYNC on, a render still runs on 1.07's own clock, the setting comes back, and notes meanwhile are lost.
#[test]
fn with_midi_going_on() {
    let Some(build) = build() else { return };
    let mut m = on(build);
    let mut n = m.clone();
    let alone = rendered(&mut n, 1, 1, "B1");
    let block = m.bus.peek(0x0C13_B230, 4).unwrap();
    for (sync, to) in [(0, "B1"), (1, "B2"), (2, "B3")] {
        m.bus.write(block + 52, 2, sync);
        ready(&mut m, 1, 1, false, to);
        let t0 = m.bus.now;
        for i in 0..200u64 {
            let at = t0 + ms(150) + ms(20) * i;
            m.bus.midi_in_at(at, &[0xF8]);
            if i % 10 == 0 {
                m.bus.midi_in_at(at + ms(5), &note_on(1, 48, 127));
                m.bus.midi_in_at(at + ms(9), &note_off(1, 48));
            }
        }
        assert_eq!(go(&mut m).0, "don");
        close(&mut m);
        let v = held(&mut m, to);
        assert_eq!(alike(&v, &alone, alone.len()), alone.len(), "SYNC {sync}");
        assert_eq!(m.bus.peek(block + 52, 2), Some(sync));
        wait(&mut m, ms(2000)).unwrap();
        set_tempo(&mut m, BPM * 100);
    }
    // And notes play again.
    wait(&mut m, ms(1500)).unwrap();
    m.bus.wsp.take_output();
    m.bus.midi_in(&note_on(1, 47, 127));
    wait(&mut m, ms(300)).unwrap();
    assert!(m.bus.wsp.take_output().iter().any(|f| *f != [0, 0]));
}

/// A card without room for it: FUL at once, and nothing is left. A shorter one still goes on.
#[test]
fn a_full_card() {
    let Some(build) = build() else { return };
    let mut card = card_of(build, 256 << 20, &sounds(), &[(1, &HITS)]);
    let free = card
        .with_fs(|fs| fs.stats().map(|s| s.free_clusters() * s.cluster_size()))
        .unwrap();
    // A pass is 353 KB, eight are 2.8 MB.
    card.write_file("/BIG.BIN", &vec![1; free as usize - (1 << 20)])
        .unwrap();
    let mut m = power(build, card);
    ready(&mut m, 1, 8, false, "B1");
    assert_eq!(go(&mut m).0, "ful");
    nothing_on(&mut m, "B1");
    // The page is back on the pad: CANCEL to the passes.
    until(&mut m, "b 1", 2000);
    close(&mut m);
    assert_eq!(rendered(&mut m, 1, 1, "B1").len(), 4 * BEAT);
}

/// The card pulled out: EJC, and the pad stays empty.
#[test]
fn the_card_pulled_out() {
    let Some(build) = build() else { return };
    let mut m = on(build);
    ready(&mut m, 1, 8, false, "B1");
    press(&mut m, &["REC"]);
    wait(&mut m, ms(2000)).unwrap();
    let card = m.bus.sdhi.remove().unwrap();
    until(&mut m, "ejc", 12_000);
    wait(&mut m, ms(2000)).unwrap();
    // Switched off and on with the card back in: the pad is empty, and the render's file goes when the menu first opens.
    let mut m = power(build, card);
    open(&mut m);
    close(&mut m);
    nothing_on(&mut m, "B1");
    let v = rendered(&mut m, 1, 1, "B1");
    assert_eq!(v.len(), 4 * BEAT);
}

/// Every other pad full, the most files 1.07 keeps open: the heap still has plenty.
#[test]
fn onto_the_last_empty_pad() {
    let Some(build) = build() else { return };
    let names: Vec<String> = (0..119)
        .map(|n| format!("{}{}", (b'A' + n / 12) as char, n % 12 + 1))
        .collect();
    let short = sound(1, 200.0, 0.1, 1, 5000.0);
    let all: Vec<Sound> = names.iter().map(|n| Sound::new(n, short.clone())).collect();
    let mut m = power(build, card(build, &all, &[(1, &["A1@1.1.1", "J11@1.2.1"])]));
    ready(&mut m, 1, 1, false, "J12");
    let (last, _, free) = go(&mut m);
    assert_eq!(last, "don");
    eprintln!("119 pads full: {free} bytes free at the least");
    assert!(free > 1_000_000);
    close(&mut m);
    assert_eq!(held(&mut m, "J12").len(), 4 * BEAT);
}

/// The sidechain on, a pad of the pattern its key: the render is dry, the pads as they are without it. It works on after.
#[test]
fn the_sidechain_is_not_in_it() {
    let Some(build) = build() else { return };
    let mut m = on(build);
    let alone = rendered(&mut m, 1, 1, "B1");
    let plain = played(&mut m, 1, 2.0);
    let mut card = kit(build);
    // On, threshold, ratio, release, no gain; A3 the key (sidechain.rs).
    let mut set = b"SCH1".to_vec();
    set.extend([1, 100, 127, 151, 0, 0, 0, 0]);
    let mut roles = [0u8; 120];
    roles[2] = 1;
    set.extend(roles);
    card.write_file("/ROLAND/SP-404SX/SMPL/SIDECHN.BIN", &set)
        .unwrap();
    let mut m = power(build, card);
    let v = rendered(&mut m, 1, 1, "B1");
    assert_eq!(alike(&v, &alone, alone.len()), alone.len());
    let ducked = played(&mut m, 1, 2.0);
    let power = |v: &[Frame]| {
        let from = first(v, 0) + BEAT + 2000;
        v[from..from + BEAT / 2]
            .iter()
            .map(|f| f64::from(f[0]).powi(2))
            .sum::<f64>()
    };
    assert!(
        power(&ducked) < 0.7 * power(&plain),
        "{} {}",
        power(&ducked),
        power(&plain)
    );
}

/// The drums playing: silent during a render and not in it, and on again after.
#[test]
fn the_drums_are_not_in_it() {
    let Some(build) = build() else { return };
    let mut m = on(build);
    let mut n = m.clone();
    let alone = rendered(&mut n, 1, 2, "B1");
    m.bus.knob(0, 0);
    holding(&mut m, "FUNC", &["SUB PAD"]);
    wait(&mut m, ms(1500)).unwrap();
    m.bus.knob(0, 700);
    until(&mut m, "dru", 1000);
    press(&mut m, &["REC"]);
    until(&mut m, "p 1", 2000);
    press(&mut m, &["SUB PAD"]);
    m.bus.wsp.take_output();
    wait(&mut m, ms(2500)).unwrap();
    let sounds = |v: &[Frame]| v.iter().any(|f| f[0].unsigned_abs() > 300);
    assert!(sounds(&m.bus.wsp.take_output()), "no drums");
    press(&mut m, &["CANCEL", "CANCEL"]);
    ready(&mut m, 1, 2, false, "B1");
    press(&mut m, &["REC"]);
    wait(&mut m, ms(700)).unwrap();
    m.bus.wsp.take_output();
    wait(&mut m, ms(300)).unwrap();
    assert!(!sounds(&m.bus.wsp.take_output()), "heard meanwhile");
    until(&mut m, "don", 20_000);
    m.bus.wsp.take_output();
    wait(&mut m, ms(2500)).unwrap();
    assert!(sounds(&m.bus.wsp.take_output()), "the drums don't go on");
    close(&mut m);
    let v = held(&mut m, "B1");
    assert_eq!(alike(&v, &alone, alone.len()), alone.len());
}

/// CANCEL and FUNC + SUB PAD during a render: the pad stays empty, 1.07 is as it was, and the next one is right.
#[test]
fn aborted_and_started_again() {
    let Some(build) = build() else { return };
    let mut m = on(build);
    let mut n = m.clone();
    let alone = rendered(&mut n, 1, 1, "B1");
    let was = tempo(&m);
    for after in [50, 600, 2300] {
        ready(&mut m, 1, 8, false, "B1");
        m.bus.wsp.take_output();
        press(&mut m, &["REC"]);
        wait(&mut m, ms(after)).unwrap();
        press(&mut m, &["CANCEL"]);
        until(&mut m, "b 1", 4000);
        nothing_on(&mut m, "B1");
        // From the same page, on the same pad.
        press(&mut m, &["REC"]);
        wait(&mut m, ms(900)).unwrap();
        holding(&mut m, "FUNC", &["SUB PAD"]);
        until(&mut m, "rnd", 4000);
        nothing_on(&mut m, "B1");
        press(&mut m, &["CANCEL"]);
        wait(&mut m, ms(500)).unwrap();
        assert!(m.bus.wsp.take_output().iter().all(|f| *f == [0, 0]));
        assert_eq!(tempo(&m), was);
    }
    let v = rendered(&mut m, 1, 1, "B1");
    assert_eq!(alike(&v, &alone, alone.len()), alone.len());
}

/// Every tempo CTRL 2 gives, and the length and BPM a pad gets at it; mono, whose length is an even number of frames.
#[test]
fn the_tempo_is_the_render_s_own() {
    let Some(build) = build() else { return };
    let mut m = on(build);
    for (at, shown, bpm, mono, to) in [
        (0u16, " 40", 40u64, false, "B1"),
        (340, " 97", 97, true, "B2"),
        (1023, "200", 200, false, "B3"),
    ] {
        ready(&mut m, 1, 1, mono, to);
        press(&mut m, &["CANCEL", "CANCEL"]);
        m.bus.knob(1, 500);
        wait(&mut m, ms(200)).unwrap();
        m.bus.knob(1, at);
        until(&mut m, shown, 1000);
        press(&mut m, &["REC"]);
        choose(&mut m, to);
        assert_eq!(go(&mut m).0, "don");
        close(&mut m);
        let one = 4 * 60 * 44_100;
        let len = if mono {
            (one / 2 + bpm / 2) / bpm * 2
        } else {
            one / bpm
        };
        let a = four0four_next_pads::Pads::open(contents(&mut m))
            .unwrap()
            .sample(pad(to))
            .unwrap();
        assert_eq!(a.samples().len() as u64 / u64::from(a.channels), len);
        let r = record(&mut m, to);
        let x10 = (bpm as u32 * 10).to_be_bytes();
        assert_eq!((&r[24..28], &r[28..]), (&x10[..], &x10[..]));
        assert_eq!(tempo(&m), (BPM * 100, BPM * 100));
    }
}
