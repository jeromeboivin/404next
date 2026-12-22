//! The sidechain (`docs/plans/sidechain-milestone.md`) in the emulator, where a scripted session cannot reach:
//! the sidechain off leaves a pad bit for bit as it was, the key still turns the target down with an effect
//! on, and a pattern resampled records the targets turned down. The settings are put on the card as
//! `/404NEXT/SIDECHN.BIN`, read the first time the extension opens. Skipped when `official/` does not hold
//! the stock file, or when python3 or the SH cross compiler (`sh4-linux-gnu-gcc`, on PATH) is missing.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{format_card, power_on, tap, wait, watch};
use four0four_next_machine::panel::{Button, button};
use four0four_next_machine::wav;
use four0four_next_pads::{Audio, PadId, Pads};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The fork's update file and the extension, built once for all the tests.
fn build() -> Option<&'static (Vec<u8>, Vec<u8>)> {
    static BUILD: OnceLock<Option<(Vec<u8>, Vec<u8>)>> = OnceLock::new();
    BUILD
        .get_or_init(|| {
            let stock = root().join("official/sp404sx_sys_v107/sp404sx_up.bin");
            if !stock.exists() {
                eprintln!("skipped: {} not found (see README)", stock.display());
                return None;
            }
            let dir = std::env::temp_dir().join(format!("sp404-sidechain-test-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let out = dir.join("sp404sx_up.bin");
            let run = Command::new("python3")
                .arg("-I")
                .arg("src/tools/build.py")
                .arg(&stock)
                .arg("-o")
                .arg(&out)
                .current_dir(root().join("firmware"))
                .output();
            let files = match run {
                Ok(o) if o.status.success() && dir.join("BROWSER.BIN").exists() => (
                    std::fs::read(&out).unwrap(),
                    std::fs::read(dir.join("BROWSER.BIN")).unwrap(),
                ),
                Ok(o) => {
                    eprintln!(
                        "skipped: build.py failed or made no extension (is sh4-linux-gnu-gcc on PATH?): {}",
                        String::from_utf8_lossy(&o.stderr)
                    );
                    return None;
                }
                Err(e) => {
                    eprintln!("skipped: python3 not available ({e})");
                    return None;
                }
            };
            std::fs::remove_dir_all(&dir).ok();
            Some(files)
        })
        .as_ref()
}

fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

const RATE: f64 = 44_100.0;

/// The target: a 330 Hz tone, 4 s, 6 dB under full scale as a pad at level 127 plays it.
fn target() -> Audio {
    let s: Vec<i16> = (0..4 * 44_100)
        .map(|i| ((f64::from(i) * 330.0 * std::f64::consts::TAU / RATE).sin() * 16_000.0) as i16)
        .collect();
    Audio::from_samples(44_100, 1, &s)
}

/// The key: 0.3 s of white noise.
fn key() -> Audio {
    let mut x: u32 = 1;
    let s: Vec<i16> = (0..13_230)
        .map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((f64::from(x >> 8) / f64::from(1u32 << 24) * 2.0 - 1.0) * 16_000.0) as i16
        })
        .collect();
    Audio::from_samples(44_100, 1, &s)
}

// A pad's role (sidechain.c).
const KEY: u8 = 1;
const KEEP: u8 = 2;

/// The settings file: on or off, threshold 151, ratio 62, release 151, no makeup gain (as the scripted
/// session sets them with the knobs), A2 a key and the pads in `keep` left alone.
fn settings(on: bool, keep: &[usize]) -> Vec<u8> {
    let mut f = b"SCH1".to_vec();
    f.extend([u8::from(on), 151, 62, 151, 0, 0, 0, 0]);
    let mut roles = [0u8; 120];
    roles[1] = KEY;
    for &p in keep {
        roles[p] = KEEP;
    }
    f.extend(roles);
    f
}

