//! CPU state, instruction execution and exception processing.
//!
//! Semantics follow the SH-2A/SH2A-FPU software manual (REJ09B0051 Rev. 3.00), sections 3
//! (exceptions), 6 (instruction descriptions) and 7 (register banks). Where the manual's
//! pseudo-code and its prose disagree, the comments say which one is followed.

use crate::decode::{BitOp, Cmp as Cond, Ctrl, Decoder, Insn, Size, Sys, decode32};

/// The memory and I/O the CPU sees. Accesses are big-endian and already aligned: the CPU raises
/// address errors itself and never calls the bus with a misaligned word or longword address.
pub trait Bus {
    fn read8(&mut self, addr: u32) -> u8;
    fn read16(&mut self, addr: u32) -> u16;
    fn read32(&mut self, addr: u32) -> u32;
    fn write8(&mut self, addr: u32, value: u8);
    fn write16(&mut self, addr: u32, value: u16);
    fn write32(&mut self, addr: u32, value: u32);

    /// An instruction fetch. `None` means the address may not hold code (on-chip peripheral
    /// space), which raises a CPU address error.
    fn fetch16(&mut self, addr: u32) -> Option<u16> {
        Some(self.read16(addr))
    }

    /// The instruction at `addr` (even), decoded, with its length in bytes: a 32-bit
    /// instruction's second word is fetched too. `None` is an address error. A bus may answer
    /// from a cache of decoded instructions, as long as it gives what this default gives.
    fn fetch_insn(&mut self, addr: u32) -> Option<(Insn, u32)> {
        let first = self.fetch16(addr)?;
        match Decoder::get().first(first) {
            Insn::Ext32 => {
                let second = self.fetch16(addr.wrapping_add(2))?;
                Some((decode32(first, second), 4))
            }
            insn => Some((insn, 2)),
        }
    }

    /// The instruction at `addr` (even) as a delay slot sees it: the first word only, so a
    /// 32-bit instruction is [`Insn::Ext32`]. `None` is an address error. Like
    /// [`Bus::fetch_insn`], it may come from a cache.
    fn fetch_slot(&mut self, addr: u32) -> Option<Insn> {
        let word = self.fetch16(addr)?;
        Some(Decoder::get().first(word))
    }

    /// An instruction may have changed what decides which interrupts the CPU takes: its mask, its
    /// register bank number, or that it sleeps.
    fn cpu_changed(&mut self) {}
}

/// SR bits.
pub mod sr {
    pub const T: u32 = 1 << 0;
    pub const S: u32 = 1 << 1;
    pub const IMASK: u32 = 0xF << 4;
    pub const Q: u32 = 1 << 8;
    pub const M: u32 = 1 << 9;
    pub const CS: u32 = 1 << 13;
    pub const BO: u32 = 1 << 14;
    /// The bits that exist.
    pub const MASK: u32 = 0x0000_63F3;
}

/// Exception vector numbers (manual table 3.3).
pub mod vector {
    pub const POWER_ON_RESET: u32 = 0;
    pub const ILLEGAL: u32 = 4;
    pub const SLOT_ILLEGAL: u32 = 6;
    pub const ADDRESS_ERROR: u32 = 9;
    pub const NMI: u32 = 11;
    pub const FPU: u32 = 13;
    pub const BANK_OVERFLOW: u32 = 15;
    pub const BANK_UNDERFLOW: u32 = 16;
    pub const DIVIDE_BY_ZERO: u32 = 17;
    pub const DIVIDE_OVERFLOW: u32 = 18;
}

/// Register banks in the SH7263 (hardware manual section 6: "This LSI has 15 banks").
pub const BANKS: usize = 15;

/// One register bank.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Bank {
    pub r: [u32; 15],
    pub gbr: u32,
    pub mach: u32,
    pub macl: u32,
    pub pr: u32,
    /// Vector table address offset of the interrupt that filled the bank.
    pub vto: u32,
}

/// How an accepted interrupt saves registers, as decided by the interrupt controller (IBCR and
/// IBNR.BOVE).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Banking {
    /// No bank save (bank use disabled for this level, NMI, UBC).
    Off,
    /// Save to the next bank; when all are full, raise a bank overflow exception if
    /// `overflow_exception`, else save to the stack.
    On { overflow_exception: bool },
}

/// What one [`Cpu::step`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// An instruction (or a delayed branch and its slot) ran.
    Executed,
    /// The CPU is in sleep mode; nothing ran.
    Sleeping,
    /// Exception processing started; `pc` is the address saved on the stack.
    Exception { vector: u32, pc: u32 },
}

/// The SH-2A CPU.
#[derive(Debug, Clone)]
pub struct Cpu {
    pub r: [u32; 16],
    pub sr: u32,
    pub gbr: u32,
    pub vbr: u32,
    pub tbr: u32,
    pub mach: u32,
    pub macl: u32,
    pub pr: u32,
    pub pc: u32,
    pub fpscr: u32,
    pub fpul: u32,
    pub fr: [u32; 16],
    pub banks: [Bank; BANKS],
    /// IBNR.BN: the next bank to fill.
    pub bn: usize,
    pub sleeping: bool,
    /// Instructions executed (a delayed branch and its slot count as two).
    pub instructions: u64,
    /// An exception raised during the current instruction and taken after it (address error,
    /// FPU exception).
    pub(crate) pending: Option<u32>,
}

