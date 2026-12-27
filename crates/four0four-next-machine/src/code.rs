//! Decoded instructions from SDRAM and on-chip RAM, so a fetch skips the memory read and the decode
//! table.
//!
//! A direct-mapped table: the slot of an instruction is given by the low bits of its address (the
//! same for SDRAM's cached and uncached views, and for an offset in on-chip RAM as in SDRAM), and
//! the slot keeps the address it holds. A write to either memory empties the slots of every
//! instruction it may touch, including a 32-bit one that starts in the halfword before, so the CPU
//! always sees what memory holds: the cache changes host time only, never what runs.

use sh2a::Insn;

/// Slots in the table (a power of two): 128 KB of code without collisions.
const SLOTS: usize = 1 << 16;
/// The address an empty slot holds: odd, so no fetch matches it.
const EMPTY: u32 = 1;

/// A decoded instruction as fetched (`len` 2 or 4).
#[derive(Clone, Copy)]
pub struct Entry {
    pub insn: Insn,
    pub len: u8,
    pub kind: Kind,
}

/// What [`crate::Machine`]'s bursts must look out for when they run an instruction.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Nothing: [`Insn::plain`], and 2 bytes long, so where the next one is needn't be looked up.
    Plain,
    /// Its first word is one that a known busy-wait loop starts with.
    MayLoop,
    Other,
}

#[derive(Clone, Copy)]
struct Slot {
    addr: u32,
    entry: Entry,
}

pub struct CodeCache {
    slots: Box<[Slot; SLOTS]>,
}

impl Default for CodeCache {
    fn default() -> CodeCache {
        let empty = Slot {
            addr: EMPTY,
            entry: Entry {
                insn: Insn::Illegal,
                len: 2,
                // An empty slot's address may still be asked for, as a bad PC: `burst` leaves
                // what may be a busy loop to the slow path.
                kind: Kind::MayLoop,
            },
        };
        let slots = vec![empty; SLOTS].into_boxed_slice();
        CodeCache {
            slots: slots
                .try_into()
                .unwrap_or_else(|_| unreachable!("SLOTS long")),
        }
    }
}

/// A copy starts empty: the cache only saves host time.
impl Clone for CodeCache {
    fn clone(&self) -> CodeCache {
        CodeCache::default()
    }
}

#[inline]
fn slot(halfword: usize) -> usize {
    halfword & (SLOTS - 1)
}

impl CodeCache {
    /// The entry for the instruction at `addr` (even), if decoded.
    #[inline(always)]
    pub fn get(&self, addr: u32) -> Option<&Entry> {
        let s = &self.slots[slot(addr as usize >> 1)];
        (s.addr == addr).then_some(&s.entry)
    }

    pub fn put(&mut self, addr: u32, entry: Entry) {
        self.slots[slot(addr as usize >> 1)] = Slot { addr, entry };
    }

    /// Empties what a write of `size` bytes at offset `o` of SDRAM or on-chip RAM may change.
    #[inline]
    pub fn written(&mut self, o: usize, size: u8) {
        let first = o.saturating_sub(2) >> 1;
        let last = (o + size as usize - 1) >> 1;
        for h in first..=last {
            self.slots[slot(h)].addr = EMPTY;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_empty_what_they_touch() {
        let mut c = CodeCache::default();
        let e = Entry {
            insn: Insn::Nop,
            len: 2,
            kind: Kind::Other,
        };
        let at = |o: u32| 0x0C00_0000 + o;
        for o in [0x100, 0x102, 0x104, 0x106] {
            c.put(at(o), e);
        }
        assert!(c.get(at(0x100)).is_some());
        // The uncached view is another address: it has its own entry.
        assert!(c.get(0x2C00_0100).is_none());
        // A byte at 0x105 touches the instruction at 0x104, and a 32-bit one at 0x102.
        c.written(0x105, 1);
        assert!(c.get(at(0x100)).is_some() && c.get(at(0x106)).is_some());
        assert!(c.get(at(0x102)).is_none() && c.get(at(0x104)).is_none());
        // A write through the uncached view empties the slot too.
        c.put(0x2C00_0100, e);
        c.written(0x100, 4);
        assert!(c.get(0x2C00_0100).is_none());
        // Two addresses on one slot replace each other.
        c.put(at(0x106 + 2 * SLOTS as u32), e);
        assert!(c.get(at(0x106)).is_none());
        assert!(c.clone().get(at(0x100 + 2 * SLOTS as u32)).is_none());
    }
}
