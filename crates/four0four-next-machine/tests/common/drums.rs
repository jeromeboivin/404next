//! What the tests of the drums' page share: a machine with the build on its card, the engine compiled for this computer,
//! and the page's buttons.
#![allow(dead_code)]

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{format_card, power_on, tap, wait, watch};
use four0four_next_machine::panel::{Button, button};

use super::{build, root};

pub fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

/// `drums_render` (firmware/src/tests), compiled once.
pub fn host() -> Option<&'static PathBuf> {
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

pub fn run_host(args: &[&str], input: &[u8]) -> Vec<u8> {
    run_host_with(args, input, &[])
}

/// The same with these environment variables.
pub fn run_host_with(args: &[&str], input: &[u8], env: &[(&str, &str)]) -> Vec<u8> {
    let mut c = Command::new(host().unwrap())
        .envs(env.iter().copied())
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

pub fn samples(b: &[u8]) -> Vec<i32> {
    b.chunks_exact(2)
        .map(|c| i32::from(i16::from_le_bytes([c[0], c[1]])))
        .collect()
}

/// The SP-404 on the Play page with the extension on its card, and `bank` as the drums' file. Effects off.
pub fn machine(bank: Option<&[u8]>) -> Option<Machine> {
    let files: Vec<(&str, &[u8])> = bank.iter().map(|b| ("DRUMS.BIN", *b)).collect();
    machine_with(&files)
}

/// The same with these files in the card's `/404NEXT`.
pub fn machine_with(files: &[(&str, &[u8])]) -> Option<Machine> {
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
    for (name, bytes) in files {
        card.write_file(&format!("/404NEXT/{name}"), bytes).unwrap();
    }
    let mut m = power_on(&build.update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(3200)).unwrap();
    Some(m)
}

/// Opens the drums, the last entry of the menu.
pub fn open(m: &mut Machine) {
    m.bus.button(b("FUNC"), true);
    wait(m, ms(100)).unwrap();
    tap(m, b("SUB PAD")).unwrap();
    m.bus.button(b("FUNC"), false);
    let seen = watch(m, ms(1500)).unwrap();
    assert!(seen.iter().any(|d| d.reads("Lib")), "no menu: {seen:?}");
    m.bus.knob(0, 716);
    let seen = watch(m, ms(500)).unwrap();
    assert!(seen.iter().any(|d| d.reads("drU")), "not in it: {seen:?}");
    tap(m, b("REC")).unwrap();
    let seen = watch(m, ms(500)).unwrap();
    assert!(seen.iter().any(|d| d.reads("P 1")), "no drums: {seen:?}");
}

/// Closes the drums, then the menu.
pub fn close(m: &mut Machine) {
    for _ in 0..2 {
        tap(m, b("CANCEL")).unwrap();
        wait(m, ms(200)).unwrap();
    }
}

pub fn read_card(m: &mut Machine, path: &str) -> Vec<u8> {
    let card = &mut m.bus.sdhi.card.as_mut().expect("no card").contents;
    card.read_file(path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The error of `got` against `want`, in dB of the RMS of `want`.
pub fn error_db(got: &[i32], want: &[i32]) -> f64 {
    let sum = |f: &dyn Fn(usize) -> f64| (0..want.len()).map(|i| f(i).powi(2)).sum::<f64>();
    let e = sum(&|i| f64::from(got[i] - want[i]));
    10.0 * (e.max(1.0) / sum(&|i| f64::from(want[i]))).log10()
}

/// Holds a button while the others are tapped.
pub fn with(m: &mut Machine, held: &str, taps: &[&str]) {
    m.bus.button(b(held), true);
    wait(m, ms(100)).unwrap();
    for t in taps {
        tap(m, b(t)).unwrap();
    }
    m.bus.button(b(held), false);
    wait(m, ms(100)).unwrap();
}

pub fn turn(m: &mut Machine, knob: usize, to: u16) {
    m.bus.knob(knob, to);
    wait(m, ms(200)).unwrap();
}
