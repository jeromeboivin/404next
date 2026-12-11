//! Names of the SH7263's on-chip registers, for logs and reports, from `data/sh7263-registers.tsv`.

use std::sync::OnceLock;

/// One on-chip register.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Register {
    pub addr: u32,
    /// The manual's module name: `INTC`, `CMT`, `Power-down`…
    pub module: &'static str,
    /// The manual's abbreviation: `IPR05`, `CMCSR0`…
    pub name: &'static str,
    /// Width in bytes.
    pub bytes: u32,
    /// Value after a power-on reset, when the manual gives one.
    pub init: Option<u32>,
}

impl Register {
    /// Whether `addr` falls inside this register.
    pub fn contains(&self, addr: u32) -> bool {
        addr.wrapping_sub(self.addr) < self.bytes
    }
}

impl std::fmt::Display for Register {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.module, self.name)
    }
}

/// The register list, sorted by address.
pub struct Registers {
    list: Vec<Register>,
}

impl Registers {
    pub fn sh7263() -> &'static Registers {
        static TABLE: OnceLock<Registers> = OnceLock::new();
        TABLE.get_or_init(|| Registers::parse(include_str!("../data/sh7263-registers.tsv")))
    }

    fn parse(text: &'static str) -> Registers {
        let mut list: Vec<Register> = text
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .map(|l| {
                let f: Vec<&'static str> = l.split('\t').collect();
                let bits: u32 = f[3].parse().expect("register width");
                Register {
                    addr: u32::from_str_radix(f[0], 16).expect("register address"),
                    module: f[1],
                    name: f[2],
                    bytes: bits.div_ceil(8),
                    init: u32::from_str_radix(f[5], 16).ok(),
                }
            })
            .collect();
        list.sort_by_key(|r| r.addr);
        Registers { list }
    }

    /// The register that contains `addr`.
    pub fn find(&self, addr: u32) -> Option<&Register> {
        let i = self.list.partition_point(|r| r.addr <= addr);
        let r = self.list[..i].last()?;
        r.contains(addr).then_some(r)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Register> {
        self.list.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_registers_by_any_byte() {
        let t = Registers::sh7263();
        let r = t.find(0xFFFE_0C14).unwrap();
        assert_eq!((r.module, r.name, r.bytes), ("INTC", "IPR16", 2));
        assert_eq!(t.find(0xFFFE_0C15).unwrap().name, "IPR16");
        assert_eq!(t.find(0xFFFC_0013).unwrap().name, "CS3BCR");
        assert_eq!(t.find(0xFFFE_0408).unwrap().init, Some(0x7E));
        assert_eq!(t.find(0xFFFF_3000).unwrap().name, "SD_CMD");
        assert!(t.find(0xFFFF_FFF0).is_none());
    }

    #[test]
    fn registers_do_not_overlap() {
        let list: Vec<_> = Registers::sh7263().iter().collect();
        for w in list.windows(2) {
            assert!(
                w[0].addr + w[0].bytes <= w[1].addr,
                "{} overlaps {}",
                w[0],
                w[1]
            );
        }
    }
}
