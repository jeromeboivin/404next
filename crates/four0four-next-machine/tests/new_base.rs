//! What came with EXTRAfirmware 2.41 (`docs/plans/v3.10-milestone.md`, stage 4), where a scripted session cannot
//! reach: chromatic notes and chop slices recorded and played by patterns (the scripts' pattern codec knows pads
//! only, and a peak doesn't tell pitches apart), the sound of EXT SOURCE in a resample (the scripts run without the
//! WSP's mixer), and a backup made without the settings files, by Roland's own 1.07. Skipped when `official/` does not
//! hold the stock file, or when python3 or the SH cross compiler is missing (see `common`).

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{display, format_card, lit, power_on, tap, wait, watch};
use four0four_next_machine::panel::{Button, button};
use four0four_next_pads::{Audio, PadId, Pads};

mod common;
use common::{Build, build, root};

const RATE: f64 = 44_100.0;
const PATTERN: &str = "/ROLAND/SP-404SX/PTN/PTN00001.BIN";
const SETTINGS: [&str; 5] = [
    "VARISPD.BIN",
    "CHROMA.BIN",
    "CHOP.BIN",
    "MUTEGRP.BIN",
    "PAN.BIN",
];

fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

/// Tones one after another, `seconds` each, peak 3000.
fn tones(hz: &[f64], seconds: f64) -> Audio {
    let n = (seconds * RATE) as usize;
    let s: Vec<i16> = hz
        .iter()
        .flat_map(|hz| {
            (0..n).map(move |i| {
                ((i as f64 * hz * std::f64::consts::TAU / RATE).sin() * 3000.0) as i16
            })
        })
        .collect();
    Audio::from_samples(44_100, 1, &s)
}

