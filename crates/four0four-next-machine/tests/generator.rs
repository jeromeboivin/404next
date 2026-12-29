//! The generator (`firmware/src/firmware/generator`) in the emulator: it opens from the drums, what it makes is heard,
//! nothing of it stays but what REC keeps, which DEL undoes and the conversion takes, and the rest of the sampler keeps
//! its interrupts and its floating-point numbers meanwhile.
//! Skipped as `drums.rs` is, and without the models' files, which are not in the repository: `GENERATOR_MODELS`, or
//! `out/small-models/card`.

use std::path::PathBuf;
use std::sync::OnceLock;

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{display, format_card, lit, power_on, tap, wait, watch};
use four0four_next_machine::panel::{Button, button};

mod common;
use common::{build, root};

const MODELS: [&str; 2] = ["GENDRUMS.MDL", "GENPATS.MDL"];

fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

/// The SP-404 on the Play page, effects off, with the extension and `models` on its card.
fn machine(models: &[&str]) -> Option<Machine> {
    let build = build()?;
    let dir = std::env::var("GENERATOR_MODELS")
        .map_or_else(|_| root().join("out/small-models/card"), PathBuf::from);
    if !dir.join(MODELS[0]).exists() {
        eprintln!("skipped: no models in {}", dir.display());
        return None;
    }
    static CARD: OnceLock<Card> = OnceLock::new();
    let mut card = CARD
        .get_or_init(|| {
            let blank = Card::formatted_on_pc(DEFAULT_SIZE).unwrap();
            let mut c = format_card(&build.update, blank).unwrap();
            build.install(&mut c);
            c
        })
        .clone();
    for f in models {
        let bytes = std::fs::read(dir.join(f)).unwrap();
        card.write_file(&format!("/404NEXT/{f}"), &bytes).unwrap();
    }
    let mut m = power_on(&build.update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(3200)).unwrap();
    Some(m)
}

/// Opens the drums, from the menu; their loops of noise are made in some three seconds.
fn drums(m: &mut Machine) {
    with(m, "FUNC", &["SUB PAD"]);
    wait(m, ms(1500)).unwrap();
    m.bus.knob(0, 716);
    wait(m, ms(500)).unwrap();
    tap(m, b("REC")).unwrap();
    let seen = watch(m, ms(4000)).unwrap();
    assert!(seen.iter().any(|d| d.reads("P 1")), "no drums: {seen:?}");
}

/// Opens the generator from them, and waits for its models.
fn open(m: &mut Machine) {
    drums(m);
    tap(m, b("MARK")).unwrap();
    until(m, "P 1", 4000);
}

/// Waits for the display to read `text` steadily; how long that took.
fn until(m: &mut Machine, text: &str, most: u64) -> u64 {
    let from = m.bus.now;
    let mut seen = Vec::new();
    let mut steady = 0;
    while m.bus.now < from + ms(most) {
        wait(m, ms(10)).unwrap();
        let d = display(m);
        steady = if d.reads(text) { steady + 1 } else { 0 };
        if steady == 20 {
            return (m.bus.now - from) / ms(1) - 200;
        }
        if seen.last() != Some(&d) {
            seen.push(d);
        }
    }
    panic!("{text} never came: {seen:?}");
}

/// Holds a button while the others are tapped.
fn with(m: &mut Machine, held: &str, taps: &[&str]) {
    m.bus.button(b(held), true);
    wait(m, ms(100)).unwrap();
    for t in taps {
        tap(m, b(t)).unwrap();
    }
    m.bus.button(b(held), false);
    wait(m, ms(100)).unwrap();
}

