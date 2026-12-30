//! The loop trim (`firmware/src/firmware/trim`, `docs/plans/loop-trim.md`) in the emulator: a pad cut to a number of bars
//! that 1.07 then loops without a seam, what isn't stored left alone, and the pads it won't take. On drums made here: how
//! it does on music is `firmware/src/tests/trim_measure.py`'s to say. Skipped as `render.rs` is.

#[path = "common/beats.rs"]
mod beats;
mod common;
#[path = "common/render_kit.rs"]
mod render_kit;
use beats::*;
use common::{Build, build};
use four0four_next_machine::Machine;
use four0four_next_machine::clock::ms;
use four0four_next_machine::machine::Stop;
use four0four_next_machine::operate::{display, lit, power_on, stock_import, wait};
use four0four_next_pads::Audio;
use render_kit::*;

/// The page on the pad pressed last, from the Play page.
fn cut(m: &mut Machine) {
    m.bus.knob(0, 0);
    holding(m, "FUNC", &["SUB PAD"]);
    wait(m, ms(1500)).unwrap();
    m.bus.knob(0, 1023);
    until(m, "cut", 1000);
    press(m, &["REC"]);
}
fn turn(m: &mut Machine, knob: usize, to: u16) {
    m.bus.knob(knob, to);
    wait(m, ms(300)).unwrap();
}
/// A knob turned without the page following it: CTRL 1 comes from the menu at the end of its travel.
fn turn_back(m: &mut Machine, knob: usize) {
    m.bus.button(b("FUNC"), true);
    wait(m, ms(100)).unwrap();
    turn(m, knob, 512);
    m.bus.button(b("FUNC"), false);
    wait(m, ms(100)).unwrap();
}
/// CTRL 3's place for the list's entry `i`.
fn bars(m: &mut Machine, i: u16) {
    turn(m, 2, 0);
    turn(m, 2, (i * 1024 + 512) / 13);
}

/// A record's frames: the start, the end, all of it.
fn points(r: &[u8; 32]) -> [f64; 3] {
    let at = |i: usize| f64::from(u32::from_be_bytes(r[i..i + 4].try_into().unwrap()) - 512);
    [at(8), at(12), at(4)].map(|v| v / (f64::from(r[22]) * 2.0))
}
fn bpm(r: &[u8; 32]) -> [u32; 2] {
    [24, 28].map(|i| u32::from_be_bytes(r[i..i + 4].try_into().unwrap()))
}

/// The start is on a first beat, give or take 15 ms, and the end `n` bars later, give or take 6 ms.
#[track_caller]
fn on_bars(r: &[u8; 32], n: f64) {
    let [start, end, _] = points(r);
    let bar = (start / RATE - LEAD_IN + 0.01) / (BAR / RATE);
    let off = (bar - bar.round()) * BAR / RATE;
    assert!(off.abs() < 0.015, "it starts {off} s from a first beat");
    let len = (end - start) / RATE - n * BAR / RATE;
    assert!(len.abs() < 0.006, "{n} bars are {len} s too long");
    for b in bpm(r) {
        assert!(f64::from(b).mul_add(1.0, -BPM10).abs() < 8.0, "{b} BPM");
    }
}

fn sample(m: &mut Machine, name: &str) -> Option<Vec<u8>> {
    let (bank, n) = name.split_at(1);
    let n: u32 = n.parse().unwrap();
    contents(m)
        .read_file(&format!("ROLAND/SP-404SX/SMPL/{bank}{n:07}.WAV"))
        .ok()
}
fn file(m: &mut Machine, name: &str) -> Vec<u8> {
    contents(m)
        .read_file(&format!("ROLAND/SP-404SX/SMPL/{name}"))
        .unwrap()
}

fn start(build: &Build, sounds: &[Sound]) -> Machine {
    power(build, card(build, sounds, &[]))
}

