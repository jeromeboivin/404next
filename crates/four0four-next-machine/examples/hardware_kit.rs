//! The test card of 3.10's hardware session (`docs/plans/hardware-test-3.10.md`), and the test robot run on it in the emulator:
//! what the machine's results are compared with (`scripts/hardware-test-3.10.py`).
//!
//! `cargo run --release -p four0four-next-machine --example hardware_kit -- card <folder>` makes the card's content;
//! `… -- robot <card's folder> <folder> <microseconds>` runs the robot on it, on a card that takes this long to answer, and
//! writes the card's content afterwards. `… -- steps <folder>` makes the card of the steps' test instead, `… -- pitch <folder>` that
//! of step pitch's, `… -- generator <folder>` the generator's, but for its models, `… -- bass <folder>` the bass's, and
//! `… -- trim <folder>` the loop trim's.
//! `FIRMWARE_BUILD` is the folder of the build.

use std::path::Path;

use four0four_next_machine::Machine;
use four0four_next_machine::card::Card;
use four0four_next_machine::clock::ms;
use four0four_next_machine::machine::Stop;
use four0four_next_machine::operate::{display, lit, power_on, stock_import, wait};

#[path = "../tests/common/beats.rs"]
mod beats;
#[path = "../tests/common/mod.rs"]
mod common;
#[path = "../tests/common/render_kit.rs"]
mod render_kit;
use common::{Build, build};
use four0four_next_pads::Audio;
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
    let names = ["Lib", "5tP", "5dC", "drU", "rnd", "CUt"];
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
    feature(&mut m, 430, "5dC");
    until(&mut m, "5.oF", 1000);
    press(&mut m, &["1"]);
    turn(&mut m, 0, 600);
    turn(&mut m, 1, 260);
    turn(&mut m, 2, 600);
    pause(&mut m, 1500);
    leave(&mut m);
    feature(&mut m, 600, "drU");
    holding(&mut m, "PATTERN SELECT", &["3"]);
    pause(&mut m, 1500);
    leave(&mut m);
    pause(&mut m, 2000);

    // Slot 1 holds all this. What is on the card is then made wrong: A4's speed, the sidechain, the drums' pattern, and
    // A1 silent.
    holding(&mut m, "FUNC", &["6"]);
    press(&mut m, &["1", "REC"]);
    pause(&mut m, 20_000);
    press(&mut m, &["CANCEL"]);
    pause(&mut m, 500);
    press(&mut m, &["4", "TIME/BPM"]);
    turn(&mut m, 2, 900);
    press(&mut m, &["TIME/BPM"]);
    feature(&mut m, 430, "5dC");
    press(&mut m, &["2", "2"]);
    pause(&mut m, 1500);
    leave(&mut m);
    feature(&mut m, 600, "drU");
    holding(&mut m, "PATTERN SELECT", &["5"]);
    until(&mut m, "P 5", 1000);
    pause(&mut m, 1500);
    leave(&mut m);
    save(&mut m, out);
    let a1 = out.join(SMPL).join("A0000001.WAV");
    let mut silent = std::fs::read(&a1).unwrap();
    silent[512..].fill(0);
    std::fs::write(a1, silent).unwrap();
    // The robot's own library: a folder, and a file in it.
    let samples = sound(41, 500.0, 2.0, 2, 12_000.0).samples();
    let bytes = 2 * samples.len() as u32;
    let mut wav = [b"RIFF".as_slice(), &(bytes + 36).to_le_bytes(), b"WAVEfmt "].concat();
    wav.extend([
        16, 0, 0, 0, 1, 0, 2, 0, 0x44, 0xAC, 0, 0, 0x10, 0xB1, 2, 0, 4, 0, 16, 0,
    ]);
    wav.extend([b"data".as_slice(), &bytes.to_le_bytes()].concat());
    wav.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    let library = out.join("404NEXT/ROBOTLIB/TEST");
    std::fs::create_dir_all(&library).unwrap();
    std::fs::write(library.join("SOUND.WAV"), wav).unwrap();
    println!("the test card's content is in {}", out.display());
}

