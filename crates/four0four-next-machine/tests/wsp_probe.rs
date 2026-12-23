//! The WSP probe (`docs/plans/wsp-probe-milestone.md`, P1) in the emulator: the fork's build with the
//! probe's debug extension file on the card, opened with FUNC + SUB PAD. The emulated WSP keeps what is
//! written to its memories without running anything, so these tests check the probe's file handling and
//! its calls, not the chip. Skipped when `official/` does not hold the stock file, or when python3 or the
//! SH cross compiler (`sh4-linux-gnu-gcc`, on PATH) is missing.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{format_card, power_on, tap, wait, watch};
use four0four_next_machine::panel::{Button, Display, button};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The fork's update file and the probe file, built once for all the tests.
fn build() -> Option<&'static (Vec<u8>, Vec<u8>)> {
    static BUILD: OnceLock<Option<(Vec<u8>, Vec<u8>)>> = OnceLock::new();
    BUILD
        .get_or_init(|| {
            // WSP_PROBE_BUILD: a folder that holds a build already (build.py -o <folder>/sp404sx_up.bin --probe),
            // for several runs of one build: making it takes a minute.
            if let Ok(dir) = std::env::var("WSP_PROBE_BUILD") {
                let read = |f: &str| std::fs::read(Path::new(&dir).join(f)).unwrap();
                return Some((read("sp404sx_up.bin"), read("probe/BROWSER.BIN")));
            }
            let stock = root().join("official/sp404sx_sys_v107/sp404sx_up.bin");
            if !stock.exists() {
                eprintln!("skipped: {} not found (see README)", stock.display());
                return None;
            }
            let dir = std::env::temp_dir().join(format!("sp404-probe-test-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let out = dir.join("sp404sx_up.bin");
            let run = Command::new("python3")
                .arg("-I")
                .arg("src/tools/build.py")
                .arg(&stock)
                .arg("-o")
                .arg(&out)
                .arg("--probe")
                .current_dir(root().join("firmware"))
                .output();
            // WSP_PROBE_FIRMWARE: run the probe on another update file (a release, say) than this build's.
            let firmware = std::env::var("WSP_PROBE_FIRMWARE")
                .map(PathBuf::from)
                .unwrap_or(out.clone());
            let files = match run {
                Ok(o) if o.status.success() => (
                    std::fs::read(&firmware).unwrap(),
                    std::fs::read(dir.join("probe/BROWSER.BIN")).unwrap(),
                ),
                Ok(o) => {
                    eprintln!(
                        "skipped: build.py --probe failed (is sh4-linux-gnu-gcc on PATH?): {}",
                        String::from_utf8_lossy(&o.stderr)
                    );
                    return None;
                }
                Err(e) => {
                    eprintln!("skipped: python3 not available ({e})");
                    return None;
                }
            };
            std::fs::remove_dir_all(&dir).ok();
            Some(files)
        })
        .as_ref()
}

fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

// The experiment file's commands (probe.c).
const MARK: u8 = 1;
const MEM: u8 = 2;
const READMEM: u8 = 3;
const READREG: u8 = 5;
const WAIT: u8 = 6;
const STEP: u8 = 8;
const COEF: u8 = 9;
const CLEAR: u8 = 10;
const READSTEP: u8 = 11;
const CAPTURE: u8 = 15;

fn experiments(records: &[(u8, u8, u32, u32, u32)]) -> Vec<u8> {
    let mut f = b"WPI1".to_vec();
    for &(cmd, core, a, b, c) in records {
        f.extend([cmd, core, 0, 0]);
        for w in [a, b, c] {
            f.extend(w.to_be_bytes());
        }
    }
    f
}

/// The SP-404 running the build, with the probe and `input` on a card it formatted, the probe opened
/// with FUNC + SUB PAD on the Play page.
fn open_probe(input: Option<&[u8]>) -> Option<Machine> {
    open_probe_after(input, |_| {})
}

/// The same, with `prepare` run on the Play page just before the probe is opened.
fn open_probe_after(input: Option<&[u8]>, prepare: impl FnOnce(&mut Machine)) -> Option<Machine> {
    let (update, probe) = build()?;
    static CARD: OnceLock<Card> = OnceLock::new();
    let mut card = CARD
        .get_or_init(|| format_card(update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap())
        .clone();
    card.create_dir("/404NEXT").unwrap();
    card.write_file("/404NEXT/BROWSER.BIN", probe).unwrap();
    if let Some(input) = input {
        card.write_file("/404NEXT/PROBE.IN", input).unwrap();
    }
    let mut m = power_on(update, Some(card), &[]).unwrap();
    wait(&mut m, ms(3200)).unwrap();
    prepare(&mut m);
    m.bus.button(b("FUNC"), true);
    wait(&mut m, ms(100)).unwrap();
    tap(&mut m, b("SUB PAD")).unwrap();
    m.bus.button(b("FUNC"), false);
    Some(m)
}

/// Runs until the display shows `text`, for at most `t`, and half a second more; the texts it showed.
fn until(m: &mut Machine, text: &str, t: u64) -> Vec<String> {
    let (mut seen, mut ran) = (Vec::new(), 0);
    while ran < t && !seen.iter().any(|d: &Display| d.reads(text)) {
        let slice = ms(1000).min(t - ran);
        seen.extend(watch(m, slice).unwrap());
        ran += slice;
    }
    seen.extend(watch(m, ms(500).min(t - ran)).unwrap());
    let texts: Vec<String> = seen.iter().map(ToString::to_string).collect();
    assert!(
        seen.iter().any(|d| d.reads(text)),
        "{text} not shown: {texts:?}"
    );
    texts
}

/// One of the results: the four parts [`records`] describes.
type Answer = (u8, u8, u32, Vec<u32>);

/// The records of a results file: (command, core, a, words); an error as (0xEE, code, record, []).
fn records(w: &[u32]) -> Vec<Answer> {
    assert_eq!(w[0], 0x5750_4F31);
    let (mut i, mut out) = (1, Vec::new());
    while i < w.len() {
        if w[i] == 0xEE00_0000 {
            out.push((0xEE, (w[i + 1] >> 16) as u8, w[i + 1] & 0xFFFF, vec![]));
            i += 2;
            continue;
        }
        let n = (w[i] & 0xFFFF) as usize;
        out.push((
            (w[i] >> 24) as u8,
            (w[i] >> 16) as u8,
            w[i + 1],
            w[i + 2..i + 2 + n].to_vec(),
        ));
        i += 2 + n;
    }
    out
}

fn results(m: &mut Machine) -> Vec<u32> {
    let card = &mut m.bus.sdhi.card.as_mut().unwrap().contents;
    let f = card.read_file("/404NEXT/PROBE.OUT").expect("no PROBE.OUT");
    assert_eq!(f.len() % 4, 0);
    f.chunks(4)
        .map(|w| u32::from_be_bytes(w.try_into().unwrap()))
        .collect()
}

#[test]
fn the_probe_runs_its_experiments_and_writes_the_results() {
    let input = experiments(&[
        (MARK, 0, 7, 0, 0),
        (MEM, 1, 0x240, 0xCAFE_BABE, 0),
        (MEM, 1, 0x241, 0x0123_4567, 0),
        (READMEM, 1, 0x240, 2, 0),
        (WAIT, 0, 250, 0, 0),
        (MARK, 0, 8, 0, 0),
        (READREG, 0, 0x1E, 2, 3),
        (READMEM, 0, 0x3000, 1, 0),
    ]);
    let Some(mut m) = open_probe(Some(&input)) else {
        return;
    };
    // The first MARK's number shows during the wait; the second's, in the same tick as the end, doesn't.
    let shown = until(&mut m, "End", ms(2000));
    assert!(shown.iter().any(|t| t == "  7"), "{shown:?}");
    // What 1.07 wrote to core 0's working RAM at power-on, as the probe reads it.
    let iram = m.bus.wsp.cores[0].word(0x3000);
    assert_eq!(
        results(&mut m),
        [
            0x5750_4F31, // "WPO1"
            0x0100_0000,
            7,
            0x0301_0002,
            0x240,
            0xCAFE_BABE,
            0x0123_4567,
            0x0100_0000,
            8,
            0x0500_0003,
            0x1E,
            0,
            0,
            0,
            0x0300_0001,
            0x3000,
            iram,
        ]
    );
    assert_eq!(m.bus.wsp.cores[1].word(0x240), 0xCAFE_BABE);
    // CANCEL closes it once it has finished.
    tap(&mut m, b("CANCEL")).unwrap();
    until(&mut m, "---", ms(1000));
}

#[test]
fn a_bad_record_stops_the_probe_with_its_error() {
    let input = experiments(&[(MARK, 0, 1, 0, 0), (MEM, 2, 0, 0, 0), (MARK, 0, 2, 0, 0)]);
    let Some(mut m) = open_probe(Some(&input)) else {
        return;
    };
    until(&mut m, "E03", ms(2000));
    // The results so far, then the error: code 3 (bad core) at record 1.
    assert_eq!(
        results(&mut m),
        [0x5750_4F31, 0x0100_0000, 1, 0xEE00_0000, 3 << 16 | 1]
    );
    let input = experiments(&[(0x7F, 0, 0, 0, 0)]);
    let Some(mut m) = open_probe(Some(&input)) else {
        return;
    };
    until(&mut m, "E02", ms(2000));
    assert_eq!(results(&mut m), [0x5750_4F31, 0xEE00_0000, 2 << 16]);
}

#[test]
fn without_its_file_the_probe_shows_e01() {
    let Some(mut m) = open_probe(None) else {
        return;
    };
    until(&mut m, "E01", ms(2000));
    assert_eq!(results(&mut m), [0x5750_4F31, 0xEE00_0000, 1 << 16]);
}

#[test]
fn steps_are_written_and_core_1_is_put_back_at_the_end() {
    let input = experiments(&[
        (STEP, 1, 5, 0x1234_5678, 0x9ABC),
        (COEF, 1, 6, 0x0FED, 0),
        (READSTEP, 1, 5, 2, 0),
        (CLEAR, 1, 0, 1536, 0),
        (READSTEP, 1, 0, 1, 0),
        (STEP, 0, 5, 0, 0),
    ]);
    let Some(mut m) = open_probe(Some(&input)) else {
        return;
    };
    let before: Vec<[u16; 3]> = (0..1536).map(|n| m.bus.wsp.cores[1].step(n)).collect();
    let core0: Vec<[u16; 3]> = (0..1536).map(|n| m.bus.wsp.cores[0].step(n)).collect();
    until(&mut m, "E03", ms(2000));
    let six = before[6];
    assert_eq!(
        records(&results(&mut m)),
        [
            (
                READSTEP,
                1,
                5,
                vec![
                    0x1234_5678,
                    0x9ABC,
                    (six[0] as u32) << 16 | six[1] as u32,
                    0x0FED
                ]
            ),
            (READSTEP, 1, 0, vec![0, 0]),
            (0xEE, 3, 5, vec![]),
        ]
    );
    // Core 1's program as it was, core 0's untouched.
    assert!((0..1536).all(|n| m.bus.wsp.cores[1].step(n) == before[n as usize]));
    assert!((0..1536).all(|n| m.bus.wsp.cores[0].step(n) == core0[n as usize]));
}

#[test]
fn a_capture_copies_the_blocks_the_wsp_sends() {
    let input = experiments(&[(CAPTURE, 0, 3, 0, 0)]);
    // The line input comes back on channels 0 and 1: frame i as (i, -i), from before the probe opens.
    let line_in = |m: &mut Machine| {
        m.bus
            .wsp
            .line_in((1..30_000).map(|i| [i as i16, -(i as i16)]))
    };
    let Some(mut m) = open_probe_after(Some(&input), line_in) else {
        return;
    };
    until(&mut m, "End", ms(2000));
    let r = records(&results(&mut m));
    assert_eq!(r.len(), 1);
    let (cmd, _, a, words) = &r[0];
    assert_eq!((*cmd, *a, words.len()), (CAPTURE, 3, 3 * 128));
    let sample = |b: usize, ch: usize, f: usize| {
        let w = words[128 * b + 16 * ch + f / 2];
        (if f.is_multiple_of(2) {
            w >> 16
        } else {
            w & 0xFFFF
        }) as u16 as i16
    };
    let first = sample(0, 0, 0);
    assert!(first > 0, "{first}");
    for b in 0..3 {
        for f in 0..32 {
            let i = first + (32 * b + f) as i16;
            assert_eq!(
                (sample(b, 0, f), sample(b, 1, f)),
                (i, -i),
                "block {b} frame {f}"
            );
        }
    }
}

/// Runs one of `scripts/wsp-probe.py`'s sessions to its end: its records, core 1's program before it, and the
/// machine after it. WSP_PROBE_OUT=<file> keeps the emulator's results, for `scripts/wsp-probe.py show`.
fn run_session(name: &str) -> Option<(Vec<Answer>, Vec<[u16; 3]>, Machine)> {
    build()?;
    let dir = std::env::temp_dir().join(format!("sp404-probe-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("PROBE.IN");
    let made = Command::new("python3")
        .arg("-I")
        .arg(root().join("scripts/wsp-probe.py"))
        .args([name, "-o"])
        .arg(dir.join(format!("{name}.txt")))
        .arg("--asm")
        .arg(&file)
        .status()
        .unwrap();
    assert!(made.success());
    let input = std::fs::read(&file).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    // Core 1's program as the probe finds it: taken before opening it, as the experiments start at once.
    let mut before = Vec::new();
    let mut m = open_probe_after(Some(&input), |m| {
        before = (0..1536)
            .map(|n| m.bus.wsp.cores[1].step(n))
            .collect::<Vec<[u16; 3]>>();
    })?;
    until(&mut m, "End", ms(25_000)); // session 30 runs about 17 s
    let w = results(&mut m);
    if let Ok(path) = std::env::var("WSP_PROBE_OUT") {
        std::fs::write(
            path,
            w.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>(),
        )
        .unwrap();
    }
    let r = records(&w);
    assert!(
        r.iter().all(|x| x.0 != 0xEE),
        "an error: {:?}",
        r.iter().find(|x| x.0 == 0xEE)
    );
    // Core 1's program is put back at the end, and its last read-back (after RESTORE) is the program before.
    assert!((0..1536).all(|n| m.bus.wsp.cores[1].step(n) == before[n as usize]));
    let last = r
        .iter()
        .rfind(|x| x.0 == READSTEP && x.1 == 1 && x.3.len() == 2 * 1536)
        .unwrap();
    let as_read: Vec<[u16; 3]> = last
        .3
        .chunks(2)
        .map(|w| [(w[0] >> 16) as u16, w[0] as u16, w[1] as u16])
        .collect();
    assert_eq!(as_read, before);
    Some((r, before, m))
}

fn marks(r: &[Answer]) -> Vec<u32> {
    r.iter().filter(|x| x.0 == MARK).map(|x| x.2).collect()
}

#[test]
fn session_1_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, before, _)) = run_session("session1") else {
        return;
    };
    // Both read-backs of core 1's program, before anything and after RESTORE, are the program.
    let reads: Vec<&Vec<u32>> = r
        .iter()
        .filter(|x| x.0 == READSTEP && x.1 == 1 && x.3.len() == 2 * 1536)
        .map(|x| &x.3)
        .collect();
    assert_eq!(reads.len(), 2);
    assert_eq!(reads[0], reads[1]);
    let as_read: Vec<[u16; 3]> = reads[0]
        .chunks(2)
        .map(|w| [(w[0] >> 16) as u16, w[0] as u16, w[1] as u16])
        .collect();
    assert_eq!(as_read, before);
    assert_eq!(marks(&r), (1..=19).collect::<Vec<_>>());
}

#[test]
fn session_2_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session2") else {
        return;
    };
    assert_eq!(marks(&r), (1..=33).collect::<Vec<_>>());
}

