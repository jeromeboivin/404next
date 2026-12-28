//! SH2A-FPU register operations (manual section 6.5 and its helper pseudo-code).
//!
//! Behaviour that differs from IEEE 754 defaults and is modelled here:
//! - FPSCR.DN is always 1: a denormal source is treated as zero, and the source register itself
//!   is rewritten as ±0 (the side effect of the manual's `data_type_of`).
//! - Results below the normal range are flushed to ±0 and set the inexact flag; underflow is
//!   then set if the inexact cause bit is set.
//! - Only round to nearest even (RM = 0) and round toward zero (RM = 1) exist.
//! - NaN encoding is the reverse of x86: a single is a signalling NaN when its fraction MSB is
//!   set. NaN results are always the default quiet NaN, never a propagated payload.
//! - When any of the O, U or I enable bits is set, an operation that reaches the normal
//!   rounding path always traps and leaves its destination unchanged.
//!
//! Exact results come from the host's binary64 arithmetic plus the sign of the residual
//! (TwoSum or a fused multiply-add), which decides directed rounding and ties.

use crate::cpu::{Cpu, vector};
use crate::decode::Insn;

/// FPSCR after a power-on reset.
pub const FPSCR_RESET: u32 = 0x0004_0001;

/// FPSCR bits.
pub mod fpscr {
    pub const RM: u32 = 1;
    pub const FLAGS: u32 = 0x7C;
    pub const ENABLES: u32 = 0xF80;
    pub const CAUSE: u32 = 0x3_F000;
    pub const DN: u32 = 1 << 18;
    pub const PR: u32 = 1 << 19;
    pub const SZ: u32 = 1 << 20;
    pub const QIS: u32 = 1 << 22;
    /// The bits LDS can write.
    pub const MASK: u32 = 0x003F_FFFF;
}

// Cause and flag bits set together (manual's SET_x), and enables.
const SET_V: u32 = 0x0001_0040;
const SET_Z: u32 = 0x0000_8020;
const SET_O: u32 = 0x0000_4010;
const SET_U: u32 = 0x0000_2008;
const SET_I: u32 = 0x0000_1004;
const CAUSE_I: u32 = 0x0000_1000;
const ENABLE_V: u32 = 0x800;
const ENABLE_Z: u32 = 0x400;
const ENABLE_OUI: u32 = 0x380;
const ENABLE_I: u32 = 0x080;

const QNAN_S: u32 = 0x7FBF_FFFF;
const QNAN_D: u64 = 0x7FF7_FFFF_FFFF_FFFF;

/// Operand class (manual's `data_type_of`), after denormals are flushed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    PZero,
    NZero,
    Norm,
    PInf,
    NInf,
    QNan,
    SNan,
}

impl Class {
    fn zero(self) -> bool {
        matches!(self, Class::PZero | Class::NZero)
    }
}

/// Where a single-precision result goes.
#[derive(Clone, Copy)]
enum Dest {
    Fr(usize),
    Fpul,
}

enum Binary {
    Add,
    Sub,
    Mul,
    Div,
}

/// Whether a single is an ordinary number: not zero, a denormal, an infinity or a NaN.
#[inline(always)]
fn is_ordinary(bits: u32) -> bool {
    (bits >> 23 & 0xFF).wrapping_sub(1) < 254
}

fn sign(x: f64) -> i8 {
    if x > 0.0 {
        1
    } else if x < 0.0 {
        -1
    } else {
        0
    }
}

/// The rounding error of `s = a + b` (Knuth's TwoSum).
fn two_sum_err(a: f64, b: f64, s: f64) -> f64 {
    let bb = s - a;
    (a - (s - bb)) + (b - bb)
}