/// The SP-404 running the build on the Play page, the target on A1 and the key on A2, the extension and
/// `settings` (if any) on the card. With `effects`, the emulated WSP runs the effects.
fn machine(settings: Option<&[u8]>, effects: bool) -> Option<Machine> {
    let (update, ext) = build()?;
    static CARD: OnceLock<Card> = OnceLock::new();
    let mut card = CARD
        .get_or_init(|| {
            let mut card =
                format_card(update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
            let mut pads = Pads::open(&mut card).unwrap();
            pads.import(PadId::new('A', 1).unwrap(), &target()).unwrap();
            pads.import(PadId::new('A', 2).unwrap(), &key()).unwrap();
            card
        })
        .clone();
    card.create_dir("/404NEXT").unwrap();
    card.write_file("/404NEXT/BROWSER.BIN", ext).unwrap();
    if let Some(s) = settings {
        card.write_file("/404NEXT/SIDECHN.BIN", s).unwrap();
    }
    let mut m = power_on(update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(effects);
    wait(&mut m, ms(3200)).unwrap();
    Some(m)
}

/// Opens the extension with FUNC + SUB PAD (it reads the settings) and closes it with CANCEL.
fn open_and_close(m: &mut Machine) {
    m.bus.button(b("FUNC"), true);
    wait(m, ms(100)).unwrap();
    tap(m, b("SUB PAD")).unwrap();
    m.bus.button(b("FUNC"), false);
    let seen = watch(m, ms(1000)).unwrap();
    assert!(
        seen.iter().any(|d| d.reads("EnP")),
        "the browser did not open: {seen:?}"
    );
    tap(m, b("CANCEL")).unwrap();
    wait(m, ms(500)).unwrap();
}

/// Presses `pads` together, holds them `held`, and returns the output from the press for `t`.
fn play(m: &mut Machine, pads: &[&str], held: u64, t: u64) -> Vec<[i16; 2]> {
    m.bus.wsp.take_output();
    for p in pads {
        m.bus.button(b(p), true);
    }
    wait(m, held).unwrap();
    for p in pads {
        m.bus.button(b(p), false);
    }
    wait(m, t - held).unwrap();
    m.bus.wsp.take_output()
}

/// The output from its first sound on.
fn from_sound(o: &[[i16; 2]]) -> &[[i16; 2]] {
    let i = o.iter().position(|f| *f != [0, 0]).expect("silence");
    &o[i..]
}

/// The amplitude of the 330 Hz tone in the left channel over `f` (a Goertzel filter).
fn tone(f: &[[i16; 2]]) -> f64 {
    let w = 330.0 * std::f64::consts::TAU / RATE;
    let (mut re, mut im) = (0.0, 0.0);
    for (n, x) in f.iter().enumerate() {
        let v = f64::from(x[0]);
        re += v * (w * n as f64).cos();
        im += v * (w * n as f64).sin();
    }
    2.0 * (re * re + im * im).sqrt() / f.len() as f64
}

/// The noise in the left channel over `f`: the RMS of the difference between frames, which the 330 Hz tone
/// barely has.
fn noise(f: &[[i16; 2]]) -> f64 {
    let d: f64 = f
        .windows(2)
        .map(|w| (f64::from(w[1][0]) - f64::from(w[0][0])).powi(2))
        .sum();
    (d / f.len() as f64).sqrt()
}

fn db(a: f64, b: f64) -> f64 {
    20.0 * (a / b).log10()
}

/// Frames for `t` seconds.
fn s(t: f64) -> usize {
    (t * RATE) as usize
}

/// The target alone and with the key a second in, in the output of `m`: the tone over 0.3 s before the
/// key, and over 0.35-0.5 s after it (the key's noise is over by then, the release not).
fn before_and_after(m: &mut Machine) -> (f64, f64) {
    m.bus.wsp.take_output();
    m.bus.button(b("1"), true);
    wait(m, ms(100)).unwrap();
    m.bus.button(b("1"), false);
    wait(m, ms(900)).unwrap();
    m.bus.button(b("2"), true);
    wait(m, ms(100)).unwrap();
    m.bus.button(b("2"), false);
    wait(m, ms(900)).unwrap();
    let o = m.bus.wsp.take_output();
    let o = from_sound(&o);
    let k = s(0.95)
        + o[s(0.95)..]
            .windows(64)
            .position(|w| noise(w) > 4000.0)
            .expect("the key not heard");
    (tone(&o[k - s(0.3)..k]), tone(&o[k + s(0.35)..k + s(0.5)]))
}

#[test]
fn sidechain_off_leaves_the_pads_bit_for_bit() {
    let Some(mut never) = machine(Some(&settings(false, &[])), false) else {
        return;
    };
    let mut never_2 = never.clone();
    let mut off = machine(Some(&settings(false, &[])), false).unwrap();
    open_and_close(&mut off);
    // On, with no key sounding: the hook runs and changes nothing.
    let mut quiet = machine(Some(&settings(true, &[])), false).unwrap();
    open_and_close(&mut quiet);
    let reference = play(&mut never, &["1", "2"], ms(100), ms(1500));
    let reference = from_sound(&reference);
    assert!(noise(&reference[..s(0.25)]) > 4000.0, "the key not heard");
    let o = play(&mut off, &["1", "2"], ms(100), ms(1500));
    let o = from_sound(&o);
    let n = reference.len().min(o.len()) - 64;
    assert!(n > s(1.2));
    assert!(
        reference[..n] == o[..n],
        "the sidechain off changed the sound"
    );
    let target = play(&mut never_2, &["1"], ms(100), ms(1500));
    let o = play(&mut quiet, &["1"], ms(100), ms(1500));
    let (target, o) = (from_sound(&target), from_sound(&o));
    let n = target.len().min(o.len()) - 64;
    assert!(
        target[..n] == o[..n],
        "the sidechain on, no key sounding, changed the target"
    );
}

#[test]
fn the_key_turns_the_target_down_and_it_comes_back() {
    let Some(mut m) = machine(Some(&settings(true, &[])), false) else {
        return;
    };
    open_and_close(&mut m);
    let (before, after) = before_and_after(&mut m);
    assert!(db(after, before) < -10.0, "before {before}, after {after}");
    // Left alone, A1 stays.
    let mut m = machine(Some(&settings(true, &[0])), false).unwrap();
    open_and_close(&mut m);
    let (before, after) = before_and_after(&mut m);
    assert!(
        db(after, before).abs() < 0.5,
        "left alone: before {before}, after {after}"
    );
}

#[test]
fn the_key_turns_the_target_down_with_an_effect_on() {
    let Some(mut m) = machine(Some(&settings(true, &[])), true) else {
        return;
    };
    open_and_close(&mut m);
    // FILTER+DRIVE, its cutoff open: the tone passes.
    tap(&mut m, b("FX 1")).unwrap();
    wait(&mut m, ms(300)).unwrap();
    m.bus.knob(0, 0);
    wait(&mut m, ms(150)).unwrap();
    m.bus.knob(0, 1023);
    wait(&mut m, ms(400)).unwrap();
    let mut dry = m.clone();
    let (before, after) = before_and_after(&mut m);
    assert!(before > 1000.0, "the effect let no tone through: {before}");
    assert!(db(after, before) < -10.0, "before {before}, after {after}");
    // The effect was in the sound: FX 1 off again, the same playing sounds otherwise.
    let mut wet = dry.clone();
    let o = play(&mut wet, &["1"], ms(100), ms(500));
    tap(&mut dry, b("FX 1")).unwrap();
    wait(&mut dry, ms(300)).unwrap();
    let d = play(&mut dry, &["1"], ms(100), ms(500));
    let (o, d) = (from_sound(&o), from_sound(&d));
    let n = o.len().min(d.len()) - 64;
    assert!(o[..n] != d[..n], "FX 1 on and off sound the same");
}

#[test]
fn a_pattern_resampled_records_the_targets_turned_down() {
    let Some(mut m) = machine(Some(&settings(true, &[])), false) else {
        return;
    };
    open_and_close(&mut m);
    // Pattern A1: the target at its start, the key a second later.
    tap(&mut m, b("PATTERN SELECT")).unwrap();
    tap(&mut m, b("REC")).unwrap();
    tap(&mut m, b("1")).unwrap();
    tap(&mut m, b("REC")).unwrap();
    let seen = watch(&mut m, ms(6000)).unwrap();
    assert!(
        seen.iter().any(|d| d.reads(" 1.1")),
        "recording did not start: {seen:?}"
    );
    tap(&mut m, b("1")).unwrap();
    wait(&mut m, ms(800)).unwrap();
    tap(&mut m, b("2")).unwrap();
    wait(&mut m, ms(500)).unwrap();
    tap(&mut m, b("CANCEL")).unwrap();
    let seen = watch(&mut m, ms(3000)).unwrap();
    assert!(
        seen.iter().any(|d| d.reads("Ptn")),
        "recording did not stop: {seen:?}"
    );
    wait(&mut m, ms(300)).unwrap();
    // Play it, leave pattern mode, and resample it onto A3 for 7 s (the pattern: about 4.7 s).
    tap(&mut m, b("1")).unwrap();
    tap(&mut m, b("PATTERN SELECT")).unwrap();
    tap(&mut m, b("RESAMPLE")).unwrap();
    tap(&mut m, b("REC")).unwrap();
    tap(&mut m, b("3")).unwrap();
    tap(&mut m, b("REC")).unwrap();
    wait(&mut m, ms(7000)).unwrap();
    tap(&mut m, b("REC")).unwrap();
    wait(&mut m, ms(3000)).unwrap();
    let card = &mut m.bus.sdhi.card.as_mut().expect("no card").contents;
    let f = card
        .read_file("/ROLAND/SP-404SX/SMPL/A0000003.WAV")
        .expect("A3 not recorded");
    let r = wav::read(&f).unwrap().frames;
    assert!(r.len() > s(6.0), "A3 holds {} frames", r.len());
    // Each time the key sounds with the target before it: the target turned down after it.
    let mut found = 0;
    let mut i = s(0.3);
    while i + s(0.5) < r.len() {
        if noise(&r[i..i + 64]) > 4000.0 && noise(&r[i - s(0.3)..i - s(0.25)]) < 1000.0 {
            let (before, after) = (tone(&r[i - s(0.3)..i]), tone(&r[i + s(0.35)..i + s(0.5)]));
            if before > 1000.0 {
                assert!(
                    db(after, before) < -10.0,
                    "at {i}: before {before}, after {after}"
                );
                found += 1;
            }
            i += s(1.0);
        } else {
            i += 64;
        }
    }
    assert!(
        found >= 1,
        "the key with the target before it not found in A3"
    );
}
