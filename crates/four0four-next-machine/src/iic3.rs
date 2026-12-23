//! I²C bus interface 3 (IIC3, SH7263 hardware manual section 15), master mode only, four
//! channels.
//!
//! A minimal model: bytes go out (or come in) at once, every byte is acknowledged, and nothing
//! answers, so received bytes are 0xFF (an idle bus). Each transfer between a start and a stop
//! condition is kept in [`Iic3::log`]. What 1.07 writes to address 0x20 on channel 1 goes to
//! [`Iic3::illumination`].

use crate::illum::{self, Illumination};
use crate::regs::Regs;

pub const BASE: u32 = 0xFFFE_E000;
const CHANNELS: usize = 4;
/// STPI0's vector; each channel has five (STPI, NAKI, RXI, TXI, TEI).
const STPI0: u32 = 172;
/// Transfers kept in the log.
const LOG_LIMIT: usize = 256;

// ICSR bits.
const TDRE: u8 = 0x80;
const TEND: u8 = 0x40;
const RDRF: u8 = 0x20;
const NACKF: u8 = 0x10;
const STOP: u8 = 0x08;
// ICCR1 bits.
const MST: u8 = 0x20;
const TRS: u8 = 0x10;
// ICCR2 bits.
const BBSY: u8 = 0x80;
const SCP: u8 = 0x40;
const IICRST: u8 = 0x02;

/// One transfer, start to stop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transfer {
    pub channel: u8,
    /// Every byte on the bus in order, the address byte first. Received bytes are included.
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
struct Channel {
    iccr1: u8,
    iccr2: u8,
    icmr: u8,
    icier: u8,
    icsr: u8,
    sar: u8,
    icdrt: u8,
    icdrr: u8,
    nf2cyc: u8,
    current: Option<Vec<u8>>,
}

impl Channel {
    fn new() -> Channel {
        Channel {
            iccr1: 0,
            iccr2: 0x7D,
            icmr: 0x38,
            icier: 0,
            icsr: 0,
            sar: 0,
            icdrt: 0xFF,
            icdrr: 0xFF,
            nf2cyc: 0,
            current: None,
        }
    }

    fn busy(&self) -> bool {
        self.iccr2 & BBSY != 0
    }
}

#[derive(Debug, Clone)]
pub struct Iic3 {
    ch: Vec<Channel>,
    pub log: Vec<Transfer>,
    pub illumination: Illumination,
}

impl Default for Iic3 {
    fn default() -> Self {
        Iic3::new()
    }
}

impl Iic3 {
    pub fn new() -> Iic3 {
        Iic3 {
            ch: (0..CHANNELS).map(|_| Channel::new()).collect(),
            log: Vec::new(),
            illumination: Illumination::default(),
        }
    }

    pub fn read8(&mut self, a: u32) -> Option<u8> {
        let (i, o) = register(a)?;
        let c = &mut self.ch[i];
        Some(match o {
            0 => c.iccr1,
            1 => c.iccr2,
            2 => c.icmr,
            3 => c.icier,
            4 => c.icsr,
            5 => c.sar,
            6 => c.icdrt,
            7 => {
                // Reading the receive register lets the next byte in.
                let v = c.icdrr;
                if c.busy() && c.iccr1 & (MST | TRS) == MST {
                    c.icdrr = 0xFF;
                    if let Some(t) = &mut c.current {
                        t.push(0xFF);
                    }
                    c.icsr |= RDRF;
                } else {
                    c.icsr &= !RDRF;
                }
                v
            }
            8 => c.nf2cyc,
            _ => return None,
        })
    }

    pub fn write8(&mut self, a: u32, v: u8) -> bool {
        let Some((i, o)) = register(a) else {
            return false;
        };
        let c = &mut self.ch[i];
        match o {
            0 => c.iccr1 = v,
            1 => {
                if v & IICRST != 0 {
                    c.icsr = 0;
                    c.current = None;
                    c.iccr2 = 0x7D;
                    return true;
                }
                if v & SCP == 0 && c.iccr1 & MST != 0 {
                    if v & BBSY != 0 {
                        // Start (or repeated start) condition.
                        c.icsr = c.icsr & !(STOP | NACKF | TEND) | TDRE;
                        c.iccr2 |= BBSY;
                        self.start(i);
                    } else if self.ch[i].busy() {
                        // Stop condition.
                        let c = &mut self.ch[i];
                        c.iccr2 &= !BBSY;
                        c.icsr |= STOP;
                        self.finish(i);
                    }
                }
                // The other bits read back the idle-high lines (SCP, SDAO, SDAOP, SCLO read 1).
                let c = &mut self.ch[i];
                c.iccr2 = c.iccr2 & BBSY | 0x7D;
            }
            2 => c.icmr = v,
            3 => c.icier = v & 0xFD | c.icier & 0x02,
            // Flags are cleared by writing 0.
            4 => c.icsr &= v,
            5 => c.sar = v,
            6 => {
                c.icdrt = v;
                if c.busy() && c.iccr1 & (MST | TRS) == (MST | TRS) {
                    if let Some(t) = &mut c.current {
                        t.push(v);
                    }
                    // Acknowledged (ICIER.ACKBR = 0); the byte is out.
                    c.icier &= !0x02;
                    c.icsr |= TDRE | TEND;
                } else {
                    c.icsr &= !(TDRE | TEND);
                }
            }
            7 => {}
            8 => c.nf2cyc = v,
            _ => return false,
        }
        true
    }

