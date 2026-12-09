//! Direct memory access controller (DMAC, SH7263 hardware manual section 10): eight channels.
//!
//! The DMAC holds its registers and decides when a channel may move data; the bus performs the
//! transfers ([`crate::SystemBus`]), since they go through the same address map as the CPU's.
//!
//! - Auto-request channels transfer their whole count as soon as they are enabled.
//! - External-request channels (DREQ pins) transfer one unit per [`Dmac::dreq`]. 1.07 runs
//!   channels 0 and 1 this way, paced by the WSP DSP, between on-chip RAM and the WSP; nothing
//!   asserts DREQ until the WSP is modelled (E9).
//! - Peripheral requests (DMARS) and the reload function are not modelled yet.

use crate::regs::Regs;

pub const BASE: u32 = 0xFFFE_1000;
const DMAOR: u32 = 0xFFFE_1200;
const DMARS: u32 = 0xFFFE_1300;
/// DEI0's vector; channel n has DEIn at 108 + 4n and HEIn after it.
const DEI0: u32 = 108;

// CHCR bits.
const DE: u32 = 1 << 0;
const TE: u32 = 1 << 1;
const IE: u32 = 1 << 2;
const HIE: u32 = 1 << 18;
const HE: u32 = 1 << 19;
// DMAOR bits.
const DME: u16 = 1 << 0;
const NMIF: u16 = 1 << 1;
const AE: u16 = 1 << 2;

#[derive(Debug, Clone, Copy, Default)]
pub struct Channel {
    pub sar: u32,
    pub dar: u32,
    pub tcr: u32,
    pub chcr: u32,
    pub rsar: u32,
    pub rdar: u32,
    pub rtcr: u32,
    /// DMATCR when the transfer started, for the half-end flag.
    start_tcr: u32,
}

/// Where a channel's transfer requests come from (CHCR.RS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requests {
    External,
    Auto,
    Peripheral,
    Other,
}

impl Channel {
    pub fn requests(&self) -> Requests {
        match self.chcr >> 8 & 15 {
            0 | 2 | 3 => Requests::External,
            4 => Requests::Auto,
            8 => Requests::Peripheral,
            _ => Requests::Other,
        }
    }

    /// Bytes per transfer unit (CHCR.TS).
    pub fn unit(&self) -> u32 {
        [1, 2, 4, 16][(self.chcr >> 3 & 3) as usize]
    }

