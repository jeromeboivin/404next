//! Music made here for the loop trim's tests, and for its test card on the machine (`examples/hardware_kit.rs`).

use four0four_next_pads::Audio;

pub const RATE: f64 = 44_100.0;
pub const BPM10: f64 = 1180.0;
/// A bar's frames at that tempo.
pub const BAR: f64 = RATE * 2400.0 / BPM10;
/// Where the drums start, in seconds: off any beat counted from the sample's start.
pub const LEAD_IN: f64 = 1.3;

/// Drums at [`BPM10`] from [`LEAD_IN`] on, over a little noise: a kick and another bass note on each first beat, a snare on
/// the second and fourth, hats. No bar is like another.
pub fn drums(seconds: f64, channels: u16) -> Audio {
    let n = (seconds * RATE) as usize;
    let mut x = 1u32;
    let mut noise = move || {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(x as i32) / f64::from(1u32 << 31)
    };
    let mut v: Vec<f64> = (0..n).map(|_| noise() * 0.0005).collect();
    let mut add = |at: f64, hz: f64, len: f64, level: f64| {
        let at = (at * RATE) as usize;
        for i in 0..(len * 5.0 * RATE) as usize {
            let Some(s) = v.get_mut(at + i) else { break };
            let t = i as f64 / RATE;
            let tone = (t * hz * std::f64::consts::TAU).sin();
            *s += if hz > 0.0 { tone } else { noise() } * level * (-t / len).exp();
        }
    };
    let beat = BAR / RATE / 4.0;
    for k in 0..((seconds - LEAD_IN) / beat) as usize {
        let at = LEAD_IN + k as f64 * beat;
        match k % 4 {
            0 => {
                add(at, 55.0, 0.12, 0.5);
                add(at, 82.4 * (1.0 + (k / 4 % 5) as f64 * 0.12), beat, 0.15);
            }
            2 => add(at, 62.0, 0.05, 0.3),
            _ => add(at, 0.0, 0.05, 0.3),
        }
        add(at, 0.0, 0.01, 0.1);
        add(at + beat / 2.0, 0.0, 0.01, 0.07);
    }
    let v: Vec<i16> = v
        .iter()
        .flat_map(|s| std::iter::repeat_n((s * 26_000.0) as i16, channels.into()))
        .collect();
    Audio::from_samples(44_100, channels, &v)
}

/// A mono sound as an AIFF file, which 1.07's import keeps as it is.
pub fn aiff(mono: &Audio) -> Vec<u8> {
    let v: Vec<u8> = mono
        .samples()
        .iter()
        .flat_map(|s| s.to_be_bytes())
        .collect();
    let mut f = b"FORM".to_vec();
    f.extend((46 + v.len() as u32).to_be_bytes());
    f.extend(b"AIFFCOMM\0\0\0\x12\0\x01");
    f.extend((v.len() as u32 / 2).to_be_bytes());
    f.extend([0, 16, 0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0]);
    f.extend(b"SSND");
    f.extend((8 + v.len() as u32).to_be_bytes());
    f.extend([0; 8]);
    f.extend(&v);
    f
}