/// The pattern heard, from its first sound, once all is quiet: two seconds of it, then stopped.
fn play(m: &mut Machine) -> Vec<[i16; 2]> {
    for _ in 0..40 {
        m.bus.wsp.take_output();
        wait(m, ms(200)).unwrap();
        if m.bus.wsp.take_output().iter().all(|f| *f == [0, 0]) {
            break;
        }
    }
    tap(m, b("SUB PAD")).unwrap();
    wait(m, ms(2200)).unwrap();
    let o = m.bus.wsp.take_output();
    tap(m, b("SUB PAD")).unwrap();
    let at = o.iter().position(|f| *f != [0, 0]).expect("silence");
    o[at..at + 88_200].to_vec()
}

fn loud(o: &[[i16; 2]]) -> f64 {
    let sum: f64 = o.iter().map(|f| f64::from(f[0]).powi(2)).sum();
    (sum / o.len() as f64).sqrt()
}

/// How far apart two patterns are, from 0 (the same) to about 1: by their loudness every 20 ms, as the drums' noise is
/// never twice the same.
fn apart(a: &[[i16; 2]], b: &[[i16; 2]]) -> f64 {
    let part = |o: &[[i16; 2]]| o.chunks(882).map(loud).collect::<Vec<_>>();
    let (a, b) = (part(a), part(b));
    let sum = |f: &dyn Fn(usize) -> f64| (0..a.len()).map(f).sum::<f64>();
    sum(&|i| (a[i] - b[i]).abs()) / sum(&|i| a[i] + b[i])
}

fn drums_file(m: &mut Machine) -> Option<Vec<u8>> {
    let card = &mut m.bus.sdhi.card.as_mut().unwrap().contents;
    card.read_file("/404NEXT/DRUMS.BIN").ok()
}

fn undo_file(m: &mut Machine) -> Option<Vec<u8>> {
    let card = &mut m.bus.sdhi.card.as_mut().unwrap().contents;
    card.read_file("/404NEXT/GENUNDO.BIN").ok()
}

/// The drums' file after a change to them (their level), which saves them all.
fn saved(m: &mut Machine) -> Vec<u8> {
    m.bus.knob(2, 300);
    wait(m, ms(300)).unwrap();
    m.bus.knob(2, 900);
    wait(m, ms(2500)).unwrap();
    drums_file(m).expect("the drums were not saved")
}

fn near(what: &str, a: &[[i16; 2]], b: &[[i16; 2]]) -> bool {
    let d = apart(a, b);
    println!("{what}: {d:.3} apart");
    d < 0.1
}

/// PATTERN SELECT, let go: shows that it works, then the pattern heard.
fn make(m: &mut Machine) {
    m.bus.button(b("PATTERN SELECT"), true);
    wait(m, ms(60)).unwrap();
    m.bus.button(b("PATTERN SELECT"), false);
    let from = m.bus.now;
    // For a moment only, when it is quick.
    while !display(m).reads("GEn") {
        assert!(m.bus.now < from + ms(1000), "nothing is made");
        wait(m, ms(10)).unwrap();
    }
    until(m, "P 1", 4000);
    println!("made in {} ms", (m.bus.now - from) / ms(1) - 200);
}

#[test]
fn a_key_makes_a_drum() {
    let Some(mut m) = machine(&MODELS) else {
        return;
    };
    open(&mut m);
    assert!(lit(&mut m, b("MARK")) && !lit(&mut m, b("2")));
    let mut last = Vec::new();
    for _ in 0..2 {
        m.bus.wsp.take_output();
        tap(&mut m, b("2")).unwrap();
        wait(&mut m, ms(1500)).unwrap();
        let o = m.bus.wsp.take_output();
        assert!(loud(&o) > 10.0, "no drum heard: {}", loud(&o));
        assert!(last != o, "the same drum again");
        last = o;
    }
    assert!(lit(&mut m, b("2")) && !lit(&mut m, b("3")));
}

