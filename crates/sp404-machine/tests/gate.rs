//! The flash gate on Roland's 1.07 file, on EXTRAfirmware v2.30 and on a deliberately broken
//! build, with the scripted sessions in `tests/scripts/`. Skipped when `official/` does not hold
//! the stock file; the v2.30 check also needs python3, to run the fork's patcher.

use std::path::{Path, PathBuf};
use std::process::Command;

use sp404_image::{UpdateFile, repack};
use sp404_machine::IMAGE_BASE;
use sp404_machine::gate::{self, Outcome};
use sp404_machine::script::{self, Script};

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
fn extrafirmware_v2_30_passes_the_gate() {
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
    let result = script::run_all(&stock, &[s]);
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