/// The card of the steps' test (`docs/plans/hardware-test-steps.md`): two clicks to count, six tones that keep the card busy,
/// and pattern A1 full of them, with a click on every beat.
fn steps(build: &Build, out: &Path) {
    let tone = |hz: f64, sounding: usize, frames: usize, peak: f64| {
        let v: Vec<i16> = (0..frames)
            .map(|i| match i < sounding {
                true => {
                    let w = i as f64 * hz * std::f64::consts::TAU / 44_100.0;
                    let end = ((sounding - i) as f64 / 40.0).min(1.0);
                    (w.sin() * end * peak) as i16
                }
                false => 0,
            })
            .collect();
        Audio::from_samples(44_100, 1, &v)
    };
    let names = ["A3", "A4", "A5", "A6", "A7", "A8"];
    let mut sounds = vec![
        Sound::new("A1", tone(1500.0, 441, 2000, 8000.0)),
        Sound::new("A2", tone(5000.0, 441, 2000, 8000.0)),
    ];
    for (i, name) in names.into_iter().enumerate() {
        let hz = 110.0 + 40.0 * i as f64;
        sounds.push(Sound::new(name, tone(hz, 30_000, 30_000, 900.0)));
    }
    let mut hits = Vec::new();
    for (bar, beat) in (1..=2).flat_map(|bar| (1..=4).map(move |beat| (bar, beat))) {
        hits.push(format!("A1@{bar}.{beat}.1"));
        for part in 1..=4 {
            hits.extend(names.map(|n| format!("{n}@{bar}.{beat}.{part}")));
        }
    }
    let hits: Vec<&str> = hits.iter().map(String::as_str).collect();
    let mut m = on(build, card(build, &sounds, &[(2, &hits)]));
    save(&mut m, out);
    println!("the test card's content is in {}", out.display());
}

/// The card of the generator's test (`docs/plans/hardware-test-generator.md`): four long looped tones, A1's without a seam, to
/// keep the card busy and to hear any hole in them; the drums' file, with a hit in patterns 13 to 16, which REC must leave.
fn generator(build: &Build, out: &Path) {
    let looped = |pad, audio| Sound {
        looped: true,
        ..Sound::new(pad, audio)
    };
    let tone: Vec<i16> = (0..12 * 44_100)
        .flat_map(|i| {
            let w = f64::from(i) * 220.0 * std::f64::consts::TAU / 44_100.0;
            [(w.sin() * 6000.0) as i16; 2]
        })
        .collect();
    let sounds = [
        looped("A1", Audio::from_samples(44_100, 2, &tone)),
        looped("A2", sound(12, 277.0, 12.0, 2, 2500.0)),
        looped("A3", sound(13, 330.0, 12.0, 2, 2500.0)),
        looped("A4", sound(14, 440.0, 12.0, 2, 2500.0)),
    ];
    let mut m = on(build, card(build, &sounds, &[]));
    feature(&mut m, 600, "drU");
    until(&mut m, "P 1", 3000);
    turn(&mut m, 2, 900); // their level: the drums are saved
    pause(&mut m, 2500);
    leave(&mut m);
    save(&mut m, out);
    let drums = out.join("404NEXT/DRUMS.BIN");
    let mut bank = std::fs::read(&drums).unwrap();
    for n in 12..16 {
        bank[4 + 16 * 84 + n * 226 + n - 12] = 1;
    }
    std::fs::write(drums, bank).unwrap();
    println!("the test card's content is in {}", out.display());
}

/// A bass note: its step, the note, how many steps long, 1 an accent and 2 a slide, its chance.
type Note = (usize, u8, u8, u8, u8);

