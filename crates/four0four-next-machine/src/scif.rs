//! Serial communication interface with FIFO, channel 0 (SCIF0, SH7263 hardware manual section
//! 16), asynchronous mode only: the SP-404SX/A's MIDI IN.
//!
//! 1.07 sets SCIF0 up for 31,566 baud (SCBRR = 32 at Pφ = 33.33 MHz) with the receiver and its
//! interrupts on, and a receive trigger of one byte. Its receive handler (RXI0) drains the FIFO
//! into the MIDI parser; BRI0 and ERI0 empty the FIFO and clear the errors. It never enables the
//! transmitter: the unit has no MIDI OUT.
//!
//! Bytes arrive on RxD through [`Scif::receive`], each no earlier than a given machine time. The
//! line carries one byte per frame time at the programmed rate, so bytes sent together queue up
//! as on a real cable. A byte that arrives with the receiver off is lost; one that finds the FIFO
//! full sets ORER. Framing and parity errors and breaks never happen. Transmitted bytes go to
//! [`Scif::sent`] at once, with TDFE and TEND always set. Channels 1–3 stay stand-ins.

use std::collections::VecDeque;

use crate::clock::{NEVER, P_DIVIDER};
use crate::regs::Regs;

pub const BASE: u32 = 0xFFFE_8000;
const SCSMR: u32 = BASE;
const SCBRR: u32 = BASE + 0x04;
const SCSCR: u32 = BASE + 0x08;
const SCFTDR: u32 = BASE + 0x0C;
const SCFSR: u32 = BASE + 0x10;
const SCFRDR: u32 = BASE + 0x14;
const SCFCR: u32 = BASE + 0x18;
const SCFDR: u32 = BASE + 0x1C;
const SCSPTR: u32 = BASE + 0x20;
const SCLSR: u32 = BASE + 0x24;
const SCEMR: u32 = BASE + 0x28;
const END: u32 = BASE + 0x2A;

/// The channel's vectors.
const BRI: u32 = 192;
const ERI: u32 = 193;
const RXI: u32 = 194;
const TXI: u32 = 195;

// SCSCR
const TIE: u16 = 1 << 7;
const RIE: u16 = 1 << 6;
const TE: u16 = 1 << 5;
const RE: u16 = 1 << 4;
const REIE: u16 = 1 << 3;
// SCFSR
const ER: u16 = 1 << 7;
const TEND: u16 = 1 << 6;
const TDFE: u16 = 1 << 5;
const BRK: u16 = 1 << 4;
const RDF: u16 = 1 << 1;
const DR: u16 = 1 << 0;
/// SCFSR flags a write of 0 clears.
const FLAGS: u16 = ER | TEND | TDFE | BRK | RDF | DR;
// SCLSR
const ORER: u16 = 1 << 0;
// SCFCR
const RFRST: u16 = 1 << 1;

const FIFO: usize = 16;

pub fn contains(a: u32) -> bool {
    (BASE..END).contains(&a)
}

#[derive(Debug, Clone)]
pub struct Scif {
    smr: u16,
    brr: u8,
    scr: u16,
    fsr: u16,
    fcr: u16,
    sptr: u16,
    lsr: u16,
    emr: u16,
    /// The receive FIFO.
    rx: VecDeque<u8>,
    /// Bytes on their way to RxD, each with the earliest machine time its frame may start.
    input: VecDeque<(u64, u8)>,
    /// When the byte on the line now has been received; NEVER if the line is idle.
    frame_end: u64,
    /// When the line is free for the next frame.
    line_free: u64,
    /// When DR sets: the FIFO holds fewer bytes than the trigger and the line has been quiet for
    /// 1.5 frames.
    dr_at: u64,
    /// Bytes written to SCFTDR with the transmitter on.
    pub sent: Vec<u8>,
    /// Bytes received into the FIFO, lost to an overrun, and lost with the receiver off.
    pub received: u64,
    pub overruns: u64,
    pub dropped: u64,
}

impl Default for Scif {
    fn default() -> Self {
        Scif::new()
    }
}

impl Scif {
    pub fn new() -> Scif {
        Scif {
            smr: 0,
            brr: 0xFF,
            scr: 0,
            fsr: TEND | TDFE,
            fcr: 0,
            sptr: 0,
            lsr: 0,
            emr: 0,
            rx: VecDeque::with_capacity(FIFO),
            input: VecDeque::new(),
            frame_end: NEVER,
            line_free: 0,
            dr_at: NEVER,
            sent: Vec::new(),
            received: 0,
            overruns: 0,
            dropped: 0,
        }
    }