/// Rounds the exact value `s + δ` to single precision, where `δ` is tiny next to the ulp of `s`
/// and only its sign `err` is known. Overflow gives ±infinity in both modes. Returns the bits
/// and whether the result is inexact.
fn round_single(s: f64, err: i8, toward_zero: bool) -> (u32, bool) {
    let negative = s.is_sign_negative();
    let a = s.abs();
    let e = if negative { -err } else { err };
    const TWO_128: f64 = f64::from_bits(0x47F0_0000_0000_0000);
    let (mag, inexact) = if a >= TWO_128 {
        (0x7F80_0000, true)
    } else {
        let f = a as f32;
        let fb = f.to_bits();
        let fv = f as f64;
        if fv == a {
            let mag = if toward_zero && e < 0 {
                fb.saturating_sub(1)
            } else {
                fb
            };
            (mag, e != 0)
        } else {
            let lo = if fv > a { fb - 1 } else { fb };
            let hi = lo + 1;
            let mag = if toward_zero {
                lo
            } else {
                let value = |b: u32| {
                    if b >= 0x7F80_0000 {
                        TWO_128
                    } else {
                        f32::from_bits(b) as f64
                    }
                };
                let mid = (value(lo) + value(hi)) / 2.0;
                if a < mid || (a == mid && (e < 0 || (e == 0 && lo & 1 == 0))) {
                    lo
                } else {
                    hi
                }
            };
            (mag, true)
        }
    };
    (mag | (negative as u32) << 31, inexact)
}

/// Rounds the exact value `d + δ` to double precision, where `d` is the host's round-to-nearest
/// result and `err` the sign of `δ`.
fn round_double(d: f64, err: i8, toward_zero: bool) -> (u64, bool) {
    let inward = (d > 0.0 && err < 0) || (d < 0.0 && err > 0);
    let bits = if toward_zero && inward && d.is_finite() {
        d.to_bits() - 1
    } else {
        d.to_bits()
    };
    (bits, err != 0)
}

impl Cpu {
    pub(crate) fn sz(&self) -> bool {
        self.fpscr & fpscr::SZ != 0
    }

    fn pr(&self) -> bool {
        self.fpscr & fpscr::PR != 0
    }

    fn rz(&self) -> bool {
        self.fpscr & fpscr::RM != 0
    }

    /// LDS to FPSCR: DN reads as 1 whatever is written.
    pub(crate) fn set_fpscr(&mut self, v: u32) {
        self.fpscr = (v & fpscr::MASK) | fpscr::DN;
    }

    fn set(&mut self, bits: u32) {
        self.fpscr |= bits;
    }

    fn trap(&mut self) {
        self.pending.get_or_insert(vector::FPU);
    }

    fn dr(&self, n: usize) -> u64 {
        (self.fr[n] as u64) << 32 | self.fr[n + 1] as u64
    }

    fn set_dr(&mut self, n: usize, v: u64) {
        self.fr[n] = (v >> 32) as u32;
        self.fr[n + 1] = v as u32;
    }

    /// Value of FRn or DRn per FPSCR.PR (`n` already even for doubles).
    fn value(&self, n: usize) -> f64 {
        if self.pr() {
            f64::from_bits(self.dr(n))
        } else {
            f32::from_bits(self.fr[n]) as f64
        }
    }

    /// Writes an exactly representable value to FRn or DRn.
    fn write_exact(&mut self, n: usize, v: f64) {
        if self.pr() {
            self.set_dr(n, v.to_bits());
        } else {
            self.fr[n] = (v as f32).to_bits();
        }
    }

    /// The manual's `data_type_of`: classifies FRn or DRn and rewrites a denormal as ±0. With
    /// FPSCR.QIS and the V enable set, a quiet NaN or an infinity counts as signalling.
    fn class(&mut self, n: usize) -> Class {
        let hi = self.fr[n];
        let negative = hi >> 31 != 0;
        let abs = hi & 0x7FFF_FFFF;
        let class = if self.pr() {
            let lo = self.fr[n + 1];
            if abs < 0x0010_0000 {
                self.fr[n] &= 0x8000_0000;
                self.fr[n + 1] = 0;
                if negative { Class::NZero } else { Class::PZero }
            } else if abs < 0x7FF0_0000 {
                Class::Norm
            } else if abs == 0x7FF0_0000 && lo == 0 {
                if negative { Class::NInf } else { Class::PInf }
            } else if abs < 0x7FF8_0000 {
                Class::QNan
            } else {
                Class::SNan
            }
        } else if abs < 0x0080_0000 {
            self.fr[n] &= 0x8000_0000;
            if negative { Class::NZero } else { Class::PZero }
        } else if abs < 0x7F80_0000 {
            Class::Norm
        } else if abs == 0x7F80_0000 {
            if negative { Class::NInf } else { Class::PInf }
        } else if abs < 0x7FC0_0000 {
            Class::QNan
        } else {
            Class::SNan
        };
        let qis = self.fpscr & fpscr::QIS != 0 && self.fpscr & ENABLE_V != 0;
        if qis && matches!(class, Class::QNan | Class::PInf | Class::NInf) {
            Class::SNan
        } else {
            class
        }
    }