/// The card of the bass's test (`docs/plans/hardware-test-bass.md`): A1 a long tone without a seam, to hear any hole in it; bank
/// C twelve tones, to ring all at once. The drums: pattern 6, their heaviest, again as 9 to 11; 12 to 16 have no hits.
/// The bass: a note on every step of 9 to 11, for two waves, acid and a supersaw; an acid line, the same with the two others
/// on 13 to 15; on 12 a note that always plays and eight that play half of the time; 16 empty, for the robot to write.
fn bass(build: &Build, out: &Path) {
    let tone = |hz: f64, secs: u32, channels: u16, peak: f64| {
        let v: Vec<i16> = (0..secs * 44_100)
            .flat_map(|i| {
                let w = f64::from(i) * hz * std::f64::consts::TAU / 44_100.0;
                vec![(w.sin() * peak) as i16; usize::from(channels)]
            })
            .collect();
        Audio::from_samples(44_100, channels, &v)
    };
    let looped = |pad, audio| Sound {
        looped: true,
        ..Sound::new(pad, audio)
    };
    let names: Vec<String> = (1..=12).map(|n| format!("C{n}")).collect();
    let mut sounds = vec![
        looped("A1", tone(220.0, 12, 2, 6000.0)),
        Sound::new("A2", tone(440.0, 1, 1, 900.0)), // short, to be the current pad
    ];
    for (i, name) in names.iter().enumerate() {
        sounds.push(looped(name, tone(110.0 + 55.0 * i as f64, 4, 1, 900.0)));
    }
    let mut m = on(build, card(build, &sounds, &[]));
    feature(&mut m, 600, "drU");
    until(&mut m, "P 1", 3000);
    turn(&mut m, 2, 900); // their level: the drums are saved
    pause(&mut m, 500);
    press(&mut m, &["LO-FI"]);
    until(&mut m, "b 1", 2000);
    turn(&mut m, 2, 800); // the bass's
    pause(&mut m, 2500);
    leave(&mut m);
    save(&mut m, out);

    let path = out.join("404NEXT/DRUMS.BIN");
    let mut bank = std::fs::read(&path).unwrap();
    let pattern = |n: usize| 4 + 16 * 84 + (n - 1) * 226..4 + 16 * 84 + n * 226;
    // 9 to 16 have no hits in the first bank.
    for n in 9..=11 {
        bank.copy_within(pattern(6), pattern(n).start);
    }
    std::fs::write(path, bank).unwrap();

    let path = out.join("404NEXT/BASS.BIN");
    let mut file = std::fs::read(&path).unwrap();
    assert_eq!(file.len(), 1288, "BASS.BIN");
    file[4 + 9 * 12] = 4; // sound 10 a supersaw
    let full: Vec<Note> = (0..16).map(|s| (s, 48, 1, 0, 100)).collect();
    let line: Vec<Note> = vec![
        (0, 33, 1, 1, 100),
        (1, 33, 1, 0, 100),
        (2, 45, 1, 2, 100),
        (3, 33, 1, 0, 100),
        (5, 36, 1, 3, 100),
        (6, 45, 1, 1, 100),
        (7, 33, 1, 0, 100),
        (8, 33, 1, 0, 100),
        (10, 45, 1, 3, 100),
        (11, 43, 1, 2, 100),
        (12, 36, 1, 0, 100),
        (13, 33, 1, 1, 100),
        (14, 45, 1, 1, 100),
        (15, 34, 1, 2, 100),
    ];
    let draws: Vec<Note> = (0..9)
        .map(|i| {
            (
                if i == 0 { 0 } else { 2 * i - 1 },
                45,
                1,
                0,
                if i == 0 { 100 } else { 50 },
            )
        })
        .collect();
    for (n, sound, notes) in [
        (9, 8, &full),
        (10, 14, &full),
        (11, 9, &full),
        (12, 4, &draws),
        (13, 14, &line),
        (14, 8, &line),
        (15, 9, &line),
    ] {
        let to = &mut file[4 + 16 * 12 + (n - 1) * 68..][..68];
        to.fill(0);
        for (s, note, len, flags, chance) in notes {
            to[s * 4..][..4].copy_from_slice(&[*note, *len, *flags, *chance]);
        }
        to[64] = sound;
    }
    std::fs::write(path, file).unwrap();
    println!("the test card's content is in {}", out.display());
}