    /// Address step for a mode field (DM or SM).
    fn step(&self, mode: u32) -> i64 {
        match mode {
            1 => self.unit() as i64,
            2 => -(self.unit() as i64),
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Dmac {
    pub ch: [Channel; 8],
    dmaor: u16,
    dmars: [u16; 4],
    /// DREQ edges waiting to be served, by channel (0–3).
    dreq: [u32; 4],
}

impl Dmac {
    pub fn new() -> Dmac {
        Dmac::default()
    }

    /// Whether channel `i` may transfer now.
    pub fn enabled(&self, i: usize) -> bool {
        self.dmaor & (DME | NMIF | AE) == DME
            && self.ch[i].chcr & (DE | TE) == DE
            && self.ch[i].tcr != 0
    }

    /// A channel with work to do now: an enabled auto-request channel, or an external one with
    /// a DREQ waiting. The bus calls [`Dmac::transfer_unit`] for it until there is none.
    pub fn ready(&self) -> Option<usize> {
        (0..8).find(|&i| {
            self.enabled(i)
                && match self.ch[i].requests() {
                    Requests::Auto => true,
                    Requests::External => i < 4 && self.dreq[i] > 0,
                    _ => false,
                }
        })
    }

    /// A DREQ edge on channel `i` (0–3).
    pub fn dreq(&mut self, i: usize) {
        self.dreq[i] += 1;
    }

    /// The source and destination of the next unit on channel `i`, and its size. Advances the
    /// channel as if the unit were done; the caller moves the data.
    pub fn transfer_unit(&mut self, i: usize) -> (u32, u32, u32) {
        let c = &mut self.ch[i];
        if c.start_tcr == 0 {
            c.start_tcr = c.tcr;
        }
        let (src, dst, unit) = (c.sar, c.dar, c.unit());
        c.sar = (c.sar as i64 + c.step(c.chcr >> 12 & 3)) as u32;
        c.dar = (c.dar as i64 + c.step(c.chcr >> 14 & 3)) as u32;
        c.tcr -= 1;
        if c.tcr <= c.start_tcr / 2 {
            c.chcr |= HE;
        }
        if c.tcr == 0 {
            c.chcr |= TE;
            c.start_tcr = 0;
        }
        if i < 4 && c.requests() == Requests::External {
            self.dreq[i] = self.dreq[i].saturating_sub(1);
        }
        (src, dst, unit)
    }

    pub fn requests(&self, out: &mut Vec<u32>) {
        for (i, c) in self.ch.iter().enumerate() {
            let v = DEI0 + 4 * i as u32;
            if c.chcr & (TE | IE) == TE | IE {
                out.push(v);
            }
            if c.chcr & (HE | HIE) == HE | HIE {
                out.push(v + 1);
            }
        }
    }
}

impl Regs for Dmac {
    const WIDTH: u8 = 2;

    fn get(&mut self, a: u32, _: u64) -> Option<u32> {
        if a == DMAOR {
            return Some(self.dmaor as u32);
        }
        if let Some(i) = dmars_index(a) {
            return Some(self.dmars[i] as u32);
        }
        let (reg, high) = self.reg(a)?;
        let v = *reg;
        Some(if high { v >> 16 } else { v & 0xFFFF })
    }

    fn set(&mut self, a: u32, v: u32, _: u64) -> bool {
        let v = v & 0xFFFF;
        if a == DMAOR {
            // NMIF and AE can only be cleared.
            let flags = NMIF | AE;
            self.dmaor = self.dmaor & flags & v as u16 | v as u16 & !flags & 0x3301;
            return true;
        }
        if let Some(i) = dmars_index(a) {
            self.dmars[i] = v as u16;
            return true;
        }
        let is_chcr = a < 0xFFFE_1080 && a & 0xC == 0xC;
        let Some((reg, high)) = self.reg(a) else {
            return false;
        };
        let shift = if high { 16 } else { 0 };
        let old = *reg;
        let mut new = old & !(0xFFFF << shift) | v << shift;
        if is_chcr {
            // TE and HE can only be cleared.
            let flags = TE | HE;
            new = new & !flags | old & new & flags;
        }
        *reg = new;
        true
    }
}

impl Dmac {
    /// The 32-bit register holding the halfword at `a`, and whether `a` is its upper half.
    fn reg(&mut self, a: u32) -> Option<(&mut u32, bool)> {
        let o = a.checked_sub(BASE)?;
        let high = o & 2 == 0;
        let (main, o) = match o {
            0..0x80 => (true, o),
            0x100..0x180 => (false, o - 0x100),
            _ => return None,
        };
        let c = &mut self.ch[(o / 16) as usize];
        let r = match (main, o % 16 / 4) {
            (true, 0) => &mut c.sar,
            (true, 1) => &mut c.dar,
            (true, 2) => &mut c.tcr,
            (true, _) => &mut c.chcr,
            (false, 0) => &mut c.rsar,
            (false, 1) => &mut c.rdar,
            (false, 2) => &mut c.rtcr,
            (false, _) => return None,
        };
        Some((r, high))
    }
}

fn dmars_index(a: u32) -> Option<usize> {
    let o = a.checked_sub(DMARS)?;
    (o < 16 && o % 4 == 0).then_some(o as usize / 4)
}

pub fn contains(a: u32) -> bool {
    (BASE..0xFFFE_1310).contains(&a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regs::{read, write};

    #[test]
    fn registers_and_auto_request() {
        let mut d = Dmac::new();
        write(&mut d, 0xFFFE_1020, 4, 0x0C00_1000, 0);
        write(&mut d, 0xFFFE_1024, 4, 0x0C00_2000, 0);
        write(&mut d, 0xFFFE_1028, 4, 2, 0);
        // Channel 2: auto request, longwords, both addresses incrementing, IE, DE.
        write(&mut d, 0xFFFE_102C, 4, 0x5415, 0);
        assert_eq!(read(&mut d, 0xFFFE_102C, 4, 0), Some(0x5415));
        assert_eq!(d.ready(), None, "DMAOR.DME is off");
        write(&mut d, DMAOR, 2, 1, 0);
        assert_eq!(d.ready(), Some(2));
        assert_eq!(d.transfer_unit(2), (0x0C00_1000, 0x0C00_2000, 4));
        assert_eq!(d.transfer_unit(2), (0x0C00_1004, 0x0C00_2004, 4));
        assert_eq!(d.ready(), None);
        let mut req = vec![];
        d.requests(&mut req);
        assert_eq!(req, [116]);
        // The handler clears TE.
        write(&mut d, 0xFFFE_102C, 4, 0x5414, 0);
        req.clear();
        d.requests(&mut req);
        assert!(req.is_empty());
    }

    #[test]
    fn external_requests_wait_for_dreq() {
        let mut d = Dmac::new();
        write(&mut d, 0xFFFE_1008, 4, 0x20, 0);
        write(&mut d, 0xFFFE_100C, 4, 0x505D, 0); // 1.07's channel 0 setting
        write(&mut d, DMAOR, 2, 1, 0);
        assert_eq!(d.ready(), None);
        d.dreq(0);
        assert_eq!(d.ready(), Some(0));
        assert_eq!(d.transfer_unit(0).2, 16);
        assert_eq!(d.ready(), None);
    }
}
