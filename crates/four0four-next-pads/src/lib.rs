//! The pads on an SP-404SX/A card: `ROLAND/SP-404SX/SMPL/PAD_INFO.BIN` and the pad samples
//! (`A0000001.WAV` for A1 … `J0000012.WAV` for J12), on any [`Storage`]: a real card's folder
//! ([`Folder`]), or the emulator's card.
//!
//! The format, and this code's first form, come from the SP404SXWaveConverter (same author),
//! after the [SP-404SX sample format notes](https://gist.github.com/threedaymonk/701ca30e5d363caa288986ad972ab3e0)
//! and the PAD_INFO parser in uttori-data-tools. Pad settings this code doesn't know are kept.
//!
//! `PAD_INFO.BIN` holds 120 records of 32 bytes, big-endian: the sample's original start and end
//! (byte offsets in its file), its start and end as played, the level (16), loop (18), gate (19),
//! reverse (20), a byte the import sets to 1 (21), the channels (22), and two tempos in tenths
//! of a BPM (24, 28).

mod audio;
pub mod pattern;

pub use audio::{Audio, DATA_OFFSET, PAD_RATE};
pub use pattern::{Hit, Pattern, PatternError, parse_hit, pattern_path};

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::str::FromStr;

pub const BANKS: usize = 10;
pub const PADS_PER_BANK: usize = 12;
pub const RECORD_SIZE: usize = 32;
pub const PAD_INFO_SIZE: usize = BANKS * PADS_PER_BANK * RECORD_SIZE;
/// The pads' folder, from the card's root.
pub const SAMPLE_DIR: &str = "ROLAND/SP-404SX/SMPL";
const PAD_INFO: &str = "ROLAND/SP-404SX/SMPL/PAD_INFO.BIN";
const EXTENSIONS: [&str; 3] = ["WAV", "AIF", "AIFF"];

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

/// Files on a card, by path from its root with `/` between names. Names match without regard to
/// letter case, as on the card's FAT file system.
pub trait Storage {
    fn read(&mut self, path: &str) -> io::Result<Vec<u8>>;
    /// Writes a file, replacing an old one and creating the folders above it.
    fn write(&mut self, path: &str, bytes: &[u8]) -> io::Result<()>;
    fn remove(&mut self, path: &str) -> io::Result<()>;
    /// The names of the files (not folders) in a folder.
    fn files(&mut self, dir: &str) -> io::Result<Vec<String>>;
}

impl<T: Storage + ?Sized> Storage for &mut T {
    fn read(&mut self, path: &str) -> io::Result<Vec<u8>> {
        (**self).read(path)
    }
    fn write(&mut self, path: &str, bytes: &[u8]) -> io::Result<()> {
        (**self).write(path, bytes)
    }
    fn remove(&mut self, path: &str) -> io::Result<()> {
        (**self).remove(path)
    }
    fn files(&mut self, dir: &str) -> io::Result<Vec<String>> {
        (**self).files(dir)
    }
}

/// A card's root folder on the host: a mounted card, or a copy of one.
pub struct Folder {
    pub root: PathBuf,
}

impl Folder {
    pub fn new(root: impl AsRef<Path>) -> Folder {
        Folder {
            root: root.as_ref().to_path_buf(),
        }
    }

    /// The host path of `path`, each name matched without regard to case where it exists.
    fn resolve(&self, path: &str) -> PathBuf {
        let mut at = self.root.clone();
        for part in path.split('/').filter(|p| !p.is_empty()) {
            let found = std::fs::read_dir(&at).ok().and_then(|entries| {
                entries
                    .flatten()
                    .map(|e| e.file_name())
                    .find(|n| n.to_str().is_some_and(|n| n.eq_ignore_ascii_case(part)))
            });
            at.push(found.unwrap_or_else(|| part.into()));
        }
        at
    }
}

impl Storage for Folder {
    fn read(&mut self, path: &str) -> io::Result<Vec<u8>> {
        std::fs::read(self.resolve(path))
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> io::Result<()> {
        let target = self.resolve(path);
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(target, bytes)
    }

    fn remove(&mut self, path: &str) -> io::Result<()> {
        std::fs::remove_file(self.resolve(path))
    }

    fn files(&mut self, dir: &str) -> io::Result<Vec<String>> {
        std::fs::read_dir(self.resolve(dir))?
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| Ok(e.file_name().to_string_lossy().into_owned()))
            .collect()
    }
}

/// A pad: bank A–J, number 1–12.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PadId {
    pub bank: char,
    pub number: u8,
}

impl PadId {
    pub fn new(bank: char, number: u8) -> Option<PadId> {
        let bank = bank.to_ascii_uppercase();
        (('A'..='J').contains(&bank) && (1..=12).contains(&number))
            .then_some(PadId { bank, number })
    }