/// The pad's sound cut to 8 bars, and 1.07 loops it: what it plays a loop later is the same.
#[test]
fn a_pad_is_cut_to_its_bars_and_loops() {
    let Some(build) = build() else { return };
    let a1 = Sound {
        level: 90,
        ..Sound::new("A1", drums(38.0, 2))
    };
    let mut m = start(build, &[a1]);
    press(&mut m, &["1"]);
    wait(&mut m, ms(300)).unwrap();
    press(&mut m, &["1"]);
    let whole = sample(&mut m, "A1").unwrap();
    cut(&mut m);
    until(&mut m, "  4", 6000);
    assert!(lit(&mut m, b("1")));
    bars(&mut m, 6);
    wait(&mut m, ms(3000)).unwrap(); // all of it is read
    until(&mut m, "  8", 6000);
    // The seam: heard before it is stored.
    m.bus.wsp.take_output();
    press(&mut m, &["LOOP"]);
    wait(&mut m, ms(300)).unwrap();
    assert!(lit(&mut m, b("LOOP")));
    wait(&mut m, ms(6500)).unwrap();
    let seam = m.bus.wsp.take_output();
    press(&mut m, &["LOOP"]);
    let at = first(&seam, 0);
    let two = (2.0 * BAR / 220.0).round() as usize * 220;
    let again = (two - 440..two + 441)
        .step_by(220)
        .map(|d| alike(&seam[at..], &seam[at + d..], 44_100))
        .max();
    assert!(again >= Some(40_000), "the seam comes round: {again:?}");
    let r = record(&mut m, "A1");
    assert_eq!((r[18], points(&r)[0]), (0, 0.0), "stored before REC");
    // Stored, the audio whole.
    press(&mut m, &["REC"]);
    until(&mut m, "don", 1500);
    let r = record(&mut m, "A1");
    on_bars(&r, 8.0);
    assert_eq!((r[16], r[18], r[19]), (90, 1, 0), "level, LOOP, GATE");
    assert_eq!(sample(&mut m, "A1").as_deref(), Some(&whole[..]));
    // DEL asks; anything but DEL is no.
    wait(&mut m, ms(1200)).unwrap();
    press(&mut m, &["DEL"]);
    until(&mut m, "trc", 500);
    press(&mut m, &["CANCEL"]);
    until(&mut m, "  8", 500);
    assert_eq!(sample(&mut m, "A1").unwrap().len(), whole.len());
    press(&mut m, &["DEL", "DEL"]);
    until(&mut m, "don", 3000);
    let c = record(&mut m, "A1");
    let [from, to, _] = points(&r);
    assert_eq!(points(&c), [0.0, to - from, to - from]);
    assert_eq!((c[16], c[18], c[19], bpm(&c)), (90, 1, 0, bpm(&r)));
    let left = held(&mut m, "A1");
    let was: Vec<Frame> = Audio::from_pad_file(&whole)
        .unwrap()
        .samples()
        .as_chunks::<2>()
        .0[from as usize..to as usize]
        .to_vec();
    assert!(left == was, "what was between the points is what is left");
    // And on 1.07's own page, after a power cycle.
    close(&mut m);
    let card = m.bus.sdhi.card.take().unwrap().contents;
    let mut m = power_on(&build.update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(5000)).unwrap();
    m.bus.wsp.take_output();
    press(&mut m, &["1"]);
    let len = left.len();
    let mut out = Vec::new();
    while out.len() < len + 3 * 44_100 {
        wait(&mut m, ms(1000)).unwrap();
        out.extend(m.bus.wsp.take_output());
    }
    let at = first(&out, 0);
    let same = alike(&out[at..], &out[at + len..], 88_200);
    assert_eq!(same, 88_200, "a loop later");
}

