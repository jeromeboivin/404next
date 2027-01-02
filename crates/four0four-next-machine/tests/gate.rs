//! The flash gate on Roland's 1.07 file, on the fork's release (404Next) and on a deliberately broken
//! build, with the scripted sessions in `tests/scripts/`. Skipped when `official/` does not hold
//! the stock file; the release check also needs python3, to run the fork's patcher.
//!
//! The homemade builds at the end need nothing from Roland, so they run in CI too: a few
//! hand-assembled instructions at the addresses the gate watches, and broken variants of them.

use std::path::{Path, PathBuf};
use std::process::Command;

use four0four_next_image::{Tag, UpdateFile, pack, repack};
use four0four_next_machine::IMAGE_BASE;
use four0four_next_machine::gate::{self, Outcome, v107};
use four0four_next_machine::script::{self, Script};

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

/// Every script in `tests/scripts/`.
fn scripts() -> Vec<Script> {
    let dir = root().join("tests/scripts");
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no scripts in {}", dir.display());
    paths
        .iter()
        .map(|p| {
            let name = p.strip_prefix(root()).unwrap_or(p).display().to_string();
            Script::parse(&name, &std::fs::read_to_string(p).unwrap()).unwrap()
        })
        .collect()
}

fn assert_passes(build: &[u8], stock: &[u8]) {
    let scripts = scripts();
    let report = gate::run(build, stock, &scripts);
    assert!(report.passed(), "{report}");
    assert_eq!(report.checks.len(), 5 + scripts.len(), "{report}");
}

#[test]
fn stock_file_passes_the_gate() {
    let Some(stock) = stock() else { return };
    assert_passes(&stock, &stock);
}