#[test]
fn pattern_select_makes_patterns() {
    let Some(mut m) = machine(&MODELS) else {
        return;
    };
    drums(&mut m);
    let before = play(&mut m);
    tap(&mut m, b("MARK")).unwrap();
    until(&mut m, "P 1", 4000);
    assert!(near("the drums at first", &play(&mut m), &before));
    make(&mut m);
    assert!(lit(&mut m, b("PATTERN SELECT")) && !lit(&mut m, b("1")));
    let first = play(&mut m);
    assert!(loud(&first) > 10.0 && !near("new patterns", &first, &before));
    // Held with a pad: another of them. The set stays.
    with(&mut m, "PATTERN SELECT", &["7"]);
    until(&mut m, "P 7", 1000);
    assert!(!near("pattern 7", &play(&mut m), &first));
    with(&mut m, "PATTERN SELECT", &["1"]);
    until(&mut m, "P 1", 1000);
    assert!(near("pattern 1 again", &play(&mut m), &first));
}

/// SHIFT and PATTERN SELECT: drums too. Then CANCEL: the drums as they were, and nothing on the card.
#[test]
fn it_makes_all_and_leaves_nothing() {
    let Some(mut m) = machine(&MODELS) else {
        return;
    };
    drums(&mut m);
    let want = saved(&mut m.clone());
    tap(&mut m, b("MARK")).unwrap();
    until(&mut m, "P 1", 4000);
    m.bus.button(b("FUNC"), true);
    wait(&mut m, ms(100)).unwrap();
    make(&mut m);
    m.bus.button(b("FUNC"), false);
    for k in ["1", "2", "3", "4", "5", "6", "7", "8"] {
        assert!(lit(&mut m, b(k)), "key {k}");
    }
    assert!(!lit(&mut m, b("9")));
    tap(&mut m, b("CANCEL")).unwrap();
    wait(&mut m, ms(1500)).unwrap();
    assert!(!lit(&mut m, b("MARK")));
    assert!(drums_file(&mut m).is_none(), "something was saved");
    assert!(saved(&mut m.clone()) == want, "the drums saved are others");
    // And again: the memory was given back.
    for _ in 0..3 {
        tap(&mut m, b("MARK")).unwrap();
        until(&mut m, "P 1", 4000);
        make(&mut m);
        tap(&mut m, b("CANCEL")).unwrap();
        wait(&mut m, ms(500)).unwrap();
    }
}

