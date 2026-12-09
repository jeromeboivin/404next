//! Multi-function timer pulse unit 2 (MTU2, SH7263 hardware manual section 11), channels 0–4.
//!
//! Modelled: counting on the internal clocks, compare matches against TGRA–TGRD (flags and
//! interrupts), counter clearing on a compare match, overflow, start and stop. Not modelled:
//! external clocks (the counter stands still), input capture, buffer operation, synchronous
//! clearing, phase counting, complementary PWM and pin output. Their registers hold what is
//! written. 1.07 runs channel 2 as a second 1 ms timer (Pφ/64, cleared on TGRA = 520).
//!
//! Registers are found by their names in the register table (`TCNT_2`, `TGRA_3`…).

use std::collections::HashMap;

use crate::clock::{NEVER, P_DIVIDER};
use crate::registers::{Register, Registers};
use crate::regs::Regs;

pub const BASE: u32 = 0xFFFE_4000;
const END: u32 = 0xFFFE_4400;

/// TGIxA vector and TCIxV vector of each channel; TGIxB–D follow TGIxA.
const VECTORS: [(u32, u32); 5] = [(146, 150), (153, 155), (157, 159), (161, 165), (166, 170)];
/// TSTR bit of each channel.
const CST: [u8; 5] = [0x01, 0x02, 0x04, 0x40, 0x80];
const TCFV: u8 = 0x10;

#[derive(Debug, Clone)]
struct Channel {
    i: usize,
    tcr: u8,
    tmdr: u8,
    tier: u8,
    tsr: u8,
    cnt: u16,
    tgr: [u16; 4],
    /// The time at which `cnt` was last exact.
    since: u64,
}

impl Channel {
    fn new(i: usize) -> Channel {
        Channel {
            i,
            tcr: 0,
            tmdr: 0,
            tier: 0,
            tsr: 0xC0,
            cnt: 0,
            tgr: [0xFFFF; 4],
            since: 0,
        }
    }

    /// TGRs with compare match (channels 1 and 2 have only TGRA and TGRB).
    fn tgrs(&self) -> usize {
        if matches!(self.i, 1 | 2) { 2 } else { 4 }
    }

    /// Iφ cycles per count, or `None` for an external clock.
    fn period(&self) -> Option<u64> {
        let div: u64 = match (self.i, self.tcr & 7) {
            (_, 0) => 1,
            (_, 1) => 4,
            (_, 2) => 16,
            (_, 3) => 64,
            (1, 6) | (3 | 4, 4) => 256,
            (2, 7) | (3 | 4, 5) => 1024,
            _ => return None,
        };
        // Both edges halve the period (only for Pφ/4 and slower).
        let div = if self.tcr & 0x10 != 0 && div >= 4 {
            div / 2
        } else {
            div
        };
        Some(div * P_DIVIDER)
    }

    /// The TGR whose compare match clears the counter.
    fn clear(&self) -> Option<usize> {
        let c = match self.tcr >> 5 {
            1 => 0,
            2 => 1,
            5 if self.tgrs() == 4 => 2,
            6 if self.tgrs() == 4 => 3,
            _ => return None,
        };
        Some(c)
    }

    /// The last value of the counter's current cycle: TGR of the clearing source while the
    /// counter is at or below it, else 0xFFFF (it then wraps).
    fn cycle_end(&self) -> u16 {
        match self.clear() {
            Some(c) if self.cnt <= self.tgr[c] => self.tgr[c],
            _ => 0xFFFF,
        }
    }

    /// Counts to the next one where something happens. A compare match, a clear and an overflow
    /// all happen on the count that *leaves* the matching value, as in the manual's timing
    /// figures: the flag goes up as the counter clears to 0.
    fn next_point(&self) -> u64 {
        let (cnt, end) = (self.cnt as u64, self.cycle_end() as u64);
        self.tgr[..self.tgrs()]
            .iter()
            .map(|&t| t as u64)
            .filter(|&t| (cnt..=end).contains(&t))
            .chain([end])
            .map(|t| t - cnt + 1)
            .min()
            .unwrap_or(1)
    }

    /// Moves `k` counts, which must be [`Channel::next_point`]; returns the flags that go up
    /// and whether the counter started a new cycle.
    fn reach(&mut self, k: u64) -> (u8, bool) {
        let end = self.cycle_end();
        let left = (self.cnt as u64 + k - 1) as u16;
        let mut flags = 0;
        for (y, &t) in self.tgr[..self.tgrs()].iter().enumerate() {
            if t == left {
                flags |= 1 << y;
            }
        }
        if left == end {
            if self.clear().is_none_or(|c| self.tgr[c] != end) {
                flags |= TCFV;
            }
            self.cnt = 0;
        } else {
            self.cnt = left + 1;
        }
        (flags, left == end)
    }