#[test]
fn session_3_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session3") else {
        return;
    };
    assert_eq!(marks(&r), (1..=25).collect::<Vec<_>>());
}

#[test]
fn session_4_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session4") else {
        return;
    };
    assert_eq!(marks(&r), (1..=29).collect::<Vec<_>>());
}

#[test]
fn session_5_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session5") else {
        return;
    };
    assert_eq!(marks(&r), (1..=30).collect::<Vec<_>>());
}

#[test]
fn session_6_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session6") else {
        return;
    };
    assert_eq!(marks(&r), (1..=34).collect::<Vec<_>>());
}

#[test]
fn session_7_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session7") else {
        return;
    };
    assert_eq!(marks(&r), (1..=54).collect::<Vec<_>>());
}

#[test]
fn session_8_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session8") else {
        return;
    };
    assert_eq!(marks(&r), (1..=54).collect::<Vec<_>>());
}

#[test]
fn session_9_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session9") else {
        return;
    };
    assert_eq!(marks(&r), (1..=50).collect::<Vec<_>>());
}

#[test]
fn session_10_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session10") else {
        return;
    };
    assert_eq!(marks(&r), (1..=33).collect::<Vec<_>>());
}

#[test]
fn session_11_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session11") else {
        return;
    };
    assert_eq!(marks(&r), (1..=33).collect::<Vec<_>>());
}

