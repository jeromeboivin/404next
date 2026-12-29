//! Step pitch (`docs/plans/step-pitch-milestone.md`): a pattern's hit at a pitch of its own, in byte 3 of its record. What is
//! heard: every kind of sample, short and long, over the whole range; with varispeed, Time Modify, slices and chromatic
//! banks; recorded over, rendered, and with step entry loaded. The byte's decoding is tested in `test_poly.c`.
//! Skipped without the stock file, python3 or the SH cross compiler (see `common`).

mod common;
#[path = "common/render_kit.rs"]
mod render_kit;
use common::{Build, build};
use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{format_card, power_on, stock_import, wait};
use four0four_next_machine::wav;
use four0four_next_pads::pattern::Pattern;
use four0four_next_pads::{Audio, Pads};
use render_kit::*;

const PAD_INFO: &str = "ROLAND/SP-404SX/SMPL/PAD_INFO.BIN";
/// The left side's tone, and the right side's on a stereo pad.
const HZ: [f64; 2] = [440.0, 660.0];

/// Byte 3 of a hit `k` semitones up.
fn byte(k: i32) -> u8 {
    (match k {
        -24..-12 => k + 254,
        -12..=12 => k + 116,
        13..=24 => k + 229,
        _ => panic!("{k} semitones"),
    }) as u8
}

/// A hit of pad `on` (from 1; 13 is B1) for `len` ticks, `gap` ticks before the next record. None: a plain one.
fn hit(gap: u8, on: u8, k: Option<i32>, len: u16) -> [u8; 8] {
    let [hi, lo] = len.to_be_bytes();
    // (Byte 5: 1.07's own, or that a pitched hit always plays.)
    let rv = if k.is_some() { 100 } else { 64 };
    [gap, 46 + on, 0x40, k.map_or(0, byte), 127, rv, hi, lo]
}
fn end(bars: u8) -> [[u8; 8]; 2] {
    [[0, 0x8C, 0, 0, 0, 0, 0, 0], [0, bars, 0, 0, 0, 0, 0, 0]]
}

/// The tones, as long as this.
fn tones(seconds: f64, channels: u16) -> Vec<i16> {
    (0..(seconds * 44_100.0) as usize)
        .flat_map(|i| {
            HZ[..channels.into()].iter().map(move |hz| {
                ((i as f64 * hz * std::f64::consts::TAU / 44_100.0).sin() * 9000.0) as i16
            })
        })
        .collect()
}
fn tone(on: &str, seconds: f64, channels: u16) -> Sound<'_> {
    let audio = Audio::from_samples(44_100, channels, &tones(seconds, channels));
    Sound {
        gate: true,
        ..Sound::new(on, audio)
    }
}

/// The frequency of a clean tone, from its first rise through 0 to its last; and that every turn in between is as long
/// as the others, so that nothing is missing, repeated or read from the wrong place.
#[track_caller]
fn hz(what: &str, v: &[Frame], side: usize) -> f64 {
    let x: Vec<f64> = v.iter().map(|f| f64::from(f[side])).collect();
    let rises: Vec<f64> = (1..x.len())
        .filter(|&i| x[i - 1] < 0.0 && x[i] >= 0.0)
        .map(|i| i as f64 - x[i] / (x[i] - x[i - 1]))
        .collect();
    assert!(rises.len() > 8, "{what}: silence, {} turns", rises.len());
    let n = rises.len() - 1;
    let turn = (rises[n] - rises[0]) / n as f64;
    for w in rises.windows(2) {
        assert!(
            (w[1] - w[0] - turn).abs() < 0.15 + turn * 0.01,
            "{what}: a turn of {:.2} frames at {:.0}, not {turn:.2}",
            w[1] - w[0],
            w[0]
        );
    }
    44_100.0 / turn
}

/// `v` holds this pad's tones, `k` semitones up, within 3 cents.
#[track_caller]
fn at_pitch(what: &str, v: &[Frame], channels: u16, k: f64) {
    for side in 0..2 {
        let own = HZ[if channels == 2 { side } else { 0 }];
        let up = 12.0 * (hz(what, v, side) / own).log2();
        assert!((up - k).abs() < 0.03, "{what}: {up:.3} semitones, not {k}");
    }
}

/// The pattern's beats from its first sound on: from 23 ms after the first one's start to 60 ms before the last one's end.
fn beats(out: &[Frame], from: usize, beats: usize) -> &[Frame] {
    let at = first(out, 0) + from * BEAT;
    &out[at + 1000..at + beats * BEAT - 2600]
}

/// The tables of the readers the voices have (`FILL_SLOTS_FWD`, `FILL_SLOTS_REV` in build.py).
fn readers(m: &Machine) -> Vec<u32> {
    (0..12)
        .map(|v| m.bus.peek(0x0CC1_CBA0 + v * 0xC05C + 0xC058, 4).unwrap())
        .collect()
}

