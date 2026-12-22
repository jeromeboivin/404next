//! `wsp-run`: an effect program run offline on the WSP core model (`wsp_core`), for the WSP run
//! milestone (`docs/plans/wsp-run-milestone.md`). The emulator boots the update file to the Play
//! page, switches the effect on and sets the knobs, as on the unit; then core 1's program and data
//! memory, as the firmware left them, run on the model one sample at a time, with a test signal
//! written where the input arrives and the words that may be the output recorded.

use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{display, format_card, power_on, tap, wait};
use four0four_next_machine::panel;
use four0four_next_machine::wav;
use four0four_next_machine::wsp_core::Core;

use crate::{Result, USAGE};

struct Args {
    fx: Option<u8>,
    knobs: [u16; 3],
    signal: String,
    level: f64,
    samples: usize,
    warmup: usize,
    inputs: Vec<u16>,
    taps: Vec<u16>,
    out: Option<String>,
    raw: Option<String>,
    changed: bool,
    trace: Option<(usize, usize)>,
    delay_distance: Option<u32>,
}

fn addresses(s: &str) -> Result<Vec<u16>> {
    s.split(',')
        .map(|a| {
            let a = a.trim();
            let v = match a.strip_prefix("0x") {
                Some(h) => u16::from_str_radix(h, 16),
                None => a.parse(),
            };
            v.ok()
                .filter(|&v| v < 0x400)
                .ok_or_else(|| format!("bad data address {a}").into())
        })
        .collect()
}

fn args(opts: &[&str]) -> Result<Args> {
    let mut a = Args {
        fx: Some(1),
        knobs: [512; 3],
        signal: "impulse".into(),
        level: 0.5,
        samples: 44100,
        warmup: 44100,
        inputs: vec![0x205, 0x207],
        taps: vec![0x214, 0x216, 0x224, 0x226],
        out: None,
        raw: None,
        changed: false,
        trace: None,
        delay_distance: None,
    };
    let mut it = opts.iter();
    while let Some(&o) = it.next() {
        let mut value = || {
            it.next()
                .copied()
                .ok_or_else(|| format!("{o} needs a value"))
        };
        match o {
            "--fx" => {
                a.fx = match value()? {
                    "off" => None,
                    n => Some(
                        n.parse()
                            .ok()
                            .filter(|n| (1..=5).contains(n))
                            .ok_or("bad --fx")?,
                    ),
                }
            }
            "--knobs" => {
                let k: Vec<u16> = value()?
                    .split(',')
                    .filter_map(|v| v.trim().parse().ok())
                    .collect();
                a.knobs = <[u16; 3]>::try_from(k)
                    .ok()
                    .filter(|k| k.iter().all(|&v| v <= 1023))
                    .ok_or("bad --knobs")?;
            }
            "--signal" => a.signal = value()?.into(),
            "--level" => {
                a.level = value()?
                    .parse()
                    .ok()
                    .filter(|l| (0.0..=1.0).contains(l))
                    .ok_or("bad --level")?
            }
            "--samples" => a.samples = value()?.parse().map_err(|_| "bad --samples")?,
            "--warmup" => a.warmup = value()?.parse().map_err(|_| "bad --warmup")?,
            "--in" => a.inputs = addresses(value()?)?,
            "--tap" => a.taps = addresses(value()?)?,
            "--out" => a.out = Some(value()?.into()),
            "--raw" => a.raw = Some(value()?.into()),
            "--changed" => a.changed = true,
            "--trace" => {
                let v = value()?;
                let (f, t) = v.split_once('-').ok_or("bad --trace")?;
                a.trace = Some((
                    f.parse().map_err(|_| "bad --trace")?,
                    t.parse().map_err(|_| "bad --trace")?,
                ));
            }
            "--delay-distance" => {
                a.delay_distance = Some(
                    value()?
                        .parse()
                        .ok()
                        .filter(|&n| n < 1 << 21)
                        .ok_or("bad --delay-distance")?,
                )
            }
            other => return Err(format!("unknown option {other}\n\n{USAGE}").into()),
        }
    }
    Ok(a)
}

