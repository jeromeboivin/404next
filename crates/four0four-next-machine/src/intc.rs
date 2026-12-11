//! Interrupt controller (INTC, SH7263 hardware manual section 6).
//!
//! Devices raise interrupt *requests* by vector number. The INTC gives each one the priority level
//! of its IPR field, picks the highest (ties go to the lower vector, which is the manual's default
//! priority order and also the order inside an IPR field), and decides how the CPU banks
//! registers for it (IBNR, IBCR).
//!
//! Not modelled yet: IRQ and PINT pins (nothing drives them), and NMI.

use sh2a::Banking;

use crate::regs::Regs;

/// One interrupt source: its name and where its priority level lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source {
    pub vector: u32,
    pub name: &'static str,
    /// IPR number (1, 2, 5–17).
    pub ipr: u8,
    /// Bit position of the 4-bit field.
    pub shift: u8,
}

/// Groups of consecutive vectors that share an IPR field: (first vector, names, IPR, shift).
/// From table 6.4. TCI4V follows table 6.3 (IPR11 bits 3–0); table 6.4 gives bits 15–12, a typo.
const GROUPS: &[(u32, &[&str], u8, u8)] = &[
    (64, &["IRQ0"], 1, 12),
    (65, &["IRQ1"], 1, 8),
    (66, &["IRQ2"], 1, 4),
    (67, &["IRQ3"], 1, 0),
    (68, &["IRQ4"], 2, 12),
    (69, &["IRQ5"], 2, 8),
    (70, &["IRQ6"], 2, 4),
    (71, &["IRQ7"], 2, 0),
    (
        80,
        &[
            "PINT0", "PINT1", "PINT2", "PINT3", "PINT4", "PINT5", "PINT6", "PINT7",
        ],
        5,
        12,
    ),
    (108, &["DEI0", "HEI0"], 6, 12),
    (112, &["DEI1", "HEI1"], 6, 8),
    (116, &["DEI2", "HEI2"], 6, 4),
    (120, &["DEI3", "HEI3"], 6, 0),
    (124, &["DEI4", "HEI4"], 7, 12),
    (128, &["DEI5", "HEI5"], 7, 8),
    (132, &["DEI6", "HEI6"], 7, 4),
    (136, &["DEI7", "HEI7"], 7, 0),
    (140, &["USBI"], 8, 12),
    (141, &["LCDCI"], 8, 8),
    (142, &["CMI0"], 8, 4),
    (143, &["CMI1"], 8, 0),
    (144, &["BSC CMI"], 9, 12),
    (145, &["WDT ITI"], 9, 8),
    (146, &["TGI0A", "TGI0B", "TGI0C", "TGI0D"], 9, 4),
    (150, &["TCI0V", "TGI0E", "TGI0F"], 9, 0),
    (153, &["TGI1A", "TGI1B"], 10, 12),
    (155, &["TCI1V", "TCI1U"], 10, 8),
    (157, &["TGI2A", "TGI2B"], 10, 4),
    (159, &["TCI2V", "TCI2U"], 10, 0),
    (161, &["TGI3A", "TGI3B", "TGI3C", "TGI3D"], 11, 12),
    (165, &["TCI3V"], 11, 8),
    (166, &["TGI4A", "TGI4B", "TGI4C", "TGI4D"], 11, 4),
    (170, &["TCI4V"], 11, 0),
    (171, &["ADI"], 12, 12),
    (
        172,
        &["STPI0", "NAKI0", "RXI0 (IIC3)", "TXI0 (IIC3)", "TEI0"],
        12,
        8,
    ),
    (
        177,
        &["STPI1", "NAKI1", "RXI1 (IIC3)", "TXI1 (IIC3)", "TEI1"],
        12,
        4,
    ),
    (
        182,
        &["STPI2", "NAKI2", "RXI2 (IIC3)", "TXI2 (IIC3)", "TEI2"],
        12,
        0,
    ),
    (
        187,
        &["STPI3", "NAKI3", "RXI3 (IIC3)", "TXI3 (IIC3)", "TEI3"],
        13,
        12,
    ),
    (192, &["BRI0", "ERI0", "RXI0", "TXI0"], 13, 8),
    (196, &["BRI1", "ERI1", "RXI1", "TXI1"], 13, 4),
    (200, &["BRI2", "ERI2", "RXI2", "TXI2"], 13, 0),
    (204, &["BRI3", "ERI3", "RXI3", "TXI3"], 14, 12),
    (208, &["SSERI0", "SSRXI0", "SSTXI0"], 14, 8),
    (211, &["SSERI1", "SSRXI1", "SSTXI1"], 14, 4),
    (214, &["SSII0"], 14, 0),
    (215, &["SSII1"], 15, 12),
    (216, &["SSII2"], 15, 8),
    (217, &["SSII3"], 15, 4),
    (
        218,
        &["ISY", "IERR", "ITARG", "ISEC", "IBUF", "IREADY"],
        15,
        0,
    ),
    (224, &["FLSTEI", "FLTENDI", "FLTREQ0I", "FLTREQ1I"], 16, 12),
    (228, &["SDHI3", "SDHI0", "SDHI1"], 16, 8),
    (231, &["ARM", "PRD", "CUP"], 16, 4),
    (234, &["ERS0", "OVR0", "RM00", "RM10", "SLE0"], 16, 0),
    (239, &["ERS1", "OVR1", "RM01", "RM11", "SLE1"], 17, 12),
    (244, &["OVF", "ODFI", "IDEI"], 17, 8),
    (247, &["IEBI"], 17, 4),
];