/// Control flow after an instruction.
enum Flow {
    Next,
    Jump(u32),
    Delayed(u32),
    Exception { vector: u32, pc: u32 },
    Sleep,
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu {
    /// A CPU in its power-on reset state, before the vectors are read.
    pub fn new() -> Self {
        Cpu {
            r: [0; 16],
            sr: sr::IMASK,
            gbr: 0,
            vbr: 0,
            tbr: 0,
            mach: 0,
            macl: 0,
            pr: 0,
            pc: 0,
            fpscr: crate::fpu::FPSCR_RESET,
            fpul: 0,
            fr: [0; 16],
            banks: [Bank::default(); BANKS],
            bn: 0,
            sleeping: false,
            instructions: 0,
            pending: None,
        }
    }

    /// Power-on reset: PC and SP from vectors 0 and 1, VBR = 0, IMASK = 15, BO = CS = 0, BN = 0,
    /// FPSCR = H'00040001.
    pub fn reset<B: Bus>(&mut self, bus: &mut B) {
        *self = Cpu::new();
        self.pc = bus.read32(0);
        self.r[15] = bus.read32(4);
    }

    pub fn t(&self) -> bool {
        self.sr & sr::T != 0
    }

    pub fn set_t(&mut self, t: bool) {
        self.sr = (self.sr & !sr::T) | t as u32;
    }

    fn flag(&self, bit: u32) -> bool {
        self.sr & bit != 0
    }

    fn set_flag(&mut self, bit: u32, on: bool) {
        if on {
            self.sr |= bit;
        } else {
            self.sr &= !bit;
        }
    }

    /// SR.IMASK.
    pub fn imask(&self) -> u32 {
        (self.sr >> 4) & 15
    }

    /// An interrupt of `level` (1–15, or 16 for NMI) would be accepted now.
    pub fn accepts(&self, level: u32) -> bool {
        level >= 16 || level > self.imask()
    }

    /// Executes one instruction, or a delayed branch together with its slot, then takes any
    /// exception it raised.
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> Step {
        if self.sleeping {
            return Step::Sleeping;
        }
        let addr = self.pc;
        let Some((insn, len)) = self.fetch(bus, addr) else {
            return self.raise(bus, vector::ADDRESS_ERROR, addr);
        };
        self.step_decoded(bus, insn, len)
    }

    /// [`Cpu::step`] with the instruction at the PC already fetched and decoded, as
    /// [`Bus::fetch_insn`] gives it (`len` 2 or 4). The CPU must be awake and the PC even.
    #[inline(always)]
    pub fn step_decoded<B: Bus>(&mut self, bus: &mut B, insn: Insn, len: u32) -> Step {
        let (mut pc, mut n) = (self.pc, self.instructions);
        let step = self.step_at(bus, insn, len, &mut pc, &mut n);
        (self.pc, self.instructions) = (pc, n);
        step
    }

    /// [`Cpu::step_decoded`] with the PC and the instruction count held by the caller, who runs
    /// many steps and so need not store them for each: `self.pc` and `self.instructions` aren't
    /// read, and what they hold afterwards means nothing.
    #[inline(always)]
    pub fn step_at<B: Bus>(
        &mut self,
        bus: &mut B,
        insn: Insn,
        len: u32,
        pc: &mut u32,
        n: &mut u64,
    ) -> Step {
        let addr = *pc;
        *n += 1;
        match self.exec(bus, insn, addr) {
            Flow::Next => *pc = addr.wrapping_add(len),
            Flow::Jump(target) => *pc = target,
            Flow::Delayed(target) => {
                let slot = addr.wrapping_add(2);
                let Some(slot_insn) = bus.fetch_slot(slot) else {
                    return self.raise_at(bus, vector::ADDRESS_ERROR, target, pc);
                };
                if slot_insn.slot_illegal() {
                    return self.raise_at(bus, vector::SLOT_ILLEGAL, target, pc);
                }
                *pc = target;
                *n += 1;
                match self.exec(bus, slot_insn, slot) {
                    Flow::Next => {}
                    Flow::Sleep => {
                        self.sleeping = true;
                        bus.cpu_changed();
                    }
                    Flow::Exception { vector, .. } => {
                        // Only undefined FPU operations get here (their encodings are defined).
                        let vector = if vector == vector::ILLEGAL {
                            vector::SLOT_ILLEGAL
                        } else {
                            vector
                        };
                        return self.raise_at(bus, vector, target, pc);
                    }
                    Flow::Jump(_) | Flow::Delayed(_) => {
                        unreachable!("PC-modifying slot instruction")
                    }
                }
            }
            Flow::Exception { vector, pc: at } => return self.raise_at(bus, vector, at, pc),
            Flow::Sleep => {
                *pc = addr.wrapping_add(2);
                self.sleeping = true;
                bus.cpu_changed();
            }
        }
        if let Some(vector) = self.pending {
            let at = *pc;
            return self.raise_at(bus, vector, at, pc);
        }
        Step::Executed
    }

    /// [`Cpu::raise`] for [`Cpu::step_at`]: the exception's `at` goes on the stack, and the PC it
    /// leads to into `pc`.
    #[cold]
    #[inline(never)]
    fn raise_at<B: Bus>(&mut self, bus: &mut B, vector: u32, at: u32, pc: &mut u32) -> Step {
        let step = self.raise(bus, vector, at);
        *pc = self.pc;
        step
    }

    /// Fetches and decodes the instruction at `addr`. `None` is an address error.
    fn fetch<B: Bus>(&mut self, bus: &mut B, addr: u32) -> Option<(Insn, u32)> {
        if addr & 1 != 0 {
            return None;
        }
        bus.fetch_insn(addr)
    }

    /// Exception processing: saves SR and `pc` on the stack and jumps through the vector.
    fn raise<B: Bus>(&mut self, bus: &mut B, vector: u32, pc: u32) -> Step {
        self.pending = None;
        self.push(bus, self.sr);
        self.push(bus, pc);
        self.pc = bus.read32(self.vbr.wrapping_add(vector * 4));
        Step::Exception { vector, pc }
    }

    /// Stack push during exception processing. A misaligned R15 cannot raise a second address
    /// error here; the low bits are ignored.
    fn push<B: Bus>(&mut self, bus: &mut B, value: u32) {
        self.r[15] = self.r[15].wrapping_sub(4);
        bus.write32(self.r[15] & !3, value);
    }

    fn pop<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let value = bus.read32(self.r[15] & !3);
        self.r[15] = self.r[15].wrapping_add(4);
        value
    }

