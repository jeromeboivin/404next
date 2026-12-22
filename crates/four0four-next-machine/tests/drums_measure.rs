//! The drums' test build with a stopwatch (`firmware/src/firmware/drums/measure.h`), which
//! `docs/plans/hardware-test-drums.md` has someone run on a real SP-404: that its buttons, its figures and the file it
//! writes work. The figures themselves mean nothing here: the emulator counts instructions, and lets a block be late.

use std::process::Command;

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{display, format_card, power_on, tap, wait, watch};
use four0four_next_machine::panel::{Button, button};

mod common;
use common::{build, root};

fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

/// The drums' page open, with the test build on the card. `MEASURE_PLG`: a test build made already.
fn machine() -> Option<Machine> {
    let build = build()?;
    let plg = if let Ok(p) = std::env::var("MEASURE_PLG") {
        std::fs::read(p).unwrap()
    } else {
        let dir = std::env::temp_dir().join(format!("404next-measure-{}", std::process::id()));
        let o = Command::new("python3")
            .arg(root().join("firmware/src/firmware/drums/measure.py"))
            .arg(&dir)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let plg = std::fs::read(dir.join("DRUMS.PLG")).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        plg
    };
    let mut c = format_card(&build.update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
    build.install(&mut c);
    c.write_file("/404NEXT/DRUMS.PLG", &plg).unwrap();
    let mut m = power_on(&build.update, Some(c), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(3200)).unwrap();
    m.bus.button(b("FUNC"), true);
    wait(&mut m, ms(100)).unwrap();
    tap(&mut m, b("SUB PAD")).unwrap();
    wait(&mut m, ms(1500)).unwrap();
    tap(&mut m, b("SUB PAD")).unwrap();
    m.bus.button(b("FUNC"), false);
    let seen = watch(&mut m, ms(500)).unwrap();
    assert!(seen.iter().any(|d| d.reads("P 1")), "no drums: {seen:?}");
    Some(m)
}

/// Writes a line of figures and returns the file.
fn note(m: &mut Machine) -> String {
    tap(m, b("QUANTIZE")).unwrap();
    wait(m, ms(1200)).unwrap();
    let card = &mut m.bus.sdhi.card.as_mut().unwrap().contents;
    String::from_utf8(card.read_file("/404NEXT/DRTEST.TXT").unwrap()).unwrap()
}

/// The number after `name` in the last line.
fn figure(text: &str, name: &str) -> f64 {
    let line = text.lines().last().unwrap();
    let at = line
        .find(name)
        .unwrap_or_else(|| panic!("no {name}: {line}"))
        + name.len();
    let end = line[at..]
        .find(|c: char| c != '.' && !c.is_ascii_digit())
        .map_or(line.len(), |n| at + n);
    line[at..end].parse().unwrap()
}

#[test]
fn the_stopwatch_shows_and_writes_its_figures() {
    let Some(mut m) = machine() else { return };
    wait(&mut m, ms(1000)).unwrap();
    let silent = note(&mut m);
    eprintln!("{silent}");
    assert!(silent.lines().nth(1).unwrap().starts_with("FRQCR "));
    let mixer = figure(&silent, "mixer ");
    assert!(mixer > 2.0 && figure(&silent, "drums ") < 1.0, "{silent}");
    assert_eq!(figure(&silent, "lost "), 0.0, "{silent}");
    assert!(
        (95.0..115.0).contains(&figure(&silent, "block to block ")),
        "{silent}"
    );

    tap(&mut m, b("SUB PAD")).unwrap();
    wait(&mut m, ms(3000)).unwrap();
    for _ in 0..3 {
        tap(&mut m, b("MARK")).unwrap();
        wait(&mut m, ms(200)).unwrap();
    }
    let shown = display(&mut m).to_string();
    let playing = note(&mut m);
    eprintln!("{shown}\n{playing}");
    let drums = figure(&playing, "drums ");
    assert!(drums > 5.0, "{playing}");
    assert!(figure(&playing, "longest ") >= mixer.floor(), "{playing}");
    let digits: String = shown.chars().filter(char::is_ascii_digit).collect();
    let n: f64 = digits.parse().unwrap_or_else(|_| panic!("shows {shown}"));
    assert!((n - drums).abs() <= 1.0, "shows {shown}: {playing}");
    // The other pages don't stop it, and seven more presses bring the page's own display back.
    for _ in 0..8 {
        tap(&mut m, b("MARK")).unwrap();
        wait(&mut m, ms(150)).unwrap();
    }
    assert!(display(&mut m).reads("P 1"), "{}", display(&mut m));
}

#[test]
fn the_search_plays_a_tone_and_stops_by_hand() {
    let Some(mut a) = machine() else { return };
    tap(&mut a, b("LENGTH")).unwrap();
    wait(&mut a, ms(300)).unwrap();
    assert!(display(&mut a).reads("L40"), "{}", display(&mut a));
    a.bus.wsp.take_output();
    wait(&mut a, ms(1000)).unwrap();
    let out = a.bus.wsp.take_output();
    let ups = out
        .windows(2)
        .filter(|w| w[0][0] < 0 && w[1][0] >= 0)
        .count();
    assert!((435..=447).contains(&ups), "{ups} Hz");
    wait(&mut a, ms(2000)).unwrap();
    tap(&mut a, b("LENGTH")).unwrap();
    wait(&mut a, ms(300)).unwrap();
    let text = note(&mut a);
    eprintln!("{text}");
    assert!(text.trim_end().ends_with("(by hand)"), "{text}");
    assert_eq!(figure(&text, "limit "), 42.0, "{text}");
}

/// Here a block is lost only once there is no time left. The search ends by itself and the panel answers again.
#[test]
fn the_search_ends_by_itself() {
    let Some(mut a) = machine() else { return };
    tap(&mut a, b("LENGTH")).unwrap();
    // MARK: on to the next length; once the search is over, the next figure.
    let mut n = 0;
    while !display(&mut a).reads("U 0") {
        n += 1;
        assert!(n < 45, "still searching: {}", display(&mut a));
        tap(&mut a, b("MARK")).unwrap();
        wait(&mut a, ms(60)).unwrap();
    }
    let text = note(&mut a);
    eprintln!("{text}");
    assert!(figure(&text, "limit ") >= 90.0, "{text}");
    tap(&mut a, b("SUB PAD")).unwrap();
    wait(&mut a, ms(1500)).unwrap();
    assert!(figure(&note(&mut a), "drums ") > 5.0);
}

#[test]
fn a_bounce_is_timed() {
    let Some(mut m) = machine() else { return };
    note(&mut m);
    for t in ["RESAMPLE", "12", "REC"] {
        tap(&mut m, b(t)).unwrap();
        wait(&mut m, ms(200)).unwrap();
    }
    wait(&mut m, ms(8000)).unwrap();
    let text = note(&mut m);
    eprintln!("{text}");
    assert!(figure(&text, "bounce ") > 5.0, "{text}");
}