/// Another pad, in mono, with a speed, a mute group, a pan and GATE: they stay, through the points and the cut. By MARK,
/// CTRL 1, CTRL 2 and 3 beats a bar.
#[test]
fn the_pads_settings_stay() {
    let Some(build) = build() else { return };
    let a2 = Sound {
        gate: true,
        speed: 12,
        group: 3,
        pan: -20,
        level: 100,
        ..Sound::new("A2", drums(20.0, 1))
    };
    let mut m = start(build, &[Sound::new("A1", drums(6.0, 2)), a2]);
    press(&mut m, &["1"]);
    let set = |m: &mut Machine| {
        let [s, g, p] = ["VARISPD.BIN", "MUTEGRP.BIN", "PAN.BIN"].map(|f| file(m, f));
        (s[6] as i8, g[5], p[5] as i8)
    };
    cut(&mut m);
    wait(&mut m, ms(700)).unwrap();
    press(&mut m, &["2"]);
    until(&mut m, "  8", 6000);
    bars(&mut m, 4);
    until(&mut m, "  4", 1500);
    // MARK on the third bar's first beat, heard 30 ms before the button is seen; the pad starts at the first bar's.
    m.bus.wsp.take_output();
    m.bus.button(b("2"), true);
    while m.bus.wsp.take_output().iter().all(|f| *f == [0, 0]) {
        wait(&mut m, ms(2)).unwrap();
    }
    wait(&mut m, ms(100)).unwrap();
    m.bus.button(b("2"), false);
    wait(&mut m, ms((2.0 * BAR / 44.1) as u64 - 75)).unwrap();
    press(&mut m, &["MARK"]);
    wait(&mut m, ms(200)).unwrap();
    press(&mut m, &["2"]);
    bars(&mut m, 2);
    // A bar on by CTRL 1, half a bar more by CTRL 2, stored, and back.
    turn_back(&mut m, 0);
    turn(&mut m, 0, 512 + 4 * 32 + 8);
    turn(&mut m, 1, 512 + 2 * 32 + 8);
    wait(&mut m, ms(1500)).unwrap();
    press(&mut m, &["REC"]);
    until(&mut m, "don", 1500);
    let r = record(&mut m, "A2");
    on_bars(&r, 2.5);
    assert_eq!((r[16], r[18], r[19]), (100, 1, 1), "level, LOOP, GATE");
    m.bus.button(b("FUNC"), true);
    wait(&mut m, ms(100)).unwrap();
    turn(&mut m, 2, 100);
    until(&mut m, "3-4", 500);
    m.bus.button(b("FUNC"), false);
    wait(&mut m, ms(1500)).unwrap();
    assert_eq!(record(&mut m, "A2"), r, "stored without REC");
    press(&mut m, &["REC"]);
    until(&mut m, "don", 1500);
    on_bars(&record(&mut m, "A2"), 1.5);
    press(&mut m, &["DEL", "DEL"]);
    wait(&mut m, ms(300)).unwrap();
    until(&mut m, "don", 3000);
    close(&mut m);
    wait(&mut m, ms(4000)).unwrap();
    assert_eq!(set(&mut m), (12, 3, -20), "speed, mute group, pan");
    let r = record(&mut m, "A2");
    assert_eq!((r[16], r[18], r[19]), (100, 1, 1));
    assert_eq!(record(&mut m, "A1")[18], 0, "the first pad");
}

/// CANCEL, SHIFT + SUB PAD and another pad leave what wasn't stored: at any time, also while it reads.
#[test]
fn what_is_not_stored_is_as_it_was() {
    let Some(build) = build() else { return };
    let sounds = [
        Sound::new("A1", drums(30.0, 2)),
        Sound::new("B3", drums(9.0, 1)),
    ];
    let mut m = start(build, &sounds);
    press(&mut m, &["1"]);
    let was = (file(&mut m, "PAD_INFO.BIN"), sample(&mut m, "A1"));
    for (i, after) in [60, 700, 2600, 5000].into_iter().enumerate() {
        cut(&mut m);
        wait(&mut m, ms(after)).unwrap();
        press(&mut m, &["LOOP", "MARK"]);
        bars(&mut m, i as u16 + 2);
        press(&mut m, &["TAP TEMPO"]);
        for k in 0..20 {
            m.bus.knob(1, k % 2 * 900); // more than the page can take in at once
            wait(&mut m, ms(25)).unwrap();
        }
        if i % 2 == 0 {
            press(&mut m, &["BANK B/G", "3"]);
            wait(&mut m, ms(after)).unwrap();
            press(&mut m, &["BANK A/F", "1", "DEL"]);
        }
        if i % 2 == 0 {
            close(&mut m);
        } else {
            press(&mut m, &["CANCEL"]);
            until(&mut m, "cut", 1500);
            press(&mut m, &["CANCEL"]);
            wait(&mut m, ms(500)).unwrap();
        }
    }
    assert!(was == (file(&mut m, "PAD_INFO.BIN"), sample(&mut m, "A1")));
    m.bus.wsp.take_output();
    press(&mut m, &["1"]);
    wait(&mut m, ms(2500)).unwrap();
    let loud = |v: &[Frame]| v.iter().any(|f| f[0].unsigned_abs() > 300);
    assert!(loud(&m.bus.wsp.take_output()), "1.07 plays the pad");
}