    /// Accepts an interrupt (the caller has checked [`Cpu::accepts`]). `level` is 1–15, or 16
    /// for NMI. Returns the vector actually taken (the bank overflow vector replaces the
    /// interrupt's when that exception is enabled).
    pub fn interrupt<B: Bus>(
        &mut self,
        bus: &mut B,
        vector: u32,
        level: u32,
        banking: Banking,
    ) -> u32 {
        self.sleeping = false;
        let pc = self.pc;
        self.push(bus, self.sr);
        self.push(bus, pc);
        let mut taken = vector;
        if let Banking::On { overflow_exception } = banking {
            if self.bn < BANKS {
                let mut bank = Bank {
                    r: [0; 15],
                    gbr: self.gbr,
                    mach: self.mach,
                    macl: self.macl,
                    pr: self.pr,
                    vto: vector * 4,
                };
                bank.r.copy_from_slice(&self.r[..15]);
                self.banks[self.bn] = bank;
                self.bn += 1;
            } else if overflow_exception {
                taken = vector::BANK_OVERFLOW;
            } else {
                for value in [self.macl, self.mach, self.gbr, self.pr] {
                    self.push(bus, value);
                }
                for i in (0..15).rev() {
                    self.push(bus, self.r[i]);
                }
                self.sr |= sr::BO;
            }
        }
        let imask = level.min(15);
        self.sr = (self.sr & !sr::IMASK) | (imask << 4);
        self.pc = bus.read32(self.vbr.wrapping_add(taken * 4));
        taken
    }

    // Data accesses. Misaligned accesses are not performed (reads give 0) and raise an address
    // error after the instruction.

    fn misaligned(&mut self) {
        self.pending.get_or_insert(vector::ADDRESS_ERROR);
    }

    fn read<B: Bus>(&mut self, bus: &mut B, size: Size, addr: u32) -> u32 {
        match size {
            Size::B => bus.read8(addr) as u32,
            Size::W if addr & 1 != 0 => {
                self.misaligned();
                0
            }
            Size::W => bus.read16(addr) as u32,
            Size::L if addr & 3 != 0 => {
                self.misaligned();
                0
            }
            Size::L => bus.read32(addr),
        }
    }

    /// A sign-extended read.
    fn load<B: Bus>(&mut self, bus: &mut B, size: Size, addr: u32) -> u32 {
        let v = self.read(bus, size, addr);
        match size {
            Size::B => v as u8 as i8 as u32,
            Size::W => v as u16 as i16 as u32,
            Size::L => v,
        }
    }

    fn store<B: Bus>(&mut self, bus: &mut B, size: Size, addr: u32, value: u32) {
        match size {
            Size::B => bus.write8(addr, value as u8),
            Size::W if addr & 1 != 0 => self.misaligned(),
            Size::W => bus.write16(addr, value as u16),
            Size::L if addr & 3 != 0 => self.misaligned(),
            Size::L => bus.write32(addr, value),
        }
    }

    fn read32<B: Bus>(&mut self, bus: &mut B, addr: u32) -> u32 {
        self.read(bus, Size::L, addr)
    }

    fn write32<B: Bus>(&mut self, bus: &mut B, addr: u32, value: u32) {
        self.store(bus, Size::L, addr, value)
    }

    /// FMOV transfer of FRn (SZ = 0) or DRn (SZ = 1; 8-byte aligned).
    fn fmov_load<B: Bus>(&mut self, bus: &mut B, addr: u32, n: u8) {
        if self.sz() {
            if addr & 7 != 0 {
                self.misaligned();
                return;
            }
            let n = (n & !1) as usize;
            self.fr[n] = bus.read32(addr);
            self.fr[n + 1] = bus.read32(addr.wrapping_add(4));
        } else {
            self.fr[n as usize] = self.read32(bus, addr);
        }
    }

    fn fmov_store<B: Bus>(&mut self, bus: &mut B, addr: u32, m: u8) {
        if self.sz() {
            if addr & 7 != 0 {
                self.misaligned();
                return;
            }
            let m = (m & !1) as usize;
            bus.write32(addr, self.fr[m]);
            bus.write32(addr.wrapping_add(4), self.fr[m + 1]);
        } else {
            let v = self.fr[m as usize];
            self.write32(bus, addr, v);
        }
    }

    fn fmov_size(&self) -> u32 {
        if self.sz() { 8 } else { 4 }
    }

    fn sys(&self, reg: Sys) -> u32 {
        match reg {
            Sys::Mach => self.mach,
            Sys::Macl => self.macl,
            Sys::Pr => self.pr,
            Sys::Fpul => self.fpul,
            Sys::Fpscr => self.fpscr,
        }
    }

    fn set_sys(&mut self, reg: Sys, v: u32) {
        match reg {
            Sys::Mach => self.mach = v,
            Sys::Macl => self.macl = v,
            Sys::Pr => self.pr = v,
            Sys::Fpul => self.fpul = v,
            Sys::Fpscr => self.set_fpscr(v),
        }
    }

    fn ctrl(&self, reg: Ctrl) -> u32 {
        match reg {
            Ctrl::Sr => self.sr,
            Ctrl::Gbr => self.gbr,
            Ctrl::Vbr => self.vbr,
            Ctrl::Tbr => self.tbr,
        }
    }

