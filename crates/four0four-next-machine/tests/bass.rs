//! The drums' bass (`docs/plans/bass-milestone.md`) in the emulator: the page's other side writes lines and shows them,
//! and the SP-404's processor makes the same sound as the engine compiled for this computer. Chance, length and slides
//! are tested there (`firmware/src/tests/test_bass.c`). Skipped as `drums.rs` is.

use four0four_next_machine::Machine;
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{display, lit, power_on, tap, wait, watch};
use four0four_next_machine::panel::Display;
use four0four_next_machine::wav;

mod common;
#[path = "common/render_kit.rs"]
mod render_kit;
use common::drums::*;

const FILE: &str = "/404NEXT/BASS.BIN";
const LINES: usize = 4 + 16 * 12;
const LEVEL: usize = LINES + 16 * 68;
/// 1.07's word for what comes back from the WSP: 0 the input, 2 what is played.
const ROUTE: u32 = 0x0CDA_A060;
/// 1.07's audio interrupt, once for each block of 32 frames.
const BLOCK: u32 = 0x0C09_48D4;
const ACCENT: u8 = 1;
const SLIDE: u8 = 2;

/// A step: number, note, length, flags, chance.
type Step = (usize, u8, u8, u8, u8);

/// An acid line, with accents and slides.
const ACID: [Step; 10] = [
    (0, 33, 1, ACCENT, 100),
    (1, 33, 1, 0, 100),
    (2, 45, 1, SLIDE, 100),
    (3, 33, 1, 0, 100),
    (5, 36, 1, ACCENT | SLIDE, 100),
    (6, 45, 1, ACCENT, 100),
    (8, 33, 3, 0, 100),
    (11, 43, 1, SLIDE, 100),
    (12, 36, 2, 0, 100),
    (15, 34, 1, SLIDE, 100),
];

/// `file`, a `BASS.BIN`, with pattern `n`'s line replaced.
fn set(file: &mut [u8], n: usize, sound: u8, steps: &[Step]) {
    let line = &mut file[LINES + (n - 1) * 68..][..68];
    line.fill(0);
    for (s, note, len, flags, chance) in steps {
        line[s * 4..][..4].copy_from_slice(&[*note, *len, *flags, *chance]);
    }
    line[64] = sound;
}
fn step(file: &[u8], n: usize, s: usize) -> [u8; 4] {
    file[LINES + (n - 1) * 68 + s * 4..][..4]
        .try_into()
        .unwrap()
}
fn setting(file: &[u8], sound: usize, i: usize) -> u8 {
    file[4 + sound * 12 + i]
}

fn hold(m: &mut Machine, name: &str, down: bool) {
    m.bus.button(b(name), down);
    wait(m, ms(150)).unwrap();
}
/// To the bass side, or back.
fn flip(m: &mut Machine) {
    tap(m, b("LO-FI")).unwrap();
    wait(m, ms(150)).unwrap();
}
/// Turns a knob from somewhere else to `v`, 0..127, and returns what the display said.
fn knob(m: &mut Machine, k: usize, v: u16) -> Display {
    m.bus.knob(k, if v > 60 { 0 } else { 1023 });
    wait(m, ms(250)).unwrap();
    m.bus.knob(k, v * 8 + 4);
    wait(m, ms(350)).unwrap();
    display(m)
}
fn saved(m: &mut Machine) -> Vec<u8> {
    wait(m, ms(1500)).unwrap();
    let f = read_card(m, FILE);
    assert_eq!(f.len(), LEVEL + 4);
    f
}

/// The file as a machine with none first writes it: the original sounds, empty lines.
fn original() -> Option<Vec<u8>> {
    let mut m = machine(None)?;
    open(&mut m);
    flip(&mut m);
    knob(&mut m, 2, 100);
    Some(saved(&mut m))
}

fn frames(m: &mut Machine, t: u64) -> Vec<[i16; 2]> {
    m.bus.wsp.take_output();
    wait(m, t).unwrap();
    m.bus.wsp.take_output()
}

