//! Compare match timer (CMT, SH7263 hardware manual section 12): two 16-bit channels counting
//! Pφ/8, /32, /128 or /512. The firmware's 1 ms RTOS tick is channel 0 (CMCOR0 = 4165, Pφ/8).
//!
//! Counters are computed lazily from the time: a channel only does work when it is read or
//! written, or when its next compare match is due.

use crate::clock::{NEVER, P_DIVIDER};
use crate::regs::Regs;

pub const BASE: u32 = 0xFFFE_C000;
const CMSTR: u32 = BASE;
/// CMI0's vector; CMI1 is the next one.
const CMI0: u32 = 142;

#[derive(Debug, Clone)]
struct Channel {
    csr: u16,
    cnt: u16,
    cor: u16,
    /// The time at which `cnt` was last exact (the start of a count period).
    since: u64,
}

impl Channel {
    fn new() -> Channel {
        Channel {
            csr: 0,
            cnt: 0,
            cor: 0xFFFF,
            since: 0,
        }
    }

    /// Iφ cycles per count.
    fn period(&self) -> u64 {
        [8, 32, 128, 512][(self.csr & 3) as usize] * P_DIVIDER
    }

    /// Counts from `cnt` to the one that matches CMCOR and clears the counter.
    fn to_match(&self) -> u64 {
        let (cnt, cor) = (self.cnt as u64, self.cor as u64);
        if cnt <= cor {
            cor - cnt + 1
        } else {
            0x1_0000 - cnt + cor + 1
        }
    }

    /// Brings the counter up to `now`.
    fn sync(&mut self, now: u64) {
        let p = self.period();
        let n = now.saturating_sub(self.since) / p;
        if n == 0 {
            return;
        }
        self.since += n * p;
        let d = self.to_match();
        if n >= d {
            self.csr |= 0x80;
            self.cnt = ((n - d) % (self.cor as u64 + 1)) as u16;
        } else {
            self.cnt = (self.cnt as u64 + n) as u16;
        }
    }
}

#[derive(Debug, Clone)]
pub struct Cmt {
    cmstr: u16,
    ch: [Channel; 2],
}

impl Default for Cmt {
    fn default() -> Self {
        Cmt::new()
    }
}

impl Cmt {
    pub fn new() -> Cmt {
        Cmt {
            cmstr: 0,
            ch: [Channel::new(), Channel::new()],
        }
    }

    fn running(&self, i: usize) -> bool {
        self.cmstr & (1 << i) != 0
    }

    fn sync(&mut self, now: u64) {
        for i in 0..2 {
            if self.running(i) {
                self.ch[i].sync(now);
            }
        }
    }

    /// The register at `a` (`None` if there is none).
    pub fn read16(&mut self, a: u32, now: u64) -> Option<u16> {
        self.sync(now);
        let (i, reg) = register(a)?;
        Some(match (i, reg) {
            (_, Reg::Cmstr) => self.cmstr,
            (i, Reg::Csr) => self.ch[i].csr,
            (i, Reg::Cnt) => self.ch[i].cnt,
            (i, Reg::Cor) => self.ch[i].cor,
        })
    }

    pub fn write16(&mut self, a: u32, v: u16, now: u64) -> bool {
        self.sync(now);
        let Some((i, reg)) = register(a) else {
            return false;
        };
        match reg {
            Reg::Cmstr => {
                for i in 0..2 {
                    let on = v & (1 << i) != 0;
                    if on && !self.running(i) {
                        self.ch[i].since = now;
                    } else if !on && self.running(i) {
                        self.ch[i].cnt = 0;
                    }
                }
                self.cmstr = v & 3;
            }
            // CMF can only be cleared (write 0 after reading 1; the read is not checked).
            Reg::Csr => {
                let c = &mut self.ch[i];
                c.csr = (c.csr & v & 0x80) | (v & 0x43);
            }
            Reg::Cnt => {
                self.ch[i].cnt = v;
                self.ch[i].since = now;
            }
            Reg::Cor => self.ch[i].cor = v,
        }
        true
    }

