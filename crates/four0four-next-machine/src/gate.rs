//! The flash gate, version 2 (milestone steps E6 and E10): what a build must do in the emulator before it
//! goes to an SP-404. Each boot starts from power-on with a freshly formatted SDHC card, as the
//! SP-404 formats it, and stops at the first unknown access, as any run does.
//!
//! 1. With no update file on the card, boot reaches the update check, and
//! 2. carries on to the Play page.
//! 3. With Roland's stock file on the card as `/sp404sx_up.bin`, boot reaches the update check,
//!    and
//! 4. the update flashes it: the updater shows FIN, and the flash holds the stock file, which
//!    decodes to the stock image. So a card can always bring the machine back to 1.07.
//! 5. After the update file is taken off the card, a power cycle boots the flashed firmware to the
//!    Play page.
//! 6. Each scripted session (`script.rs`) passes: the behaviours a build must keep, from the
//!    owner's side of the panel. They run when check 2 passed, alongside checks 3–5.
//!
//! The points watched are 1.07's ([`v107`]); a build has to keep them where they are, as
//! EXTRAfirmware's in-place patches do.

use std::fmt;

use four0four_next_image::UpdateFile;

use crate::card::{Card, DEFAULT_SIZE};
use crate::clock::CPU_HZ;
use crate::machine::{Machine, Options, Stop, app_in_flash};
use crate::script::{self, Script};

/// Addresses in Roland's 1.07 application.
pub mod v107 {
    pub const UPDATE_CHECK: u32 = 0x0C0F_0F78;
    /// `set_page(registry, slot)`.
    pub const SET_PAGE: u32 = 0x0C0B_E884;
    pub const PLAY_PAGE: u32 = 1;
    /// The updater's result was 1: it shows FIN, then waits for the power to go off.
    pub const UPDATE_DONE: u32 = 0x0C0F_1012;
    /// The updater's failure branches and what they show.
    pub const UPDATE_ERRORS: [(u32, &str); 7] = [
        (0x0C0F_1020, "E 1"),
        (0x0C0F_102E, "E 2"),
        (0x0C0F_103C, "E 3"),
        (0x0C0F_104A, "E 4"),
        (0x0C0F_1058, "E 5"),
        (0x0C0F_0FAA, "E 6"),
        (0x0C0F_1004, "E 6"),
    ];
}

/// Where the updater looks for an update file.
pub const UPDATE_FILE: &str = "/sp404sx_up.bin";

/// How long each stage may take, in seconds of machine time. 1.07 needs 0.3 s to the update
/// check, 2.8 s to the Play page and 2.8 s to finish an update.
const TO_UPDATE_CHECK: f64 = 4.0;
const TO_PLAY_PAGE: f64 = 8.0;
const TO_UPDATE_DONE: f64 = 12.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Pass(String),
    Fail(String),
    /// Not run, because a check it depends on failed.
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    pub checks: Vec<Check>,
}

impl Report {
    pub fn passed(&self) -> bool {
        !self.checks.is_empty()
            && self
                .checks
                .iter()
                .all(|c| matches!(c.outcome, Outcome::Pass(_)))
    }

    fn add(&mut self, name: &str, outcome: Result<String, String>) -> bool {
        let ok = outcome.is_ok();
        self.checks.push(Check {
            name: name.to_string(),
            outcome: match outcome {
                Ok(s) => Outcome::Pass(s),
                Err(s) => Outcome::Fail(s),
            },
        });
        ok
    }

    fn skip(&mut self, names: &[&str]) {
        for &name in names {
            self.checks.push(Check {
                name: name.to_string(),
                outcome: Outcome::Skipped,
            });
        }
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for c in &self.checks {
            match &c.outcome {
                Outcome::Pass(s) => writeln!(f, "pass  {}: {s}", c.name)?,
                Outcome::Fail(s) => writeln!(f, "FAIL  {}: {s}", c.name)?,
                Outcome::Skipped => writeln!(f, "skip  {}: an earlier check failed", c.name)?,
            }
        }
        let verdict = if self.passed() { "PASS" } else { "FAIL" };
        writeln!(f, "gate: {verdict}")
    }
}

