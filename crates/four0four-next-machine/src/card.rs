//! What is on the SD card: a sparse store of 512-byte sectors, laid out like a card from the SD
//! Association's formatter (an MBR and one FAT partition at 4 MB), with file helpers on top of the
//! `fatfs` crate.
//!
//! The SP-404's own formatter marks the MBR: 0xFA in byte 0 and its FAT library's name,
//! [`SP404_MARK`], at byte 32. 1.07 runs an update only from a card with that mark (the check is
//! at 0x0C0E26D0), so [`Card::formatted`] writes it too; [`Card::formatted_on_pc`] doesn't.
//!
//! Sectors never written read as zeros and take no memory, so a 4 GB card costs only what is on
//! it. Cards up to 2 GB are standard-capacity cards with FAT16; larger ones are SDHC with FAT32
//! and 32 KB clusters. Files get the fixed date 1980-01-01, so a card built twice is the same.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use fatfs::{FatType, FileSystem, FormatVolumeOptions, FsOptions};

pub const SECTOR: usize = 512;
/// Where the FAT partition starts, in sectors (4 MB, as the SD formatter aligns it).
pub const PARTITION_START: u64 = 8192;
/// The largest standard-capacity card; anything larger is SDHC.
pub const SDSC_LIMIT: u64 = 2 << 30;
/// The size [`Card::formatted`] and the gate use unless told otherwise.
pub const DEFAULT_SIZE: u64 = 4 << 30;
/// What the SP-404's formatter writes at byte 32 of the MBR.
pub const SP404_MARK: &[u8] = b"Fugue FAT File System 2004-03-03 00:00";

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Card {
    sectors: u64,
    data: BTreeMap<u64, Box<[u8; SECTOR]>>,
    /// The card's write-protect switch.
    pub write_protected: bool,
}

impl fmt::Debug for Card {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Card({} MB, {} sectors stored)",
            self.bytes() >> 20,
            self.data.len()
        )
    }
}

impl Card {
    /// A card of `bytes` (rounded down to whole 512 KB units) with nothing on it.
    pub fn blank(bytes: u64) -> Card {
        Card {
            sectors: (bytes >> 19 << 19) / SECTOR as u64,
            ..Card::default()
        }
    }

    /// A card of `bytes`, partitioned and formatted with an empty FAT file system, marked as
    /// the SP-404 marks the cards it formats.
    pub fn formatted(bytes: u64) -> io::Result<Card> {
        Card::format(bytes, true)
    }

    /// The same, as a computer formats it: no SP-404 mark.
    pub fn formatted_on_pc(bytes: u64) -> io::Result<Card> {
        Card::format(bytes, false)
    }

    /// Whether the MBR carries the SP-404's mark.
    pub fn has_sp404_mark(&self) -> bool {
        self.read_sector(0)[32..32 + SP404_MARK.len()] == *SP404_MARK
    }

    fn format(bytes: u64, mark: bool) -> io::Result<Card> {
        let mut card = Card::blank(bytes);
        if card.sectors < 2 * PARTITION_START {
            return Err(io::Error::other("a card needs at least 8 MB"));
        }
        let part_sectors = card.sectors - PARTITION_START;
        let fat32 = card.is_high_capacity();
        let mut options = FormatVolumeOptions::new()
            .volume_label(*b"SP-404SX   ")
            .volume_id(0x5040_4053);
        options = if fat32 {
            options.fat_type(FatType::Fat32).bytes_per_cluster(32 << 10)
        } else {
            // FAT16 with the smallest cluster that keeps the count under FAT16's limit.
            let bytes = part_sectors * SECTOR as u64;
            let cluster = (bytes / 65_000).next_power_of_two().clamp(2048, 32 << 10);
            options
                .fat_type(FatType::Fat16)
                .bytes_per_cluster(cluster as u32)
        };
        fatfs::format_volume(card.volume(), options)?;

        // The MBR: one primary partition, FAT32 (LBA) or FAT16.
        let mut mbr = [0u8; SECTOR];
        if mark {
            mbr[0] = 0xFA;
            mbr[32..32 + SP404_MARK.len()].copy_from_slice(SP404_MARK);
        }
        let entry = &mut mbr[0x1BE..0x1CE];
        entry[1..4].copy_from_slice(&[0xFE, 0xFF, 0xFF]);
        entry[4] = if fat32 { 0x0C } else { 0x06 };
        entry[5..8].copy_from_slice(&[0xFE, 0xFF, 0xFF]);
        entry[8..12].copy_from_slice(&(PARTITION_START as u32).to_le_bytes());
        entry[12..16].copy_from_slice(&(part_sectors as u32).to_le_bytes());
        mbr[0x1FE..].copy_from_slice(&[0x55, 0xAA]);
        card.write_sector(0, &mbr);

        // fatfs formats as if the volume started the disk; record where it really starts.
        let backup = if fat32 { Some(6) } else { None };
        for s in std::iter::once(0).chain(backup) {
            let mut boot = card.read_sector(PARTITION_START + s);
            boot[0x1C..0x20].copy_from_slice(&(PARTITION_START as u32).to_le_bytes());
            card.write_sector(PARTITION_START + s, &boot);
        }
        Ok(card)
    }