#[test]
fn session_12_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session12") else {
        return;
    };
    assert_eq!(marks(&r), (1..=36).collect::<Vec<_>>());
}

#[test]
fn session_13_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session13") else {
        return;
    };
    assert_eq!(marks(&r), (1..=36).collect::<Vec<_>>());
}

#[test]
fn session_14_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session14") else {
        return;
    };
    assert_eq!(marks(&r), (1..=41).collect::<Vec<_>>());
}

#[test]
fn session_15_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session15") else {
        return;
    };
    assert_eq!(marks(&r), (1..=34).collect::<Vec<_>>());
}

#[test]
fn session_16_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session16") else {
        return;
    };
    assert_eq!(marks(&r), (1..=24).collect::<Vec<_>>());
}

#[test]
fn session_17_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session17") else {
        return;
    };
    assert_eq!(marks(&r), (1..=23).collect::<Vec<_>>());
}

#[test]
fn session_18_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session18") else {
        return;
    };
    assert_eq!(marks(&r), (1..=20).collect::<Vec<_>>());
}

#[test]
fn session_19_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session19") else {
        return;
    };
    assert_eq!(marks(&r), (1..=22).collect::<Vec<_>>());
}

#[test]
fn session_20_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session20") else {
        return;
    };
    assert_eq!(marks(&r), (1..=16).collect::<Vec<_>>());
}

