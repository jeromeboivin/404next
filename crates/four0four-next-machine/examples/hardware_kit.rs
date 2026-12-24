//! The test card of 3.10's hardware session (`docs/plans/hardware-test-3.10.md`), and that session gone through in the
//! emulator, button for button: what the machine's results are compared with (`scripts/hardware-test-3.10.py`).
//!
//! `cargo run --release -p four0four-next-machine --example hardware_kit -- card <folder>` makes the card's content;
//! `… -- play <card's folder> <folder> <parts> <microseconds>` goes through these parts of the checklist (1234567) with it, on a
//! card that takes this long to answer, and writes the card's content afterwards. `FIRMWARE_BUILD` is the folder of the build.

use std::path::Path;

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{display, lit, power_on, wait};

#[path = "../tests/common/mod.rs"]
mod common;
#[path = "../tests/common/render_kit.rs"]
mod render_kit;
use common::{Build, build};
use render_kit::*;

const SMPL: &str = "ROLAND/SP-404SX/SMPL";

fn on(build: &Build, card: Card) -> Machine {
    let mut m = power_on(&build.update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(4000)).unwrap();
    m
}

fn pause(m: &mut Machine, t: u64) {
    wait(m, ms(t)).unwrap();
}

/// The first of this button's two banks: pressed on its own bank, it gives the other, so another bank comes before.
fn bank(m: &mut Machine, name: &str) {
    press(m, &["BANK B/G", name]);
}

/// A knob (0 to 2) to a place, from another, so that 1.07 sees it move.
fn turn(m: &mut Machine, knob: usize, to: u16) {
    m.bus.knob(knob, if to > 512 { to - 200 } else { to + 200 });
    pause(m, 150);
    m.bus.knob(knob, to);
    pause(m, 250);
}

/// The features menu, on the feature that shows `name` at this place of CTRL 1, and in.
fn feature(m: &mut Machine, at: u16, name: &str) {
    holding(m, "FUNC", &["SUB PAD"]);
    pause(m, 1500);
    turn(m, 0, at);
    until(m, name, 1500);
    press(m, &["REC"]);
    pause(m, 400);
}

/// Out of a feature, then of the menu, by CANCEL alone.
fn leave(m: &mut Machine) {
    let names = ["Lib", "5tP", "5dC", "drU", "rnd"];
    let mut menu = false;
    for _ in 0..8 {
        let now = display(m).to_string();
        if names.contains(&now.as_str()) {
            menu = true;
        } else if menu {
            return;
        }
        press(m, &["CANCEL"]);
        pause(m, 700);
    }
    panic!("still in the menu: {}", display(m));
}

/// The sounds: bank A short ones and a held one, B long stereo ones read from the card, C the keyboard, D the chopped loop.
fn sounds() -> Vec<Sound<'static>> {
    let held = |pad, audio| Sound {
        gate: true,
        looped: true,
        ..Sound::new(pad, audio)
    };
    let long = |pad, seed: u32, hz| Sound {
        gate: true,
        ..Sound::new(pad, sound(seed, hz, 20.0, 2, 4500.0))
    };
    vec![
        // An even number of frames: 1.07 rounds the end of a mono pad to that when it writes it again.
        Sound::new("A1", sound(1, 70.0, 0.26, 1, 24_000.0)),
        Sound {
            group: 1,
            ..Sound::new("A2", sound(2, 6000.0, 0.08, 1, 9000.0))
        },
        held("A3", sound(3, 330.0, 8.0, 2, 9000.0)),
        Sound {
            pan: -25,
            ..Sound::new("A4", sound(4, 900.0, 0.3, 1, 12_000.0))
        },
        Sound {
            group: 1,
            ..Sound::new("A5", sound(5, 5000.0, 1.2, 1, 9000.0))
        },
        long("B1", 11, 220.0),
        long("B2", 12, 277.0),
        long("B3", 13, 330.0),
        Sound {
            modify: Some(1400),
            ..long("B4", 14, 440.0)
        },
        Sound {
            speed: -20,
            ..long("B5", 15, 550.0)
        },
        Sound {
            reverse: true,
            ..long("B6", 16, 660.0)
        },
        Sound {
            reverse: true,
            ..held("C1", sound(21, 220.0, 12.0, 2, 3500.0))
        },
        Sound::new("D1", sound(31, 180.0, 4.0, 2, 9000.0)),
    ]
}