    /// Advances `n` counts.
    fn advance(&mut self, mut n: u64) {
        while n > 0 {
            let k = self.next_point();
            if n < k {
                self.cnt = (self.cnt as u64 + n) as u16;
                return;
            }
            n -= k;
            let (flags, cycle) = self.reach(k);
            self.tsr |= flags;
            if cycle {
                // A whole cycle from 0 sets nothing new: skip them.
                let len = self.clear().map_or(0x1_0000, |c| self.tgr[c] as u64 + 1);
                n %= len;
            }
        }
    }

    /// Counts until a flag that is clear now goes up.
    fn counts_to_flag(&self) -> Option<u64> {
        let mut c = self.clone();
        let mut total = 0;
        for _ in 0..16 {
            let k = c.next_point();
            total += k;
            if c.reach(k).0 & !self.tsr & 0x1F != 0 {
                return Some(total);
            }
        }
        None
    }

    fn sync(&mut self, now: u64) {
        let Some(p) = self.period() else {
            self.since = now;
            return;
        };
        let n = now.saturating_sub(self.since) / p;
        self.since += n * p;
        self.advance(n);
    }
}

#[derive(Debug, Clone)]
pub struct Mtu2 {
    ch: Vec<Channel>,
    tstr: u8,
    /// Registers without behaviour, by byte address.
    other: HashMap<u32, u8>,
}

impl Default for Mtu2 {
    fn default() -> Self {
        Mtu2::new()
    }
}

impl Mtu2 {
    pub fn new() -> Mtu2 {
        Mtu2 {
            ch: (0..5).map(Channel::new).collect(),
            tstr: 0,
            other: HashMap::new(),
        }
    }

    fn running(&self, i: usize) -> bool {
        self.tstr & CST[i] != 0
    }

    fn sync(&mut self, now: u64) {
        for i in 0..5 {
            if self.running(i) {
                self.ch[i].sync(now);
            }
        }
    }

    pub fn update(&mut self, now: u64) {
        self.sync(now);
    }

    /// When a flag next goes up on a running channel.
    pub fn next_event(&self) -> u64 {
        (0..5)
            .filter(|&i| self.running(i))
            .filter_map(|i| {
                let c = &self.ch[i];
                Some(c.since + c.counts_to_flag()? * c.period()?)
            })
            .min()
            .unwrap_or(NEVER)
    }

    pub fn requests(&self, out: &mut Vec<u32>) {
        for c in &self.ch {
            let (tgi, tci) = VECTORS[c.i];
            let on = c.tier & c.tsr;
            for y in 0..c.tgrs() {
                if on & (1 << y) != 0 {
                    out.push(tgi + y as u32);
                }
            }
            if on & TCFV != 0 {
                out.push(tci);
            }
        }
    }
}

/// A register's kind and channel, from its name.
fn split(r: &Register) -> (&str, Option<usize>) {
    match r.name.rsplit_once('_') {
        Some((kind, ch)) => (kind, ch.parse().ok()),
        None => (r.name, None),
    }
}

impl Regs for Mtu2 {
    const WIDTH: u8 = 1;

    fn get(&mut self, a: u32, now: u64) -> Option<u32> {
        self.sync(now);
        let r = Registers::sh7263().find(a).filter(|r| r.module == "MTU2")?;
        let byte = a - r.addr;
        let v: u16 = match split(r) {
            ("TSTR", None) => self.tstr as u16,
            ("TCR", Some(i)) => self.ch[i].tcr as u16,
            ("TMDR", Some(i)) => self.ch[i].tmdr as u16,
            ("TIER", Some(i)) => self.ch[i].tier as u16,
            ("TSR", Some(i)) => self.ch[i].tsr as u16,
            ("TCNT", Some(i)) => self.ch[i].cnt,
            (k, Some(i)) if k.len() == 4 && k.starts_with("TGR") => {
                let y = (k.as_bytes()[3] - b'A') as usize;
                match self.ch[i].tgr.get(y) {
                    Some(&t) if y < self.ch[i].tgrs() => t,
                    _ => return Some(self.latch(r, byte)),
                }
            }
            _ => return Some(self.latch(r, byte)),
        };
        Some(if r.bytes == 2 && byte == 0 {
            v >> 8
        } else {
            v & 0xFF
        } as u32)
    }