/// The card of step pitch's test (`docs/plans/hardware-test-step-pitch.md`): two tones of 440 Hz read from the card, in mono and in
/// stereo, a blip, and long tones, six in stereo and twelve in mono, each at a frequency of its own
/// (`scripts/step-pitch-test-card.py` has them too). Pattern A1: both tones at six pitches. A3: four beats of one. A7 to A10: the
/// long ones, more in each bar, an octave up and two.
fn pitch(build: &Build, out: &Path) {
    let tone = |pad, hz: f64, seconds: f64, channels: u16, peak: f64| {
        let v: Vec<i16> = (0..(seconds * 44_100.0) as usize)
            .flat_map(|i| {
                let w = i as f64 * hz * std::f64::consts::TAU / 44_100.0;
                std::iter::repeat_n((w.sin() * peak) as i16, channels.into())
            })
            .collect();
        Sound {
            gate: true,
            ..Sound::new(pad, Audio::from_samples(44_100, channels, &v))
        }
    };
    let mut sounds = vec![
        tone("A1", 440.0, 2.0, 1, 9000.0),
        tone("A2", 440.0, 2.0, 2, 9000.0),
        tone("A3", 3000.0, 0.05, 1, 9000.0),
    ];
    let own = |i: usize| 200.0 + 35.0 * i as f64;
    let stereo = ["B1", "B2", "B3", "B4", "B5", "B6"];
    let mono = [
        "C1", "C2", "C3", "C4", "C5", "C6", "C7", "C8", "C9", "C10", "C11", "C12",
    ];
    for (i, pad) in stereo.into_iter().enumerate() {
        sounds.push(tone(pad, own(i), 10.0, 2, 2300.0));
    }
    for (i, pad) in mono.into_iter().enumerate() {
        sounds.push(tone(pad, own(i), 10.0, 1, 2300.0));
    }
    let mut card = card(build, &sounds, &[]);
    // A pattern's record: byte 3 is the pitch, but for a plain hit (docs/plans/step-pitch-milestone.md).
    let hit = |gap: u8, on: u8, k: i32, len: u16| {
        let up = match k {
            0 => 0,
            ..-12 => k + 254,
            -12..=12 => k + 116,
            _ => k + 229,
        };
        let [hi, lo] = len.to_be_bytes();
        [
            gap,
            46 + on,
            0x40,
            up as u8,
            127,
            if k == 0 { 64 } else { 100 },
            hi,
            lo,
        ]
    };
    let end = |bars| [[0, 0x8C, 0, 0, 0, 0, 0, 0], [0, bars, 0, 0, 0, 0, 0, 0]];
    let mut melody = Vec::new();
    for on in [1, 2] {
        melody.extend([-24, -12, 0, 7, 12, 24].map(|k| hit(48, on, k, 30)));
    }
    melody.push([192, 0x80, 0, 0, 0, 0, 0, 0]);
    melody.extend(end(2));
    put_records(&mut card, 1, &melody);
    let mut beats = [hit(96, 1, 0, 40); 4].to_vec();
    beats.extend(end(1));
    put_records(&mut card, 3, &beats);
    let groups: [(u8, [u8; 3]); 2] = [(13, [2, 4, 6]), (25, [4, 8, 12])];
    for (n, (from, pads, k)) in (7..).zip(
        groups
            .iter()
            .flat_map(|(from, pads)| [12, 24].map(|k| (*from, *pads, k))),
    ) {
        let mut p = Vec::new();
        for count in pads {
            p.extend((0..count).map(|i| hit(0, from + i, k, 350)));
            p.extend([[192, 0x80, 0, 0, 0, 0, 0, 0]; 2]);
        }
        p.extend(end(3));
        put_records(&mut card, n, &p);
    }
    let mut m = on(build, card);
    save(&mut m, out);
    println!("the test card's content is in {}", out.display());
}

/// The card of the loop trim's test (`docs/plans/hardware-test-loop-trim.md`): drums at 118 BPM, eight bars and more on A1, in
/// mono with every setting on A2, AIFF on A3, 128 bars on A5; a hit between two silences on A4; more drums on A6 and A7.
fn trim(build: &Build, out: &Path) {
    let silence = |seconds: f64| vec![0i16; (seconds * beats::RATE) as usize * 2];
    let mut hit = silence(0.5);
    hit.extend(sound(3, 300.0, 0.4, 2, 12_000.0).samples());
    hit.extend(silence(0.7));
    let sounds = [
        Sound {
            level: 90,
            ..Sound::new("A1", beats::drums(38.0, 2))
        },
        Sound {
            gate: true,
            speed: 12,
            group: 3,
            pan: -20,
            level: 100,
            ..Sound::new("A2", beats::drums(20.0, 1))
        },
        Sound::new("A4", Audio::from_samples(44_100, 2, &hit)),
        Sound::new("A5", beats::drums(268.0, 2)),
        Sound::new("A6", beats::drums(40.0, 2)),
        Sound::new("A7", beats::drums(30.0, 2)),
    ];
    let mut card = card(build, &sounds, &[]);
    card.write_file("/ROLAND/IMPORT/A.AIF", &beats::aiff(&beats::drums(24.0, 1)))
        .unwrap();
    let mut m = on(build, card);
    stock_import(&mut m, b("3")).unwrap();
    save(&mut m, out);
    println!("the test card's content is in {}", out.display());
}

