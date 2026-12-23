//! The combined resample (`docs/plans/v3.10-milestone.md`, stage 5), where a scripted session cannot reach: how the
//! new pad begins, to the frame, next to 1.07's own start; EXT SOURCE and the effects in what is recorded (the
//! scripts run without the WSP's mixer); and a card that fills up on the pattern page. Skipped when `official/` does
//! not hold the stock file, or when python3 or the SH cross compiler is missing (see `common`).

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{display, format_card, lit, power_on, tap, wait, watch};
use four0four_next_machine::panel::{Button, button};
use four0four_next_pads::pattern::{Pattern, parse_hit, pattern_path};
use four0four_next_pads::{Audio, PadId, Pads};

mod common;
use common::{Build, build, root};

const RATE: f64 = 44_100.0;

fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

fn press(m: &mut Machine, names: &[&str]) {
    for n in names {
        tap(m, b(n)).unwrap();
    }
}

fn level(v: i16, seconds: f64) -> Audio {
    Audio::from_samples(44_100, 1, &vec![v; (seconds * RATE) as usize])
}

fn tone_of(hz: f64, seconds: f64) -> Audio {
    let s: Vec<i16> = (0..(seconds * RATE) as usize)
        .map(|i| ((i as f64 * hz * std::f64::consts::TAU / RATE).sin() * 3000.0) as i16)
        .collect();
    Audio::from_samples(44_100, 1, &s)
}

