//! Audio through the WSP stand-in on Roland's 1.07 file (E9): a pad plays its sample, twelve
//! mono or six stereo pads play at once without dropouts, and sampling from the line input
//! records what came in. Skipped when `official/` does not hold the stock file.

use std::f64::consts::{PI, TAU};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use sp404_machine::Machine;
use sp404_machine::card::{Card, DEFAULT_SIZE};
use sp404_machine::clock::ms;
use sp404_machine::operate::{format_card, power_on, stock_import, tap, wait};
use sp404_machine::panel::{Button, button};
use sp404_machine::wav;

const RATE: f64 = 44_100.0;
/// Peak of each test tone: twelve at once must not clip the mix.
const AMPLITUDE: f64 = 2000.0;
/// Frames in each test tone: half a second.
const TONE: usize = 22_050;
/// The pads 1.07 fades in and out over, at most, at either end of a sample.
const FADE: usize = 128;

fn stock() -> Option<Vec<u8>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../official/sp404sx_sys_v107/sp404sx_up.bin");
    let file = std::fs::read(&path);
    if file.is_err() {
        eprintln!("skipped: {} not found (see README)", path.display());
    }
    file.ok()
}

fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

const PADS: [&str; 12] = [
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12",
];

/// The frequency of tone `i`: 220 Hz, then 55 Hz apart.
fn hz(i: usize) -> f64 {
    220.0 + 55.0 * i as f64
}

/// Tone `i` as frames: the right side at half the left in stereo.
fn tone(i: usize, stereo: bool) -> Vec<[i16; 2]> {
    (0..TONE)
        .map(|n| {
            let v = (n as f64 * hz(i) * TAU / RATE).sin() * AMPLITUDE;
            if stereo {
                [v as i16, (v / 2.0) as i16]
            } else {
                [v as i16; 2]
            }
        })
        .collect()
}

fn tone_file(i: usize, stereo: bool) -> Vec<u8> {
    let t = tone(i, stereo);
    if stereo {
        wav::write_frames(44_100, &t)
    } else {
        let mono: Vec<i16> = t.iter().map(|f| f[0]).collect();
        wav::write(44_100, 1, &mono)
    }
}

/// 1.07 on the Play page with tones on pads A1–A12 (mono, tone i on pad i + 1) and B1–B6
/// (stereo), imported with the stock import, which puts every file in the folder on successive
/// pads. Made once.
fn with_tones(stock: &[u8]) -> Machine {
    static M: OnceLock<Mutex<Machine>> = OnceLock::new();
    M.get_or_init(|| {
        let mut card = format_card(stock, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
        for i in 0..12 {
            card.write_file(&format!("/ROLAND/IMPORT/M{i:02}.WAV"), &tone_file(i, false))
                .unwrap();
        }
        let mut m = power_on(stock, Some(card), &[]).unwrap();
        wait(&mut m, ms(3200)).unwrap();
        stock_import(&mut m, b("1")).unwrap();
        let card = m.bus.sdhi.card.as_mut().unwrap();
        for i in 0..6 {
            card.contents
                .write_file(&format!("/ROLAND/IMPORT/S{i:02}.WAV"), &tone_file(i, true))
                .unwrap();
        }
        tap(&mut m, b("BANK B/G")).unwrap();
        stock_import(&mut m, b("1")).unwrap();
        tap(&mut m, b("BANK A/F")).unwrap();
        let card = m.bus.sdhi.card.as_mut().unwrap();
        let files = card.contents.list("/ROLAND/SP-404SX/SMPL").unwrap();
        for name in (1..=12)
            .map(|i| format!("A{i:07}.WAV"))
            .chain((1..=6).map(|i| format!("B{i:07}.WAV")))
        {
            assert!(files.iter().any(|f| f.0 == name), "no {name}: {files:?}");
        }
        wait(&mut m, ms(500)).unwrap();
        m.bus.wsp.take_output();
        Mutex::new(m)
    })
    .lock()
    .unwrap()
    .clone()
}

/// Runs for `t` and returns what the WSP played meanwhile.
fn play(m: &mut Machine, t: u64) -> Vec<[i16; 2]> {
    wait(m, t).unwrap();
    m.bus.wsp.take_output()
}

/// Presses `pads` together, holds them for `hold` and returns `t` of output from the press.
fn press(m: &mut Machine, pads: &[&str], hold: u64, t: u64) -> Vec<[i16; 2]> {
    m.bus.wsp.take_output();
    for p in pads {
        m.bus.button(b(p), true);
    }
    let mut out = play(m, hold);
    for p in pads {
        m.bus.button(b(p), false);
    }
    out.extend(play(m, t - hold));
    assert_eq!(m.bus.wsp.stats.underruns, 0, "dropouts");
    out
}

/// What 1.07 plays of sample value `s` from a pad at level 127, with no effects: the mixer
/// scales by 127/1024 and the WSP stand-in by 8.
fn at_level_127(s: i16) -> i16 {
    ((i32::from(s) * 127) >> 10) as i16 * 8
}

/// The first frame of `out` that is not silent.
fn onset(out: &[[i16; 2]]) -> usize {
    out.iter().position(|f| *f != [0, 0]).expect("only silence")
}

/// The amplitude of the `hz` component of `x` (Hann window).
fn level(x: &[f64], hz: f64) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (2.0 * PI * i as f64 / n).cos();
        let a = TAU * hz * i as f64 / RATE;
        re += v * w * a.cos();
        im += v * w * a.sin();
    }
    4.0 * (re * re + im * im).sqrt() / n
}

