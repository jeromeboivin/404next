//! A/D converter (ADC, SH7263 hardware manual section 22): 10 bits, eight inputs AN0–AN7, in
//! single, multi or scan mode, started by software.
//!
//! On the SP-404SX/A the inputs are the CTRL knobs and the supply voltage (`docs/hardware/panel.md`).
//! 1.07 starts a multi-mode conversion of AN0–AN3 every 10 ms and reads the results in the
//! conversion-end interrupt (ADI).
//!
//! A conversion takes the manual's maximum time for each channel and samples the inputs when it
//! ends. The MTU2 and ADTRG start triggers (TRGS) are not modelled: 1.07 does not use them, and a
//! conversion set to wait for one never starts.

use crate::clock::{NEVER, P_DIVIDER};
use crate::regs::Regs;

pub const BASE: u32 = 0xFFFE_5800;
const ADCSR: u32 = BASE + 0x20;
/// ADI's vector.
const ADI: u32 = 171;

const ADF: u16 = 1 << 15;
const ADIE: u16 = 1 << 14;
const ADST: u16 = 1 << 13;
/// Bits a write can change (ADF only goes to 0, bit 12 is reserved).
const WRITABLE: u16 = 0x6FFF;

pub fn contains(a: u32) -> bool {
    (BASE..BASE + 0x10).contains(&a) || (ADCSR..ADCSR + 2).contains(&a)
}

#[derive(Debug, Clone)]
pub struct Adc {
    /// The level at each input AN0–AN7, 0–1023 (full scale is AVcc).
    pub inputs: [u16; 8],
    data: [u16; 8],
    csr: u16,
    /// When the conversion under way ends.
    done_at: u64,
    /// Conversions completed since power-on, for reports.
    pub conversions: u64,
}

impl Default for Adc {
    fn default() -> Self {
        Adc::new()
    }
}

impl Adc {
    pub fn new() -> Adc {
        Adc::with_inputs([0; 8])
    }

    pub fn with_inputs(inputs: [u16; 8]) -> Adc {
        Adc {
            inputs,
            data: [0; 8],
            csr: 0x0040,
            done_at: NEVER,
            conversions: 0,
        }
    }

    /// The channels one conversion covers.
    fn channels(&self) -> std::ops::RangeInclusive<usize> {
        let ch = (self.csr & 7) as usize;
        match self.csr >> 3 & 7 {
            0..=3 => ch..=ch,
            4 | 6 if ch < 4 => 0..=ch,
            4 | 6 => 4..=ch,
            _ => 0..=ch,
        }
    }

    fn scan(&self) -> bool {
        self.csr >> 3 & 6 == 6
    }

    /// Iφ cycles for one pass over the channels.
    fn duration(&self) -> u64 {
        let per_channel = [138, 274, 546, 546][(self.csr >> 6 & 3) as usize];
        per_channel * P_DIVIDER * self.channels().count() as u64
    }

    /// Brings the converter up to `now`.
    pub fn update(&mut self, now: u64) {
        while self.done_at <= now {
            for ch in self.channels() {
                self.data[ch] = (self.inputs[ch].min(1023)) << 6;
            }
            self.csr |= ADF;
            self.conversions += 1;
            if self.scan() {
                self.done_at += self.duration();
            } else {
                self.csr &= !ADST;
                self.done_at = NEVER;
            }
        }
    }

    pub fn next_event(&self) -> u64 {
        self.done_at
    }

    pub fn requests(&self, v: &mut Vec<u32>) {
        if self.csr & (ADF | ADIE) == ADF | ADIE {
            v.push(ADI);
        }
    }
}

impl Regs for Adc {
    const WIDTH: u8 = 2;

    fn get(&mut self, a: u32, now: u64) -> Option<u32> {
        self.update(now);
        match a {
            ADCSR => Some(self.csr as u32),
            _ if (BASE..BASE + 0x10).contains(&a) => {
                Some(self.data[(a - BASE) as usize / 2] as u32)
            }
            _ => None,
        }
    }

    fn set(&mut self, a: u32, v: u32, now: u64) -> bool {
        if a != ADCSR {
            // The data registers are read-only; a write does nothing.
            return (BASE..BASE + 0x10).contains(&a);
        }
        self.update(now);
        let v = v as u16;
        let start = v & ADST != 0 && self.csr & ADST == 0;
        // ADF is cleared by writing 0 (the read of 1 that must come first is not checked).
        let adf = self.csr & ADF & v;
        self.csr = adf | v & WRITABLE;
        if v & ADST == 0 {
            self.done_at = NEVER;
        } else if start && self.csr >> 9 & 0xF == 0 {
            self.done_at = now + self.duration();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_mode_converts_an0_to_an3_then_interrupts() {
        let mut adc = Adc::new();
        adc.inputs = [100, 200, 300, 1023, 5, 6, 7, 8];
        assert!(adc.set(ADCSR, 0x6063, 1000));
        let mut v = vec![];
        adc.requests(&mut v);
        assert!(v.is_empty());
        let end = 1000 + 4 * 274 * P_DIVIDER;
        assert_eq!(adc.next_event(), end);
        adc.update(end - 1);
        assert_eq!(adc.get(ADCSR, end - 1), Some(0x6063));
        adc.update(end);
        adc.requests(&mut v);
        assert_eq!(v, [ADI]);
        assert_eq!(adc.get(ADCSR, end), Some(0xC063), "ADF set, ADST cleared");
        let data: Vec<_> = (0..5)
            .map(|i| adc.get(BASE + 2 * i, end).unwrap())
            .collect();
        assert_eq!(data, [100 << 6, 200 << 6, 300 << 6, 1023 << 6, 0]);
        // 1.07's handler: ADST off, then ADF off.
        adc.set(ADCSR, 0xC063 & !ADST as u32, end);
        adc.set(ADCSR, 0x4063, end);
        v.clear();
        adc.requests(&mut v);
        assert!(v.is_empty());
        assert_eq!(adc.next_event(), NEVER);
    }

    #[test]
    fn scan_mode_repeats_and_single_mode_converts_one_channel() {
        let mut adc = Adc::new();
        adc.inputs[5] = 512;
        adc.set(ADCSR, u32::from(ADST) | 5, 0);
        adc.update(10_000);
        assert_eq!(adc.get(BASE + 10, 10_000), Some(512 << 6));
        assert_eq!(adc.get(BASE, 10_000), Some(0));
        assert_eq!(adc.conversions, 1);

        let mut adc = Adc::new();
        adc.set(ADCSR, u32::from(ADST) | 0b110_001, 0);
        // CKS = 0: 138 Pφ cycles a channel, two channels a pass.
        adc.update(2 * 2 * 138 * P_DIVIDER);
        assert_eq!(adc.conversions, 2);
        assert_ne!(adc.get(ADCSR, 0).unwrap() as u16 & ADST, 0);
    }
}