    fn set_ctrl<B: Bus>(&mut self, bus: &mut B, reg: Ctrl, v: u32) {
        match reg {
            Ctrl::Sr => {
                self.sr = v & sr::MASK;
                bus.cpu_changed();
            }
            Ctrl::Gbr => self.gbr = v,
            Ctrl::Vbr => self.vbr = v,
            Ctrl::Tbr => self.tbr = v,
        }
    }

    /// LDBANK/STBANK entry: address bits 15–7 select the bank, 6–2 the entry. Entries that do
    /// not exist read as 0 and ignore writes.
    fn bank_entry(&mut self, addr: u32) -> Option<&mut u32> {
        let bank = ((addr >> 7) & 0x1FF) as usize;
        let entry = (addr >> 2) & 0x1F;
        let b = self.banks.get_mut(bank)?;
        match entry {
            0..=14 => Some(&mut b.r[entry as usize]),
            15 => Some(&mut b.mach),
            16 => Some(&mut b.vto),
            17 => Some(&mut b.pr),
            18 => Some(&mut b.gbr),
            19 => Some(&mut b.macl),
            _ => None,
        }
    }

    /// Executes one decoded instruction located at `addr`.
    #[inline(always)]
    fn exec<B: Bus>(&mut self, bus: &mut B, insn: Insn, addr: u32) -> Flow {
        use Insn::*;
        let pc4 = addr.wrapping_add(4);
        // Register fields are 4 bits: the mask only tells the compiler so.
        macro_rules! r {
            ($i:expr) => {
                self.r[$i as usize & 15]
            };
        }
        match insn {
            // Data transfer
            MovWPc { disp, n } => r!(n) = self.load(bus, Size::W, pc4.wrapping_add(disp as u32)),
            MovLPc { disp, n } => {
                r!(n) = self.load(bus, Size::L, (pc4 & !3).wrapping_add(disp as u32))
            }
            MovStore { size, m, n } => {
                let (a, v) = (r!(n), r!(m));
                self.store(bus, size, a, v)
            }
            MovLoad { size, m, n } => r!(n) = self.load(bus, size, r!(m)),
            MovStoreDec { size, m, n } => {
                // Manual: the store happens before the decrement, so MOV.L Rn,@-Rn stores the
                // old value.
                let (a, v) = (r!(n).wrapping_sub(size.bytes()), r!(m));
                self.store(bus, size, a, v);
                r!(n) = a;
            }
            MovLoadInc { size, m, n } => {
                let v = self.load(bus, size, r!(m));
                if n != m {
                    r!(m) = r!(m).wrapping_add(size.bytes());
                }
                r!(n) = v;
            }
            MovStoreDisp { size, m, disp, n } => {
                let (a, v) = (r!(n).wrapping_add(disp as u32), r!(m));
                self.store(bus, size, a, v)
            }
            MovLoadDisp { size, m, disp, n } => {
                r!(n) = self.load(bus, size, r!(m).wrapping_add(disp as u32))
            }
            MovStoreR0 { size, m, n } => {
                let (a, v) = (r!(n).wrapping_add(r!(0)), r!(m));
                self.store(bus, size, a, v)
            }
            MovLoadR0 { size, m, n } => r!(n) = self.load(bus, size, r!(m).wrapping_add(r!(0))),
            MovStoreGbr { size, disp } => {
                let (a, v) = (self.gbr.wrapping_add(disp as u32), r!(0));
                self.store(bus, size, a, v)
            }
            MovLoadGbr { size, disp } => {
                r!(0) = self.load(bus, size, self.gbr.wrapping_add(disp as u32))
            }
            MovR0StoreInc { size, n } => {
                let (a, v) = (r!(n), r!(0));
                self.store(bus, size, a, v);
                r!(n) = r!(n).wrapping_add(size.bytes());
            }
            MovR0LoadDec { size, m } => {
                r!(m) = r!(m).wrapping_sub(size.bytes());
                r!(0) = self.load(bus, size, r!(m));
            }
            MovmlPush { m } => {
                for i in (0..=m as usize).rev() {
                    let v = if i == 15 { self.pr } else { self.r[i] };
                    self.r[15] = self.r[15].wrapping_sub(4);
                    let a = self.r[15];
                    self.write32(bus, a, v);
                }
            }
            MovmlPop { n } => {
                for i in 0..=n as usize {
                    let a = self.r[15];
                    let v = self.read32(bus, a);
                    self.r[15] = self.r[15].wrapping_add(4);
                    if i == 15 {
                        self.pr = v;
                    } else {
                        self.r[i] = v;
                    }
                }
            }
            MovmuPush { m } => {
                let pr = self.pr;
                self.r[15] = self.r[15].wrapping_sub(4);
                let a = self.r[15];
                self.write32(bus, a, pr);
                for i in (m as usize..15).rev() {
                    let v = self.r[i];
                    self.r[15] = self.r[15].wrapping_sub(4);
                    let a = self.r[15];
                    self.write32(bus, a, v);
                }
            }
            MovmuPop { n } => {
                for i in n as usize..15 {
                    let a = self.r[15];
                    self.r[i] = self.read32(bus, a);
                    self.r[15] = self.r[15].wrapping_add(4);
                }
                let a = self.r[15];
                self.pr = self.read32(bus, a);
                self.r[15] = self.r[15].wrapping_add(4);
            }
            Pref { .. } => {}

            // Arithmetic
            Addv { m, n } => {
                let (s, o) = (r!(n) as i32).overflowing_add(r!(m) as i32);
                r!(n) = s as u32;
                self.set_t(o);
            }
            CmpStr { m, n } => {
                let x = r!(n) ^ r!(m);
                self.set_t(x.to_be_bytes().contains(&0));
            }
            Clips { size, n } => {
                let (lo, hi) = if size == Size::B {
                    (-0x80, 0x7F)
                } else {
                    (-0x8000, 0x7FFF)
                };
                let v = r!(n) as i32;
                if v > hi || v < lo {
                    r!(n) = v.clamp(lo, hi) as u32;
                    self.sr |= sr::CS;
                }
            }
            Clipu { size, n } => {
                let hi = if size == Size::B { 0xFF } else { 0xFFFF };
                if r!(n) > hi {
                    r!(n) = hi;
                    self.sr |= sr::CS;
                }
            }
            Div1 { m, n } => self.div1(m, n),
            Div0s { m, n } => {
                let q = r!(n) >> 31 != 0;
                let mm = r!(m) >> 31 != 0;
                self.set_flag(sr::Q, q);
                self.set_flag(sr::M, mm);
                self.set_t(q != mm);
            }
            Div0u => self.sr &= !(sr::Q | sr::M | sr::T),
            Divs { n } => {
                let (a, b) = (r!(n) as i32, r!(0) as i32);
                if b == 0 {
                    return Flow::Exception {
                        vector: vector::DIVIDE_BY_ZERO,
                        pc: addr,
                    };
                }
                if a == i32::MIN && b == -1 {
                    return Flow::Exception {
                        vector: vector::DIVIDE_OVERFLOW,
                        pc: addr,
                    };
                }
                r!(n) = (a / b) as u32;
            }
            Divu { n } => {
                if r!(0) == 0 {
                    return Flow::Exception {
                        vector: vector::DIVIDE_BY_ZERO,
                        pc: addr,
                    };
                }
                r!(n) /= r!(0);
            }
            MacL { m, n } => {
                let a = r!(n);
                let vn = self.read(bus, Size::L, a) as i32;
                r!(n) = r!(n).wrapping_add(4);
                let a = r!(m);
                let vm = self.read(bus, Size::L, a) as i32;
                r!(m) = r!(m).wrapping_add(4);
                self.mac_l(vn as i64 * vm as i64);
            }
            MacW { m, n } => {
                let a = r!(n);
                let vn = self.read(bus, Size::W, a) as u16 as i16;
                r!(n) = r!(n).wrapping_add(2);
                let a = r!(m);
                let vm = self.read(bus, Size::W, a) as u16 as i16;
                r!(m) = r!(m).wrapping_add(2);
                self.mac_w(vn as i32 * vm as i32);
            }
            Mulr { n } => r!(n) = r!(n).wrapping_mul(r!(0)),
            Subv { m, n } => {
                let (d, o) = (r!(n) as i32).overflowing_sub(r!(m) as i32);
                r!(n) = d as u32;
                self.set_t(o);
            }

            // Logic on memory
            AndB { imm } => self.gbr_byte(bus, |v| v & imm),
            OrB { imm } => self.gbr_byte(bus, |v| v | imm),
            Tas { n } => {
                let a = r!(n);
                let v = bus.read8(a);
                self.set_t(v == 0);
                bus.write8(a, v | 0x80);
            }
            TstB { imm } => {
                let v = bus.read8(self.gbr.wrapping_add(r!(0)));
                self.set_t(v & imm == 0);
            }
            XorB { imm } => self.gbr_byte(bus, |v| v ^ imm),

            // Branches
            Bfs { disp } => {
                let target = if self.t() {
                    pc4
                } else {
                    pc4.wrapping_add(disp as i32 as u32)
                };
                return Flow::Delayed(target);
            }
            Bts { disp } => {
                let target = if self.t() {
                    pc4.wrapping_add(disp as i32 as u32)
                } else {
                    pc4
                };
                return Flow::Delayed(target);
            }
            Bra { disp } => return Flow::Delayed(pc4.wrapping_add(disp as i32 as u32)),
            Braf { m } => return Flow::Delayed(pc4.wrapping_add(r!(m))),
            Bsr { disp } => {
                self.pr = pc4;
                return Flow::Delayed(pc4.wrapping_add(disp as i32 as u32));
            }
            Bsrf { m } => {
                let target = pc4.wrapping_add(r!(m));
                self.pr = pc4;
                return Flow::Delayed(target);
            }
            Jmp { m } => return Flow::Delayed(r!(m)),
            Jsr { m } => {
                let target = r!(m);
                self.pr = pc4;
                return Flow::Delayed(target);
            }
            JsrN { m } => {
                let target = r!(m);
                self.pr = addr.wrapping_add(2);
                return Flow::Jump(target);
            }
            JsrNTbr { disp } => {
                let target = self.read32(bus, self.tbr.wrapping_add(disp as u32));
                self.pr = addr.wrapping_add(2);
                return Flow::Jump(target);
            }
            Rts => return Flow::Delayed(self.pr),
            RtsN => return Flow::Jump(self.pr),
            RtvN { m } => {
                r!(0) = r!(m);
                return Flow::Jump(self.pr);
            }

            // System control
            Clrmac => {
                self.mach = 0;
                self.macl = 0;
            }
            Ldbank { m } => r!(0) = self.bank_entry(r!(m)).map_or(0, |e| *e),
            Stbank { n } => {
                let v = r!(0);
                if let Some(e) = self.bank_entry(r!(n)) {
                    *e = v;
                }
            }
            Ldc { reg, m } => self.set_ctrl(bus, reg, r!(m)),
            LdcL { reg, m } => {
                let v = self.read32(bus, r!(m));
                r!(m) = r!(m).wrapping_add(4);
                self.set_ctrl(bus, reg, v);
            }
            Lds { reg, m } => self.set_sys(reg, r!(m)),
            LdsL { reg, m } => {
                let v = self.read32(bus, r!(m));
                r!(m) = r!(m).wrapping_add(4);
                self.set_sys(reg, v);
            }
            Stc { reg, n } => r!(n) = self.ctrl(reg),
            StcL { reg, n } => {
                r!(n) = r!(n).wrapping_sub(4);
                let (a, v) = (r!(n), self.ctrl(reg));
                self.write32(bus, a, v);
            }
            StsL { reg, n } => {
                r!(n) = r!(n).wrapping_sub(4);
                let (a, v) = (r!(n), self.sys(reg));
                self.write32(bus, a, v);
            }
            Resbank => {
                if self.flag(sr::BO) {
                    for i in 0..15 {
                        self.r[i] = self.pop(bus);
                    }
                    self.pr = self.pop(bus);
                    self.gbr = self.pop(bus);
                    self.mach = self.pop(bus);
                    self.macl = self.pop(bus);
                } else if self.bn == 0 {
                    return Flow::Exception {
                        vector: vector::BANK_UNDERFLOW,
                        pc: addr,
                    };
                } else {
                    self.bn -= 1;
                    bus.cpu_changed();
                    let b = self.banks[self.bn];
                    self.r[..15].copy_from_slice(&b.r);
                    self.gbr = b.gbr;
                    self.mach = b.mach;
                    self.macl = b.macl;
                    self.pr = b.pr;
                }
            }
            Rte => {
                let a = r!(15);
                let pc = self.read32(bus, a);
                let s = self.read32(bus, a.wrapping_add(4));
                r!(15) = a.wrapping_add(8);
                self.sr = s & sr::MASK;
                bus.cpu_changed();
                return Flow::Delayed(pc);
            }
            Sleep => return Flow::Sleep,
            Trapa { imm } => {
                return Flow::Exception {
                    vector: imm as u32,
                    pc: addr.wrapping_add(2),
                };
            }

            // Bit manipulation on a register
            Bclr { bit, n } => r!(n) &= !(1 << bit),
            Bset { bit, n } => r!(n) |= 1 << bit,
            Bld { bit, n } => self.set_t(r!(n) >> bit & 1 != 0),
            Bst { bit, n } => {
                if self.t() {
                    r!(n) |= 1 << bit;
                } else {
                    r!(n) &= !(1 << bit);
                }
            }

            // 32-bit instructions
            Ext32 => unreachable!("fetch completes 32-bit instructions"),
            Movi20 { imm, n } => r!(n) = imm as u32,
            MovStoreDisp12 { size, m, disp, n } => {
                let (a, v) = (r!(n).wrapping_add(disp as u32), r!(m));
                self.store(bus, size, a, v)
            }
            MovLoadDisp12 { size, m, disp, n } => {
                r!(n) = self.load(bus, size, r!(m).wrapping_add(disp as u32))
            }
            MovuLoadDisp12 { size, m, disp, n } => {
                r!(n) = self.read(bus, size, r!(m).wrapping_add(disp as u32))
            }
            FmovStoreDisp12 { m, disp, n } => {
                let a = r!(n).wrapping_add(disp as u32 * self.fmov_size());
                self.fmov_store(bus, a, m)
            }
            FmovLoadDisp12 { m, disp, n } => {
                let a = r!(m).wrapping_add(disp as u32 * self.fmov_size());
                self.fmov_load(bus, a, n)
            }
            BitMem { op, bit, disp, n } => {
                let a = r!(n).wrapping_add(disp as u32);
                let v = bus.read8(a);
                let b = v >> bit & 1 != 0;
                let t = self.t();
                match op {
                    BitOp::Bclr => bus.write8(a, v & !(1 << bit)),
                    BitOp::Bset => bus.write8(a, v | 1 << bit),
                    BitOp::Bst => bus.write8(a, if t { v | 1 << bit } else { v & !(1 << bit) }),
                    BitOp::Bld => self.set_t(b),
                    BitOp::Band => self.set_t(t & b),
                    BitOp::Bor => self.set_t(t | b),
                    BitOp::Bxor => self.set_t(t ^ b),
                    BitOp::Bldnot => self.set_t(!b),
                    BitOp::Bandnot => self.set_t(t & !b),
                    BitOp::Bornot => self.set_t(t | !b),
                }
            }

            // FPU transfers
            FmovLoad { m, n } => {
                let a = r!(m);
                self.fmov_load(bus, a, n)
            }
            FmovLoadInc { m, n } => {
                let a = r!(m);
                self.fmov_load(bus, a, n);
                r!(m) = r!(m).wrapping_add(self.fmov_size());
            }
            FmovLoadR0 { m, n } => {
                let a = r!(m).wrapping_add(r!(0));
                self.fmov_load(bus, a, n)
            }
            FmovStore { m, n } => {
                let a = r!(n);
                self.fmov_store(bus, a, m)
            }
            FmovStoreDec { m, n } => {
                let a = r!(n).wrapping_sub(self.fmov_size());
                self.fmov_store(bus, a, m);
                r!(n) = a;
            }
            FmovStoreR0 { m, n } => {
                let a = r!(n).wrapping_add(r!(0));
                self.fmov_store(bus, a, m)
            }
            Illegal => {
                return Flow::Exception {
                    vector: vector::ILLEGAL,
                    pc: addr,
                };
            }

            // FPU register operations: the common ones on ordinary numbers first
            Fadd { m, n } if self.quick_add(m, n, 0) => {}
            Fsub { m, n } if self.quick_add(m, n, 1 << 31) => {}
            Fmul { m, n } if self.quick_mul(m, n) => {}
            Fmac { m, n } if self.quick_mac(m, n) => {}
            Fdiv { m, n } if self.quick_div(m, n) => {}
            FcmpGt { m, n } if self.quick_compare(m, n, |a, b| a > b) => {}
            FcmpEq { m, n } if self.quick_compare(m, n, |a, b| a == b) => {}
            Fadd { .. }
            | Fsub { .. }
            | Fmul { .. }
            | Fdiv { .. }
            | FcmpEq { .. }
            | FcmpGt { .. }
            | Fcnvds { .. }
            | Fcnvsd { .. }
            | Float { .. }
            | Ftrc { .. }
            | Fmac { .. }
            | Fsqrt { .. }
            | Fschg => {
                if !self.exec_fpu(insn) {
                    return Flow::Exception {
                        vector: vector::ILLEGAL,
                        pc: addr,
                    };
                }
            }
            _ => {
                if let Some(target) = self.exec_plain(insn, addr) {
                    return Flow::Jump(target);
                }
            }
        }
        Flow::Next
    }

