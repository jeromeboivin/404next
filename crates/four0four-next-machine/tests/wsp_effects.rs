//! Effects on the mix in the emulator (`wsp_effects`): with effects on, the effect that is on runs
//! on the WSP core model over the bus 1.07 sends through it. A 6 kHz tone on pad A1 played through
//! Filter+Drive and Delay. Skipped when `official/` does not hold the stock file.

use std::path::Path;
use std::sync::{Mutex, OnceLock};

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{format_card, power_on, stock_import, tap, wait};
use four0four_next_machine::panel::{Button, button};
use four0four_next_machine::wav;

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

/// 1.07 on the Play page with effects on and a 2 s, 6 kHz tone on pad A1 (its tempo: 120).
/// Made once.
fn with_tone(stock: &[u8]) -> Machine {
    static M: OnceLock<Mutex<Machine>> = OnceLock::new();
    M.get_or_init(|| {
        let tone: Vec<i16> = (0..88_200)
            .map(|i| (f64::from(i) * 6000.0 * std::f64::consts::TAU / 44_100.0).sin() * 8000.0)
            .map(|v| v as i16)
            .collect();
        let mut card = format_card(stock, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
        card.write_file("/ROLAND/IMPORT/TONE.WAV", &wav::write(44_100, 1, &tone))
            .unwrap();
        let mut m = power_on(stock, Some(card), &[]).unwrap();
        assert!(!m.bus.wsp.effects(), "effects are off unless switched on");
        m.bus.wsp.set_effects(true);
        wait(&mut m, ms(3200)).unwrap();
        stock_import(&mut m, b("1")).unwrap();
        Mutex::new(m)
    })
    .lock()
    .unwrap()
    .clone()
}

/// Switches `fx` on, turns CTRL 1 away and back to `ctrl_1` (1.07 keeps an effect's stored
/// settings until a knob moves), plays pad A1 for 200 ms, and returns 1.5 s of output from the
/// press.
fn through(m: &mut Machine, fx: Option<&str>, ctrl_1: u16) -> Vec<[i16; 2]> {
    if let Some(f) = fx {
        tap(m, b(f)).unwrap();
        wait(m, ms(300)).unwrap();
        m.bus.knob(0, if ctrl_1 < 512 { 1023 } else { 0 });
        wait(m, ms(150)).unwrap();
        m.bus.knob(0, ctrl_1);
        wait(m, ms(400)).unwrap();
    }
    m.bus.wsp.take_output();
    m.bus.button(b("1"), true);
    wait(m, ms(200)).unwrap();
    m.bus.button(b("1"), false);
    wait(m, ms(1300)).unwrap();
    m.bus.wsp.take_output()
}

/// The RMS of the left channel over frames `from..to`.
fn level(o: &[[i16; 2]], from: usize, to: usize) -> f64 {
    let f = &o[from..to];
    (f.iter().map(|x| f64::from(x[0]).powi(2)).sum::<f64>() / f.len() as f64).sqrt()
}

#[test]
fn filter_and_drive_low_cutoff_takes_out_a_6_khz_tone() {
    let Some(stock) = stock() else { return };
    let mut m = with_tone(&stock);
    let dry = level(&through(&mut m.clone(), None, 512), 441, 8820);
    let low = level(&through(&mut m.clone(), Some("FX 1"), 200), 441, 8820);
    let open = level(&through(&mut m, Some("FX 1"), 1023), 441, 8820);
    assert!(dry > 3000.0, "dry {dry}");
    assert!(low < dry / 30.0, "cutoff 200: {low}, dry {dry}");
    assert!(open > dry / 2.0, "cutoff 1023: {open}, dry {dry}");
}

#[test]
fn delay_repeats_the_tone_after_it_stops() {
    let Some(stock) = stock() else { return };
    let mut m = with_tone(&stock);
    // 200 ms held and the pad's fade: silent from 0.3 s on without the effect.
    let dry = through(&mut m.clone(), None, 512);
    assert_eq!(level(&dry, 17_640, 26_460), 0.0);
    // TIME at 0 is a 32nd note, 2756 samples at 120: the echoes fall away over a second.
    let wet = through(&mut m, Some("FX 3"), 0);
    let (early, late) = (level(&wet, 17_640, 26_460), level(&wet, 52_920, 61_740));
    assert!(
        early > 300.0 && late < early / 4.0,
        "0.4-0.6 s: {early}, 1.2-1.4 s: {late}"
    );
}

#[test]
fn a_copy_of_the_machine_plays_the_effect_as_the_original_does() {
    let Some(stock) = stock() else { return };
    let mut m = with_tone(&stock);
    tap(&mut m, b("FX 3")).unwrap();
    m.bus.button(b("1"), true);
    wait(&mut m, ms(300)).unwrap();
    m.bus.wsp.take_output();
    let mut copy = m.clone();
    for x in [&mut m, &mut copy] {
        x.bus.button(b("1"), false);
        wait(x, ms(500)).unwrap();
    }
    assert_eq!(m.bus.wsp.take_output(), copy.bus.wsp.take_output());
}

#[test]
fn djfx_looper_holds_the_tone_after_the_pad_stops() {
    let Some(stock) = stock() else { return };
    let mut m = with_tone(&stock);
    tap(&mut m, b("FX 5")).unwrap();
    wait(&mut m, ms(300)).unwrap();
    // LEN short, SPEED 1.0, the loop off; each knob turned away and back.
    for (k, p) in [(0, 1023), (1, 1023), (2, 0)] {
        m.bus.knob(k, if p < 512 { 1023 } else { 0 });
        wait(&mut m, ms(150)).unwrap();
        m.bus.knob(k, p);
        wait(&mut m, ms(300)).unwrap();
    }
    m.bus.wsp.take_output();
    m.bus.button(b("1"), true);
    wait(&mut m, ms(600)).unwrap();
    m.bus.knob(2, 1023); // the loop on while the tone plays
    wait(&mut m, ms(200)).unwrap();
    m.bus.button(b("1"), false);
    wait(&mut m, ms(1000)).unwrap();
    let o = m.bus.wsp.take_output();
    // The pad stopped at 0.8 s (silent from about 0.9 s without the effect); the loop goes on.
    let held = level(&o, 52_920, 70_560);
    assert!(held > 1000.0, "1.2-1.6 s: {held}");
}

#[test]
fn voice_trans_changes_the_tone_with_formant() {
    // Session 34: Voice Trans's read phases move (its length wraps), so FORMANT changes the effect
    // sound; with sums that saturate, its phases stayed at 0 and FORMANT changed nothing.
    let Some(stock) = stock() else { return };
    let wet = |formant: u16| {
        let mut m = with_tone(&stock);
        tap(&mut m, b("FX 2")).unwrap();
        wait(&mut m, ms(300)).unwrap();
        // EFFECT LEVEL up, DIRECT LEVEL down, each turned away and back.
        for (k, p) in [(1, 1023), (2, 0)] {
            m.bus.knob(k, if p < 512 { 1023 } else { 0 });
            wait(&mut m, ms(150)).unwrap();
            m.bus.knob(k, p);
            wait(&mut m, ms(300)).unwrap();
        }
        m.bus.knob(0, if formant < 512 { 1023 } else { 0 });
        wait(&mut m, ms(150)).unwrap();
        m.bus.knob(0, formant);
        wait(&mut m, ms(400)).unwrap();
        through(&mut m, None, formant)
    };
    let (left, middle) = (wet(0), wet(512));
    let diff: Vec<[i16; 2]> = left
        .iter()
        .zip(&middle)
        .map(|(a, b)| [a[0].saturating_sub(b[0]), 0])
        .collect();
    let (l, d) = (level(&middle, 4410, 8820), level(&diff, 4410, 8820));
    assert!(l > 300.0, "the effect sound: {l}");
    assert!(
        d > l / 4.0,
        "FORMANT fully left vs 12 o'clock: difference {d}, level {l}"
    );
}

#[test]
fn voice_trans_starts_from_what_the_program_before_it_left() {
    // Session 36: what Voice Trans stores at ring word 0x04B it reads back the next sample as 0x04C;
    // once 0 it stays 0, from a positive value it holds 0x00300000. The chip held 0x00300000
    // (sessions 34, 36). The core model runs from power-on, so the data memory Voice Trans starts
    // with is what Filter+Drive (off) and 1.07's rewrite of the program left, and it lands there too.
    let Some(stock) = stock() else { return };
    let mut m = with_tone(&stock);
    tap(&mut m, b("FX 2")).unwrap();
    wait(&mut m, ms(300)).unwrap();
    let c = m.bus.wsp.effect_core().unwrap();
    // The last pass's ring address a is data word base + 1 + a: the base has moved on since.
    let ring = |a: u16| c.data[((c.base + 1 + a) & 0x1FF) as usize];
    assert_eq!((ring(0x4B), ring(0x4C)), (0x0030_0000, 0x0030_0000));
}

/// Session 40: 1.07 sets core 0's 16-bit area (its levels) through the area's register pair, and
/// the emulator keeps what the chip read there 7 s after power-on: nine words set, eight of them
/// 1.0 (0x4000) twice. Core 0's loads from it then meet no guess on the core model.
#[test]
fn core_0_area_is_set_as_on_the_chip() {
    let Some(stock) = stock() else { return };
    let mut m = power_on(&stock, None, &[]).unwrap();
    wait(&mut m, ms(7000)).unwrap();
    let area: Vec<u32> = (0x380..0x3C0).map(|i| m.bus.wsp.cores[0].word(i)).collect();
    assert_eq!(area.iter().filter(|&&w| w != 0).count(), 9, "{area:08x?}");
    assert_eq!(area.iter().filter(|&&w| w == 0x4000_4000).count(), 8, "{area:08x?}");
    let mut c = four0four_next_machine::wsp_core::Core::from_memories(&m.bus.wsp.cores[0]);
    for _ in 0..100 {
        c.run_sample();
    }
    assert!(
        !c.unmodelled().keys().any(|g| g.contains("16-bit area")),
        "{:?}",
        c.unmodelled()
    );
}
