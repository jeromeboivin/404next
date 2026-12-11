//! Splitting bus accesses into a device's register width.
//!
//! A device implements [`Regs`] at its natural width; [`read`] and [`write`] turn byte, word and
//! longword accesses into accesses of that width. A narrower write reads the register first and
//! merges the new bytes in, so `get` must have no side effects on devices wider than a byte.

pub trait Regs {
    /// Register width in bytes: 1, 2 or 4.
    const WIDTH: u8;
    /// The register at `a` (aligned to `WIDTH`); `None` if there is none.
    fn get(&mut self, a: u32, now: u64) -> Option<u32>;
    /// Returns false if there is no register at `a`.
    fn set(&mut self, a: u32, v: u32, now: u64) -> bool;
}

fn mask(size: u8) -> u32 {
    if size >= 4 {
        u32::MAX
    } else {
        (1 << (8 * size)) - 1
    }
}

pub fn read<R: Regs>(r: &mut R, a: u32, size: u8, now: u64) -> Option<u32> {
    let w = R::WIDTH;
    if size >= w {
        (0..size / w).try_fold(0u32, |acc, k| {
            let v = r.get(a + (k * w) as u32, now)?;
            Some(if w == 4 { v } else { acc << (8 * w) | v })
        })
    } else {
        let base = a & !(w as u32 - 1);
        let shift = 8 * (base + w as u32 - a - size as u32);
        Some(r.get(base, now)? >> shift & mask(size))
    }
}

pub fn write<R: Regs>(r: &mut R, a: u32, size: u8, v: u32, now: u64) -> bool {
    let w = R::WIDTH;
    if size >= w {
        (0..size / w).all(|k| {
            let shift = 8 * (size - (k + 1) * w) as u32;
            r.set(a + (k * w) as u32, v >> shift & mask(w), now)
        })
    } else {
        let base = a & !(w as u32 - 1);
        let shift = 8 * (base + w as u32 - a - size as u32);
        let Some(old) = r.get(base, now) else {
            return false;
        };
        let m = mask(size) << shift;
        r.set(base, old & !m | (v << shift) & m, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Two([u16; 4]);
    impl Regs for Two {
        const WIDTH: u8 = 2;
        fn get(&mut self, a: u32, _: u64) -> Option<u32> {
            self.0.get(a as usize / 2).map(|&v| v as u32)
        }
        fn set(&mut self, a: u32, v: u32, _: u64) -> bool {
            self.0
                .get_mut(a as usize / 2)
                .map(|x| *x = v as u16)
                .is_some()
        }
    }

    #[test]
    fn widths() {
        let mut r = Two([0x1234, 0x5678, 0, 0]);
        assert_eq!(read(&mut r, 0, 4, 0), Some(0x1234_5678));
        assert_eq!(read(&mut r, 1, 1, 0), Some(0x34));
        assert_eq!(read(&mut r, 2, 1, 0), Some(0x56));
        assert!(write(&mut r, 3, 1, 0xAB, 0));
        assert_eq!(r.0[1], 0x56AB);
        assert!(write(&mut r, 4, 4, 0xCAFE_F00D, 0));
        assert_eq!(&r.0[2..], [0xCAFE, 0xF00D]);
        assert_eq!(read(&mut r, 8, 2, 0), None);
    }
}