const NO_FILE_CHECK: &str = "no update file: boot reaches the update check";
const NO_FILE_PLAY: &str = "no update file: boot reaches the Play page";
const STOCK_CHECK: &str = "stock file on the card: boot reaches the update check";
const STOCK_FLASHED: &str = "stock file on the card: the update flashes it";
const FLASHED_PLAY: &str = "after a power cycle: the flashed firmware reaches the Play page";

/// Runs the gate on `build` (an update file), with `stock` as Roland's 1.07 file and `scripts`
/// as the sessions to run.
pub fn run(build: &[u8], stock: &[u8], scripts: &[Script]) -> Report {
    let mut report = Report::default();
    let names: Vec<&str> = scripts.iter().map(|s| s.name.as_str()).collect();
    let options = Options::default();
    let boot = |card: Card| -> Result<Machine, String> {
        let mut m = Machine::direct_boot(build, &options).map_err(|e| e.to_string())?;
        m.bus.sdhi.insert(card);
        Ok(m)
    };
    let card = || Card::formatted(DEFAULT_SIZE).map_err(|e| format!("card: {e}"));

    // 1–2: a card without an update file.
    let mut m = match card().and_then(boot) {
        Ok(m) => m,
        Err(e) => {
            report.add(NO_FILE_CHECK, Err(e));
            report.skip(&[NO_FILE_PLAY, STOCK_CHECK, STOCK_FLASHED, FLASHED_PLAY]);
            report.skip(&names);
            return report;
        }
    };
    let boots = if report.add(NO_FILE_CHECK, to_update_check(&mut m)) {
        report.add(NO_FILE_PLAY, to_play_page(&mut m))
    } else {
        report.skip(&[NO_FILE_PLAY]);
        false
    };

    // 3–5 here, and the scripts on the other cores.
    let (update, sessions) = std::thread::scope(|s| {
        let sessions = s.spawn(|| boots.then(|| script::run_all(build, scripts, None, None)));
        (update_checks(build, stock), sessions.join())
    });
    report.checks.extend(update.checks);
    match sessions {
        Ok(Some(results)) => {
            for (name, result) in names.iter().zip(results) {
                report.add(name, result);
            }
        }
        Ok(None) => report.skip(&names),
        Err(_) => {
            for name in &names {
                report.add(name, Err("the script runner panicked".into()));
            }
        }
    }
    report
}

/// Checks 3–5.
fn update_checks(build: &[u8], stock: &[u8]) -> Report {
    let mut report = Report::default();
    let options = Options::default();
    let boot = |card: Card| -> Result<Machine, String> {
        let mut m = Machine::direct_boot(build, &options).map_err(|e| e.to_string())?;
        m.bus.sdhi.insert(card);
        Ok(m)
    };
    let card = || Card::formatted(DEFAULT_SIZE).map_err(|e| format!("card: {e}"));

    // 3–4: the stock file on the card.
    let with_stock = card().and_then(|mut c| {
        c.write_file(UPDATE_FILE, stock)
            .map_err(|e| format!("card: {e}"))?;
        boot(c)
    });
    let mut m = match with_stock {
        Ok(m) => m,
        Err(e) => {
            report.add(STOCK_CHECK, Err(e));
            report.skip(&[STOCK_FLASHED, FLASHED_PLAY]);
            return report;
        }
    };
    if !report.add(STOCK_CHECK, to_update_check(&mut m)) {
        report.skip(&[STOCK_FLASHED, FLASHED_PLAY]);
        return report;
    }
    if !report.add(STOCK_FLASHED, update(&mut m, stock)) {
        report.skip(&[FLASHED_PLAY]);
        return report;
    }

    // 5: take the file off the card, then power cycle.
    let removed = m
        .bus
        .sdhi
        .card
        .as_mut()
        .map(|c| c.contents.remove(UPDATE_FILE));
    let outcome = match removed {
        Some(Ok(())) => m
            .power_cycle(&options)
            .map_err(|e| format!("power cycle: {e}"))
            .and_then(|mut m| to_play_page(&mut m)),
        Some(Err(e)) => Err(format!("removing the update file: {e}")),
        None => Err("the card is gone".into()),
    };
    report.add(FLASHED_PLAY, outcome);
    report
}

