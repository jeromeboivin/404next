//! The SH7263's SD host interface (SDHI) at 0xFFFF3000, with the SD card in its slot.
//!
//! Renesas documents the SDHI only under NDA. Its registers follow the Toshiba "TMIO" SD host
//! (Linux `tmio_mmc.h`, U-Boot `sh_sdhi.h`), and where those don't settle a behaviour, 1.07's
//! driver does (0x0C0D3320–0x0C0D44E8, `docs/hardware/sd.md`):
//! - SD_CMD takes the command index in bits 5:0 and ACMD in bits 7:6. The controller decodes the
//!   response and data types itself; the card model knows them, so the type bits are ignored.
//! - Every command completes at once (but for `latency`, a slow card): the response sets SD_INFO1.RSPEND, a read sets
//!   SD_INFO2.BRE for each block, a write SD_INFO2.BWE, and the end of the data sets
//!   SD_INFO1.ACCESS_END. A command the card doesn't answer sets SD_INFO2.RSPTO.
//! - A multi-block transfer with SD_STOP.SEC set ends after SD_SECCNT blocks with an automatic
//!   CMD12; otherwise it runs until SD_STOP.STP.
//! - SD_INFO1/SD_INFO2 bits are cleared by writing 0 to them; writing 1 keeps them.
//! - The controller is never busy: SD_INFO2 bit 14 (CBSY, command busy) reads 0 and bit 13
//!   (SCLKDIVEN, the clock may be changed) reads 1. 1.07 waits for CBSY to clear before it
//!   touches the clock, giving up after 100 ms.
//! - EXT_SWAP (0xF0, from U-Boot) bit 7 swaps the bytes of SD_BUF reads, bit 6 of writes. 1.07
//!   sets both, so a 16-bit read gives the first byte in its upper half, as a big-endian CPU
//!   stores it.
//! - Interrupts: card insert and remove (SD_INFO1 bits 3, 4, 8, 9) go to SDHI3 (vector 228), the
//!   rest of SD_INFO1 and SD_INFO2 to SDHI0 (229). 1.07 installs its handlers there.

use crate::card::{Card, SECTOR};
use crate::regs::Regs;
use crate::sd::{Data, Response, SdCard};

pub const BASE: u32 = 0xFFFF_3000;

pub fn contains(a: u32) -> bool {
    (BASE..BASE + 0x100).contains(&a)
}

// SD_INFO1
const RSPEND: u16 = 1 << 0;
const ACCESS_END: u16 = 1 << 2;
const CARD_REMOVE: u16 = 1 << 3;
const CARD_INSERT: u16 = 1 << 4;
const CARD_PRESENT: u16 = 1 << 5;
const WRITABLE: u16 = 1 << 7;
const DAT3_PRESENT: u16 = 1 << 10;
const INFO1_EVENTS: u16 = RSPEND | ACCESS_END | CARD_REMOVE | CARD_INSERT | 0x0300;
const INFO1_DETECT: u16 = CARD_REMOVE | CARD_INSERT | 0x0300;
// SD_INFO2
const RSPTO: u16 = 1 << 6;
const DAT0: u16 = 1 << 7;
const BRE: u16 = 1 << 8;
const BWE: u16 = 1 << 9;
const SCLKDIVEN: u16 = 1 << 13;
const ILA: u16 = 1 << 15;
const INFO2_EVENTS: u16 = 0x837F;
// SD_STOP
const STP: u16 = 1 << 0;
const SEC: u16 = 1 << 8;
// EXT_SWAP
const SWAP_READ: u16 = 1 << 7;
const SWAP_WRITE: u16 = 1 << 6;

pub const VECTOR_DETECT: u32 = 228;
pub const VECTOR_ACCESS: u32 = 229;

/// One command the host sent, for the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    pub index: u8,
    pub app: bool,
    pub arg: u32,
    pub answered: bool,
}

