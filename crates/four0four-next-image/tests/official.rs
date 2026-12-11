//! Checks against Roland's 1.07 update file. Skipped when `official/` does not hold it (as in CI):
//! the file is not ours to redistribute.

use std::path::{Path, PathBuf};
use std::process::Command;

use four0four_next_image::{TagKind, UpdateFile, pack, repack};
use sha2::{Digest, Sha256};

const STOCK_SHA256: &str = "be533c349cf248ed9bf7236c926b11bb58bafc7946e5314a8736391e7b71b13e";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The release's SHA-256, from the patch data both patchers use (firmware/docs/patch-data.js).
fn release_sha256() -> String {
    let data = std::fs::read_to_string(root().join("firmware/docs/patch-data.js")).unwrap();
    let out = &data[data.find("\"output\"").unwrap()..];
    let at = out.find("\"sha256\":\"").unwrap() + "\"sha256\":\"".len();
    out[at..at + 64].to_string()
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The stock file, or `None` (with a note) when it is not there.
fn stock() -> Option<Vec<u8>> {
    let path = root().join("official/sp404sx_sys_v107/sp404sx_up.bin");
    match std::fs::read(&path) {
        Ok(file) => {
            assert_eq!(
                sha256(&file),
                STOCK_SHA256,
                "{} is not Roland's 1.07 file",
                path.display()
            );
            Some(file)
        }
        Err(_) => {
            eprintln!("skipped: {} not found (see README)", path.display());
            None
        }
    }
}

#[test]
fn reads_the_stock_file() {
    let Some(file) = stock() else { return };
    let f = UpdateFile::parse(&file).unwrap();
    assert_eq!(f.image.len(), 0xB8FF4);
    assert_eq!(f.tag.kind(), Some(TagKind::Application));
    assert_eq!(f.tag.version(), Some("1.07"));
    // Reset vector: PC 0x0C080800, SP 0x0D000000.
    assert_eq!(
        &f.image[..8],
        &[0x0C, 0x08, 0x08, 0x00, 0x0D, 0x00, 0x00, 0x00]
    );
}

#[test]
fn pack_rebuilds_the_stock_file_byte_for_byte() {
    let Some(file) = stock() else { return };
    let f = UpdateFile::parse(&file).unwrap();
    assert!(
        pack(&f.image, &f.tag) == file,
        "pack differs from Roland's file"
    );
}

#[test]
fn repack_without_changes_is_the_stock_file() {
    let Some(file) = stock() else { return };
    let f = UpdateFile::parse(&file).unwrap();
    let r = repack(&file, &f.image).unwrap();
    assert_eq!(r.rewritten, 0);
    assert!(r.file == file);
}

/// The release patch.py makes (404Next, built on EXTRAfirmware): its hash is the one in the patch data, and our
/// repack of its image onto the stock file must give the same bytes.
#[test]
fn repack_matches_the_release() {
    let Some(file) = stock() else { return };
    let dir =
        std::env::temp_dir().join(format!("four0four-next-image-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("sp404sx_up.bin");
    let run = Command::new("python3")
        .arg("-I")
        .arg(root().join("firmware/patch.py"))
        .arg(root().join("official/sp404sx_sys_v107/sp404sx_up.bin"))
        .arg("-o")
        .arg(&out)
        .output();
    let release = match run {
        Ok(o) if o.status.success() => std::fs::read(&out).unwrap(),
        Ok(o) => panic!("patch.py failed: {}", String::from_utf8_lossy(&o.stderr)),
        Err(e) => {
            eprintln!("skipped: python3 not available ({e})");
            return;
        }
    };
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(sha256(&release), release_sha256());

    let patched = UpdateFile::parse(&release).unwrap();
    let r = repack(&file, &patched.image).unwrap();
    assert!(r.file == release, "repack differs from the release");
}
