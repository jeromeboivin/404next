//! What the pattern render's tests play and render: pads with every setting a voice has, and patterns that use them.
#![allow(dead_code)] // each test file uses a part of it

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{display, format_card, lit, power_on, tap, wait, watch};
use four0four_next_machine::panel::{Button, Display, button};
use four0four_next_pads::pattern::{Pattern, parse_hit, pattern_path};
use four0four_next_pads::{Audio, PadId, Pads};

use super::common::Build;

pub type Frame = [i16; 2];
/// The tempo everything is played and rendered at, unless a test says so.
pub const BPM: u32 = 120;
/// Frames in a beat at that tempo.
pub const BEAT: usize = 22_050;

const PAD_INFO: &str = "ROLAND/SP-404SX/SMPL/PAD_INFO.BIN";

pub fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

pub fn pad(name: &str) -> PadId {
    let (bank, n) = name.split_at(1);
    PadId::new(bank.chars().next().unwrap(), n.parse().unwrap()).unwrap()
}

/// Noise through a one-pole low-pass, on a sine: no stretch of it is like another, so two recordings of it can be lined
/// up. It is over at its end, so nothing clicks there.
pub fn sound(seed: u32, hz: f64, seconds: f64, channels: u16, peak: f64) -> Audio {
    let mut x = seed.wrapping_mul(2_654_435_761);
    let mut low = [0.0f64; 2];
    let frames = (seconds * 44_100.0) as usize;
    let mut v = Vec::with_capacity(frames * usize::from(channels));
    for i in 0..frames {
        let t = i as f64 / 44_100.0;
        let e = ((seconds - t) * 100.0).min(1.0);
        for (c, low) in low.iter_mut().enumerate().take(usize::from(channels)) {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = f64::from(x >> 8) / f64::from(1u32 << 24) * 2.0 - 1.0;
            *low += (noise - *low) * 0.2;
            let tone = (t * hz * (1.0 + 0.5 * c as f64) * std::f64::consts::TAU).sin();
            v.push(((*low * 0.8 + tone * 0.2) * e * peak) as i16);
        }
    }
    Audio::from_samples(44_100, channels, &v)
}

/// The fork's fingerprint of the sample on a pad (`pad_fp`, `firmware/src/firmware/core/store.c`), from its record.
pub fn fingerprint(r: &[u8]) -> u8 {
    let end = u32::from_be_bytes([r[4], r[5], r[6], r[7]]);
    let h = end
        ^ (end >> 8)
        ^ (end >> 16)
        ^ (end >> 24)
        ^ (u32::from(r[21]) << 3)
        ^ (u32::from(r[22]) << 5);
    if end <= 512 { 0 } else { (h as u8).max(1) }
}

/// A pad of the kit: its sound, then what its record and the fork's files say of it.
#[derive(Clone)]
pub struct Sound<'a> {
    pub pad: &'a str,
    pub audio: Audio,
    pub gate: bool,
    pub looped: bool,
    pub reverse: bool,
    pub level: u8,
    /// Time Modify to this tempo, x 10; the sample's own is 120.
    pub modify: Option<u32>,
    pub speed: i8,
    pub group: u8,
    pub pan: i8,
}