#[derive(Debug, Clone)]
struct Transfer {
    read: bool,
    /// The data block in the buffer, for block transfers.
    block: Option<u64>,
    /// Blocks still to go, this one included; `None` until SD_STOP.STP.
    left: Option<u32>,
    multi: bool,
    buf: Vec<u8>,
    pos: usize,
}

#[derive(Debug, Clone)]
pub struct Sdhi {
    pub card: Option<SdCard>,
    cmd: u16,
    portsel: u16,
    arg: [u16; 2],
    stop: u16,
    seccnt: u16,
    rsp: [u16; 8],
    info1: u16,
    info2: u16,
    mask1: u16,
    mask2: u16,
    clk_ctrl: u16,
    size: u16,
    option: u16,
    sdio: [u16; 3],
    cc_ext_mode: u16,
    soft_rst: u16,
    ext_acc: u16,
    ext_swap: u16,
    transfer: Option<Transfer>,
    /// How long the card takes to find the data of a read, and to store a write, in cycles: 0, at once, unless a test
    /// wants a slow card.
    pub latency: u64,
    /// What that holds back: when it comes, and its bits of SD_INFO1 and SD_INFO2.
    late: Option<(u64, u16, u16)>,
    /// The most recent commands (at most [`LOG_SIZE`]).
    pub log: Vec<Command>,
    pub commands: u64,
    pub blocks_read: u64,
    pub blocks_written: u64,
}

pub const LOG_SIZE: usize = 256;

impl Default for Sdhi {
    fn default() -> Self {
        Sdhi::new()
    }
}

impl Sdhi {
    /// The host at reset, with an empty slot.
    pub fn new() -> Sdhi {
        Sdhi {
            card: None,
            cmd: 0,
            portsel: 0,
            arg: [0; 2],
            stop: 0,
            seccnt: 0,
            rsp: [0; 8],
            info1: 0,
            info2: 0,
            mask1: 0x031D,
            mask2: 0x8B7F,
            clk_ctrl: 0x0040,
            size: 0x0200,
            option: 0x40EE,
            sdio: [0; 3],
            cc_ext_mode: 0,
            soft_rst: 0x0007,
            ext_acc: 0,
            ext_swap: 0,
            transfer: None,
            latency: 0,
            late: None,
            log: Vec::new(),
            commands: 0,
            blocks_read: 0,
            blocks_written: 0,
        }
    }

    /// Puts a card in the slot: the controller sees it arrive.
    pub fn insert(&mut self, card: Card) {
        self.card = Some(SdCard::new(card));
        self.info1 |= CARD_INSERT;
    }

    /// Takes the card out, ending any transfer.
    pub fn remove(&mut self) -> Option<Card> {
        self.transfer = None;
        self.late = None;
        let card = self.card.take()?;
        self.info1 |= CARD_REMOVE;
        Some(card.contents)
    }

    fn info1(&self) -> u16 {
        let mut v = self.info1;
        if let Some(c) = &self.card {
            v |= CARD_PRESENT | DAT3_PRESENT;
            if !c.contents.write_protected {
                v |= WRITABLE;
            }
        }
        v
    }

    fn info2(&self) -> u16 {
        self.info2 | DAT0 | SCLKDIVEN
    }

    /// Interrupt requests: SDHI3 for card detection, SDHI0 for commands and data.
    pub fn requests(&self, out: &mut Vec<u32>) {
        let i1 = self.info1 & !self.mask1 & INFO1_EVENTS;
        if i1 & INFO1_DETECT != 0 {
            out.push(VECTOR_DETECT);
        }
        if i1 & !INFO1_DETECT != 0 || self.info2 & !self.mask2 & INFO2_EVENTS != 0 {
            out.push(VECTOR_ACCESS);
        }
    }

