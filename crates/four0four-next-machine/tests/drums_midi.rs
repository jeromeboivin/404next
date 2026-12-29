//! The drums and their bass played by MIDI (`firmware/src/firmware/drums/midi.h`, `mpage.h`): notes, knobs, the pattern's
//! number, the clock with START, STOP and CONTINUE, what goes on once their page is closed, and what is written of it. How
//! the bytes are read and the clock followed is tested on the computer (`firmware/src/tests/test_midi.c`). Skipped as
//! `drums.rs` is.

use four0four_next_machine::Machine;
use four0four_next_machine::clock::ms;
use four0four_next_machine::midi::{CLOCK, CONTINUE, START, STOP, note_off, note_on};
use four0four_next_machine::operate::{display, lit, tap, wait, watch};

mod common;
use common::drums::*;

const DRUMS: &str = "/404NEXT/DRUMS.BIN";
const BASS: &str = "/404NEXT/BASS.BIN";
/// In `DRUMS.BIN`: the patterns, each sound's pitch and morph, then tempo, swing, level, following.
const PATTERNS: usize = 4 + 16 * 84;
const KNOBS: usize = PATTERNS + 16 * 226;
const LINES: usize = 4 + 16 * 12;
const LINE: usize = 68;
/// The drums' channel and the bass's, from the start.
const D: u8 = 10;
const S: u8 = 11;
/// 1.07's MIDI SYNC, 52 bytes into the block this points to: 0 AUt, 1 tMP, 2 oFF.
const BLOCK: u32 = 0x0C13_B230;
const FRAME: f64 = 44_100.0;

fn cc(channel: u8, n: u8, v: u8) -> [u8; 3] {
    [0xB0 | (channel - 1), n, v]
}
fn bend(channel: u8, v: u16) -> [u8; 3] {
    [0xE0 | (channel - 1), (v & 127) as u8, (v >> 7) as u8]
}
fn program(channel: u8, n: u8) -> [u8; 2] {
    [0xC0 | (channel - 1), n - 1]
}
fn sync(m: &mut Machine, mode: u32) {
    let block = m.bus.peek(BLOCK, 4).unwrap();
    m.bus.write(block + 52, 2, mode);
}
/// `n` clocks at `bpm`, the first now; how long they take.
fn clocks(m: &mut Machine, bpm: f64, n: u32) -> u64 {
    clocks_and(m, bpm, n, &[])
}
/// `n` clocks at `bpm` from now, and `more` among them at its times: what is queued goes out in the order it is queued.
fn clocks_and(m: &mut Machine, bpm: f64, n: u32, more: &[(u64, Vec<u8>)]) -> u64 {
    let every = ms(1000) as f64 * 60.0 / bpm / 24.0;
    let t = m.bus.now;
    let mut all: Vec<(u64, Vec<u8>)> = (0..n)
        .map(|i| ((every * f64::from(i)) as u64, vec![CLOCK]))
        .chain(more.iter().cloned())
        .collect();
    all.sort_by_key(|e| e.0);
    for (at, bytes) in all {
        m.bus.midi_in_at(t + at, &bytes);
    }
    (every * f64::from(n)) as u64
}
fn heard(m: &mut Machine, t: u64) -> Vec<i32> {
    m.bus.wsp.take_output();
    wait(m, t).unwrap();
    let o = m.bus.wsp.take_output();
    o.iter().map(|f| i32::from(f[0])).collect()
}
fn peak(o: &[i32]) -> i32 {
    o.iter().map(|s| s.abs()).max().unwrap_or(0)
}
fn rms(o: &[i32]) -> f64 {
    (o.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / o.len() as f64).sqrt()
}
/// Where it goes from silence (5 ms of it) to sound, in ms.
fn onsets(o: &[i32]) -> Vec<f64> {
    let (mut v, mut quiet) = (Vec::new(), 1000);
    for (i, s) in o.iter().enumerate() {
        if s.abs() > 40 {
            if quiet > 220 {
                v.push(i as f64 / 44.1);
            }
            quiet = 0;
        } else {
            quiet += 1;
        }
    }
    v
}
/// The pitch of a plain wave, by its passages through 0 going up.
fn pitch(o: &[i32]) -> f64 {
    let at: Vec<f64> = o
        .windows(2)
        .enumerate()
        .filter(|(_, w)| w[0] < 0 && w[1] >= 0)
        .map(|(i, w)| i as f64 + f64::from(-w[0]) / f64::from(w[1] - w[0]))
        .collect();
    FRAME * (at.len() - 1) as f64 / (at[at.len() - 1] - at[0])
}
fn semitones(a: f64, b: f64) -> f64 {
    12.0 * (b / a).log2()
}
fn saved(m: &mut Machine, file: &str) -> Vec<u8> {
    wait(m, ms(1500)).unwrap();
    read_card(m, file)
}