#[test]
fn a_line_sounds_as_the_engine_on_this_computer() {
    let Some(mut file) = original() else { return };
    let dir = std::env::temp_dir().join(format!("404next-bass-{}", std::process::id()));
    // Acid, two waves with the drums, a supersaw with a sub.
    for (n, sound, wave) in [(1, 14, 0), (4, 8, 0), (6, 9, 4)] {
        set(&mut file, n, sound, &ACID);
        file[4 + usize::from(sound) * 12] = wave;
    }
    std::fs::write(&dir, &file).unwrap();
    let env = [("BASS", dir.to_str().unwrap())];
    let mut m = machine_with(&[("BASS.BIN", &file)]).unwrap();
    open(&mut m);
    wait(&mut m, ms(4000)).unwrap(); // the drums' loops of noise
    for (n, pad) in [("1", "1"), ("4", "4"), ("6", "6")] {
        let mut m = m.clone();
        with(&mut m, "PATTERN SELECT", &[pad]);
        wait(&mut m, ms(200)).unwrap();
        m.bus.wsp.take_output();
        tap(&mut m, b("SUB PAD")).unwrap();
        wait(&mut m, ms(4300)).unwrap();
        let o = m.bus.wsp.take_output();
        let len = 4 * 44_100;
        let want = samples(&run_host_with(&["play", n, &len.to_string()], &[], &env));
        let first = want.iter().position(|s| *s != 0).unwrap();
        let at = o.iter().position(|f| *f != [0, 0]).expect("silence") - first;
        let got: Vec<i32> = o[at..at + len]
            .iter()
            .map(|f| i32::from(f[0]) / 8)
            .collect();
        let want: Vec<i32> = want.iter().map(|s| (*s).clamp(-4096, 4095)).collect();
        let e = error_db(&got, &want);
        println!("pattern {n}: {e:.1} dB");
        assert!(e < -40.0, "pattern {n}: off by {e:.1} dB");
    }
}

#[test]
fn the_bass_side_writes_a_line() {
    let Some(mut m) = machine(None) else { return };
    open(&mut m);
    with(&mut m, "PATTERN SELECT", &["2"]);
    flip(&mut m);
    wait(&mut m, ms(900)).unwrap();
    assert!(lit(&mut m, b("LO-FI")));
    assert!(display(&mut m).reads("b 2"), "{}", display(&mut m));
    // A key plays, and is the note the next step gets.
    hold(&mut m, "5", true);
    assert!(display(&mut m).reads("E-2"), "{}", display(&mut m));
    assert!(lit(&mut m, b("5")) && !lit(&mut m, b("4")));
    hold(&mut m, "5", false);
    tap(&mut m, b("REC")).unwrap();
    for k in ["1", "4", "7", "BANK B/G"] {
        tap(&mut m, b(k)).unwrap();
    }
    // Step 1: held to step 3. Step 4: its own note, chance and accent. Step 7: a slide. Step 14 off again.
    hold(&mut m, "1", true);
    tap(&mut m, b("3")).unwrap();
    assert!(lit(&mut m, b("2")) && lit(&mut m, b("3")) && !lit(&mut m, b("4")));
    hold(&mut m, "1", false);
    hold(&mut m, "4", true);
    let note = knob(&mut m, 0, 127); // the last of the 28: 15 over the first key
    assert!(note.reads("d.-3"), "{note}");
    let chance = knob(&mut m, 2, 64);
    assert!(chance.reads("P50"), "{chance}");
    hold(&mut m, "4", false);
    with(&mut m, "BANK E/J", &["4"]);
    with(&mut m, "LENGTH", &["7"]);
    tap(&mut m, b("BANK B/G")).unwrap();
    // LENGTH shows the steps that slide.
    hold(&mut m, "LENGTH", true);
    assert!(lit(&mut m, b("7")) && !lit(&mut m, b("1")));
    hold(&mut m, "LENGTH", false);
    // Copied to pattern 3.
    hold(&mut m, "REC", true);
    with(&mut m, "PATTERN SELECT", &["3"]);
    hold(&mut m, "REC", false);
    let f = saved(&mut m);
    for n in [2, 3] {
        assert_eq!(step(&f, n, 0), [40, 3, 0, 100], "pattern {n}");
        assert_eq!(step(&f, n, 3), [51, 1, ACCENT, 50]);
        assert_eq!(step(&f, n, 6), [40, 1, SLIDE, 100]);
        assert_eq!(step(&f, n, 13)[0], 0);
    }
    assert_eq!(
        step(&f, 1, 0)[0],
        0,
        "the first pattern's line is still empty"
    );
    // DEL and a step; DEL and PATTERN SELECT: this side alone.
    with(&mut m, "DEL", &["7"]);
    let drums = read_card(&mut m, "/404NEXT/DRUMS.BIN");
    let f = saved(&mut m);
    assert_eq!(step(&f, 2, 6)[0], 0);
    with(&mut m, "DEL", &["PATTERN SELECT"]);
    let f = saved(&mut m);
    assert!((0..16).all(|s| step(&f, 2, s)[0] == 0));
    assert_eq!(step(&f, 3, 0)[0], 40);
    assert_eq!(read_card(&mut m, "/404NEXT/DRUMS.BIN"), drums);
    // CANCEL: back to the drums' side, writing off; the page is still there.
    tap(&mut m, b("CANCEL")).unwrap();
    wait(&mut m, ms(900)).unwrap();
    assert!(!lit(&mut m, b("LO-FI")) && !lit(&mut m, b("REC")));
    assert!(display(&mut m).reads("P 2"), "{}", display(&mut m));
}