/// WAV or AIFF pads as 1.07 imports them: A1 mono and A2 stereo, forward; A3 and A4 the same in reverse.
fn four_kinds(build: &Build, aiff: bool, seconds: f64, pattern: &[[u8; 8]]) -> Machine {
    let mut card =
        format_card(&build.update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
    for (i, ch) in [1, 2, 1, 2].into_iter().enumerate() {
        let x = tones(seconds, ch);
        let (name, file) = if aiff {
            ("AIF", wav::write_aiff(44_100, ch, 16, &x))
        } else {
            ("WAV", wav::write(44_100, ch, &x))
        };
        card.write_file(&format!("/ROLAND/IMPORT/T{i}.{name}"), &file)
            .unwrap();
    }
    let mut m = power_on(&build.update, Some(card), &[]).unwrap();
    wait(&mut m, ms(3200)).unwrap();
    stock_import(&mut m, b("1")).unwrap();
    wait(&mut m, ms(1000)).unwrap();
    let mut card = m.bus.sdhi.remove().unwrap();
    let mut info = card.read_file(PAD_INFO).unwrap();
    for (i, r) in info.chunks_mut(32).take(4).enumerate() {
        assert_eq!(r[21], u8::from(!aiff), "the pad's form");
        assert_eq!(r[22], [1, 2, 1, 2][i], "its channels");
        (r[16], r[18], r[19], r[20]) = (127, 0, 1, (i / 2) as u8);
    }
    card.write_file(PAD_INFO, &info).unwrap();
    build.install(&mut card);
    put_records(&mut card, 1, pattern);
    power(build, card)
}

/// Each pad's five steps: two octaves down for two beats (a long sample is then read from the card), then a beat each.
const STEPS: [(i32, usize); 5] = [(-24, 2), (-12, 1), (0, 1), (7, 1), (24, 1)];

fn every_kind(aiff: bool, seconds: f64) {
    let Some(build) = build() else { return };
    let mut p = Vec::new();
    for on in 1..=4 {
        for (k, beats) in STEPS {
            // (From the first tick on: that is where 1.07 is fragile.)
            p.push(hit(96 * beats as u8, on, Some(k), 96 * beats as u16 - 2));
        }
    }
    p.extend(end(6));
    let mut m = four_kinds(build, aiff, seconds, &p);
    let mut used = Vec::new();
    press(&mut m, &["PATTERN SELECT"]);
    wait(&mut m, ms(500)).unwrap();
    m.bus.wsp.take_output();
    press(&mut m, &["1"]);
    let mut out = Vec::new(); // (the machine keeps ten seconds of it)
    for _ in 0..125 {
        wait(&mut m, ms(100)).unwrap();
        out.extend(m.bus.wsp.take_output());
        used.extend(readers(&m));
    }
    used.sort_unstable();
    used.dedup();
    let mut at = 0;
    for on in 1..=4 {
        for (k, n) in STEPS {
            let what = format!("aiff {aiff}, {seconds} s, pad A{on}, {k:+}");
            // A sample shorter than its step: as much of it as there is.
            let sounds = (seconds / 2f64.powf(f64::from(k) / 12.0) * 44_100.0) as usize;
            let v = beats(&out, at, n);
            at_pitch(
                &what,
                &v[..v.len().min(sounds - 1600)],
                [2, 1][on % 2],
                f64::from(k),
            );
            at += n;
        }
    }
    println!("aiff {aiff}, {seconds} s: readers {used:x?}");
    let slots = if aiff { AIFF_READERS } else { WAV_READERS };
    for r in slots {
        assert!(
            used.contains(&(r - 44)),
            "reader {r:#x} not used: {used:x?}"
        );
    }
}
/// Where the table of each kind's reader has its `fill`: mono, mono in reverse, stereo, stereo in reverse. The other two of
/// the ten are no pad's.
const WAV_READERS: [u32; 4] = [0x0C0F_6190, 0x0C0F_6200, 0x0C0F_6270, 0x0C0F_62E0];
const AIFF_READERS: [u32; 4] = [0x0C0F_5FD0, 0x0C0F_6040, 0x0C0F_60B0, 0x0C0F_6120];

#[test]
fn short_wav_pads_play_at_their_steps_pitch() {
    every_kind(false, 0.35);
}
#[test]
fn long_wav_pads_play_at_their_steps_pitch() {
    every_kind(false, 3.0);
}
#[test]
fn short_aiff_pads_play_at_their_steps_pitch() {
    every_kind(true, 0.35);
}
#[test]
fn long_aiff_pads_play_at_their_steps_pitch() {
    every_kind(true, 3.0);
}

/// Pattern A1 from pattern mode, this many beats from its first sound on.
fn heard(m: &mut Machine, beats: usize) -> Vec<Frame> {
    let out = played(m, 1, beats as f64 * 0.5 + 0.6);
    let at = first(&out, 0);
    out[at..].to_vec()
}

/// How strong this tone is in `v`, on the left.
fn strength(v: &[Frame], hz: f64) -> f64 {
    let w = hz * std::f64::consts::TAU / 44_100.0;
    let (re, im) = v.iter().enumerate().fold((0.0, 0.0), |(re, im), (n, x)| {
        let (sin, cos) = (w * n as f64).sin_cos();
        (re + f64::from(x[0]) * cos, im + f64::from(x[0]) * sin)
    });
    f64::hypot(re, im) / v.len() as f64
}

/// Where the strongest tone is, in semitones from `own`, up to `around` semitones from `near`: for sounds that are cut and
/// joined.
#[track_caller]
fn peak(v: &[Frame], own: f64, near: f64, around: i32) -> f64 {
    let at = |k: f64| strength(v, own * 2f64.powf(k / 12.0));
    let best = (-20 * around..=20 * around)
        .map(|i| near + f64::from(i) * 0.05)
        .max_by(|a, b| at(*a).total_cmp(&at(*b)))
        .unwrap();
    assert!(at(best) > 1000.0, "silence near {near}");
    best
}

/// The hits of pad `on`, a beat each: a plain one, then these.
fn melody(on: u8, steps: &[i32]) -> Vec<[u8; 8]> {
    let mut p = vec![hit(96, on, None, 90)];
    p.extend(steps.iter().map(|k| hit(96, on, Some(*k), 90)));
    p
}

#[test]
fn a_pads_own_speed_and_its_steps_pitch_multiply() {
    let Some(build) = build() else { return };
    // Varispeed fixed and following the tempo, stretched and squeezed by Time Modify, a loop. Its own pitch first.
    let whole = |on| tone(on, 2.0, 2);
    let sounds = [
        Sound {
            speed: 24,
            ..whole("A1")
        },
        Sound {
            speed: 62,
            ..whole("A2")
        },
        Sound {
            modify: Some(1000),
            ..whole("A3")
        },
        Sound {
            modify: Some(1400),
            pan: 20,
            ..whole("A4")
        },
        Sound {
            looped: true,
            ..tone("A5", 0.1, 1)
        },
        Sound {
            looped: true,
            reverse: true,
            speed: -20,
            ..tone("A6", 0.1, 1)
        },
    ];
    const UP: [i32; 3] = [7, -12, 12];
    let mut p: Vec<_> = (1..=6).flat_map(|on| melody(on, &UP)).collect();
    p.extend(end(6));
    let mut c = card(build, &sounds, &[]);
    let mut info = c.read_file(PAD_INFO).unwrap();
    info[32 + 24..32 + 28].copy_from_slice(&1000u32.to_be_bytes()); // A2's own tempo: 100, played at 120
    c.write_file(PAD_INFO, &info).unwrap();
    put_records(&mut c, 1, &p);
    let mut m = power(build, c);
    let mut v = Vec::new();
    press(&mut m, &["PATTERN SELECT"]);
    wait(&mut m, ms(500)).unwrap();
    m.bus.wsp.take_output();
    set_tempo(&mut m, BPM * 100);
    press(&mut m, &["1"]);
    for _ in 0..25 {
        wait(&mut m, ms(500)).unwrap();
        v.extend(m.bus.wsp.take_output());
    }
    let at = first(&v, 0);
    for (i, s) in sounds.iter().enumerate() {
        let of = |k: usize| &v[at + (4 * i + k) * BEAT + 1000..][..BEAT * 3 / 4];
        let own = peak(of(0), HZ[0], 0.0, 24); // wherever its speed puts it
        for (j, k) in UP.into_iter().enumerate() {
            let up = peak(of(j + 1), HZ[0], own + f64::from(k), 1) - own;
            println!("{}: own {own:+.2}, {k:+} plays {up:+.2}", s.pad);
            assert!(
                (up - f64::from(k)).abs() < 0.16,
                "{}: {up:+.2}, not {k:+}",
                s.pad
            );
        }
    }
}

/// CHROMA.BIN: bank A's source A1, in this mode (8: POL) an octave up.
fn chromatic(card: &mut Card, poly: bool) {
    let info = card.read_file(PAD_INFO).unwrap();
    let mut chroma = [b"CHR1".as_slice(), &[0; 40]].concat();
    chroma[4..8].copy_from_slice(&[1, 4, 3 | u8::from(poly) << 3, fingerprint(&info[..32])]);
    card.write_file("ROLAND/SP-404SX/SMPL/CHROMA.BIN", &chroma)
        .unwrap();
}

#[test]
fn a_chromatic_banks_source_counts_from_its_own_pitch() {
    let Some(build) = build() else { return };
    let mut p = melody(1, &[7, -5]);
    p.push([96, 62, 0x42, 0, 127, 64, 0, 90]); // a chromatic note, two semitones up
    p.extend(end(1));
    for poly in [false, true] {
        let mut c = card(build, &[tone("A1", 1.0, 2)], &[]);
        chromatic(&mut c, poly);
        put_records(&mut c, 1, &p);
        let mut m = power(build, c);
        wait(&mut m, ms(2000)).unwrap(); // (the bank's cache)
        let v = heard(&mut m, 4);
        for (i, k) in [0.0, 7.0, -5.0, 2.0].into_iter().enumerate() {
            at_pitch(&format!("poly {poly}, {k}"), beats(&v, i, 1), 2, k);
        }
    }
}

#[test]
fn a_slice_plays_at_its_steps_pitch() {
    let Some(build) = build() else { return };
    // Pad A1 cut in two: 440 Hz, then 880.
    let x: Vec<i16> = (0..88_200)
        .map(|i| {
            let hz = if i < 44_100 { 440.0 } else { 880.0 };
            ((f64::from(i) * hz * std::f64::consts::TAU / 44_100.0).sin() * 9000.0) as i16
        })
        .collect();
    let slice = |k: Option<i32>| {
        let mut r = hit(96, 2, k, 40);
        r[2] = 0x4C;
        r
    };
    let mut p = vec![
        slice(None),
        slice(Some(7)),
        slice(Some(-12)),
        slice(Some(12)),
    ];
    p.extend(end(1));
    let mut c = card(
        build,
        &[Sound {
            gate: true,
            ..Sound::new("A1", Audio::from_samples(44_100, 1, &x))
        }],
        &[],
    );
    put_records(&mut c, 1, &p);
    let mut m = power(build, c);
    chop(&mut m, "1", 2);
    let v = heard(&mut m, 4);
    for (i, k) in [0, 7, -12, 12].into_iter().enumerate() {
        let up = peak(&v[i * BEAT + 1000..][..7000], 880.0, f64::from(k), 1);
        assert!((up - f64::from(k)).abs() < 0.11, "{up:+.2}, not {k:+}");
    }
}

/// The pitch of each beat of a pattern of A1, stereo.
#[track_caller]
fn melody_heard(what: &str, v: &[Frame], want: &[i32]) {
    for (i, k) in want.iter().enumerate() {
        at_pitch(
            &format!("{what}, beat {i}"),
            beats(v, i, 1),
            2,
            f64::from(*k),
        );
    }
}

#[test]
fn a_pitched_pattern_recorded_over_edited_and_rendered() {
    let Some(build) = build() else { return };
    const UP: [i32; 4] = [-12, 5, 24, 12];
    let mut p: Vec<_> = UP.iter().map(|k| hit(96, 1, Some(*k), 90)).collect();
    p.extend(end(1));
    let mut c = card(
        build,
        &[
            tone("A1", 2.0, 2),
            Sound::new("A2", sound(3, 300.0, 0.05, 1, 9000.0)),
        ],
        &[],
    );
    put_records(&mut c, 1, &p);
    let mut m = power(build, c);
    melody_heard("from power-on", &heard(&mut m, 4), &UP);

    // Rendered: what plays.
    let r = rendered(&mut m, 1, 1, "C1");
    melody_heard("rendered", &r[first(&r, 0)..], &UP);

    // Step entry's plugin loaded, in the features menu, and left: it hears each note before 1.07 now.
    step_entry(&mut m);
    leave(&mut m);
    melody_heard("step entry loaded", &heard(&mut m, 4), &UP);

    // 1.07 records A2 over it: the pitches stay.
    press(&mut m, &["PATTERN SELECT", "REC", "1", "REC"]);
    wait(&mut m, ms(4500)).unwrap();
    press(&mut m, &["2"]);
    wait(&mut m, ms(2500)).unwrap();
    press(&mut m, &["CANCEL"]);
    wait(&mut m, ms(3000)).unwrap();
    let file = contents(&mut m)
        .read_file("/ROLAND/SP-404SX/PTN/PTN00001.BIN")
        .unwrap();
    let on = |n: u8| -> Vec<u8> {
        let of = file.chunks(8).filter(|r| r[1] == 46 + n && r[4] < 0x80);
        of.map(|r| r[3]).collect()
    };
    assert_eq!(on(1), UP.map(byte), "the pitches kept: {file:?}");
    assert_eq!(on(2), [0], "one hit recorded: {file:?}");
}

/// Every beat of a render is what 1.07 plays, to the last bit.
#[test]
fn a_pitched_pattern_is_rendered_as_it_plays() {
    let Some(build) = build() else { return };
    let sounds = [
        Sound::new("A1", sound(50, 300.0, 1.6, 2, 9000.0)), // chopped below: B1 on are its slices
        Sound::new("C1", sound(51, 500.0, 0.2, 1, 6000.0)),
        Sound {
            reverse: true,
            ..Sound::new("C2", sound(52, 400.0, 0.2, 2, 6000.0))
        },
        Sound {
            gate: true,
            speed: 3,
            pan: -20,
            ..Sound::new("C3", sound(53, 350.0, 1.5, 1, 6000.0))
        },
    ];
    let mut slice = hit(96, 2, Some(5), 90);
    slice[2] = 0x4C;
    let mut p = vec![
        hit(96, 25, Some(7), 90),
        hit(96, 25, Some(-12), 90),
        hit(96, 26, Some(12), 90),
        hit(96, 26, None, 90),
        hit(96, 27, Some(-5), 60),
        hit(96, 27, Some(24), 60),
        slice,
        hit(96, 25, None, 90),
    ];
    p.extend(end(2));
    let mut c = card(build, &sounds, &[]);
    put_records(&mut c, 1, &p);
    let mut m = power(build, c);
    chop(&mut m, "1", 4);
    let p = played(&mut m, 1, 4.6);
    let r = rendered(&mut m, 1, 1, "D1");
    assert_eq!(r.len(), 8 * BEAT);
    let start = first(&p, 0);
    for beat in 0..8 {
        let a = first(&r, (beat * BEAT).saturating_sub(400));
        let c = first(&p, (start + beat * BEAT).saturating_sub(400));
        assert!(a.abs_diff(beat * BEAT) < 40, "beat {beat} at {a}");
        let n = r[a..((beat + 1) * BEAT - 1500)]
            .iter()
            .rposition(|f| *f != [0, 0])
            .unwrap();
        assert!(n > 3000, "beat {beat}: {n} frames only");
        // A pad let go (GATE) begins to fade at a block of its own, in one and in the other.
        let n = if beat == 4 || beat == 5 { n - 1500 } else { n };
        assert_eq!(alike(&r[a..], &p[c..], n), n, "beat {beat}, of {n} frames");
    }
}

/// 1.07's Backup Save, the pattern changed in the pitch view, then Backup Load: the pitches saved are back and play.
#[test]
fn a_backup_keeps_the_pitches() {
    let Some(build) = build() else { return };
    const UP: [i32; 4] = [-12, 5, 24, 12];
    let mut p: Vec<_> = UP.iter().map(|k| hit(96, 1, Some(*k), 90)).collect();
    p.extend(end(1));
    let mut c = card(build, &[tone("A1", 2.0, 2)], &[]);
    put_records(&mut c, 1, &p);
    let mut m = power(build, c);
    let file = |m: &mut Machine| {
        contents(m)
            .read_file("/ROLAND/SP-404SX/PTN/PTN00001.BIN")
            .unwrap()
    };
    let saved = file(&mut m);
    let backup = |m: &mut Machine, pad: &str| {
        holding(m, "FUNC", &[pad]);
        press(m, &["1", "REC"]);
        wait(m, ms(6000)).unwrap();
    };
    backup(&mut m, "6");
    step_entry(&mut m);
    press(&mut m, &["1"]);
    wait(&mut m, ms(1000)).unwrap();
    press(&mut m, &["TIME/BPM"]);
    hold(&mut m, "1");
    turn(&mut m, 3);
    release(&mut m, "1");
    leave(&mut m);
    assert_eq!(pitches(&mut m)[0], (0, 3));
    assert!(file(&mut m) != saved);
    backup(&mut m, "5");
    assert!(file(&mut m) == saved, "the file loaded is another");
    // (1.07 is then at the tempo of its own.)
    set_tempo(&mut m, BPM * 100);
    melody_heard("loaded", &heard(&mut m, 4), &UP);
}

/// Step entry's pattern pads, from the Play page.
fn step_entry(m: &mut Machine) {
    m.bus.knob(0, 0);
    holding(m, "FUNC", &["SUB PAD"]);
    wait(m, ms(1500)).unwrap();
    m.bus.knob(0, 400);
    until(m, "5tP", 1000);
    press(m, &["REC"]);
    wait(m, ms(800)).unwrap();
}
/// Out of it, saving the pattern open, and of the menu.
fn leave(m: &mut Machine) {
    for t in [2000, 500, 500] {
        press(m, &["CANCEL"]);
        wait(m, ms(t)).unwrap();
    }
}

/// A1, the pitched pad, and A2, on the last beat of each bar.
const BLIPS: [f64; 2] = [2000.0, 700.0];

/// These patterns, from A1 on, and a blip on each of the two pads.
fn blips(update: &Build, patterns: &[Vec<[u8; 8]>]) -> Machine {
    let mut card =
        format_card(&update.update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
    if !update.files.is_empty() {
        update.install(&mut card);
    }
    let mut on = Pads::open(&mut card).unwrap();
    for (name, hz) in ["A1", "A2"].into_iter().zip(BLIPS) {
        let w = hz * std::f64::consts::TAU / 44_100.0;
        let x: Vec<i16> = (0..2000)
            .map(|i| match i {
                0..529 => ((f64::from(i) * w).sin() * 9000.0) as i16,
                _ => 0, // (so that it is silent again before its end)
            })
            .collect();
        on.import(pad(name), &Audio::from_samples(44_100, 1, &x))
            .unwrap();
    }
    drop(on);
    for (n, p) in (1..).zip(patterns) {
        put_records(&mut card, n, p);
    }
    power(update, card)
}

/// What each bar plays, the first one's first tick included: A1's hits, as their ticks (to the nearest two: 1.07 starts a
/// pattern's first half a tick late) and semitones, up to A2's.
fn bars(v: &[Frame]) -> Vec<Vec<(i64, i64)>> {
    let (mut all, mut bar, mut at) = (vec![], vec![], 0);
    while let Some(n) = v[at..].iter().position(|f| *f != [0, 0]) {
        let from = at + n;
        let quiet = v[from..]
            .windows(176)
            .position(|w| w.iter().all(|f| *f == [0, 0]));
        let Some(n) = quiet else { break };
        at = from + n;
        let x: Vec<f64> = v[from..at].iter().map(|f| f64::from(f[0])).collect();
        let rises: Vec<f64> = (1..x.len())
            .filter(|&i| x[i - 1] < 0.0 && x[i] >= 0.0)
            .map(|i| i as f64 - x[i] / (x[i] - x[i - 1]))
            .collect();
        let turns = rises.len() - 1;
        let hz = 44_100.0 * turns as f64 / (rises[turns] - rises[0]);
        if (hz / BLIPS[1] - 1.0).abs() < 0.03 {
            let tick =
                |f: usize| (144.0 - (from - f) as f64 * 48.0 / BEAT as f64).round() as i64 * 2;
            all.push(bar.drain(..).map(|(f, k)| (tick(f), k)).collect());
        } else {
            bar.push((from, (12.0 * (hz / BLIPS[0]).log2()).round() as i64));
        }
    }
    all
}

/// A bar of A1: on beat 1 a ratchet of four at +7 with these chances (that the step sounds, that its ratchet does), its
/// plain hit first; on beat 2 a hit at -12 that never sounds; on beat 3 one at +5. A2 on beat 4.
fn chances(sound: u8, ratchet: u8) -> Vec<[u8; 8]> {
    let with = |gap, k, odds, len| {
        let mut r = hit(gap, 1, Some(k), len);
        r[5] = odds;
        r
    };
    let mut p = vec![
        with(0, 7, 103, 24),
        [0, 47, 0x40, 116, 1 + sound, ratchet, 0, 24],
    ];
    p.extend([6, 6, 6, 78].map(|gap| with(gap, 7, 101, 6)));
    p.extend([with(96, -12, 0, 24), hit(96, 1, Some(5), 24)]);
    p.push(hit(96, 2, None, 24));
    p.extend(end(1));
    p
}
const RATCHET: [(i64, i64); 4] = [(0, 7), (6, 7), (12, 7), (18, 7)];
/// All of it, as when nothing is drawn.
fn every_hit() -> Vec<(i64, i64)> {
    [&RATCHET[..], &[(96, -12), (192, 5)]].concat()
}

#[track_caller]
fn each_bar(what: &str, v: &[Frame], at_least: usize, want: &[(i64, i64)]) {
    let heard = bars(v);
    assert!(heard.len() >= at_least, "{what}: {heard:?}");
    for (i, bar) in heard.iter().enumerate() {
        assert_eq!(bar, want, "{what}, bar {}", i + 1);
    }
}

/// Pattern `n`'s notes on the card but for A2's, without the time to the next and the bit of a hit just recorded.
fn notes(m: &mut Machine, n: u8) -> Vec<[u8; 7]> {
    let file = contents(m)
        .read_file(&format!("/ROLAND/SP-404SX/PTN/PTN{n:05}.BIN"))
        .unwrap();
    file.chunks(8)
        .take_while(|r| r[1] != 0x8C)
        .filter(|r| r[1] < 0x80 && r[1] != 48)
        .map(|r| [r[1], r[2] & 0x3F, r[3], r[4], r[5], r[6], r[7]])
        .collect()
}

/// 1.07 records a hit of A2 over pattern `n`, from the Play page and back.
#[track_caller]
fn record_over(m: &mut Machine, n: u8) {
    let markers = |m: &mut Machine| {
        let path = format!("/ROLAND/SP-404SX/PTN/PTN{n:05}.BIN");
        let file = contents(m).read_file(&path).unwrap();
        file.chunks(8).filter(|r| r[1] == 48).count()
    };
    let was = markers(m);
    press(m, &["PATTERN SELECT", "REC", &n.to_string(), "REC"]);
    wait(m, ms(5000)).unwrap();
    press(m, &["2"]);
    wait(m, ms(2500)).unwrap();
    press(m, &["CANCEL"]);
    wait(m, ms(3000)).unwrap();
    press(m, &["PATTERN SELECT"]);
    wait(m, ms(500)).unwrap();
    assert_eq!(markers(m), was + 1, "not recorded");
}

#[test]
fn a_pitched_ratchet_and_its_probabilities() {
    let Some(build) = build() else { return };
    let patterns = [chances(100, 0), chances(0, 50), chances(100, 50)];
    let mut m = blips(build, &patterns);
    // Before the features menu has opened: every hit, at its pitch.
    each_bar("from power-on", &played(&mut m, 1, 4.2), 2, &every_hit());
    step_entry(&mut m);
    leave(&mut m);
    let plain = [(0, 7), (192, 5)];
    each_bar("the plain hit", &played(&mut m, 1, 4.2), 2, &plain);
    each_bar("silent", &played(&mut m, 2, 4.2), 2, &[(192, 5)]);
    let some = bars(&played(&mut m, 3, 9.8));
    let full = [&RATCHET[..], &[(192, 5)]].concat();
    let count = |of: &[(i64, i64)]| some.iter().filter(|b| *b == of).count();
    println!(
        "{} bars: {} full, {} plain",
        some.len(),
        count(&full),
        count(&plain)
    );
    assert!(
        some.len() >= 4 && count(&full) > 0 && count(&plain) > 0,
        "{some:?}"
    );
    assert_eq!(count(&full) + count(&plain), some.len(), "{some:?}");
}

#[test]
fn a_pitched_pattern_in_the_editor() {
    let Some(build) = build() else { return };
    let before = chances(100, 0);
    let mut m = blips(build, std::slice::from_ref(&before));
    step_entry(&mut m);
    press(&mut m, &["1"]);
    wait(&mut m, ms(1000)).unwrap();
    let edited = |m: &mut Machine| {
        m.bus.wsp.take_output();
        press(m, &["REC"]);
        wait(m, ms(4200)).unwrap();
        let v = m.bus.wsp.take_output();
        press(m, &["REC"]);
        wait(m, ms(500)).unwrap();
        v
    };
    each_bar("in the editor", &edited(&mut m), 2, &[(0, 7), (192, 5)]);
    // Step 5's probability up to 100, and two hits instead of one.
    m.bus.button(b("5"), true);
    wait(&mut m, ms(150)).unwrap();
    for (knob, to) in [(0, 1023), (1, 60)] {
        m.bus.knob(knob, 500);
        wait(&mut m, ms(200)).unwrap();
        m.bus.knob(knob, to);
        wait(&mut m, ms(300)).unwrap();
    }
    m.bus.button(b("5"), false);
    wait(&mut m, ms(150)).unwrap();
    let want = [(0, 7), (96, -12), (108, -12), (192, 5)];
    each_bar("edited", &edited(&mut m), 2, &want);
    leave(&mut m);
    each_bar("saved", &played(&mut m, 1, 4.2), 2, &want);
    // On the card: the rest as it was, to the byte.
    let was: Vec<_> = before
        .iter()
        .filter(|r| r[1] == 47)
        .map(|r| [r[1], r[2] & 0x3F, r[3], r[4], r[5], r[6], r[7]])
        .collect();
    let is = notes(&mut m, 1);
    assert_eq!(is.len(), was.len() + 1, "{is:?}");
    assert_eq!(is[..6], was[..6]);
    assert_eq!(is[8], was[7]);
    for r in &is[6..8] {
        assert_eq!(*r, [47, 0, byte(-12), 127, 100, 0, 6]);
    }
}

/// Recorded over by 1.07, with the features menu opened before: every record of the step is in the new file, the chances
/// of its ratchet too, and it plays as before.
#[test]
fn recording_over_keeps_the_pitches_and_their_chances() {
    let Some(build) = build() else { return };
    let mut m = blips(build, &[chances(100, 0), chances(0, 50)]);
    step_entry(&mut m);
    leave(&mut m);
    for n in [1, 2] {
        let was = notes(&mut m, n);
        record_over(&mut m, n);
        let is = notes(&mut m, n);
        assert_eq!(is, was, "pattern {n}");
        // (The hit of A2 just recorded cuts a bar in two: only what is played is compared, not when.)
        let heard: Vec<i64> = bars(&played(&mut m, n, 6.2))
            .concat()
            .iter()
            .map(|(_, k)| *k)
            .collect();
        let count = |k: i64| heard.iter().filter(|x| **x == k).count();
        assert!(count(5) >= 2, "{heard:?}");
        let sevens = if n == 1 { count(5) } else { 0 };
        assert!(count(7).abs_diff(sevens) <= 1, "{heard:?}");
        assert_eq!(count(5) + count(7), heard.len(), "{heard:?}");
    }
}

/// Stock 1.07 plays the same file on time, from its first tick on, each hit at the pad's own pitch; and may record over it.
#[test]
fn a_pitched_pattern_on_the_stock_sampler() {
    let path = common::root().join("official/sp404sx_sys_v107/sp404sx_up.bin");
    let Ok(update) = std::fs::read(path) else {
        return;
    };
    let stock = Build {
        update,
        files: vec![],
    };
    let mut m = blips(&stock, &[chances(100, 0)]);
    let want: Vec<_> = every_hit().iter().map(|(t, _)| (*t, 0)).collect();
    each_bar("stock", &played(&mut m, 1, 4.2), 2, &want);
    let was = notes(&mut m, 1);
    record_over(&mut m, 1);
    // Of two hits of a pad on one tick it keeps the first: the chances go, and the ratchet's first hit. What is left always
    // plays, on 404Next too (`test_pitch_damaged` in test_steps.c).
    let left: Vec<_> = [&was[..1], &was[3..]].concat();
    assert_eq!(notes(&mut m, 1), left);
}

/// Pattern A1 open in step entry, on the first page, with these pads.
fn editing(build: &Build, sounds: &[Sound]) -> Machine {
    let mut m = power(build, card(build, sounds, &[]));
    step_entry(&mut m);
    press(&mut m, &["1"]);
    wait(&mut m, ms(1000)).unwrap();
    m
}

/// A pad pressed and held.
fn hold(m: &mut Machine, on: &str) {
    m.bus.button(b(on), true);
    wait(m, ms(250)).unwrap();
}
fn release(m: &mut Machine, on: &str) {
    m.bus.button(b(on), false);
    wait(m, ms(250)).unwrap();
}

/// CTRL 3 turned until the display shows `k` semitones: 1.07 smooths its knobs, so that one turned at once can stop a place or
/// two beside.
#[track_caller]
fn turn(m: &mut Machine, k: i32) {
    // (`se_turned` in steps.h)
    let mut at = match k {
        ..0 => (k * 2 + 49) * 61 * 8 / 48,
        0 => 512,
        _ => 67 * 8 + (k * 2 - 1) * 61 * 8 / 48,
    };
    for _ in 0..12 {
        m.bus.knob(2, at.clamp(0, 1023) as u16);
        wait(m, ms(350)).unwrap();
        let d = four0four_next_machine::operate::display(m).to_string();
        match d.replace(' ', "").parse::<i32>() {
            Ok(shown) if shown == k => return,
            Ok(shown) => at += 6 * (k - shown).signum(),
            Err(_) => panic!("{d:?}"),
        }
    }
    panic!("not {k:+}");
}

#[track_caller]
fn reads(m: &mut Machine, text: &str) {
    let d = four0four_next_machine::operate::display(m).to_string();
    assert!(d.eq_ignore_ascii_case(text), "{d:?}, not {text:?}");
}

/// The steps lit, of the page's eight; and the lights of the two views.
fn lights(m: &mut Machine) -> (Vec<u8>, bool, bool) {
    wait(m, ms(300)).unwrap();
    let on = |m: &mut Machine, n: &str| four0four_next_machine::operate::lit(m, b(n));
    let steps = (1..=8).filter(|k| on(m, &k.to_string())).collect();
    (steps, on(m, "TIME/BPM"), on(m, "START/END/LEVEL"))
}

/// The pitches of pattern A1's hits of pad A1, by tick.
fn pitches(m: &mut Machine) -> Vec<(u32, i8)> {
    let file = contents(m)
        .read_file("/ROLAND/SP-404SX/PTN/PTN00001.BIN")
        .unwrap();
    let hits = Pattern::decode(&file).unwrap().hits;
    let of = hits.iter().filter(|h| h.pad == pad("A1"));
    of.map(|h| (h.tick, h.pitch)).collect()
}

#[test]
fn the_pitch_view() {
    let Some(build) = build() else { return };
    let mut m = editing(build, &[tone("A1", 2.0, 2)]);
    assert_eq!(lights(&mut m), (vec![], false, false));
    press(&mut m, &["TIME/BPM"]);
    assert_eq!(lights(&mut m), (vec![], true, false));

    // A new step, at the pad's own pitch; then each one turned to.
    hold(&mut m, "1");
    reads(&mut m, "  0");
    for (k, shows) in [
        (24, " 24"),
        (7, "  7"),
        (0, "  0"),
        (-5, " -5"),
        (-12, "-12"),
        (-24, "-24"),
        (5, "  5"),
    ] {
        turn(&mut m, k);
        reads(&mut m, shows);
    }
    // The other knobs as ever, and back to the pitch.
    m.bus.knob(0, 900);
    wait(&mut m, ms(200)).unwrap();
    m.bus.knob(0, 1023);
    wait(&mut m, ms(300)).unwrap();
    reads(&mut m, "100");
    wait(&mut m, ms(1200)).unwrap();
    reads(&mut m, "  5");
    release(&mut m, "1");
    reads(&mut m, " 1.1");

    // The next new step has the last pitch. Held for a while, one is looked at, and stays; tapped, it goes.
    press(&mut m, &["3", "5", "7"]);
    assert_eq!(lights(&mut m).0, [1, 3, 5, 7]);
    hold(&mut m, "3");
    turn(&mut m, -7);
    release(&mut m, "3");
    hold(&mut m, "1");
    reads(&mut m, "  5");
    wait(&mut m, ms(500)).unwrap();
    release(&mut m, "1");
    press(&mut m, &["7"]);
    assert_eq!(lights(&mut m).0, [1, 3, 5]);
    // The pitch looked at is the last one too.
    press(&mut m, &["8"]);

    // A tie, and the volume view: never both.
    hold(&mut m, "5");
    press(&mut m, &["6"]);
    release(&mut m, "5");
    press(&mut m, &["START/END/LEVEL"]);
    let (_, pitch, volume) = lights(&mut m);
    assert_eq!((pitch, volume), (false, true));
    press(&mut m, &["TIME/BPM"]);
    assert_eq!(lights(&mut m), (vec![1, 3, 5, 8], true, false));
    // In the normal view a new step is at the pad's own pitch, and one held for long goes.
    press(&mut m, &["TIME/BPM", "2", "4"]);
    hold(&mut m, "4");
    reads(&mut m, " 1.1");
    wait(&mut m, ms(700)).unwrap();
    release(&mut m, "4");
    assert_eq!(lights(&mut m), (vec![1, 2, 3, 5, 8], false, false));

    leave(&mut m);
    let want = [(0, 5), (24, 0), (48, -7), (96, 5), (168, 5)];
    assert_eq!(pitches(&mut m), want);
}

/// The whole travel of CTRL 3, as 1.07 reads it.
#[test]
fn the_knob_reaches_every_pitch() {
    let Some(build) = build() else { return };
    let mut m = editing(build, &[tone("A1", 0.1, 1)]);
    press(&mut m, &["TIME/BPM"]);
    hold(&mut m, "1");
    let mut seen = Vec::new();
    for at in 0..128 {
        m.bus.knob(2, at * 8 + 4);
        wait(&mut m, ms(160)).unwrap();
        seen.push(four0four_next_machine::operate::display(&mut m).to_string());
    }
    for k in -24..=24 {
        assert!(seen.contains(&format!("{k:3}")), "{k:+}: {seen:?}");
    }
}

#[test]
fn each_new_pitch_is_heard_while_stopped() {
    let Some(build) = build() else { return };
    let looped = Sound {
        looped: true,
        gate: false,
        ..tone("A2", 0.5, 2)
    };
    let mut m = editing(build, &[tone("A1", 6.0, 2), looped]);
    press(&mut m, &["TIME/BPM"]);
    let heard = |m: &mut Machine, t: u64| {
        m.bus.wsp.take_output();
        wait(m, ms(t)).unwrap();
        m.bus.wsp.take_output()
    };
    for on in ["A1", "A2"] {
        if on == "A2" {
            // (1.07 plays the pad chosen: a loop, until it is chosen again.)
            holding(&mut m, "SUB PAD", &["2", "2"]);
            wait(&mut m, ms(500)).unwrap();
            heard(&mut m, 100);
        }
        m.bus.button(b("3"), true);
        let quiet = heard(&mut m, 400);
        assert!(
            quiet.iter().all(|f| *f == [0, 0]),
            "{on}: entered, not turned"
        );
        for k in [12, 7, -12, 0, 3] {
            turn(&mut m, k);
            let v = heard(&mut m, 300);
            if on == "A1" {
                at_pitch(&format!("{on}, {k:+}"), &v, 2, f64::from(k));
            } else {
                let up = peak(&v, HZ[0], f64::from(k), 1);
                assert!(
                    (up - f64::from(k)).abs() < 0.16,
                    "{on}: {up:+.2}, not {k:+}"
                );
            }
        }
        // Let go: silent.
        release(&mut m, "3");
        let v = heard(&mut m, 300);
        assert!(v.iter().all(|f| *f == [0, 0]), "{on}: still sounds");
    }
    // While the pattern plays, only the pattern is heard: the step, from its next time round.
    press(&mut m, &["REC"]);
    wait(&mut m, ms(300)).unwrap();
    hold(&mut m, "3");
    turn(&mut m, -12);
    release(&mut m, "3");
    press(&mut m, &["REC"]);
    wait(&mut m, ms(500)).unwrap();
    leave(&mut m);
    assert_eq!(pitches(&mut m), [(48, 3)]);
}

/// Where the sounds of a recording start: after 10 ms of silence or more.
fn starts(v: &[Frame]) -> Vec<usize> {
    let mut quiet = 441;
    let mut at = Vec::new();
    for (i, f) in v.iter().enumerate() {
        if *f == [0, 0] {
            quiet += 1;
        } else {
            if quiet >= 441 {
                at.push(i);
            }
            quiet = 0;
        }
    }
    at
}

/// A long sample played high is on time with a card as slow as an SP-404A's, and sounds as with one that answers at once.
#[test]
fn a_high_note_of_a_long_sample_is_on_time() {
    let Some(build) = build() else { return };
    const UP: [i32; 5] = [7, 12, 19, 24, 24];
    let long = |channels| tone("A1", 4.0, channels);
    let cases = [
        ("mono", long(1)),
        ("stereo", long(2)),
        ("mono, panned", Sound { pan: 30, ..long(1) }),
        (
            "stereo, faster",
            Sound {
                speed: 40,
                ..long(2)
            },
        ),
        (
            "mono, reverse",
            Sound {
                reverse: true,
                ..long(1)
            },
        ),
        (
            "stereo, reverse",
            Sound {
                reverse: true,
                ..long(2)
            },
        ),
    ];
    std::thread::scope(|t| {
        for (what, sound) in &cases {
            t.spawn(move || {
                let mut c = card(build, std::slice::from_ref(sound), &[]);
                let mut p = melody(1, &UP);
                p.extend(end(2));
                put_records(&mut c, 1, &p);
                let m = power(build, c);
                let reversed = what.ends_with("reverse");
                let at_once = heard(&mut m.clone(), 6);
                let play = |delay: u64, five: bool| {
                    let mut m = m.clone();
                    m.bus.sdhi.latency = ms(delay);
                    if five {
                        // As while it samples: 1.07 asks this of its sampler at each start (0x0C0901FC).
                        m.bus.write(0x0CC1_CB90, 4, 1);
                    }
                    let v = heard(&mut m, 6);
                    let rings = (0..12).map(|v| m.bus.peek(0x0CCB_7CD4 + v * 82_376 + 82_116, 4));
                    assert_eq!(rings.flatten().any(|n| n == 5), five, "{what}");
                    v
                };
                for (delay, five) in [(4, false), (8, false), (4, true)] {
                    let v = play(delay, five);
                    let mut at = starts(&v);
                    at.truncate(1 + UP.len()); // (then the pattern again)
                    let was = starts(&at_once);
                    let late: Vec<_> = at
                        .iter()
                        .enumerate()
                        .map(|(i, a)| (*a as f64 - (i * BEAT) as f64) / 44.1)
                        .collect();
                    // (In reverse the first block needs the card too.)
                    let most = if reversed { 5.0 * delay as f64 } else { 6.0 };
                    println!("{what}, {delay} ms, five blocks {five}: {late:.1?} ms late");
                    assert_eq!(at.len(), 1 + UP.len(), "{what}");
                    assert!(late.iter().all(|l| l.abs() < most), "{what}: {late:.1?}");
                    for (i, (a, b)) in at.iter().zip(&was).enumerate() {
                        let n = BEAT * 3 / 4;
                        let same = alike(&v[*a..], &at_once[*b..], n);
                        assert_eq!(same, n, "{what}, note {i}, {delay} ms");
                    }
                }
            });
        }
    });
}

/// Struck again and again, some before their first block has ended (93 ms), alone or with another pad: the last note is
/// whole. (What the card can't feed breaks up, as it did when each note waited for its second block: two pads every 62 ms
/// from 4 ms on.)
#[test]
fn a_high_note_struck_again_and_again() {
    let Some(build) = build() else { return };
    let sounds = [tone("A1", 4.0, 2), tone("A2", 4.0, 1)];
    let mut c = card(build, &sounds, &[]);
    let cases = [(1, 12), (2, 12), (1, 24), (2, 24)];
    for (n, (pads, gap)) in (1..).zip(cases) {
        let mut p = Vec::new();
        for _ in 0..192 / gap {
            if pads == 2 {
                p.push(hit(0, 2, Some(24), gap.into()));
            }
            p.push(hit(gap, 1, Some(24), gap.into()));
        }
        p.push(hit(96, 1, Some(24), 90));
        p.extend(end(1));
        put_records(&mut c, n, &p);
    }
    let m = power(build, c);
    let whole = |m: &Machine, n: u8, delay: u64| {
        let mut m = m.clone();
        m.bus.sdhi.latency = ms(1) * delay / 1000;
        let out = played(&mut m, n, 2.0);
        let last = first(&out, 0) + 2 * BEAT;
        // (Where in the note before it starts, nothing says: from 35 ms in, to its end.)
        let v = out[last + 1544..last + 19_000].to_vec();
        std::panic::catch_unwind(|| at_pitch("", &v, 2, 24.0)).is_ok()
    };
    std::thread::scope(|t| {
        for (n, (pads, gap)) in (1..).zip(cases) {
            let m = m.clone();
            t.spawn(move || {
                let all = [0, 1500, 4000, 8000].map(|d| whole(&m, n, d));
                println!("{pads} pad(s), every {gap} ticks, 0, 1.5, 4 and 8 ms: {all:?}");
            });
        }
    });
}

/// The sounds of a recording: what is between silences of 20 ms or more.
fn apart(v: &[Frame]) -> Vec<Vec<Frame>> {
    let mut all = vec![vec![]];
    let mut quiet = 0;
    for f in v {
        quiet = if *f == [0, 0] { quiet + 1 } else { 0 };
        let one: &mut Vec<Frame> = all.last_mut().unwrap();
        if !one.is_empty() || quiet == 0 {
            one.push(*f);
        }
        if quiet == 882 && !one.is_empty() {
            one.truncate(one.len() - 882);
            all.push(vec![]);
        }
    }
    all.retain(|s| !s.is_empty());
    all
}

/// Patterns without pitches play as before the change, to the sample: `BASE_BUILD` is the folder of the build before.
#[test]
#[ignore = "by hand: BASE_BUILD=<folder> cargo test --test step_pitch -- --ignored without"]
fn a_pattern_without_pitches_plays_as_before() {
    let Some(build) = build() else { return };
    let base = Build::from_dir(std::env::var("BASE_BUILD").unwrap().as_ref());
    let s = |on, seed: u32, channels| {
        let audio = sound(seed, 200.0 * f64::from(seed), 0.3, channels, 9000.0);
        Sound::new(on, audio)
    };
    let long = |on, seed| Sound {
        gate: true,
        ..Sound::new(on, sound(seed, 300.0, 4.0, 2, 9000.0))
    };
    let sounds = [
        s("A1", 1, 1),
        s("A2", 2, 2),
        Sound {
            reverse: true,
            ..s("A3", 3, 2)
        },
        Sound {
            looped: true,
            gate: true,
            ..s("A4", 4, 1)
        },
        long("A5", 5),
        Sound {
            reverse: true,
            ..long("A6", 6)
        },
        Sound {
            modify: Some(1400),
            ..s("A7", 7, 1)
        },
        Sound {
            speed: 24,
            ..long("A8", 8)
        },
        Sound {
            speed: -10,
            ..s("A9", 9, 1)
        },
        Sound {
            pan: -40,
            ..s("A10", 10, 1)
        },
        Sound {
            level: 60,
            ..s("A11", 11, 2)
        },
        s("A12", 12, 2),
    ];
    // Byte 3 as 1.07 writes it, then as step entry's probabilities and a few values that mean nothing.
    let others = [1, 50, 101, 102, 103, 129, 180, 229, 254, 255, 116, 0];
    let mut p = Vec::new();
    for with in [[0; 12], others] {
        for (on, x) in (1..).zip(with) {
            let mut r = hit(96, on, None, 72);
            r[3] = x;
            p.push(r);
        }
    }
    p.extend(end(6));
    // The bank off; then on, MON and POL: its source's note, and chromatic ones.
    let mut q = melody(1, &[]);
    q.extend([55, 60, 67, 84].map(|n| [96, n, 0x42, 0, 90, 64, 0, 72]));
    q.extend(end(2));
    std::thread::scope(|t| {
        for (mode, records, n) in [(None, &p, 24), (Some(false), &q, 5), (Some(true), &q, 5)] {
            let (base, sounds) = (&base, &sounds);
            t.spawn(move || {
                let play = |build: &Build| {
                    let mut c = card(build, sounds, &[]);
                    if let Some(poly) = mode {
                        chromatic(&mut c, poly);
                    }
                    put_records(&mut c, 1, records);
                    let mut m = power(build, c);
                    wait(&mut m, ms(2000)).unwrap();
                    press(&mut m, &["PATTERN SELECT"]);
                    wait(&mut m, ms(500)).unwrap();
                    m.bus.wsp.take_output();
                    press(&mut m, &["1"]);
                    let mut v = Vec::new();
                    for _ in 0..n {
                        wait(&mut m, ms(500)).unwrap();
                        v.extend(m.bus.wsp.take_output());
                    }
                    apart(&v)
                };
                let (was, is) = (play(base), play(build));
                println!(
                    "{mode:?}: {} sounds, of {:?} frames",
                    is.len(),
                    is.iter().map(Vec::len).collect::<Vec<_>>()
                );
                assert!(is.len() >= n - 1);
                // (The last one is cut where the recording ends.)
                for (i, (a, b)) in was.iter().zip(&is).take(n - 1).enumerate() {
                    if mode.is_none() && i % 12 == 7 {
                        // A8, long and faster: the build before 2026-12-29's change starts it a few ms late, and lets it go at
                        // the same moment. The same until then; then the old one, first to fade, is never the louder.
                        let (same, more) = (alike(a, b, a.len()), b.len() - a.len());
                        println!(
                            "A8: {more} frames longer, the same for {same} of {}",
                            a.len()
                        );
                        assert!(more < 441 && same + 882 > a.len());
                        let fades =
                            |(x, y): (&Frame, &Frame)| (0..2).all(|s| x[s].abs() <= y[s].abs());
                        assert!(a[same..].iter().zip(&b[same..]).all(fades));
                        continue;
                    }
                    assert_eq!(
                        alike(a, b, a.len().max(b.len())),
                        a.len(),
                        "{mode:?}, sound {i}"
                    );
                    assert_eq!(a.len(), b.len(), "{mode:?}, sound {i}");
                }
            });
        }
    });
}

/// How many long samples the card feeds at once, `k` semitones up, for two seconds: the most of which each is still heard
/// whole in the last half second, by a tone of its own.
#[test]
#[ignore = "a measure of minutes, by hand: cargo test --test step_pitch -- --ignored --nocapture how_many"]
fn how_many_long_pads_play_high_at_once() {
    let Some(build) = build() else { return };
    const DELAYS: [u64; 4] = [0, 1500, 4000, 8000];
    let own = |i: usize| 300.0 + 40.0 * i as f64;
    for (channels, counts) in [
        (2u16, vec![1, 2, 3, 4, 5, 6]),
        (1, vec![2, 4, 6, 8, 10, 12]),
    ] {
        let names: Vec<String> = (1..=12).map(|i| format!("A{i}")).collect();
        let most_of = 12 / usize::from(channels);
        let sounds: Vec<Sound> = (0..most_of)
            .map(|i| {
                let x: Vec<i16> = (0..441_000)
                    .flat_map(|f| {
                        let v = (f64::from(f) * own(i) * std::f64::consts::TAU / 44_100.0).sin();
                        std::iter::repeat_n((v * 2000.0) as i16, channels.into())
                    })
                    .collect();
                let audio = Audio::from_samples(44_100, channels, &x);
                Sound {
                    gate: true,
                    ..Sound::new(&names[i], audio)
                }
            })
            .collect();
        for k in [0, 12, 24] {
            let mut c = card(build, &sounds, &[]);
            for n in 1..=most_of as u8 {
                let mut p: Vec<_> = (1..=n).map(|on| hit(0, on, Some(k), 384)).collect();
                p.extend([255, 255, 255, 3].map(|gap| [gap, 0x80, 0, 0, 0, 0, 0, 0]));
                p.extend(end(2));
                put_records(&mut c, n, &p);
            }
            let mut m = power(build, c);
            press(&mut m, &["PATTERN SELECT"]);
            wait(&mut m, ms(500)).unwrap();
            // The weakest of the pads' tones, against its strength in full.
            let weakest = |m: &Machine, n: usize, delay: u64| {
                let mut m = m.clone();
                m.bus.sdhi.latency = ms(1) * delay / 1000;
                press(&mut m, &[&n.to_string()]);
                wait(&mut m, ms(1300)).unwrap();
                m.bus.wsp.take_output();
                wait(&mut m, ms(500)).unwrap();
                let v = m.bus.wsp.take_output();
                let up = 2f64.powf(f64::from(k) / 12.0);
                (0..n)
                    .map(|i| strength(&v, own(i) * up) / (2000.0 * 127.0 / 1024.0 * 8.0 / 2.0))
                    .fold(9.0, f64::min)
            };
            std::thread::scope(|t| {
                let each: Vec<_> = DELAYS
                    .into_iter()
                    .map(|d| {
                        let (m, counts) = (m.clone(), &counts);
                        t.spawn(move || {
                            let all = counts.iter().map(|&n| (n, weakest(&m, n, d)));
                            (d, all.collect::<Vec<_>>())
                        })
                    })
                    .collect();
                for one in each {
                    let (d, all) = one.join().unwrap();
                    let all: Vec<_> = all
                        .iter()
                        .map(|(n, s)| format!("{n}: {:.0} %", s * 100.0))
                        .collect();
                    println!(
                        "{channels} channel(s), {k:+}, a delay of {d} us: {}",
                        all.join(", ")
                    );
                }
            });
        }
    }
}
