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

/// Opens the drums: FUNC + SUB PAD twice, through the browser.
fn open(m: &mut Machine) {
    m.bus.button(b("FUNC"), true);
    wait(m, ms(100)).unwrap();
    tap(m, b("SUB PAD")).unwrap();
    let seen = watch(m, ms(1500)).unwrap();
    assert!(seen.iter().any(|d| d.reads("EnP")), "no browser: {seen:?}");
    tap(m, b("SUB PAD")).unwrap();
    m.bus.button(b("FUNC"), false);
    let seen = watch(m, ms(500)).unwrap();
    assert!(seen.iter().any(|d| d.reads("P 1")), "no drums: {seen:?}");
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
    for (n, pad) in [(1, "1"), (4, "4"), (8, "8")] {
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
        panic!("byte {i} of the bank: {} received, {} sent", got[i], want[i]);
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
    m.bus.button(b("HOLD"), true);
    m.bus.button(b("5"), true);
    wait(&mut m, ms(500)).unwrap();
    // The drums' slot of the extension's memory (browser/host.c).
    let slot = 0x0CE3_DC54..0x0CE5_4C54u32;
    let (from, mut inside, mut most) = (m.bus.now, 0u64, 0u64);
    let (mut run, mut outside) = (0u64, 0u64);
    while m.bus.now < from + ms(2000) {
        assert!(m.step().is_none());
        if slot.contains(&(m.cpu.pc & 0x1FFF_FFFF)) {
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
    println!("{:.1} million instructions a second; at most {most} in a block of 145,000 cycles", inside as f64 / 2e6);
    assert!(inside / 2 < 60_000_000, "{inside} instructions in 2 s");
}