/// Time passes, and 1.07's Auto Off is watched: the UI task keeps its address in MACL, across calls that reach our code.
/// With another number there, 1.07 takes what it reads for its count, and may switch the machine off.
fn watched(m: &mut Machine, millis: u64) {
    let end = m.bus.now + ms(millis);
    while m.bus.now < end {
        match m.run(end - m.bus.now, &[0x0C0D_1A76, 0x0C0D_1A94, 0x0C0D_1AA4]) {
            Stop::Limit => {}
            Stop::Breakpoint(_) => {
                assert_eq!(m.cpu.macl, 0x0CDA_F94C, "1.07's Auto Off: MACL lost")
            }
            stop => panic!("{stop} at {:08X}", m.cpu.pc),
        }
    }
}

/// The test robot (`firmware/src/firmware/robot/robot.c`) on this card, opened as its owner does, until it says it is over:
/// what it showed, and the card's content afterwards. The effects are on only while FILTER+DRIVE or DELAY is lit: they are slow here.
fn robot(build: &Build, from: &Path, out: &Path, latency: u64) {
    // 16 GB: 1.07 keeps some 4 KB of memory more for each GB.
    let mut m = on(build, Card::from_dir(from, 16 << 30).unwrap());
    m.bus.sdhi.latency = ms(1) * latency / 1000;
    let m = &mut m;
    let start = m.bus.now;
    holding(m, "FUNC", &["SUB PAD"]);
    let (mut last, mut still, mut started) = (String::new(), 0, false);
    let mut on = [false; 5];
    while m.bus.now - start < ms(1_500_000) {
        watched(m, 50);
        let effects = ["FX 1", "FX 2", "FX 3", "FX 4", "FX 5"].map(|name| lit(m, b(name)));
        m.bus.wsp.set_effects(effects[0] || effects[2]);
        if effects != on {
            let t = (m.bus.now - start) as f64 / ms(1000) as f64;
            println!("{t:7.1} s  effects lit: {effects:?}");
            on = effects;
        }
        let now = display(m).to_string();
        still = if now == last { still + 1 } else { 0 };
        if now != last {
            let t = (m.bus.now - start) as f64 / ms(1000) as f64;
            println!("{t:7.1} s  [{now}]");
        }
        if still > 0 && still % 400 == 0 {
            let t = (m.bus.now - start) as f64 / ms(1000) as f64;
            println!(
                "{t:7.1} s  the same for {} s, at {:08X}",
                still / 20,
                m.cpu.pc
            );
        }
        // Over: the robot has given the knob scan back. Or the machine has stopped answering: power-off.
        let scan = m.bus.peek(0x0C0D_1C48, 4).unwrap();
        started |= scan != 0x0C0A_D538;
        if (started && scan == 0x0C0A_D538 && still == 40) || (still == 100 && now == "bLc") {
            break;
        }
        last = now;
    }
    save(m, out);
}

fn main() {
    let build = build().expect("no build: FIRMWARE_BUILD");
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["card", out] => make(build, Path::new(out)),
        ["steps", out] => steps(build, Path::new(out)),
        ["pitch", out] => pitch(build, Path::new(out)),
        ["generator", out] => generator(build, Path::new(out)),
        ["bass", out] => bass(build, Path::new(out)),
        ["trim", out] => trim(build, Path::new(out)),
        ["robot", from, out, latency] => robot(
            build,
            Path::new(from),
            Path::new(out),
            latency.parse().unwrap(),
        ),
        _ => {
            eprintln!(
                "hardware_kit card <folder> | steps <folder> | pitch <folder> | generator <folder> | bass <folder> | trim <folder> | robot <card's folder> <folder> <microseconds>"
            )
        }
    }
}