/// The levels of tones 0..count in one side of `out`, measured from 0.1 s after the onset.
fn levels(out: &[[i16; 2]], side: usize, count: usize) -> Vec<f64> {
    let from = onset(out) + 4410;
    let x: Vec<f64> = out[from..from + 8192]
        .iter()
        .map(|f| f64::from(f[side]))
        .collect();
    (0..count).map(|i| level(&x, hz(i))).collect()
}

#[test]
fn a_pad_at_level_127_plays_its_sample_exactly() {
    let Some(stock) = stock() else { return };
    let mut m = with_tones(&stock);
    let out = press(&mut m, &["3"], ms(100), ms(800));
    // Past the fades, every frame is the sample at level 127, on both sides; then silence.
    let want: Vec<[i16; 2]> = tone(2, false)[FADE..TONE - FADE]
        .iter()
        .map(|f| [at_level_127(f[0]); 2])
        .collect();
    let at = find(&out, &want).expect("the output differs from the sample");
    assert!(at >= onset(&out));
    assert!(out[at - FADE + TONE..].iter().all(|f| *f == [0, 0]));
}

#[test]
fn twelve_mono_pads_play_together() {
    let Some(stock) = stock() else { return };
    let mut m = with_tones(&stock);
    let out = press(&mut m, &PADS, ms(100), ms(600));
    let peak = AMPLITUDE * 127.0 / 1024.0 * 8.0;
    for side in 0..2 {
        let l = levels(&out, side, 12);
        assert!(l.iter().all(|v| (v / peak - 1.0).abs() < 0.05), "{l:?}");
    }
}

#[test]
fn six_stereo_pads_play_together() {
    let Some(stock) = stock() else { return };
    let mut m = with_tones(&stock);
    tap(&mut m, b("BANK B/G")).unwrap();
    wait(&mut m, ms(200)).unwrap();
    let out = press(&mut m, &PADS[..6], ms(100), ms(600));
    let peak = AMPLITUDE * 127.0 / 1024.0 * 8.0;
    let left = levels(&out, 0, 6);
    let right = levels(&out, 1, 6);
    assert!(
        left.iter().all(|v| (v / peak - 1.0).abs() < 0.05),
        "{left:?}"
    );
    assert!(
        right.iter().all(|v| (2.0 * v / peak - 1.0).abs() < 0.05),
        "{right:?}"
    );
}