fn instructions(secs: f64) -> u64 {
    (secs * CPU_HZ as f64) as u64
}

fn secs(m: &Machine) -> f64 {
    m.bus.now as f64 / CPU_HZ as f64
}

/// Why a run stopped where it shouldn't have.
fn failure(m: &Machine, stop: &Stop) -> String {
    let at = match stop {
        Stop::Unknown(f) => f.pc,
        Stop::Exception { pc, .. } | Stop::Sleep { pc } => *pc,
        _ => m.cpu.pc,
    };
    format!("{stop} (PC {at:08X}, {:.3} s into the boot)", secs(m))
}

fn to_update_check(m: &mut Machine) -> Result<String, String> {
    let left = instructions(TO_UPDATE_CHECK).saturating_sub(m.cpu.instructions);
    match m.run(left, &[v107::UPDATE_CHECK]) {
        Stop::Breakpoint(_) => Ok(format!("at {:.3} s", secs(m))),
        Stop::Limit => Err(format!("not reached in {TO_UPDATE_CHECK} s")),
        stop => Err(failure(m, &stop)),
    }
}

fn to_play_page(m: &mut Machine) -> Result<String, String> {
    let end = instructions(TO_PLAY_PAGE);
    loop {
        match m.run(end.saturating_sub(m.cpu.instructions), &[v107::SET_PAGE]) {
            Stop::Breakpoint(_) if m.cpu.r[5] == v107::PLAY_PAGE => {
                return Ok(format!("at {:.3} s", secs(m)));
            }
            Stop::Breakpoint(_) => {}
            Stop::Limit => return Err(format!("not reached in {TO_PLAY_PAGE} s")),
            stop => return Err(failure(m, &stop)),
        }
    }
}

fn update(m: &mut Machine, stock: &[u8]) -> Result<String, String> {
    let mut stops = vec![v107::UPDATE_DONE];
    stops.extend(v107::UPDATE_ERRORS.iter().map(|&(a, _)| a));
    let left = instructions(TO_UPDATE_DONE).saturating_sub(m.cpu.instructions);
    match m.run(left, &stops) {
        Stop::Breakpoint(v107::UPDATE_DONE) => {}
        Stop::Breakpoint(a) => {
            let shown = v107::UPDATE_ERRORS.iter().find(|e| e.0 == a).unwrap().1;
            return Err(format!("the updater failed and shows {shown}"));
        }
        Stop::Limit => return Err(format!("no result in {TO_UPDATE_DONE} s")),
        stop => return Err(failure(m, &stop)),
    }
    let done = secs(m);
    if (m.bus.flash.programmed as usize) * 2 < stock.len() {
        return Err(format!(
            "FIN, but only {} words were programmed",
            m.bus.flash.programmed
        ));
    }
    let flash = m.bus.flash.contents();
    let Some(file) = app_in_flash(flash) else {
        return Err("the flash holds no update file after the update".into());
    };
    if file != stock {
        return Err(format!(
            "the flash holds {} bytes that differ from the stock file",
            file.len()
        ));
    }
    let image = UpdateFile::parse(file).map_err(|e| format!("the flashed file: {e}"))?;
    let stock_image = UpdateFile::parse(stock)
        .map_err(|e| format!("the stock file: {e}"))?
        .image;
    if image.image != stock_image {
        return Err("the flashed file does not decode to the stock image".into());
    }
    Ok(format!(
        "FIN at {done:.3} s; {} words programmed, {} sectors erased",
        m.bus.flash.programmed, m.bus.flash.erased
    ))
}