#[test]
fn the_knobs_set_the_sound() {
    let Some(mut m) = machine(None) else { return };
    open(&mut m);
    flip(&mut m);
    // Sound 15, the acid one.
    with(&mut m, "EXT SOURCE", &["BANK C/H"]);
    assert!(display(&mut m).reads("ACd"), "{}", display(&mut m));
    let mut said = vec![
        knob(&mut m, 0, 100),
        knob(&mut m, 1, 20),
        knob(&mut m, 2, 127),
    ];
    for (held, k, v) in [
        ("FUNC", 0, 30),
        ("FUNC", 1, 90),
        ("FUNC", 2, 70),
        ("LENGTH", 0, 80),
        ("BANK E/J", 0, 110),
        ("EXT SOURCE", 2, 10),
        ("EXT SOURCE", 0, 30),
        ("EXT SOURCE", 1, 60),
        ("EXT SOURCE", 0, 127),
        ("EXT SOURCE", 1, 50),
    ] {
        hold(&mut m, held, true);
        said.push(knob(&mut m, k, v));
        hold(&mut m, held, false);
    }
    let f = saved(&mut m);
    // Wave 1, wave 2, spread, sub, cutoff, resonance, envelope depth, decay, glide, accent, drive.
    let got: Vec<u8> = (0..11).map(|i| setting(&f, 14, i)).collect();
    for (got, want) in got
        .iter()
        .zip([4u8, 2, 50, 10, 100, 20, 90, 30, 80, 110, 70])
    {
        assert!(got.abs_diff(want) <= 2, "{got}, not {want}"); // a knob is not that exact
    }
    let percent = |c: char, i: usize| format!("{c}{:2}", (u32::from(got[i]) * 100 + 63) >> 7);
    let want = [
        percent('F', 4),
        percent('r', 5),
        "L99".into(),
        percent('d', 7),
        percent('E', 6),
        percent('o', 10),
        percent('G', 8),
        percent('A', 9),
        percent('U', 3),
        "5q1".into(),
        "5q2".into(),
        "SU1".into(),
        percent('S', 2),
    ];
    for (got, want) in said.iter().zip(&want) {
        assert!(
            got.reads(want) || got.to_string() == *want,
            "{got}, not {want}"
        );
    }
    assert_eq!((f[LINES + 64], f[LEVEL]), (14, 127));
    // DEL brings the original back.
    hold(&mut m, "DEL", true);
    with(&mut m, "EXT SOURCE", &["BANK C/H"]);
    hold(&mut m, "DEL", false);
    let f = saved(&mut m);
    assert_eq!((setting(&f, 14, 0), setting(&f, 14, 5)), (0, 92));
}