/// A card formatted by the firmware `update`, with the build's files, sounds on pads A1.. and patterns A1.. (their
/// length in bars and their hits).
fn card(update: &[u8], build: &Build, pads: &[Audio], patterns: &[(u16, &[&str])]) -> Card {
    let mut card = format_card(update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
    build.install(&mut card);
    {
        let mut on = Pads::open(&mut card).unwrap();
        for (n, sound) in (1..).zip(pads) {
            on.import(PadId::new('A', n).unwrap(), sound).unwrap();
        }
    }
    for (n, (bars, hits)) in (1..).zip(patterns) {
        let mut p = Pattern::new(*bars);
        p.hits = hits.iter().map(|h| parse_hit(h).unwrap().0).collect();
        let path = pattern_path(PadId::new('A', n).unwrap());
        card.write_file(&path, &p.encode().unwrap()).unwrap();
    }
    card
}

/// Switched on, on the Play page. With `mixer`, 1.07's mixer and effects run on the WSP model.
fn start(update: &[u8], card: Card, mixer: bool) -> Machine {
    let mut m = power_on(update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(mixer);
    wait(&mut m, ms(3200)).unwrap();
    m
}

/// The left channel of pad A5, the destination, once written.
fn new_pad(m: &mut Machine) -> Vec<i16> {
    wait(m, ms(2500)).unwrap();
    let mut card = m.bus.sdhi.remove().unwrap();
    let mut pads = Pads::open(&mut card).unwrap();
    let a = pads.sample(PadId::new('A', 5).unwrap()).unwrap();
    let s = a.samples();
    s.chunks(s.len() / a.frames()).map(|f| f[0]).collect()
}

/// What the SP-404 plays over the next `t` ms, left channel.
fn listen(m: &mut Machine, t: u64) -> Vec<i16> {
    m.bus.wsp.take_output();
    wait(m, ms(t)).unwrap();
    m.bus.wsp.take_output().iter().map(|f| f[0]).collect()
}

/// The amplitude of `hz` in the loudest 100 ms of `f`.
fn loudest(f: &[i16], hz: f64) -> f64 {
    let w = hz * std::f64::consts::TAU / RATE;
    let tone = |c: &[i16]| {
        let (mut re, mut im) = (0.0, 0.0);
        for (n, x) in c.iter().enumerate() {
            re += f64::from(*x) * (w * n as f64).cos();
            im += f64::from(*x) * (w * n as f64).sin();
        }
        2.0 * (re * re + im * im).sqrt() / c.len() as f64
    };
    f.chunks_exact(4410).map(tone).fold(0.0, f64::max)
}

/// Where the first sound of a recording is, and its first 200 frames.
#[track_caller]
fn attack(s: &[i16]) -> (usize, &[i16]) {
    let first = s.iter().position(|v| *v != 0).expect("silent");
    (first, &s[first..first + 200])
}

/// The new pad begins as after 1.07's own start, where a pad's note starts the recorder: the same silence before the
/// first note, the whole attack, and nothing of a pattern that played until then.
#[test]
fn the_new_pad_begins_with_the_pattern_as_1_07_begins_with_a_pad() {
    let Some(build) = build() else { return };
    let Ok(stock) = std::fs::read(root().join("official/sp404sx_sys_v107/sp404sx_up.bin")) else {
        eprintln!("skipped: no official/ (see README)");
        return;
    };
    let sounds = [level(1000, 0.45), level(8000, 0.45)];
    let patterns: [(u16, &[&str]); 3] = [
        (1, &["A1@1.1.1", "A1@1.2.1", "A1@1.3.1", "A1@1.4.1"]),
        (2, &["A2@1.1.1"]),
        (2, &["A2@1.2.1", "A2@1.3.1"]),
    ];
    // Waiting, on the pattern page, `late` ms after it opened; with pattern 1 playing or not; then `pattern`.
    let ours = |plays: bool, late: u64, pattern: &str| {
        let card = card(&build.update, build, &sounds, &patterns);
        let mut m = start(&build.update, card, false);
        if plays {
            press(&mut m, &["PATTERN SELECT", "1", "PATTERN SELECT"]);
        }
        press(&mut m, &["RESAMPLE", "REC", "5", "PATTERN SELECT"]);
        wait(&mut m, ms(500 + late)).unwrap();
        press(&mut m, &[pattern]);
        wait(&mut m, ms(1500)).unwrap();
        press(&mut m, &["PATTERN SELECT", "REC"]);
        new_pad(&mut m)
    };
    std::thread::scope(|t| {
        let theirs = t.spawn(|| {
            let mut m = start(&stock, card(&stock, build, &sounds, &patterns), false);
            press(&mut m, &["RESAMPLE", "REC", "5", "REC"]);
            wait(&mut m, ms(500)).unwrap();
            press(&mut m, &["2"]);
            wait(&mut m, ms(900)).unwrap();
            press(&mut m, &["REC"]);
            new_pad(&mut m)
        });
        let ours = &ours;
        let from_the_top = [(false, 0), (true, 0), (true, 170), (true, 333), (true, 480)];
        let runs = from_the_top.map(|(plays, late)| t.spawn(move || ours(plays, late, "2")));
        let rest = t.spawn(move || ours(true, 0, "3"));

        let theirs = theirs.join().unwrap();
        let (silence, theirs) = attack(&theirs);
        println!("1.07, a pad: {silence} frames before the sound");
        for (run, (plays, late)) in runs.into_iter().zip(from_the_top) {
            let s = run.join().unwrap();
            let (first, a) = attack(&s);
            println!("a pattern, over another: {plays}, +{late} ms: {first} frames");
            assert!(first <= silence + 44, "{first} frames of silence");
            assert_eq!(a, theirs, "the attack, over another: {plays}, +{late} ms");
        }

        // A pattern that begins with a rest keeps it: one beat, as between its two notes.
        let s = rest.join().unwrap();
        let (first, a) = attack(&s);
        assert_eq!(a, theirs);
        let end = first + s[first..].iter().position(|v| *v == 0).unwrap();
        let next = end + s[end..].iter().position(|v| *v != 0).unwrap();
        println!(
            "a rest of one beat: {first} frames, a beat {}",
            next - first
        );
        assert!(
            first.abs_diff(next - first + silence) <= 256,
            "{first}, {next}"
        );
    });
}

/// EXT SOURCE turned on while the resample waits: heard then, starting nothing, and recorded with the pattern.
#[test]
fn ext_source_turned_on_while_waiting_is_recorded_with_the_pattern() {
    let Some(build) = build() else { return };
    let patterns: [(u16, &[&str]); 1] = [(1, &["A1@1.1.1", "A1@1.3.1"])];
    let card = card(&build.update, build, &[tone_of(440.0, 0.4)], &patterns);
    let mut m = start(&build.update, card, true);
    press(&mut m, &["RESAMPLE", "REC", "5", "EXT SOURCE"]);
    assert!(lit(&mut m, b("EXT SOURCE")));
    let input = (0..6 * 44_100).map(|i| {
        let v = ((f64::from(i) * 1000.0 * std::f64::consts::TAU / RATE).sin() * 3000.0) as i16;
        [v, v]
    });
    m.bus.wsp.line_in(input);
    let waiting = listen(&mut m, 500);
    assert!(loudest(&waiting, 1000.0) > 2000.0, "not heard");
    assert!(display(&mut m).reads("---"), "{}", display(&mut m));
    press(&mut m, &["PATTERN SELECT", "1"]);
    wait(&mut m, ms(1500)).unwrap();
    press(&mut m, &["PATTERN SELECT", "REC"]);
    let s = new_pad(&mut m);
    assert!(s.len() < 3 * 44_100, "it recorded before the pattern");
    let both = [440.0, 1000.0].map(|hz| loudest(&s, hz));
    assert!(both.iter().all(|a| *a > 2000.0), "recorded: {both:?}");
}

/// An effect turned on while resampling, before any pad is played, acts on the pattern that is heard, and is recorded;
/// 1.07 gives it to the empty destination, so nothing changes. The new pad doesn't get it a second time.
#[test]
fn an_effect_turned_on_while_resampling_acts_on_the_pattern() {
    let Some(build) = build() else { return };
    // On the resampling page, and on the pattern page.
    let run = |back: bool| {
        let patterns: [(u16, &[&str]); 1] =
            [(1, &["A1@1.1.1", "A1@1.2.1", "A1@1.3.1", "A1@1.4.1"])];
        let card = card(&build.update, build, &[tone_of(440.0, 0.4)], &patterns);
        let mut m = start(&build.update, card, true);
        press(&mut m, &["RESAMPLE", "REC", "5", "PATTERN SELECT", "1"]);
        if back {
            press(&mut m, &["PATTERN SELECT"]);
        }
        let dry = loudest(&listen(&mut m, 1500), 440.0);
        press(&mut m, &["FX 5"]);
        assert!(lit(&mut m, b("FX 5")));
        // With its three knobs up, this effect soon leaves next to nothing of the tone. 1.07 only sees a knob move.
        for to in [100, 1000] {
            (0..3).for_each(|knob| m.bus.knob(knob, to));
            wait(&mut m, ms(200)).unwrap();
        }
        wait(&mut m, ms(1500)).unwrap(); // the note that sounded, and its tail
        let wet = loudest(&listen(&mut m, 1500), 440.0);
        assert!(dry > 2000.0 && wet < dry / 4.0, "{dry} then {wet}");
        if !back {
            press(&mut m, &["PATTERN SELECT"]);
        }
        press(&mut m, &["REC"]);
        wait(&mut m, ms(2500)).unwrap();
        // The new pad is the one chosen last: the button shows its effect, off.
        assert!(!lit(&mut m, b("REC")) && !lit(&mut m, b("FX 5")));
        let s = new_pad(&mut m);
        let (start, end) = (&s[..44_100], &s[s.len() - 44_100..]);
        let (start, end) = (loudest(start, 440.0), loudest(end, 440.0));
        assert!(start > 2000.0 && end < start / 4.0, "{start} then {end}");
    };
    std::thread::scope(|t| {
        for back in [true, false] {
            t.spawn(move || run(back));
        }
    });
}

/// The card fills up while the pattern page is shown: the recording ends by itself, on the Play page, and is kept.
#[test]
fn a_full_card_ends_the_recording_on_the_pattern_page() {
    let Some(build) = build() else { return };
    let patterns: [(u16, &[&str]); 1] = [(1, &["A1@1.1.1", "A1@1.3.1"])];
    let mut card = card(&build.update, build, &[tone_of(440.0, 0.4)], &patterns);
    let room = 3 << 20; // some 17 s
    let free = card
        .with_fs(|fs| {
            let s = fs.stats()?;
            Ok(u64::from(s.free_clusters()) * u64::from(s.cluster_size()))
        })
        .unwrap();
    let part = vec![0u8; 256 << 20];
    let mut left = free - room;
    for n in 0.. {
        if left == 0 {
            break;
        }
        let len = left.min(part.len() as u64);
        card.write_file(&format!("/FILL{n}.BIN"), &part[..len as usize])
            .unwrap();
        left -= len;
    }
    let mut m = start(&build.update, card, false);
    press(&mut m, &["RESAMPLE", "REC", "5", "PATTERN SELECT", "1"]);
    wait(&mut m, ms(10_000)).unwrap();
    assert!(lit(&mut m, b("PATTERN SELECT")), "over already");
    let seen = watch(&mut m, ms(15_000)).unwrap();
    assert!(seen.iter().any(|d| d.reads("FUL")), "{seen:?}");
    assert!(!lit(&mut m, b("PATTERN SELECT")), "still recording");
    let heard = listen(&mut m, 1500);
    assert!(loudest(&heard, 440.0) > 2000.0, "the pattern stopped");
    assert!(new_pad(&mut m).len() > 10 * 44_100, "not kept");
}