    /// A formatted card of `bytes` holding a copy of `dir` (for example a copy of a real card:
    /// `ROLAND/SP-404SX/...`).
    pub fn from_dir(dir: &Path, bytes: u64) -> io::Result<Card> {
        let mut card = Card::formatted(bytes)?;
        card.put_dir(dir)?;
        Ok(card)
    }

    /// Copies what is in `dir` onto the card, as a computer would: folders already there are kept, files replaced.
    pub fn put_dir(&mut self, dir: &Path) -> io::Result<()> {
        fn copy(card: &mut Card, dir: &Path, to: &str) -> io::Result<()> {
            let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let name = e.file_name().into_string().map_err(|n| {
                    io::Error::new(io::ErrorKind::InvalidData, format!("file name {n:?}"))
                })?;
                let path = format!("{to}/{name}");
                if e.file_type()?.is_dir() {
                    card.create_dir(&path)?;
                    copy(card, &e.path(), &path)?;
                } else {
                    card.write_file(&path, &std::fs::read(e.path())?)?;
                }
            }
            Ok(())
        }
        copy(self, dir, "")
    }

    /// A card holding a raw image (a whole-card dump).
    pub fn from_image(image: &[u8]) -> Card {
        let mut card = Card::blank(image.len() as u64);
        for (i, chunk) in image.as_chunks::<SECTOR>().0.iter().enumerate() {
            card.write_sector(i as u64, chunk);
        }
        card
    }

    /// A card holding the raw image read from `input`, a block at a time: a large image costs
    /// only what is on it, not its size.
    pub fn read_image(input: &mut impl Read) -> io::Result<Card> {
        let mut data = BTreeMap::new();
        let mut block = vec![0u8; 1 << 20];
        let mut s = 0u64;
        loop {
            let mut n = 0;
            while n < block.len() {
                match input.read(&mut block[n..]) {
                    Ok(0) => break,
                    Ok(k) => n += k,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(e),
                }
            }
            for chunk in block[..n].as_chunks::<SECTOR>().0 {
                if chunk.iter().any(|&b| b != 0) {
                    data.insert(s, Box::new(*chunk));
                }
                s += 1;
            }
            if n < block.len() {
                break;
            }
        }
        let mut card = Card::blank(s * SECTOR as u64);
        data.retain(|&k, _| k < card.sectors);
        card.data = data;
        Ok(card)
    }

    /// Writes the whole card as a raw image file of the card's size, sparse: only the sectors
    /// that hold data are written, so on most file systems the rest takes no disk space.
    pub fn write_image_file(&self, file: std::fs::File) -> io::Result<()> {
        file.set_len(0)?;
        file.set_len(self.bytes())?;
        let mut out = io::BufWriter::new(file);
        let mut at = None;
        for (&s, bytes) in &self.data {
            if at != Some(s) {
                out.seek(SeekFrom::Start(s * SECTOR as u64))?;
            }
            out.write_all(&bytes[..])?;
            at = Some(s + 1);
        }
        out.flush()
    }

    /// Writes the whole card as a raw image.
    pub fn write_image(&self, out: &mut impl Write) -> io::Result<()> {
        let zero = [0u8; SECTOR];
        for s in 0..self.sectors {
            out.write_all(self.data.get(&s).map_or(&zero[..], |b| &b[..]))?;
        }
        Ok(())
    }

    pub fn sectors(&self) -> u64 {
        self.sectors
    }

    pub fn bytes(&self) -> u64 {
        self.sectors * SECTOR as u64
    }

    /// SDHC (block addressing, CSD version 2) rather than a standard-capacity card.
    pub fn is_high_capacity(&self) -> bool {
        self.bytes() > SDSC_LIMIT
    }

    pub fn read_sector(&self, s: u64) -> [u8; SECTOR] {
        self.data.get(&s).map_or([0; SECTOR], |b| **b)
    }

    /// Writes sector `s`; writes past the end are dropped.
    pub fn write_sector(&mut self, s: u64, bytes: &[u8; SECTOR]) {
        if s >= self.sectors {
            return;
        }
        if bytes.iter().all(|&b| b == 0) {
            self.data.remove(&s);
        } else {
            self.data.insert(s, Box::new(*bytes));
        }
    }

    /// Erases sectors `first..=last` (they read as zeros).
    pub fn erase(&mut self, first: u64, last: u64) {
        let keys: Vec<u64> = self.data.range(first..=last).map(|(&k, _)| k).collect();
        for k in keys {
            self.data.remove(&k);
        }
    }

    /// The FAT partition as a block device: the first FAT-type partition of the MBR, or the
    /// whole card if there is no MBR (a "superfloppy").
    fn volume(&mut self) -> Volume<'_> {
        let mbr = self.read_sector(0);
        let (start, len) = if mbr[0x1FE..] == [0x55, 0xAA] && is_fat_partition(mbr[0x1C2]) {
            let le = |o: usize| u32::from_le_bytes(mbr[o..o + 4].try_into().unwrap()) as u64;
            (
                le(0x1C6),
                le(0x1CA).min(self.sectors.saturating_sub(le(0x1C6))),
            )
        } else if self.data.is_empty() {
            (PARTITION_START, self.sectors - PARTITION_START)
        } else {
            (0, self.sectors)
        };
        Volume {
            card: self,
            start: start * SECTOR as u64,
            len: len * SECTOR as u64,
            pos: 0,
        }
    }

    /// Runs `f` on the card's file system.
    pub fn with_fs<R>(
        &mut self,
        f: impl FnOnce(&FileSystem<Volume<'_>>) -> io::Result<R>,
    ) -> io::Result<R> {
        let fs = FileSystem::new(self.volume(), FsOptions::new())?;
        let r = f(&fs)?;
        fs.unmount()?;
        Ok(r)
    }

    /// Creates `path` (absolute, `/` separated) and the directories above it.
    pub fn create_dir(&mut self, path: &str) -> io::Result<()> {
        self.with_fs(|fs| {
            let mut dir = fs.root_dir();
            for part in path.split('/').filter(|p| !p.is_empty()) {
                dir = match dir.open_dir(part) {
                    Ok(d) => d,
                    Err(_) => dir.create_dir(part)?,
                };
            }
            Ok(())
        })
    }

    /// Writes a file, replacing any old one and creating the directories above it.
    pub fn write_file(&mut self, path: &str, bytes: &[u8]) -> io::Result<()> {
        let path = path.trim_start_matches('/');
        if let Some((dir, _)) = path.rsplit_once('/') {
            self.create_dir(dir)?;
        }
        self.with_fs(|fs| {
            let mut f = fs.root_dir().create_file(path)?;
            f.truncate()?;
            f.write_all(bytes)
        })
    }

    pub fn read_file(&mut self, path: &str) -> io::Result<Vec<u8>> {
        let path = path.trim_start_matches('/');
        self.with_fs(|fs| {
            let mut v = Vec::new();
            fs.root_dir().open_file(path)?.read_to_end(&mut v)?;
            Ok(v)
        })
    }

    pub fn remove(&mut self, path: &str) -> io::Result<()> {
        let path = path.trim_start_matches('/');
        self.with_fs(|fs| fs.root_dir().remove(path))
    }

    /// The names in a directory (`""` or `"/"` for the root), with sizes; directories have
    /// `None`.
    pub fn list(&mut self, path: &str) -> io::Result<Vec<(String, Option<u64>)>> {
        let path = path.trim_matches('/');
        self.with_fs(|fs| {
            let dir = if path.is_empty() {
                fs.root_dir()
            } else {
                fs.root_dir().open_dir(path)?
            };
            dir.iter()
                .map(|e| e.map(|e| (e.file_name(), (!e.is_dir()).then(|| e.len()))))
                .filter(|e| !matches!(e, Ok((n, _)) if n == "." || n == ".."))
                .collect()
        })
    }
}