/// The files a machine writes at first: the original sounds, no bass; every pattern empty but for what `f` puts in.
/// The bass's sound is the clean sub.
fn files(f: impl Fn(&mut [u8], &mut [u8])) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut m = machine(None)?;
    open(&mut m);
    turn(&mut m, 2, 800);
    tap(&mut m, b("LO-FI")).unwrap();
    wait(&mut m, ms(150)).unwrap();
    turn(&mut m, 2, 300);
    turn(&mut m, 2, 800);
    let mut bass = saved(&mut m, BASS);
    let mut drums = read_card(&mut m, DRUMS);
    drums[PATTERNS..KNOBS].fill(0);
    for l in 0..16 {
        bass[LINES + l * LINE + 64] = 0;
    }
    f(&mut drums, &mut bass);
    Some((drums, bass))
}
fn on(files: &(Vec<u8>, Vec<u8>)) -> Machine {
    let mut m = machine_with(&[("DRUMS.BIN", &files.0), ("BASS.BIN", &files.1)]).unwrap();
    open(&mut m);
    wait(&mut m, ms(3500)).unwrap(); // the drums' loops of noise
    m
}
/// Opens the drums again: the menu is where it was left.
fn reopen(m: &mut Machine) {
    with(m, "FUNC", &["SUB PAD"]);
    let seen = watch(m, ms(1500)).unwrap();
    assert!(seen.iter().any(|d| d.reads("drU")), "no menu: {seen:?}");
    tap(m, b("REC")).unwrap();
    let seen = watch(m, ms(500)).unwrap();
    assert!(seen.iter().any(|d| d.reads("P 1")), "no drums: {seen:?}");
}
/// The clave, sound 8, on these steps of pattern `n`.
fn clave(drums: &mut [u8], n: usize, steps: &[usize]) {
    for s in steps {
        drums[PATTERNS + (n - 1) * 226 + 3 * 48 + s] = 0x11;
    }
}

#[test]
fn notes_play_the_drums() {
    let Some(files) = files(|_, _| ()) else {
        return;
    };
    let m = on(&files);
    // As the key does, at a key's velocity; softer; the first and the last, and none beside them.
    let play = |bytes: &[u8]| {
        let mut m = m.clone();
        m.bus.midi_in(bytes);
        heard(&mut m, ms(400))
    };
    let mut k = m.clone();
    k.bus.button(b("1"), true);
    let key = heard(&mut k, ms(400));
    let note = play(&note_on(D, 36, 64));
    assert!((rms(&key) / rms(&note) - 1.0).abs() < 0.02);
    assert!(rms(&play(&note_on(D, 36, 20))) < 0.7 * rms(&note));
    assert!(peak(&play(&note_on(D, 51, 100))) > 100);
    for bytes in [
        note_on(D, 35, 100),
        note_on(D, 52, 100),
        note_off(D, 36),
        note_on(D, 36, 0),
        note_on(3, 36, 100),
    ] {
        assert_eq!(peak(&play(&bytes)), 0, "{bytes:?}");
    }
    // Not once the page is closed, but again when it is back.
    let mut m = m.clone();
    close(&mut m);
    m.bus.midi_in(&note_on(D, 36, 100));
    assert_eq!(peak(&heard(&mut m, ms(300))), 0);
    reopen(&mut m);
    m.bus.midi_in(&note_on(D, 36, 100));
    assert!(peak(&heard(&mut m, ms(300))) > 100);
}