/// REC keeps the patterns made, the drums made and nothing else; DEL undoes it, also after a power cycle, but for what
/// is not the generator's.
#[test]
fn rec_keeps_and_del_undoes() {
    let Some(mut m) = machine(&MODELS) else {
        return;
    };
    let sounds = |b: &[u8], k: usize| b[4 + 84 * k..88 + 84 * k].to_vec();
    let pattern = |b: &[u8], n: usize| b[1348 + 226 * n..1574 + 226 * n].to_vec();
    drums(&mut m);
    let old = saved(&mut m);
    tap(&mut m, b("MARK")).unwrap();
    until(&mut m, "P 1", 4000);
    // Nothing made: nothing to keep, nor to undo.
    tap(&mut m, b("REC")).unwrap();
    tap(&mut m, b("DEL")).unwrap();
    wait(&mut m, ms(1000)).unwrap();
    assert!(undo_file(&mut m).is_none() && !lit(&mut m, b("DEL")));
    tap(&mut m, b("2")).unwrap();
    wait(&mut m, ms(500)).unwrap();
    make(&mut m);
    with(&mut m, "PATTERN SELECT", &["7"]);
    until(&mut m, "P 7", 1000);
    let heard = play(&mut m);
    tap(&mut m, b("REC")).unwrap();
    until(&mut m, "don", 1000);
    assert!(lit(&mut m, b("DEL")) && undo_file(&mut m).as_ref() == Some(&old));
    wait(&mut m, ms(1000)).unwrap();
    let new = drums_file(&mut m).unwrap();
    for k in 0..16 {
        assert_eq!(sounds(&new, k) != sounds(&old, k), k == 1, "sound {k}");
    }
    for n in 0..16 {
        assert_eq!(pattern(&new, n) != pattern(&old, n), n < 12, "pattern {n}");
    }
    assert_eq!(new[5004], 6, "the chain begins with the pattern heard");
    // Another pattern of the same set, kept: what DEL gives back stays what it was.
    with(&mut m, "PATTERN SELECT", &["3"]);
    until(&mut m, "P 3", 1000);
    tap(&mut m, b("REC")).unwrap();
    wait(&mut m, ms(1500)).unwrap();
    assert!(undo_file(&mut m).as_ref() == Some(&old));
    assert_eq!(drums_file(&mut m).unwrap()[5004], 2);
    with(&mut m, "PATTERN SELECT", &["7"]);
    until(&mut m, "P 7", 1000);
    tap(&mut m, b("REC")).unwrap();
    wait(&mut m, ms(1500)).unwrap();
    // It is the drums' own from now on.
    tap(&mut m, b("CANCEL")).unwrap();
    until(&mut m, "P 7", 2000);
    assert!(near("kept", &play(&mut m), &heard));
    let card = m.bus.sdhi.card.as_ref().unwrap().contents.clone();
    let mut m = power_on(&build().unwrap().update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(3200)).unwrap();
    with(&mut m, "FUNC", &["SUB PAD"]);
    wait(&mut m, ms(1500)).unwrap();
    m.bus.knob(0, 716);
    wait(&mut m, ms(500)).unwrap();
    tap(&mut m, b("REC")).unwrap();
    until(&mut m, "P 7", 4000);
    wait(&mut m, ms(3500)).unwrap();
    assert!(near("after a power cycle", &play(&mut m), &heard));
    tap(&mut m, b("MARK")).unwrap();
    wait(&mut m, ms(3000)).unwrap();
    assert!(lit(&mut m, b("DEL")));
    tap(&mut m, b("DEL")).unwrap();
    until(&mut m, "Und", 1000);
    wait(&mut m, ms(1500)).unwrap();
    assert!(!lit(&mut m, b("DEL")) && undo_file(&mut m).is_none());
    assert!(
        drums_file(&mut m).unwrap() == old,
        "not the drums as they were"
    );
}

fn sound(bank: &[u8], k: usize) -> &[u8] {
    &bank[4 + 84 * k..88 + 84 * k]
}

fn pattern(bank: &[u8], n: usize) -> &[u8] {
    &bank[1348 + 226 * n..1574 + 226 * n]
}

/// How many steps of the 12 patterns, on any track, have a hit.
fn hits(bank: &[u8]) -> usize {
    let lanes = |n| pattern(bank, n)[..192].chunks(48);
    let hit = |t: &&u8| **t & 15 != 0;
    (0..12)
        .flat_map(lanes)
        .map(|l| l[..16].iter().filter(hit).count())
        .sum()
}

/// REC: the drums' file with what was made.
fn kept(m: &mut Machine) -> Vec<u8> {
    tap(m, b("REC")).unwrap();
    until(m, "don", 2000);
    wait(m, ms(2000)).unwrap();
    drums_file(m).unwrap()
}

/// MARK makes the pattern heard again, and that one alone.
#[test]
fn mark_redoes_the_pattern_heard() {
    let Some(mut m) = machine(&MODELS) else {
        return;
    };
    open(&mut m);
    // Of no set there is nothing to redo.
    tap(&mut m, b("MARK")).unwrap();
    until(&mut m, "Set", 500);
    until(&mut m, "P 1", 2000);
    assert!(!lit(&mut m, b("REC")));
    make(&mut m);
    with(&mut m, "PATTERN SELECT", &["7"]);
    until(&mut m, "P 7", 1000);
    let mut before = kept(&mut m);
    for _ in 0..2 {
        tap(&mut m, b("MARK")).unwrap();
        until(&mut m, "P 7", 4000);
        let after = kept(&mut m);
        for n in 0..16 {
            assert_eq!(
                pattern(&after, n) != pattern(&before, n),
                n == 6,
                "pattern {n}"
            );
        }
        assert!(
            (0..16).all(|k| sound(&after, k) == sound(&before, k)),
            "the sounds"
        );
        assert_eq!(after[5000..], before[5000..], "the chain");
        before = after;
    }
}

