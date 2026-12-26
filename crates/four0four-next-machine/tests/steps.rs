//! Step entry and the notes of EXTRAfirmware 2.40 and later, recorded on channels of their own: the chop slices it
//! enters, and those and the chromatic notes it keeps in a pattern opened, changed and saved. A scripted session can't
//! put such a pattern on the card, or read it: its codec knows pads only. And what plays: a pattern edited while it
//! goes on, the ratchets, the probabilities of the steps and their volumes. Skipped without the stock file, python3 or the SH cross compiler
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
    m.bus.knob(0, 400); // the second of five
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

/// A click of 10 ms on pads A1 and A2, each at its own pitch, and `pattern` as pattern A1 when there is one.
const CLICKS: [f64; 2] = [1500.0, 5000.0];

fn clicks(build: &Build, pattern: Option<&[[u8; 8]]>) -> Machine {
    let mut card =
        format_card(&build.update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
    build.install(&mut card);
    if let Some(p) = pattern {
        card.create_dir("/ROLAND/SP-404SX/PTN").unwrap();
        card.write_file(PATTERN, &p.concat()).unwrap();
    }
    let mut on = Pads::open(&mut card).unwrap();
    for (k, hz) in (1..).zip(CLICKS) {
        let click: Vec<i16> = (0..2000)
            .map(|i| match i {
                0..441 => {
                    let w = f64::from(i) * hz * std::f64::consts::TAU / 44_100.0;
                    (w.sin() * 8000.0) as i16
                }
                _ => 0,
            })
            .collect();
        on.import(
            PadId::new('A', k).unwrap(),
            &Audio::from_samples(44_100, 1, &click),
        )
        .unwrap();
    }
    drop(on);
    power(build, card)
}

/// When the click of `hz` starts in a recording, in ms.
fn onsets(out: &[[i16; 2]], hz: f64) -> Vec<usize> {
    let w = hz * std::f64::consts::TAU / 44_100.0;
    let loud: Vec<bool> = out
        .chunks_exact(44)
        .map(|f| {
            let (re, im) = f.iter().enumerate().fold((0.0, 0.0), |(re, im), (n, x)| {
                let (sin, cos) = (w * n as f64).sin_cos();
                (re + f64::from(x[0]) * cos, im + f64::from(x[0]) * sin)
            });
            f64::hypot(re, im) > 44.0 * 1000.0
        })
        .collect();
    (0..loud.len())
        .filter(|&i| loud[i] && !loud[i.saturating_sub(4)..i].contains(&true))
        .collect()
}

/// 1.07's own count of the ticks played, from the pattern's start.
fn tick(m: &Machine) -> i64 {
    i64::from(m.bus.peek(0x0C13_B234, 4).unwrap())
}

/// Turns a knob while a step is held.
fn held_knob(m: &mut Machine, step: &str, knob: usize, to: u16, shows: &str) {
    m.bus.button(b(step), true);
    wait(m, ms(150)).unwrap();
    m.bus.knob(knob, to);
    wait(m, ms(300)).unwrap();
    assert!(display(m).reads(shows), "not {shows:?}: {}", display(m));
    m.bus.button(b(step), false);
    wait(m, ms(150)).unwrap();
}

#[test]
fn an_edit_while_the_pattern_plays_does_not_restart_it() {
    let Some(build) = build() else { return };
    let mut m = clicks(build, None);
    open(&mut m);
    press(&mut m, &["1"]);
    press(&mut m, &["REC"]);
    wait(&mut m, ms(1500)).unwrap();
    m.bus.wsp.take_output();

    // Every 5 ms for ten seconds or so: 1.07's tick, against the time.
    let (start, at) = (m.bus.now, tick(&m));
    let (mut last, mut total, mut seen, mut out) = (at, 0, vec![], vec![]);
    let mut run = |m: &mut Machine, t: u64| {
        let end = m.bus.now + ms(t);
        while m.bus.now < end {
            wait(m, ms(5)).unwrap();
            let now = tick(m);
            total += (now - last).rem_euclid(384);
            last = now;
            seen.push((m.bus.now - start, total));
            out.extend(m.bus.wsp.take_output());
        }
    };
    let mut tap = |m: &mut Machine, name: &str| {
        m.bus.button(b(name), true);
        run(m, 100);
        m.bus.button(b(name), false);
        run(m, 900);
    };
    // Steps 5 and 7 entered, 1 removed, 7 removed; each stays a second and more before the next.
    for name in ["5", "7", "1", "7"] {
        tap(&mut m, name);
        tap(&mut m, "HOLD");
        tap(&mut m, "HOLD");
    }
    let (t, n) = *seen.last().unwrap();
    for &(at, ticks) in &seen {
        let want = n as f64 * at as f64 / t as f64;
        assert!(
            (ticks as f64 - want).abs() < 4.0,
            "tick {ticks} where {want:.1} was due: not a steady run"
        );
    }

    // What was heard: on every pass, the steps that were on when it came to them, and nothing else.
    let clicks = onsets(&out, CLICKS[0]);
    let step = 24.0 * (t as f64 / n as f64) / ms(1) as f64;
    let ms_of = |c: usize| c as f64 * 44.0 / 44.1;
    let (zero, end) = (-at as f64 / 24.0 * step, t as f64 / ms(1) as f64);
    for pass in 0.. {
        for k in 0..16 {
            let due = zero + f64::from(pass * 16 + k) * step;
            if due < step {
                continue;
            }
            if due + step > end {
                return finish(m);
            }
            // The taps at 0, 3, 6 and 9 s: a step goes on at the press, off at the release.
            let on = match k {
                0 => due < 6000.0,
                4 => due > 0.0,
                6 => due > 3000.0 && due < 9000.0,
                _ => false,
            };
            let near = [0.0, 3000.0, 6000.0, 9000.0]
                .iter()
                .any(|x| (due - x).abs() < 250.0);
            let heard = clicks.iter().any(|&c| (ms_of(c) - due).abs() < step / 3.0);
            assert!(near || heard == on, "pass {pass}, step {}: {heard}", k + 1);
        }
    }
}

/// Stopped: silent; saved: step 5 is what is left.
fn finish(mut m: Machine) {
    press(&mut m, &["REC"]);
    wait(&mut m, ms(500)).unwrap();
    m.bus.wsp.take_output();
    wait(&mut m, ms(1000)).unwrap();
    assert!(
        m.bus.wsp.take_output().iter().all(|f| *f == [0, 0]),
        "stopped"
    );
    save(&mut m);
    assert_eq!(notes(&mut m).len(), 1, "step 5 only");
}

/// Onsets of A1 and A2 in `bars` passes of the pattern, from now until just before the next.
fn listen(m: &mut Machine, bars: u64) -> [Vec<usize>; 2] {
    let (mut n, mut last, mut out) = (1, 0, vec![]);
    loop {
        wait(m, ms(20)).unwrap();
        out.extend(m.bus.wsp.take_output());
        let now = tick(m);
        if now < last {
            n += 1;
        }
        last = now;
        if n == bars && now > 370 {
            break;
        }
    }
    CLICKS.map(|hz| onsets(&out, hz))
}

/// The same, played from pattern mode.
fn passes(m: &mut Machine, bars: u64) -> [Vec<usize>; 2] {
    press(m, &["PATTERN SELECT"]);
    wait(m, ms(500)).unwrap();
    m.bus.wsp.take_output();
    press(m, &["1"]);
    let heard = listen(m, bars);
    press(m, &["1", "PATTERN SELECT"]);
    wait(m, ms(500)).unwrap();
    heard
}

/// The same, played by the editor.
fn editor(m: &mut Machine, bars: u64) -> [Vec<usize>; 2] {
    m.bus.wsp.take_output();
    press(m, &["REC"]);
    let heard = listen(m, bars);
    press(m, &["REC"]);
    wait(m, ms(500)).unwrap();
    heard
}

/// Pattern A1, open in the editor: step 1 of A1 with a ratchet of four that never plays, step 5 that never sounds;
/// A2 marks step 3.
fn with_odds(build: &Build) -> Machine {
    let mut m = clicks(build, None);
    open(&mut m);
    press(&mut m, &["1"]);
    held_knob(&mut m, "1", 2, 500, "---"); // no ratchet yet
    held_knob(&mut m, "1", 1, 160, "8°°");
    held_knob(&mut m, "1", 2, 0, "r 0");
    press(&mut m, &["5"]);
    held_knob(&mut m, "5", 0, 0, "P 0");
    choose(&mut m, &["2"]);
    press(&mut m, &["3"]);
    m
}

/// Then the ratchet always, and step 5 half the time.
fn half(m: &mut Machine) {
    choose(m, &["1"]);
    held_knob(m, "1", 2, 1023, "100");
    held_knob(m, "5", 0, 512, "P50");
}

/// How often step 5 played in `bars` passes: some, and not all.
#[track_caller]
fn half_heard([a1, a2]: [Vec<usize>; 2], bars: usize) {
    assert_eq!(a2.len(), bars);
    let five = a1.len() as i64 - 4 * bars as i64;
    assert!(
        five > 0 && five < bars as i64,
        "step 5 played {five} of {bars} times"
    );
}

#[test]
fn probabilities_play_in_the_editor() {
    let Some(build) = build() else { return };
    let mut m = with_odds(build);
    let [a1, a2] = editor(&mut m, 3);
    assert_eq!((a1.len(), a2.len()), (3, 3), "{a1:?}");
    half(&mut m);
    // Step 5 blinks while stopped, and step 1 doesn't.
    let (mut on, mut off) = (0, 0);
    for _ in 0..20 {
        wait(&mut m, ms(100)).unwrap();
        assert!(lit(&mut m, b("1")));
        if lit(&mut m, b("5")) {
            on += 1;
        } else {
            off += 1;
        }
    }
    assert!(on > 5 && off > 5, "step 5: {on} on, {off} off");
    let heard = editor(&mut m, 8);
    half_heard(heard, 8);
}

#[test]
fn probabilities_play_in_pattern_mode() {
    let Some(build) = build() else { return };
    let mut m = with_odds(build);
    save(&mut m);
    let probed: Vec<(u8, u8)> = notes(&mut m).iter().map(|n| (n[2], n[4])).collect();
    // Step 1's four hits and the plain one, step 3's A2 as ever, step 5.
    let want = [
        (101, 0),
        (103, 64),
        (102, 64),
        (102, 64),
        (102, 64),
        (0, 64),
        (1, 127),
    ];
    assert_eq!(probed, want);
    let [a1, a2] = passes(&mut m, 3);
    assert_eq!((a1.len(), a2.len()), (3, 3), "{a1:?}");
    open(&mut m);
    half(&mut m);
    save(&mut m);

    // From the card after a power cycle: every hit, until the menu has opened and the plugins are loaded.
    let card = m.bus.sdhi.remove().unwrap();
    let mut m = power(build, card);
    let [a1, a2] = passes(&mut m, 2);
    assert_eq!((a1.len(), a2.len()), (2 * 5, 2));
    holding(&mut m, "FUNC", &["SUB PAD"]);
    wait(&mut m, ms(1500)).unwrap();
    press(&mut m, &["CANCEL"]);
    wait(&mut m, ms(500)).unwrap();
    let heard = passes(&mut m, 8);
    half_heard(heard, 8);
}

/// 1.07 writes a pattern recorded over again from what it plays: the hits that weren't drawn are in it all the same.
#[test]
fn recording_over_a_pattern_keeps_its_probabilities() {
    let Some(build) = build() else { return };
    let mut m = with_odds(build);
    save(&mut m);
    let before = notes(&mut m);
    press(&mut m, &["PATTERN SELECT", "REC", "1", "REC"]);
    until(&mut m, " 1.1");
    wait(&mut m, ms(1200)).unwrap();
    m.bus.wsp.take_output();
    press(&mut m, &["2"]);
    wait(&mut m, ms(2500)).unwrap();
    let clicks = onsets(&m.bus.wsp.take_output(), CLICKS[0]);
    // Drawn while recording too: the plain hit alone, once a bar (some 2.4 s).
    assert!(
        !clicks.is_empty() && clicks.windows(2).all(|w| w[1] - w[0] > 2000),
        "{clicks:?}"
    );
    press(&mut m, &["CANCEL"]);
    wait(&mut m, ms(3000)).unwrap();
    // Bit 6 of a record's second byte says 1.07 recorded it: the ones it writes again lose it.
    let plain = |n: &[u8; 7]| [n[0], n[1] & 0x3F, n[2], n[3], n[4], n[5], n[6]];
    let after: Vec<_> = notes(&mut m).iter().map(plain).collect();
    assert_eq!(after.len(), before.len() + 1, "and A2, just recorded");
    for n in before.iter().map(plain) {
        let count = |v: &[[u8; 7]]| v.iter().filter(|x| **x == n).count();
        let was: Vec<_> = before.iter().map(plain).collect();
        assert!(count(&after) >= count(&was), "{n:?} in {after:?}");
    }
}

/// The volume view: a column of pads a step, its levels as loud as they say, and the volume kept by everything else
/// that is done to the step.
#[test]
fn the_volume_view_sets_how_loud_a_step_plays() {
    let Some(build) = build() else { return };
    let mut m = clicks(build, None);
    open(&mut m);
    // Steps 1, 2 and 3 at 100, 66 and 33 %, bottom to top; step 4 at 100 %, then taken away with the same pad.
    press(&mut m, &["START/END/LEVEL"]);
    press(&mut m, &["1", "6", "11", "4", "4"]);
    wait(&mut m, ms(300)).unwrap();
    for pad in ["1", "5", "9", "6", "10", "11"] {
        assert!(lit(&mut m, b(pad)), "pad {pad} is dark");
    }
    for pad in ["2", "3", "7", "4", "8", "12"] {
        assert!(!lit(&mut m, b(pad)), "pad {pad} is lit");
    }
    // Louder than a third, by the knob; the pad held doesn't take the step away.
    held_knob(&mut m, "11", 2, 600, " 75");
    held_knob(&mut m, "7", 2, 340, " 42");
    // The next four steps: step 5 at 66 %, with a ratchet and odds.
    m.bus.knob(0, 450);
    wait(&mut m, ms(300)).unwrap();
    assert!(display(&mut m).reads(" 1.2"), "{}", display(&mut m));
    press(&mut m, &["5"]);
    held_knob(&mut m, "5", 1, 160, "8°°");
    held_knob(&mut m, "5", 0, 1000, "P98");
    // Back in the view of 8 steps, from the first beat.
    press(&mut m, &["START/END/LEVEL"]);
    wait(&mut m, ms(300)).unwrap();
    assert!(display(&mut m).reads(" 1.1"), "{}", display(&mut m));
    held_knob(&mut m, "5", 2, 512, "r50");
    held_knob(&mut m, "5", 0, 1023, "100");
    save(&mut m);
    let saved: Vec<_> = notes(&mut m).iter().map(|n| (n[2], n[3])).collect();
    // The plain hit that may play instead of the ratchet is as loud as the ratchet.
    let ratchet = [(101, 84), (103, 84), (102, 84), (102, 84), (102, 84)];
    assert_eq!(
        saved,
        [&[(0, 127), (0, 84), (0, 42)], &ratchet[..]].concat()
    );
    // Played: each click between silences, its loudest sample against the first's.
    press(&mut m, &["PATTERN SELECT"]);
    wait(&mut m, ms(500)).unwrap();
    m.bus.wsp.take_output();
    press(&mut m, &["1"]);
    wait(&mut m, ms(900)).unwrap();
    let peaks: Vec<u16> = (m.bus.wsp.take_output().chunks(1100))
        .map(|c| c.iter().map(|f| f[0].unsigned_abs()).max().unwrap())
        .collect();
    let clicks: Vec<u16> = (peaks.split(|p| *p < 200))
        .filter_map(|c| c.iter().max().copied())
        .collect();
    let percent = |n: usize| (f64::from(clicks[n]) * 100.0 / f64::from(clicks[0])).round();
    assert_eq!([percent(1), percent(2)], [66.0, 33.0], "{clicks:?}");
}

/// A level changed while the editor plays the pattern is heard from the next pass, and the pattern goes on.
#[test]
fn a_volume_changed_while_the_pattern_plays_is_heard_at_the_next_pass() {
    let Some(build) = build() else { return };
    let mut m = clicks(build, None);
    open(&mut m);
    press(&mut m, &["START/END/LEVEL", "1", "REC"]);
    // The loudest sample from now until the pattern has come round again and played step 1.
    let pass = |m: &mut Machine, pad: Option<&str>| {
        while tick(m) < 100 {
            wait(m, ms(10)).unwrap();
        }
        m.bus.wsp.take_output();
        if let Some(pad) = pad {
            press(m, &[pad]);
        }
        let (mut last, mut loudest) = (tick(m), 0);
        loop {
            wait(m, ms(10)).unwrap();
            let now = tick(m);
            assert!(now > last || last > 370, "from tick {last} to {now}");
            let out = m.bus.wsp.take_output();
            loudest = out
                .iter()
                .map(|f| f[0].unsigned_abs())
                .fold(loudest, u16::max);
            if now < last {
                break;
            }
            last = now;
        }
        wait(m, ms(100)).unwrap();
        let out = m.bus.wsp.take_output();
        out.iter()
            .map(|f| f[0].unsigned_abs())
            .fold(loudest, u16::max)
    };
    let full = f64::from(pass(&mut m, None));
    let percent = |peak: u16| (f64::from(peak) * 100.0 / full).round();
    assert_eq!(percent(pass(&mut m, Some("9"))), 33.0);
    assert_eq!(percent(pass(&mut m, Some("5"))), 66.0);
    assert_eq!(percent(pass(&mut m, Some("5"))), 0.0, "taken off");
}