    /// Sets these bits when the card is ready.
    fn ready_in(&mut self, now: u64, info1: u16, info2: u16) {
        if self.latency == 0 {
            self.info1 |= info1;
            self.info2 |= info2;
        } else {
            self.late = Some((now + self.latency, info1, info2));
        }
    }

    pub fn next_event(&self) -> u64 {
        self.late.map_or(u64::MAX, |l| l.0)
    }

    pub fn update(&mut self, now: u64) {
        if let Some((at, info1, info2)) = self.late
            && now >= at
        {
            self.late = None;
            self.info1 |= info1;
            self.info2 |= info2;
        }
    }

    fn command(&mut self, v: u16, now: u64) {
        self.cmd = v;
        self.transfer = None;
        self.late = None;
        let index = (v & 0x3F) as u8;
        let arg = (self.arg[1] as u32) << 16 | self.arg[0] as u32;
        let answer = self.card.as_mut().and_then(|c| c.command(index, arg));
        self.commands += 1;
        if self.log.len() == LOG_SIZE {
            self.log.remove(0);
        }
        self.log.push(Command {
            index,
            app: v >> 6 & 3 == 1,
            arg,
            answered: answer.is_some(),
        });
        let Some((response, data)) = answer else {
            self.info2 |= RSPTO;
            return;
        };
        self.set_response(response);
        self.info1 |= RSPEND;
        let count = |multi: bool| match (multi, self.stop & SEC != 0) {
            (false, _) => Some(1),
            (true, true) => Some(self.seccnt as u32),
            (true, false) => None,
        };
        match data {
            Data::None => {}
            Data::Bytes(bytes) => {
                self.transfer = Some(Transfer {
                    read: true,
                    block: None,
                    left: Some(1),
                    multi: false,
                    buf: bytes,
                    pos: 0,
                });
                self.info2 |= BRE;
            }
            Data::Read { block, multi } => {
                let left = count(multi);
                if left == Some(0) {
                    return;
                }
                let buf = self.card.as_ref().unwrap().read_block(block).to_vec();
                self.blocks_read += 1;
                self.transfer = Some(Transfer {
                    read: true,
                    block: Some(block),
                    left,
                    multi,
                    buf,
                    pos: 0,
                });
                self.ready_in(now, 0, BRE);
            }
            Data::Write { block, multi } => {
                let left = count(multi);
                if left == Some(0) {
                    return;
                }
                self.transfer = Some(Transfer {
                    read: false,
                    block: Some(block),
                    left,
                    multi,
                    buf: vec![0; SECTOR],
                    pos: 0,
                });
                self.info2 |= BWE;
            }
        }
    }

    /// Puts a response in SD_RSP: a 48-bit response's 32-bit field in RSP0–1, an R2's bits
    /// 127:8 (CRC dropped) in bits 119:0.
    fn set_response(&mut self, r: Response) {
        match r {
            Response::None => {}
            Response::R1(v) | Response::R3(v) | Response::R6(v) | Response::R7(v) => {
                self.rsp[0] = v as u16;
                self.rsp[1] = (v >> 16) as u16;
            }
            Response::R2(bytes) => {
                let v = u128::from_be_bytes(bytes) >> 8;
                for (k, r) in self.rsp.iter_mut().enumerate() {
                    *r = (v >> (16 * k)) as u16;
                }
            }
        }
    }

    /// One data block has gone through the buffer: start the next or end the transfer.
    fn block_done(&mut self, now: u64) {
        let mut t = self.transfer.take().expect("transfer");
        let card = self.card.as_mut().expect("card");
        if !t.read
            && let Some(b) = t.block
        {
            card.write_block(b, t.buf[..SECTOR].try_into().unwrap());
            self.blocks_written += 1;
        }
        let left = t.left.map(|n| n - 1);
        if left != Some(0)
            && let Some(b) = t.block
        {
            t.block = Some(b + 1);
            t.left = left;
            t.pos = 0;
            if t.read {
                t.buf = card.read_block(b + 1).to_vec();
                self.blocks_read += 1;
                self.info2 |= BRE;
            } else {
                self.info2 |= BWE;
            }
            self.transfer = Some(t);
            return;
        }
        self.end(t.multi, t.read, now);
    }

