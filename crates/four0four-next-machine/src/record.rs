//! What a run leaves behind it: a hash of everything it executed, and its last steps.
//!
//! The CPU's data accesses go straight into both as they happen, so recording costs little: about a
//! fifth of the host time, which a window that must keep real time saves by turning it off
//! ([`crate::Machine::set_recording`]).

use crate::bus::Access;
use crate::machine::{HISTORY, Record};

const HASH_SEED: u64 = 0xCBF2_9CE4_8422_2325;

/// Folds one word into the hash (a multiply-rotate mix: fast, and stable across platforms and
/// Rust versions, unlike `std`'s hashers).
#[inline(always)]
fn mix(h: u64, v: u32) -> u64 {
    (h ^ v as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .rotate_left(23)
}

#[derive(Clone)]
pub(crate) struct Recorder {
    /// Whether anything is recorded but `seq`.
    pub on: bool,
    /// A hash of every executed instruction's address and every data access, in order.
    pub hash: u64,
    /// The current step (see [`Record::seq`]).
    pub seq: u64,
    pub steps: Ring<Record, HISTORY>,
    /// Data accesses of recent steps, tagged with their `seq`.
    pub accesses: Ring<(u64, Access), { HISTORY * 8 }>,
}

impl Default for Recorder {
    fn default() -> Recorder {
        Recorder {
            on: true,
            hash: HASH_SEED,
            seq: 0,
            steps: Ring::new(),
            accesses: Ring::new(),
        }
    }
}

impl Recorder {
    #[inline(always)]
    pub fn mix(&mut self, v: u32) {
        if self.on {
            self.hash = mix(self.hash, v);
        }
    }

    /// The step about to run is the instruction at `pc`, after `n` others.
    #[inline(always)]
    pub fn instruction(&mut self, n: u64, pc: u32) {
        if !self.on {
            return;
        }
        self.mix(pc);
        self.steps.push(Record {
            seq: self.seq,
            n,
            pc,
            interrupt: None,
        });
    }

    /// A data access of the current step.
    #[inline(always)]
    pub fn access(&mut self, a: Access) {
        if !self.on {
            return;
        }
        self.hash = mix(mix(self.hash, a.addr), a.value ^ (a.write as u32) << 31);
        self.accesses.push((self.seq, a));
    }

    /// The step just made was accepting interrupt `taken` at `pc`, after `n` instructions, with
    /// the hash at `before`. The hash takes the vector first, which only the end of the step
    /// gives, so the step's accesses are hashed again.
    pub fn interrupt(&mut self, before: u64, n: u64, pc: u32, taken: u32) {
        if !self.on {
            return;
        }
        let seq = self.seq;
        let mut hash = mix(mix(before, 0x8000_0000 | taken), pc);
        for (_, a) in self.accesses.iter().filter(|(s, _)| *s == seq) {
            hash = mix(mix(hash, a.addr), a.value ^ (a.write as u32) << 31);
        }
        self.hash = hash;
        self.steps.push(Record {
            seq,
            n,
            pc,
            interrupt: Some(taken),
        });
    }
}

/// A ring of `N` items (a power of two) that overwrites its oldest.
#[derive(Clone)]
pub(crate) struct Ring<T, const N: usize> {
    items: Box<[T; N]>,
    /// Items ever pushed.
    next: usize,
}

impl<T: Copy + Default, const N: usize> Ring<T, N> {
    const MASK: usize = {
        assert!(N.is_power_of_two());
        N - 1
    };

    pub fn new() -> Ring<T, N> {
        Ring {
            items: Box::new([T::default(); N]),
            next: 0,
        }
    }

    #[inline(always)]
    pub fn push(&mut self, v: T) {
        self.items[self.next & Self::MASK] = v;
        self.next += 1;
    }

    /// Oldest first.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        let len = self.next.min(N);
        (self.next - len..self.next).map(move |i| &self.items[i & Self::MASK])
    }
}
