//! The illumination around the display (`docs/hardware/panel.md`): a red and a blue LED channel
//! behind a PWM generator on I²C (IIC3 channel 1, 7-bit address 0x20).
//!
//! A write is a 16-bit register address, then data for that register and the ones after it. 1.07
//! writes registers 0–9. It animates register 5, the red level, and register 6, the blue one.
//! Bits 0 and 1 of register 9 put red and blue fully on, whatever their level. The other registers
//! are kept and ignored.

/// The IIC3 channel the generator is on.
pub const CHANNEL: u8 = 1;
/// Its address byte on a write.
pub const ADDRESS: u8 = 0x40;

const RED: usize = 5;
const BLUE: usize = 6;
const CONTROL: usize = 9;

#[derive(Debug, Clone, Default)]
pub struct Illumination {
    regs: [u8; 10],
}

impl Illumination {
    /// Takes one transfer on [`CHANNEL`]: the address byte, then what followed it.
    pub fn transfer(&mut self, bytes: &[u8]) {
        let [ADDRESS, high, low, data @ ..] = bytes else {
            return;
        };
        let first = usize::from(u16::from_be_bytes([*high, *low]));
        for (reg, &v) in self.regs.iter_mut().skip(first).zip(data) {
            *reg = v;
        }
    }

    /// The red and blue PWM duties, 0–255.
    pub fn levels(&self) -> [u8; 2] {
        let level = |reg: usize, bit: u8| {
            if self.regs[CONTROL] & 1 << bit != 0 {
                255
            } else {
                self.regs[reg]
            }
        };
        [level(RED, 0), level(BLUE, 1)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_follow_the_writes() {
        let mut i = Illumination::default();
        // As 1.07 starts it.
        i.transfer(&[ADDRESS, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0xF0]);
        assert_eq!(i.levels(), [0, 0]);
        i.transfer(&[ADDRESS, 0, 5, 200, 30]);
        assert_eq!(i.levels(), [200, 30]);
        i.transfer(&[ADDRESS, 0, 6, 0]);
        assert_eq!(i.levels(), [200, 0]);
        // Fully on by register 9, and back to the level.
        i.transfer(&[ADDRESS, 0, 9, 0xD2]);
        assert_eq!(i.levels(), [200, 255]);
        i.transfer(&[ADDRESS, 0, 9, 0xF0]);
        assert_eq!(i.levels(), [200, 0]);
    }

    #[test]
    fn other_transfers_are_ignored() {
        let mut i = Illumination::default();
        i.transfer(&[0x42, 0, 5, 9]);
        i.transfer(&[ADDRESS, 0]);
        i.transfer(&[ADDRESS, 1, 5, 9]);
        i.transfer(&[ADDRESS, 0, 9]);
        assert_eq!(i.levels(), [0, 0]);
    }
}
