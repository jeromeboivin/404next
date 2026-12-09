//! An SD memory card's command protocol, after the SD Physical Layer Simplified Specification
//! (version 9.10): card states, the CID, CSD, OCR, SCR and status registers, and the commands an
//! SD host uses to identify a card and move blocks.
//!
//! The card answers at once: it is never busy, and ACMD41 reports power-up done on the first
//! call. It is a version 2 card, standard capacity (byte addressing, CSD version 1) up to 2 GB and
//! SDHC (block addressing, CSD version 2) above, with 4-bit bus and high-speed support.

use crate::card::{Card, SECTOR};

/// A card's reply on the command line. 48-bit responses carry their 32-bit field; R2 carries
/// the 128-bit CID or CSD, CRC byte included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Response {
    /// The command has no response (CMD0, CMD4, CMD7 deselecting).
    None,
    /// R1 (and R1b: the card is never busy here).
    R1(u32),
    R2([u8; 16]),
    R3(u32),
    R6(u32),
    R7(u32),
}

/// The data phase a command starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Data {
    None,
    /// One block of register data: SD status, SCR, switch status.
    Bytes(Vec<u8>),
    /// Data blocks from `block` on; `multi` until CMD12, else one block.
    Read {
        block: u64,
        multi: bool,
    },
    Write {
        block: u64,
        multi: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle = 0,
    Ready = 1,
    Ident = 2,
    Standby = 3,
    Transfer = 4,
    Sending = 5,
    Receiving = 6,
}

// Card status bits (R1).
const OUT_OF_RANGE: u32 = 1 << 31;
const ILLEGAL_COMMAND: u32 = 1 << 22;
const READY_FOR_DATA: u32 = 1 << 8;
const APP_CMD: u32 = 1 << 5;

/// The relative card address the card publishes on CMD3.
pub const RCA: u16 = 0x1234;

#[derive(Debug, Clone)]
pub struct SdCard {
    pub contents: Card,
    pub state: State,
    app: bool,
    /// Status bits reported once by the next R1 (cleared on read).
    errors: u32,
    erase_first: u64,
    erase_last: u64,
    /// Blocks written by the last write command (ACMD22).
    written: u32,
    wide_bus: bool,
    high_speed: bool,
}

impl SdCard {
    pub fn new(contents: Card) -> SdCard {
        SdCard {
            contents,
            state: State::Idle,
            app: false,
            errors: 0,
            erase_first: 0,
            erase_last: 0,
            written: 0,
            wide_bus: false,
            high_speed: false,
        }
    }

    pub fn high_capacity(&self) -> bool {
        self.contents.is_high_capacity()
    }

    /// The card status of R1: errors, current state, ready for data, APP_CMD.
    fn status(&mut self) -> u32 {
        std::mem::take(&mut self.errors)
            | (self.state as u32) << 9
            | READY_FOR_DATA
            | if self.app { APP_CMD } else { 0 }
    }

    fn r1(&mut self) -> Response {
        Response::R1(self.status())
    }

    /// The data block an address argument names: a byte address on standard-capacity cards.
    fn block(&self, arg: u32) -> u64 {
        if self.high_capacity() {
            arg as u64
        } else {
            arg as u64 / SECTOR as u64
        }
    }

    /// Runs command `index` (an application command if CMD55 came just before). `None` when the
    /// card does not answer: an illegal command, or one not allowed in this state.
    pub fn command(&mut self, index: u8, arg: u32) -> Option<(Response, Data)> {
        let app = std::mem::take(&mut self.app);
        let r = if app {
            self.app_command(index, arg)
        } else {
            self.basic_command(index, arg)
        };
        if r.is_none() {
            self.errors |= ILLEGAL_COMMAND;
        }
        r
    }

