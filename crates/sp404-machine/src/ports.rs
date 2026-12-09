//! I/O ports (SH7263 hardware manual section 24): the data registers of ports A–F and the port
//! registers that read the pins, with the front panel ([`Panel`]) on the pins it uses.
//!
//! A data register holds what was written; reading it gives that back, except on the panel's
//! input pins (PB1 and PE8–PE13), which read the panel. The direction registers (PxIOR) stay
//! latches in the PFC: on this board no pin is read as an input that the panel does not drive.

use crate::panel::Panel;
use crate::regs::Regs;

/// The ports' data and port registers.
const REGISTERS: [(u32, &str); 13] = [
    (0xFFFE_3802, "PADRL"),
    (0xFFFE_3882, "PBDRL"),
    (0xFFFE_389E, "PBPRL"),
    (0xFFFE_3902, "PCDRL"),
    (0xFFFE_391E, "PCPRL"),
    (0xFFFE_3982, "PDDRL"),
    (0xFFFE_399E, "PDPRL"),
    (0xFFFE_3A02, "PEDRL"),
    (0xFFFE_3A1E, "PEPRL"),
    (0xFFFE_3A80, "PFDRH"),
    (0xFFFE_3A82, "PFDRL"),
    (0xFFFE_3A9C, "PFPRH"),
    (0xFFFE_3A9E, "PFPRL"),
];

const PBDRL: u32 = 0xFFFE_3882;
const PEDRL: u32 = 0xFFFE_3A02;
const PFDRH: u32 = 0xFFFE_3A80;
const PFDRL: u32 = 0xFFFE_3A82;

pub fn contains(a: u32) -> bool {
    REGISTERS.iter().any(|&(r, _)| (r..r + 2).contains(&a))
}

#[derive(Debug, Clone, Default)]
pub struct Ports {
    /// What was last written to each data register, by [`REGISTERS`] index.
    latch: [u16; REGISTERS.len()],
    pub panel: Panel,
}

fn index(a: u32) -> Option<usize> {
    REGISTERS.iter().position(|&(r, _)| r == a)
}

impl Ports {
    pub fn new() -> Ports {
        Ports::default()
    }

    fn latch(&self, a: u32) -> u16 {
        self.latch[index(a).unwrap()]
    }

    /// The level of the pins behind data register `dr`.
    fn pins(&self, dr: u32) -> u16 {
        let v = self.latch(dr);
        match dr {
            PBDRL => v & !2 | self.panel.port_b_inputs(),
            PEDRL => v & !0x3F00 | self.panel.port_e_inputs(self.latch(PBDRL), v),
            _ => v,
        }
    }
}

impl Regs for Ports {
    const WIDTH: u8 = 2;

    fn get(&mut self, a: u32, _now: u64) -> Option<u32> {
        let i = index(a)?;
        let name = REGISTERS[i].1;
        // A port register (PxPR) reads the pins behind the data register before it.
        let dr = if name.contains("PR") {
            REGISTERS[i - 1].0
        } else {
            a
        };
        Some(self.pins(dr) as u32)
    }

    fn set(&mut self, a: u32, v: u32, now: u64) -> bool {
        let Some(i) = index(a) else {
            return false;
        };
        if REGISTERS[i].1.contains("PR") {
            // Read-only.
            return true;
        }
        self.latch[i] = v as u16;
        match a {
            PBDRL => self.panel.port_b(v as u16),
            PFDRH | PFDRL => {
                let (h, l) = (self.latch(PFDRH), self.latch(PFDRL));
                self.panel.port_f(now, h, l);
            }
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::button;

    #[test]
    fn data_registers_latch_and_inputs_read_the_panel() {
        let mut p = Ports::new();
        assert!(p.set(0xFFFE_3902, 0x0C00, 0));
        assert_eq!(p.get(0xFFFE_3902, 0), Some(0x0C00));
        assert_eq!(p.get(PBDRL, 0), Some(2), "PB1 high: released");
        p.panel.press(button("TAP TEMPO").unwrap());
        assert_eq!(p.get(PBDRL, 0), Some(0));
        assert_eq!(p.get(0xFFFE_389E, 0), Some(0), "PBPR reads the pins too");

        // Pad 1 is row 3, column 1: PE14 = PE15 = 1, PB8 = 0.
        p.panel.press(button("1").unwrap());
        p.set(PEDRL, 0xC000, 0);
        assert_eq!(p.get(PEDRL, 0), Some(0xC200));
        p.set(PBDRL, 0x0100, 0);
        assert_eq!(p.get(PEDRL, 0), Some(0xC000), "row 7");
        assert!(!p.set(0xFFFE_3886, 0, 0), "PBIORL is not a port register");
        assert!(contains(0xFFFE_3A83) && !contains(0xFFFE_3A84));
    }
}