/// CTRL 1: the type of the last key pressed; what the others make stays.
#[test]
fn a_knob_sets_the_type() {
    let Some(mut m) = machine(&MODELS) else {
        return;
    };
    open(&mut m);
    tap(&mut m, b("3")).unwrap();
    wait(&mut m, ms(1000)).unwrap();
    // The same keys at the same times draw the same: only the type tells the two apart. A clap is the third of the 17
    // types, a cowbell the ninth.
    let mut made = [("CLP", 20), ("bEL", 64), ("CLP", 23)].map(|(name, at)| {
        let mut m = m.clone();
        m.bus.knob(0, 1000);
        wait(&mut m, ms(300)).unwrap();
        m.bus.knob(0, at * 8);
        until(&mut m, name, 500);
        wait(&mut m, ms(1500)).unwrap();
        tap(&mut m, b("3")).unwrap();
        wait(&mut m, ms(1000)).unwrap();
        tap(&mut m, b("4")).unwrap();
        wait(&mut m, ms(1000)).unwrap();
        kept(&mut m)
    });
    let last = made[2].clone();
    assert!(sound(&made[0], 2) == sound(&last, 2), "not the same clap");
    assert!(sound(&made[1], 2) != sound(&last, 2), "a cowbell is a clap");
    assert!(
        made.iter_mut().all(|b| sound(b, 3) == sound(&last, 3)),
        "key 4 too"
    );
}

/// CTRL 3 takes hits from the set there is or adds some, at once; back in the middle, it is as it was made.
#[test]
fn a_knob_sets_the_density() {
    let Some(mut m) = machine(&MODELS) else {
        return;
    };
    open(&mut m);
    make(&mut m);
    let middle = kept(&mut m);
    let mut turned = [(0, "H 0"), (1023, "100"), (512, "H50")].map(|(at, shows)| {
        m.bus.knob(2, at);
        until(&mut m, shows, 1000);
        until(&mut m, "P 1", 2000);
        kept(&mut m)
    });
    println!(
        "hits: {}, {} in the middle, {}",
        hits(&turned[0]),
        hits(&middle),
        hits(&turned[1])
    );
    assert!(hits(&turned[0]) * 4 < hits(&middle) * 3);
    assert!(hits(&turned[1]) * 4 > hits(&middle) * 5);
    assert!(turned[2] == middle, "not as it was made");
    // The next set is made as the knob says.
    m.bus.knob(2, 0);
    until(&mut m, "H 0", 1000);
    until(&mut m, "P 1", 2000);
    make(&mut m);
    turned[0] = kept(&mut m);
    assert!(hits(&turned[0]) * 4 < hits(&middle) * 3);
}

/// CTRL 2: kits drawn close to the usual are more alike than wild ones.
#[test]
fn a_knob_sets_the_daring() {
    let Some(mut m) = machine(&MODELS) else {
        return;
    };
    open(&mut m);
    let mut spread = |at, shows: &str| {
        m.bus.knob(1, at);
        until(&mut m, shows, 1000);
        let kits: Vec<_> = (0..4)
            .map(|_| {
                for k in ["1", "2", "3", "4", "5", "6", "7", "8"] {
                    tap(&mut m, b(k)).unwrap();
                    wait(&mut m, ms(150)).unwrap();
                }
                wait(&mut m, ms(500)).unwrap();
                kept(&mut m)
            })
            .collect();
        // How far apart the numbers of a key's sounds are, from one kit to the next.
        let number =
            |b: &[u8], i: usize| f64::from(u16::from_be_bytes([b[4 + 2 * i], b[5 + 2 * i]]));
        kits.windows(2)
            .flat_map(|w| (0..8 * 42).map(move |i| (number(&w[0], i) - number(&w[1], i)).abs()))
            .sum::<f64>()
    };
    let (safe, wild) = (spread(0, "d 0"), spread(1023, "100"));
    println!("wild kits are {:.1} times as far apart", wild / safe);
    assert!(wild > 1.5 * safe);
}