    fn basic_command(&mut self, index: u8, arg: u32) -> Option<(Response, Data)> {
        use State::*;
        let none = Data::None;
        Some(match (index, self.state) {
            (0, _) => {
                *self = SdCard::new(std::mem::take(&mut self.contents));
                (Response::None, none)
            }
            (2, Ready) => {
                self.state = Ident;
                (Response::R2(self.cid()), none)
            }
            (3, Ident | Standby) => {
                self.state = Standby;
                let s = self.status();
                // R6: RCA, then status bits 23, 22, 19 and 12:0.
                let bits = (s >> 8 & 0x8000) | (s >> 8 & 0x4000) | (s >> 6 & 0x2000) | s & 0x1FFF;
                (Response::R6((RCA as u32) << 16 | bits), none)
            }
            (6, Transfer) => {
                let status = self.switch(arg);
                (self.r1(), Data::Bytes(status))
            }
            (7, _) if arg >> 16 == RCA as u32 => {
                let r = self.r1();
                if matches!(self.state, Standby) {
                    self.state = Transfer;
                }
                (r, none)
            }
            (7, _) => {
                self.state = Standby;
                (Response::None, none)
            }
            (8, Idle) => (Response::R7(arg & 0xFFF), none),
            (9, Standby) if arg >> 16 == RCA as u32 => (Response::R2(self.csd()), none),
            (10, Standby) if arg >> 16 == RCA as u32 => (Response::R2(self.cid()), none),
            (12, Sending | Receiving) => {
                self.state = Transfer;
                (self.r1(), none)
            }
            (13, Standby | Transfer | Sending | Receiving) if arg >> 16 == RCA as u32 => {
                (self.r1(), none)
            }
            // Block length: data blocks are always 512 bytes here (SDHC ignores CMD16 anyway).
            (16, Transfer) => (self.r1(), none),
            (17 | 18, Transfer) => {
                let block = self.block(arg);
                if block >= self.contents.sectors() {
                    self.errors |= OUT_OF_RANGE;
                    return Some((self.r1(), none));
                }
                let r = self.r1();
                self.state = Sending;
                (
                    r,
                    Data::Read {
                        block,
                        multi: index == 18,
                    },
                )
            }
            (24 | 25, Transfer) => {
                let block = self.block(arg);
                if block >= self.contents.sectors() {
                    self.errors |= OUT_OF_RANGE;
                    return Some((self.r1(), none));
                }
                let r = self.r1();
                self.state = Receiving;
                self.written = 0;
                (
                    r,
                    Data::Write {
                        block,
                        multi: index == 25,
                    },
                )
            }
            (32, Transfer) => {
                self.erase_first = self.block(arg);
                (self.r1(), none)
            }
            (33, Transfer) => {
                self.erase_last = self.block(arg);
                (self.r1(), none)
            }
            (38, Transfer) => {
                let (a, b) = (self.erase_first, self.erase_last);
                self.contents.erase(a.min(b), a.max(b));
                (self.r1(), none)
            }
            (55, _) if self.state == Idle || arg >> 16 == RCA as u32 => {
                self.app = true;
                (self.r1(), none)
            }
            _ => return None,
        })
    }

    fn app_command(&mut self, index: u8, arg: u32) -> Option<(Response, Data)> {
        use State::*;
        let none = Data::None;
        Some(match (index, self.state) {
            (6, Transfer) => {
                self.wide_bus = arg & 3 == 2;
                (self.r1(), none)
            }
            (13, Transfer) => (self.r1(), Data::Bytes(self.sd_status())),
            (22, Transfer) => (self.r1(), Data::Bytes(self.written.to_be_bytes().to_vec())),
            (23, Transfer) => (self.r1(), none),
            (41, Idle | Ready) => {
                if arg & 0x00FF_8000 != 0 {
                    self.state = Ready;
                }
                (Response::R3(self.ocr(arg)), none)
            }
            (42, Transfer) => (self.r1(), none),
            (51, Transfer) => (self.r1(), Data::Bytes(self.scr().to_vec())),
            // An application command the card doesn't know runs as the basic command.
            _ => return self.basic_command(index, arg),
        })
    }

    /// Ends a multi-block transfer (CMD12, sent by the host itself after a counted transfer).
    pub fn stop(&mut self) -> Response {
        self.basic_command(12, 0).map_or(Response::None, |(r, _)| r)
    }

    /// Ends a single-block transfer.
    pub fn transfer_done(&mut self) {
        if matches!(self.state, State::Sending | State::Receiving) {
            self.state = State::Transfer;
        }
    }

    pub fn read_block(&self, block: u64) -> [u8; SECTOR] {
        self.contents.read_sector(block)
    }

    pub fn write_block(&mut self, block: u64, bytes: &[u8; SECTOR]) {
        if !self.contents.write_protected {
            self.contents.write_sector(block, bytes);
            self.written += 1;
        }
    }

    /// OCR: power-up done, 2.7–3.6 V, and CCS for SDHC when the host supports it (HCS).
    fn ocr(&self, arg: u32) -> u32 {
        let ccs = if self.high_capacity() && arg & 1 << 30 != 0 {
            1 << 30
        } else {
            0
        };
        1 << 31 | ccs | 0x00FF_8000
    }

    /// CID: an unassigned manufacturer, "SP404" emulated card, revision 1.0, serial 1, made
    /// 2026-12.
    fn cid(&self) -> [u8; 16] {
        let mut c = [0u8; 16];
        c[0] = 0x00;
        c[1..3].copy_from_slice(b"EM");
        c[3..8].copy_from_slice(b"SP404");
        c[8] = 0x10;
        c[9..13].copy_from_slice(&1u32.to_be_bytes());
        // Manufacturing date: bits 19:8, year (from 2000) then month.
        let date: u16 = (26 << 4) | 12;
        c[13] = (date >> 8) as u8;
        c[14] = date as u8;
        c[15] = crc7(&c[..15]) << 1 | 1;
        c
    }