    /// Executes a plain instruction ([`Insn::plain`]) located at `addr`, and returns where it
    /// jumps, if it does: `None` goes on to the next one. It leaves the PC and the instruction
    /// count to the caller.
    #[inline(always)]
    pub fn exec_plain(&mut self, insn: Insn, addr: u32) -> Option<u32> {
        use Insn::*;
        let pc4 = addr.wrapping_add(4);
        macro_rules! r {
            ($i:expr) => {
                self.r[$i as usize & 15]
            };
        }
        match insn {
            MovImm { imm, n } => r!(n) = imm as i32 as u32,
            Mov { m, n } => r!(n) = r!(m),
            Mova { disp } => r!(0) = (pc4 & !3).wrapping_add(disp as u32),
            Movrt { n } => r!(n) = !self.t() as u32,
            Movt { n } => r!(n) = self.t() as u32,
            Nott => self.sr ^= sr::T,
            SwapB { m, n } => {
                let v = r!(m);
                r!(n) = (v & 0xFFFF_0000) | ((v & 0xFF) << 8) | ((v >> 8) & 0xFF);
            }
            SwapW { m, n } => r!(n) = r!(m).rotate_left(16),
            Xtrct { m, n } => r!(n) = (r!(m) << 16) | (r!(n) >> 16),
            Add { m, n } => r!(n) = r!(n).wrapping_add(r!(m)),
            AddImm { imm, n } => r!(n) = r!(n).wrapping_add(imm as i32 as u32),
            Addc { m, n } => {
                let (s1, c1) = r!(n).overflowing_add(r!(m));
                let (s2, c2) = s1.overflowing_add(self.t() as u32);
                r!(n) = s2;
                self.set_t(c1 | c2);
            }
            CmpEqImm { imm } => self.set_t(r!(0) == imm as i32 as u32),
            Insn::Cmp { cond, m, n } => {
                let (a, b) = (r!(n), r!(m));
                let t = match cond {
                    Cond::Eq => a == b,
                    Cond::Hs => a >= b,
                    Cond::Ge => a as i32 >= b as i32,
                    Cond::Hi => a > b,
                    Cond::Gt => a as i32 > b as i32,
                };
                self.set_t(t);
            }
            CmpPl { n } => self.set_t(r!(n) as i32 > 0),
            CmpPz { n } => self.set_t(r!(n) as i32 >= 0),
            DmulsL { m, n } => {
                let p = (r!(n) as i32 as i64).wrapping_mul(r!(m) as i32 as i64) as u64;
                self.mach = (p >> 32) as u32;
                self.macl = p as u32;
            }
            DmuluL { m, n } => {
                let p = r!(n) as u64 * r!(m) as u64;
                self.mach = (p >> 32) as u32;
                self.macl = p as u32;
            }
            Dt { n } => {
                r!(n) = r!(n).wrapping_sub(1);
                self.set_t(r!(n) == 0);
            }
            Exts { size, m, n } => {
                r!(n) = match size {
                    Size::B => r!(m) as u8 as i8 as u32,
                    _ => r!(m) as u16 as i16 as u32,
                }
            }
            Extu { size, m, n } => {
                r!(n) = match size {
                    Size::B => r!(m) & 0xFF,
                    _ => r!(m) & 0xFFFF,
                }
            }
            MulL { m, n } => self.macl = r!(n).wrapping_mul(r!(m)),
            MulsW { m, n } => {
                self.macl = (r!(n) as i16 as i32).wrapping_mul(r!(m) as i16 as i32) as u32
            }
            MuluW { m, n } => self.macl = (r!(n) & 0xFFFF) * (r!(m) & 0xFFFF),
            Neg { m, n } => r!(n) = r!(m).wrapping_neg(),
            Negc { m, n } => {
                let tmp = 0u32.wrapping_sub(r!(m));
                let res = tmp.wrapping_sub(self.t() as u32);
                self.set_t(tmp != 0 || tmp < res);
                r!(n) = res;
            }
            Sub { m, n } => r!(n) = r!(n).wrapping_sub(r!(m)),
            Subc { m, n } => {
                let (d1, b1) = r!(n).overflowing_sub(r!(m));
                let (d2, b2) = d1.overflowing_sub(self.t() as u32);
                r!(n) = d2;
                self.set_t(b1 | b2);
            }
            And { m, n } => r!(n) &= r!(m),
            AndImm { imm } => r!(0) &= imm as u32,
            Not { m, n } => r!(n) = !r!(m),
            Or { m, n } => r!(n) |= r!(m),
            OrImm { imm } => r!(0) |= imm as u32,
            Tst { m, n } => self.set_t(r!(n) & r!(m) == 0),
            TstImm { imm } => self.set_t(r!(0) & imm as u32 == 0),
            Xor { m, n } => r!(n) ^= r!(m),
            XorImm { imm } => r!(0) ^= imm as u32,
            Rotl { n } => {
                self.set_t(r!(n) >> 31 != 0);
                r!(n) = r!(n).rotate_left(1);
            }
            Rotr { n } => {
                self.set_t(r!(n) & 1 != 0);
                r!(n) = r!(n).rotate_right(1);
            }
            Rotcl { n } => {
                let t = r!(n) >> 31 != 0;
                r!(n) = (r!(n) << 1) | self.t() as u32;
                self.set_t(t);
            }
            Rotcr { n } => {
                let t = r!(n) & 1 != 0;
                r!(n) = (r!(n) >> 1) | ((self.t() as u32) << 31);
                self.set_t(t);
            }
            Shad { m, n } => {
                let s = r!(m);
                r!(n) = if s as i32 >= 0 {
                    r!(n) << (s & 31)
                } else if s & 31 == 0 {
                    ((r!(n) as i32) >> 31) as u32
                } else {
                    ((r!(n) as i32) >> ((!s & 31) + 1)) as u32
                };
            }
            Shld { m, n } => {
                let s = r!(m);
                r!(n) = if s as i32 >= 0 {
                    r!(n) << (s & 31)
                } else if s & 31 == 0 {
                    0
                } else {
                    r!(n) >> ((!s & 31) + 1)
                };
            }
            Shal { n } | Shll { n } => {
                self.set_t(r!(n) >> 31 != 0);
                r!(n) <<= 1;
            }
            Shar { n } => {
                self.set_t(r!(n) & 1 != 0);
                r!(n) = ((r!(n) as i32) >> 1) as u32;
            }
            Shlr { n } => {
                self.set_t(r!(n) & 1 != 0);
                r!(n) >>= 1;
            }
            ShllN { bits, n } => r!(n) <<= bits,
            ShlrN { bits, n } => r!(n) >>= bits,
            Bf { disp } => {
                if !self.t() {
                    return Some(pc4.wrapping_add(disp as i32 as u32));
                }
            }
            Bt { disp } => {
                if self.t() {
                    return Some(pc4.wrapping_add(disp as i32 as u32));
                }
            }
            Clrt => self.set_t(false),
            Sett => self.set_t(true),
            Sts { reg, n } => r!(n) = self.sys(reg),
            Nop => {}
            Fmov { m, n } if !self.sz() => self.fr[n as usize & 15] = self.fr[m as usize & 15],
            Fmov { m, n } => {
                let (m, n) = ((m & 14) as usize, (n & 14) as usize);
                self.fr[n] = self.fr[m];
                self.fr[n + 1] = self.fr[m + 1];
            }
            Fldi0 { n } => self.fr[n as usize & 15] = 0,
            Fldi1 { n } => self.fr[n as usize & 15] = 0x3F80_0000,
            Flds { m } => self.fpul = self.fr[m as usize & 15],
            Fsts { n } => self.fr[n as usize & 15] = self.fpul,
            Fneg { n } => self.fr[self.fpu_reg(n)] ^= 0x8000_0000,
            Fabs { n } => self.fr[self.fpu_reg(n)] &= 0x7FFF_FFFF,
            _ => unreachable!("not a plain instruction: {insn:?}"),
        }
        None
    }