/// The card's files for the pads crate (`four0four_next_pads::Pads`): import a sample to a pad,
/// clear a bank, read a pad's sample back.
impl four0four_next_pads::Storage for Card {
    fn read(&mut self, path: &str) -> io::Result<Vec<u8>> {
        self.read_file(path)
    }
    fn write(&mut self, path: &str, bytes: &[u8]) -> io::Result<()> {
        self.write_file(path, bytes)
    }
    fn remove(&mut self, path: &str) -> io::Result<()> {
        Card::remove(self, path)
    }
    fn files(&mut self, dir: &str) -> io::Result<Vec<String>> {
        Ok(self
            .list(dir)?
            .into_iter()
            .filter_map(|(name, size)| size.map(|_| name))
            .collect())
    }
}

fn is_fat_partition(kind: u8) -> bool {
    matches!(kind, 0x01 | 0x04 | 0x06 | 0x0B | 0x0C | 0x0E)
}

/// The FAT partition of a [`Card`] as a byte stream, for `fatfs`.
pub struct Volume<'a> {
    card: &'a mut Card,
    start: u64,
    len: u64,
    pos: u64,
}

impl Read for Volume<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = (buf.len() as u64).min(self.len.saturating_sub(self.pos)) as usize;
        let mut done = 0;
        while done < n {
            let at = self.start + self.pos;
            let (s, o) = (at / SECTOR as u64, (at % SECTOR as u64) as usize);
            let k = (SECTOR - o).min(n - done);
            match self.card.data.get(&s) {
                Some(b) => buf[done..done + k].copy_from_slice(&b[o..o + k]),
                None => buf[done..done + k].fill(0),
            }
            done += k;
            self.pos += k as u64;
        }
        Ok(n)
    }
}