#[test]
fn lo_fi_held_is_a_keyboard_from_either_side() {
    let Some(mut m) = machine(None) else { return };
    open(&mut m);
    // Held and used: letting go changes no side, though a key was played.
    hold(&mut m, "LO-FI", true);
    let o = frames(&mut m, ms(100));
    assert!(o.iter().all(|f| *f == [0, 0]));
    hold(&mut m, "1", true);
    assert!(display(&mut m).reads("C-2"), "{}", display(&mut m));
    let o = frames(&mut m, ms(200));
    assert!(o.iter().any(|f| f[0] != 0), "no sound");
    // A second key takes over; let go, the first one is back.
    hold(&mut m, "3", true);
    wait(&mut m, ms(250)).unwrap();
    assert!(lit(&mut m, b("3")) && !lit(&mut m, b("1")));
    hold(&mut m, "3", false);
    wait(&mut m, ms(250)).unwrap();
    assert!(lit(&mut m, b("1")) && !lit(&mut m, b("3")));
    hold(&mut m, "1", false);
    // CTRL 1 moves the keys by octaves.
    let low = knob(&mut m, 0, 0);
    assert!(low.reads("C-0"), "{low}");
    let high = knob(&mut m, 0, 127);
    assert!(high.reads("C-3"), "{high}");
    hold(&mut m, "LO-FI", false);
    wait(&mut m, ms(900)).unwrap();
    assert!(!lit(&mut m, b("LO-FI")));
    assert!(display(&mut m).reads("P 1"), "{}", display(&mut m));
    wait(&mut m, ms(1500)).unwrap();
    let o = frames(&mut m, ms(100));
    assert!(o.iter().all(|f| *f == [0, 0]), "it still sounds");
}

#[test]
fn a_note_played_by_hand_is_recorded() {
    let Some(mut m) = machine(None) else { return };
    open(&mut m);
    with(&mut m, "PATTERN SELECT", &["BANK D/I"]); // empty
    flip(&mut m);
    tap(&mut m, b("SUB PAD")).unwrap();
    hold(&mut m, "FUNC", true);
    tap(&mut m, b("8")).unwrap();
    hold(&mut m, "BANK E/J", true);
    tap(&mut m, b("1")).unwrap();
    hold(&mut m, "BANK E/J", false);
    hold(&mut m, "FUNC", false);
    tap(&mut m, b("4")).unwrap(); // heard only
    let f = saved(&mut m);
    let line: Vec<[u8; 4]> = (0..16)
        .map(|s| step(&f, 16, s))
        .filter(|s| s[0] != 0)
        .collect();
    assert_eq!(line, [[43, 1, 0, 100], [36, 1, ACCENT, 100]]);
    assert!(lit(&mut m, b("SUB PAD")), "it plays on");
}

#[test]
fn the_bass_can_be_muted_and_drums_only_patterns_are_as_before() {
    let Some(mut file) = original() else { return };
    set(&mut file, 16, 14, &ACID); // no drums there
    let mut m = machine_with(&[("BASS.BIN", &file)]).unwrap();
    open(&mut m);
    with(&mut m, "PATTERN SELECT", &["BANK D/I"]);
    tap(&mut m, b("SUB PAD")).unwrap();
    let o = frames(&mut m, ms(500));
    assert!(o.iter().any(|f| f[0].abs() > 500));
    hold(&mut m, "LO-FI", true);
    tap(&mut m, b("SUB PAD")).unwrap();
    assert!(display(&mut m).reads("oFF"), "{}", display(&mut m));
    hold(&mut m, "LO-FI", false);
    assert!(!lit(&mut m, b("LO-FI")));
    wait(&mut m, ms(700)).unwrap();
    let o = frames(&mut m, ms(500));
    assert!(o.iter().all(|f| *f == [0, 0]), "not muted");
    assert!(lit(&mut m, b("SUB PAD")), "it plays on");
}

#[test]
fn a_damaged_file_gives_the_originals() {
    let Some(file) = original() else { return };
    let mut bad = file.clone();
    bad[3] = b'9';
    set(&mut bad, 1, 14, &ACID);
    let mut m = machine_with(&[("BASS.BIN", &bad)]).unwrap();
    open(&mut m);
    flip(&mut m);
    knob(&mut m, 2, 100);
    assert_eq!(saved(&mut m), file);
}