    fn end(&mut self, multi: bool, read: bool, now: u64) {
        let card = self.card.as_mut().expect("card");
        if multi {
            card.stop();
        } else {
            card.transfer_done();
        }
        if read {
            self.info1 |= ACCESS_END;
        } else {
            self.ready_in(now, ACCESS_END, 0);
        }
    }

    fn read_buf(&mut self, now: u64) -> u16 {
        let Some(t) = self.transfer.as_mut().filter(|t| t.read) else {
            self.info2 |= ILA;
            return 0;
        };
        let at = |i: usize| t.buf.get(i).copied().unwrap_or(0) as u16;
        let (b0, b1) = (at(t.pos), at(t.pos + 1));
        t.pos += 2;
        let done = t.pos >= t.buf.len();
        if done {
            self.block_done(now);
        }
        if self.ext_swap & SWAP_READ != 0 {
            b0 << 8 | b1
        } else {
            b1 << 8 | b0
        }
    }

    fn write_buf(&mut self, v: u16, now: u64) {
        let Some(t) = self.transfer.as_mut().filter(|t| !t.read) else {
            self.info2 |= ILA;
            return;
        };
        let (b0, b1) = if self.ext_swap & SWAP_WRITE != 0 {
            ((v >> 8) as u8, v as u8)
        } else {
            (v as u8, (v >> 8) as u8)
        };
        if t.pos + 1 < t.buf.len() {
            t.buf[t.pos] = b0;
            t.buf[t.pos + 1] = b1;
        }
        t.pos += 2;
        if t.pos >= t.buf.len() {
            self.block_done(now);
        }
    }
}

impl Regs for Sdhi {
    const WIDTH: u8 = 2;

    fn get(&mut self, a: u32, now: u64) -> Option<u32> {
        let v = match a.wrapping_sub(BASE) {
            0x00 => self.cmd,
            0x02 => self.portsel,
            0x04 => self.arg[0],
            0x06 => self.arg[1],
            0x08 => self.stop,
            0x0A => self.seccnt,
            o @ 0x0C..=0x1A => self.rsp[(o as usize - 0x0C) / 2],
            0x1C => self.info1(),
            0x1E => self.info2(),
            0x20 => self.mask1,
            0x22 => self.mask2,
            0x24 => self.clk_ctrl,
            0x26 => self.size,
            0x28 => self.option,
            // No CRC or timeout errors ever happen.
            0x2C | 0x2E => 0,
            0x30 => self.read_buf(now),
            o @ (0x34 | 0x36 | 0x38) => self.sdio[(o as usize - 0x34) / 2],
            0xD8 => self.cc_ext_mode,
            0xE0 => self.soft_rst,
            // The real value is unknown; 1.07 never reads it.
            0xE2 => 0,
            0xE6 => self.ext_acc,
            0xF0 => self.ext_swap,
            _ => return None,
        };
        Some(v as u32)
    }

