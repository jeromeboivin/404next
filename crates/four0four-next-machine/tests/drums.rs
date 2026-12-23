//! The drums (`docs/plans/drums-milestone.md`) in the emulator: the SP-404's processor makes the same sound as the
//! engine compiled for this computer, a transfer sent by one SP-404 is received by another, and a bounce is the
//! pattern on a pad. What the page's buttons do is in the scripted sessions. Skipped without the stock file, python3
//! or the SH cross compiler (see `common`), or a C compiler (`cc`) for the engine on this computer.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{format_card, power_on, tap, wait, watch};
use four0four_next_machine::panel::{Button, button};
use four0four_next_machine::wav;
use four0four_next_pads::{Audio, Hit, PadId, Pads, Pattern as Hits, parse_hit, pattern_path};

mod common;
use common::{build, root};

fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

/// `drums_render` (firmware/src/tests), compiled once.
fn host() -> Option<&'static PathBuf> {
    static HOST: OnceLock<Option<PathBuf>> = OnceLock::new();
    HOST.get_or_init(|| {
        let exe = std::env::temp_dir().join(format!("404next-drums-render-{}", std::process::id()));
        let src = root().join("firmware/src");
        let o = Command::new("cc")
            .args(["-O2", "-ffast-math", "-w", "-I"])
            .arg(src.join("firmware"))
            .arg("-o")
            .arg(&exe)
            .arg(src.join("tests/drums_render.c"))
            .arg("-lm")
            .output();
        match o {
            Ok(o) if o.status.success() => Some(exe),
            _ => {
                eprintln!("skipped: no C compiler (cc)");
                None
            }
        }
    })
    .as_ref()
}

fn run_host(args: &[&str], input: &[u8]) -> Vec<u8> {
    let mut c = Command::new(host().unwrap())
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = c.stdin.take().unwrap();
    let input = input.to_vec();
    let feed = std::thread::spawn(move || stdin.write_all(&input).ok());
    let o = c.wait_with_output().unwrap();
    feed.join().unwrap();
    assert!(o.status.success(), "drums_render {args:?} failed");
    o.stdout
}

fn samples(b: &[u8]) -> Vec<i32> {
    b.chunks_exact(2)
        .map(|c| i32::from(i16::from_le_bytes([c[0], c[1]])))
        .collect()
}