impl<'a> Sound<'a> {
    pub fn new(pad: &'a str, audio: Audio) -> Sound<'a> {
        Sound {
            pad,
            audio,
            gate: false,
            looped: false,
            reverse: false,
            level: 127,
            modify: None,
            speed: 0,
            group: 0,
            pan: 0,
        }
    }
}

/// A card with these sounds, and patterns A1, A2 … of these bars and hits (as a session writes them).
pub fn card(build: &Build, sounds: &[Sound], patterns: &[(u16, &[&str])]) -> Card {
    card_of(build, DEFAULT_SIZE, sounds, patterns)
}

/// The same, of this size.
pub fn card_of(build: &Build, size: u64, sounds: &[Sound], patterns: &[(u16, &[&str])]) -> Card {
    let mut card = format_card(&build.update, Card::formatted_on_pc(size).unwrap()).unwrap();
    build.install(&mut card);
    let mut pads = Pads::open(&mut card).unwrap();
    for s in sounds {
        pads.import(pad(s.pad), &s.audio).unwrap();
    }
    drop(pads);
    let mut info = card.read_file(PAD_INFO).unwrap();
    let mut speeds = [b"VSP1".as_slice(), &[0; 240]].concat();
    let mut groups = [b"MUT1".as_slice(), &[0; 240]].concat();
    let mut pans = [b"PAN1".as_slice(), &[0; 240]].concat();
    for s in sounds {
        let n = pad(s.pad).index();
        let r = &mut info[n * 32..][..32];
        r[16] = s.level;
        r[18] = s.looped.into();
        r[19] = s.gate.into();
        r[20] = s.reverse.into();
        r[24..28].copy_from_slice(&1200u32.to_be_bytes());
        if let Some(bpm) = s.modify {
            r[23] = 2;
            r[28..32].copy_from_slice(&bpm.to_be_bytes());
        }
        let print = fingerprint(r);
        speeds[4 + n * 2] = s.speed as u8;
        speeds[5 + n * 2] = print;
        groups[4 + n] = s.group;
        groups[124 + n] = print;
        pans[4 + n] = s.pan as u8;
        pans[124 + n] = print;
    }
    card.write_file(PAD_INFO, &info).unwrap();
    for (name, bytes) in [
        ("VARISPD.BIN", speeds),
        ("MUTEGRP.BIN", groups),
        ("PAN.BIN", pans),
    ] {
        card.write_file(&format!("ROLAND/SP-404SX/SMPL/{name}"), &bytes)
            .unwrap();
    }
    if !patterns.is_empty() {
        card.create_dir("/ROLAND/SP-404SX/PTN").unwrap();
    }
    for (i, (bars, hits)) in patterns.iter().enumerate() {
        let mut p = Pattern::new(*bars);
        p.hits = hits.iter().map(|h| parse_hit(h).unwrap().0).collect();
        let path = pattern_path(PadId::from_index(i).unwrap());
        card.write_file(&path, &p.encode().unwrap()).unwrap();
    }
    card
}

/// Pattern `n` of bank A as these records, end and trailer included: for the notes a session's codec doesn't know.
pub fn put_records(card: &mut Card, n: u8, records: &[[u8; 8]]) {
    card.create_dir("/ROLAND/SP-404SX/PTN").unwrap();
    let path = pattern_path(PadId::new('A', n).unwrap());
    card.write_file(&path, &records.concat()).unwrap();
}

/// On the Play page, effects off, the sequencer at [`BPM`].
pub fn power(build: &Build, card: Card) -> Machine {
    let mut m = power_on(&build.update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(5000)).unwrap();
    set_tempo(&mut m, BPM * 100);
    m
}

/// The pattern's tempo, in hundredths, where 1.07 keeps it (docs/firmware/patterns.md).
pub fn set_tempo(m: &mut Machine, bpm100: u32) {
    let block = m.bus.peek(0x0C13_B230, 4).unwrap();
    m.bus.write(block + 6, 2, bpm100);
    m.bus.write(0x0CDA_A510, 2, bpm100);
}
pub fn tempo(m: &Machine) -> (u32, u32) {
    let block = m.bus.peek(0x0C13_B230, 4).unwrap();
    (
        m.bus.peek(block + 6, 2).unwrap(),
        m.bus.peek(0x0CDA_A510, 2).unwrap(),
    )
}

pub fn press(m: &mut Machine, names: &[&str]) {
    for n in names {
        tap(m, b(n)).unwrap();
    }
}

pub fn holding(m: &mut Machine, held: &str, names: &[&str]) {
    m.bus.button(b(held), true);
    wait(m, ms(150)).unwrap();
    press(m, names);
    m.bus.button(b(held), false);
    wait(m, ms(150)).unwrap();
}

/// A letter has one shape only, big or small.
fn shows(d: &Display, text: &str) -> bool {
    d.to_string().eq_ignore_ascii_case(text)
}

/// Waits until the display shows `text`, up to `within` ms.
#[track_caller]
pub fn until(m: &mut Machine, text: &str, within: u64) {
    let mut seen = Vec::new();
    for _ in 0..within / 100 {
        seen.extend(watch(m, ms(100)).unwrap());
        if shows(seen.last().unwrap(), text) {
            return;
        }
    }
    seen.dedup();
    let seen: Vec<String> = seen.iter().map(ToString::to_string).collect();
    panic!("no {text:?}: {seen:?}");
}

/// Pattern `n` of bank A (1 to 12), as 1.07 plays it from the Play page's pattern mode: the dry output of `seconds`.
pub fn played(m: &mut Machine, n: u8, seconds: f64) -> Vec<Frame> {
    press(m, &["PATTERN SELECT"]);
    wait(m, ms(500)).unwrap();
    m.bus.wsp.take_output();
    press(m, &[&n.to_string()]);
    wait(m, ms((seconds * 1000.0) as u64)).unwrap();
    let out = m.bus.wsp.take_output();
    press(m, &[&n.to_string(), "PATTERN SELECT"]);
    wait(m, ms(800)).unwrap();
    out
}

/// The render's page, from the Play page.
pub fn open(m: &mut Machine) {
    m.bus.knob(0, 0);
    holding(m, "FUNC", &["SUB PAD"]);
    wait(m, ms(1500)).unwrap();
    m.bus.knob(0, 767);
    until(m, "rnd", 1000);
    press(m, &["REC"]);
    wait(m, ms(300)).unwrap();
}

/// Out of the page and the menu.
pub fn close(m: &mut Machine) {
    holding(m, "FUNC", &["SUB PAD"]);
    wait(m, ms(500)).unwrap();
    press(m, &["CANCEL"]);
    wait(m, ms(500)).unwrap();
}

/// CTRL 1's place for these passes.
fn place(passes: u32) -> u16 {
    [64, 320, 576, 1000][passes.trailing_zeros() as usize]
}

/// Up to the last REC: pattern `n` of bank A, this many passes, onto pad `to`.
pub fn ready(m: &mut Machine, n: u8, passes: u32, mono: bool, to: &str) {
    open(m);
    press(m, &[&n.to_string()]);
    m.bus.knob(0, 500);
    wait(m, ms(200)).unwrap();
    m.bus.knob(0, place(passes));
    until(m, &format!("P {passes}"), 1000);
    if mono {
        press(m, &["STEREO"]);
        wait(m, ms(150)).unwrap();
    }
    assert_eq!(lit(m, b("STEREO")), !mono);
    press(m, &["REC"]);
    wait(m, ms(150)).unwrap();
    choose(m, to);
}

/// The destination: a pad that is empty.
pub fn choose(m: &mut Machine, to: &str) {
    let id = pad(to);
    let bank = id.index() / 12;
    let name = ["BANK A/F", "BANK B/G", "BANK C/H", "BANK D/I", "BANK E/J"][bank % 5];
    let letter = (b'A' + bank as u8) as char;
    for _ in 0..3 {
        if shows(&display(m), &format!("{letter}--")) {
            break;
        }
        press(m, &[name]);
        wait(m, ms(200)).unwrap();
    }
    press(m, &[&to[1..]]);
    until(m, &format!("{letter}{:2}", id.index() % 12 + 1), 1000);
}

/// Pattern `n` of bank A rendered onto pad `to`, from the Play page and back there. What the pad holds.
pub fn rendered(m: &mut Machine, n: u8, passes: u32, to: &str) -> Vec<Frame> {
    ready(m, n, passes, false, to);
    press(m, &["REC"]);
    until(m, "don", 20_000);
    close(m);
    held(m, to)
}

pub fn contents(m: &mut Machine) -> &mut Card {
    &mut m.bus.sdhi.card.as_mut().unwrap().contents
}

/// The stereo sample on a pad, from the card.
pub fn held(m: &mut Machine, to: &str) -> Vec<Frame> {
    let a = Pads::open(contents(m)).unwrap().sample(pad(to)).unwrap();
    assert_eq!((a.rate, a.channels, a.bits), (44_100, 2, 16));
    a.samples().as_chunks::<2>().0.to_vec()
}

/// A pad's record.
pub fn record(m: &mut Machine, name: &str) -> [u8; 32] {
    let info = contents(m).read_file(PAD_INFO).unwrap();
    info[pad(name).index() * 32..][..32].try_into().unwrap()
}

/// Where the first sound is from `at` on.
#[track_caller]
pub fn first(v: &[Frame], at: usize) -> usize {
    let n = v[at..].iter().position(|f| *f != [0, 0]);
    at + n.unwrap_or_else(|| panic!("silence from {at}"))
}

/// The frame where `v` stops matching `w`, or `n`.
pub fn alike(v: &[Frame], w: &[Frame], n: usize) -> usize {
    (0..n)
        .find(|&i| v.get(i).is_none_or(|f| w.get(i) != Some(f)))
        .unwrap_or(n)
}

/// Pad A1 cut into `n` slices, from the menu of pad `on`.
pub fn chop(m: &mut Machine, on: &str, n: u8) {
    press(m, &[on]);
    holding(m, "FUNC", &["MARK"]);
    for to in [700, 1000] {
        m.bus.knob(1, to);
        wait(m, ms(200)).unwrap();
    }
    m.bus.knob(2, 1023);
    wait(m, ms(200)).unwrap();
    let mut to = 0;
    loop {
        m.bus.knob(2, to);
        wait(m, ms(100)).unwrap();
        if display(m).reads(&format!("C{n:2}")) {
            break;
        }
        to += 20;
        assert!(to < 1024, "no {n} slices: {}", display(m));
    }
    press(m, &["REC"]);
    wait(m, ms(2500)).unwrap();
}

/// Bytes free in 1.07's heap, whose allocator counts them by 8.
pub fn heap_free(m: &Machine) -> u32 {
    m.bus.peek(0x0C13_DE34, 4).unwrap() * 8
}

/// The largest piece of it: the free blocks are a ring, each with the address of the next and its own size.
pub fn heap_largest(m: &Machine) -> u32 {
    let word = |at| m.bus.peek(at, 4).unwrap();
    let first = word(0x0C13_8F48);
    let (mut at, mut most) = (first, 0);
    for _ in 0..10_000 {
        most = most.max(word(at + 4) * 8);
        at = word(at);
        if at == first {
            return most;
        }
    }
    panic!("the free blocks don't come round");
}

/// The names in the samples' folder.
pub fn smpl(m: &mut Machine) -> Vec<String> {
    let list = contents(m).list("ROLAND/SP-404SX/SMPL").unwrap();
    list.into_iter().map(|(name, _)| name).collect()
}

/// Nothing of a render that didn't finish: no file of the pad's, no temporary one, an empty record.
#[track_caller]
pub fn nothing_on(m: &mut Machine, to: &str) {
    let names = smpl(m);
    let file = format!("{}00000{:02}.", &to[..1], to[1..].parse::<u32>().unwrap());
    assert!(
        !names
            .iter()
            .any(|n| n.starts_with(&file) || n.contains("RENDER")),
        "{names:?}"
    );
    let r = record(m, to);
    assert_eq!(&r[..16], &[0, 0, 2, 0].repeat(4), "{r:?}");
}