#[test]
fn session_21_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session21") else {
        return;
    };
    assert_eq!(marks(&r), (1..=21).collect::<Vec<_>>());
}

#[test]
fn session_22_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session22") else {
        return;
    };
    assert_eq!(marks(&r), (1..=15).collect::<Vec<_>>());
}

#[test]
fn session_23_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session23") else {
        return;
    };
    assert_eq!(marks(&r), (1..=32).collect::<Vec<_>>());
}

#[test]
fn session_24_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session24") else {
        return;
    };
    assert_eq!(marks(&r), (1..=21).collect::<Vec<_>>());
}

#[test]
fn session_25_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session25") else {
        return;
    };
    assert_eq!(marks(&r), (1..=17).collect::<Vec<_>>());
}

#[test]
fn session_26_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session26") else {
        return;
    };
    assert_eq!(marks(&r), (1..=26).collect::<Vec<_>>());
}

#[test]
fn session_27_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session27") else {
        return;
    };
    assert_eq!(marks(&r), (1..=8).collect::<Vec<_>>());
}

#[test]
fn session_28_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session28") else {
        return;
    };
    assert_eq!(marks(&r), (1..=7).collect::<Vec<_>>());
}

#[test]
fn session_29_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session29") else {
        return;
    };
    assert_eq!(marks(&r), (1..=21).collect::<Vec<_>>());
}

#[test]
fn session_30_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session30") else {
        return;
    };
    assert_eq!(marks(&r), (1..=17).collect::<Vec<_>>());
}

#[test]
fn session_31_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session31") else {
        return;
    };
    assert_eq!(marks(&r), (1..=9).collect::<Vec<_>>());
}

#[test]
fn session_32_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session32") else {
        return;
    };
    assert_eq!(marks(&r), (1..=15).collect::<Vec<_>>());
}

#[test]
fn session_33_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session33") else {
        return;
    };
    assert_eq!(marks(&r), (1..=17).collect::<Vec<_>>());
}

#[test]
fn session_34_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session34") else {
        return;
    };
    assert_eq!(marks(&r), (1..=6).collect::<Vec<_>>());
}

#[test]
fn session_35_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session35") else {
        return;
    };
    assert_eq!(marks(&r), (1..=27).collect::<Vec<_>>());
}

#[test]
fn session_36_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session36") else {
        return;
    };
    assert_eq!(marks(&r), (1..=10).collect::<Vec<_>>());
}

#[test]
fn session_37_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session37") else {
        return;
    };
    assert_eq!(marks(&r), (1..=12).collect::<Vec<_>>());
}

#[test]
fn session_38_runs_to_the_end_and_puts_core_1_back() {
    let Some((r, _, _)) = run_session("session38") else {
        return;
    };
    assert_eq!(marks(&r), (1..=11).collect::<Vec<_>>());
}

#[test]
fn session_39_runs_to_the_end() {
    let Some((r, _, _)) = run_session("session39") else {
        return;
    };
    assert_eq!(marks(&r), (1..=4).collect::<Vec<_>>());
}

#[test]
fn session_40_runs_to_the_end() {
    let Some((r, _, _)) = run_session("session40") else {
        return;
    };
    assert_eq!(marks(&r), (1..=7).collect::<Vec<_>>());
}

#[test]
fn session_41_runs_to_the_end() {
    let Some((r, _, _)) = run_session("session41") else {
        return;
    };
    assert_eq!(marks(&r), (1..=8).collect::<Vec<_>>());
}

#[test]
fn session_42_runs_to_the_end() {
    let Some((r, _, _)) = run_session("session42") else {
        return;
    };
    assert_eq!(marks(&r), (1..=8).collect::<Vec<_>>());
}

#[test]
fn session_43_runs_to_the_end() {
    let Some((r, _, _)) = run_session("session43") else {
        return;
    };
    assert_eq!(marks(&r), (1..=6).collect::<Vec<_>>());
}