#[test]
fn a_keyboard_plays_the_bass() {
    let Some(files) = files(|_, _| ()) else {
        return;
    };
    let mut m = on(&files);
    // C2, held, then let go.
    m.bus.midi_in(&note_on(S, 36, 80));
    wait(&mut m, ms(60)).unwrap();
    let c = pitch(&heard(&mut m, ms(200)));
    assert!(semitones(65.41, c).abs() < 0.1, "{c} Hz");
    // Pitch bend: two semitones, each way, and back.
    for (v, want) in [(16383, 2.0), (0, -2.0), (12288, 1.0), (8192, 0.0)] {
        m.bus.midi_in(&bend(S, v));
        wait(&mut m, ms(50)).unwrap();
        let p = pitch(&heard(&mut m, ms(200)));
        assert!(
            (semitones(c, p) - want).abs() < 0.1,
            "bend {v}: {}",
            semitones(c, p)
        );
        m.bus.midi_in(&note_on(S, 36, 80)); // the sub fades away while it is held
        wait(&mut m, ms(50)).unwrap();
    }
    // Another over it, then back to the first.
    m.bus.midi_in(&note_on(S, 43, 80));
    wait(&mut m, ms(500)).unwrap();
    let g = pitch(&heard(&mut m, ms(150)));
    assert!((semitones(c, g) - 7.0).abs() < 0.1, "{g} Hz");
    m.bus.midi_in(&note_off(S, 43));
    wait(&mut m, ms(500)).unwrap();
    let p = pitch(&heard(&mut m, ms(150)));
    assert!(semitones(c, p).abs() < 0.1, "{p} Hz");
    m.bus.midi_in(&note_off(S, 36));
    wait(&mut m, ms(700)).unwrap();
    assert_eq!(peak(&heard(&mut m, ms(100))), 0);
    // Too high and too low: by octaves.
    for (n, want) in [(84, 60), (0, 12)] {
        let mut m = m.clone();
        m.bus.midi_in(&note_on(S, n, 80));
        wait(&mut m, ms(40)).unwrap();
        let p = pitch(&heard(&mut m, ms(250)));
        let want = 440.0 * 2f64.powf((f64::from(want) - 69.0) / 12.0);
        assert!(semitones(want, p).abs() < 0.2, "{n}: {p} Hz");
    }
    // A keyboard's Gate: the note lasts as long as the sender holds it.
    let long = |held: u64| {
        let mut m = m.clone();
        let t = m.bus.now;
        m.bus.midi_in_at(t, &note_on(S, 36, 80));
        m.bus.midi_in_at(t + ms(held), &note_off(S, 36));
        let o = heard(&mut m, ms(900));
        o.iter().rposition(|s| s.abs() > 200).unwrap() as f64 / 44.1
    };
    let (short, more) = (long(40), long(300));
    assert!(short < 200.0 && more - short > 150.0, "{short} {more}");
    // Closing the page lets go of a note, and of a bend nobody will take back.
    m.bus.midi_in(&bend(S, 16383));
    m.bus.midi_in(&note_on(S, 36, 80));
    wait(&mut m, ms(100)).unwrap();
    close(&mut m);
    wait(&mut m, ms(700)).unwrap();
    assert_eq!(peak(&heard(&mut m, ms(100))), 0);
    reopen(&mut m);
    m.bus.midi_in(&note_on(S, 36, 80));
    wait(&mut m, ms(60)).unwrap();
    let p = pitch(&heard(&mut m, ms(200)));
    assert!(semitones(c, p).abs() < 0.1, "{p} Hz");
}