    fn qnan(&mut self, n: usize) {
        if self.pr() {
            self.set_dr(n, QNAN_D);
        } else {
            self.fr[n] = QNAN_S;
        }
    }

    fn invalid(&mut self, n: usize) {
        self.set(SET_V);
        if self.fpscr & ENABLE_V != 0 {
            self.trap();
        } else {
            self.qnan(n);
        }
    }

    fn divide_by_zero(&mut self, n: usize, negative: bool) {
        self.set(SET_Z);
        if self.fpscr & ENABLE_Z != 0 {
            self.trap();
        } else {
            let inf = if negative {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            };
            self.write_exact(n, inf);
        }
    }

    /// The manual's `check_single_exception`. `None` means the FPU trap was taken.
    fn check_single(&mut self, bits: u32) -> Option<u32> {
        let mut r = bits;
        if r & 0x7FFF_FFFF == 0x7F80_0000 {
            self.set(SET_O | SET_I);
            if self.rz() {
                r -= 1;
            }
        }
        if r & 0x7FFF_FFFF < 0x0080_0000 {
            if r & 0x7FFF_FFFF != 0 {
                self.set(SET_I);
                r &= 0x8000_0000;
            }
            if self.fpscr & CAUSE_I != 0 {
                self.set(SET_U);
            }
        }
        if self.fpscr & ENABLE_OUI != 0 {
            self.trap();
            None
        } else {
            Some(r)
        }
    }

    /// The manual's `check_double_exception`.
    fn check_double(&mut self, bits: u64) -> Option<u64> {
        let mut r = bits;
        let abs = r & 0x7FFF_FFFF_FFFF_FFFF;
        if abs == 0x7FF0_0000_0000_0000 {
            self.set(SET_O | SET_I);
            if self.rz() {
                r -= 1;
            }
        }
        if r & 0x7FFF_FFFF_FFFF_FFFF < 0x0010_0000_0000_0000 {
            if r & 0x7FFF_FFFF_FFFF_FFFF != 0 {
                self.set(SET_I);
                r &= 0x8000_0000_0000_0000;
            }
            if self.fpscr & CAUSE_I != 0 {
                self.set(SET_U);
            }
        }
        if self.fpscr & ENABLE_OUI != 0 {
            self.trap();
            None
        } else {
            Some(r)
        }
    }

    /// Rounds `s + δ` (sign of δ in `err`) to the operation's precision, raises the flags and
    /// writes the destination unless the FPU traps.
    fn finish(&mut self, single: bool, dest: Dest, s: f64, err: i8) {
        if single {
            let (bits, inexact) = round_single(s, err, self.rz());
            if inexact {
                self.set(SET_I);
            }
            if let Some(r) = self.check_single(bits) {
                match dest {
                    Dest::Fr(n) => self.fr[n] = r,
                    Dest::Fpul => self.fpul = r,
                }
            }
        } else {
            let (bits, inexact) = round_double(s, err, self.rz());
            if inexact {
                self.set(SET_I);
            }
            if let Some(r) = self.check_double(bits) {
                let Dest::Fr(n) = dest else {
                    unreachable!("double results go to DRn")
                };
                self.set_dr(n, r);
            }
        }
    }

    /// FADD, FSUB, FMUL and FDIV: FRn = FRn op FRm.
    fn binary(&mut self, op: Binary, m: usize, n: usize) {
        let cm = self.class(m);
        let cn = self.class(n);
        if cm == Class::SNan || cn == Class::SNan {
            return self.invalid(n);
        }
        if cm == Class::QNan || cn == Class::QNan {
            return self.qnan(n);
        }
        let (a, b) = (self.value(n), self.value(m));
        let single = !self.pr();
        if cm == Class::Norm && cn == Class::Norm {
            let (s, err) = match op {
                Binary::Add | Binary::Sub => {
                    let b = if matches!(op, Binary::Sub) { -b } else { b };
                    let s = a + b;
                    (s, sign(two_sum_err(a, b, s)))
                }
                Binary::Mul => {
                    let p = a * b;
                    (p, sign(a.mul_add(b, -p)))
                }
                Binary::Div => {
                    let q = a / b;
                    (q, sign((-q).mul_add(b, a)) * sign(b))
                }
            };
            return self.finish(single, Dest::Fr(n), s, err);
        }
        // Zeros and infinities: the IEEE result is exact, except 0/0-style invalid operations and
        // a normal number divided by zero.
        if matches!(op, Binary::Div) && cm.zero() && cn == Class::Norm {
            return self.divide_by_zero(n, (a < 0.0) != b.is_sign_negative());
        }
        let r = match op {
            Binary::Add => a + b,
            Binary::Sub => a - b,
            Binary::Mul => a * b,
            Binary::Div => a / b,
        };
        if r.is_nan() {
            self.invalid(n)
        } else {
            self.write_exact(n, r)
        }
    }

