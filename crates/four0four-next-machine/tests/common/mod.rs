//! The fork's build for the tests that need it: the update file and the files for the card's `/404NEXT`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use four0four_next_machine::card::Card;

#[allow(dead_code)]
pub mod drums;

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub struct Build {
    pub update: Vec<u8>,
    /// Name and bytes: the extension and its plugins.
    pub files: Vec<(&'static str, Vec<u8>)>,
}

const FILES: [&str; 8] = [
    "BROWSER.BIN",
    "SIDECHN.PLG",
    "STEPS.PLG",
    "DRUMS.PLG",
    "RENDER.PLG",
    "GENERATE.PLG",
    "CONVERT.PLG",
    "TRIM.PLG",
];

impl Build {
    /// The build in this folder.
    #[allow(dead_code)]
    pub fn from_dir(dir: &Path) -> Build {
        let read = |f: &str| std::fs::read(dir.join(f)).unwrap();
        Build {
            update: read("sp404sx_up.bin"),
            files: FILES.iter().map(|f| (*f, read(f))).collect(),
        }
    }

    /// Puts the extension and the plugins on the card.
    pub fn install(&self, card: &mut Card) {
        card.create_dir("/404NEXT").unwrap();
        for (name, bytes) in &self.files {
            card.write_file(&format!("/404NEXT/{name}"), bytes).unwrap();
        }
    }
}

/// The build, made once for all the tests of a file. None, with the reason printed, when `official/` does not
/// hold the stock file, or when python3 or the SH cross compiler (`sh4-linux-gnu-gcc`, on PATH) is missing.
/// `FIRMWARE_BUILD`: a folder that holds a build already (build.py -o <folder>/sp404sx_up.bin): making one takes
/// a minute.
pub fn build() -> Option<&'static Build> {
    static BUILD: OnceLock<Option<Build>> = OnceLock::new();
    BUILD
        .get_or_init(|| {
            if let Ok(dir) = std::env::var("FIRMWARE_BUILD") {
                return Some(Build::from_dir(Path::new(&dir)));
            }
            let stock = root().join("official/sp404sx_sys_v107/sp404sx_up.bin");
            if !stock.exists() {
                eprintln!("skipped: {} not found (see README)", stock.display());
                return None;
            }
            let dir = std::env::temp_dir().join(format!("404next-build-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let run = Command::new("python3")
                .arg("-I")
                .arg("src/tools/build.py")
                .arg(&stock)
                .arg("-o")
                .arg(dir.join("sp404sx_up.bin"))
                .current_dir(root().join("firmware"))
                .output();
            let build = match run {
                Ok(o) if o.status.success() => Some(Build::from_dir(&dir)),
                Ok(o) => {
                    eprintln!(
                        "skipped: build.py failed (is sh4-linux-gnu-gcc on PATH?): {}",
                        String::from_utf8_lossy(&o.stderr)
                    );
                    None
                }
                Err(e) => {
                    eprintln!("skipped: python3 not available ({e})");
                    None
                }
            };
            std::fs::remove_dir_all(&dir).ok();
            build
        })
        .as_ref()
}