/// TAP TEMPO on a sound without a beat: the bars are the tempo's, whatever the noise does.
#[test]
fn noise_keeps_the_tempo_tapped() {
    let Some(build) = build() else { return };
    let mut x = 1u32;
    let noise: Vec<i16> = (0..26 * 44_100)
        .map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((x as i32) >> 19) as i16
        })
        .collect();
    let a1 = Sound::new("A1", Audio::from_samples(44_100, 1, &noise));
    let mut m = start(build, &[a1]);
    press(&mut m, &["1"]);
    cut(&mut m);
    until(&mut m, "---", 8000);
    wait(&mut m, ms(2000)).unwrap(); // all of it is read
    press(&mut m, &["1"]);
    let from = m.bus.now;
    for i in 1..=6 {
        let at = from + ms(i * 60_000 / 74); // 74 BPM
        let left = at - m.bus.now;
        wait(&mut m, left).unwrap();
        m.bus.button(b("TAP TEMPO"), true);
        wait(&mut m, ms(80)).unwrap();
        m.bus.button(b("TAP TEMPO"), false);
    }
    bars(&mut m, 4);
    until(&mut m, "  4", 2000);
    press(&mut m, &["REC"]);
    until(&mut m, "don", 1500);
    let r = record(&mut m, "A1");
    let [start, end, _] = points(&r);
    let len = (end - start) / RATE - 16.0 * 60.0 / 74.0;
    println!("{len} s too long, {:?} BPM", bpm(&r));
    assert!(len.abs() < 0.05, "4 bars at 74 BPM are {len} s too long");
}

/// OFF: the silence around a hit goes, nothing else; a sample of next to nothing stays on its pad.
#[test]
fn silence_goes_and_a_hit_stays() {
    let Some(build) = build() else { return };
    let hit = |lead: f64, len: f64, channels: u16| {
        let mut v = vec![0i16; (lead * RATE) as usize * usize::from(channels)];
        v.extend(sound(3, 300.0, len, channels, 12_000.0).samples());
        v.extend(vec![0i16; (0.7 * RATE) as usize * usize::from(channels)]);
        Audio::from_samples(44_100, channels, &v)
    };
    let sounds = [
        Sound::new("A1", hit(0.5, 0.4, 2)),
        Sound::new("A2", hit(0.2, 0.02, 1)),
    ];
    let mut m = start(build, &sounds);
    for (n, lead, len) in [("1", 0.5, 0.4), ("2", 0.2, 0.025)] {
        press(&mut m, &[n]);
        cut(&mut m);
        until(&mut m, "off", 2000);
        press(&mut m, &["REC"]);
        until(&mut m, "don", 1500);
        let r = record(&mut m, &format!("A{n}"));
        let [from, to, _] = points(&r).map(|v| v / RATE);
        assert!((lead - 0.02..=lead).contains(&from), "pad {n}: {from} s");
        assert!(to >= lead + len * 0.9, "pad {n}: to {to} s");
        assert!(to < lead + len + 0.05, "pad {n}: to {to} s");
        assert_eq!((r[18], bpm(&r)), (0, [1200, 1200]), "LOOP and BPM stay");
        press(&mut m, &["DEL", "DEL"]);
        wait(&mut m, ms(300)).unwrap();
        until(&mut m, "don", 3000);
        close(&mut m);
        m.bus.wsp.take_output();
        press(&mut m, &[n]);
        wait(&mut m, ms(400)).unwrap();
        let out = m.bus.wsp.take_output();
        assert!(out.iter().any(|f| f[0].unsigned_abs() > 300), "pad {n}");
    }
}

/// An AIFF sample, which 1.07 keeps as it is.
#[test]
fn an_aiff_pad() {
    let Some(build) = build() else { return };
    let f = aiff(&drums(12.0, 1));
    let mut c = card(build, &[], &[]);
    c.write_file("/ROLAND/IMPORT/A.AIF", &f).unwrap();
    let mut m = power(build, c);
    stock_import(&mut m, b("1")).unwrap();
    assert_eq!(record(&mut m, "A1")[21], 0, "not kept as AIFF");
    cut(&mut m);
    until(&mut m, "  4", 6000);
    press(&mut m, &["REC"]);
    until(&mut m, "don", 1500);
    let r = record(&mut m, "A1");
    on_bars(&r, 4.0);
    press(&mut m, &["DEL", "DEL"]);
    wait(&mut m, ms(300)).unwrap();
    until(&mut m, "don", 3000);
    let [from, to, _] = points(&r);
    let c = record(&mut m, "A1");
    assert_eq!((points(&c), c[21]), ([0.0, to - from, to - from], 0));
}

