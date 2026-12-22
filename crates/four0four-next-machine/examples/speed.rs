//! How fast the machine runs on this computer: machine time over wall time, for 1.07 idle and
//! playing, with effects off and on. Each run also prints a fingerprint of what it executed and of
//! the sound it made: a change that only makes the emulator faster leaves both as they were.
//!
//! `cargo run --release -p four0four-next-machine --example speed` (it needs the stock file in
//! `official/`, and a quiet computer).

use std::path::Path;
use std::time::Instant;

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::{CPU_HZ, ms};
use four0four_next_machine::operate::{format_card, power_on, tap, wait};
use four0four_next_machine::panel::button;
use four0four_next_machine::wav;

/// Machine time measured in each scene.
const SPAN_MS: u64 = 2000;
const RUNS: usize = 3;

/// Holds the first `pads` pads down with `fx` on, and measures.
fn scene(name: &str, start: &Machine, pads: usize, fx: Option<&str>) {
    let mut m = start.clone();
    if let Some(fx) = fx {
        m.bus.wsp.set_effects(true);
        tap(&mut m, button(fx).unwrap()).unwrap();
        wait(&mut m, ms(300)).unwrap();
    }
    for p in 1..=pads {
        m.bus.button(button(&p.to_string()).unwrap(), true);
        wait(&mut m, ms(30)).unwrap();
    }
    wait(&mut m, ms(200)).unwrap();
    m.bus.wsp.take_output();
    let mut best = f64::MAX;
    let mut print = (0, 0, 0);
    for _ in 0..RUNS {
        let mut m = m.clone();
        let (t, n) = (Instant::now(), m.cpu.instructions);
        wait(&mut m, ms(SPAN_MS)).unwrap();
        best = best.min(t.elapsed().as_secs_f64());
        let sound = m
            .bus
            .wsp
            .take_output()
            .iter()
            .flatten()
            .fold(0u64, |h, &s| {
                (h ^ s as u16 as u64)
                    .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    .rotate_left(23)
            });
        print = (m.trace_hash(), sound, m.cpu.instructions - n);
    }
    println!(
        "{name:<34} {:5.2}x real time   run {:016x}  sound {:016x}  {:4.0} M instructions/s of {:.0}",
        SPAN_MS as f64 / 1000.0 / best,
        print.0,
        print.1,
        print.2 as f64 / (SPAN_MS as f64 / 1000.0) / 1e6,
        CPU_HZ as f64 / 1e6,
    );
}

fn main() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../official/sp404sx_sys_v107/sp404sx_up.bin");
    let stock = std::fs::read(&path).expect("the stock update file in official/ (see README)");
    let mut card = format_card(&stock, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
    let mut pads = four0four_next_pads::Pads::open(&mut card).unwrap();
    for p in 1..=12 {
        // Four seconds, stereo, a different pitch on each pad.
        let tone: Vec<i16> = (0..4 * 44_100 * 2)
            .map(|i| f64::from(i / 2) * 110.0 * f64::from(p) * std::f64::consts::TAU / 44_100.0)
            .map(|w| (w.sin() * 2000.0) as i16)
            .collect();
        pads.import_file_bytes(
            format!("A{p}").parse().unwrap(),
            &wav::write(44_100, 2, &tone),
        )
        .unwrap();
    }
    drop(pads);
    let mut m = power_on(&stock, Some(card), &[]).unwrap();
    wait(&mut m, ms(3200)).unwrap();

    let only = std::env::args().nth(1).unwrap_or_default();
    for (name, pads, fx) in [
        ("idle, effects off", 0, None),
        ("1 pad, effects off", 1, None),
        ("12 pads, effects off", 12, None),
        ("idle, FILTER+DRIVE", 0, Some("FX 1")),
        ("1 pad, FILTER+DRIVE", 1, Some("FX 1")),
        ("12 pads, FILTER+DRIVE", 12, Some("FX 1")),
        ("12 pads, DELAY", 12, Some("FX 3")),
    ] {
        if name.contains(&only) {
            scene(name, &m, pads, fx);
        }
    }
}