    /// Sends `byte` to RxD: its frame starts at `at`, or when the bytes before it are through.
    pub fn receive(&mut self, at: u64, byte: u8) {
        let at = self.input.back().map_or(at, |&(last, _)| at.max(last));
        self.input.push_back((at, byte));
        self.schedule();
    }

    /// Bytes still on their way to RxD.
    pub fn pending(&self) -> usize {
        self.input.len()
    }

    /// Iφ cycles per bit: Pφ / (32 × 2^(2n) × (N + 1)) baud, or 16 for ABCS.
    fn bit_time(&self) -> u64 {
        let clocks = if self.emr & 1 != 0 { 16 } else { 32 };
        clocks * (1 << (2 * (self.smr & 3))) * (u64::from(self.brr) + 1) * P_DIVIDER
    }

    /// Iφ cycles per frame: start bit, 7 or 8 data bits, parity, 1 or 2 stop bits.
    fn frame_time(&self) -> u64 {
        let data = if self.smr & 1 << 6 != 0 { 7 } else { 8 };
        let parity = u64::from(self.smr & 1 << 5 != 0);
        let stop = if self.smr & 1 << 3 != 0 { 2 } else { 1 };
        (1 + data + parity + stop) * self.bit_time()
    }

    fn trigger(&self) -> usize {
        [1, 4, 8, 14][(self.fcr >> 6 & 3) as usize]
    }

    /// Starts the next frame if the line is idle and a byte waits.
    fn schedule(&mut self) {
        if self.frame_end == NEVER
            && let Some(&(at, _)) = self.input.front()
        {
            self.frame_end = at.max(self.line_free) + self.frame_time();
        }
    }

    /// Brings the channel up to `now`.
    pub fn update(&mut self, now: u64) {
        while self.frame_end <= now {
            let (_, byte) = self.input.pop_front().expect("a frame on the line");
            self.line_free = self.frame_end;
            if self.scr & RE == 0 {
                self.dropped += 1;
            } else if self.rx.len() == FIFO {
                self.lsr |= ORER;
                self.overruns += 1;
            } else {
                self.rx.push_back(byte);
                self.received += 1;
                if self.rx.len() >= self.trigger() {
                    self.fsr |= RDF;
                }
            }
            self.frame_end = NEVER;
            self.schedule();
            self.arm_dr();
        }
        if self.dr_at <= now {
            self.dr_at = NEVER;
            if !self.rx.is_empty() {
                self.fsr |= DR;
            }
        }
    }

    fn arm_dr(&mut self) {
        self.dr_at = if !self.rx.is_empty() && self.rx.len() < self.trigger() {
            self.line_free + self.frame_time() * 3 / 2
        } else {
            NEVER
        };
    }

    pub fn next_event(&self) -> u64 {
        self.frame_end.min(self.dr_at)
    }

    pub fn requests(&self, v: &mut Vec<u32>) {
        let errors_on = self.scr & (RIE | REIE) != 0;
        if self.scr & RIE != 0 && self.fsr & (RDF | DR) != 0 {
            v.push(RXI);
        }
        if errors_on && self.fsr & ER != 0 {
            v.push(ERI);
        }
        if errors_on && (self.fsr & BRK != 0 || self.lsr & ORER != 0) {
            v.push(BRI);
        }
        if self.scr & TIE != 0 && self.fsr & TDFE != 0 {
            v.push(TXI);
        }
    }

    /// The 8-bit registers sit in the upper byte of their 16-bit slot.
    fn read(&mut self, a: u32) -> Option<u16> {
        Some(match a {
            SCSMR => self.smr,
            SCBRR => u16::from(self.brr) << 8,
            SCSCR => self.scr,
            SCFTDR => 0,
            SCFSR => self.fsr,
            SCFRDR => {
                let byte = self.rx.pop_front().unwrap_or(0);
                self.arm_dr();
                u16::from(byte) << 8
            }
            SCFCR => self.fcr,
            SCFDR => self.rx.len() as u16,
            SCSPTR => self.sptr,
            SCLSR => self.lsr,
            SCEMR => self.emr,
            _ => return None,
        })
    }
}

impl Regs for Scif {
    const WIDTH: u8 = 2;

    fn get(&mut self, a: u32, now: u64) -> Option<u32> {
        self.update(now);
        self.read(a).map(u32::from)
    }