/// A protected bank, a chopped sample and an empty pad aren't taken; and a card pulled out is said.
#[test]
fn pads_it_does_not_take() {
    let Some(build) = build() else { return };
    let sounds = [
        Sound::new("A1", drums(9.0, 2)),
        Sound::new("B1", drums(9.0, 2)),
        Sound::new("C1", drums(30.0, 2)),
    ];
    let mut m = start(build, &sounds);
    // Bank B protected; pad A1 chopped in four.
    press(&mut m, &["BANK B/G"]);
    holding(&mut m, "FUNC", &["REMAIN"]);
    press(&mut m, &["REC", "BANK A/F", "1"]);
    holding(&mut m, "FUNC", &["MARK"]);
    turn(&mut m, 1, 700);
    turn(&mut m, 1, 1000);
    turn(&mut m, 2, 1023);
    let mut to = 0;
    while !display(&mut m).reads("C 4") {
        turn(&mut m, 2, to);
        to += 20;
        assert!(to < 1024, "no four slices: {}", display(&mut m));
    }
    press(&mut m, &["REC"]);
    wait(&mut m, ms(2500)).unwrap();
    let was = file(&mut m, "PAD_INFO.BIN");
    cut(&mut m);
    until(&mut m, "chp", 1000);
    until(&mut m, "a--", 2000);
    press(&mut m, &["BANK B/G", "1"]);
    until(&mut m, "prt", 500);
    press(&mut m, &["5", "REC", "LOOP", "DEL", "MARK"]);
    until(&mut m, "b--", 2000);
    assert!(was == file(&mut m, "PAD_INFO.BIN"));
    press(&mut m, &["BANK C/H", "1"]);
    until(&mut m, " 12", 9000);
    wait(&mut m, ms(1000)).unwrap();
    until(&mut m, " 12", 100); // the bars, not a percentage
    press(&mut m, &["1"]);
    m.bus.sdhi.remove().unwrap();
    until(&mut m, "ejc", 5000);
    close(&mut m);
}

/// The buttons are scanned all along while a sample is read and its beats are looked for, on a machine as slow as the SP-404A
/// proved: the page works in the timer's task, which comes before the panel's.
#[test]
fn the_buttons_answer_while_it_reads() {
    let Some(build) = build() else { return };
    let mut m = start(build, &[Sound::new("A1", drums(60.0, 2))]);
    press(&mut m, &["1"]);
    m.slowness = 130;
    cut(&mut m);
    press(&mut m, &["1"]);
    const SCAN: u32 = 0x0C0A_D538; // the panel task's look at the knobs, every 10 ms
    let end = m.bus.now + ms(6000);
    let (mut last, mut longest, mut n) = (m.bus.now, 0, 0);
    while m.bus.now < end {
        match m.run(end - m.bus.now, &[SCAN]) {
            Stop::Breakpoint(_) => {
                longest = longest.max(m.bus.now - last);
                last = m.bus.now;
                n += 1;
            }
            Stop::Limit => {}
            stop => panic!("{stop}"),
        }
    }
    let longest = longest.max(end.saturating_sub(last)) / ms(1);
    println!("{n} scans in 6 s, {longest} ms apart at most");
    assert!(longest < 60, "{longest} ms without a look at the buttons");
}

/// A pad stored in the page leaves 1.07's memory in one piece: the generator needs most of it.
#[test]
fn the_memory_stays_in_one_piece() {
    let Some(build) = build() else { return };
    let pads = ["A1", "A2", "A3", "A4", "A5"]
        .map(|p| Sound::new(p, drums(if p == "A3" { 60.0 } else { 4.0 }, 2)));
    let mut m = start(build, &pads);
    press(&mut m, &["3"]);
    let before = heap_largest(&m);
    cut(&mut m);
    wait(&mut m, ms(12_000)).unwrap();
    until(&mut m, "  4", 100);
    press(&mut m, &["REC"]);
    until(&mut m, "don", 1500);
    close(&mut m);
    wait(&mut m, ms(500)).unwrap();
    on_bars(&record(&mut m, "A3"), 4.0);
    let after = heap_largest(&m);
    println!("{before} bytes in one piece, then {after}");
    assert!(after + 4096 > before, "{before} bytes, then {after}");
    m.bus.wsp.take_output();
    press(&mut m, &["3"]);
    wait(&mut m, ms(500)).unwrap();
    let out = m.bus.wsp.take_output();
    assert!(
        out.iter().any(|f| f[0].unsigned_abs() > 300),
        "1.07 plays it"
    );
}