    fn set(&mut self, a: u32, v: u32, now: u64) -> bool {
        self.sync(now);
        let Some(r) = Registers::sh7263().find(a).filter(|r| r.module == "MTU2") else {
            return false;
        };
        let (byte, v8) = (a - r.addr, v as u8);
        let set16 = |old: u16| {
            if r.bytes == 2 && byte == 0 {
                old & 0x00FF | (v8 as u16) << 8
            } else {
                old & 0xFF00 | v8 as u16
            }
        };
        match split(r) {
            ("TSTR", None) => {
                for (i, &bit) in CST.iter().enumerate() {
                    if v8 & bit != 0 && !self.running(i) {
                        self.ch[i].since = now;
                    }
                }
                self.tstr = v8 & 0xC7;
            }
            ("TCR", Some(i)) => self.ch[i].tcr = v8,
            ("TMDR", Some(i)) => self.ch[i].tmdr = v8,
            ("TIER", Some(i)) => self.ch[i].tier = v8,
            // Flags can only be cleared; bits 7 and 6 read as set.
            ("TSR", Some(i)) => {
                let c = &mut self.ch[i];
                c.tsr = c.tsr & v8 & 0x1F | 0xC0;
            }
            ("TCNT", Some(i)) => {
                let c = &mut self.ch[i];
                c.cnt = set16(c.cnt);
                c.since = now;
            }
            (k, Some(i)) if k.len() == 4 && k.starts_with("TGR") => {
                let y = (k.as_bytes()[3] - b'A') as usize;
                if y < self.ch[i].tgrs() {
                    self.ch[i].tgr[y] = set16(self.ch[i].tgr[y]);
                } else {
                    self.other.insert(a, v8);
                }
            }
            _ => {
                self.other.insert(a, v8);
            }
        }
        true
    }
}

impl Mtu2 {
    fn latch(&self, r: &Register, byte: u32) -> u32 {
        let a = r.addr + byte;
        self.other.get(&a).map_or_else(
            || {
                let init = r.init.unwrap_or(0);
                init >> (8 * (r.bytes - 1 - byte)) & 0xFF
            },
            |&v| v as u32,
        )
    }
}

pub fn contains(a: u32) -> bool {
    (BASE..END).contains(&a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regs::{read, write};

    /// 1.07's channel 2 setting: a 1 ms TGRA interrupt.
    #[test]
    fn channel_2_millisecond_timer() {
        let mut m = Mtu2::new();
        write(&mut m, 0xFFFE_4004, 1, 0x00, 0);
        write(&mut m, 0xFFFE_4006, 2, 0, 0);
        write(&mut m, 0xFFFE_4008, 2, 0x208, 0);
        write(&mut m, 0xFFFE_400A, 2, 0xFFFF, 0);
        write(&mut m, 0xFFFE_4001, 1, 0, 0);
        write(&mut m, 0xFFFE_4000, 1, 0x23, 0);
        write(&mut m, 0xFFFE_4005, 1, 0x80, 0);
        write(&mut m, 0xFFFE_4004, 1, 0x01, 0);
        write(&mut m, 0xFFFE_4280, 1, 0x04, 0);
        let count = 64 * P_DIVIDER;
        // TGFA goes up as TCNT leaves 0x208 and clears: a period of TGRA + 1 counts.
        assert_eq!(m.next_event(), 0x209 * count);
        assert_eq!(read(&mut m, 0xFFFE_4006, 2, 0x209 * count - 1), Some(0x208));
        let mut req = vec![];
        m.update(0x209 * count);
        m.requests(&mut req);
        assert_eq!(req, [157]);
        assert_eq!(read(&mut m, 0xFFFE_4006, 2, 0x209 * count), Some(0));
        // The handler clears TGFA and shortens the next period by one count (as 1.07 does).
        write(&mut m, 0xFFFE_4005, 1, 0xFE, 0x209 * count + 3);
        write(&mut m, 0xFFFE_4008, 2, 0x207, 0x209 * count + 3);
        assert_eq!(m.next_event(), (0x209 + 0x208) * count);
        req.clear();
        m.requests(&mut req);
        assert!(req.is_empty());
        // Long after, with the flag up again, the counter is still in phase.
        let t = 0x209 * count + 10 * 0x208 * count + 5 * count;
        m.update(t);
        assert_eq!(read(&mut m, 0xFFFE_4006, 2, t), Some(5));
    }

    #[test]
    fn overflow_and_other_registers() {
        let mut m = Mtu2::new();
        write(&mut m, 0xFFFE_4384, 1, 0x10, 0); // TIER_1: TCIEV
        write(&mut m, 0xFFFE_4388, 4, 0x8000_8000, 0); // TGRA_1, TGRB_1 out of the way
        write(&mut m, 0xFFFE_4386, 2, 0xFFF0, 0);
        write(&mut m, 0xFFFE_4280, 1, 0x02, 0); // Pφ/1
        assert_eq!(m.next_event(), 16 * P_DIVIDER);
        m.update(16 * P_DIVIDER);
        let mut req = vec![];
        m.requests(&mut req);
        assert_eq!(req, [155]);
        assert_eq!(read(&mut m, 0xFFFE_420A, 1, 0), Some(0xC0)); // TOER reset value
        write(&mut m, 0xFFFE_420A, 1, 0xC1, 0);
        assert_eq!(read(&mut m, 0xFFFE_420A, 1, 0), Some(0xC1));
        assert_eq!(read(&mut m, 0xFFFE_4005, 1, 0), Some(0xC0));
    }
}