/// How much of it is above a few hundred Hz.
fn bright(o: &[i32]) -> f64 {
    let d: Vec<i32> = o.windows(2).map(|w| w[1] - w[0]).collect();
    rms(&d) / rms(o)
}

#[test]
fn control_changes_turn_the_knobs() {
    let Some(files) = files(|_, bass| {
        bass[LINES + 64] = 13; // ELC, a saw
    }) else {
        return;
    };
    let mut m = on(&files);
    let note = |m: &Machine| {
        let mut m = m.clone();
        m.bus.midi_in(&note_on(S, 33, 80));
        wait(&mut m, ms(20)).unwrap();
        heard(&mut m, ms(200))
    };
    m.bus.midi_in(&cc(S, 74, 20));
    m.bus.midi_in(&cc(S, 76, 0));
    wait(&mut m, ms(200)).unwrap();
    let dark = bright(&note(&m));
    // The modulation opens the filter, without a change to the sound.
    m.bus.midi_in(&cc(S, 1, 127));
    wait(&mut m, ms(200)).unwrap();
    let open = bright(&note(&m));
    assert!(open > 2.0 * dark, "{dark} {open}");
    m.bus.midi_in(&cc(S, 1, 0));
    wait(&mut m, ms(200)).unwrap();
    assert!((bright(&note(&m)) / dark - 1.0).abs() < 0.05);
    m.bus.midi_in(&cc(S, 74, 100));
    wait(&mut m, ms(200)).unwrap();
    assert!(bright(&note(&m)) > 2.0 * dark);
    // The rest, where the page's own knobs put it; one nobody has is left alone.
    for (n, v) in [
        (71, 33),
        (75, 44),
        (77, 55),
        (5, 66),
        (78, 77),
        (79, 88),
        (7, 99),
        (20, 1),
    ] {
        m.bus.midi_in(&cc(S, n, v));
    }
    for (n, v) in [(7, 90), (16, 0), (31, 127), (102, 127), (117, 64), (74, 3)] {
        m.bus.midi_in(&cc(D, n, v));
    }
    let bass = saved(&mut m, BASS);
    let drums = read_card(&mut m, DRUMS);
    let mut set = files.1[4 + 13 * 12..][..12].to_vec();
    // SUB, CUT, RES, ENV, DEC, GLIDE, ACC, DRIVE
    set[3..11].copy_from_slice(&[88, 100, 33, 0, 44, 66, 77, 55]);
    assert_eq!(bass[4 + 13 * 12..][..12], set);
    assert_eq!(bass[LINES + 16 * LINE], 99);
    assert_eq!(bass[LINES..][..LINE], files.1[LINES..][..LINE]);
    assert_eq!(drums[KNOBS + 34], 90, "the level");
    let mut knobs = files.0[KNOBS..][..32].to_vec();
    (knobs[0], knobs[1], knobs[30], knobs[31]) = (0, 255, 255, 129);
    assert_eq!(drums[KNOBS..][..32], knobs);
}