    fn set(&mut self, a: u32, v: u32, now: u64) -> bool {
        let v = v as u16;
        match a.wrapping_sub(BASE) {
            0x00 => self.command(v, now),
            0x02 => self.portsel = v,
            0x04 => self.arg[0] = v,
            0x06 => self.arg[1] = v,
            0x08 => {
                self.stop = v & !STP;
                if v & STP != 0
                    && let Some(t) = self.transfer.take()
                {
                    self.end(t.multi, t.read, now);
                }
            }
            0x0A => self.seccnt = v,
            0x0C..=0x1A | 0x2C | 0x2E | 0xE2 => {}
            0x1C => self.info1 &= v | !INFO1_EVENTS,
            0x1E => self.info2 &= v | !INFO2_EVENTS,
            0x20 => self.mask1 = v,
            0x22 => self.mask2 = v,
            0x24 => self.clk_ctrl = v,
            0x26 => self.size = v,
            0x28 => self.option = v,
            0x30 => self.write_buf(v, now),
            o @ (0x34 | 0x36 | 0x38) => self.sdio[(o as usize - 0x34) / 2] = v,
            0xD8 => self.cc_ext_mode = v,
            0xE0 => self.soft_rst = v,
            0xE6 => self.ext_acc = v,
            0xF0 => self.ext_swap = v,
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::DEFAULT_SIZE;
    use crate::sd::RCA;

    fn w(h: &mut Sdhi, o: u32, v: u16) {
        assert!(h.set(BASE + o, v as u32, 0));
    }
    fn r(h: &mut Sdhi, o: u32) -> u16 {
        h.get(BASE + o, 0).unwrap() as u16
    }
    fn cmd(h: &mut Sdhi, v: u16, arg: u32) {
        w(h, 0x06, (arg >> 16) as u16);
        w(h, 0x04, arg as u16);
        w(h, 0x00, v);
    }
    fn requests(h: &Sdhi) -> Vec<u32> {
        let mut v = Vec::new();
        h.requests(&mut v);
        v
    }

    /// The host set up as 1.07 leaves it, with a card identified and selected.
    fn ready(card: Card) -> Sdhi {
        let mut h = Sdhi::new();
        h.insert(card);
        w(&mut h, 0xF0, 0xC0);
        w(&mut h, 0x20, 0x0300);
        w(&mut h, 0x22, 0);
        assert_eq!(requests(&h), [VECTOR_DETECT]);
        w(&mut h, 0x1C, !CARD_INSERT);
        assert!(requests(&h).is_empty());
        for (c, a) in [
            (0, 0),
            (0x0408, 0x1AA),
            (55, 0),
            (0x69, 0x40FF_8000),
            (2, 0),
            (3, 0),
            (9, (RCA as u32) << 16),
            (7, (RCA as u32) << 16),
        ] {
            cmd(&mut h, c, a);
            assert_eq!(r(&mut h, 0x1E) & 0x807F, 0, "command {c:#x} failed");
            w(&mut h, 0x1C, !RSPEND);
        }
        h
    }

    #[test]
    fn a_slow_card_answers_later() {
        let mut card = Card::blank(DEFAULT_SIZE);
        card.write_sector(3, &[0x5A; 512]);
        let mut h = ready(card);
        h.latency = 1000;
        w(&mut h, 0x26, 512);
        cmd(&mut h, 17, 3);
        assert_eq!((r(&mut h, 0x1E) & BRE, h.next_event()), (0, 1000));
        h.update(999);
        assert_eq!(r(&mut h, 0x1E) & BRE, 0);
        h.update(1000);
        assert_eq!((r(&mut h, 0x1E) & BRE, h.next_event()), (BRE, u64::MAX));
        // The end of a read is with its last halfword.
        w(&mut h, 0x1C, 0);
        for _ in 0..256 {
            assert_eq!(r(&mut h, 0x30), 0x5A5A);
        }
        assert_ne!(r(&mut h, 0x1C) & ACCESS_END, 0);
        // A write's comes once the card has stored it.
        w(&mut h, 0x1C, 0);
        cmd(&mut h, 24, 4);
        for _ in 0..256 {
            w(&mut h, 0x30, 0xA5A5);
        }
        assert_eq!(r(&mut h, 0x1C) & ACCESS_END, 0);
        h.update(1000);
        assert_ne!(r(&mut h, 0x1C) & ACCESS_END, 0);
        assert_eq!(h.remove().unwrap().read_sector(4), [0xA5; 512]);
    }

    #[test]
    fn card_detect_and_status_bits() {
        let mut h = Sdhi::new();
        w(&mut h, 0x20, 0x0300);
        assert_eq!(r(&mut h, 0x1C) & CARD_PRESENT, 0);
        h.insert(Card::blank(DEFAULT_SIZE));
        assert_eq!(
            r(&mut h, 0x1C) & (CARD_INSERT | CARD_PRESENT | WRITABLE),
            0xB0
        );
        assert_eq!(requests(&h), [VECTOR_DETECT]);
        assert_eq!(r(&mut h, 0x1E) & 0x6000, SCLKDIVEN, "not busy");
        h.remove();
        assert_eq!(r(&mut h, 0x1C) & (CARD_REMOVE | CARD_PRESENT), CARD_REMOVE);
    }

    #[test]
    fn no_card_means_response_timeout() {
        let mut h = Sdhi::new();
        w(&mut h, 0x22, 0);
        cmd(&mut h, 0, 0);
        assert_eq!(r(&mut h, 0x1E) & RSPTO, RSPTO);
        assert_eq!(requests(&h), [VECTOR_ACCESS]);
    }

    #[test]
    fn r2_response_drops_the_crc() {
        let h = ready(Card::blank(DEFAULT_SIZE));
        // CMD9's CSD (version 2): RSP7's low byte is CSD bits 127:120.
        assert_eq!(h.rsp[7] & 0xFF, 0x40);
        assert_eq!(h.rsp[7] >> 8, 0);
    }

    #[test]
    fn multi_block_read_and_write() {
        let mut card = Card::blank(DEFAULT_SIZE);
        let mut s = [0u8; SECTOR];
        s[0] = 0xEB;
        s[1] = 0x58;
        s[511] = 0xAA;
        card.write_sector(10, &s);
        let mut h = ready(card);

        w(&mut h, 0x08, SEC);
        w(&mut h, 0x0A, 2);
        cmd(&mut h, 18, 10);
        assert_eq!(r(&mut h, 0x1E) & BRE, BRE);
        w(&mut h, 0x1E, !BRE);
        assert_eq!(r(&mut h, 0x30), 0xEB58, "first byte in the upper half");
        for _ in 1..256 {
            r(&mut h, 0x30);
        }
        assert_eq!(r(&mut h, 0x1E) & BRE, BRE, "second block ready");
        assert_eq!(r(&mut h, 0x1C) & ACCESS_END, 0);
        w(&mut h, 0x1E, !BRE);
        for _ in 0..256 {
            r(&mut h, 0x30);
        }
        assert_eq!(r(&mut h, 0x1C) & ACCESS_END, ACCESS_END);
        assert_eq!(h.card.as_ref().unwrap().state, crate::sd::State::Transfer);
        w(&mut h, 0x1C, !(ACCESS_END | RSPEND));

        cmd(&mut h, 25, 20);
        for k in 0..512u16 {
            if k % 256 == 0 {
                assert_eq!(r(&mut h, 0x1E) & BWE, BWE);
                w(&mut h, 0x1E, !BWE);
            }
            w(&mut h, 0x30, k);
        }
        assert_eq!(r(&mut h, 0x1C) & ACCESS_END, ACCESS_END);
        let c = &h.card.as_ref().unwrap().contents;
        assert_eq!(c.read_sector(20)[2..4], [0, 1]);
        assert_eq!(c.read_sector(21)[510..], [0x01, 0xFF]);
        assert_eq!(h.blocks_written, 2);
    }

    #[test]
    fn register_data_reads_one_short_block() {
        let mut h = ready(Card::blank(DEFAULT_SIZE));
        cmd(&mut h, 55, (RCA as u32) << 16);
        cmd(&mut h, 0x4D, 0);
        assert_eq!(r(&mut h, 0x1E) & BRE, BRE);
        for _ in 0..32 {
            r(&mut h, 0x30);
        }
        assert_eq!(r(&mut h, 0x1C) & ACCESS_END, ACCESS_END);
    }
}