/// Session 44: all marks, and 1.07's mixer back in the audio interrupt's pointer at the end (SEND
/// put the probe's in its place for marks 2 and 3).
#[test]
fn session_44_runs_to_the_end() {
    let Some((r, _, m)) = run_session("session44") else {
        return;
    };
    assert_eq!(marks(&r), (1..=5).collect::<Vec<_>>());
    assert_eq!(m.bus.peek(0xFFF8_0F94, 4), Some(0x0C09_3000));
}

#[test]
fn session_45_runs_to_the_end() {
    let Some((r, _, _)) = run_session("session45") else {
        return;
    };
    assert_eq!(marks(&r), (1..=13).collect::<Vec<_>>());
}

#[test]
fn session_46_runs_to_the_end() {
    let Some((r, _, _)) = run_session("session46") else {
        return;
    };
    assert_eq!(marks(&r), (1..=16).collect::<Vec<_>>());
}

#[test]
fn session_47_runs_to_the_end() {
    let Some((r, _, _)) = run_session("session47") else {
        return;
    };
    assert_eq!(marks(&r), (1..=17).collect::<Vec<_>>());
}

const KEY: u8 = 17;

/// The probe opened on a card that holds `sound` on pads A1 and B1 (1.07 ignores the effect buttons while no pad
/// holds a sample), with effects on and the CTRL knobs turned fully right on the Play page.
fn open_probe_with_sound(input: &[u8], sound: &[u8]) -> Option<Machine> {
    let (update, probe) = build()?;
    let mut card = format_card(update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
    {
        let mut pads = four0four_next_pads::Pads::open(&mut card).unwrap();
        for pad in ["A1", "B1"] {
            pads.import_file_bytes(pad.parse().unwrap(), sound).unwrap();
        }
    }
    card.create_dir("/404NEXT").unwrap();
    card.write_file("/404NEXT/BROWSER.BIN", probe).unwrap();
    card.write_file("/404NEXT/PROBE.IN", input).unwrap();
    let mut m = power_on(update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(true);
    wait(&mut m, ms(3200)).unwrap();
    // Turned fully right on the Play page, as on the unit before a session: 1.07 keeps its stored settings until a
    // knob moves, and the start-up program, which a resample goes through, takes them.
    for k in 0..3 {
        m.bus.knob(k, 0);
    }
    wait(&mut m, ms(200)).unwrap();
    for k in 0..3 {
        m.bus.knob(k, 1023);
    }
    wait(&mut m, ms(300)).unwrap();
    m.bus.button(b("FUNC"), true);
    wait(&mut m, ms(100)).unwrap();
    tap(&mut m, b("SUB PAD")).unwrap();
    m.bus.button(b("FUNC"), false);
    Some(m)
}

/// A 16-bit mono WAV file of a 0.5 s tone.
fn tone_file() -> Vec<u8> {
    let tone: Vec<i16> = (0..22_050)
        .map(|i| ((f64::from(i) * 0.06).sin() * 8000.0) as i16)
        .collect();
    four0four_next_machine::wav::write(44_100, 1, &tone)
}

#[test]
fn key_presses_buttons_on_1_07s_play_page() {
    // FX 1 tapped by the probe: 1.07's Play page gets it (the effect's LED lights) while the experiments run, and
    // the display is the Play page's; a real tap of FX 3 meanwhile reaches it too. Then End.
    let input = experiments(&[
        (MARK, 0, 1, 0, 0),
        (WAIT, 0, 300, 0, 0),
        (KEY, 0, 25, 1, 0),
        (WAIT, 0, 100, 0, 0),
        (KEY, 0, 25, 0, 0),
        (WAIT, 0, 2000, 0, 0),
        (MARK, 0, 2, 0, 0),
    ]);
    let Some(mut m) = open_probe_with_sound(&input, &tone_file()) else {
        return;
    };
    wait(&mut m, ms(1000)).unwrap();
    assert!(four0four_next_machine::operate::lit(&mut m, b("FX 1")));
    tap(&mut m, b("FX 3")).unwrap();
    wait(&mut m, ms(300)).unwrap();
    assert!(four0four_next_machine::operate::lit(&mut m, b("FX 3")));
    until(&mut m, "End", ms(3000));
    assert_eq!(marks(&records(&results(&mut m))), [1, 2]);
    // A button out of range is an error.
    let Some(mut m) = open_probe(Some(&experiments(&[(KEY, 0, 45, 1, 0)]))) else {
        return;
    };
    until(&mut m, "E03", ms(2000));
}

/// Session 48 in the emulator: the effects on the core model, resampled as on the unit. About four minutes of
/// machine time, so it runs only when asked: `cargo test --release --test wsp_probe -- --ignored session_48`.
/// With WSP_PROBE_PADS set to a folder, it writes the resampled pads there as WAV files (A2.WAV ...); with
/// WSP_PROBE_OUT set to a file, the results there, as the probe's PROBE.OUT.
#[test]
#[ignore]
fn session_48_resamples_every_effect() {
    if build().is_none() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("sp404-probe-session48-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = root().join("scripts/wsp-probe.py");
    let run = |args: &[&str]| {
        assert!(
            Command::new("python3")
                .arg("-I")
                .arg(&script)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    let (input, sound) = (dir.join("PROBE.IN"), dir.join("sound48.wav"));
    run(&[
        "session48",
        "-o",
        dir.join("s48.txt").to_str().unwrap(),
        "--asm",
        input.to_str().unwrap(),
    ]);
    run(&["sound48", "-o", sound.to_str().unwrap()]);
    let (input, sound) = (
        std::fs::read(&input).unwrap(),
        std::fs::read(&sound).unwrap(),
    );
    std::fs::remove_dir_all(&dir).ok();

    let Some(mut m) = open_probe_with_sound(&input, &sound) else {
        return;
    };
    until(&mut m, "End", ms(300_000));
    let w = results(&mut m);
    if let Ok(path) = std::env::var("WSP_PROBE_OUT") {
        std::fs::write(
            path,
            w.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>(),
        )
        .unwrap();
    }
    let r = records(&w);
    assert!(
        r.iter().all(|x| x.0 != 0xEE),
        "an error: {:?}",
        r.iter().find(|x| x.0 == 0xEE)
    );
    assert_eq!(marks(&r), (1..=16).collect::<Vec<_>>());

    resampled(
        &mut m,
        &[
            "A2", "A3", "A4", "A5", "A6", "A7", "A8", "A9", "A10", "A11", "A12", "B2", "B3", "B4",
            "B5",
        ],
    );
}

/// Checks that each of `pads` holds a resample (over 5 s), and with WSP_PROBE_PADS set to a folder, writes each there
/// as a 16-bit WAV file named after the pad.
fn resampled(m: &mut Machine, list: &[&str]) {
    let card = &mut m.bus.sdhi.card.as_mut().unwrap().contents;
    let mut pads = four0four_next_pads::Pads::open(card).unwrap();
    let out = std::env::var("WSP_PROBE_PADS").ok().map(PathBuf::from);
    for &pad in list {
        let a = pads
            .sample(pad.parse().unwrap())
            .unwrap_or_else(|e| panic!("{pad}: {e}"));
        assert!(a.frames() > 44_100 * 5, "{pad}: {} frames", a.frames());
        if let Some(out) = &out {
            std::fs::create_dir_all(out).unwrap();
            let s = a.samples();
            let mut f = b"RIFF".to_vec();
            let data: Vec<u8> = s.iter().flat_map(|v| v.to_le_bytes()).collect();
            f.extend((36 + data.len() as u32).to_le_bytes());
            f.extend(b"WAVEfmt ");
            f.extend(16u32.to_le_bytes());
            f.extend(1u16.to_le_bytes());
            f.extend(a.channels.to_le_bytes());
            f.extend(44_100u32.to_le_bytes());
            f.extend((44_100 * 2 * u32::from(a.channels)).to_le_bytes());
            f.extend((2 * a.channels).to_le_bytes());
            f.extend(16u16.to_le_bytes());
            f.extend(b"data");
            f.extend((data.len() as u32).to_le_bytes());
            f.extend(data);
            std::fs::write(out.join(format!("{pad}.WAV")), f).unwrap();
        }
    }
}

/// Session 50 in the emulator: all its marks with no error, and the 21 resamples (the probe turns the knobs with
/// KNOB after choosing each effect). About six minutes, so it runs only when asked:
/// `cargo test --release --test wsp_probe -- --ignored session_50`. With WSP_PROBE_PADS set to a folder, it writes
/// the resampled pads there; with WSP_PROBE_OUT set to a file, the results there.
#[test]
#[ignore]
fn session_50_the_other_effects_with_the_knobs_turned() {
    if build().is_none() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("sp404-probe-session50-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = root().join("scripts/wsp-probe.py");
    let run = |args: &[&str]| {
        assert!(
            Command::new("python3")
                .arg("-I")
                .arg(&script)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    let (input, sound) = (dir.join("PROBE.IN"), dir.join("sound48.wav"));
    run(&[
        "session50",
        "-o",
        dir.join("s50.txt").to_str().unwrap(),
        "--asm",
        input.to_str().unwrap(),
    ]);
    run(&["sound48", "-o", sound.to_str().unwrap()]);
    let (input, sound) = (
        std::fs::read(&input).unwrap(),
        std::fs::read(&sound).unwrap(),
    );
    std::fs::remove_dir_all(&dir).ok();

    let Some(mut m) = open_probe_with_sound(&input, &sound) else {
        return;
    };
    until(&mut m, "End", ms(420_000));
    let w = results(&mut m);
    if let Ok(path) = std::env::var("WSP_PROBE_OUT") {
        std::fs::write(
            path,
            w.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>(),
        )
        .unwrap();
    }
    let r = records(&w);
    assert!(
        r.iter().all(|x| x.0 != 0xEE),
        "an error: {:?}",
        r.iter().find(|x| x.0 == 0xEE)
    );
    assert_eq!(marks(&r), (1..=22).collect::<Vec<_>>());
    let mut pads: Vec<String> = (2..=12).map(|n| format!("A{n}")).collect();
    pads.extend((2..=11).map(|n| format!("B{n}")));
    resampled(&mut m, &pads.iter().map(String::as_str).collect::<Vec<_>>());
}

/// Session 51 in the emulator: all its marks with no error, and the staircase resampled through COMP onto A2. The
/// single steps of marks 3-45 are read from the emulator's memories, not the core model's, so their answers are the
/// model's unit tests (`wsp_core`). About two and a half minutes, so it runs only when asked:
/// `cargo test --release --test wsp_probe -- --ignored session_51`. With WSP_PROBE_PADS set to a folder, it writes
/// the resampled pad there; with WSP_PROBE_OUT set to a file, the results there.
#[test]
#[ignore]
fn session_51_comp_s_staircase_and_single_steps() {
    if build().is_none() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("sp404-probe-session51-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = root().join("scripts/wsp-probe.py");
    let run = |args: &[&str]| {
        assert!(
            Command::new("python3")
                .arg("-I")
                .arg(&script)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    let (input, sound) = (dir.join("PROBE.IN"), dir.join("sound51.wav"));
    run(&[
        "session51",
        "-o",
        dir.join("s51.txt").to_str().unwrap(),
        "--asm",
        input.to_str().unwrap(),
    ]);
    run(&["sound51", "-o", sound.to_str().unwrap()]);
    let (input, sound) = (
        std::fs::read(&input).unwrap(),
        std::fs::read(&sound).unwrap(),
    );
    std::fs::remove_dir_all(&dir).ok();

    let Some(mut m) = open_probe_with_sound(&input, &sound) else {
        return;
    };
    until(&mut m, "End", ms(60_000));
    let w = results(&mut m);
    if let Ok(path) = std::env::var("WSP_PROBE_OUT") {
        std::fs::write(
            path,
            w.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>(),
        )
        .unwrap();
    }
    let r = records(&w);
    assert!(
        r.iter().all(|x| x.0 != 0xEE),
        "an error: {:?}",
        r.iter().find(|x| x.0 == 0xEE)
    );
    assert_eq!(marks(&r), (1..=46).collect::<Vec<_>>());
    resampled(&mut m, &["A2"]);
}

/// Session 52 in the emulator: all its marks with no error. Its reads are core 1's programs as 1.07 leaves them
/// in the emulator's memories, to compare with the chip's. About two and a half minutes, so it runs only when
/// asked: `cargo test --release --test wsp_probe -- --ignored session_52`. With WSP_PROBE_OUT set to a file, it
/// writes the results there (they hold 1.07's programs: keep them in out/).
#[test]
#[ignore]
fn session_52_the_programs_1_07_leaves() {
    if build().is_none() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("sp404-probe-session52-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = root().join("scripts/wsp-probe.py");
    let run = |args: &[&str]| {
        assert!(
            Command::new("python3")
                .arg("-I")
                .arg(&script)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    let (input, sound) = (dir.join("PROBE.IN"), dir.join("sound48.wav"));
    run(&[
        "session52",
        "-o",
        dir.join("s52.txt").to_str().unwrap(),
        "--asm",
        input.to_str().unwrap(),
    ]);
    run(&["sound48", "-o", sound.to_str().unwrap()]);
    let (input, sound) = (
        std::fs::read(&input).unwrap(),
        std::fs::read(&sound).unwrap(),
    );
    std::fs::remove_dir_all(&dir).ok();

    let Some(mut m) = open_probe_with_sound(&input, &sound) else {
        return;
    };
    until(&mut m, "End", ms(60_000));
    let w = results(&mut m);
    if let Ok(path) = std::env::var("WSP_PROBE_OUT") {
        std::fs::write(
            path,
            w.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>(),
        )
        .unwrap();
    }
    let r = records(&w);
    assert!(
        r.iter().all(|x| x.0 != 0xEE),
        "an error: {:?}",
        r.iter().find(|x| x.0 == 0xEE)
    );
    assert_eq!(marks(&r), (1..=12).collect::<Vec<_>>());
    assert_eq!(
        r.iter()
            .filter(|x| x.0 == READSTEP && x.3.len() == 2 * 1536)
            .count(),
        11
    );
}

/// Session 53 in the emulator: all its marks, with no error, the pass end read where session 52 found it, and the
/// observer's words read. The CPU reads the emulator's memories, not the core model's, so the answers come from
/// the model run offline on session 52's programs with the same observer. About a minute and a half, so it runs
/// only when asked: `cargo test --release --test wsp_probe -- --ignored session_53`. With WSP_PROBE_OUT set to a
/// file, it writes the results there.
#[test]
#[ignore]
fn session_53_an_observer_after_1_07_s_program() {
    if build().is_none() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("sp404-probe-session53-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = root().join("scripts/wsp-probe.py");
    let run = |args: &[&str]| {
        assert!(
            Command::new("python3")
                .arg("-I")
                .arg(&script)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    let (input, sound) = (dir.join("PROBE.IN"), dir.join("sound53.wav"));
    run(&[
        "session53",
        "-o",
        dir.join("s53.txt").to_str().unwrap(),
        "--asm",
        input.to_str().unwrap(),
    ]);
    run(&["sound53", "-o", sound.to_str().unwrap()]);
    let (input, sound) = (
        std::fs::read(&input).unwrap(),
        std::fs::read(&sound).unwrap(),
    );
    std::fs::remove_dir_all(&dir).ok();

    let Some(mut m) = open_probe_with_sound(&input, &sound) else {
        return;
    };
    until(&mut m, "End", ms(60_000));
    let w = results(&mut m);
    if let Ok(path) = std::env::var("WSP_PROBE_OUT") {
        std::fs::write(
            path,
            w.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>(),
        )
        .unwrap();
    }
    let r = records(&w);
    assert!(
        r.iter().all(|x| x.0 != 0xEE),
        "an error: {:?}",
        r.iter().find(|x| x.0 == 0xEE)
    );
    assert_eq!(marks(&r), (1..=5).collect::<Vec<_>>());
    assert_eq!(
        r.iter()
            .filter(|x| x.0 == READSTEP && x.3.len() == 2 * 4)
            .count(),
        3
    );
    assert_eq!(r.iter().filter(|x| x.0 == READMEM).count(), 90);
}

/// Session 55 in the emulator: all its marks, with no error, VINYL SIM's pass end read where session 52 found it,
/// and every read made. The CPU reads the emulator's memories, not the core model's, so the model's side comes
/// from the same observers run offline on session 52's program. About two minutes, so it runs only when asked:
/// `cargo test --release --test wsp_probe -- --ignored session_55`. With WSP_PROBE_OUT set to a file, it writes the
/// results there.
#[test]
#[ignore]
fn session_55_vinyl_sim_under_short_observers() {
    if build().is_none() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("sp404-probe-session55-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = root().join("scripts/wsp-probe.py");
    let run = |args: &[&str]| {
        assert!(
            Command::new("python3")
                .arg("-I")
                .arg(&script)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    let (input, sound) = (dir.join("PROBE.IN"), dir.join("sound53.wav"));
    run(&[
        "session55",
        "-o",
        dir.join("s55.txt").to_str().unwrap(),
        "--asm",
        input.to_str().unwrap(),
    ]);
    run(&["sound53", "-o", sound.to_str().unwrap()]);
    let (input, sound) = (
        std::fs::read(&input).unwrap(),
        std::fs::read(&sound).unwrap(),
    );
    std::fs::remove_dir_all(&dir).ok();

    let Some(mut m) = open_probe_with_sound(&input, &sound) else {
        return;
    };
    until(&mut m, "End", ms(90_000));
    let w = results(&mut m);
    if let Ok(path) = std::env::var("WSP_PROBE_OUT") {
        std::fs::write(
            path,
            w.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>(),
        )
        .unwrap();
    }
    let r = records(&w);
    assert!(
        r.iter().all(|x| x.0 != 0xEE),
        "an error: {:?}",
        r.iter().find(|x| x.0 == 0xEE)
    );
    assert_eq!(marks(&r), (1..=7).collect::<Vec<_>>());
    assert_eq!(
        r.iter()
            .filter(|x| x.0 == READSTEP && x.3.len() == 2 * 4)
            .count(),
        1
    );
    assert_eq!(r.iter().filter(|x| x.0 == READMEM).count(), 4 * 30);
}

/// Session 54 in the emulator: all its marks, with no error, the pass end read before each observer, and every
/// read made. The CPU reads the emulator's memories, not the core model's: the test programs' answers on the model
/// come from running them there offline, and 1.07's patched programs from session 52's. About two minutes, so it
/// runs only when asked: `cargo test --release --test wsp_probe -- --ignored session_54`. With WSP_PROBE_OUT set to
/// a file, it writes the results there.
#[test]
#[ignore]
fn session_54_the_product_s_inputs_and_1_07_s_steps() {
    if build().is_none() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("sp404-probe-session54-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = root().join("scripts/wsp-probe.py");
    let run = |args: &[&str]| {
        assert!(
            Command::new("python3")
                .arg("-I")
                .arg(&script)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    let input = dir.join("PROBE.IN");
    run(&[
        "session54",
        "-o",
        dir.join("s54.txt").to_str().unwrap(),
        "--asm",
        input.to_str().unwrap(),
    ]);
    let input = std::fs::read(&input).unwrap();
    std::fs::remove_dir_all(&dir).ok();

    let Some(mut m) = open_probe(Some(&input)) else {
        return;
    };
    until(&mut m, "End", ms(90_000));
    let w = results(&mut m);
    if let Ok(path) = std::env::var("WSP_PROBE_OUT") {
        std::fs::write(
            path,
            w.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>(),
        )
        .unwrap();
    }
    let r = records(&w);
    assert!(
        r.iter().all(|x| x.0 != 0xEE),
        "an error: {:?}",
        r.iter().find(|x| x.0 == 0xEE)
    );
    assert_eq!(marks(&r), (1..=21).collect::<Vec<_>>());
    assert_eq!(
        r.iter()
            .filter(|x| x.0 == READSTEP && x.3.len() == 2 * 4)
            .count(),
        3
    );
    assert_eq!(
        r.iter().filter(|x| x.0 == READMEM).count(),
        2 + 11 * 2 + 7 * 10
    );
}

/// Session 49 in the emulator: all its marks, with no error, and core 1's tables put back (the probe writes core 1
/// back from its background task: in the UI task, where a session with KEYs runs its records, 1.07 stopped). The
/// CPU reads the emulator's memories, not the core model's, so the answers are the model's unit tests
/// (`wsp_core`). About two and a half minutes, so it runs only when asked:
/// `cargo test --release --test wsp_probe -- --ignored session_49`. With WSP_PROBE_OUT set to a file, it writes the
/// results there, as the probe's PROBE.OUT.
#[test]
#[ignore]
fn session_49_the_two_places_and_the_delay_memory() {
    if build().is_none() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("sp404-probe-session49-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = root().join("scripts/wsp-probe.py");
    let run = |args: &[&str]| {
        assert!(
            Command::new("python3")
                .arg("-I")
                .arg(&script)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    let (input, sound) = (dir.join("PROBE.IN"), dir.join("sound48.wav"));
    run(&[
        "session49",
        "-o",
        dir.join("s49.txt").to_str().unwrap(),
        "--asm",
        input.to_str().unwrap(),
    ]);
    run(&["sound48", "-o", sound.to_str().unwrap()]);
    let (input, sound) = (
        std::fs::read(&input).unwrap(),
        std::fs::read(&sound).unwrap(),
    );
    std::fs::remove_dir_all(&dir).ok();

    let Some(mut m) = open_probe_with_sound(&input, &sound) else {
        return;
    };
    until(&mut m, "End", ms(120_000));
    let w = results(&mut m);
    if let Ok(path) = std::env::var("WSP_PROBE_OUT") {
        std::fs::write(
            path,
            w.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>(),
        )
        .unwrap();
    }
    let r = records(&w);
    assert!(
        r.iter().all(|x| x.0 != 0xEE),
        "an error: {:?}",
        r.iter().find(|x| x.0 == 0xEE)
    );
    assert_eq!(marks(&r), (1..=12).collect::<Vec<_>>());

    for t in [0x3014u16, 0x3050] {
        assert_eq!(m.bus.wsp.cores[1].word(t), 0, "{t:#x}");
    }
}