/// The test signal, `n` samples from -1 to 1.
fn signal(spec: &str, n: usize) -> Result<Vec<f64>> {
    const RATE: f64 = 44100.0;
    let parts: Vec<&str> = spec.splitn(3, ':').collect();
    let hz = |s: &str| {
        s.parse::<f64>()
            .ok()
            .filter(|f| *f > 0.0)
            .ok_or(format!("bad frequency {s}"))
    };
    Ok(match parts.as_slice() {
        ["impulse"] => (0..n).map(|i| if i == 0 { 1.0 } else { 0.0 }).collect(),
        ["silence"] => vec![0.0; n],
        ["sine", f] => {
            let f = hz(f)?;
            (0..n)
                .map(|i| (std::f64::consts::TAU * f * i as f64 / RATE).sin())
                .collect()
        }
        ["sweep", from, to] => {
            let (f0, f1) = (hz(from)?, hz(to)?);
            let t = n as f64 / RATE;
            let k = (f1 / f0).ln() / t;
            (0..n)
                .map(|i| {
                    let x = i as f64 / RATE;
                    (std::f64::consts::TAU * f0 * ((k * x).exp() - 1.0) / k).sin()
                })
                .collect()
        }
        ["wav", path] => {
            let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
            let s = wav::read(&bytes).map_err(|e| format!("{path}: {e}"))?;
            let mut v: Vec<f64> = s.frames.iter().map(|f| f[0] as f64 / 32768.0).collect();
            v.resize(n, 0.0);
            v
        }
        _ => return Err(format!("bad --signal {spec}").into()),
    })
}

/// The core with the effect switched on and the knobs set, as the emulator's effects model left it:
/// run from power-on through every program 1.07 loaded, so its data memory holds what those
/// programs stored, as the chip's does (session 36: Voice Trans keeps a word that stays 0 once 0).
fn core(file: &[u8], a: &Args) -> Result<Core> {
    eprintln!("formatting a card and booting…");
    let card = format_card(file, Card::formatted_on_pc(DEFAULT_SIZE)?)?;
    let mut m = power_on(file, Some(card), &[])?;
    m.bus.wsp.set_effects(true);
    wait(&mut m, ms(3200))?;
    if !display(&mut m).reads("---") {
        return Err(format!("not at the Play page: {}", display(&mut m)).into());
    }
    if let Some(n) = a.fx {
        tap(
            &mut m,
            panel::button(&format!("FX {n}")).ok_or("no such effect")?,
        )?;
        wait(&mut m, ms(500))?;
    }
    // The knobs start at 512, and the firmware keeps an effect's stored settings until a knob
    // moves (512 ± 1 doesn't count), so each is turned away and back to its position.
    for (k, &p) in a.knobs.iter().enumerate() {
        m.bus.knob(k, if p < 512 { 1023 } else { 0 });
        wait(&mut m, ms(100))?;
        m.bus.knob(k, p);
        wait(&mut m, ms(300))?;
    }
    let mut c = m.bus.wsp.effect_core().ok_or("effects are on")?;
    c.forget_guesses();
    Ok(c)
}

/// Points the delay memory's read taps `n` samples behind the writes, as 1.07 does when TIME
/// changes: the table's words for ports 0x30C/0x30D are 0x308's plus `n`, and those for 0x30E/0x30F
/// 0x309's (sessions 29-31; 1.07 writes one of each pair and fades to it, here both at once).
fn set_delay_distance(c: &mut Core, n: u32) -> Result<()> {
    if c.ram[0x14] == 0 {
        return Err("--delay-distance: the effect has no delay table (FX 3 does)".into());
    }
    for (read, write) in [(0x19, 0x15), (0x1A, 0x15), (0x1B, 0x16), (0x1C, 0x16)] {
        c.ram[read] = c.ram[write].wrapping_add(n) & ((1 << 21) - 1);
    }
    Ok(())
}

/// The run: `taps` recorded after each sample; and, given a run with silence to compare with,
/// for each data word (by its place in memory) that ever differs from it, the first sample it does
/// and the peak difference.
/// A data word that differed from the run with silence: its place, the first sample, the peak.
type Differs = (usize, usize, u32);