    /// When the next compare match flag goes up (only a 0 → 1 change matters).
    pub fn next_event(&self) -> u64 {
        (0..2)
            .filter(|&i| self.running(i) && self.ch[i].csr & 0x80 == 0)
            .map(|i| {
                let c = &self.ch[i];
                c.since + c.to_match() * c.period()
            })
            .min()
            .unwrap_or(NEVER)
    }

    pub fn update(&mut self, now: u64) {
        self.sync(now);
    }

    pub fn requests(&self, out: &mut Vec<u32>) {
        for (i, c) in self.ch.iter().enumerate() {
            if c.csr & 0xC0 == 0xC0 {
                out.push(CMI0 + i as u32);
            }
        }
    }
}

impl Regs for Cmt {
    const WIDTH: u8 = 2;
    fn get(&mut self, a: u32, now: u64) -> Option<u32> {
        self.read16(a, now).map(u32::from)
    }
    fn set(&mut self, a: u32, v: u32, now: u64) -> bool {
        self.write16(a, v as u16, now)
    }
}

enum Reg {
    Cmstr,
    Csr,
    Cnt,
    Cor,
}

fn register(a: u32) -> Option<(usize, Reg)> {
    if a == CMSTR {
        return Some((0, Reg::Cmstr));
    }
    let o = a.checked_sub(BASE + 2)?;
    let i = (o / 6) as usize;
    if i > 1 || o % 2 != 0 {
        return None;
    }
    Some((
        i,
        match o % 6 {
            0 => Reg::Csr,
            2 => Reg::Cnt,
            _ => Reg::Cor,
        },
    ))
}

pub fn contains(a: u32) -> bool {
    (BASE..BASE + 0x0E).contains(&a)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The firmware's tick: CMCOR0 = 4165 at Pφ/8 is 33,328 Pφ cycles, 1 ms at 33.33 MHz.
    #[test]
    fn one_millisecond_tick() {
        let mut cmt = Cmt::new();
        cmt.write16(0xFFFE_C006, 0x1045, 0);
        cmt.write16(0xFFFE_C002, 0x40, 0);
        cmt.write16(CMSTR, 1, 100);
        let period = 4166 * 8 * P_DIVIDER;
        assert_eq!(cmt.next_event(), 100 + period);

        let mut req = vec![];
        cmt.update(100 + period - 1);
        cmt.requests(&mut req);
        assert!(req.is_empty());
        assert_eq!(cmt.read16(0xFFFE_C004, 100 + period - 1), Some(4165));

        cmt.update(100 + period);
        cmt.requests(&mut req);
        assert_eq!(req, [142]);
        assert_eq!(cmt.read16(0xFFFE_C004, 100 + period), Some(0));
        assert_eq!(cmt.next_event(), NEVER, "CMF already set");

        // The handler clears CMF; the next match is one period after the first.
        cmt.write16(0xFFFE_C002, 0x40, 100 + period + 50);
        assert_eq!(cmt.next_event(), 100 + 2 * period);
        req.clear();
        cmt.requests(&mut req);
        assert!(req.is_empty());
    }

    #[test]
    fn stop_clears_the_counter() {
        let mut cmt = Cmt::new();
        cmt.write16(0xFFFE_C008, 0x0001, 0); // channel 1, Pφ/32
        cmt.write16(CMSTR, 2, 0);
        assert_eq!(cmt.read16(0xFFFE_C00A, 32 * P_DIVIDER * 10), Some(10));
        cmt.write16(CMSTR, 0, 32 * P_DIVIDER * 10);
        assert_eq!(cmt.read16(0xFFFE_C00A, 32 * P_DIVIDER * 100), Some(0));
        assert_eq!(cmt.next_event(), NEVER);
    }
}