/// A card formatted by the firmware `update`, with the build's files in `/404NEXT` and these sounds on its pads.
fn card(update: &[u8], build: &Build, pads: &[(char, u8, Audio)]) -> Card {
    let mut card = format_card(update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
    build.install(&mut card);
    let mut on = Pads::open(&mut card).unwrap();
    for (bank, pad, sound) in pads {
        on.import(PadId::new(*bank, *pad).unwrap(), sound).unwrap();
    }
    card
}

/// Switched on, on the Play page. With `mixer`, 1.07's mixer and effects run on the WSP model.
fn start(update: &[u8], card: Card, mixer: bool) -> Machine {
    let mut m = power_on(update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(mixer);
    wait(&mut m, ms(3200)).unwrap();
    m
}

fn press(m: &mut Machine, names: &[&str]) {
    for n in names {
        tap(m, b(n)).unwrap();
    }
}

fn with_func(m: &mut Machine, name: &str) {
    m.bus.button(b("FUNC"), true);
    wait(m, ms(100)).unwrap();
    press(m, &[name]);
    m.bus.button(b("FUNC"), false);
    wait(m, ms(100)).unwrap();
}

/// Waits until the display shows `text`.
#[track_caller]
fn until(m: &mut Machine, text: &str, within: u64) {
    let mut seen = Vec::new();
    for _ in 0..within / 10 {
        wait(m, ms(10)).unwrap();
        let d = display(m);
        if d.reads(text) {
            return;
        }
        if seen.last() != Some(&d) {
            seen.push(d);
        }
    }
    panic!("{text:?} not shown: {seen:?}");
}

/// Turns a knob (1 to 3) there, from another position: 1.07 only sees a knob move.
fn turn(m: &mut Machine, knob: usize, to: u16) {
    m.bus
        .knob(knob - 1, if to < 512 { to + 300 } else { to - 300 });
    wait(m, ms(100)).unwrap();
    m.bus.knob(knob - 1, to);
    wait(m, ms(300)).unwrap();
}

/// What the SP-404 plays over the next `t` ms.
fn listen(m: &mut Machine, t: u64) -> Vec<[i16; 2]> {
    m.bus.wsp.take_output();
    wait(m, ms(t)).unwrap();
    m.bus.wsp.take_output()
}

/// The amplitude of `hz` in the left channel over `f`.
fn tone(f: &[[i16; 2]], hz: f64) -> f64 {
    let w = hz * std::f64::consts::TAU / RATE;
    let (mut re, mut im) = (0.0, 0.0);
    for (n, x) in f.iter().enumerate() {
        re += f64::from(x[0]) * (w * n as f64).cos();
        im += f64::from(x[0]) * (w * n as f64).sin();
    }
    2.0 * (re * re + im * im).sqrt() / f.len() as f64
}

/// For each tone, the most of it in any stretch of 100 ms.
fn loudest<const N: usize>(f: &[[i16; 2]], hz: [f64; N]) -> [f64; N] {
    hz.map(|hz| {
        f.chunks_exact(4410)
            .map(|c| tone(c, hz))
            .fold(0.0, f64::max)
    })
}

/// Records pattern A1 (two bars) from its count-in, while `play` plays, then waits for it to be written.
fn record(m: &mut Machine, play: impl FnOnce(&mut Machine)) {
    press(m, &["PATTERN SELECT"]);
    record_over(m, play);
}

/// The same, from pattern mode.
fn record_over(m: &mut Machine, play: impl FnOnce(&mut Machine)) {
    press(m, &["REC", "1", "REC"]);
    until(m, " 1.1", 6000);
    play(m);
    press(m, &["CANCEL"]);
    until(m, "Ptn", 5000);
}

/// The notes in pattern A1's file: channel value, note.
fn notes(m: &mut Machine) -> Vec<(u8, u8)> {
    let contents = &mut m.bus.sdhi.card.as_mut().unwrap().contents;
    let file = contents.read_file(PATTERN).unwrap();
    file.chunks(8)
        .take_while(|r| r[1] != 0x8C)
        .filter(|r| r[1] < 0x80)
        .map(|r| (r[2] & 0x0F, r[1]))
        .collect()
}

const CHORD: [f64; 3] = [440.0, 554.37, 659.26]; // pad 1's own pitch, and 4 and 7 semitones above

/// A POL bank on pad A1, back on the Play page.
fn make_poly(m: &mut Machine) {
    press(m, &["1"]);
    with_func(m, "TIME/BPM");
    turn(m, 2, 1000);
    until(m, "PoL", 1000);
    turn(m, 3, 512); // the octave: 0
    wait(m, ms(2000)).unwrap(); // the bank's cache fills
    press(m, &["TIME/BPM"]);
}

#[test]
fn a_pattern_records_a_chord_and_plays_its_pitches() {
    let Some(build) = build() else { return };
    let card = card(&build.update, build, &[('A', 1, tones(&[440.0], 2.0))]);
    let mut m = start(&build.update, card, false);
    make_poly(&mut m);
    record(&mut m, |m| {
        for p in ["1", "5", "8"] {
            m.bus.button(b(p), true);
        }
        wait(m, ms(400)).unwrap();
        for p in ["1", "5", "8"] {
            m.bus.button(b(p), false);
        }
        wait(m, ms(200)).unwrap();
    });
    let mut recorded = notes(&mut m);
    recorded.sort_unstable();
    assert_eq!(recorded, [(2, 60), (2, 64), (2, 67)], "pitches on bank A's");

    let heard = |m: &mut Machine| {
        press(m, &["1"]);
        let o = listen(m, 2000);
        loudest(&o, CHORD)
    };
    let chord = heard(&mut m);
    assert!(chord.iter().all(|a| *a > 2000.0), "the chord: {chord:?}");

    // Stopped with the pattern, though the source plays to its end by itself (GATE off).
    press(&mut m, &["1"]);
    wait(&mut m, ms(100)).unwrap();
    let after = listen(&mut m, 1000);
    assert!(after.iter().all(|f| *f == [0, 0]), "notes left playing");

    // The same after a power cycle, from the card.
    let card = m.bus.sdhi.remove().unwrap();
    let mut m = start(&build.update, card, false);
    press(&mut m, &["PATTERN SELECT"]);
    let chord = heard(&mut m);
    assert!(
        chord.iter().all(|a| *a > 2000.0),
        "from the card: {chord:?}"
    );
    press(&mut m, &["1", "PATTERN SELECT"]);

    // With chromatic mode off on the bank, silent.
    press(&mut m, &["1"]);
    m.bus.button(b("FUNC"), true);
    wait(&mut m, ms(100)).unwrap();
    m.bus.button(b("TIME/BPM"), true);
    wait(&mut m, ms(100)).unwrap();
    press(&mut m, &["CANCEL"]);
    m.bus.button(b("TIME/BPM"), false);
    m.bus.button(b("FUNC"), false);
    wait(&mut m, ms(2500)).unwrap();
    press(&mut m, &["PATTERN SELECT"]);
    let off = heard(&mut m);
    assert!(off.iter().all(|a| *a < 1.0), "with the bank off: {off:?}");
}

/// Bank A chopped in four slices, on the Play page.
fn four_slices(m: &mut Machine) {
    press(m, &["1"]);
    with_func(m, "MARK");
    turn(m, 2, 1000);
    m.bus.knob(2, 0);
    let mut to = 0;
    while !display(m).reads("C 4") {
        to += 20;
        assert!(to < 1024, "no four slices: {}", display(m));
        m.bus.knob(2, to);
        wait(m, ms(60)).unwrap();
    }
    press(m, &["REC"]);
    wait(m, ms(2500)).unwrap();
}

#[test]
fn a_pattern_records_slices_and_plays_them() {
    let Some(build) = build() else { return };
    // Four slices of half a second, a tone each.
    const SLICES: [f64; 4] = [300.0, 500.0, 700.0, 900.0];
    let card = card(&build.update, build, &[('A', 1, tones(&SLICES, 0.5))]);
    let mut m = start(&build.update, card, false);
    four_slices(&mut m);

    record(&mut m, |m| {
        press(m, &["2"]);
        wait(m, ms(600)).unwrap();
        press(m, &["4"]);
        wait(m, ms(200)).unwrap();
    });
    assert_eq!(notes(&mut m), [(12, 48), (12, 50)], "slices, not pads");
    let heard = |m: &mut Machine| {
        press(m, &["1"]);
        let o = listen(m, 2000);
        loudest(&o, SLICES)
    };
    let four = heard(&mut m);
    assert!(
        four[1] > 2000.0 && four[3] > 2000.0 && four[0] < 300.0 && four[2] < 300.0,
        "slices 2 and 4: {four:?}"
    );

    let card = m.bus.sdhi.remove().unwrap();
    let mut m = start(&build.update, card, false);
    wait(&mut m, ms(1500)).unwrap(); // the slices are placed again
    press(&mut m, &["PATTERN SELECT"]);
    let four = heard(&mut m);
    assert!(
        four[1] > 2000.0 && four[3] > 2000.0 && four[0] < 300.0 && four[2] < 300.0,
        "from the card: {four:?}"
    );
}

/// Holds `pads` with DEL (`ErS`) while pattern A1 comes by twice (two bars, about 4 s), recording over it.
fn erase(m: &mut Machine, pads: &[&str]) {
    press(m, &["DEL"]);
    until(m, "ErS", 1000);
    for p in pads {
        m.bus.button(b(p), true);
    }
    wait(m, ms(8500)).unwrap();
    for p in pads {
        m.bus.button(b(p), false);
    }
    wait(m, ms(100)).unwrap();
}

fn sorted(m: &mut Machine) -> Vec<(u8, u8)> {
    let mut n = notes(m);
    n.sort_unstable();
    n
}

/// From EXTRAfirmware 2.42: DEL and a held chromatic key erase that key's note, at the octave set on the record page.
#[test]
fn a_chromatic_key_erases_its_own_note_at_the_octave_shown() {
    let Some(build) = build() else { return };
    let sound = tones(&[440.0], 2.0);
    let card = card(&build.update, build, &[('A', 1, sound)]);
    let mut m = start(&build.update, card, false);
    make_poly(&mut m);
    // A chord, the octave turned up while recording, then key 1 again: it records an octave higher.
    record(&mut m, |m| {
        for p in ["1", "5", "8"] {
            press(m, &[p]);
        }
        with_func(m, "TIME/BPM");
        until(m, "o 0", 500);
        turn(m, 3, 700);
        until(m, "o 1", 500);
        // Steady: the sequencer's steps don't draw over it.
        for _ in 0..40 {
            wait(m, ms(25)).unwrap();
            assert!(display(m).reads("o 1"), "{}", display(m));
        }
        press(m, &["1"]);
        // While a key is held, the octave stays.
        m.bus.button(b("3"), true);
        wait(m, ms(100)).unwrap();
        turn(m, 3, 512);
        assert!(display(m).reads("o 1"), "{}", display(m));
        m.bus.button(b("3"), false);
        wait(m, ms(100)).unwrap();
        press(m, &["TIME/BPM"]);
        assert!(!display(m).reads("o 1"), "still open");
    });
    assert_eq!(
        sorted(&mut m),
        [(2, 60), (2, 64), (2, 67), (2, 72), (2, 74)]
    );

    // At octave 1, key 1 erases 72 and leaves 60.
    record_over(&mut m, |m| erase(m, &["1"]));
    assert_eq!(sorted(&mut m), [(2, 60), (2, 64), (2, 67), (2, 74)]);

    // The octave changed while erasing: keys 5 and 8 at octave 0.
    record_over(&mut m, |m| {
        press(m, &["DEL"]);
        with_func(m, "TIME/BPM");
        until(m, "o 1", 500);
        turn(m, 3, 512);
        until(m, "o 0", 500);
        press(m, &["TIME/BPM", "DEL"]);
        erase(m, &["5", "8"]);
    });
    assert_eq!(sorted(&mut m), [(2, 60), (2, 74)]);
}

/// From EXTRAfirmware 2.42: DEL and a held pad of a chopped bank erase that slice's notes.
#[test]
fn a_slices_pad_erases_its_own_notes() {
    let Some(build) = build() else { return };
    let sound = tones(&[300.0, 500.0, 700.0, 900.0], 0.5);
    let card = card(&build.update, build, &[('A', 1, sound)]);
    let mut m = start(&build.update, card, false);
    four_slices(&mut m);
    record(&mut m, |m| press(m, &["2", "4"]));
    assert_eq!(notes(&mut m), [(12, 48), (12, 50)]);
    record_over(&mut m, |m| erase(m, &["2"]));
    assert_eq!(notes(&mut m), [(12, 50)]);
}

/// A bank neither chromatic nor chopped erases as on 1.07, a step with a pitch of its own too, and has no octave.
#[test]
fn a_plain_pad_erases_its_steps_whatever_their_pitch() {
    let Some(build) = build() else { return };
    let sound = tones(&[440.0], 0.3);
    let pads = [('A', 1, sound.clone()), ('A', 2, sound)];
    let mut m = start(&build.update, card(&build.update, build, &pads), false);
    record(&mut m, |m| {
        press(m, &["1", "2", "1", "2"]);
        with_func(m, "TIME/BPM");
        assert!(!display(m).reads("o 0"), "an octave for plain pads");
    });
    assert_eq!(notes(&mut m), [(0, 47), (0, 48), (0, 47), (0, 48)]);

    // Pad 1's second hit five semitones up, as step entry writes it.
    let mut card = m.bus.sdhi.remove().unwrap();
    let mut file = card.read_file(PATTERN).unwrap();
    let mut hits = (0..file.len()).step_by(8).filter(|i| file[i + 1] == 47);
    let hit = hits.nth(1).unwrap();
    file[hit + 3] = 116 + 5;
    card.write_file(PATTERN, &file).unwrap();
    let mut m = start(&build.update, card, false);
    record(&mut m, |m| erase(m, &["1"]));
    assert_eq!(notes(&mut m), [(0, 48), (0, 48)]);
}

#[test]
fn ext_source_is_heard_and_recorded_in_a_resample() {
    let Some(build) = build() else { return };
    let card = card(&build.update, build, &[('A', 1, tones(&[440.0], 1.0))]);
    let mut m = start(&build.update, card, true);
    press(&mut m, &["RESAMPLE", "REC", "5", "REC"]);
    assert!(display(&mut m).reads("rEC"), "{}", display(&mut m));
    // 1 kHz at the input for 2 s: silent until EXT SOURCE is on.
    let input = (0..2 * 44_100).map(|i| {
        let v = ((f64::from(i) * 1000.0 * std::f64::consts::TAU / RATE).sin() * 3000.0) as i16;
        [v, v]
    });
    m.bus.wsp.line_in(input);
    let off = listen(&mut m, 500);
    assert!(tone(&off, 1000.0) < 1.0, "the input heard while off");
    press(&mut m, &["EXT SOURCE"]);
    assert!(lit(&mut m, b("EXT SOURCE")) && lit(&mut m, b("REC")));
    press(&mut m, &["1"]);
    let on = listen(&mut m, 300);
    let live = [440.0, 1000.0].map(|hz| tone(&on, hz));
    assert!(live.iter().all(|a| *a > 2000.0), "heard: {live:?}");
    wait(&mut m, ms(1500)).unwrap(); // the input and the pad are over
    press(&mut m, &["EXT SOURCE"]);
    press(&mut m, &["REC"]);
    wait(&mut m, ms(3000)).unwrap();
    assert!(!lit(&mut m, b("REC")), "still recording");
    let silent = listen(&mut m, 200);
    assert!(loudest(&silent, [440.0, 1000.0]).iter().all(|a| *a < 1.0));

    m.bus.button(b("5"), true);
    let new = listen(&mut m, 2500);
    let new = loudest(&new, [440.0, 1000.0]);
    assert!(new.iter().all(|a| *a > 2000.0), "recorded: {new:?}");
}

/// Backup Save (FUNC + pad 6) or Load (pad 5) with slot 1.
fn backup(m: &mut Machine, pad: &str) {
    with_func(m, pad);
    press(m, &["1", "REC"]);
    wait(m, ms(5000)).unwrap();
}

/// A backup made by 1.07 has no settings files: its samples come back, with every setting at its default.
#[test]
fn a_backup_without_settings_loads_as_defaults() {
    let Some(build) = build() else { return };
    let stock = std::fs::read(root().join("official/sp404sx_sys_v107/sp404sx_up.bin"));
    let Ok(stock) = stock else {
        eprintln!("skipped: no official/ (see README)");
        return;
    };
    let sound = tones(&[440.0], 1.0);
    let card = card(&stock, build, &[('A', 1, sound.clone()), ('B', 1, sound)]);
    let mut m = start(&stock, card, false);
    backup(&mut m, "6");
    let mut card = m.bus.sdhi.remove().unwrap();
    let saved = card.list("/BKUP/BKUP1").unwrap();
    assert_eq!(saved.len(), 1, "no backup: {saved:?}");

    let mut m = start(&build.update, card, false);
    press(&mut m, &["1", "TIME/BPM"]);
    turn(&mut m, 3, 900); // up to 1.4 times the speed
    press(&mut m, &["TIME/BPM", "BANK B/G"]);
    make_poly(&mut m);
    wait(&mut m, ms(2000)).unwrap();
    let settings = |m: &mut Machine| {
        let contents = &mut m.bus.sdhi.card.as_mut().unwrap().contents;
        let files = contents.list("/ROLAND/SP-404SX/SMPL").unwrap();
        let on = |n: &&str| files.iter().any(|(f, _)| f == n);
        SETTINGS.iter().copied().filter(on).collect::<Vec<_>>()
    };
    let before = settings(&mut m);
    assert!(
        before.contains(&"VARISPD.BIN") && before.contains(&"CHROMA.BIN"),
        "{before:?}"
    );
    backup(&mut m, "5");

    // Bank B's pads are pads again, and A1 plays at its own speed.
    press(&mut m, &["BANK B/G"]);
    m.bus.wsp.take_output();
    press(&mut m, &["3"]);
    let o = listen(&mut m, 500);
    assert!(o.iter().all(|f| *f == [0, 0]), "bank B is still a keyboard");
    press(&mut m, &["BANK A/F", "1"]);
    let o = listen(&mut m, 500);
    assert!(tone(&o, 440.0) > 2000.0, "A1 is not at its own speed");
    // Nothing of the old settings is written back over the card.
    let seen = watch(&mut m, ms(3000)).unwrap();
    assert!(!seen.iter().any(|d| d.reads("C.on") || d.reads("H.on")));
    let mut card = m.bus.sdhi.remove().unwrap();
    for f in SETTINGS {
        if let Ok(bytes) = card.read_file(&format!("/ROLAND/SP-404SX/SMPL/{f}")) {
            assert!(
                bytes[4..124.min(bytes.len())]
                    .iter()
                    .all(|v| *v == 0 || *v == 0xFB),
                "{f}: {bytes:02x?}"
            );
        }
    }
}
