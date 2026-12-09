//! The flash gate on Roland's 1.07 file, on EXTRAfirmware v2.30 and on a deliberately broken
//! build. Skipped when `official/` does not hold the stock file; the v2.30 check also needs
//! python3, to run the fork's patcher.

use std::path::{Path, PathBuf};
use std::process::Command;

use sp404_image::{UpdateFile, repack};
use sp404_machine::IMAGE_BASE;
use sp404_machine::gate::{self, Outcome};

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

fn assert_passes(build: &[u8], stock: &[u8]) {
    let report = gate::run(build, stock);
    assert!(report.passed(), "{report}");
    assert_eq!(report.checks.len(), 5, "{report}");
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

    let report = gate::run(&broken, &stock);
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
}