    /// FRn, if it is an ordinary number: not zero, a denormal, an infinity or a NaN.
    #[inline(always)]
    fn ordinary(&self, n: u8) -> Option<f64> {
        let bits = self.fr[n as usize & 15];
        is_ordinary(bits).then(|| f32::from_bits(bits) as f64)
    }

    /// Whether the quick operations below may run: on singles, and with no trap on O, U or I.
    #[inline(always)]
    fn quick(&self) -> bool {
        self.fpscr & (fpscr::PR | ENABLE_OUI) == 0
    }

    /// Ends a quick operation: writes FRn and the flags.
    #[inline(always)]
    fn quick_end(&mut self, n: u8, bits: u32, inexact: bool) {
        self.fpscr &= !fpscr::CAUSE;
        if inexact {
            self.fpscr |= SET_I;
        }
        self.fr[n as usize & 15] = bits;
    }

    /// Rounds `s + err` to a single as [`Cpu::finish`] does, where `err` is tiny next to the ulp
    /// of `s`, and writes it to FRn. Returns false, with nothing changed, if that needs more than the
    /// host's own rounding: a result out of the normal range, or `s` a single or halfway
    /// between two with `err` to settle it.
    #[inline(always)]
    fn quick_round(&mut self, n: u8, s: f64, err: f64) -> bool {
        // The bits of a double that a single has no room for.
        const REST: u64 = (1 << 29) - 1;
        if err != 0.0 && matches!(s.to_bits() & REST, 0 | 0x1000_0000) {
            return false;
        }
        let f = s as f32;
        self.quick_store(n, f, f as f64 != s, (f as f64).abs() > s.abs())
    }

    /// Writes the host's rounded result `f` to FRn, one step nearer zero if it was rounded `up`
    /// (away from zero) and the mode is toward zero. Returns false, with nothing changed, if it is
    /// out of the normal range.
    #[inline(always)]
    fn quick_store(&mut self, n: u8, f: f32, inexact: bool, up: bool) -> bool {
        let bits = f.to_bits();
        let toward_zero = bits.wrapping_sub((self.rz() && up) as u32);
        if !is_ordinary(bits) || !is_ordinary(toward_zero) {
            return false;
        }
        self.quick_end(n, toward_zero, inexact);
        true
    }

    // The common operations on singles, done with the host's arithmetic where it gives exactly
    // what the general code below does, flags included. Each returns false, with nothing changed,
    // when it doesn't, for the general code to do it.

    /// FADD, and FSUB with `flip` the sign bit: FRn = FRn ± FRm.
    #[inline]
    pub(crate) fn quick_add(&mut self, m: u8, n: u8, flip: u32) -> bool {
        let (Some(a), Some(b)) = (self.ordinary(n), self.ordinary(m)) else {
            return false;
        };
        let b = if flip != 0 { -b } else { b };
        let s = a + b;
        self.quick() && self.quick_round(n, s, two_sum_err(a, b, s))
    }

    /// FMUL: FRn = FRn * FRm. The product of two singles is exact in a double.
    #[inline]
    pub(crate) fn quick_mul(&mut self, m: u8, n: u8) -> bool {
        let (Some(a), Some(b)) = (self.ordinary(n), self.ordinary(m)) else {
            return false;
        };
        self.quick() && self.quick_round(n, a * b, 0.0)
    }

    /// FMAC: FRn = FR0 * FRm + FRn.
    #[inline]
    pub(crate) fn quick_mac(&mut self, m: u8, n: u8) -> bool {
        let (Some(a), Some(b), Some(c)) = (self.ordinary(0), self.ordinary(m), self.ordinary(n))
        else {
            return false;
        };
        let p = a * b;
        let s = p + c;
        self.quick() && self.quick_round(n, s, two_sum_err(p, c, s))
    }