    /// 0 for A1 … 119 for J12.
    pub fn index(self) -> usize {
        (self.bank as usize - 'A' as usize) * PADS_PER_BANK + usize::from(self.number - 1)
    }

    pub fn from_index(index: usize) -> Option<PadId> {
        (index < BANKS * PADS_PER_BANK)
            .then(|| {
                PadId::new(
                    (b'A' + (index / PADS_PER_BANK) as u8) as char,
                    (index % 12 + 1) as u8,
                )
            })
            .flatten()
    }

    /// The sample's file name without its extension: `A0000001` for A1.
    pub fn stem(self) -> String {
        format!("{}{:07}", self.bank, self.number)
    }
}

impl fmt::Display for PadId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.bank, self.number)
    }
}

impl FromStr for PadId {
    type Err = io::Error;

    /// `A1`, `j12`, …
    fn from_str(s: &str) -> io::Result<PadId> {
        let mut chars = s.trim().chars();
        let bank = chars.next().ok_or_else(|| invalid("no pad given"))?;
        chars
            .as_str()
            .parse()
            .ok()
            .and_then(|n| PadId::new(bank, n))
            .ok_or_else(|| invalid(format!("{s:?} is not a pad (A1 to J12)")))
    }
}

/// A pad's settings as `PAD_INFO.BIN` holds them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PadSettings {
    pub level: u8,
    pub loop_mode: u8,
    pub gate: u8,
    pub reverse: u8,
}

/// A pad's record and its sample file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pad {
    pub id: PadId,
    /// The sample's file name in [`SAMPLE_DIR`], if it has one.
    pub file: Option<String>,
    pub start: u32,
    pub end: u32,
    pub channels: u8,
    pub settings: PadSettings,
}