impl Write for Volume<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = (buf.len() as u64).min(self.len.saturating_sub(self.pos)) as usize;
        if n == 0 && !buf.is_empty() {
            return Err(io::Error::new(io::ErrorKind::WriteZero, "end of the card"));
        }
        let mut done = 0;
        while done < n {
            let at = self.start + self.pos;
            let (s, o) = (at / SECTOR as u64, (at % SECTOR as u64) as usize);
            let k = (SECTOR - o).min(n - done);
            let mut sector = self.card.read_sector(s);
            sector[o..o + k].copy_from_slice(&buf[done..done + k]);
            self.card.write_sector(s, &sector);
            done += k;
            self.pos += k as u64;
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for Volume<'_> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let pos = match to {
            SeekFrom::Start(p) => p as i128,
            SeekFrom::End(d) => self.len as i128 + d as i128,
            SeekFrom::Current(d) => self.pos as i128 + d as i128,
        };
        if pos < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "seek before start",
            ));
        }
        self.pos = pos as u64;
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_file_is_sparse_and_reads_back() {
        let mut card = Card::formatted(DEFAULT_SIZE).unwrap();
        card.write_file("/ROLAND/IMPORT/A.WAV", &[7; 3000]).unwrap();
        let path = std::env::temp_dir().join(format!("sp404-card-{}.img", std::process::id()));
        card.write_image_file(std::fs::File::create(&path).unwrap())
            .unwrap();
        let len = std::fs::metadata(&path).unwrap().len();
        let back = Card::read_image(&mut std::fs::File::open(&path).unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(len, DEFAULT_SIZE);
        assert_eq!(back, card);
        // The same bytes as the plain writer.
        let mut plain = Vec::new();
        Card::formatted(16 << 20)
            .unwrap()
            .write_image(&mut plain)
            .unwrap();
        assert_eq!(
            Card::read_image(&mut &plain[..]).unwrap(),
            Card::from_image(&plain)
        );
    }

    #[test]
    fn sdhc_card_has_an_mbr_and_fat32() {
        let mut card = Card::formatted(DEFAULT_SIZE).unwrap();
        assert!(card.is_high_capacity());
        let mbr = card.read_sector(0);
        assert_eq!(mbr[0x1C2], 0x0C);
        assert_eq!(mbr[0x1C6..0x1CA], 8192u32.to_le_bytes());
        let boot = card.read_sector(PARTITION_START);
        assert_eq!(&boot[0x52..0x5A], b"FAT32   ");
        assert_eq!(boot[0x0D], 64, "32 KB clusters");
        assert_eq!(boot[0x1C..0x20], 8192u32.to_le_bytes(), "hidden sectors");
        assert!(card.has_sp404_mark());
        assert!(
            !Card::formatted_on_pc(DEFAULT_SIZE)
                .unwrap()
                .has_sp404_mark()
        );
        card.with_fs(|fs| {
            assert_eq!(fs.fat_type(), FatType::Fat32);
            Ok(())
        })
        .unwrap();
        // Formatting stores only the metadata.
        assert!(card.data.len() < 64, "{}", card.data.len());
    }

    #[test]
    fn small_card_is_standard_capacity_fat16() {
        let mut card = Card::formatted(1 << 30).unwrap();
        assert!(!card.is_high_capacity());
        assert_eq!(card.read_sector(0)[0x1C2], 0x06);
        assert_eq!(
            card.with_fs(|fs| Ok(fs.fat_type())).unwrap(),
            FatType::Fat16
        );
    }

    #[test]
    fn files_round_trip_with_long_names() {
        let mut card = Card::formatted(DEFAULT_SIZE).unwrap();
        let big: Vec<u8> = (0..100_000u32).map(|i| (i * 7) as u8).collect();
        card.write_file("/sp404sx_up.bin", &big).unwrap();
        card.write_file("/ROLAND/SP-404SX/SMPL/A0000001.WAV", b"RIFF")
            .unwrap();
        assert_eq!(card.read_file("/sp404sx_up.bin").unwrap(), big);
        assert_eq!(
            card.list("/ROLAND/SP-404SX/SMPL").unwrap(),
            [("A0000001.WAV".to_string(), Some(4))]
        );
        assert_eq!(
            card.list("/").unwrap(),
            [
                ("sp404sx_up.bin".to_string(), Some(100_000)),
                ("ROLAND".to_string(), None)
            ]
        );
        card.remove("/sp404sx_up.bin").unwrap();
        assert!(card.read_file("/sp404sx_up.bin").is_err());
        // Same steps, same card.
        let mut again = Card::formatted(DEFAULT_SIZE).unwrap();
        again.write_file("/sp404sx_up.bin", &big).unwrap();
        again
            .write_file("/ROLAND/SP-404SX/SMPL/A0000001.WAV", b"RIFF")
            .unwrap();
        again.remove("/sp404sx_up.bin").unwrap();
        assert_eq!(card, again);
    }

    #[test]
    fn raw_image_round_trips() {
        let mut card = Card::formatted(64 << 20).unwrap();
        card.write_file("/a.txt", b"hello").unwrap();
        let mut image = Vec::new();
        card.write_image(&mut image).unwrap();
        assert_eq!(image.len(), 64 << 20);
        let mut back = Card::from_image(&image);
        assert_eq!(back.read_file("/a.txt").unwrap(), b"hello");
    }

    #[test]
    fn a_folder_goes_onto_a_card_again_and_again() {
        let dir = std::env::temp_dir().join(format!("put-dir-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("404NEXT")).unwrap();
        let mut card = Card::formatted(DEFAULT_SIZE).unwrap();
        card.create_dir("/404NEXT").unwrap();
        card.write_file("/404NEXT/OWN.BIN", b"kept").unwrap();
        for text in [&b"first, longer"[..], b"second"] {
            std::fs::write(dir.join("404NEXT/A.BIN"), text).unwrap();
            card.put_dir(&dir).unwrap();
            assert_eq!(card.read_file("/404NEXT/A.BIN").unwrap(), text);
        }
        assert_eq!(card.read_file("/404NEXT/OWN.BIN").unwrap(), b"kept");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