    /// FDIV: FRn = FRn / FRm. The rounded quotient times the divisor is exact in a double, so it
    /// tells which way it was rounded.
    #[inline]
    pub(crate) fn quick_div(&mut self, m: u8, n: u8) -> bool {
        let (Some(a), Some(b)) = (self.ordinary(n), self.ordinary(m)) else {
            return false;
        };
        let f = a as f32 / b as f32;
        let back = f as f64 * b;
        self.quick() && self.quick_store(n, f, back != a, back.abs() > a.abs())
    }

    /// FCMP/GT and FCMP/EQ: T = FRn ? FRm.
    #[inline]
    pub(crate) fn quick_compare(&mut self, m: u8, n: u8, f: impl Fn(f32, f32) -> bool) -> bool {
        let (a, b) = (self.fr[n as usize & 15], self.fr[m as usize & 15]);
        // Zeros too: thresholds often are.
        let fit = |x: u32| is_ordinary(x) || x << 1 == 0;
        if self.pr() || !fit(a) || !fit(b) {
            return false;
        }
        self.fpscr &= !fpscr::CAUSE;
        self.set_t(f(f32::from_bits(a), f32::from_bits(b)));
        true
    }

    /// The register an operand names: with FPSCR.PR, the first of its pair.
    #[inline(always)]
    pub(crate) fn fpu_reg(&self, r: u8) -> usize {
        (r & if self.pr() { 14 } else { 15 }) as usize
    }

    /// Executes an FPU register instruction. Returns false for an undefined operation (wrong
    /// FPSCR.PR for the instruction).
    pub(crate) fn exec_fpu(&mut self, insn: Insn) -> bool {
        if insn == Insn::Fschg {
            if self.pr() {
                return false;
            }
            self.fpscr ^= fpscr::SZ;
            return true;
        }
        self.fpscr &= !fpscr::CAUSE;
        self.fpu_arith(insn)
    }