#[test]
fn the_clock_leads() {
    // A clave on every beat, and in pattern 5 on every step.
    let Some(files) = files(|drums, _| {
        clave(drums, 1, &[0, 4, 8, 12]);
        clave(drums, 5, &(0..16).collect::<Vec<_>>());
    }) else {
        return;
    };
    let m = on(&files);
    // The clock alone starts nothing; the light says it is there.
    let mut quiet = m.clone();
    clocks(&mut quiet, 150.0, 40);
    assert_eq!(peak(&heard(&mut quiet, ms(600))), 0);
    for bpm in [90.0, 150.0] {
        let mut m = m.clone();
        let beat = 60_000.0 / bpm;
        m.bus.midi_in(&[START]);
        let t = clocks(&mut m, bpm, 24 * 6);
        let o = heard(&mut m, t);
        let on = onsets(&o);
        assert_eq!(on.len(), 6, "{bpm}: {on:?}");
        let first = on[0];
        assert!(first < 12.0, "{bpm}: the first at {first} ms");
        for (i, x) in on.iter().enumerate() {
            let off = x - first - beat * i as f64;
            assert!(off.abs() < 1.6, "{bpm}: beat {i} is {off} ms off");
        }
        // STOP.
        m.bus.midi_in(&[STOP]);
        wait(&mut m, ms(400)).unwrap();
        clocks(&mut m, bpm, 24 * 2);
        assert_eq!(peak(&heard(&mut m, ms(900))), 0);
        // Its tempo is the drums' now.
        turn(&mut m, 2, 300);
        let f = saved(&mut m, DRUMS);
        assert_eq!(f64::from(f[KNOBS + 32]), bpm);
    }
    // Faster on the way, without START again: it stays with the clock.
    let mut m = m.clone();
    m.bus.midi_in(&[START]);
    let t = clocks(&mut m, 100.0, 48);
    wait(&mut m, t).unwrap();
    let t = clocks(&mut m, 140.0, 24 * 4);
    let on = onsets(&heard(&mut m, t));
    assert_eq!(on.len(), 4, "{on:?}");
    for (i, x) in on.iter().enumerate() {
        let off = x - on[0] - 60_000.0 / 140.0 * i as f64;
        assert!(off.abs() < 1.6, "beat {i} is {off} ms off");
    }
    // It goes away: they go on by themselves, at its tempo.
    wait(&mut m, ms(1000)).unwrap();
    let on = onsets(&heard(&mut m, ms(2000)));
    let gap = on[2] - on[1];
    assert!((gap - 60_000.0 / 140.0).abs() < 1.0, "{on:?}");
}

#[test]
fn stop_continue_and_song_position() {
    // Only steps 1 and 9, a bar of 2 s: what sounds tells where they are.
    let Some(files) = files(|drums, _| {
        clave(drums, 1, &[0, 8]);
        clave(drums, 2, &[4]);
    }) else {
        return;
    };
    let mut m = on(&files);
    m.bus.midi_in(&[START]);
    let t = clocks(&mut m, 120.0, 36); // steps 1 to 6
    assert_eq!(onsets(&heard(&mut m, t)).len(), 1);
    m.bus.midi_in(&[STOP]);
    wait(&mut m, ms(500)).unwrap();
    m.bus.midi_in(&[CONTINUE]);
    let t = clocks(&mut m, 120.0, 24); // 7 to 10: the ninth after two
    let on = onsets(&heard(&mut m, t));
    assert!(
        on.len() == 1 && (on[0] - 250.0).abs() < 12.0,
        "after CONTINUE: {on:?}"
    );
    m.bus.midi_in(&[STOP]);
    wait(&mut m, ms(500)).unwrap();
    // The chain 1, 2: sixteenth 18 is the second one's step 3.
    with(&mut m, "PATTERN SELECT", &["1", "2"]);
    wait(&mut m, ms(1500)).unwrap(); // how long the chain is, no longer shown
    m.bus.midi_in(&[0xF2, 18, 0, CONTINUE]);
    let t = clocks(&mut m, 120.0, 24);
    let on = onsets(&heard(&mut m, t));
    assert!(
        on.len() == 1 && (on[0] - 250.0).abs() < 12.0,
        "from sixteenth 18: {on:?}"
    );
    let d = display(&mut m);
    assert!(d.reads("P 2"), "{d:?}");
    // START is the top again, even while they play.
    m.bus.midi_in(&[START]);
    let t = clocks(&mut m, 120.0, 24);
    let on = onsets(&heard(&mut m, t));
    assert!(on.len() == 1 && on[0] < 12.0, "from the top: {on:?}");
}

