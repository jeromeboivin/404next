//! Step entry and the notes of EXTRAfirmware 2.40 and later, recorded on channels of their own: the chop slices it
//! enters, and those and the chromatic notes it keeps in a pattern opened, changed and saved. A scripted session can't
//! put such a pattern on the card, or read it: its codec knows pads only. Skipped without the stock file, python3 or the SH cross compiler
//! (see `common`).

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{display, format_card, lit, power_on, tap, wait, watch};
use four0four_next_machine::panel::{Button, button};
use four0four_next_pads::{Audio, PadId, Pads};

mod common;
use common::{Build, build};

const PATTERN: &str = "/ROLAND/SP-404SX/PTN/PTN00001.BIN";

fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

#[test]
fn notes_naming_no_pad_are_kept() {
    let Some(build) = build() else { return };
    let mut card =
        format_card(&build.update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
    build.install(&mut card);
    let before: [[u8; 8]; 6] = [
        [24, 64, 0x42, 0, 90, 64, 0, 24],   // a chromatic note of bank A
        [24, 47, 0x40, 0, 100, 64, 0, 24],  // pad A1, on step 2
        [0, 48, 0x4C, 0, 80, 64, 1, 4],     // pad A2 as a slice, which it isn't now
        [255, 127, 0x8B, 0, 70, 64, 0, 24], // a chromatic note of bank J, by MIDI
        [81, 0x80, 0, 0, 0, 0, 0, 0],       // up to the end of the bar
        [0, 0x8C, 0, 0, 0, 0, 0, 0],
    ];
    let trailer = [0, 1, 0, 0, 0, 0, 0, 0];
    let mut file = before.concat();
    file.extend(trailer);
    card.create_dir("/ROLAND/SP-404SX/PTN").unwrap();
    card.write_file(PATTERN, &file).unwrap();
    let mut m = power_on(&build.update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(3200)).unwrap();

    // The menu, step entry, pattern A1.
    m.bus.button(b("FUNC"), true);
    wait(&mut m, ms(100)).unwrap();
    tap(&mut m, b("SUB PAD")).unwrap();
    m.bus.button(b("FUNC"), false);
    let seen = watch(&mut m, ms(1500)).unwrap();
    assert!(seen.iter().any(|d| d.reads("Lib")), "no menu: {seen:?}");
    m.bus.knob(0, 400); // the second of four
    let seen = watch(&mut m, ms(500)).unwrap();
    assert!(seen.iter().any(|d| d.reads("StP")), "not in it: {seen:?}");
    tap(&mut m, b("REC")).unwrap();
    wait(&mut m, ms(500)).unwrap();
    tap(&mut m, b("1")).unwrap();
    let seen = watch(&mut m, ms(1000)).unwrap();
    assert!(seen.iter().any(|d| d.reads(" 1.1")), "not open: {seen:?}");

    // Step 8, for the sample chosen: the first pad in the pattern, not the note before it. Then CANCEL saves.
    tap(&mut m, b("8")).unwrap();
    wait(&mut m, ms(300)).unwrap();
    tap(&mut m, b("CANCEL")).unwrap();
    wait(&mut m, ms(2000)).unwrap();

    let card = &mut m.bus.sdhi.card.as_mut().unwrap().contents;
    let saved = card.read_file(PATTERN).unwrap();
    let saved: Vec<&[u8]> = saved.chunks(8).collect();
    let mut want = before.to_vec();
    want[3][0] = 120; // from tick 48 to the new hit on step 8, at 168
    want.splice(4..5, [[216, 47, 0x40, 0, 127, 64, 0, 24]]); // to the end, at 384
    want.push(trailer);
    assert_eq!(saved, want);
}

/// Four tones of half a second: pad A1 cut into four slices plays one on each.
const TONES: [f64; 4] = [300.0, 500.0, 700.0, 900.0];

/// The four tones on pad A1 and a fifth, 1200 Hz, on pad B1, with these records as pattern A1; on the Play page.
fn start(build: &Build, pattern: Option<&[[u8; 8]]>) -> Machine {
    let tones = |hz: &[f64]| {
        let wave = |hz: f64| {
            (0..22_050).map(move |i| {
                ((f64::from(i) * hz * std::f64::consts::TAU / 44_100.0).sin() * 3000.0) as i16
            })
        };
        Audio::from_samples(
            44_100,
            1,
            &hz.iter().copied().flat_map(wave).collect::<Vec<_>>(),
        )
    };
    let mut card =
        format_card(&build.update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
    build.install(&mut card);
    if let Some(p) = pattern {
        card.create_dir("/ROLAND/SP-404SX/PTN").unwrap();
        card.write_file(PATTERN, &p.concat()).unwrap();
    }
    let mut on = Pads::open(&mut card).unwrap();
    for (bank, sound) in [('A', tones(&TONES)), ('B', tones(&[1200.0]))] {
        on.import(PadId::new(bank, 1).unwrap(), &sound).unwrap();
    }
    drop(on);
    power(build, card)
}

fn power(build: &Build, card: Card) -> Machine {
    let mut m = power_on(&build.update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(5000)).unwrap(); // the slices of a chopped bank are in place too
    m
}

fn press(m: &mut Machine, names: &[&str]) {
    for n in names {
        tap(m, b(n)).unwrap();
    }
}

fn holding(m: &mut Machine, held: &str, names: &[&str]) {
    m.bus.button(b(held), true);
    wait(m, ms(150)).unwrap();
    press(m, names);
    m.bus.button(b(held), false);
    wait(m, ms(150)).unwrap();
}

/// Chooses a pad for the steps. 1.07 lights it while it sounds: the steps' lights must be right again by then.
fn choose(m: &mut Machine, names: &[&str]) {
    holding(m, "SUB PAD", names);
    wait(m, ms(1500)).unwrap();
}

/// Waits until the display shows `text`.
#[track_caller]
fn until(m: &mut Machine, text: &str) {
    let seen = watch(m, ms(3000)).unwrap();
    assert!(seen.iter().any(|d| d.reads(text)), "no {text:?}: {seen:?}");
}

/// Pad A1 cut into `n` slices, from the menu of pad `on`.
fn chop(m: &mut Machine, on: &str, n: u8) {
    press(m, &[on]);
    holding(m, "FUNC", &["MARK"]);
    for to in [700, 1000] {
        m.bus.knob(1, to);
        wait(m, ms(200)).unwrap();
    }
    m.bus.knob(2, 1023);
    wait(m, ms(200)).unwrap();
    let mut to = 0;
    loop {
        m.bus.knob(2, to);
        wait(m, ms(100)).unwrap();
        if display(m).reads(&format!("C{n:2}")) {
            break;
        }
        to += 20;
        assert!(to < 1024, "no {n} slices: {}", display(m));
    }
    press(m, &["REC"]);
    wait(m, ms(2500)).unwrap();
}

fn chop_off(m: &mut Machine) {
    press(m, &["1"]);
    m.bus.button(b("FUNC"), true);
    wait(m, ms(100)).unwrap();
    m.bus.button(b("MARK"), true);
    wait(m, ms(100)).unwrap();
    press(m, &["CANCEL"]);
    m.bus.button(b("MARK"), false);
    m.bus.button(b("FUNC"), false);
    wait(m, ms(2500)).unwrap();
}

/// Pattern A1 opened in step entry.
fn open(m: &mut Machine) {
    holding(m, "FUNC", &["SUB PAD"]);
    wait(m, ms(1500)).unwrap();
    m.bus.knob(0, 900);
    wait(m, ms(200)).unwrap();
    m.bus.knob(0, 400);
    until(m, "StP");
    press(m, &["REC"]);
    wait(m, ms(500)).unwrap();
    press(m, &["1"]);
    wait(m, ms(1000)).unwrap();
    assert!(display(m).reads(" 1.1"), "not open: {}", display(m));
}

/// Saved, and out of step entry and the menu.
fn save(m: &mut Machine) {
    press(m, &["CANCEL"]);
    wait(m, ms(2000)).unwrap();
    for _ in 0..2 {
        press(m, &["CANCEL"]);
        wait(m, ms(500)).unwrap();
    }
}

/// The lit steps of the page, 1 to 8.
fn steps(m: &mut Machine) -> Vec<u8> {
    wait(m, ms(300)).unwrap();
    (1..=8).filter(|k| lit(m, b(&k.to_string()))).collect()
}

/// Pattern A1's notes on the card, whole records but for the time to the next.
fn notes(m: &mut Machine) -> Vec<[u8; 7]> {
    let card = &mut m.bus.sdhi.card.as_mut().unwrap().contents;
    let file = card.read_file(PATTERN).unwrap();
    file.chunks(8)
        .take_while(|r| r[1] != 0x8C)
        .filter(|r| r[1] < 0x80)
        .map(|r| r[1..].try_into().unwrap())
        .collect()
}

/// Pattern A1 played for its bar, from the Play page: which of the four tones and of pad B1's are in it.
fn heard(m: &mut Machine) -> [bool; 5] {
    press(m, &["PATTERN SELECT"]);
    wait(m, ms(500)).unwrap();
    press(m, &["1"]);
    m.bus.wsp.take_output();
    wait(m, ms(2000)).unwrap();
    let out = m.bus.wsp.take_output();
    press(m, &["1", "PATTERN SELECT"]);
    wait(m, ms(500)).unwrap();
    let amplitude = |f: &[[i16; 2]], hz: f64| {
        let w = hz * std::f64::consts::TAU / 44_100.0;
        let (re, im) = f.iter().enumerate().fold((0.0, 0.0), |(re, im), (n, x)| {
            let (sin, cos) = (w * n as f64).sin_cos();
            (re + f64::from(x[0]) * cos, im + f64::from(x[0]) * sin)
        });
        2.0 * f64::hypot(re, im) / f.len() as f64
    };
    [TONES[0], TONES[1], TONES[2], TONES[3], 1200.0]
        .map(|hz| out.chunks_exact(4410).any(|f| amplitude(f, hz) > 1500.0))
}

/// A slice's note as step entry writes it: pad `pad` of bank A, a sixteenth long.
fn slice(pad: u8) -> [u8; 7] {
    [46 + pad, 0x4C, 0, 127, 64, 0, 24]
}

#[test]
fn slices_are_entered_saved_and_played() {
    let Some(build) = build() else { return };
    let mut m = start(build, None);
    chop(&mut m, "1", 4);
    open(&mut m);
    // A2 on step 1, A4 on step 5; B1, which is no slice, on step 3.
    choose(&mut m, &["2"]);
    press(&mut m, &["1"]);
    assert_eq!(steps(&mut m), [1]);
    choose(&mut m, &["4"]);
    press(&mut m, &["5"]);
    assert_eq!(steps(&mut m), [5]);
    choose(&mut m, &["BANK B/G", "1"]);
    press(&mut m, &["3"]);
    assert_eq!(steps(&mut m), [3]);
    save(&mut m);
    let pad_b1 = [47 + 12, 0x40, 0, 127, 64, 0, 24];
    assert_eq!(notes(&mut m), [slice(2), pad_b1, slice(4)]);
    let four = [false, true, false, true, true];
    assert_eq!(heard(&mut m), four, "slices 2 and 4");

    // The same from the card after a power cycle.
    let card = m.bus.sdhi.remove().unwrap();
    let mut m = power(build, card);
    assert_eq!(heard(&mut m), four, "from the card");

    // Two slices: pad 2's now holds the third and the fourth tone, pad 4 has none.
    chop(&mut m, "1", 2);
    press(&mut m, &["2"]);
    wait(&mut m, ms(1500)).unwrap();
    assert_eq!(
        heard(&mut m),
        [false, false, true, true, true],
        "re-chopped"
    );

    // Chop mode off: only the plain note.
    chop_off(&mut m);
    assert_eq!(heard(&mut m), [false, false, false, false, true], "off");
}

/// What a pad's steps are depends on whether it is a slice now.
#[test]
fn a_slice_shows_and_edits_its_slices_and_its_notes() {
    let Some(build) = build() else { return };
    let pattern: [[u8; 8]; 8] = [
        [24, 50, 0x8C, 0, 70, 64, 0, 30],  // pad A4 as a slice, by MIDI
        [24, 48, 0x4C, 0, 80, 64, 0, 24],  // pad A2 as a slice, on step 2
        [24, 48, 0x80, 0, 90, 64, 0, 24],  // pad A2 by its note, on step 3
        [24, 62, 0x42, 0, 91, 64, 0, 24],  // a chromatic note of bank A, on step 4
        [255, 47, 0x40, 0, 92, 64, 0, 24], // pad A1, on step 5
        [33, 0x80, 0, 0, 0, 0, 0, 0],
        [0, 0x8C, 0, 0, 0, 0, 0, 0],
        [0, 1, 0, 0, 0, 0, 0, 0],
    ];
    let before: Vec<[u8; 7]> = pattern[..5]
        .iter()
        .map(|r| r[1..].try_into().unwrap())
        .collect();
    let mut m = start(build, Some(&pattern));

    // No slices: the first pad's note chooses A2, which shows that note only. HOLD shows them all.
    open(&mut m);
    assert_eq!(steps(&mut m), [3]);
    m.bus.button(b("HOLD"), true);
    assert_eq!(steps(&mut m), [1, 2, 3, 4, 5]);
    m.bus.button(b("HOLD"), false);
    // Step 2 entered and removed again leaves A2's slice there, and the rest as it was.
    press(&mut m, &["2"]);
    assert_eq!(steps(&mut m), [2, 3]);
    press(&mut m, &["2"]);
    assert_eq!(steps(&mut m), [3]);
    save(&mut m);
    assert_eq!(notes(&mut m), before);

    // Chopped: the first note's slice, A4, is chosen; A2 shows its slice and its note, and both can be removed.
    chop(&mut m, "1", 4);
    open(&mut m);
    assert_eq!(steps(&mut m), [1], "A4's slice");
    choose(&mut m, &["2"]);
    assert_eq!(steps(&mut m), [2, 3]);
    press(&mut m, &["2", "3", "8"]);
    assert_eq!(steps(&mut m), [8]);
    save(&mut m);
    assert_eq!(notes(&mut m), [before[0], before[3], before[4], slice(2)]);
}