const SHORT: [&str; 14] = [
    "A1@1.1.1",
    "A5@1.2.1",
    "A4@1.2.3",
    "A1@1.3.1",
    "A2@1.3.3",
    "A5@1.4.1",
    "A2@1.4.3",
    "A1@2.1.1",
    "A2@2.1.3",
    "A4@2.2.1",
    "A1@2.3.1*90",
    "A5@2.3.3",
    "A4@2.4.1*60",
    "A2@2.4.3",
];
const LONG: [&str; 9] = [
    "B1@1.1.1:760",
    "B2@1.2.1:660",
    "B3@1.3.1:560",
    "B4@2.1.1:700",
    "B5@2.2.1:600",
    "B6@2.3.1:500",
    "B1@3.3.1:370",
    "B2@3.4.1:270",
    "B3@4.1.1:200",
];

fn files(card: &mut Card, dir: &str, out: &Path) {
    std::fs::create_dir_all(out).unwrap();
    for (name, size) in card.list(dir).unwrap() {
        let (from, to) = (format!("{dir}/{name}"), out.join(&name));
        if size.is_some() {
            std::fs::write(to, card.read_file(&from).unwrap()).unwrap();
        } else {
            files(card, &from, &to);
        }
    }
}

fn save(m: &mut Machine, out: &Path) {
    pause(m, 3000);
    for dir in ["ROLAND", "404NEXT", "BKUP"] {
        files(contents(m), dir, &out.join(dir));
    }
}

fn make(build: &Build, out: &Path) {
    let mut card = card(build, &sounds(), &[(2, &SHORT), (4, &LONG)]);
    let info = card.read_file(&format!("{SMPL}/PAD_INFO.BIN")).unwrap();
    // Bank C a keyboard for C1, with chords, two octaves up, on MIDI channel 5.
    let mut chroma = [b"CHR1".as_slice(), &[0; 40]].concat();
    chroma[12..16].copy_from_slice(&[25, 4, 8 | 4, fingerprint(&info[24 * 32..][..32])]);
    card.write_file(&format!("{SMPL}/CHROMA.BIN"), &chroma)
        .unwrap();
    // Pattern A3: a chord and a tune on the keyboard, the slices in another order, a kick.
    let mut notes: Vec<(u32, u8, u8, u8)> = Vec::new(); // the tick, the note, its channel, its length
    for bar in 0..2u8 {
        let t = 384 * u32::from(bar);
        notes.push((t, 47, 0x40, 24));
        notes.extend([0, 3, 7].map(|up| (t, 60 + up, 0x44, 180)));
        notes.push((t + 192, 65 + bar, 0x44, 150));
        let slices = [0u8, 2, 1, 3].into_iter().zip(0..);
        notes.extend(slices.map(|(s, i)| (t + 96 * i, 83 + s, 0x4C, 90)));
    }
    notes.sort_unstable();
    let mut records = Vec::new();
    for (i, (tick, note, channel, length)) in notes.iter().enumerate() {
        let next = notes.get(i + 1).map_or(768, |n| n.0);
        records.push([(next - tick) as u8, *note, *channel, 0, 110, 64, 0, *length]);
    }
    records.push([0, 0x8C, 0, 0, 0, 0, 0, 0]);
    records.push([0, 2, 0, 0, 0, 0, 0, 0]);
    put_records(&mut card, 3, &records);

    // The rest as its owner sets it: D1 in four slices, A1 the sidechain's key, the drums on pattern 3.
    let mut m = on(build, card);
    press(&mut m, &["BANK D/I", "1"]);
    pause(&mut m, 500);
    holding(&mut m, "FUNC", &["MARK"]);
    turn(&mut m, 1, 1000);
    for to in (0..1024).step_by(16) {
        m.bus.knob(2, to);
        pause(&mut m, 60);
        if display(&mut m).to_string() == "C 4" {
            break;
        }
    }
    until(&mut m, "C 4", 500);
    press(&mut m, &["REC"]);
    pause(&mut m, 2500);
    press(&mut m, &["BANK A/F"]);
    feature(&mut m, 512, "5dC");
    until(&mut m, "5.oF", 1000);
    press(&mut m, &["1"]);
    turn(&mut m, 0, 600);
    turn(&mut m, 1, 260);
    turn(&mut m, 2, 600);
    pause(&mut m, 1500);
    leave(&mut m);
    feature(&mut m, 716, "drU");
    holding(&mut m, "PATTERN SELECT", &["3"]);
    pause(&mut m, 1500);
    leave(&mut m);
    pause(&mut m, 2000);

    // Slot 1 holds all this. What is on the card is then made wrong: A4's speed, the sidechain, the drums' pattern, and
    // A1 silent.
    backup(&mut m, "6", "1");
    press(&mut m, &["4", "TIME/BPM"]);
    turn(&mut m, 2, 900);
    press(&mut m, &["TIME/BPM"]);
    feature(&mut m, 512, "5dC");
    press(&mut m, &["2", "2"]);
    pause(&mut m, 1500);
    leave(&mut m);
    feature(&mut m, 716, "drU");
    holding(&mut m, "PATTERN SELECT", &["5"]);
    until(&mut m, "P 5", 1000);
    pause(&mut m, 1500);
    leave(&mut m);
    save(&mut m, out);
    let a1 = out.join(SMPL).join("A0000001.WAV");
    let mut silent = std::fs::read(&a1).unwrap();
    silent[512..].fill(0);
    std::fs::write(a1, silent).unwrap();
    println!("the test card's content is in {}", out.display());
}