    fn fpu_arith(&mut self, insn: Insn) -> bool {
        use Insn::*;
        let pr = self.pr();
        let reg = |r: u8| if pr { (r & !1) as usize } else { r as usize };
        match insn {
            Fadd { m, n } => self.binary(Binary::Add, reg(m), reg(n)),
            Fsub { m, n } => self.binary(Binary::Sub, reg(m), reg(n)),
            Fmul { m, n } => self.binary(Binary::Mul, reg(m), reg(n)),
            Fdiv { m, n } => self.binary(Binary::Div, reg(m), reg(n)),
            FcmpEq { m, n } | FcmpGt { m, n } => {
                let (m, n) = (reg(m), reg(n));
                let cm = self.class(m);
                let cn = self.class(n);
                let gt = matches!(insn, FcmpGt { .. });
                let unordered = cm == Class::QNan || cn == Class::QNan;
                if cm == Class::SNan || cn == Class::SNan || (gt && unordered) {
                    self.set(SET_V);
                    self.set_t(false);
                    if self.fpscr & ENABLE_V != 0 {
                        self.trap();
                    }
                } else {
                    let (a, b) = (self.value(n), self.value(m));
                    self.set_t(if gt { a > b } else { !unordered && a == b });
                }
            }
            Fsqrt { n } => {
                let n = reg(n);
                match self.class(n) {
                    Class::Norm if self.fr[n] >> 31 == 0 => {
                        let a = self.value(n);
                        let s = a.sqrt();
                        let err = sign((-s).mul_add(s, a));
                        let (bits, inexact) = if pr {
                            round_double(s, err, self.rz())
                        } else {
                            let (b, i) = round_single(s, err, self.rz());
                            (b as u64, i)
                        };
                        if inexact {
                            self.set(SET_I);
                        }
                        if self.fpscr & ENABLE_I != 0 {
                            self.trap();
                        } else if pr {
                            self.set_dr(n, bits);
                        } else {
                            self.fr[n] = bits as u32;
                        }
                    }
                    Class::Norm | Class::NInf | Class::SNan => self.invalid(n),
                    Class::QNan => self.qnan(n),
                    Class::PZero | Class::NZero | Class::PInf => {}
                }
            }
            Fmac { m, n } => {
                if pr {
                    return false;
                }
                let (m, n) = (m as usize, n as usize);
                let c0 = self.class(0);
                let cm = self.class(m);
                let cn = self.class(n);
                if [c0, cm, cn].contains(&Class::SNan) {
                    self.invalid(n);
                } else if c0 == Class::QNan || cm == Class::QNan {
                    self.qnan(n);
                } else {
                    let (f0, fm, c) = (self.value(0), self.value(m), self.value(n));
                    let p = f0 * fm; // exact: both are singles
                    if c0 == Class::Norm && cm == Class::Norm && (cn == Class::Norm || cn.zero()) {
                        let c = if cn.zero() { 0.0 } else { c };
                        let s = p + c;
                        self.finish(true, Dest::Fr(n), s, sign(two_sum_err(p, c, s)));
                    } else if p.is_nan() {
                        self.invalid(n);
                    } else if cn == Class::QNan {
                        self.qnan(n);
                    } else {
                        let r = p + c;
                        if r.is_nan() {
                            self.invalid(n)
                        } else {
                            self.write_exact(n, r)
                        }
                    }
                }
            }
            Float { n } => {
                let v = self.fpul as i32 as f64;
                if pr {
                    self.set_dr(reg(n), v.to_bits());
                } else {
                    let (bits, inexact) = round_single(v, 0, self.rz());
                    if inexact {
                        self.set(SET_I);
                        if self.fpscr & ENABLE_I != 0 {
                            self.trap();
                            return true;
                        }
                    }
                    self.fr[n as usize] = bits;
                }
            }
            Ftrc { m } => {
                let m = reg(m);
                // Manual's ftrc_*_type_of: NaNs and out-of-range values are invalid.
                let (negative, nan, too_big, v) = if pr {
                    let d = self.dr(m);
                    let abs = d & 0x7FFF_FFFF_FFFF_FFFF;
                    let negative = d >> 63 != 0;
                    let too_big = if negative {
                        abs >= 0x41E0_0000_0020_0000
                    } else {
                        abs >= 0x41E0_0000_0000_0000
                    };
                    (
                        negative,
                        abs > 0x7FF0_0000_0000_0000,
                        too_big,
                        f64::from_bits(d),
                    )
                } else {
                    let f = self.fr[m];
                    let abs = f & 0x7FFF_FFFF;
                    let negative = f >> 31 != 0;
                    let too_big = if negative {
                        abs > 0x4F00_0000
                    } else {
                        abs > 0x4EFF_FFFF
                    };
                    (
                        negative,
                        abs > 0x7F80_0000,
                        too_big,
                        f32::from_bits(f) as f64,
                    )
                };
                if nan || too_big {
                    self.set(SET_V);
                    if self.fpscr & ENABLE_V != 0 {
                        self.trap();
                    } else {
                        self.fpul = if negative || nan {
                            0x8000_0000
                        } else {
                            0x7FFF_FFFF
                        };
                    }
                } else {
                    self.fpul = v.trunc() as i32 as u32;
                }
            }
            Fcnvds { m } => {
                if !pr {
                    return false;
                }
                let m = reg(m);
                match self.class(m) {
                    Class::Norm | Class::PZero | Class::NZero => {
                        let v = self.value(m);
                        self.finish(true, Dest::Fpul, v, 0);
                    }
                    Class::PInf => self.fpul = 0x7F80_0000,
                    Class::NInf => self.fpul = 0xFF80_0000,
                    Class::QNan => self.fpul = QNAN_S,
                    Class::SNan => {
                        self.set(SET_V);
                        if self.fpscr & ENABLE_V != 0 {
                            self.trap();
                        } else {
                            self.fpul = QNAN_S;
                        }
                    }
                }
            }
            Fcnvsd { n } => {
                if !pr {
                    return false;
                }
                let n = reg(n);
                let f = self.fpul;
                let abs = f & 0x7FFF_FFFF;
                if abs < 0x0080_0000 {
                    self.set_dr(n, ((f & 0x8000_0000) as u64) << 32);
                } else if abs <= 0x7F80_0000 {
                    self.set_dr(n, (f32::from_bits(f) as f64).to_bits());
                } else if abs < 0x7FC0_0000 {
                    self.qnan(n);
                } else {
                    self.invalid(n);
                }
            }
            _ => unreachable!("not an FPU instruction: {insn:?}"),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_single_ties_by_residual() {
        // 1 + 2^-24 is halfway between 1 and the next single.
        let mid = 1.0 + f64::powi(2.0, -24);
        assert_eq!(round_single(mid, 0, false), (0x3F80_0000, true));
        assert_eq!(round_single(mid, 1, false), (0x3F80_0001, true));
        assert_eq!(round_single(mid, -1, false), (0x3F80_0000, true));
        assert_eq!(round_single(mid, 1, true), (0x3F80_0000, true));
        assert_eq!(round_single(-mid, -1, false), (0xBF80_0001, true));
        // Exact value with a negative residual truncates to the previous single.
        assert_eq!(round_single(1.0, -1, true), (0x3F7F_FFFF, true));
        assert_eq!(round_single(1.0, 0, true), (0x3F80_0000, false));
    }

    /// The quick operations leave the registers and the flags as the general code does, and take
    /// ordinary numbers in both rounding modes.
    #[test]
    fn quick_operations_are_the_general_ones() {
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        let mut random = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 16) as u32
        };
        const ODD: [u32; 12] = [
            0,
            0x8000_0000,
            1,
            0x007F_FFFF,
            0x0080_0000,
            0x0080_0001,
            0x7F7F_FFFF,
            0x7F80_0000,
            0xFF80_0000,
            0x7F80_0001,
            0x7FC0_0000,
            0x3F80_0000,
        ];
        let mut quick = [0; 7];
        const TIMES: usize = 1_000_000;
        for i in 0..TIMES {
            let mut number = |near: u32| match random() % 16 {
                0 => ODD[random() as usize % ODD.len()],
                1 => random(),
                // Few bits set: exact results, and ties.
                2..=5 => {
                    random() & 0x8000_0000 | (near + random() % 30) << 23 | (random() & 7) << 20
                }
                6 | 7 => random() & 0x8000_0000 | (near + random() % 30) << 23 | (random() & 3),
                // Exponents far enough apart for a sum that a double can't hold.
                8 | 9 => random() & 0x807F_FFFF | (near + random() % 90) << 23,
                _ => random() & 0x807F_FFFF | (near + random() % 8) << 23,
            };
            // Now and then near the ends of the range, for results out of it.
            let near = [110, 110, 110, 1, 160, 64][i % 6];
            let mut a = Cpu::default();
            (a.fr[0], a.fr[1], a.fr[2]) = (number(near), number(near), number(near));
            let enables = if i % 64 == 0 {
                1 << (7 + i / 64 % 5)
            } else {
                0
            };
            let pr = if i % 97 == 0 { fpscr::PR } else { 0 };
            a.set_fpscr((i / 2 % 2) as u32 | enables | pr | fpscr::CAUSE);
            let mut b = a.clone();
            let op = i % 7;
            let (m, n) = (1, 2);
            let done = match op {
                0 => a.quick_add(m, n, 0),
                1 => a.quick_add(m, n, 1 << 31),
                2 => a.quick_mul(m, n),
                3 => a.quick_mac(m, n),
                4 => a.quick_div(m, n),
                5 => a.quick_compare(m, n, |a, b| a > b),
                _ => a.quick_compare(m, n, |a, b| a == b),
            };
            let before = (b.fr, b.fpscr);
            if done {
                quick[op] += 1;
                b.exec_fpu(match op {
                    0 => Insn::Fadd { m, n },
                    1 => Insn::Fsub { m, n },
                    2 => Insn::Fmul { m, n },
                    3 => Insn::Fmac { m, n },
                    4 => Insn::Fdiv { m, n },
                    5 => Insn::FcmpGt { m, n },
                    _ => Insn::FcmpEq { m, n },
                });
            }
            assert_eq!(
                (a.fr, a.fpscr, a.sr, a.pending),
                (b.fr, b.fpscr, b.sr, b.pending),
                "{op} {before:x?}"
            );
        }
        assert!(quick.iter().all(|&q| q > TIMES / 7 / 3), "{quick:?}");
    }

    #[test]
    fn rounds_single_overflow() {
        assert_eq!(round_single(f32::MAX as f64 * 2.0, 0, true).0, 0x7F80_0000);
        assert_eq!(round_single(f32::MAX as f64, 1, true).0, 0x7F7F_FFFF);
        assert_eq!(round_single(f32::MAX as f64, 1, false).0, 0x7F7F_FFFF);
    }

    #[test]
    fn rounds_double_toward_zero() {
        assert_eq!(round_double(1.0, -1, true), (0x3FEF_FFFF_FFFF_FFFF, true));
        assert_eq!(round_double(1.0, 1, true), (0x3FF0_0000_0000_0000, true));
        assert_eq!(round_double(-1.0, 1, true), (0xBFEF_FFFF_FFFF_FFFF, true));
    }
}