    fn set(&mut self, a: u32, v: u32, now: u64) -> bool {
        self.update(now);
        let v = v as u16;
        match a {
            SCSMR => self.smr = v,
            SCBRR => self.brr = (v >> 8) as u8,
            SCSCR => self.scr = v,
            SCFTDR => {
                if self.scr & TE != 0 {
                    self.sent.push((v >> 8) as u8);
                }
            }
            SCFSR => {
                // A flag is cleared by writing 0 (the read of 1 that must come first is not
                // checked). RDF stays while the FIFO still holds the trigger count.
                let mut keep = !FLAGS | v;
                if self.rx.len() >= self.trigger() {
                    keep |= RDF;
                }
                // The transmitter is never busy.
                self.fsr = self.fsr & keep | TEND | TDFE;
            }
            SCFRDR | SCFDR => {}
            SCFCR => {
                self.fcr = v;
                if v & RFRST != 0 {
                    self.rx.clear();
                    self.arm_dr();
                }
            }
            SCSPTR => self.sptr = v,
            SCLSR => self.lsr &= v | !ORER,
            SCEMR => self.emr = v,
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1.07's set-up: 8N1, SCBRR = 32, receiver and its interrupt on, trigger 1.
    fn midi() -> Scif {
        let mut s = Scif::new();
        s.set(SCFCR, 6, 0);
        s.set(SCSMR, 0, 0);
        s.set(SCBRR, 32 << 8, 0);
        s.set(SCFCR, 0x30, 0);
        s.set(SCSCR, u32::from(RE | RIE), 0);
        s
    }

    fn requests(s: &Scif) -> Vec<u32> {
        let mut v = vec![];
        s.requests(&mut v);
        v
    }

    #[test]
    fn a_byte_takes_a_frame_at_31_566_baud() {
        let mut s = midi();
        let frame = 10 * 32 * 33 * P_DIVIDER;
        assert_eq!(s.frame_time(), frame);
        s.receive(1000, 0x90);
        s.receive(1000, 0x24);
        assert_eq!(s.next_event(), 1000 + frame);
        s.update(1000 + frame - 1);
        assert!(requests(&s).is_empty());
        s.update(1000 + frame);
        assert_eq!(requests(&s), [RXI]);
        assert_eq!(s.get(SCFDR, 1000 + frame), Some(1));
        assert_eq!(s.next_event(), 1000 + 2 * frame, "the second byte follows");
        // 1.07's handler: read while SCFDR says so, then clear RDF.
        assert_eq!(s.get(SCFRDR, 1000 + frame), Some(0x9000));
        s.set(SCFSR, u32::from(!RDF), 1000 + frame);
        assert!(requests(&s).is_empty());
        s.update(1000 + 2 * frame);
        assert_eq!(s.get(SCFRDR, 1000 + 2 * frame), Some(0x2400));
        assert_eq!(s.received, 2);
    }

    #[test]
    fn a_full_fifo_overruns_and_bri_clears_it() {
        let mut s = midi();
        for b in 0..17 {
            s.receive(0, b);
        }
        s.update(17 * s.frame_time());
        assert_eq!(s.get(SCFDR, 0), Some(16));
        assert_eq!(s.overruns, 1);
        assert!(requests(&s).contains(&BRI));
        s.set(SCLSR, 0, 0);
        assert_eq!(requests(&s), [RXI]);
        s.set(SCFCR, u32::from(RFRST), 0);
        s.set(SCFSR, 0, 0);
        assert!(requests(&s).is_empty());
    }

    #[test]
    fn bytes_are_lost_with_the_receiver_off() {
        let mut s = Scif::new();
        s.set(SCBRR, 32 << 8, 0);
        s.receive(0, 0xF8);
        s.update(NEVER - 1);
        assert_eq!((s.received, s.dropped), (0, 1));
        assert_eq!(s.get(SCFDR, 0), Some(0));
    }

    #[test]
    fn dr_reports_bytes_below_the_trigger() {
        let mut s = midi();
        s.set(SCFCR, 0x40, 0); // trigger 4
        s.receive(0, 0xF8);
        let f = s.frame_time();
        s.update(f);
        assert!(requests(&s).is_empty());
        assert_eq!(s.next_event(), f + f * 3 / 2);
        s.update(f + f * 3 / 2);
        assert_eq!(requests(&s), [RXI]);
    }
}