/// RESAMPLE, a pad, RESAMPLE: the pattern with its bass; with EXT SOURCE on the bass side, the line alone.
#[test]
fn a_render_has_the_bass_in_it() {
    let Some(mut file) = original() else { return };
    set(&mut file, 1, 14, &ACID);
    let path = std::env::temp_dir().join(format!("404next-render-{}", std::process::id()));
    std::fs::write(&path, &file).unwrap();
    let path = path.to_str().unwrap();
    let mut m = machine_with(&[("BASS.BIN", &file)]).unwrap();
    open(&mut m);
    wait(&mut m, ms(4000)).unwrap();
    for (pad, alone) in [("3", false), ("4", true)] {
        if alone {
            flip(&mut m);
            with(&mut m, "EXT SOURCE", &["RESAMPLE"]);
        } else {
            tap(&mut m, b("RESAMPLE")).unwrap();
        }
        tap(&mut m, b(pad)).unwrap();
        tap(&mut m, b("RESAMPLE")).unwrap();
        let seen = watch(&mut m, ms(12_000)).unwrap();
        assert!(seen.iter().any(|d| d.reads("don")), "no render: {seen:?}");
        let f = read_card(&mut m, &format!("/ROLAND/SP-404SX/SMPL/A000000{pad}.WAV"));
        let got: Vec<i32> = wav::read(&f)
            .unwrap()
            .frames
            .iter()
            .map(|f| i32::from(f[0]))
            .collect();
        let mut env = vec![("BASS", path)];
        if alone {
            env.push(("ALONE", "1"));
        }
        let want = samples(&run_host_with(&["bounce", "1", "1"], &[], &env));
        assert_eq!((want.len(), got.len()), (88_200, 88_200), "a bar at 120");
        let e = error_db(&got, &want);
        println!("alone {alone}: {e:.1} dB");
        assert!(e < -40.0, "alone {alone}: off by {e:.1} dB");
    }
}

/// A pad that plays goes on without a hole: 1.07 doesn't take its streams of sound for stopped as the render ends and its
/// import begins (`h_import`, `browser/host.c`).
#[test]
fn a_render_leaves_the_sound_alone() {
    let Some(mut file) = original() else { return };
    let all: Vec<Step> = (0..16).map(|s| (s, 48, 1, 0, 100)).collect();
    set(&mut file, 6, 8, &all);
    let mut m = machine_with(&[("BASS.BIN", &file)]).unwrap();
    open(&mut m);
    wait(&mut m, ms(4000)).unwrap();
    with(&mut m, "PATTERN SELECT", &["6"]);
    let restarts = |m: &Machine| m.bus.peek(0x0C13_7934, 4).unwrap();
    let before = restarts(&m);
    for pad in ["3", "4", "5", "6"] {
        assert!(render(&mut m, pad, ms(4500)).is_some(), "no render");
        println!("{pad}: {} restarts", restarts(&m) - before);
    }
    assert_eq!(restarts(&m), before);
}

/// Nor does a render make a block of sound late: the machine loses one that comes half a block after its time, which the
/// emulator forgives. The heaviest drums, with a supersaw.
#[test]
fn a_render_never_holds_the_sound_up() {
    let Some(mut file) = original() else { return };
    let all: Vec<Step> = (0..16).map(|s| (s, 48, 1, 0, 100)).collect();
    set(&mut file, 6, 9, &all);
    let mut m = machine_with(&[("BASS.BIN", &file)]).unwrap();
    open(&mut m);
    wait(&mut m, ms(4000)).unwrap();
    with(&mut m, "PATTERN SELECT", &["6"]);
    for k in ["RESAMPLE", "3", "RESAMPLE"] {
        tap(&mut m, b(k)).unwrap();
    }
    let (end, mut last, mut worst) = (m.bus.now + ms(1500), m.bus.now, 0);
    while m.bus.now < end {
        m.run(end - m.bus.now, &[BLOCK]);
        if m.cpu.pc == BLOCK {
            worst = worst.max(m.bus.now - last);
            last = m.bus.now;
        }
    }
    let worst = worst as f64 / ms(1) as f64;
    println!("the longest from one block to the next: {worst:.3} ms, of 0.726");
    assert!(worst < 0.9, "{worst}");
}

/// Twelve pads read from the card, the heaviest drums and a supersaw, on a slow processor: 1.07's sample task never ends
/// and the panel's gets no time. The drums give way, say so, and the buttons answer again.
#[test]
fn the_drums_give_way_before_the_buttons_die() {
    give_way(0);
}

/// The same with 50 ms to breathe after each 1.2 s, as on the SP-404A: its panel was still scanned, once a second.
#[test]
fn the_drums_give_way_when_the_buttons_only_crawl() {
    give_way(50);
}