/// One step of the checklist, said as it is done.
fn step(m: &mut Machine, text: &str) {
    println!(
        "{:7.1} s  {text}  [{}]",
        m.bus.now as f64 / ms(1000) as f64,
        display(m)
    );
}

/// A render as the checklist asks for it: the pattern, CTRL 1, CTRL 2 (not turned: the pattern's tempo), the pad of bank E.
fn render(m: &mut Machine, pattern: &str, passes: u16, tempo: Option<u16>, to: &str, cancel: bool) {
    feature(m, 1000, "rnd");
    press(m, &[pattern]);
    turn(m, 0, passes);
    if let Some(t) = tempo {
        turn(m, 1, t);
    }
    press(m, &["REC", "BANK E/J", to]);
    until(m, &format!("E{to:>2}"), 1000);
    press(m, &["REC"]);
    if cancel {
        pause(m, 700);
        press(m, &["CANCEL"]);
        pause(m, 1000);
    } else {
        until(m, "don", 60_000);
    }
    step(m, &format!("render of pattern {pattern} onto E{to}"));
    leave(m);
}

fn resample_onto(m: &mut Machine, to: &str) {
    press(m, &["RESAMPLE"]);
    turn(m, 2, 1023);
    bank(m, "BANK E/J");
    press(m, &["REC", to]);
    pause(m, 400);
}

/// The checklist's pieces 1 to 7, or those named, each as the machine is after power-on or after the one before.
fn play(build: &Build, from: &Path, out: &Path, parts: &str, latency: u64) {
    let mut m = on(build, Card::from_dir(from, DEFAULT_SIZE).unwrap());
    m.bus.sdhi.latency = ms(1) * latency / 1000;
    let m = &mut m;
    for part in parts.chars() {
        match part {
            '1' => backups(m),
            '2' => renders(m),
            '3' => resamples(m),
            '4' => heavy_resample(m),
            '5' => effect_resample(m),
            '6' => steps_and_drums(m),
            '7' => by_ear(m),
            _ => panic!("no part {part}"),
        }
    }
    save(m, out);
}

/// A Backup Save (pad 6) or Load (pad 5) with this slot.
fn backup(m: &mut Machine, pad: &str, slot: &str) {
    holding(m, "FUNC", &[pad]);
    press(m, &[slot, "REC"]);
    pause(m, 20_000);
    step(
        m,
        if pad == "6" {
            "Backup Save"
        } else {
            "Backup Load"
        },
    );
    press(m, &["CANCEL"]);
    pause(m, 500);
}

/// The card as it is, wrong on purpose, into slot 2; then slot 1, which puts everything right.
fn backups(m: &mut Machine) {
    backup(m, "6", "2");
    backup(m, "5", "1");
}

fn renders(m: &mut Machine) {
    render(m, "1", 0, Some(0), "1", false);
    render(m, "1", 0, Some(0), "2", false);
    render(m, "2", 320, Some(1023), "3", false);
    render(m, "3", 0, None, "4", false);
    render(m, "2", 1000, None, "5", true);
}

fn resamples(m: &mut Machine) {
    resample_onto(m, "6");
    press(m, &["PATTERN SELECT", "1"]);
    pause(m, 5000);
    press(m, &["PATTERN SELECT", "REC"]);
    pause(m, 3000);
    step(m, "pattern 1 and the recording together, onto E6");
    press(m, &["PATTERN SELECT", "1", "2", "PATTERN SELECT"]);
    pause(m, 4000);
    resample_onto(m, "7");
    press(m, &["PATTERN SELECT", "1"]);
    pause(m, 5000);
    press(m, &["PATTERN SELECT", "REC"]);
    pause(m, 3000);
    step(m, "over pattern 2, onto E7");
    press(m, &["PATTERN SELECT", "1", "PATTERN SELECT"]);
}