/// A fresh import's record, as 1.07's own import writes it: the whole sample, level 127, gate
/// off (it plays to its end), 120 BPM. (1.07 formats empty pads with the gate byte at 1.)
fn pad_record(end: u32, channels: u8) -> [u8; RECORD_SIZE] {
    let mut r = [0; RECORD_SIZE];
    for (offset, value) in [(0, DATA_OFFSET), (4, end), (8, DATA_OFFSET), (12, end)] {
        r[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
    }
    r[16] = 127;
    r[21] = 1;
    r[22] = channels;
    r[24..28].copy_from_slice(&1200u32.to_be_bytes());
    r[28..32].copy_from_slice(&1200u32.to_be_bytes());
    r
}

/// An empty pad's record, as 1.07 formats it: no audio, stereo, gate byte 1.
fn empty_record() -> [u8; RECORD_SIZE] {
    let mut r = pad_record(DATA_OFFSET, 2);
    r[19] = 1;
    r
}

/// The pads of a card.
pub struct Pads<S: Storage> {
    storage: S,
    info: Vec<u8>,
    files: Vec<String>,
}

impl<S: Storage> Pads<S> {
    /// Opens a card the SP-404 has formatted (its `PAD_INFO.BIN` is needed).
    pub fn open(mut storage: S) -> io::Result<Pads<S>> {
        let info = storage.read(PAD_INFO).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("no {PAD_INFO} ({e}): format the card on the SP-404 first"),
            )
        })?;
        if info.len() != PAD_INFO_SIZE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{PAD_INFO} is {} bytes, not {PAD_INFO_SIZE}", info.len()),
            ));
        }
        let files = storage.files(SAMPLE_DIR)?;
        Ok(Pads {
            storage,
            info,
            files,
        })
    }

    pub fn into_storage(self) -> S {
        self.storage
    }

    fn file_of(&self, id: PadId) -> Option<String> {
        let stem = id.stem();
        self.files
            .iter()
            .find(|f| {
                EXTENSIONS
                    .iter()
                    .any(|e| f.eq_ignore_ascii_case(&format!("{stem}.{e}")))
            })
            .cloned()
    }

    pub fn pad(&self, id: PadId) -> Pad {
        let r = &self.info[id.index() * RECORD_SIZE..][..RECORD_SIZE];
        let word = |o: usize| u32::from_be_bytes([r[o], r[o + 1], r[o + 2], r[o + 3]]);
        Pad {
            id,
            file: self.file_of(id),
            start: word(8),
            end: word(12),
            channels: r[22],
            settings: PadSettings {
                level: r[16],
                loop_mode: r[18],
                gate: r[19],
                reverse: r[20],
            },
        }
    }

    pub fn pads(&self) -> Vec<Pad> {
        (0..BANKS * PADS_PER_BANK)
            .filter_map(PadId::from_index)
            .map(|id| self.pad(id))
            .collect()
    }

    /// Removes the pad's sample files, whatever their extension.
    fn remove_files(&mut self, id: PadId) -> io::Result<()> {
        while let Some(f) = self.file_of(id) {
            self.storage.remove(&format!("{SAMPLE_DIR}/{f}"))?;
            self.files.retain(|x| x != &f);
        }
        Ok(())
    }

    fn set_record(&mut self, id: PadId, record: [u8; RECORD_SIZE]) -> io::Result<()> {
        self.info[id.index() * RECORD_SIZE..][..RECORD_SIZE].copy_from_slice(&record);
        self.storage.write(PAD_INFO, &self.info)
    }

    /// Puts `audio` on the pad, replacing its sample, with a fresh import's settings.
    pub fn import(&mut self, id: PadId, audio: &Audio) -> io::Result<()> {
        let file = audio.pad_file(id.index())?;
        let end = DATA_OFFSET + audio.data.len() as u32;
        self.remove_files(id)?;
        let name = format!("{}.WAV", id.stem());
        self.storage.write(&format!("{SAMPLE_DIR}/{name}"), &file)?;
        self.files.push(name);
        self.set_record(id, pad_record(end, audio.channels as u8))
    }

    /// Reads a WAV or AIFF file's bytes and puts it on the pad (see [`Audio::from_file_bytes`]).
    pub fn import_file_bytes(&mut self, id: PadId, bytes: &[u8]) -> io::Result<()> {
        self.import(id, &Audio::from_file_bytes(bytes)?)
    }

    /// Empties the pad.
    pub fn delete(&mut self, id: PadId) -> io::Result<()> {
        self.remove_files(id)?;
        self.set_record(id, empty_record())
    }

    /// Empties every pad of `bank`, or of the card; pads already empty are left as they are.
    pub fn clear(&mut self, bank: Option<char>) -> io::Result<usize> {
        let mut n = 0;
        for id in (0..BANKS * PADS_PER_BANK).filter_map(PadId::from_index) {
            if bank.is_none_or(|b| b.eq_ignore_ascii_case(&id.bank)) && self.file_of(id).is_some() {
                self.delete(id)?;
                n += 1;
            }
        }
        Ok(n)
    }

    /// The pad's sample as stored (a WAV pad sample; AIFF pads are refused).
    pub fn sample(&mut self, id: PadId) -> io::Result<Audio> {
        let f = self
            .file_of(id)
            .ok_or_else(|| invalid(format!("{id} is empty")))?;
        Audio::from_pad_file(&self.storage.read(&format!("{SAMPLE_DIR}/{f}"))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Files in memory, names matched without case.
    #[derive(Default)]
    struct Memory(BTreeMap<String, Vec<u8>>);

    impl Storage for Memory {
        fn read(&mut self, path: &str) -> io::Result<Vec<u8>> {
            self.0
                .get(&path.to_ascii_uppercase())
                .cloned()
                .ok_or_else(|| io::ErrorKind::NotFound.into())
        }
        fn write(&mut self, path: &str, bytes: &[u8]) -> io::Result<()> {
            self.0.insert(path.to_ascii_uppercase(), bytes.to_vec());
            Ok(())
        }
        fn remove(&mut self, path: &str) -> io::Result<()> {
            self.0
                .remove(&path.to_ascii_uppercase())
                .map(|_| ())
                .ok_or_else(|| io::ErrorKind::NotFound.into())
        }
        fn files(&mut self, dir: &str) -> io::Result<Vec<String>> {
            let prefix = format!("{}/", dir.to_ascii_uppercase());
            Ok(self
                .0
                .keys()
                .filter_map(|k| k.strip_prefix(&prefix))
                .filter(|n| !n.contains('/'))
                .map(String::from)
                .collect())
        }
    }

    fn formatted() -> Memory {
        let mut m = Memory::default();
        let info: Vec<u8> = (0..120).flat_map(|_| empty_record()).collect();
        m.write(PAD_INFO, &info).unwrap();
        m
    }

    #[test]
    fn pad_names_parse_and_map_to_records() {
        let id: PadId = "c4".parse().unwrap();
        assert_eq!(
            (id.bank, id.number, id.index(), id.stem()),
            ('C', 4, 27, "C0000004".into())
        );
        assert_eq!(PadId::from_index(119), PadId::new('J', 12));
        assert!("K1".parse::<PadId>().is_err());
        assert!("A13".parse::<PadId>().is_err());
        assert!("A0".parse::<PadId>().is_err());
    }

    #[test]
    fn import_replace_and_delete_touch_only_their_pad() {
        let mut pads = Pads::open(formatted()).unwrap();
        let before = pads.info.clone();
        let id = PadId::new('C', 4).unwrap();
        let mono = Audio::from_samples(44_100, 1, &[1, 2, 3, 4]);
        pads.import(id, &mono).unwrap();
        let pad = pads.pad(id);
        assert_eq!(pad.file.as_deref(), Some("C0000004.WAV"));
        assert_eq!(
            (pad.start, pad.end, pad.channels, pad.settings.level),
            (512, 520, 1, 127)
        );
        let i = id.index() * RECORD_SIZE;
        assert_eq!(pads.info[..i], before[..i]);
        assert_eq!(pads.info[i + RECORD_SIZE..], before[i + RECORD_SIZE..]);
        assert_eq!(pads.sample(id).unwrap(), mono);

        let stereo = Audio::from_samples(44_100, 2, &[5, 6, 7, 8]);
        pads.import(id, &stereo).unwrap();
        assert_eq!(pads.pad(id).channels, 2);
        assert_eq!(pads.sample(id).unwrap(), stereo);

        // The card reopened sees the same.
        let mut pads = Pads::open(pads.into_storage()).unwrap();
        assert_eq!(pads.sample(id).unwrap(), stereo);
        pads.delete(id).unwrap();
        assert_eq!(pads.info, before);
        assert!(pads.pad(id).file.is_none());
        assert!(
            pads.storage
                .files(SAMPLE_DIR)
                .unwrap()
                .iter()
                .all(|f| f == "PAD_INFO.BIN")
        );
    }

    #[test]
    fn records_match_what_1_07_writes() {
        // Read back from 1.07 in the emulator: a pad it formats, and a mono pad its import makes
        // of 22050 frames (end 0xAE44).
        let formatted = [
            0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0x7F, 0, 0, 1, 0, 1, 2, 0, 0, 0, 4,
            0xB0, 0, 0, 4, 0xB0,
        ];
        let imported = [
            0, 0, 2, 0, 0, 0, 0xAE, 0x44, 0, 0, 2, 0, 0, 0, 0xAE, 0x44, 0x7F, 0, 0, 0, 0, 1, 1, 0,
            0, 0, 4, 0xB0, 0, 0, 4, 0xB0,
        ];
        assert_eq!(empty_record(), formatted);
        assert_eq!(pad_record(0xAE44, 1), imported);
    }

    #[test]
    fn an_aiff_pad_is_replaced_by_a_wav() {
        let mut m = formatted();
        m.write(&format!("{SAMPLE_DIR}/A0000001.AIF"), b"old")
            .unwrap();
        let mut pads = Pads::open(m).unwrap();
        let a1 = PadId::new('A', 1).unwrap();
        assert_eq!(pads.pad(a1).file.as_deref(), Some("A0000001.AIF"));
        pads.import(a1, &Audio::from_samples(44_100, 1, &[9]))
            .unwrap();
        assert_eq!(pads.pad(a1).file.as_deref(), Some("A0000001.WAV"));
        assert!(
            pads.storage
                .read(&format!("{SAMPLE_DIR}/A0000001.AIF"))
                .is_err()
        );
    }

    #[test]
    fn clear_empties_a_bank_or_the_card() {
        let mut pads = Pads::open(formatted()).unwrap();
        let s = Audio::from_samples(44_100, 1, &[1]);
        for p in ["A1", "A12", "B3"] {
            pads.import(p.parse().unwrap(), &s).unwrap();
        }
        assert_eq!(pads.clear(Some('a')).unwrap(), 2);
        assert!(pads.pad("B3".parse().unwrap()).file.is_some());
        assert_eq!(pads.clear(None).unwrap(), 1);
        assert!(pads.pads().iter().all(|p| p.file.is_none()));
    }

    #[test]
    fn an_unformatted_card_is_refused() {
        let e = Pads::open(Memory::default()).err().unwrap();
        assert!(e.to_string().contains("format the card"), "{e}");
        let mut m = Memory::default();
        m.write(PAD_INFO, &[0; 31]).unwrap();
        assert!(Pads::open(m).is_err());
    }

    #[test]
    fn a_folder_matches_names_without_case() {
        let root = std::env::temp_dir().join(format!("four0four-next-pads-{}", std::process::id()));
        let smpl = root.join("Roland/Sp-404sx/smpl");
        std::fs::create_dir_all(&smpl).unwrap();
        let info: Vec<u8> = (0..120).flat_map(|_| empty_record()).collect();
        std::fs::write(smpl.join("pad_info.bin"), &info).unwrap();
        let mut pads = Pads::open(Folder::new(&root)).unwrap();
        let a = Audio::from_samples(44_100, 2, &[1, -1]);
        pads.import("B2".parse().unwrap(), &a).unwrap();
        assert!(smpl.join("B0000002.WAV").is_file());
        assert_eq!(
            std::fs::read(smpl.join("pad_info.bin")).unwrap()[13 * 32 + 22],
            2
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
