//! The WSP run milestone (`docs/plans/wsp-run-milestone.md`), step 1: both cores' programs, working
//! RAM and data memory as 1.07 leaves them at the Play page, saved as text to `out/wsp-run/` in
//! the probe's `show` layout, so they compare line for line with what the chip read back. They
//! are Roland's data: `out/` stays local. Skipped when `official/` does not hold the stock file.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{display, format_card, power_on, wait};
use four0four_next_machine::wsp::Memories;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn stock() -> Option<Vec<u8>> {
    let path = root().join("official/sp404sx_sys_v107/sp404sx_up.bin");
    let file = std::fs::read(&path);
    if file.is_err() {
        eprintln!("skipped: {} not found (see README)", path.display());
    }
    file.ok()
}

/// `count` program steps from step 0, as `wsp-probe.py show` prints a READSTEP.
fn steps(core: &Memories, count: u16) -> String {
    let mut s = String::new();
    for n in 0..count {
        let [a, b, c] = core.step(n);
        writeln!(s, "{n:>6}: {a:04x} {b:04x} {c:04x}").unwrap();
    }
    s
}

/// `count` words from `first`, eight a line, as `wsp-probe.py show` prints a READMEM.
fn words(core: &Memories, first: u16, count: u16) -> String {
    let mut s = String::new();
    for row in (0..count).step_by(8) {
        write!(s, "  {:04x}:", first + row).unwrap();
        for i in row..(row + 8).min(count) {
            write!(s, " {:08x}", core.word(first + i)).unwrap();
        }
        s.push('\n');
    }
    s
}

#[test]
fn saves_both_cores_as_1_07_leaves_them_at_the_play_page() {
    let Some(update) = stock() else { return };
    let card = format_card(&update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
    let mut m = power_on(&update, Some(card), &[]).unwrap();
    wait(&mut m, ms(3200)).unwrap();
    assert!(display(&mut m).reads("---"), "not at the Play page: {}", display(&mut m));

    let dir = root().join("out/wsp-run");
    std::fs::create_dir_all(&dir).unwrap();
    for (k, core) in m.bus.wsp.cores.iter().enumerate() {
        let program = steps(core, 1536);
        assert!(program.lines().any(|l| !l.ends_with("0000 0000 0000")), "core {k}: no program");
        std::fs::write(dir.join(format!("core{k}-program.txt")), program).unwrap();
        std::fs::write(dir.join(format!("core{k}-ram.txt")), words(core, 0x3000, 192)).unwrap();
        std::fs::write(dir.join(format!("core{k}-data.txt")), words(core, 0x000, 1024)).unwrap();
    }
}

#[test]
fn core_1_runs_on_the_model_and_names_the_guesses_it_needs() {
    use four0four_next_machine::wsp_core::Core;
    let Some(update) = stock() else { return };
    let card = format_card(&update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
    let mut m = power_on(&update, Some(card), &[]).unwrap();
    wait(&mut m, ms(3200)).unwrap();
    let mut core = Core::from_memories(&m.bus.wsp.cores[1]);
    for _ in 0..44_100 {
        core.run_sample();
    }
    // Every guess the run made, per sample. Since session 27 none is on a step every pass runs:
    // what is left sits behind conditions, and comes up less than once a sample. Except one: the
    // magnitude bits 10-8 = 6 and 7 add, which session 50's recordings gave and no probe has
    // measured with a negative register (wsp.md, A register's magnitude).
    const MAGNITUDE: &str = "bits 10-8 = 6 or 7 with the register negative: its magnitude";
    for (what, n) in core.unmodelled() {
        eprintln!("{:>8.3} a sample  {what}", *n as f64 / 44_100.0);
    }
    assert!(core.unmodelled().iter().all(|(&what, &n)| what == MAGNITUDE || n < 44_100));
}
