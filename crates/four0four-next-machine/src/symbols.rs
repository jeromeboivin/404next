//! Symbol files: names for addresses in the application.
//!
//! One symbol per line: a hexadecimal address, a name, an optional hexadecimal size in bytes and
//! an optional `# comment`. Blank lines and lines starting with `#` are ignored.
//!
//! ```text
//! 0C0F1558 start_task        # first task the kernel dispatches
//! 0C0D21AC flash_cfi_geometry 0x124
//! ```
//!
//! An address is attributed to the nearest symbol at or below it only within that symbol's size,
//! or within [`DEFAULT_REACH`] bytes when the size is not given: the symbol list is sparse, and a
//! wrong name is worse than none.

use std::collections::BTreeMap;

/// How far past a symbol without a size its name is used.
pub const DEFAULT_REACH: u32 = 0x100;

#[derive(Debug, Clone, Default)]
pub struct Symbols {
    /// Address → (name, size).
    by_addr: BTreeMap<u32, (String, u32)>,
}

impl Symbols {
    pub fn parse(text: &str) -> Result<Symbols, String> {
        let mut s = Symbols::default();
        s.add(text)?;
        Ok(s)
    }

    /// Adds the symbols of another file; a name given for an address already named replaces it.
    pub fn add(&mut self, text: &str) -> Result<(), String> {
        for (i, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let mut f = line.split_whitespace();
            let (Some(addr), Some(name), size, None) = (f.next(), f.next(), f.next(), f.next())
            else {
                return Err(format!(
                    "line {}: expected `<hex address> <name> [hex size]`",
                    i + 1
                ));
            };
            let hex = |t: &str| u32::from_str_radix(t.trim_start_matches("0x"), 16);
            let addr = hex(addr).map_err(|_| format!("line {}: bad address {addr}", i + 1))?;
            let size = match size {
                Some(t) => hex(t).map_err(|_| format!("line {}: bad size {t}", i + 1))?,
                None => DEFAULT_REACH,
            };
            self.by_addr.insert(addr, (name.to_string(), size));
        }
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.by_addr.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_addr.is_empty()
    }

    /// The address of `name`.
    pub fn get(&self, name: &str) -> Option<u32> {
        self.by_addr
            .iter()
            .find(|(_, (n, _))| n == name)
            .map(|(a, _)| *a)
    }

    /// The nearest symbol at or below `addr`, and the offset from it.
    pub fn lookup(&self, addr: u32) -> Option<(&str, u32)> {
        let (a, (name, size)) = self.by_addr.range(..=addr).next_back()?;
        (addr - a < *size).then(|| (name.as_str(), addr - a))
    }

    /// `<name>` or `<name+0x12>`, or an empty string.
    pub fn describe(&self, addr: u32) -> String {
        match self.lookup(addr) {
            Some((name, 0)) => format!("<{name}>"),
            Some((name, off)) => format!("<{name}+{off:#x}>"),
            None => String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_looks_up() {
        let s =
            Symbols::parse("# header\n0C0F1558 start_task # comment\n\n0x0C080800 reset 0x30\n")
                .unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s.describe(0x0C08_082F), "<reset+0x2f>");
        assert_eq!(s.describe(0x0C08_0830), "");
        assert_eq!(s.get("reset"), Some(0x0C08_0800));
        assert_eq!(s.lookup(0x0C0F_155C), Some(("start_task", 4)));
        assert_eq!(s.describe(0x0C08_0800), "<reset>");
        assert_eq!(s.describe(0x0C08_0000), "");
        assert_eq!(s.describe(0x0C0F_1558 + DEFAULT_REACH), "");
    }

    #[test]
    fn rejects_malformed_lines() {
        assert!(Symbols::parse("0C0F1558").is_err());
        assert!(Symbols::parse("xyz name").is_err());
        assert!(Symbols::parse("0C0F1558 name size").is_err());
        assert!(Symbols::parse("0C0F1558 name 10 more").is_err());
    }

    #[test]
    fn the_seed_file_parses() {
        let s = Symbols::parse(include_str!("../../../symbols/1.07.sym")).unwrap();
        assert_eq!(s.get("reset"), Some(0x0C08_0800));
    }
}
