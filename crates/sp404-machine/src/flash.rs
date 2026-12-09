//! The NOR flash on CS0: 4 MB, 16-bit, AMD/Spansion command set with a CFI query.
//!
//! The application reads the geometry through CFI (0x0C0D21AC: command 0x98 at word 0x55, then the
//! erase-region table at words 0x2C–0x34) and programs with the usual unlock cycles (0xAA at word
//! 0x555, 0x55 at word 0x2AA). The real part is not known. This model reports 64 uniform 64 KB
//! sectors, which fits everything the application touches (the bootloader's 512 KB, the
//! application at 0x80000 and data in the top three 64 KB sectors).
//!
//! Program and erase complete at once: a status read after them returns the array data, which
//! both the DQ7 data-polling and the DQ6 toggle algorithms take as "done".

/// Flash size in bytes.
pub const SIZE: usize = 4 << 20;
/// Sector size in bytes.
pub const SECTOR: usize = 64 << 10;

/// Autoselect codes: Spansion, and a device code standing for "4 MB uniform-sector part".
const MANUFACTURER: u16 = 0x0001;
const DEVICE: u16 = 0x227E;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Array,
    Cfi,
    Autoselect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    Idle,
    /// After 0xAA at 0x555.
    Unlock1,
    /// After 0xAA, 0x55.
    Unlock2,
    /// After 0xA0: the next write programs one word.
    Program,
}

#[derive(Clone)]
pub struct Flash {
    data: Vec<u8>,
    mode: Mode,
    command: Command,
    /// 0x80 was given: the next unlocked command may be a sector or chip erase.
    erase_setup: bool,
    /// Words programmed and sectors erased since power-on, for reports.
    pub programmed: u64,
    pub erased: u64,
}

impl Default for Flash {
    fn default() -> Self {
        Flash::erased()
    }
}

impl Flash {
    /// A blank (all 0xFF) flash.
    pub fn erased() -> Flash {
        Flash {
            data: vec![0xFF; SIZE],
            mode: Mode::Array,
            command: Command::Idle,
            erase_setup: false,
            programmed: 0,
            erased: 0,
        }
    }

    /// The flash after a power cycle: same contents, back in read mode, counters cleared.
    pub fn power_on(&mut self) {
        let data = std::mem::take(&mut self.data);
        *self = Flash {
            data,
            ..Flash::erased()
        };
    }

    /// Fills `bytes` at `offset`, as if programmed earlier (direct boot).
    pub fn load(&mut self, offset: usize, bytes: &[u8]) {
        self.data[offset..offset + bytes.len()].copy_from_slice(bytes);
    }

    pub fn contents(&self) -> &[u8] {
        &self.data
    }

    /// A 16-bit read at byte `offset` (even).
    pub fn read16(&self, offset: usize) -> u16 {
        let word = offset / 2;
        match self.mode {
            Mode::Array => u16::from_be_bytes([self.data[offset], self.data[offset + 1]]),
            Mode::Cfi => cfi(word & 0xFF),
            Mode::Autoselect => match word & 0xFF {
                0 => MANUFACTURER,
                1 => DEVICE,
                _ => 0,
            },
        }
    }

    pub fn read8(&self, offset: usize) -> u8 {
        let w = self.read16(offset & !1);
        if offset & 1 == 0 {
            (w >> 8) as u8
        } else {
            w as u8
        }
    }

    /// A 16-bit write at byte `offset` (even): a command cycle.
    pub fn write16(&mut self, offset: usize, value: u16) {
        let word = (offset / 2) & 0x7FF;
        let v = value & 0xFF;
        if self.command == Command::Program {
            let at = offset & !1;
            let old = u16::from_be_bytes([self.data[at], self.data[at + 1]]);
            // Programming only clears bits.
            self.data[at..at + 2].copy_from_slice(&(old & value).to_be_bytes());
            self.programmed += 1;
            self.command = Command::Idle;
            return;
        }
        if v == 0xF0 {
            self.mode = Mode::Array;
            self.command = Command::Idle;
            self.erase_setup = false;
            return;
        }
        self.command = match (self.command, word, v) {
            (Command::Idle, 0x55, 0x98) => {
                self.mode = Mode::Cfi;
                Command::Idle
            }
            (Command::Idle, 0x555, 0xAA) => Command::Unlock1,
            (Command::Unlock1, 0x2AA, 0x55) => Command::Unlock2,
            (Command::Unlock2, _, 0x30) if self.erase_setup => {
                let start = offset / SECTOR * SECTOR;
                self.data[start..start + SECTOR].fill(0xFF);
                self.erased += 1;
                self.erase_setup = false;
                Command::Idle
            }
            (Command::Unlock2, 0x555, 0x10) if self.erase_setup => {
                self.data.fill(0xFF);
                self.erased += (SIZE / SECTOR) as u64;
                self.erase_setup = false;
                Command::Idle
            }
            (Command::Unlock2, 0x555, 0xA0) => Command::Program,
            (Command::Unlock2, 0x555, 0x80) => {
                self.erase_setup = true;
                Command::Idle
            }
            (Command::Unlock2, 0x555, 0x90) => {
                self.mode = Mode::Autoselect;
                Command::Idle
            }
            (Command::Unlock2, 0x555, 0x98) => {
                self.mode = Mode::Cfi;
                Command::Idle
            }
            _ => {
                self.erase_setup = false;
                Command::Idle
            }
        };
    }
}