/// The interrupt source with this vector, if it is one.
pub fn source(vector: u32) -> Option<Source> {
    GROUPS.iter().find_map(|&(first, names, ipr, shift)| {
        let i = vector.checked_sub(first)? as usize;
        names.get(i).map(|&name| Source {
            vector,
            name,
            ipr,
            shift,
        })
    })
}

pub const BASE: u32 = 0xFFFE_0800;
const IBCR: u32 = 0xFFFE_080C;
const IBNR: u32 = 0xFFFE_080E;

/// IPR addresses by IPR number (0 where there is none).
const IPR_ADDR: [u32; 18] = [
    0,
    0xFFFE_0818,
    0xFFFE_081A,
    0,
    0,
    0xFFFE_0820,
    0xFFFE_0C00,
    0xFFFE_0C02,
    0xFFFE_0C04,
    0xFFFE_0C06,
    0xFFFE_0C08,
    0xFFFE_0C0A,
    0xFFFE_0C0C,
    0xFFFE_0C0E,
    0xFFFE_0C10,
    0xFFFE_0C12,
    0xFFFE_0C14,
    0xFFFE_0C16,
];

/// The INTC's registers. All are 16-bit.
#[derive(Debug, Clone, Default)]
pub struct Intc {
    ipr: [u16; 18],
    icr0: u16,
    icr1: u16,
    icr2: u16,
    irqrr: u16,
    pinter: u16,
    pirr: u16,
    ibcr: u16,
    ibnr: u16,
    /// IBNR.BN, kept in step with the CPU by the machine.
    pub bank_number: u8,
}

/// The interrupt the INTC would send to the CPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    pub vector: u32,
    pub level: u32,
}

impl Intc {
    pub fn new() -> Intc {
        Intc::default()
    }

    /// The priority level of `vector` (0 when masked or not a source).
    pub fn level(&self, vector: u32) -> u32 {
        source(vector).map_or(0, |s| (self.ipr[s.ipr as usize] >> s.shift) as u32 & 15)
    }

    /// The request to send among the vectors requesting now, if any has a level above 0.
    pub fn select(&self, requesting: impl IntoIterator<Item = u32>) -> Option<Request> {
        let mut best: Option<Request> = None;
        for vector in requesting {
            let level = self.level(vector);
            if level == 0 {
                continue;
            }
            match best {
                Some(b) if b.level > level || (b.level == level && b.vector < vector) => {}
                _ => best = Some(Request { vector, level }),
            }
        }
        best
    }