/// `breath`: how long the processor is quick again after each 1.2 s, in ms.
fn give_way(breath: u64) {
    let Some(mut file) = original() else { return };
    let build = common::build().unwrap();
    let all: Vec<Step> = (0..16).map(|s| (s, 48, 1, 0, 100)).collect();
    set(&mut file, 6, 9, &all);
    let names: Vec<String> = (1..=12).map(|n| format!("A{n}")).collect();
    let sounds: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(i, name)| render_kit::Sound {
            looped: true,
            ..render_kit::Sound::new(
                name,
                render_kit::sound(i as u32 + 1, 110.0 + 55.0 * i as f64, 4.0, 1, 900.0),
            )
        })
        .collect();
    let mut card = render_kit::card(build, &sounds, &[]);
    card.write_file(FILE, &file).unwrap();
    let mut m = power_on(&build.update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(3200)).unwrap();
    for n in 1..=12 {
        tap(&mut m, b(&n.to_string())).unwrap();
    }
    open(&mut m);
    wait(&mut m, ms(4000)).unwrap();
    with(&mut m, "PATTERN SELECT", &["6"]);
    m.slowness = 185;
    tap(&mut m, b("SUB PAD")).unwrap();
    let mut seen = Vec::new();
    for _ in 0..7 {
        m.slowness = 185;
        seen.extend(watch(&mut m, ms(1200)).unwrap());
        if breath > 0 {
            m.slowness = 20;
            seen.extend(watch(&mut m, ms(breath)).unwrap());
        }
    }
    m.slowness = 185;
    assert!(seen.iter().any(|d| d.reads("CPU")), "{seen:?}");
    tap(&mut m, b("LO-FI")).unwrap();
    let seen = watch(&mut m, ms(1000)).unwrap();
    assert!(seen.iter().any(|d| d.reads("b 6")), "{seen:?}");
}

/// How far `b` is behind `a`, in frames, -4,000 to 4,000, and how alike they are there, 0 to 1.
fn behind(a: &[f64], b: &[f64]) -> (i64, f64) {
    let power = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>();
    let n = a.len().min(b.len()) - 8000;
    let all = (power(&a[4000..4000 + n]) * power(&b[4000..4000 + n])).sqrt();
    (-4000..4000i64)
        .map(|d| {
            let b = &b[(4000 + d) as usize..];
            let sum: f64 = a[4000..4000 + n].iter().zip(b).map(|(x, y)| x * y).sum();
            (d, sum.abs() / all)
        })
        .max_by(|x, y| x.1.total_cmp(&y.1))
        .unwrap()
}

/// With an effect on, the pattern plays through it and is recorded: the pad is what was heard, as long as the pattern
/// to the frame, from its first step on.
fn through_an_effect(key: &str) {
    let Some(mut file) = original() else { return };
    set(&mut file, 1, 8, &ACID);
    let path = std::env::temp_dir().join(format!("404next-effect-{}-{key}", std::process::id()));
    std::fs::write(&path, &file).unwrap();
    let mut m = machine_with(&[("BASS.BIN", &file)]).unwrap();
    m.bus.wsp.set_effects(true);
    open(&mut m);
    wait(&mut m, ms(3000)).unwrap(); // the drums' loops of noise
    tap(&mut m, b(key)).unwrap();
    for k in ["RESAMPLE", "3", "RESAMPLE"] {
        tap(&mut m, b(k)).unwrap();
    }
    m.bus.wsp.take_output();
    let mut heard = Vec::new();
    let mut seen = Vec::new();
    for _ in 0..90 {
        seen.extend(watch(&mut m, ms(100)).unwrap());
        heard.extend(m.bus.wsp.take_output());
        if seen.iter().any(|d| d.reads("don")) {
            break;
        }
    }
    assert!(seen.iter().any(|d| d.reads("don")), "no render: {seen:?}");
    let f = read_card(&mut m, "/ROLAND/SP-404SX/SMPL/A0000003.WAV");
    let got = wav::read(&f).unwrap().frames;
    assert_eq!(got.len(), 88_200, "a bar at 120");
    // As it is without the effect: how late the effect's version starts.
    let env = [("BASS", path.to_str().unwrap())];
    let dry = samples(&run_host_with(&["bounce", "1", "1"], &[], &env));
    let dry: Vec<f64> = dry.iter().map(|x| f64::from(*x)).collect();
    let left = |v: &[[i16; 2]]| v.iter().map(|f| f64::from(f[0])).collect::<Vec<_>>();
    let (wet, played) = (left(&got), left(&heard));
    let (late, same) = behind(&dry, &wet);
    println!("{key}: {late} frames after the dry one, alike {same:.3}");
    // A filter turns the phase of what it lets through: a few frames, either way.
    assert!(late.abs() <= 12 && same > 0.8, "{late} frames, {same}");
    // What was heard: from the render's first frame on, wherever that was, found by its first 0.2 s.
    let power = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    let n = 8820;
    let at = (0..played.len() - wet.len())
        .step_by(1)
        .max_by(|x, y| {
            let c = |at: usize| {
                let sum: f64 = wet[..n]
                    .iter()
                    .zip(&played[at..])
                    .step_by(7)
                    .map(|(a, b)| a * b)
                    .sum();
                sum / (power(&played[at..at + n]) + 1.0)
            };
            c(*x).total_cmp(&c(*y))
        })
        .unwrap();
    let played = &played[at..at + wet.len()];
    let gain = wet.iter().zip(played).map(|(a, b)| a * b).sum::<f64>() / power(played).powi(2);
    let off: Vec<f64> = wet.iter().zip(played).map(|(a, b)| a - gain * b).collect();
    let e = 20.0 * (power(&off) / power(&wet)).log10();
    println!("{key}: found {at}, gain {gain:.3}, {e:.1} dB off what was heard");
    assert!(
        e < -30.0 && (0.9..1.1).contains(&gain),
        "{e:.1} dB, gain {gain}"
    );
    // The end runs into the start: no step there that is larger than those inside.
    let most = wet
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f64::max);
    let seam = (wet[0] - wet[wet.len() - 1]).abs();
    println!("{key}: seam {seam}, the largest step inside {most}");
    assert!(seam <= most);
}