/// The CFI query table, by word offset.
fn cfi(word: usize) -> u16 {
    let size_log2 = SIZE.trailing_zeros() as u16;
    let sectors = (SIZE / SECTOR - 1) as u16;
    let sector_256 = (SECTOR / 256) as u16;
    match word {
        0x10 => b'Q' as u16,
        0x11 => b'R' as u16,
        0x12 => b'Y' as u16,
        0x13 => 0x02, // primary command set: AMD/Fujitsu standard
        0x15 => 0x40, // primary extended table at word 0x40
        0x1B => 0x27, // Vcc 2.7–3.6 V
        0x1C => 0x36,
        0x1F => 0x04, // typical word program 16 µs
        0x21 => 0x0A, // typical sector erase 1 s
        0x23 => 0x05,
        0x25 => 0x04,
        0x27 => size_log2,
        0x28 => 0x02, // x8/x16 interface
        0x2C => 0x01, // one erase region
        0x2D => sectors & 0xFF,
        0x2E => sectors >> 8,
        0x2F => sector_256 & 0xFF,
        0x30 => sector_256 >> 8,
        0x40 => b'P' as u16,
        0x41 => b'R' as u16,
        0x42 => b'I' as u16,
        0x43 => b'1' as u16,
        0x44 => b'3' as u16,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unlock(f: &mut Flash) {
        f.write16(0x555 * 2, 0xAA);
        f.write16(0x2AA * 2, 0x55);
    }

    #[test]
    fn cfi_query_reports_the_geometry() {
        let mut f = Flash::erased();
        f.write16(0x55 * 2, 0x98);
        let q: Vec<u16> = (0x10..0x13).map(|w| f.read16(w * 2)).collect();
        assert_eq!(q, [0x51, 0x52, 0x59]);
        assert_eq!(1 << f.read16(0x27 * 2), SIZE);
        assert_eq!(f.read16(0x2C * 2), 1);
        let count = (f.read16(0x2D * 2) | f.read16(0x2E * 2) << 8) as usize + 1;
        let size = (f.read16(0x2F * 2) as usize | (f.read16(0x30 * 2) as usize) << 8) * 256;
        assert_eq!(count * size, SIZE);
        f.write16(0, 0xF0);
        assert_eq!(f.read16(0x20), 0xFFFF);
    }

    #[test]
    fn programs_and_erases() {
        let mut f = Flash::erased();
        unlock(&mut f);
        f.write16(0x555 * 2, 0xA0);
        f.write16(0x3E_0002, 0x1234);
        assert_eq!(f.read16(0x3E_0002), 0x1234);
        // Programming cannot set bits.
        unlock(&mut f);
        f.write16(0x555 * 2, 0xA0);
        f.write16(0x3E_0002, 0xFF00);
        assert_eq!(f.read16(0x3E_0002), 0x1200);
        // A write without the unlock cycles changes nothing.
        f.write16(0x3E_0004, 0x0000);
        assert_eq!(f.read16(0x3E_0004), 0xFFFF);

        unlock(&mut f);
        f.write16(0x555 * 2, 0x80);
        unlock(&mut f);
        f.write16(0x3E_8000, 0x30);
        assert_eq!(f.read16(0x3E_0002), 0xFFFF);
        assert_eq!((f.programmed, f.erased), (2, 1));
    }

    #[test]
    fn autoselect_and_reset() {
        let mut f = Flash::erased();
        f.load(0, &[0xAB, 0xCD]);
        unlock(&mut f);
        f.write16(0x555 * 2, 0x90);
        assert_eq!((f.read16(0), f.read16(2)), (MANUFACTURER, DEVICE));
        f.write16(0, 0xF0);
        assert_eq!(f.read16(0), 0xABCD);
        assert_eq!(f.read8(1), 0xCD);
    }
}