/// From the generator to 1.07's own patterns: REC, CANCEL, and the conversion.
#[test]
fn what_it_keeps_converts() {
    let Some(mut m) = machine(&MODELS) else {
        return;
    };
    open(&mut m);
    m.bus.button(b("FUNC"), true);
    wait(&mut m, ms(100)).unwrap();
    make(&mut m);
    m.bus.button(b("FUNC"), false);
    tap(&mut m, b("REC")).unwrap();
    until(&mut m, "don", 1000);
    tap(&mut m, b("CANCEL")).unwrap();
    until(&mut m, "P 1", 2000);
    // That pattern alone, not those the model has follow it.
    with(&mut m, "PATTERN SELECT", &["1"]);
    let want = play(&mut m);
    with(&mut m, "FUNC", &["RESAMPLE"]);
    until(&mut m, "A--", 3000);
    tap(&mut m, b("REC")).unwrap();
    wait(&mut m, ms(300)).unwrap();
    tap(&mut m, b("5")).unwrap();
    tap(&mut m, b("REC")).unwrap();
    until(&mut m, "don", 60_000);
    until(&mut m, "P 1", 5000);
    for _ in 0..2 {
        tap(&mut m, b("CANCEL")).unwrap();
        wait(&mut m, ms(300)).unwrap();
    }
    tap(&mut m, b("PATTERN SELECT")).unwrap();
    wait(&mut m, ms(300)).unwrap();
    m.bus.wsp.take_output();
    tap(&mut m, b("5")).unwrap();
    wait(&mut m, ms(2400)).unwrap();
    let o = m.bus.wsp.take_output();
    let at = o.iter().position(|f| *f != [0, 0]).expect("silence");
    assert!(near("converted", &o[at..at + 88_200], &want));
}

/// 1.07 restarts its streams of sound, a hole of up to a block, when it finds that no block came since it last looked. It
/// looks after each of the ticks that the models work in, and after a long one twice in a row (`h_tick`, browser/host.c).
#[test]
fn the_streams_are_not_restarted() {
    let Some(mut m) = machine(&MODELS) else {
        return;
    };
    let restarts = |m: &Machine| m.bus.peek(0x0C13_7934, 4).unwrap();
    open(&mut m);
    tap(&mut m, b("SUB PAD")).unwrap();
    let before = restarts(&m);
    for _ in 0..5 {
        m.bus.button(b("FUNC"), true);
        wait(&mut m, ms(100)).unwrap();
        m.bus.button(b("PATTERN SELECT"), true);
        wait(&mut m, ms(60)).unwrap();
        m.bus.button(b("PATTERN SELECT"), false);
        m.bus.button(b("FUNC"), false);
        until(&mut m, "GEn", 1000);
        wait(&mut m, ms(1200)).unwrap();
    }
    assert_eq!(restarts(&m), before);
}