#[test]
fn midi_sync_says_what_the_clock_does() {
    let Some(files) = files(|drums, _| clave(drums, 1, &[0, 4, 8, 12])) else {
        return;
    };
    let m = on(&files);
    let gap = |m: &mut Machine| {
        tap(m, b("SUB PAD")).unwrap();
        let on = onsets(&heard(m, ms(1700)));
        assert!(on.len() >= 3, "{on:?}");
        on[2] - on[1]
    };
    let own = 60_000.0 / f64::from(files.0[KNOBS + 32]);
    for (mode, starts, want) in [(1, false, 400.0), (2, false, own)] {
        let mut m = m.clone();
        sync(&mut m, mode);
        m.bus.midi_in(&[START]);
        let t = clocks(&mut m, 150.0, 24 * 7);
        assert_eq!(!onsets(&heard(&mut m, t / 7)).is_empty(), starts);
        // SUB PAD starts them, on the clock's next; STOP is not for them.
        let g = gap(&mut m);
        assert!((g - want).abs() < 1.6, "MIDI SYNC {mode}: {g} ms a beat");
        m.bus.midi_in(&[STOP]);
        assert!(peak(&heard(&mut m, ms(700))) > 0, "MIDI SYNC {mode}");
    }
    // The page's own tempo and SUB PAD without a clock are as ever.
    let mut m = m.clone();
    let g = gap(&mut m);
    assert!((g - own).abs() < 1.0, "{g}");
}

#[test]
fn a_program_change_chooses_the_pattern() {
    let Some(files) = files(|drums, _| {
        clave(drums, 1, &[0]);
        clave(drums, 5, &[0, 4, 8, 12]);
    }) else {
        return;
    };
    let mut m = on(&files);
    m.bus.midi_in(&program(D, 5));
    let seen = watch(&mut m, ms(300)).unwrap();
    assert!(seen.iter().any(|d| d.reads("P 5")), "{seen:?}");
    m.bus.midi_in(&program(S, 1)); // the bass's channel does as well
    m.bus.midi_in(&program(D, 17)); // no such pattern
    wait(&mut m, ms(300)).unwrap();
    assert!(display(&mut m).reads("P 1"));
    // While it plays: at the next bar.
    m.bus.midi_in(&[START]);
    let bar = ms(1000);
    clocks_and(&mut m, 240.0, 96 * 2, &[(bar / 2, program(D, 5).to_vec())]);
    wait(&mut m, bar / 2).unwrap();
    m.bus.wsp.take_output();
    wait(&mut m, bar / 2 - ms(30)).unwrap();
    let rest: Vec<i32> = m
        .bus
        .wsp
        .take_output()
        .iter()
        .map(|f| i32::from(f[0]))
        .collect();
    assert_eq!(peak(&rest), 0, "before the bar ends");
    assert_eq!(onsets(&heard(&mut m, bar)).len(), 4);
}

#[test]
fn off_their_page_they_keep_to_the_clock_and_stop_with_it() {
    let Some(files) = files(|drums, _| clave(drums, 1, &[0, 4, 8, 12])) else {
        return;
    };
    let mut m = on(&files);
    m.bus.midi_in(&[START]);
    // The page is closed by 2 s; at 4.5 s, STOP; at 5 s, START.
    let t = m.bus.now;
    let more = [
        (ms(4000), program(D, 2).to_vec()),
        (ms(4500), vec![STOP]),
        (ms(5000), vec![START]),
    ];
    clocks_and(&mut m, 150.0, 24 * 15, &more);
    wait(&mut m, ms(500)).unwrap();
    close(&mut m);
    let on = onsets(&heard(&mut m, ms(2300)));
    assert!(on.len() >= 5, "{on:?}");
    for w in on.windows(2) {
        assert!((w[1] - w[0] - 400.0).abs() < 1.6, "{on:?}");
    }
    let left = t + ms(4900) - m.bus.now;
    wait(&mut m, left).unwrap();
    assert_eq!(peak(&heard(&mut m, ms(1300))), 0, "START off the page");
    reopen(&mut m);
    m.bus.midi_in(&[STOP, START]);
    clocks(&mut m, 150.0, 48);
    assert_eq!(onsets(&heard(&mut m, ms(700))).len(), 2);
    assert!(display(&mut m).reads("P 1"), "the program change was heard");
}