fn run(
    mut c: Core,
    input: &[f64],
    a: &Args,
    quiet: Option<Core>,
) -> (Vec<Vec<i32>>, Core, Vec<Differs>) {
    let mut out = vec![Vec::with_capacity(input.len()); a.taps.len()];
    let mut q = quiet;
    let mut diff: Vec<Option<(usize, u32)>> = vec![None; c.data.len()];
    for (n, &x) in input.iter().enumerate() {
        let v = ((x * a.level * 2147483647.0).round() as i32 & !0xFF) as u32;
        for &i in &a.inputs {
            c.write(i, v);
        }
        match a.trace {
            Some((from, to)) if n == 0 => c.run_sample_watched(|pc, c| {
                if (from..=to).contains(&pc) {
                    let [h0, h1, h2] = c.program[pc];
                    println!(
                        "  {pc:5}: {h0:04x} {h1:04x} {h2:04x}  X {:08x} result {:08x} second {:08x} third {:08x} R {:08x} B {:08x}",
                        c.x, c.result, c.second, c.third, c.r, c.b
                    );
                }
            }),
            _ => c.run_sample(),
        }
        for (k, &t) in a.taps.iter().enumerate() {
            out[k].push(c.read(t) as i32);
        }
        if let Some(q) = q.as_mut() {
            for &i in &a.inputs {
                q.write(i, 0);
            }
            q.run_sample();
            for (i, (&w, &z)) in c.data.iter().zip(&q.data).enumerate() {
                if w != z {
                    let d = (w as i32).wrapping_sub(z as i32).unsigned_abs();
                    let e = diff[i].get_or_insert((n, 0));
                    e.1 = e.1.max(d);
                }
            }
        }
    }
    let diff = diff
        .iter()
        .enumerate()
        .filter_map(|(i, d)| d.map(|(n, p)| (i, n, p)))
        .collect();
    (out, c, diff)
}

pub fn wsp_run(path: &str, opts: &[&str]) -> Result<()> {
    let a = args(opts)?;
    let file = crate::read(path)?;
    let mut start = core(&file, &a)?;
    if let Some(n) = a.delay_distance {
        set_delay_distance(&mut start, n)?;
    }
    // The program fades its output in once the effect is on (a few thousand samples), and the knob
    // settings take a while to settle. Silence first.
    eprintln!("warming up: {} samples of silence…", a.warmup);
    for _ in 0..a.warmup {
        for &i in &a.inputs {
            start.write(i, 0);
        }
        start.run_sample();
    }
    let input = signal(&a.signal, a.samples)?;
    eprintln!("running {} samples on the model…", a.samples);
    let quiet = a.changed.then(|| start.clone());
    let (out, end, diff) = run(start, &input, &a, quiet);

    println!("guesses met, per sample:");
    for (what, n) in end.unmodelled() {
        println!(
            "  {:>8.2}  {what}",
            *n as f64 / (a.samples + a.warmup) as f64
        );
    }
    println!("recorded words (peak, as a fraction of full scale):");
    for (t, w) in a.taps.iter().zip(&out) {
        let peak = w.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0);
        println!("  {t:#05x}  {:.6}", peak as f64 / 2147483648.0);
    }
    if a.changed {
        println!(
            "data words (by place in memory) that differ from a run with silence: first sample, peak:"
        );
        for (i, n, p) in &diff {
            println!("  {i:#05x}  {n:>6}  {:.6}", *p as f64 / 2147483648.0);
        }
    }
    if let Some(o) = &a.raw {
        let mut bytes = Vec::with_capacity(a.samples * out.len() * 4);
        for n in 0..a.samples {
            for w in &out {
                bytes.extend_from_slice(&w[n].to_le_bytes());
            }
        }
        crate::write(o, &bytes)?;
        println!("wrote {o}");
    }
    if let Some(o) = &a.out {
        let mut samples = Vec::with_capacity(a.samples * out.len());
        for n in 0..a.samples {
            samples.extend(out.iter().map(|w| (w[n] >> 16) as i16));
        }
        crate::write(o, &wav::write(44100, out.len() as u16, &samples))?;
        println!("wrote {o}");
    }
    Ok(())
}