/// While patterns are made, the drums that play are the same to the sample: the interrupt that plays them and the
/// generator each keep their floating-point numbers. And interrupts are never off for long: 1.07's audio needs one
/// every 32 samples, 145,000 cycles.
#[test]
fn it_works_in_the_background() {
    let Some(mut m) = machine(&MODELS) else {
        return;
    };
    open(&mut m);
    tap(&mut m, b("SUB PAD")).unwrap();
    wait(&mut m, ms(300)).unwrap();
    let mut alone = m.clone();
    let slot = 0x0CE5_BC54..0x0CE6_1C54u32;
    m.bus.wsp.take_output();
    alone.bus.wsp.take_output();
    let began = m.bus.now;
    m.bus.button(b("PATTERN SELECT"), true);
    wait(&mut m, ms(60)).unwrap();
    m.bus.button(b("PATTERN SELECT"), false);
    // Instructions in a row with interrupts off, in the generator's own code.
    let (from, mut run, mut most, mut made) = (m.bus.now, 0u64, 0u64, 0u64);
    let (mut first, mut last) = (0, 0);
    while m.bus.now < from + ms(640) {
        assert!(m.step().is_none());
        if slot.contains(&(m.cpu.pc & 0x1FFF_FFFF)) && m.cpu.imask() == 15 {
            run += 1;
            made += 1;
            last = m.bus.now;
            if first == 0 {
                first = last;
            }
        } else {
            most = most.max(run);
            run = 0;
        }
    }
    println!("{made} instructions, at most {most} in a row with interrupts off");
    assert!(made > 5_000_000, "nothing was made: {made}");
    assert!(most < 6_000, "{most} instructions with interrupts off");
    wait(&mut alone, ms(700)).unwrap();
    let (got, want) = (m.bus.wsp.take_output(), alone.bus.wsp.take_output());
    // Up to where the last step ends (the patterns come after it), less the 5 ms that the output runs ahead.
    let at = |t: u64| ((t - began) * 441 / ms(10)) as usize;
    let (first, last) = (at(first), at(last) - 220);
    assert!(last - first > 5_000 && loud(&want[first..last]) > 10.0);
    println!("made from sample {first} to {last}");
    let other = (0..last).find(|i| got[*i] != want[*i]);
    assert!(
        other.is_none(),
        "the drums that played changed at {other:?}"
    );
}

#[test]
fn without_its_files_it_says_so() {
    let Some(mut m) = machine(&MODELS[..1]) else {
        return;
    };
    drums(&mut m);
    tap(&mut m, b("MARK")).unwrap();
    until(&mut m, "Err", 3000);
    tap(&mut m, b("1")).unwrap();
    tap(&mut m, b("PATTERN SELECT")).unwrap();
    until(&mut m, "Err", 1000);
    tap(&mut m, b("CANCEL")).unwrap();
    until(&mut m, "P 1", 1000);
}

/// The generator plays its drums alone: the bass's line of that pattern is heard on the drums' page only.
#[test]
fn the_bass_is_silent_in_it() {
    let Some(mut m) = machine(&MODELS) else {
        return;
    };
    // The file as the page first writes it, then a line of low notes on pattern 1.
    drums(&mut m);
    tap(&mut m, b("LO-FI")).unwrap();
    m.bus.knob(2, 100);
    wait(&mut m, ms(300)).unwrap();
    m.bus.knob(2, 1023);
    wait(&mut m, ms(1500)).unwrap();
    let mut card = m.bus.sdhi.remove().unwrap();
    let mut file = card.read_file("/404NEXT/BASS.BIN").unwrap();
    let sounds = |card: Card| {
        let update = &build().unwrap().update;
        let mut m = power_on(update, Some(card), &[]).unwrap();
        m.bus.wsp.set_effects(false);
        wait(&mut m, ms(3200)).unwrap();
        open(&mut m);
        let inside = play(&mut m);
        tap(&mut m, b("CANCEL")).unwrap();
        wait(&mut m, ms(1500)).unwrap();
        assert!(display(&mut m).reads("P 1"), "{}", display(&mut m));
        (inside, play(&mut m))
    };
    let (inside, page) = sounds(card.clone());
    for s in 0..16 {
        file[4 + 16 * 12 + s * 4..][..4].copy_from_slice(&[33, 1, 0, 100]);
    }
    card.write_file("/404NEXT/BASS.BIN", &file).unwrap();
    let (inside_bass, page_bass) = sounds(card);
    let (quiet, heard) = (apart(&inside, &inside_bass), apart(&page, &page_bass));
    println!("apart: {quiet:.3} in the generator, {heard:.3} on the page");
    assert!(quiet < 0.05, "{quiet}");
    assert!(heard > 0.15, "{heard}");
}