#[test]
fn the_release_passes_the_gate() {
    let Some(stock) = stock() else { return };
    let dir = std::env::temp_dir().join(format!("sp404-gate-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("sp404sx_up.bin");
    let run = Command::new("python3")
        .arg("-I")
        .arg(root().join("firmware/patch.py"))
        .arg(root().join("official/sp404sx_sys_v107/sp404sx_up.bin"))
        .arg("-o")
        .arg(&out)
        .output();
    let build = match run {
        Ok(o) if o.status.success() => std::fs::read(&out).unwrap(),
        Ok(o) => panic!("patch.py failed: {}", String::from_utf8_lossy(&o.stderr)),
        Err(e) => {
            eprintln!("skipped: python3 not available ({e})");
            return;
        }
    };
    std::fs::remove_dir_all(&dir).ok();
    assert_ne!(build, stock);
    assert_passes(&build, &stock);
}

/// A build whose start task begins with an illegal instruction faults long before the update
/// check: the gate must fail it, and say why.
#[test]
fn a_build_that_faults_before_the_update_check_fails() {
    let Some(stock) = stock() else { return };
    const START_TASK: u32 = 0x0C0F_1558;
    let mut image = UpdateFile::parse(&stock).unwrap().image;
    let at = (START_TASK - IMAGE_BASE) as usize;
    image[at..at + 2].copy_from_slice(&0xFFFFu16.to_be_bytes());
    let broken = repack(&stock, &image).unwrap().file;

    let scripts = scripts();
    let report = gate::run(&broken, &stock, &scripts);
    assert!(!report.passed(), "{report}");
    let Outcome::Fail(why) = &report.checks[0].outcome else {
        panic!("{report}")
    };
    assert!(why.contains("illegal instruction"), "{report}");
    assert!(why.contains("PC 0C0F1558"), "{report}");
    assert_eq!(report.checks[1].outcome, Outcome::Skipped, "{report}");
    assert!(
        matches!(report.checks[2].outcome, Outcome::Fail(_)),
        "{report}"
    );
    // The scripts need the Play page: skipped.
    assert!(
        report.checks[5..]
            .iter()
            .all(|c| c.outcome == Outcome::Skipped),
        "{report}"
    );
}

/// A script that expects what 1.07 does not do fails at its step, with what was there instead.
#[test]
fn a_failing_script_says_where_and_why() {
    let Some(stock) = stock() else { return };
    let text = r#"
name = "wrong on purpose"

[[step]]
until_display = "---"
within = "4s"

[[step]]
until_display = "EMP"
within = "200ms"
"#;
    let s = Script::parse("wrong.toml", text).unwrap();
    let result = script::run_all(&stock, &[s], None, None);
    let [Err(why)] = &result[..] else {
        panic!("{result:?}")
    };
    assert!(
        why.starts_with(
            "wrong.toml:8: until_display = \"EMP\", within = \"200ms\": not shown within 0.20 s; \
             the display showed \"---\""
        ),
        "{why}"
    );
}

// ---------------------------------------------------------------- homemade builds

/// Where the CPU starts in every homemade build.
const ENTRY: u32 = 0x0C08_0800;

const NOP: u16 = 0x0009;
const SLEEP: u16 = 0x001B;
/// An encoding the SH-2A does not define.
const ILLEGAL: u16 = 0xFFFF;

/// `mov.l @(4,PC),r0; jmp @r0; nop; nop; .long to`, at an address that is a multiple of 4.
fn jump(to: u32) -> Vec<u16> {
    vec![0xD001, 0x402B, NOP, NOP, (to >> 16) as u16, to as u16]
}

/// An update file of our own: the image holds the reset vector, then each piece of code at its
/// address, and zeros everywhere else.
fn homemade(code: &[(u32, Vec<u16>)]) -> Vec<u8> {
    let end = code
        .iter()
        .map(|(at, words)| at + 2 * words.len() as u32)
        .max()
        .unwrap();
    let mut image = vec![0u8; (end - IMAGE_BASE) as usize];
    image[0..4].copy_from_slice(&ENTRY.to_be_bytes());
    image[4..8].copy_from_slice(&0x0D00_0000u32.to_be_bytes());
    for (at, words) in code {
        let mut i = (at - IMAGE_BASE) as usize;
        for w in words {
            image[i..i + 2].copy_from_slice(&w.to_be_bytes());
            i += 2;
        }
    }
    let tag = Tag::parse(b"Roland MI059APLIVER.0.00-BLD.00000 homemade test").unwrap();
    pack(&image, &tag)
}

/// Boots like 1.07 as far as the gate can tell without an updater: it reaches the update check,
/// then calls `set_page(_, PLAY_PAGE)`. `set_page` jumps to the updater's FIN without having
/// programmed anything.
fn reaches_the_play_page() -> Vec<u8> {
    let mut check = vec![
        0xD001, 0xE501, /* mov #1,r5 */
        0x400B, /* jsr @r0 */
        NOP,
    ];
    check.extend([(v107::SET_PAGE >> 16) as u16, v107::SET_PAGE as u16]);
    homemade(&[
        (ENTRY, jump(v107::UPDATE_CHECK)),
        (v107::UPDATE_CHECK, check),
        (v107::SET_PAGE, jump(v107::UPDATE_DONE)),
        (v107::UPDATE_DONE, vec![ILLEGAL]),
    ])
}

/// A session that waits for the Play page's `---`, which no homemade build shows.
fn play_page_script() -> Script {
    let text =
        "name = \"shows the Play page\"\n\n[[step]]\nuntil_display = \"---\"\nwithin = \"1s\"\n";
    Script::parse("play.toml", text).unwrap()
}

fn fail_reason(report: &gate::Report, check: usize) -> &str {
    match &report.checks[check].outcome {
        Outcome::Fail(why) => why,
        _ => panic!("check {} did not fail:\n{report}", check + 1),
    }
}

/// The gate's own checks pass as far as the build gets, then it fails the build that cannot
/// update itself: after it, a card could no longer bring the machine back to 1.07.
#[test]
fn a_homemade_build_without_an_updater_fails() {
    let build = reaches_the_play_page();
    let report = gate::run(&build, &build, &[play_page_script()]);
    assert!(!report.passed(), "{report}");
    for check in 0..3 {
        assert!(
            matches!(report.checks[check].outcome, Outcome::Pass(_)),
            "{report}"
        );
    }
    assert_eq!(
        fail_reason(&report, 3),
        "FIN, but only 0 words were programmed",
        "{report}"
    );
    assert_eq!(report.checks[4].outcome, Outcome::Skipped, "{report}");
    // Sessions start by having the build format a card, which this one cannot do.
    assert!(
        fail_reason(&report, 5).starts_with("play.toml: the build could not format a card"),
        "{report}"
    );
}

#[test]
fn a_homemade_build_that_faults_at_once_fails() {
    let build = homemade(&[(ENTRY, vec![ILLEGAL])]);
    let report = gate::run(&build, &build, &[play_page_script()]);
    assert!(!report.passed(), "{report}");
    let why = fail_reason(&report, 0);
    assert!(why.contains("illegal instruction"), "{report}");
    assert!(why.contains("PC 0C080800"), "{report}");
    assert_eq!(report.checks[1].outcome, Outcome::Skipped, "{report}");
    assert_eq!(report.checks[5].outcome, Outcome::Skipped, "{report}");
}

#[test]
fn a_homemade_build_that_sleeps_forever_fails() {
    let build = homemade(&[(ENTRY, vec![SLEEP])]);
    let report = gate::run(&build, &build, &[]);
    assert!(!report.passed(), "{report}");
    assert!(fail_reason(&report, 0).contains("SLEEP"), "{report}");
}

#[test]
fn a_homemade_build_with_a_bad_checksum_fails() {
    let mut build = reaches_the_play_page();
    let at = build.len() - 48 - 2; // the sum, just before the tag
    build[at] ^= 0xFF;
    let report = gate::run(&build, &build, &[]);
    assert!(!report.passed(), "{report}");
    assert!(fail_reason(&report, 0).contains("checksum"), "{report}");
}