#[test]
fn what_is_played_is_written() {
    let Some(files) = files(|_, _| ()) else {
        return;
    };
    let mut m = on(&files);
    // 120 BPM: a step is 125 ms.
    let play = |m: &mut Machine| {
        m.bus.midi_in(&[START]);
        let at = |step: f64| (step * ms(125) as f64) as u64;
        let mut more = Vec::new();
        // Sound 1 on step 1, a hard sound 6 on step 6, a little late; early.
        for (s, n, v) in [(0.2, 36, 64), (5.3, 41, 120), (7.8, 36, 64)] {
            more.push((at(s), note_on(D, n, v).to_vec()));
        }
        // A bass note for three steps; one that slides into the next; hard; a soft one, short.
        for (s, on, n, v) in [
            (1.0, true, 36, 80),
            (4.0, false, 36, 0),
            (6.0, true, 38, 110),
            (7.1, true, 41, 80),
            (7.3, false, 38, 0),
            (9.0, false, 41, 0),
            (12.0, true, 90, 80),
            (12.2, false, 90, 0),
        ] {
            let msg = if on { note_on(S, n, v) } else { note_off(S, n) };
            more.push((at(s), msg.to_vec()));
        }
        clocks_and(m, 120.0, 96, &more);
        wait(m, ms(2100)).unwrap();
        m.bus.midi_in(&[STOP]);
    };
    // Not while REC is off.
    let mut n = m.clone();
    play(&mut n);
    turn(&mut n, 2, 300);
    assert_eq!(
        saved(&mut n, DRUMS)[PATTERNS..KNOBS],
        files.0[PATTERNS..KNOBS]
    );
    tap(&mut m, b("REC")).unwrap();
    wait(&mut m, ms(150)).unwrap();
    play(&mut m);
    let drums = saved(&mut m, DRUMS);
    let bass = read_card(&mut m, BASS);
    let hits: Vec<(usize, usize, u8)> = (0..4)
        .flat_map(|l| (0..16).map(move |s| (l, s)))
        .map(|(l, s)| (l, s, drums[PATTERNS + l * 48 + s]))
        .filter(|h| h.2 != 0)
        .collect();
    assert_eq!(hits, [(0, 0, 0x01), (0, 8, 0x01), (1, 5, 0x91)]);
    let steps: Vec<(usize, [u8; 4])> = (0..16)
        .map(|s| (s, bass[LINES + s * 4..][..4].try_into().unwrap()))
        .filter(|(_, x): &(usize, [u8; 4])| x[0] != 0)
        .collect();
    // Note, length, 1 an accent and 2 a slide, chance.
    assert_eq!(
        steps,
        [
            (1, [36, 3, 0, 100]),
            (6, [38, 1, 3, 100]),
            (7, [41, 2, 0, 100]),
            (12, [54, 1, 0, 100]),
        ]
    );
}