    /// CSD version 2 for SDHC, version 1 otherwise. 25 MB/s, command classes 0, 2, 4, 5, 7, 8
    /// and 10 (switch), 512-byte blocks.
    fn csd(&self) -> [u8; 16] {
        let mut c = [0u8; 16];
        let blocks = self.contents.sectors();
        c[1] = 0x0E; // TAAC: 1 ms
        c[2] = 0x00; // NSAC
        c[3] = 0x32; // TRAN_SPEED: 25 MHz
        c[4] = 0x5B; // CCC 11:4
        c[5] = 0x59; // CCC 3:0 = 0b0101, READ_BL_LEN = 9
        if self.high_capacity() {
            c[0] = 0x40;
            // C_SIZE (69:48): capacity in 512 KB units, minus one.
            let size = (blocks / 1024 - 1) as u32;
            c[7] = (size >> 16 & 0x3F) as u8;
            c[8] = (size >> 8) as u8;
            c[9] = size as u8;
            c[10] = 0x7F; // ERASE_BLK_EN, SECTOR_SIZE = 127
            c[11] = 0x80;
            c[12] = 0x0A; // R2W_FACTOR = 2, WRITE_BL_LEN = 9 (bits 25:22)
            c[13] = 0x40;
        } else {
            // capacity = (C_SIZE + 1) × 2^(C_SIZE_MULT + 2) × 2^READ_BL_LEN
            let (bl_len, mult, size) = (9..=11u32)
                .flat_map(|l| (0..=7u32).map(move |m| (l, m)))
                .find_map(|(l, m)| {
                    let unit = 1u64 << (m + 2 + l - 9);
                    (blocks.is_multiple_of(unit) && blocks / unit <= 4096)
                        .then(|| (l, m, (blocks / unit - 1) as u32))
                })
                .expect("standard-capacity card size");
            c[5] = 0x50 | bl_len as u8;
            // C_SIZE: bits 73:62; VDD currents: 100 mA; C_SIZE_MULT: bits 49:47.
            c[6] = (size >> 10 & 0x3) as u8;
            c[7] = (size >> 2) as u8;
            c[8] = ((size & 3) << 6) as u8 | 0x3F;
            c[9] = 0xFC | (mult >> 1) as u8;
            c[10] = ((mult & 1) << 7) as u8 | 0x7F;
            c[11] = 0x80;
            c[12] = 0x0A;
            c[13] = 0x40;
        }
        c[15] = crc7(&c[..15]) << 1 | 1;
        c
    }

    /// SCR: version 3.0, 1- and 4-bit bus, SD security none, CMD23 support.
    fn scr(&self) -> [u8; 8] {
        [0x02, 0x05, 0x80, 0x02, 0, 0, 0, 0]
    }

    /// SD status (ACMD13): bus width, speed class 10, 4 MB allocation units.
    fn sd_status(&self) -> Vec<u8> {
        let mut s = vec![0u8; 64];
        s[0] = if self.wide_bus { 0x80 } else { 0x00 };
        s[8] = 0x04; // SPEED_CLASS: class 10
        s[10] = 0x90; // AU_SIZE: 4 MB
        s[12] = 0x08; // ERASE_SIZE: 8 AUs
        s[13] = 0x04 << 2 | 1; // ERASE_TIMEOUT, ERASE_OFFSET
        s
    }

    /// CMD6: function group 1 supports default and high speed; other groups only their
    /// default. Mode 1 (bit 31) switches.
    fn switch(&mut self, arg: u32) -> Vec<u8> {
        let mut s = vec![0u8; 64];
        s[0..2].copy_from_slice(&100u16.to_be_bytes()); // maximum current, mA
        for g in 0..6 {
            let support: u16 = if g == 0 { 0x8003 } else { 0x8001 };
            s[12 - 2 * g..14 - 2 * g].copy_from_slice(&support.to_be_bytes());
        }
        let mut result = [0u8; 6];
        for (g, r) in result.iter_mut().enumerate() {
            let asked = (arg >> (4 * g) & 0xF) as u8;
            let current = if g == 0 && self.high_speed { 1 } else { 0 };
            *r = match asked {
                0xF => current,
                f if f == 0 || (g == 0 && f == 1) => f,
                _ => 0xF,
            };
        }
        if arg & 1 << 31 != 0 && result[0] != 0xF {
            self.high_speed = result[0] == 1;
        }
        // Bytes 14–16: groups 6..1, a nibble each.
        s[14] = result[5] << 4 | result[4];
        s[15] = result[3] << 4 | result[2];
        s[16] = result[1] << 4 | result[0];
        s[17] = 1; // data structure version 1 (busy status valid)
        s
    }
}

