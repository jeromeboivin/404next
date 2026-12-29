//! MIDI IN on Roland's 1.07 file (E8): notes play pads, MIDI clock sets the tempo, and the MIDI
//! SYNC setting can turn clock off. Skipped when `official/` does not hold the stock file.

use std::path::Path;
use std::sync::{Mutex, OnceLock};

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::midi::{self, CLOCK, note_off, note_on};
use four0four_next_machine::operate::{format_card, lit, power_on, stock_import, tap, wait, watch};
use four0four_next_machine::panel::{Button, button};

/// Where 1.07 keeps the tempo, in hundredths of a BPM.
const TEMPO: u32 = 0x0CDA_A510;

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

/// Half a second of a 440 Hz tone, 44.1 kHz 16-bit mono.
fn tone() -> Vec<u8> {
    let n = 22_050u32;
    let mut w = b"RIFF".to_vec();
    w.extend_from_slice(&(36 + 2 * n).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    for v in [16u32, 1 | 1 << 16, 44_100, 88_200, 2 | 16 << 16] {
        w.extend_from_slice(&v.to_le_bytes());
    }
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(2 * n).to_le_bytes());
    for i in 0..n {
        let v = (f64::from(i) * 440.0 * std::f64::consts::TAU / 44_100.0).sin() * 8000.0;
        w.extend_from_slice(&(v as i16).to_le_bytes());
    }
    w
}

/// 1.07 on the Play page with the tone on pad A1, imported with the stock import. Made once.
fn with_sample(stock: &[u8]) -> Machine {
    static M: OnceLock<Mutex<Machine>> = OnceLock::new();
    M.get_or_init(|| {
        let mut card = format_card(stock, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
        card.write_file("/ROLAND/IMPORT/TONE.WAV", &tone()).unwrap();
        let mut m = power_on(stock, Some(card), &[]).unwrap();
        wait(&mut m, ms(3200)).unwrap();
        stock_import(&mut m, b("1")).unwrap();
        Mutex::new(m)
    })
    .lock()
    .unwrap()
    .clone()
}

fn tempo(m: &Machine) -> u32 {
    m.bus.peek(TEMPO, 2).unwrap()
}

/// A Standard MIDI File with `beats` beats of MIDI clock at `bpm` (24 a beat).
fn clock_file(bpm: u32, beats: u32) -> Vec<u8> {
    let mut track = vec![0x00, 0xFF, 0x51, 3];
    track.extend_from_slice(&(60_000_000 / bpm).to_be_bytes()[1..]);
    for _ in 0..24 * beats {
        track.extend_from_slice(&[4, CLOCK]); // 96 ticks a beat
    }
    track.extend_from_slice(&[0x00, 0xFF, 0x2F, 0]);
    let mut f = b"MThd".to_vec();
    f.extend_from_slice(&[0, 0, 0, 6, 0, 0, 0, 1, 0, 96]);
    f.extend_from_slice(b"MTrk");
    f.extend_from_slice(&(track.len() as u32).to_be_bytes());
    f.extend_from_slice(&track);
    f
}

#[test]
fn notes_on_channel_1_play_bank_a() {
    let Some(stock) = stock() else { return };
    let mut m = with_sample(&stock);
    assert!(!lit(&mut m, b("1")));
    // Note 48 is pad A2, which is empty.
    m.bus.midi_in(&note_on(1, 48, 100));
    wait(&mut m, ms(60)).unwrap();
    assert!(!lit(&mut m, b("1")));
    m.bus.midi_in(&note_off(1, 48));
    // Note 47 on channel 2 is pad F1: still not A1.
    m.bus.midi_in(&note_on(2, 47, 100));
    wait(&mut m, ms(60)).unwrap();
    assert!(!lit(&mut m, b("1")));
    m.bus.midi_in(&note_off(2, 47));
    // Note 47 on channel 1 plays pad A1.
    m.bus.midi_in(&note_on(1, 47, 100));
    wait(&mut m, ms(60)).unwrap();
    assert!(lit(&mut m, b("1")));
    // Five messages, three bytes each, all through the FIFO.
    assert_eq!((m.bus.scif.received, m.bus.scif.overruns), (15, 0));
}

/// The manual gives note 46 to the external source.
#[test]
fn note_46_switches_ext_source_on() {
    let Some(stock) = stock() else { return };
    let mut m = with_sample(&stock);
    assert!(!lit(&mut m, b("EXT SOURCE")));
    m.bus.midi_in(&note_on(1, 46, 100));
    wait(&mut m, ms(60)).unwrap();
    assert!(lit(&mut m, b("EXT SOURCE")));
}

#[test]
fn midi_clock_from_a_file_sets_the_tempo() {
    let Some(stock) = stock() else { return };
    let mut m = with_sample(&stock);
    assert_eq!(tempo(&m), 10_200);
    let events = midi::read_file(&clock_file(150, 8)).unwrap();
    let now = m.bus.now;
    midi::schedule(&mut m.bus, &events, now);
    wait(&mut m, ms(3300)).unwrap();
    assert_eq!(tempo(&m), 15_000);

    let mut m = with_sample(&stock);
    let events = midi::read_file(&clock_file(90, 8)).unwrap();
    let now = m.bus.now;
    midi::schedule(&mut m.bus, &events, now);
    wait(&mut m, ms(5400)).unwrap();
    // 1.07 measures the clock in whole milliseconds.
    assert!((8_950..=9_050).contains(&tempo(&m)), "{}", tempo(&m));
}

#[test]
fn midi_sync_off_ignores_clock() {
    let Some(stock) = stock() else { return };
    let mut m = with_sample(&stock);
    m.bus.button(b("FUNC"), true);
    wait(&mut m, ms(100)).unwrap();
    tap(&mut m, b("10")).unwrap();
    m.bus.button(b("FUNC"), false);
    let mut seen = watch(&mut m, ms(200)).unwrap();
    for position in [600, 1023] {
        m.bus.knob(2, position);
        seen.extend(watch(&mut m, ms(200)).unwrap());
    }
    tap(&mut m, b("REC")).unwrap();
    let texts: Vec<_> = seen.iter().map(ToString::to_string).collect();
    assert!(seen.iter().any(|d| d.reads("AUt")), "{texts:?}");
    assert!(seen.iter().any(|d| d.reads("tMP")), "{texts:?}");
    assert!(seen.iter().any(|d| d.reads("oFF")), "{texts:?}");
    let events = midi::read_file(&clock_file(150, 8)).unwrap();
    let now = m.bus.now;
    midi::schedule(&mut m.bus, &events, now);
    wait(&mut m, ms(3300)).unwrap();
    assert_eq!(tempo(&m), 10_200);
}