    /// AND.B/OR.B/XOR.B #imm,@(R0,GBR).
    fn gbr_byte<B: Bus>(&mut self, bus: &mut B, f: impl Fn(u8) -> u8) {
        let a = self.gbr.wrapping_add(self.r[0]);
        let v = bus.read8(a);
        bus.write8(a, f(v));
    }

    /// DIV1 (manual pseudo-code). Rm is read after Rn is shifted, which matters for
    /// DIV1 Rn,Rn.
    fn div1(&mut self, m: u8, n: u8) {
        let old_q = self.flag(sr::Q);
        let mbit = self.flag(sr::M);
        let t = self.sr & sr::T;
        let mut q = self.r[n as usize & 15] >> 31 != 0;
        self.r[n as usize & 15] = (self.r[n as usize & 15] << 1) | t;
        let divisor = self.r[m as usize & 15];
        let rn = &mut self.r[n as usize & 15];
        let before = *rn;
        let subtract = old_q == mbit;
        let carry = if subtract {
            *rn = before.wrapping_sub(divisor);
            *rn > before
        } else {
            *rn = before.wrapping_add(divisor);
            *rn < before
        };
        // Q ^= carry when M == 0, Q ^= !carry when M == 1 (the manual's case table).
        q = if mbit { q == carry } else { q != carry };
        self.set_flag(sr::Q, q);
        self.set_t(q == mbit);
    }

