//! The drums' test for a real SP-404 (`firmware/src/firmware/drumtest`, `docs/plans/hardware-test-drums.md`), on the
//! release of 404Next 3.00 it is for: SHIFT + SUB PAD, and it runs by itself and writes its results. The figures mean
//! nothing here: the emulator counts instructions, and lets a block be late.

use std::path::{Path, PathBuf};
use std::process::Command;

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{display, format_card, power_on, tap, wait};
use four0four_next_machine::panel::{Button, button};
use four0four_next_pads::{Audio, PadId, Pads};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

/// 3.00 with the test on its card and a note of 30 seconds on each of bank C's pads, the test just opened.
/// `DRUMTEST`: a folder with the test built already.
fn machine() -> Option<Machine> {
    let stock = root().join("official/sp404sx_sys_v107/sp404sx_up.bin");
    if !stock.exists() {
        eprintln!("skipped: {} not found (see README)", stock.display());
        return None;
    }
    let dir = std::env::temp_dir().join(format!("404next-drumtest-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let python = |script: PathBuf, args: &[&std::ffi::OsStr]| {
        let o = Command::new("python3").arg(script).args(args).output();
        o.map_err(|e| e.to_string())
            .and_then(|o| match o.status.success() {
                true => Ok(()),
                false => Err(String::from_utf8_lossy(&o.stderr).into_owned()),
            })
    };
    let update = dir.join("sp404sx_up.bin");
    // 3.00's own patcher: the one in the tree makes the current version.
    for d in ["docs", "src/tools"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    for f in ["patch.py", "docs/patch-data.js", "src/tools/sp404fw.py"] {
        let o = Command::new("git")
            .arg("-C")
            .arg(root())
            .args(["show", &format!("v3.00:firmware/{f}")])
            .output();
        match o {
            Ok(o) if o.status.success() => std::fs::write(dir.join(f), o.stdout).unwrap(),
            _ => {
                eprintln!("skipped: no tag v3.00 here (git fetch --tags)");
                return None;
            }
        }
    }
    python(
        dir.join("patch.py"),
        &[stock.as_os_str(), "-o".as_ref(), update.as_os_str()],
    )
    .unwrap();
    let update = std::fs::read(update).unwrap();
    let made = std::env::var("DRUMTEST").map_or_else(|_| dir.clone(), Into::into);
    if made == dir
        && let Err(e) = python(
            root().join("firmware/src/firmware/drumtest/make.py"),
            &[dir.as_os_str()],
        )
    {
        eprintln!("skipped: make.py failed (is sh4-linux-gnu-gcc on PATH?): {e}");
        return None;
    }
    let mut c = format_card(&update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
    c.create_dir("/404NEXT").unwrap();
    for f in ["BROWSER.BIN", "DRTEST.PLG"] {
        c.write_file(
            &format!("/404NEXT/{f}"),
            &std::fs::read(made.join(f)).unwrap(),
        )
        .unwrap();
    }
    std::fs::remove_dir_all(&dir).ok();
    let mut pads = Pads::open(c).unwrap();
    for n in 1..=12u8 {
        let v: Vec<i16> = (0..44_100 * 30)
            .map(|i| (1900.0 * (f64::from(i) * 0.02 * f64::from(n)).sin()) as i16)
            .collect();
        pads.import(
            PadId::new('C', n).unwrap(),
            &Audio::from_samples(44_100, 1, &v),
        )
        .unwrap();
    }
    let mut m = power_on(&update, Some(pads.into_storage()), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(3200)).unwrap();
    m.bus.button(b("FUNC"), true);
    wait(&mut m, ms(100)).unwrap();
    tap(&mut m, b("SUB PAD")).unwrap();
    m.bus.button(b("FUNC"), false);
    Some(m)
}

fn results(m: &mut Machine) -> String {
    let card = &mut m.bus.sdhi.card.as_mut().unwrap().contents;
    String::from_utf8(card.read_file("/404NEXT/DRTEST.TXT").unwrap()).unwrap()
}

/// The number after `name` in `line`.
fn figure(line: &str, name: &str) -> f64 {
    let at = line
        .find(name)
        .unwrap_or_else(|| panic!("no {name}: {line}"))
        + name.len();
    let end = line[at..]
        .find(|c: char| c != '.' && !c.is_ascii_digit())
        .map_or(line.len(), |n| at + n);
    line[at..end].parse().unwrap()
}

/// Until the display shows `text`, for at most `s` seconds.
fn until(m: &mut Machine, text: &str, s: u64) {
    let mut seen = vec![];
    for _ in 0..s * 5 {
        wait(m, ms(200)).unwrap();
        let d = display(m).to_string();
        if d.trim().eq_ignore_ascii_case(text) {
            return;
        }
        if seen.last() != Some(&d) {
            eprintln!("{:.1} s: {d}", m.bus.now as f64 / ms(1000) as f64);
            seen.push(d);
        }
    }
    panic!("no {text}: {seen:?}");
}

/// The first three measurements; then CANCEL gives 1.07's page back, and opening it again starts afresh.
#[test]
fn the_test_runs_by_itself_and_cancel_stops_it() {
    let Some(mut m) = machine() else { return };
    until(&mut m, "L40", 25);
    wait(&mut m, ms(300)).unwrap();
    let t = results(&mut m);
    eprintln!("{t}");
    let l: Vec<&str> = t.lines().collect();
    assert!(l[1].starts_with("FRQCR "), "{t}");
    assert!(l[3].starts_with("silence: "), "{t}");
    assert!(figure(l[4], "mixer ") > figure(l[3], "mixer ") + 1.0, "{t}");
    // The pads stopping, 1.07's dearest work, and all at once.
    assert!(figure(l[5], "longest ") > 80.0, "{t}");
    tap(&mut m, b("CANCEL")).unwrap();
    wait(&mut m, ms(500)).unwrap();
    m.bus.wsp.take_output();
    wait(&mut m, ms(300)).unwrap();
    assert!(m.bus.wsp.take_output().iter().all(|f| f[0].abs() < 8));
    m.bus.button(b("FUNC"), true);
    wait(&mut m, ms(100)).unwrap();
    tap(&mut m, b("SUB PAD")).unwrap();
    m.bus.button(b("FUNC"), false);
    until(&mut m, "T 1", 2);
}

#[test]
#[ignore = "by hand: every measurement, some minutes"]
fn the_whole_test_ends() {
    let Some(mut m) = machine() else { return };
    until(&mut m, "END", 240);
    let t = results(&mut m);
    eprintln!("{t}");
    assert_eq!(t.lines().count(), 3 + 23 + 1, "{t}");
    assert!(t.contains("on-chip RAM: 0 words changed"), "{t}");
    assert!(!t.contains("cut short"), "{t}");
    let line = |name: &str| t.lines().find(|l| l.starts_with(name)).unwrap();
    for (name, least) in [
        ("pattern 1:", 5.0),
        ("pattern 4, LFO:", 5.0),
        ("pattern 6, 12 pads:", 5.0),
        ("heaviest:", 25.0),
    ] {
        assert!(figure(line(name), "drums ") > least, "{t}");
    }
    assert!(figure(line("bounce:"), "bounce ") > 5.0, "{t}");
    // Here a block is only lost once there is no time left; and it is one that was lost, not one left over. Or 1.07
    // starts its streams again first: which of the two ends the search hangs on a few blocks of its timing.
    for name in ["the limit:", "the limit, finer:"] {
        let l = line(name);
        assert!(
            figure(l, "limit ") >= 97.0
                && (figure(l, "lost ") >= 1.0 || figure(l, "restarts ") >= 1.0),
            "{t}"
        );
    }
}