/// RESAMPLE, a pad, RESAMPLE, and what is on the pad then, if it says it is done within `t`.
fn render(m: &mut Machine, pad: &str, t: u64) -> Option<Vec<i32>> {
    for k in ["RESAMPLE", pad, "RESAMPLE"] {
        tap(m, b(k)).unwrap();
    }
    let seen = watch(m, t).unwrap();
    if !seen.iter().any(|d| d.reads("don")) {
        return None;
    }
    let f = read_card(m, &format!("/ROLAND/SP-404SX/SMPL/A000000{pad}.WAV"));
    let frames = wav::read(&f).unwrap().frames;
    Some(frames.iter().map(|f| i32::from(f[0])).collect())
}

/// CANCEL ends one: nothing on the pad, and what 1.07 records is the input again. With the effect off, the next render
/// is the dry one.
#[test]
fn a_render_through_an_effect_can_be_cancelled() {
    let Some(mut file) = original() else { return };
    set(&mut file, 1, 14, &ACID);
    let mut m = machine_with(&[("BASS.BIN", &file)]).unwrap();
    m.bus.wsp.set_effects(true);
    open(&mut m);
    wait(&mut m, ms(3000)).unwrap();
    let dry = render(&mut m, "1", ms(6000)).expect("no dry render");
    // An effect goes on and off with a pad that has a sample: pad 1 is struck on the Play page.
    close(&mut m);
    tap(&mut m, b("1")).unwrap();
    wait(&mut m, ms(2500)).unwrap();
    with(&mut m, "FUNC", &["SUB PAD"]); // the menu, on the feature used last
    wait(&mut m, ms(500)).unwrap();
    tap(&mut m, b("REC")).unwrap();
    wait(&mut m, ms(1000)).unwrap();
    tap(&mut m, b("FX 1")).unwrap();
    assert_eq!(render(&mut m, "3", ms(3000)), None);
    assert_eq!(m.bus.peek(ROUTE, 2), Some(2), "it isn't recording");
    tap(&mut m, b("CANCEL")).unwrap();
    let seen = watch(&mut m, ms(1000)).unwrap();
    assert!(seen.iter().any(|d| d.reads("End")), "{seen:?}");
    assert_eq!(m.bus.peek(ROUTE, 2), Some(0));
    let card = &mut m.bus.sdhi.card.as_mut().unwrap().contents;
    assert!(
        card.read_file("/ROLAND/SP-404SX/SMPL/A0000003.WAV")
            .is_err(),
        "a pad was made"
    );
    tap(&mut m, b("FX 1")).unwrap();
    let again = render(&mut m, "3", ms(6000)).expect("no render");
    assert!(error_db(&again, &dry) < -40.0);
}

#[test]
fn a_render_goes_through_the_filter() {
    through_an_effect("FX 1");
}
#[test]
fn a_render_goes_through_the_delay() {
    through_an_effect("FX 3");
}