    /// MAC.L accumulation (manual pseudo-code): 64-bit, or saturated to 48 bits when S = 1. With
    /// S = 1 the upper half of MACH is left unchanged.
    fn mac_l(&mut self, product: i64) {
        if self.flag(sr::S) {
            let acc = ((self.mach as u16 as i16 as i64) << 32) | self.macl as i64;
            let sum = (acc as i128 + product as i128).clamp(-(1 << 47), (1 << 47) - 1) as i64;
            self.mach = (self.mach & 0xFFFF_0000) | ((sum >> 32) as u32 & 0xFFFF);
            self.macl = sum as u32;
        } else {
            let acc = ((self.mach as u64) << 32 | self.macl as u64) as i64;
            let sum = acc.wrapping_add(product) as u64;
            self.mach = (sum >> 32) as u32;
            self.macl = sum as u32;
        }
    }

    /// MAC.W accumulation (manual pseudo-code). With S = 1, MACL saturates at 32 bits and MACH
    /// is set to 1 whenever the sign of MACL changed.
    fn mac_w(&mut self, product: i32) {
        if self.flag(sr::S) {
            let old = self.macl as i32;
            let sum = old.wrapping_add(product);
            if (old < 0) != (sum < 0) {
                self.mach = 1;
            }
            self.macl = match (product < 0, old < 0, sum < 0) {
                (false, false, true) => 0x7FFF_FFFF,
                (true, true, false) => 0x8000_0000,
                _ => sum as u32,
            };
        } else {
            let acc = ((self.mach as u64) << 32 | self.macl as u64) as i64;
            let sum = acc.wrapping_add(product as i64) as u64;
            self.mach = (sum >> 32) as u32;
            self.macl = sum as u32;
        }
    }
}