    fn start(&mut self, i: usize) {
        self.finish(i);
        self.ch[i].current = Some(Vec::new());
    }

    fn finish(&mut self, i: usize) {
        if let Some(bytes) = self.ch[i].current.take()
            && !bytes.is_empty()
        {
            if i as u8 == illum::CHANNEL {
                self.illumination.transfer(&bytes);
            }
            if self.log.len() == LOG_LIMIT {
                self.log.remove(0);
            }
            self.log.push(Transfer {
                channel: i as u8,
                bytes,
            });
        }
    }

    pub fn requests(&self, out: &mut Vec<u32>) {
        for (i, c) in self.ch.iter().enumerate() {
            let base = STPI0 + 5 * i as u32;
            let (ie, sr) = (c.icier, c.icsr);
            let pending = [
                ie & 0x08 != 0 && sr & STOP != 0,
                ie & 0x10 != 0 && sr & NACKF != 0,
                ie & 0x20 != 0 && sr & RDRF != 0,
                ie & 0x80 != 0 && sr & TDRE != 0,
                ie & 0x40 != 0 && sr & TEND != 0,
            ];
            for (k, p) in pending.into_iter().enumerate() {
                if p {
                    out.push(base + k as u32);
                }
            }
        }
    }
}

impl Regs for Iic3 {
    const WIDTH: u8 = 1;
    fn get(&mut self, a: u32, _: u64) -> Option<u32> {
        self.read8(a).map(u32::from)
    }
    fn set(&mut self, a: u32, v: u32, _: u64) -> bool {
        self.write8(a, v as u8)
    }
}

fn register(a: u32) -> Option<(usize, u32)> {
    let o = a.checked_sub(BASE)?;
    let i = (o / 0x400) as usize;
    (i < CHANNELS && o % 0x400 <= 8).then_some((i, o % 0x400))
}

pub fn contains(a: u32) -> bool {
    (BASE..BASE + 0x1000).contains(&a)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CH1: u32 = BASE + 0x400;

    /// The sequence 1.07's driver at 0x0C0AEDC4 uses.
    #[test]
    fn master_transmit() {
        let mut iic = Iic3::new();
        assert_eq!(iic.read8(CH1 + 1).unwrap() & BBSY, 0);
        iic.write8(CH1, 0x80 | MST | TRS);
        iic.write8(CH1 + 1, 0x8D);
        assert_ne!(iic.read8(CH1 + 1).unwrap() & BBSY, 0);
        for b in [0x40, 0x12, 0x34, 0x56] {
            iic.write8(CH1 + 6, b);
            assert_eq!(iic.read8(CH1 + 4).unwrap() & (TDRE | TEND), TDRE | TEND);
        }
        iic.write8(CH1 + 4, !TEND);
        iic.write8(CH1 + 4, !STOP);
        iic.write8(CH1 + 1, 0x0D);
        assert_ne!(iic.read8(CH1 + 4).unwrap() & STOP, 0);
        assert_eq!(iic.read8(CH1 + 1).unwrap() & BBSY, 0);
        assert_eq!(
            iic.log,
            [Transfer {
                channel: 1,
                bytes: vec![0x40, 0x12, 0x34, 0x56]
            }]
        );
    }

    #[test]
    fn interrupt_requests() {
        let mut iic = Iic3::new();
        iic.write8(BASE + 3, 0x80); // TIE on channel 0
        iic.write8(BASE, 0x80 | MST | TRS);
        iic.write8(BASE + 1, 0x80);
        let mut req = vec![];
        iic.requests(&mut req);
        assert_eq!(req, [175]);
    }
}