    /// How the CPU saves registers for an interrupt of `level` (IBNR.BE, IBNR.BOVE, IBCR).
    pub fn banking(&self, level: u32) -> Banking {
        let overflow_exception = self.ibnr & 0x2000 != 0;
        let on = match self.ibnr >> 14 {
            1 => true,
            3 => level < 16 && self.ibcr & (1 << level) != 0,
            _ => false,
        };
        if on {
            Banking::On { overflow_exception }
        } else {
            Banking::Off
        }
    }

    /// `None` for an address with no INTC register.
    pub fn read16(&self, a: u32) -> Option<u16> {
        Some(match a {
            0xFFFE_0800 => self.icr0,
            0xFFFE_0802 => self.icr1,
            0xFFFE_0804 => self.icr2,
            0xFFFE_0806 => self.irqrr,
            0xFFFE_0808 => self.pinter,
            0xFFFE_080A => self.pirr,
            IBCR => self.ibcr,
            IBNR => self.ibnr & 0xE000 | self.bank_number as u16 & 15,
            _ => self.ipr[ipr_index(a)?],
        })
    }

    /// Returns false for an address with no INTC register.
    pub fn write16(&mut self, a: u32, v: u16) -> bool {
        match a {
            // ICR0 holds the NMI pin level (read-only) and NMIE.
            0xFFFE_0800 => self.icr0 = self.icr0 & !1 | v & 1,
            0xFFFE_0802 => self.icr1 = v,
            0xFFFE_0804 => self.icr2 = v & 0x00FF,
            // Flags: only 0 can be written, to clear them.
            0xFFFE_0806 => self.irqrr &= v,
            0xFFFE_0808 => self.pinter = v & 0x00FF,
            0xFFFE_080A => self.pirr &= v,
            IBCR => self.ibcr = v & 0xFFFE,
            IBNR => self.ibnr = v & 0xE000,
            _ => match ipr_index(a) {
                Some(i) => self.ipr[i] = v,
                None => return false,
            },
        }
        true
    }
}

impl Regs for Intc {
    const WIDTH: u8 = 2;
    fn get(&mut self, a: u32, _: u64) -> Option<u32> {
        self.read16(a).map(u32::from)
    }
    fn set(&mut self, a: u32, v: u32, _: u64) -> bool {
        self.write16(a, v as u16)
    }
}

fn ipr_index(a: u32) -> Option<usize> {
    IPR_ADDR.iter().position(|&x| x != 0 && x == a)
}

/// Whether `a` is in the INTC's register block.
pub fn contains(a: u32) -> bool {
    (BASE..0xFFFE_0C18).contains(&a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_and_fields() {
        let cmi0 = source(142).unwrap();
        assert_eq!((cmi0.name, cmi0.ipr, cmi0.shift), ("CMI0", 8, 4));
        assert_eq!(source(170).unwrap().shift, 0);
        assert_eq!(source(229).unwrap().name, "SDHI0");
        assert!(source(100).is_none());
        assert!(source(248).is_none());
    }

    #[test]
    fn selection_by_level_then_vector() {
        let mut intc = Intc::new();
        intc.write16(0xFFFE_0C04, 0x0070); // CMI0 at 7
        intc.write16(0xFFFE_0C00, 0x7700); // DMAC0, DMAC1 at 7
        assert_eq!(
            intc.select([142]),
            Some(Request {
                vector: 142,
                level: 7
            })
        );
        assert_eq!(intc.select([143]), None, "CMI1 masked at level 0");
        assert_eq!(intc.select([142, 112, 108]).unwrap().vector, 108);
        intc.write16(0xFFFE_0C04, 0x0080);
        assert_eq!(intc.select([108, 142]).unwrap().vector, 142);
    }

    #[test]
    fn banking_modes() {
        let mut intc = Intc::new();
        assert_eq!(intc.banking(7), Banking::Off);
        intc.write16(IBNR, 0x4000);
        assert_eq!(
            intc.banking(7),
            Banking::On {
                overflow_exception: false
            }
        );
        intc.write16(IBNR, 0xE000);
        intc.write16(IBCR, 1 << 7);
        assert_eq!(
            intc.banking(7),
            Banking::On {
                overflow_exception: true
            }
        );
        assert_eq!(intc.banking(6), Banking::Off);
        intc.bank_number = 3;
        assert_eq!(intc.read16(IBNR), Some(0xE003));
    }
}
