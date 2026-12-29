//! The conversion (`firmware/src/firmware/convert`) in the emulator: a pattern of the drums made into samples and a pattern
//! of 1.07's sounds as the drums do, at their tempo, also after a power cycle; it asks before it replaces, and stops.
//! Skipped as `drums.rs` is.

use std::sync::OnceLock;

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{display, format_card, lit, power_on, tap, wait, watch};
use four0four_next_machine::panel::{Button, button};

mod common;
use common::build;

const SMPL: &str = "/ROLAND/SP-404SX/SMPL";

fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

/// Powered on with `card`, effects off, on the Play page.
fn on(card: Card) -> Machine {
    let mut m = power_on(&build().unwrap().update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(3200)).unwrap();
    m
}

/// With these drums (or their own), on their page, with their loops of noise made.
fn drums(bank: Option<&[u8]>) -> Option<Machine> {
    let build = build()?;
    static CARD: OnceLock<Card> = OnceLock::new();
    let mut card = CARD
        .get_or_init(|| {
            let blank = Card::formatted_on_pc(DEFAULT_SIZE).unwrap();
            let mut c = format_card(&build.update, blank).unwrap();
            build.install(&mut c);
            c
        })
        .clone();
    if let Some(bank) = bank {
        card.write_file("/404NEXT/DRUMS.BIN", bank).unwrap();
    }
    let mut m = on(card);
    with(&mut m, "FUNC", &["SUB PAD"]);
    wait(&mut m, ms(1500)).unwrap();
    m.bus.knob(0, 600);
    wait(&mut m, ms(500)).unwrap();
    tap(&mut m, b("REC")).unwrap();
    until(&mut m, "P 1", 4000);
    wait(&mut m, ms(3500)).unwrap();
    Some(m)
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

fn until(m: &mut Machine, text: &str, most: u64) {
    let from = m.bus.now;
    let mut seen = Vec::new();
    while m.bus.now < from + ms(most) {
        wait(m, ms(10)).unwrap();
        let d = display(m);
        if d.reads(text) {
            return;
        }
        if seen.last() != Some(&d) {
            seen.push(d);
        }
    }
    panic!("{text} never came: {seen:?}");
}

fn file(m: &mut Machine, path: &str) -> Option<Vec<u8>> {
    let card = &mut m.bus.sdhi.card.as_mut().unwrap().contents;
    card.read_file(path).ok()
}
fn sample(m: &mut Machine, bank: char, pad: usize) -> Option<Vec<u8>> {
    file(m, &format!("{SMPL}/{bank}{pad:07}.WAV"))
}

/// Waits for silence; then what is heard from its first sound on, for `len` ms, once `start` is tapped, and tapped again.
fn heard(m: &mut Machine, start: &str, len: u64) -> Vec<[i16; 2]> {
    for _ in 0..40 {
        m.bus.wsp.take_output();
        wait(m, ms(200)).unwrap();
        if m.bus.wsp.take_output().iter().all(|f| *f == [0, 0]) {
            break;
        }
    }
    tap(m, b(start)).unwrap();
    wait(m, ms(len + 400)).unwrap();
    let o = m.bus.wsp.take_output();
    tap(m, b(start)).unwrap();
    let at = o.iter().position(|f| *f != [0, 0]).expect("silence");
    o[at..at + (len * 441 / 10) as usize].to_vec()
}

fn loud(o: &[[i16; 2]]) -> f64 {
    let sum: f64 = o.iter().map(|f| f64::from(f[0]).powi(2)).sum();
    (sum / o.len() as f64).sqrt()
}

/// How far apart two patterns are, from 0 (the same) to about 1: by their loudness every 20 ms.
fn apart(a: &[[i16; 2]], b: &[[i16; 2]]) -> f64 {
    let part = |o: &[[i16; 2]]| o.chunks(882).map(loud).collect::<Vec<_>>();
    let (a, b) = (part(a), part(b));
    let sum = |f: &dyn Fn(usize) -> f64| (0..a.len()).map(f).sum::<f64>();
    sum(&|i| (a[i] - b[i]).abs()) / sum(&|i| a[i] + b[i])
}

/// To the conversion, and through it, to bank B and the pattern's pad `to` of the bank shown.
fn convert(m: &mut Machine, to: &str) {
    with(m, "FUNC", &["RESAMPLE"]);
    until(m, "A--", 2000);
    tap(m, b("BANK B/G")).unwrap();
    until(m, "b--", 500);
    tap(m, b("REC")).unwrap();
    until(m, "A--", 2000);
    assert!(lit(m, b("PATTERN SELECT")));
    tap(m, b(to)).unwrap();
    until(m, &format!("A {to}"), 500);
    tap(m, b("REC")).unwrap();
}

/// From the drums' page to 1.07's patterns, and pattern `pad`, from its first sound.
fn pattern(m: &mut Machine, pad: &str, len: u64) -> Vec<[i16; 2]> {
    for _ in 0..2 {
        tap(m, b("CANCEL")).unwrap();
        wait(m, ms(300)).unwrap();
    }
    tap(m, b("PATTERN SELECT")).unwrap();
    wait(m, ms(300)).unwrap();
    heard(m, pad, len)
}

/// The drums' first bank, which a change of their level has them write, without its effects: a pattern of 1.07's has none.
fn bank() -> Option<Vec<u8>> {
    static BANK: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    BANK.get_or_init(|| {
        let mut m = drums(None)?;
        m.bus.knob(2, 300);
        wait(&mut m, ms(300)).unwrap();
        m.bus.knob(2, 800);
        wait(&mut m, ms(2500)).unwrap();
        let mut bank = file(&mut m, "/404NEXT/DRUMS.BIN").expect("the drums were not saved");
        for n in 0..16 {
            let fx = 4 + 16 * 84 + n * 226 + 4 * 48;
            bank[fx..fx + 16].fill(0);
        }
        Some(bank)
    })
    .clone()
}

/// Pattern `n` of the drums, then converted, then after a power cycle: the same, but for the noise.
fn as_the_drums(n: &str) {
    let Some(mut bank) = bank() else { return };
    // Another tempo than 1.07's at first, and some swing.
    let bpm = 4 + 16 * 84 + 16 * 226 + 32;
    assert_eq!(bank[bpm], 120);
    bank[bpm] = 126;
    bank[bpm + 1] = 4;
    let mut m = drums(Some(&bank)).unwrap();
    with(&mut m, "PATTERN SELECT", &[n]);
    until(&mut m, &format!("P {n}"), 500);
    let bars = 3800;
    let want = heard(&mut m, "SUB PAD", bars);
    convert(&mut m, "3");
    let from = m.bus.now;
    until(&mut m, "don", 60_000);
    println!("pattern {n}: made in {} ms", (m.bus.now - from) / ms(1));
    until(&mut m, &format!("P {n}"), 3000);
    for pad in 1..=8 {
        assert!(sample(&mut m, 'B', pad).is_some(), "no sample on B{pad}");
    }
    assert!(file(&mut m, "/404NEXT/BOUNCE.WAV").is_none());
    let got = pattern(&mut m, "3", bars);
    let d = apart(&got, &want);
    println!(
        "pattern {n}: {d:.3} apart, {:.0} against {:.0}",
        loud(&got),
        loud(&want)
    );
    assert!(d < 0.12, "pattern {n}: {d:.3} apart");
    let card = m.bus.sdhi.card.as_ref().unwrap().contents.clone();
    let mut m = on(card);
    tap(&mut m, b("PATTERN SELECT")).unwrap();
    wait(&mut m, ms(300)).unwrap();
    let d = apart(&heard(&mut m, "3", bars), &got);
    println!("pattern {n}, after a power cycle: {d:.3} apart");
    assert!(d < 0.02, "pattern {n}, after a power cycle: {d:.3} apart");
}

#[test]
fn pattern_1_plays_as_the_drums_do() {
    as_the_drums("1");
}

#[test]
fn pattern_4_plays_as_the_drums_do() {
    as_the_drums("4");
}

#[test]
fn pattern_8_plays_as_the_drums_do() {
    as_the_drums("8");
}

#[test]
fn it_asks_before_it_replaces_and_stops() {
    let Some(mut m) = drums(None) else { return };
    convert(&mut m, "3");
    until(&mut m, "b 3", 30_000);
    tap(&mut m, b("CANCEL")).unwrap();
    until(&mut m, "End", 5000);
    wait(&mut m, ms(1500)).unwrap();
    assert!(sample(&mut m, 'B', 1).is_some() && sample(&mut m, 'B', 8).is_none());
    assert!(file(&mut m, "/ROLAND/SP-404SX/PTN/PTN00003.BIN").is_none());
    // Again: the first pads have samples now.
    tap(&mut m, b("REC")).unwrap();
    until(&mut m, "rEP", 500);
    tap(&mut m, b("CANCEL")).unwrap();
    until(&mut m, "A 3", 500);
    tap(&mut m, b("REC")).unwrap();
    until(&mut m, "rEP", 500);
    tap(&mut m, b("REC")).unwrap();
    until(&mut m, "don", 60_000);
    assert!(file(&mut m, "/ROLAND/SP-404SX/PTN/PTN00003.BIN").is_some());
    // CANCEL from its first screen: the drums.
    until(&mut m, "P 1", 3000);
    with(&mut m, "FUNC", &["RESAMPLE"]);
    until(&mut m, "PAd", 1000);
    tap(&mut m, b("CANCEL")).unwrap();
    until(&mut m, "P 1", 1000);
    // An empty pattern has nothing to give.
    with(&mut m, "DEL", &["PATTERN SELECT"]);
    wait(&mut m, ms(1200)).unwrap();
    with(&mut m, "FUNC", &["RESAMPLE"]);
    until(&mut m, "A--", 2000);
    tap(&mut m, b("REC")).unwrap();
    let seen = watch(&mut m, ms(500)).unwrap();
    assert!(seen.iter().any(|d| d.reads("EnP")), "{seen:?}");
}