/// A second of stereo noise, different on each side.
fn noise() -> Vec<[i16; 2]> {
    let mut x: u32 = 1;
    let mut next = move || {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((x >> 16) as i16) / 8
    };
    (0..44_100).map(|_| [next(), next()]).collect()
}

/// The sample frames of a 16-bit AIFF file.
fn aiff_frames(file: &[u8]) -> Vec<[i16; 2]> {
    assert_eq!((&file[0..4], &file[8..12]), (&b"FORM"[..], &b"AIFF"[..]));
    let mut i = 12;
    let mut channels = 0;
    while i + 8 <= file.len() {
        let len = u32::from_be_bytes(file[i + 4..i + 8].try_into().unwrap()) as usize;
        let body = &file[i + 8..i + 8 + len];
        match &file[i..i + 4] {
            b"COMM" => {
                channels = u16::from_be_bytes([body[0], body[1]]) as usize;
                assert_eq!(u16::from_be_bytes([body[6], body[7]]), 16);
            }
            b"SSND" => {
                let s: Vec<i16> = body[8..]
                    .chunks_exact(2)
                    .map(|c| i16::from_be_bytes([c[0], c[1]]))
                    .collect();
                return match channels {
                    1 => s.iter().map(|v| [*v; 2]).collect(),
                    2 => s.chunks_exact(2).map(|c| [c[0], c[1]]).collect(),
                    n => panic!("{n} channels"),
                };
            }
            _ => {}
        }
        i += 8 + len + (len & 1);
    }
    panic!("no SSND chunk")
}

/// Where `part` starts in `whole`.
fn find(whole: &[[i16; 2]], part: &[[i16; 2]]) -> Option<usize> {
    whole.windows(part.len()).position(|w| w == part)
}

#[test]
fn sampling_the_line_input_records_and_plays_it_back() {
    let Some(stock) = stock() else { return };
    let mut m = with_tones(&stock);
    let input = noise();
    // REC, then the bank and the pad to record on: the pad blinks, armed.
    tap(&mut m, b("REC")).unwrap();
    tap(&mut m, b("BANK C/H")).unwrap();
    tap(&mut m, b("1")).unwrap();
    wait(&mut m, ms(200)).unwrap();
    // REC starts recording; the input starts a little later and stops a little before REC.
    tap(&mut m, b("REC")).unwrap();
    let now = m.bus.now;
    m.bus.wsp.line_in_at(now + ms(100), input.iter().copied());
    wait(&mut m, ms(1300)).unwrap();
    tap(&mut m, b("REC")).unwrap();
    wait(&mut m, ms(2000)).unwrap();
    assert_eq!(m.bus.wsp.stats.line_in, input.len() as u64);

    // 1.07 writes WAV or AIFF, as the card's settings say.
    let card = &mut m.bus.sdhi.card.as_mut().unwrap().contents;
    let recorded = match card.read_file("/ROLAND/SP-404SX/SMPL/C0000001.WAV") {
        Ok(file) => wav::read(&file).unwrap().frames,
        Err(_) => aiff_frames(
            &card
                .read_file("/ROLAND/SP-404SX/SMPL/C0000001.AIF")
                .unwrap(),
        ),
    };
    assert!(
        find(&recorded, &input).is_some(),
        "the input is not in the recording"
    );

    // Pad C1 plays back the recording at level 127. 1.07 turns GATE and LOOP on for what it
    // records, so the pad plays while held.
    let out = press(&mut m, &["1"], ms(1700), ms(1800));
    let middle = &recorded[FADE..recorded.len() - FADE];
    let want: Vec<[i16; 2]> = middle
        .iter()
        .map(|f| [at_level_127(f[0]), at_level_127(f[1])])
        .collect();
    assert!(find(&out, &want).is_some(), "the playback differs");
}