#[test]
fn the_channels_are_the_players_to_choose() {
    let Some(files) = files(|_, _| ()) else {
        return;
    };
    let mut m = on(&files);
    let channel = |m: &mut Machine, ch: u16| {
        m.bus.button(b("QUANTIZE"), true);
        let mut seen = watch(m, ms(300)).unwrap();
        m.bus.knob(2, if ch > 8 { 0 } else { 1023 });
        wait(m, ms(200)).unwrap();
        m.bus.knob(2, (ch - 1) * 64 + 32);
        seen.extend(watch(m, ms(300)).unwrap());
        m.bus.button(b("QUANTIZE"), false);
        wait(m, ms(100)).unwrap();
        seen
    };
    let seen = channel(&mut m, 3);
    assert!(seen.iter().any(|d| d.reads("C10")), "{seen:?}");
    assert!(seen.iter().any(|d| d.reads("C 3")), "{seen:?}");
    let sounds = |m: &Machine, ch: u8, n: u8| {
        let mut m = m.clone();
        m.bus.midi_in(&note_on(ch, n, 100));
        peak(&heard(&mut m, ms(300))) > 0
    };
    assert!(sounds(&m, 3, 36) && !sounds(&m, D, 36) && sounds(&m, S, 36));
    // The bass on the same one: it is the side shown that plays.
    tap(&mut m, b("LO-FI")).unwrap();
    wait(&mut m, ms(150)).unwrap();
    let seen = channel(&mut m, 3);
    assert!(seen.iter().any(|d| d.reads("C11")), "{seen:?}");
    assert!(sounds(&m, 3, 24), "the bass, on its side");
    tap(&mut m, b("LO-FI")).unwrap();
    wait(&mut m, ms(150)).unwrap();
    assert!(
        !sounds(&m, 3, 24) && sounds(&m, 3, 36),
        "the drums, on theirs"
    );
    // Kept, and the rest of the file is as it was.
    let drums = saved(&mut m, DRUMS);
    assert_eq!(drums[..KNOBS + 39], files.0[..KNOBS + 39]);
    let again = on(&(drums, files.1.clone()));
    assert!(sounds(&again, 3, 36) && !sounds(&again, D, 36));
}

/// The sampler's pads still have their channels, and MIDI goes on past what the drums take.
#[test]
fn the_rest_of_midi_is_the_samplers() {
    let Some(files) = files(|_, _| ()) else {
        return;
    };
    let mut m = on(&files);
    m.bus.midi_in(&note_on(D, 36, 64));
    m.bus.midi_in(&note_on(1, 46, 100));
    wait(&mut m, ms(300)).unwrap();
    close(&mut m);
    wait(&mut m, ms(300)).unwrap();
    assert!(lit(&mut m, b("EXT SOURCE")));
    // The tempo of 1.07 goes with the clock too.
    let t = clocks(&mut m, 150.0, 24 * 8);
    wait(&mut m, t).unwrap();
    assert_eq!(m.bus.peek(0x0CDA_A510, 2), Some(15_000));
    assert_eq!(m.bus.scif.overruns, 0);
}

/// A pattern put on a pad is worked out while the page is on: MIDI that comes meanwhile changes nothing of it.
#[test]
fn a_bounce_takes_no_midi() {
    let Some(files) = files(|drums, _| {
        clave(drums, 1, &[0, 4, 8, 12]);
        clave(drums, 5, &(0..16).collect::<Vec<_>>());
    }) else {
        return;
    };
    let m = on(&files);
    let bounce = |midi: bool| {
        let mut m = m.clone();
        for t in ["RESAMPLE", "3", "RESAMPLE"] {
            tap(&mut m, b(t)).unwrap();
        }
        if midi {
            let more = (0..20)
                .flat_map(|i| {
                    let at = ms(100 * i);
                    [
                        (at, vec![START]),
                        (at + ms(20), note_on(D, 36, 100).to_vec()),
                        (at + ms(40), note_on(S, 36, 100).to_vec()),
                        (at + ms(60), program(D, 5).to_vec()),
                        (at + ms(80), cc(D, 7, 10).to_vec()),
                    ]
                })
                .collect::<Vec<_>>();
            clocks_and(&mut m, 200.0, 160, &more);
        }
        let seen = watch(&mut m, ms(8000)).unwrap();
        assert!(seen.iter().any(|d| d.reads("don")), "{seen:?}");
        read_card(&mut m, "/ROLAND/SP-404SX/SMPL/A0000003.WAV")
    };
    assert!(bounce(false) == bounce(true), "the pad is not the same");
}