/// Long pads, chords and the drums at once.
fn heavy_resample(m: &mut Machine) {
    press(m, &["PATTERN SELECT", "2", "PATTERN SELECT"]);
    pause(m, 1000);
    feature(m, 716, "drU");
    press(m, &["SUB PAD"]);
    leave(m);
    resample_onto(m, "8");
    press(m, &["REC", "BANK C/H"]);
    for _ in 0..4 {
        for keys in [["1", "5", "8"], ["3", "6", "10"]] {
            for k in keys {
                m.bus.button(b(k), true);
            }
            pause(m, 900);
            for k in keys {
                m.bus.button(b(k), false);
            }
            pause(m, 300);
        }
    }
    press(m, &["REC"]);
    pause(m, 5000);
    step(m, "long pads, chords and drums, onto E8");
    assert!(!lit(m, b("REC")), "still recording");
    feature(m, 716, "drU");
    press(m, &["SUB PAD"]);
    leave(m);
    press(m, &["PATTERN SELECT", "2", "PATTERN SELECT"]);
}

/// An effect switched on while it waits; then as for E6.
fn effect_resample(m: &mut Machine) {
    resample_onto(m, "9");
    m.bus.wsp.set_effects(true);
    press(m, &["FX 3", "PATTERN SELECT", "1"]);
    pause(m, 5000);
    press(m, &["PATTERN SELECT", "REC", "FX 3"]);
    pause(m, 3000);
    m.bus.wsp.set_effects(false);
    press(m, &["PATTERN SELECT", "1", "PATTERN SELECT"]);
    step(m, "with an effect, onto E9");
}

/// Step entry, then the drums onto a pad.
fn steps_and_drums(m: &mut Machine) {
    bank(m, "BANK A/F");
    feature(m, 380, "5tP");
    press(m, &["4"]);
    press(m, &["1", "3", "5", "7"]);
    holding(m, "SUB PAD", &["BANK D/I", "2"]);
    press(m, &["4", "8", "CANCEL"]);
    pause(m, 1500);
    step(m, "pattern A4, step by step");
    leave(m);
    feature(m, 716, "drU");
    press(m, &["RESAMPLE", "BANK E/J", "11"]);
    until(m, "E11", 1000);
    press(m, &["REC"]);
    pause(m, 12_000);
    step(m, "the drums onto E11");
    leave(m);
}

/// The loudest sample of the next `t` ms.
fn peak(m: &mut Machine, t: u64) -> u16 {
    m.bus.wsp.take_output();
    pause(m, t);
    let sound = m.bus.wsp.take_output();
    sound
        .iter()
        .flatten()
        .map(|s| s.unsigned_abs())
        .max()
        .unwrap_or(0)
}

/// What is left to the ear, checked here: that each gesture does what the checklist says.
fn by_ear(m: &mut Machine) {
    m.bus.button(b("3"), true);
    pause(m, 500);
    feature(m, 512, "5dC");
    press(m, &["REC"]);
    until(m, "5.on", 1000);
    leave(m);
    let before = peak(m, 300);
    press(m, &["1"]);
    pause(m, 150); // A1 is over, A3 still low
    let (low, after) = (peak(m, 40), {
        pause(m, 1500);
        peak(m, 300)
    });
    step(m, &format!("the sidechain: {before}, {low}, {after}"));
    assert!(low < before * 3 / 4 && after > before * 9 / 10);
    m.bus.button(b("3"), false);
    feature(m, 512, "5dC");
    press(m, &["REC"]);
    until(m, "5.oF", 1000);
    leave(m);
    assert_eq!(peak(m, 200), 0, "A3 let go");

    press(m, &["BANK C/H"]);
    m.bus.button(b("5"), true);
    pause(m, 500);
    press(m, &["PATTERN SELECT"]);
    assert!(peak(m, 200) > 500, "the key held");
    m.bus.button(b("5"), false);
    pause(m, 300);
    assert_eq!(peak(m, 300), 0, "a key let go on the pattern page");
    press(m, &["PATTERN SELECT"]);
    for _ in 0..3 {
        m.bus.button(b("5"), true);
        pause(m, 400);
        press(m, &["MARK"]);
        m.bus.button(b("5"), false);
        pause(m, 300);
        assert_eq!(peak(m, 200), 0, "MARK on a held key");
    }
    for i in 0..60 {
        for k in [1, 5, 8, 11] {
            m.bus
                .button(b(&(1 + (k + i * 5) % 12).to_string()), i % 2 == 0);
        }
        pause(m, 90);
    }
    for k in 1..=12 {
        m.bus.button(b(&k.to_string()), false);
    }
    pause(m, 1000);
    assert_eq!(peak(m, 300), 0, "after the fast chords");
    step(m, "the keyboard: nothing left");
}

fn main() {
    let build = build().expect("no build: FIRMWARE_BUILD");
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["card", out] => make(build, Path::new(out)),
        ["play", from, out, parts, latency] => {
            let latency = latency.parse().unwrap();
            play(build, Path::new(from), Path::new(out), parts, latency);
        }
        _ => eprintln!(
            "hardware_kit card <folder> | play <card's folder> <folder> <parts> <microseconds>"
        ),
    }
}