/// The 7-bit CRC of SD commands and registers (x⁷ + x³ + 1).
pub fn crc7(bytes: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &b in bytes {
        for i in (0..8).rev() {
            let bit = (b >> i & 1) ^ (crc >> 6 & 1);
            crc = (crc << 1) & 0x7F;
            if bit != 0 {
                crc ^= 0x09;
            }
        }
    }
    crc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::DEFAULT_SIZE;

    fn identified(card: Card) -> SdCard {
        let mut sd = SdCard::new(card);
        assert_eq!(sd.command(0, 0), Some((Response::None, Data::None)));
        assert_eq!(
            sd.command(8, 0x1AA),
            Some((Response::R7(0x1AA), Data::None))
        );
        assert!(sd.command(55, 0).is_some());
        let Some((Response::R3(ocr), _)) = sd.command(41, 0x40FF_8000) else {
            panic!()
        };
        assert_eq!(ocr >> 31, 1, "powered up");
        assert!(matches!(sd.command(2, 0), Some((Response::R2(_), _))));
        let Some((Response::R6(r6), _)) = sd.command(3, 0) else {
            panic!()
        };
        assert_eq!(r6 >> 16, RCA as u32);
        sd
    }

    #[test]
    fn crc7_of_known_command() {
        // CMD0 with argument 0: 0x40 00 00 00 00, CRC 0x4A (0x95 with the end bit).
        assert_eq!(crc7(&[0x40, 0, 0, 0, 0]), 0x4A);
        // CMD8 with 0x1AA: CRC byte 0x87.
        assert_eq!(crc7(&[0x48, 0, 0, 1, 0xAA]) << 1 | 1, 0x87);
    }

    #[test]
    fn sdhc_identification_and_csd() {
        let mut sd = identified(Card::blank(DEFAULT_SIZE));
        let Some((Response::R2(csd), _)) = sd.command(9, (RCA as u32) << 16) else {
            panic!()
        };
        assert_eq!(csd[0] >> 6, 1, "CSD version 2");
        let c_size = (csd[7] as u32 & 0x3F) << 16 | (csd[8] as u32) << 8 | csd[9] as u32;
        assert_eq!((c_size as u64 + 1) * 512 * 1024, DEFAULT_SIZE);
        // CMD7 selects; reads are addressed in blocks.
        assert!(sd.command(7, (RCA as u32) << 16).is_some());
        assert_eq!(sd.state, State::Transfer);
        assert_eq!(
            sd.command(18, 100).unwrap().1,
            Data::Read {
                block: 100,
                multi: true
            }
        );
        assert!(matches!(sd.stop(), Response::R1(_)));
        assert_eq!(sd.state, State::Transfer);
    }

    #[test]
    fn standard_capacity_csd_and_byte_addresses() {
        let mut sd = identified(Card::blank(1 << 30));
        let Some((Response::R2(c), _)) = sd.command(9, (RCA as u32) << 16) else {
            panic!()
        };
        assert_eq!(c[0] >> 6, 0, "CSD version 1");
        let bl_len = c[5] & 0xF;
        let c_size = ((c[6] as u64 & 3) << 10) | (c[7] as u64) << 2 | (c[8] as u64) >> 6;
        let mult = ((c[9] as u64 & 3) << 1) | (c[10] as u64) >> 7;
        assert_eq!((c_size + 1) << (mult + 2) << bl_len, 1 << 30);
        sd.command(7, (RCA as u32) << 16);
        assert_eq!(
            sd.command(17, 1024).unwrap().1,
            Data::Read {
                block: 2,
                multi: false
            }
        );
    }

    #[test]
    fn switch_reports_high_speed() {
        let mut sd = identified(Card::blank(DEFAULT_SIZE));
        sd.command(7, (RCA as u32) << 16);
        let Some((_, Data::Bytes(s))) = sd.command(6, 0x00FF_FF01) else {
            panic!()
        };
        assert_eq!(s[13] & 2, 2, "high speed supported");
        assert_eq!(s[16] & 0xF, 1, "would switch to it");
        assert_eq!(s[29] & 2, 0, "not busy");
    }

    #[test]
    fn unknown_commands_get_no_answer() {
        let mut sd = SdCard::new(Card::blank(DEFAULT_SIZE));
        assert_eq!(sd.command(17, 0), None, "not in transfer state");
        assert_eq!(sd.command(60, 0), None);
    }
}