/// The SP-404 on the Play page with the extension on its card, and `bank` as the drums' file. Effects off.
fn machine(bank: Option<&[u8]>) -> Option<Machine> {
    let build = build()?;
    host()?;
    static CARD: OnceLock<Card> = OnceLock::new();
    let mut card = CARD
        .get_or_init(|| {
            let mut c =
                format_card(&build.update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
            build.install(&mut c);
            c
        })
        .clone();
    if let Some(b) = bank {
        card.write_file("/404NEXT/DRUMS.BIN", b).unwrap();
    }
    let mut m = power_on(&build.update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(3200)).unwrap();
    Some(m)
}

/// Opens the drums, the last entry of the menu.
fn open(m: &mut Machine) {
    m.bus.button(b("FUNC"), true);
    wait(m, ms(100)).unwrap();
    tap(m, b("SUB PAD")).unwrap();
    m.bus.button(b("FUNC"), false);
    let seen = watch(m, ms(1500)).unwrap();
    assert!(seen.iter().any(|d| d.reads("Lib")), "no menu: {seen:?}");
    m.bus.knob(0, 1023);
    let seen = watch(m, ms(500)).unwrap();
    assert!(seen.iter().any(|d| d.reads("drU")), "not in it: {seen:?}");
    tap(m, b("REC")).unwrap();
    let seen = watch(m, ms(500)).unwrap();
    assert!(seen.iter().any(|d| d.reads("P 1")), "no drums: {seen:?}");
}

/// Closes the drums, then the menu.
fn close(m: &mut Machine) {
    for _ in 0..2 {
        tap(m, b("CANCEL")).unwrap();
        wait(m, ms(200)).unwrap();
    }
}

fn read_card(m: &mut Machine, path: &str) -> Vec<u8> {
    let card = &mut m.bus.sdhi.card.as_mut().expect("no card").contents;
    card.read_file(path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The error of `got` against `want`, in dB of the RMS of `want`.
fn error_db(got: &[i32], want: &[i32]) -> f64 {
    let sum = |f: &dyn Fn(usize) -> f64| (0..want.len()).map(|i| f(i).powi(2)).sum::<f64>();
    let e = sum(&|i| f64::from(got[i] - want[i]));
    10.0 * (e.max(1.0) / sum(&|i| f64::from(want[i]))).log10()
}

#[test]
fn a_pattern_sounds_as_the_engine_on_this_computer() {
    let Some(mut m) = machine(None) else { return };
    open(&mut m);
    // The sections' loops of noise are made in some three seconds; pattern 6 has the ride, the last but one.
    wait(&mut m, ms(4000)).unwrap();
    for (n, pad) in [(1, "1"), (4, "4"), (6, "6"), (8, "8")] {
        let mut m = m.clone();
        // PATTERN SELECT and a key: the pattern.
        m.bus.button(b("PATTERN SELECT"), true);
        wait(&mut m, ms(100)).unwrap();
        tap(&mut m, b(pad)).unwrap();
        m.bus.button(b("PATTERN SELECT"), false);
        wait(&mut m, ms(200)).unwrap();
        m.bus.wsp.take_output();
        tap(&mut m, b("SUB PAD")).unwrap();
        wait(&mut m, ms(4300)).unwrap();
        let o = m.bus.wsp.take_output();
        let frames = 4 * 44_100;
        let want = samples(&run_host(
            &["play", &n.to_string(), &frames.to_string()],
            &[],
        ));
        let first = want.iter().position(|s| *s != 0).unwrap();
        let at = o.iter().position(|f| *f != [0, 0]).expect("silence") - first;
        // 8: the emulator's output gain with effects off.
        let got: Vec<i32> = o[at..at + frames]
            .iter()
            .map(|f| i32::from(f[0]) / 8)
            .collect();
        assert!(o[at..at + frames].iter().all(|f| f[0] == f[1]));
        let want: Vec<i32> = want.iter().map(|s| (*s).clamp(-4096, 4095)).collect();
        let e = error_db(&got, &want);
        println!("pattern {n}: {e:.1} dB");
        assert!(e < -45.0, "pattern {n}: off by {e:.1} dB");
    }
}

#[test]
fn a_bounce_is_the_pattern_on_a_pad() {
    let Some(mut m) = machine(None) else { return };
    open(&mut m);
    // RESAMPLE, CTRL 1 for twice round, then pad A3, and RESAMPLE again.
    tap(&mut m, b("RESAMPLE")).unwrap();
    m.bus.knob(0, 0);
    wait(&mut m, ms(200)).unwrap();
    m.bus.knob(0, 400);
    wait(&mut m, ms(200)).unwrap();
    tap(&mut m, b("3")).unwrap();
    tap(&mut m, b("RESAMPLE")).unwrap();
    let seen = watch(&mut m, ms(12_000)).unwrap();
    assert!(seen.iter().any(|d| d.reads("don")), "no bounce: {seen:?}");
    let f = read_card(&mut m, "/ROLAND/SP-404SX/SMPL/A0000003.WAV");
    let w = wav::read(&f).unwrap();
    let got: Vec<i32> = w.frames.iter().map(|f| i32::from(f[0])).collect();
    let want = samples(&run_host(&["bounce", "1", "2"], &[]));
    assert_eq!(want.len(), 176_400, "two bars at 120");
    assert_eq!(got.len(), want.len());
    let e = error_db(&got, &want);
    assert!(e < -45.0, "off by {e:.1} dB");
    let card = &mut m.bus.sdhi.card.as_mut().unwrap().contents;
    assert!(
        card.read_file("/404NEXT/BOUNCE.WAV").is_err(),
        "the bounce's file is still there"
    );
}

#[test]
fn a_transfer_sent_by_one_is_received_by_another() {
    let Some(mut sender) = machine(None) else {
        return;
    };
    open(&mut sender);
    // Something of its own to send: a step more in pattern 1, and the kick's knobs moved.
    for t in ["REC", "5", "REC"] {
        tap(&mut sender, b(t)).unwrap();
    }
    for (k, to) in [(0, 200), (0, 700), (1, 800)] {
        sender.bus.knob(k, to);
        wait(&mut sender, ms(200)).unwrap();
    }
    wait(&mut sender, ms(1500)).unwrap();
    let bank = read_card(&mut sender, "/404NEXT/DRUMS.BIN");
    sender.bus.wsp.take_output();
    sender.bus.button(b("REC"), true);
    wait(&mut sender, ms(100)).unwrap();
    tap(&mut sender, b("EXT SOURCE")).unwrap();
    sender.bus.button(b("REC"), false);
    let mut sent = Vec::new();
    for _ in 0..60 {
        wait(&mut sender, ms(1000)).unwrap();
        let o = sender.bus.wsp.take_output();
        let quiet = o.iter().all(|f| *f == [0, 0]);
        sent.extend(o);
        if quiet {
            break;
        }
    }
    println!("sent {:.1} s", sent.len() as f64 / 44_100.0);
    // Understood on this computer.
    let mono: Vec<u8> = sent.iter().flat_map(|f| f[0].to_le_bytes()).collect();
    let got = run_host(&["receive"], &mono);
    let want = &bank[4..4 + 16 * 84 + 16 * 226 + 32];
    assert_eq!(got.len(), want.len());
    if let Some(i) = (0..got.len()).find(|&i| got[i] != want[i]) {
        panic!(
            "byte {i} of the bank: {} received, {} sent",
            got[i], want[i]
        );
    }
    // And by another SP-404, from its line input, quieter.
    let mut other = machine(None).unwrap();
    open(&mut other);
    other.bus.button(b("BANK E/J"), true);
    wait(&mut other, ms(100)).unwrap();
    tap(&mut other, b("EXT SOURCE")).unwrap();
    other.bus.button(b("BANK E/J"), false);
    other
        .bus
        .wsp
        .line_in(sent.iter().map(|f| [f[0] / 7, f[1] / 7]));
    let t = sent.len() as u64 * 1000 / 44_100 + 3000;
    let seen = watch(&mut other, ms(t)).unwrap();
    assert!(
        seen.iter().any(|d| d.reads("don")),
        "not received: {seen:?}"
    );
    let got = read_card(&mut other, "/404NEXT/DRUMS.BIN");
    assert_eq!(got.len(), bank.len());
    for (i, (g, w)) in got.iter().zip(&bank).enumerate() {
        assert_eq!(g, w, "byte {i} of the bank");
    }
}

/// The processor's share the drums take, in instructions: the heaviest of the first bank's patterns with the effects
/// that work out the sounds again as they go. The SP-404's processor runs at 200 MHz and needs more than a cycle for an
/// instruction, so this has to stay far from 200 million a second.
#[test]
fn the_drums_leave_the_processor_free() {
    let Some(mut m) = machine(None) else { return };
    open(&mut m);
    m.bus.button(b("PATTERN SELECT"), true);
    wait(&mut m, ms(100)).unwrap();
    tap(&mut m, b("4")).unwrap();
    m.bus.button(b("PATTERN SELECT"), false);
    tap(&mut m, b("SUB PAD")).unwrap();
    // HOLD first: pressed together, 5 comes as the key that mutes a lane, and no effect plays.
    m.bus.button(b("HOLD"), true);
    wait(&mut m, ms(100)).unwrap();
    m.bus.button(b("5"), true);
    wait(&mut m, ms(500)).unwrap();
    // The drums' slot of the extension's memory (browser/host.c), and their part of the on-chip RAM (drums.ld).
    let slot = 0x0CE3_DC54..0x0CE5_4C54u32;
    let fast = 0xFFF8_4000..=0xFFF8_FFFFu32;
    let (from, mut inside, mut most) = (m.bus.now, 0u64, 0u64);
    let (mut run, mut outside) = (0u64, 0u64);
    while m.bus.now < from + ms(2000) {
        assert!(m.step().is_none());
        if slot.contains(&(m.cpu.pc & 0x1FFF_FFFF)) || fast.contains(&m.cpu.pc) {
            inside += 1;
            run += 1;
            outside = 0;
        } else {
            outside += 1;
            if outside == 5000 {
                most = most.max(run);
                run = 0;
            }
        }
    }
    println!(
        "{:.1} million instructions a second; at most {most} in a block of 145,000 cycles",
        inside as f64 / 2e6
    );
    assert!(
        (10_000_000..60_000_000).contains(&(inside / 2)),
        "{inside} instructions in 2 s"
    );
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

fn turn(m: &mut Machine, knob: usize, to: u16) {
    m.bus.knob(knob, to);
    wait(m, ms(200)).unwrap();
}

/// A pattern of the saved file (struct dr_bank, struct dr_pattern: seq.h).
struct Saved<'a>(&'a [u8]);
impl Saved<'_> {
    fn of(bank: &[u8], n: usize) -> Saved<'_> {
        Saved(&bank[4 + 16 * 84 + (n - 1) * 226..][..226])
    }
    fn trig(&self, lane: usize, step: usize) -> u8 {
        self.0[lane * 48 + step]
    }
    fn pm(&self, lane: usize, step: usize) -> [u8; 2] {
        let i = lane * 48 + 16 + step * 2;
        [self.0[i], self.0[i + 1]]
    }
    fn fx(&self) -> &[u8] {
        &self.0[192..208]
    }
    fn locked(&self, which: usize, lane: usize, step: usize) -> bool {
        let i = 210 + which * 8 + lane * 2;
        u16::from_be_bytes([self.0[i], self.0[i + 1]]) >> step & 1 == 1
    }
}

#[test]
fn the_page_writes_patterns() {
    let Some(mut m) = machine(None) else { return };
    open(&mut m);
    // Pattern 16 (BANK D/I is key 16), empty; write mode; sound 6 (EXT SOURCE and pad 6): lane 1, group 1.
    with(&mut m, "PATTERN SELECT", &["BANK D/I"]);
    with(&mut m, "EXT SOURCE", &["6"]);
    tap(&mut m, b("REC")).unwrap();
    // Steps 1, 3 and 14 (BANK B/G), then 3 off again.
    for k in ["1", "3", "BANK B/G", "3"] {
        tap(&mut m, b(k)).unwrap();
    }
    // Step 1's own pitch and morph.
    m.bus.button(b("1"), true);
    wait(&mut m, ms(100)).unwrap();
    turn(&mut m, 0, 100);
    turn(&mut m, 0, 1023);
    turn(&mut m, 1, 100);
    turn(&mut m, 1, 1023);
    m.bus.button(b("1"), false);
    // Step 14: twice TIME/BPM, 3 times; and an accent.
    with(&mut m, "BANK B/G", &["TIME/BPM", "TIME/BPM"]);
    with(&mut m, "BANK E/J", &["BANK B/G"]);
    // Sound 10, of the same lane, on step 9.
    with(&mut m, "EXT SOURCE", &["10"]);
    tap(&mut m, b("9")).unwrap();
    // Copied to pattern 15.
    with(&mut m, "PATTERN SELECT", &[]);
    m.bus.button(b("REC"), true);
    wait(&mut m, ms(100)).unwrap();
    with(&mut m, "PATTERN SELECT", &["BANK C/H"]);
    m.bus.button(b("REC"), false);
    wait(&mut m, ms(1500)).unwrap();
    let bank = read_card(&mut m, "/404NEXT/DRUMS.BIN");
    for n in [16, 15] {
        let p = Saved::of(&bank, n);
        assert_eq!(p.trig(1, 0), 0x11, "pattern {n}");
        assert_eq!(p.trig(1, 2), 0);
        assert_eq!(p.trig(1, 13), 0x93, "accented, three times");
        assert_eq!(p.trig(1, 8), 0x21);
        assert_eq!(p.pm(1, 0), [255, 255]);
        assert!(p.locked(0, 1, 0) && p.locked(1, 1, 0));
        assert!(!p.locked(0, 1, 13) && !p.locked(1, 1, 13));
        assert_eq!(p.0[208..210], [0, 0x20], "accents");
    }
    // Still in write mode: DEL and PATTERN SELECT clear it.
    with(&mut m, "DEL", &["PATTERN SELECT"]);
    wait(&mut m, ms(1500)).unwrap();
    let bank = read_card(&mut m, "/404NEXT/DRUMS.BIN");
    assert!(Saved::of(&bank, 16).0.iter().all(|x| *x == 0));
}

/// A bank whose sounds all play as their 21 numbers: DEL gives the hats their metal back, and them alone.
#[test]
fn clearing_a_sound_brings_its_metal_back() {
    const EXTRA: usize = 4 + 16 * 84 + 16 * 226 + 37;
    let Some(mut m) = machine(None) else { return };
    open(&mut m);
    with(&mut m, "TIME/BPM", &["5"]); // the level: something to save
    wait(&mut m, ms(1500)).unwrap();
    let mut bank = read_card(&mut m, "/404NEXT/DRUMS.BIN");
    assert_eq!(bank[EXTRA..EXTRA + 2], [0x44, 0xC4]);
    bank[EXTRA..EXTRA + 2].fill(0);
    let mut m = machine(Some(&bank)).unwrap();
    open(&mut m);
    m.bus.button(b("DEL"), true);
    wait(&mut m, ms(100)).unwrap();
    with(&mut m, "EXT SOURCE", &["7", "1"]);
    m.bus.button(b("DEL"), false);
    wait(&mut m, ms(1500)).unwrap();
    let bank = read_card(&mut m, "/404NEXT/DRUMS.BIN");
    assert_eq!(bank[EXTRA..EXTRA + 2], [0, 0x40]);
}

#[test]
fn playing_by_hand_effects_and_knobs_are_recorded() {
    let Some(mut m) = machine(None) else { return };
    open(&mut m);
    tap(&mut m, b("SUB PAD")).unwrap();
    // FUNC and a key while it plays in write mode: on the nearest step.
    tap(&mut m, b("REC")).unwrap();
    let before = {
        let mut c = m.clone();
        wait(&mut c, ms(1500)).unwrap();
        turn(&mut c, 2, 400);
        turn(&mut c, 2, 900);
        wait(&mut c, ms(1500)).unwrap();
        read_card(&mut c, "/404NEXT/DRUMS.BIN")
    };
    let count = |bank: &[u8], snd: usize| {
        let p = Saved::of(bank, 1);
        (0..16)
            .filter(|s| p.trig(snd & 3, *s) & 0x3F == ((snd as u8 >> 2) << 4 | 1))
            .count()
    };
    assert_eq!(count(&before, 11), 0);
    let mut hands = m.clone();
    with(&mut hands, "FUNC", &["12"]);
    wait(&mut hands, ms(1500)).unwrap();
    assert_eq!(count(&read_card(&mut hands, "/404NEXT/DRUMS.BIN"), 11), 1);
    // HOLD and a key held for a second (8 steps at 120): the effect is in the steps that went by, each with the step
    // it began in.
    let mut fx = m.clone();
    fx.bus.button(b("HOLD"), true);
    wait(&mut fx, ms(150)).unwrap();
    fx.bus.button(b("2"), true);
    wait(&mut fx, ms(1000)).unwrap();
    let mut wet = fx.clone();
    fx.bus.button(b("2"), false);
    fx.bus.button(b("HOLD"), false);
    wait(&mut fx, ms(1500)).unwrap();
    let bank = read_card(&mut fx, "/404NEXT/DRUMS.BIN");
    let p = Saved::of(&bank, 1);
    let on: Vec<usize> = (0..16).filter(|s| p.fx()[*s] != 0).collect();
    assert!((7..=9).contains(&on.len()), "{on:?}");
    let began = p.fx()[on[0]] >> 4;
    assert!(
        on.iter().all(|s| p.fx()[*s] == began << 4 | 2),
        "{:?}",
        p.fx()
    );
    // HOLD alone while it goes round: gone again.
    fx.bus.button(b("HOLD"), true);
    wait(&mut fx, ms(2300)).unwrap();
    fx.bus.button(b("HOLD"), false);
    wait(&mut fx, ms(1500)).unwrap();
    let bank = read_card(&mut fx, "/404NEXT/DRUMS.BIN");
    assert!(Saved::of(&bank, 1).fx().iter().all(|x| *x == 0));
    wait(&mut wet, ms(10)).unwrap();
    // REC held and CTRL 1 turned: the steps of the sound that go by keep it (sound 1: steps 1, 7 and 9).
    let mut knobs = m.clone();
    knobs.bus.button(b("REC"), true);
    wait(&mut knobs, ms(100)).unwrap();
    turn(&mut knobs, 0, 0);
    turn(&mut knobs, 0, 1023);
    wait(&mut knobs, ms(2200)).unwrap();
    knobs.bus.button(b("REC"), false);
    wait(&mut knobs, ms(1500)).unwrap();
    assert!(
        four0four_next_machine::operate::lit(&mut knobs, b("REC")),
        "REC held as a modifier left write mode"
    );
    let bank = read_card(&mut knobs, "/404NEXT/DRUMS.BIN");
    let p = Saved::of(&bank, 1);
    for s in [0, 6, 8] {
        assert!(p.locked(0, 0, s), "step {s}");
        assert_eq!(p.pm(0, s)[0], 255);
        assert!(!p.locked(1, 0, s));
    }
}

#[test]
fn the_drums_play_on_with_1_07s_pages_and_a_resample_records_them() {
    let Some(mut m) = machine(None) else { return };
    open(&mut m);
    tap(&mut m, b("SUB PAD")).unwrap();
    close(&mut m);
    wait(&mut m, ms(500)).unwrap();
    // 1.07's own resample, onto A4.
    for t in ["RESAMPLE", "REC", "4", "REC"] {
        tap(&mut m, b(t)).unwrap();
        wait(&mut m, ms(300)).unwrap();
    }
    wait(&mut m, ms(4000)).unwrap();
    tap(&mut m, b("REC")).unwrap();
    wait(&mut m, ms(3000)).unwrap();
    let f = read_card(&mut m, "/ROLAND/SP-404SX/SMPL/A0000004.WAV");
    let w = wav::read(&f).unwrap();
    let got: Vec<i32> = w.frames.iter().map(|f| i32::from(f[0])).collect();
    let peak = got.iter().map(|x| x.abs()).max().unwrap();
    assert!(
        got.len() > 3 * 44_100 && peak > 5000,
        "{} frames, peak {peak}",
        got.len()
    );
    // Back to the drums: still playing; SUB PAD stops them.
    m.bus.button(b("FUNC"), true);
    wait(&mut m, ms(100)).unwrap();
    tap(&mut m, b("SUB PAD")).unwrap();
    m.bus.button(b("FUNC"), false);
    wait(&mut m, ms(300)).unwrap();
    tap(&mut m, b("REC")).unwrap();
    let seen = watch(&mut m, ms(500)).unwrap();
    assert!(
        seen.iter().any(|d| d.reads("P 1")),
        "not the drums: {seen:?}"
    );
    assert!(four0four_next_machine::operate::lit(&mut m, b("SUB PAD")));
    tap(&mut m, b("SUB PAD")).unwrap();
    wait(&mut m, ms(2000)).unwrap();
    m.bus.wsp.take_output();
    wait(&mut m, ms(500)).unwrap();
    assert!(m.bus.wsp.take_output().iter().all(|f| *f == [0, 0]));
}

/// Where the sound starts again after at least 40 ms of near silence.
fn onsets(x: &[i32]) -> Vec<usize> {
    let (mut v, mut quiet) = (Vec::new(), 2000);
    for (i, s) in x.iter().enumerate() {
        if s.abs() > 300 {
            if quiet >= 1764 {
                v.push(i);
            }
            quiet = 0;
        } else {
            quiet += 1;
        }
    }
    v
}

#[test]
fn the_drums_follow_1_07s_sequencer() {
    // The first bank, with pattern 1 the clave (sound 8, lane 3) on the beats alone, following.
    let Some(mut m) = machine(None) else { return };
    open(&mut m);
    with(&mut m, "BANK E/J", &["TIME/BPM"]);
    wait(&mut m, ms(1500)).unwrap();
    let mut bank = read_card(&mut m, "/404NEXT/DRUMS.BIN");
    let pat = 4 + 16 * 84;
    bank[pat..pat + 226].fill(0);
    for s in [0, 4, 8, 12] {
        bank[pat + 3 * 48 + s] = 0x11;
    }
    // A pad that sounds on the left only, and a pattern of 1.07's that plays it on the beats.
    let build = build().unwrap();
    let mut card =
        format_card(&build.update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
    build.install(&mut card);
    card.write_file("/404NEXT/DRUMS.BIN", &bank).unwrap();
    let click: Vec<i16> = (0..4000)
        .flat_map(|i| [if i < 2000 && i % 40 < 20 { 12_000 } else { 0 }, 0])
        .collect();
    let a1 = PadId::new('A', 1).unwrap();
    let mut pads = Pads::open(&mut card).unwrap();
    pads.import(a1, &Audio::from_samples(44_100, 2, &click))
        .unwrap();
    let hits: Vec<Hit> = ["A1@1.1.1", "A1@1.2.1", "A1@1.3.1", "A1@1.4.1"]
        .iter()
        .map(|h| parse_hit(h).unwrap().0)
        .collect();
    let mut pattern = Hits::new(1);
    pattern.hits = hits;
    let file = pattern.encode().unwrap();
    card.write_file(&format!("/{}", pattern_path(a1)), &file)
        .unwrap();
    let mut m = power_on(&build.update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(3200)).unwrap();
    open(&mut m);
    close(&mut m);
    wait(&mut m, ms(300)).unwrap();
    tap(&mut m, b("PATTERN SELECT")).unwrap();
    wait(&mut m, ms(300)).unwrap();
    m.bus.wsp.take_output();
    tap(&mut m, b("1")).unwrap();
    wait(&mut m, ms(6500)).unwrap();
    let o = m.bus.wsp.take_output();
    let drums = onsets(&o.iter().map(|f| i32::from(f[1])).collect::<Vec<_>>());
    let pads = onsets(
        &o.iter()
            .map(|f| i32::from(f[0]) - i32::from(f[1]))
            .collect::<Vec<_>>(),
    );
    assert!(
        drums.len() >= 10 && pads.len() >= 10,
        "drums {drums:?}, pads {pads:?}"
    );
    let apart: Vec<f64> = pads
        .iter()
        .zip(&drums)
        .map(|(p, d)| (*d as f64 - *p as f64) / 44.1)
        .collect();
    println!("drums after the pads, ms: {apart:.1?}");
    assert!(apart.iter().all(|a| a.abs() < 12.0), "{apart:?}");
    // 1.07's sequencer stops: so do they.
    tap(&mut m, b("1")).unwrap();
    wait(&mut m, ms(4000)).unwrap();
    m.bus.wsp.take_output();
    wait(&mut m, ms(2500)).unwrap();
    let left = m.bus.wsp.take_output();
    assert!(left.iter().all(|f| *f == [0, 0]), "still playing");
}

#[test]
fn an_effect_of_the_sp_404_takes_the_drums() {
    let Some(mut m) = machine(None) else { return };
    m.bus.wsp.set_effects(true);
    open(&mut m);
    tap(&mut m, b("SUB PAD")).unwrap();
    // FX 1 works on the drums' page; its knobs are 1.07's again once the page is closed.
    tap(&mut m, b("FX 1")).unwrap();
    wait(&mut m, ms(300)).unwrap();
    close(&mut m);
    wait(&mut m, ms(300)).unwrap();
    // FILTER+DRIVE's cutoff all the way up, then down: less and less of the hats. The differences between frames.
    let mut highs = |to: u16| {
        turn(&mut m, 0, 1023 - to);
        turn(&mut m, 0, to);
        wait(&mut m, ms(500)).unwrap();
        m.bus.wsp.take_output();
        wait(&mut m, ms(2000)).unwrap();
        let o = m.bus.wsp.take_output();
        o.windows(2)
            .map(|w| (f64::from(w[1][0]) - f64::from(w[0][0])).powi(2))
            .sum::<f64>()
            .sqrt()
    };
    let (bright, dull) = (highs(1023), highs(0));
    println!("bright {bright:.0}, dull {dull:.0}");
    assert!(bright > 5.0 * dull, "bright {bright}, dull {dull}");
}

/// A recording of a transfer (`TRANSFER_WAV`, 44.1 kHz) played into the line input is received. Run by hand: there is
/// no recording of a real one in this repository.
#[test]
#[ignore = "needs TRANSFER_WAV"]
fn a_recorded_transfer_is_received() {
    let file = std::fs::read(std::env::var("TRANSFER_WAV").unwrap()).unwrap();
    let frames = wav::read(&file).unwrap().frames;
    let Some(mut m) = machine(None) else { return };
    open(&mut m);
    with(&mut m, "BANK E/J", &["EXT SOURCE"]);
    let t = frames.len() as u64 * 1000 / 44_100 + 3000;
    m.bus.wsp.line_in(frames);
    let seen = watch(&mut m, ms(t)).unwrap();
    println!("{seen:?}");
    assert!(seen.iter().any(|d| d.reads("don")), "not received");
}
