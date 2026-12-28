//! Instruction decoding for the SH-2A/SH2A-FPU (Renesas REJ09B0051, section 5).
//!
//! [`decode`] maps a first instruction word to an [`Insn`]. The 19 32-bit instructions decode to
//! [`Insn::Ext32`]; [`decode32`] completes them with the second word. [`Decoder`] keeps a table of
//! all 65,536 first words, so execution decodes each word once.
//!
//! Displacements are stored scaled to bytes, as the assembler writes them. Branch displacements
//! are byte offsets from the branch's address + 4.

use std::fmt;
use std::sync::OnceLock;

/// A general register number, 0–15.
pub type R = u8;

/// A decoded instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Insn {
    // Data transfer
    MovImm {
        imm: i8,
        n: R,
    },
    MovWPc {
        disp: u16,
        n: R,
    },
    MovLPc {
        disp: u16,
        n: R,
    },
    Mov {
        m: R,
        n: R,
    },
    MovStore {
        size: Size,
        m: R,
        n: R,
    },
    MovLoad {
        size: Size,
        m: R,
        n: R,
    },
    MovStoreDec {
        size: Size,
        m: R,
        n: R,
    },
    MovLoadInc {
        size: Size,
        m: R,
        n: R,
    },
    MovStoreDisp {
        size: Size,
        m: R,
        disp: u8,
        n: R,
    },
    MovLoadDisp {
        size: Size,
        m: R,
        disp: u8,
        n: R,
    },
    MovStoreR0 {
        size: Size,
        m: R,
        n: R,
    },
    MovLoadR0 {
        size: Size,
        m: R,
        n: R,
    },
    MovStoreGbr {
        size: Size,
        disp: u16,
    },
    MovLoadGbr {
        size: Size,
        disp: u16,
    },
    MovR0StoreInc {
        size: Size,
        n: R,
    },
    MovR0LoadDec {
        size: Size,
        m: R,
    },
    Mova {
        disp: u16,
    },
    MovmlPush {
        m: R,
    },
    MovmlPop {
        n: R,
    },
    MovmuPush {
        m: R,
    },
    MovmuPop {
        n: R,
    },
    Movrt {
        n: R,
    },
    Movt {
        n: R,
    },
    Nott,
    Pref {
        n: R,
    },
    SwapB {
        m: R,
        n: R,
    },
    SwapW {
        m: R,
        n: R,
    },
    Xtrct {
        m: R,
        n: R,
    },
    // Arithmetic
    Add {
        m: R,
        n: R,
    },
    AddImm {
        imm: i8,
        n: R,
    },
    Addc {
        m: R,
        n: R,
    },
    Addv {
        m: R,
        n: R,
    },
    CmpEqImm {
        imm: i8,
    },
    Cmp {
        cond: Cmp,
        m: R,
        n: R,
    },
    CmpPl {
        n: R,
    },
    CmpPz {
        n: R,
    },
    CmpStr {
        m: R,
        n: R,
    },
    Clips {
        size: Size,
        n: R,
    },
    Clipu {
        size: Size,
        n: R,
    },
    Div1 {
        m: R,
        n: R,
    },
    Div0s {
        m: R,
        n: R,
    },
    Div0u,
    Divs {
        n: R,
    },
    Divu {
        n: R,
    },
    DmulsL {
        m: R,
        n: R,
    },
    DmuluL {
        m: R,
        n: R,
    },
    Dt {
        n: R,
    },
    Exts {
        size: Size,
        m: R,
        n: R,
    },
    Extu {
        size: Size,
        m: R,
        n: R,
    },
    MacL {
        m: R,
        n: R,
    },
    MacW {
        m: R,
        n: R,
    },
    MulL {
        m: R,
        n: R,
    },
    Mulr {
        n: R,
    },
    MulsW {
        m: R,
        n: R,
    },
    MuluW {
        m: R,
        n: R,
    },
    Neg {
        m: R,
        n: R,
    },
    Negc {
        m: R,
        n: R,
    },
    Sub {
        m: R,
        n: R,
    },
    Subc {
        m: R,
        n: R,
    },
    Subv {
        m: R,
        n: R,
    },
    // Logic
    And {
        m: R,
        n: R,
    },
    AndImm {
        imm: u8,
    },
    AndB {
        imm: u8,
    },
    Not {
        m: R,
        n: R,
    },
    Or {
        m: R,
        n: R,
    },
    OrImm {
        imm: u8,
    },
    OrB {
        imm: u8,
    },
    Tas {
        n: R,
    },
    Tst {
        m: R,
        n: R,
    },
    TstImm {
        imm: u8,
    },
    TstB {
        imm: u8,
    },
    Xor {
        m: R,
        n: R,
    },
    XorImm {
        imm: u8,
    },
    XorB {
        imm: u8,
    },
    // Shifts
    Rotl {
        n: R,
    },
    Rotr {
        n: R,
    },
    Rotcl {
        n: R,
    },
    Rotcr {
        n: R,
    },
    Shad {
        m: R,
        n: R,
    },
    Shal {
        n: R,
    },
    Shar {
        n: R,
    },
    Shld {
        m: R,
        n: R,
    },
    Shll {
        n: R,
    },
    Shlr {
        n: R,
    },
    ShllN {
        bits: u8,
        n: R,
    },
    ShlrN {
        bits: u8,
        n: R,
    },
    // Branches
    Bf {
        disp: i16,
    },
    Bfs {
        disp: i16,
    },
    Bt {
        disp: i16,
    },
    Bts {
        disp: i16,
    },
    Bra {
        disp: i16,
    },
    Braf {
        m: R,
    },
    Bsr {
        disp: i16,
    },
    Bsrf {
        m: R,
    },
    Jmp {
        m: R,
    },
    Jsr {
        m: R,
    },
    JsrN {
        m: R,
    },
    JsrNTbr {
        disp: u16,
    },
    Rts,
    RtsN,
    RtvN {
        m: R,
    },
    // System control
    Clrt,
    Clrmac,
    Ldbank {
        m: R,
    },
    Ldc {
        reg: Ctrl,
        m: R,
    },
    LdcL {
        reg: Ctrl,
        m: R,
    },
    Lds {
        reg: Sys,
        m: R,
    },
    LdsL {
        reg: Sys,
        m: R,
    },
    Nop,
    Resbank,
    Rte,
    Sett,
    Sleep,
    Stbank {
        n: R,
    },
    Stc {
        reg: Ctrl,
        n: R,
    },
    StcL {
        reg: Ctrl,
        n: R,
    },
    Sts {
        reg: Sys,
        n: R,
    },
    StsL {
        reg: Sys,
        n: R,
    },
    Trapa {
        imm: u8,
    },
    // Bit manipulation on a register
    Bclr {
        bit: u8,
        n: R,
    },
    Bset {
        bit: u8,
        n: R,
    },
    Bld {
        bit: u8,
        n: R,
    },
    Bst {
        bit: u8,
        n: R,
    },
    // FPU (single or double per FPSCR.PR; transfer size per FPSCR.SZ)
    Fabs {
        n: R,
    },
    Fadd {
        m: R,
        n: R,
    },
    Fsub {
        m: R,
        n: R,
    },
    Fmul {
        m: R,
        n: R,
    },
    Fdiv {
        m: R,
        n: R,
    },
    FcmpEq {
        m: R,
        n: R,
    },
    FcmpGt {
        m: R,
        n: R,
    },
    Fcnvds {
        m: R,
    },
    Fcnvsd {
        n: R,
    },
    Fldi0 {
        n: R,
    },
    Fldi1 {
        n: R,
    },
    Flds {
        m: R,
    },
    Fsts {
        n: R,
    },
    Float {
        n: R,
    },
    Ftrc {
        m: R,
    },
    Fmac {
        m: R,
        n: R,
    },
    Fneg {
        n: R,
    },
    Fsqrt {
        n: R,
    },
    Fschg,
    Fmov {
        m: R,
        n: R,
    },
    FmovLoad {
        m: R,
        n: R,
    },
    FmovLoadInc {
        m: R,
        n: R,
    },
    FmovLoadR0 {
        m: R,
        n: R,
    },
    FmovStore {
        m: R,
        n: R,
    },
    FmovStoreDec {
        m: R,
        n: R,
    },
    FmovStoreR0 {
        m: R,
        n: R,
    },
    // 32-bit instructions
    /// First word of a 32-bit instruction: decode it with [`decode32`].
    Ext32,
    Movi20 {
        imm: i32,
        n: R,
    },
    MovStoreDisp12 {
        size: Size,
        m: R,
        disp: u16,
        n: R,
    },
    MovLoadDisp12 {
        size: Size,
        m: R,
        disp: u16,
        n: R,
    },
    MovuLoadDisp12 {
        size: Size,
        m: R,
        disp: u16,
        n: R,
    },
    FmovStoreDisp12 {
        m: R,
        disp: u16,
        n: R,
    },
    FmovLoadDisp12 {
        m: R,
        disp: u16,
        n: R,
    },
    BitMem {
        op: BitOp,
        bit: u8,
        disp: u16,
        n: R,
    },
    /// An undefined code.
    Illegal,
}

/// Operand size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    B,
    W,
    L,
}

impl Size {
    /// Size in bytes.
    pub fn bytes(self) -> u32 {
        match self {
            Size::B => 1,
            Size::W => 2,
            Size::L => 4,
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Size::B => "b",
            Size::W => "w",
            Size::L => "l",
        }
    }
}

/// Register-register comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmp {
    Eq,
    Hs,
    Ge,
    Hi,
    Gt,
}

/// Control registers for LDC/STC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ctrl {
    Sr,
    Gbr,
    Vbr,
    Tbr,
}

/// System registers for LDS/STS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sys {
    Mach,
    Macl,
    Pr,
    Fpul,
    Fpscr,
}

/// Bit operation on a byte in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitOp {
    Bclr,
    Bset,
    Bst,
    Bld,
    Band,
    Bor,
    Bxor,
    Bldnot,
    Bandnot,
    Bornot,
}

impl Insn {
    /// Whether it only works on registers and can't fail: no memory, no exception, no delay slot,
    /// nothing that changes which interrupts the CPU takes. Such an instruction can run without the
    /// checks the others need after them ([`crate::Cpu::exec_plain`]).
    pub fn plain(self) -> bool {
        use Insn::*;
        matches!(
            self,
            Mov { .. }
                | MovImm { .. }
                | Movt { .. }
                | Movrt { .. }
                | Nott
                | SwapB { .. }
                | SwapW { .. }
                | Xtrct { .. }
                | Mova { .. }
                | Add { .. }
                | AddImm { .. }
                | Addc { .. }
                | CmpEqImm { .. }
                | Cmp { .. }
                | CmpPl { .. }
                | CmpPz { .. }
                | Dt { .. }
                | Exts { .. }
                | Extu { .. }
                | MulL { .. }
                | MulsW { .. }
                | MuluW { .. }
                | DmulsL { .. }
                | DmuluL { .. }
                | Neg { .. }
                | Negc { .. }
                | Sub { .. }
                | Subc { .. }
                | And { .. }
                | AndImm { .. }
                | Not { .. }
                | Or { .. }
                | OrImm { .. }
                | Tst { .. }
                | TstImm { .. }
                | Xor { .. }
                | XorImm { .. }
                | Rotl { .. }
                | Rotr { .. }
                | Rotcl { .. }
                | Rotcr { .. }
                | Shad { .. }
                | Shld { .. }
                | Shal { .. }
                | Shll { .. }
                | Shar { .. }
                | Shlr { .. }
                | ShllN { .. }
                | ShlrN { .. }
                | Bf { .. }
                | Bt { .. }
                | Clrt
                | Sett
                | Sts { .. }
                | Nop
                | Fmov { .. }
                | Fldi0 { .. }
                | Fldi1 { .. }
                | Flds { .. }
                | Fsts { .. }
                | Fneg { .. }
                | Fabs { .. }
        )
    }

    /// The absolute address a PC-relative operand refers to, for this instruction at `pc`: a
    /// branch target, or the literal that a PC-relative load or `mova` addresses.
    pub fn pc_target(&self, pc: u32) -> Option<u32> {
        use Insn::*;
        let pc4 = pc.wrapping_add(4);
        match *self {
            Bf { disp }
            | Bfs { disp }
            | Bt { disp }
            | Bts { disp }
            | Bra { disp }
            | Bsr { disp } => Some(pc4.wrapping_add(disp as i32 as u32)),
            MovWPc { disp, .. } => Some(pc4.wrapping_add(disp as u32)),
            MovLPc { disp, .. } | Mova { disp } => Some((pc4 & !3).wrapping_add(disp as u32)),
            _ => None,
        }
    }

    /// The instruction in assembler syntax, with PC-relative operands resolved for an instruction
    /// at `pc`, as objdump writes them: `bra 0xc080830`, `mov.l 0xc08086c,r3`.
    pub fn text_at(&self, pc: u32) -> String {
        use Insn::*;
        let Some(t) = self.pc_target(pc) else {
            return self.to_string();
        };
        match *self {
            Bf { .. } => format!("bf 0x{t:x}"),
            Bfs { .. } => format!("bf/s 0x{t:x}"),
            Bt { .. } => format!("bt 0x{t:x}"),
            Bts { .. } => format!("bt/s 0x{t:x}"),
            Bra { .. } => format!("bra 0x{t:x}"),
            Bsr { .. } => format!("bsr 0x{t:x}"),
            MovWPc { n, .. } => format!("mov.w 0x{t:x},r{n}"),
            MovLPc { n, .. } => format!("mov.l 0x{t:x},r{n}"),
            _ => format!("mova 0x{t:x},r0"),
        }
    }

    /// The instruction changes the PC (illegal in a delay slot).
    pub fn modifies_pc(&self) -> bool {
        use Insn::*;
        matches!(
            self,
            Bf { .. }
                | Bfs { .. }
                | Bt { .. }
                | Bts { .. }
                | Bra { .. }
                | Braf { .. }
                | Bsr { .. }
                | Bsrf { .. }
                | Jmp { .. }
                | Jsr { .. }
                | JsrN { .. }
                | JsrNTbr { .. }
                | Rts
                | RtsN
                | RtvN { .. }
                | Rte
                | Trapa { .. }
        )
    }

    /// The instruction has a delay slot.
    pub fn is_delayed_branch(&self) -> bool {
        use Insn::*;
        matches!(
            self,
            Bfs { .. }
                | Bts { .. }
                | Bra { .. }
                | Braf { .. }
                | Bsr { .. }
                | Bsrf { .. }
                | Jmp { .. }
                | Jsr { .. }
                | Rts
                | Rte
        )
    }

    /// The instruction may not sit in a delay slot (section 3.7.3).
    pub fn slot_illegal(&self) -> bool {
        self.modifies_pc()
            || matches!(
                self,
                Insn::Ext32 | Insn::Illegal | Insn::Resbank | Insn::Divs { .. } | Insn::Divu { .. }
            )
    }
}

fn n8(op: u16) -> R {
    ((op >> 8) & 15) as R
}

fn m4(op: u16) -> R {
    ((op >> 4) & 15) as R
}

/// Decodes a 16-bit instruction word. 32-bit instructions give [`Insn::Ext32`].
pub fn decode(op: u16) -> Insn {
    use Insn::*;
    let n = n8(op);
    let m = m4(op);
    let lo4 = (op & 15) as u8;
    let lo8 = (op & 0xFF) as u8;
    let d4 = (op & 15) as u8;
    match op >> 12 {
        0x0 => match lo4 {
            0x0 | 0x1 => Ext32,
            0x2 => match m {
                0 => Stc { reg: Ctrl::Sr, n },
                1 => Stc { reg: Ctrl::Gbr, n },
                2 => Stc { reg: Ctrl::Vbr, n },
                _ => Illegal,
            },
            0x3 => match m {
                0 => Bsrf { m: n },
                2 => Braf { m: n },
                8 => Pref { n },
                _ => Illegal,
            },
            0x4 => MovStoreR0 {
                size: Size::B,
                m,
                n,
            },
            0x5 => MovStoreR0 {
                size: Size::W,
                m,
                n,
            },
            0x6 => MovStoreR0 {
                size: Size::L,
                m,
                n,
            },
            0x7 => MulL { m, n },
            0x8 if n == 0 => match m {
                0 => Clrt,
                1 => Sett,
                2 => Clrmac,
                6 => Nott,
                _ => Illegal,
            },
            0x9 => match (m, n) {
                (0, 0) => Nop,
                (1, 0) => Div0u,
                (2, _) => Movt { n },
                (3, _) => Movrt { n },
                _ => Illegal,
            },
            0xA => match m {
                0 => Sts { reg: Sys::Mach, n },
                1 => Sts { reg: Sys::Macl, n },
                2 => Sts { reg: Sys::Pr, n },
                4 => Stc { reg: Ctrl::Tbr, n },
                5 => Sts { reg: Sys::Fpul, n },
                6 => Sts { reg: Sys::Fpscr, n },
                _ => Illegal,
            },
            0xB => match (m, n) {
                (0, 0) => Rts,
                (1, 0) => Sleep,
                (2, 0) => Rte,
                (5, 0) => Resbank,
                (6, 0) => RtsN,
                (7, _) => RtvN { m: n },
                _ => Illegal,
            },
            0xC => MovLoadR0 {
                size: Size::B,
                m,
                n,
            },
            0xD => MovLoadR0 {
                size: Size::W,
                m,
                n,
            },
            0xE => MovLoadR0 {
                size: Size::L,
                m,
                n,
            },
            0xF => MacL { m, n },
            _ => Illegal,
        },
        0x1 => MovStoreDisp {
            size: Size::L,
            m,
            disp: d4 * 4,
            n,
        },
        0x2 => match lo4 {
            0x0 => MovStore {
                size: Size::B,
                m,
                n,
            },
            0x1 => MovStore {
                size: Size::W,
                m,
                n,
            },
            0x2 => MovStore {
                size: Size::L,
                m,
                n,
            },
            0x4 => MovStoreDec {
                size: Size::B,
                m,
                n,
            },
            0x5 => MovStoreDec {
                size: Size::W,
                m,
                n,
            },
            0x6 => MovStoreDec {
                size: Size::L,
                m,
                n,
            },
            0x7 => Div0s { m, n },
            0x8 => Tst { m, n },
            0x9 => And { m, n },
            0xA => Xor { m, n },
            0xB => Or { m, n },
            0xC => CmpStr { m, n },
            0xD => Xtrct { m, n },
            0xE => MuluW { m, n },
            0xF => MulsW { m, n },
            _ => Illegal,
        },
        0x3 => match lo4 {
            0x0 => Cmp {
                cond: self::Cmp::Eq,
                m,
                n,
            },
            0x1 => Ext32,
            0x2 => Cmp {
                cond: self::Cmp::Hs,
                m,
                n,
            },
            0x3 => Cmp {
                cond: self::Cmp::Ge,
                m,
                n,
            },
            0x4 => Div1 { m, n },
            0x5 => DmuluL { m, n },
            0x6 => Cmp {
                cond: self::Cmp::Hi,
                m,
                n,
            },
            0x7 => Cmp {
                cond: self::Cmp::Gt,
                m,
                n,
            },
            0x8 => Sub { m, n },
            0x9 if op & 0x80 == 0 => Ext32,
            0xA => Subc { m, n },
            0xB => Subv { m, n },
            0xC => Add { m, n },
            0xD => DmulsL { m, n },
            0xE => Addc { m, n },
            0xF => Addv { m, n },
            _ => Illegal,
        },
        0x4 => decode4(op, n, m),
        0x5 => MovLoadDisp {
            size: Size::L,
            m,
            disp: d4 * 4,
            n,
        },
        0x6 => match lo4 {
            0x0 => MovLoad {
                size: Size::B,
                m,
                n,
            },
            0x1 => MovLoad {
                size: Size::W,
                m,
                n,
            },
            0x2 => MovLoad {
                size: Size::L,
                m,
                n,
            },
            0x3 => Mov { m, n },
            0x4 => MovLoadInc {
                size: Size::B,
                m,
                n,
            },
            0x5 => MovLoadInc {
                size: Size::W,
                m,
                n,
            },
            0x6 => MovLoadInc {
                size: Size::L,
                m,
                n,
            },
            0x7 => Not { m, n },
            0x8 => SwapB { m, n },
            0x9 => SwapW { m, n },
            0xA => Negc { m, n },
            0xB => Neg { m, n },
            0xC => Extu {
                size: Size::B,
                m,
                n,
            },
            0xD => Extu {
                size: Size::W,
                m,
                n,
            },
            0xE => Exts {
                size: Size::B,
                m,
                n,
            },
            _ => Exts {
                size: Size::W,
                m,
                n,
            },
        },
        0x7 => AddImm { imm: lo8 as i8, n },
        0x8 => {
            let bit = (op & 7) as u8;
            let reg = m4(op);
            match n {
                0x0 => MovStoreDisp {
                    size: Size::B,
                    m: 0,
                    disp: d4,
                    n: reg,
                },
                0x1 => MovStoreDisp {
                    size: Size::W,
                    m: 0,
                    disp: d4 * 2,
                    n: reg,
                },
                0x3 => JsrNTbr {
                    disp: lo8 as u16 * 4,
                },
                0x4 => MovLoadDisp {
                    size: Size::B,
                    m: reg,
                    disp: d4,
                    n: 0,
                },
                0x5 => MovLoadDisp {
                    size: Size::W,
                    m: reg,
                    disp: d4 * 2,
                    n: 0,
                },
                0x6 if op & 8 == 0 => Bclr { bit, n: reg },
                0x6 => Bset { bit, n: reg },
                0x7 if op & 8 == 0 => Bst { bit, n: reg },
                0x7 => Bld { bit, n: reg },
                0x8 => CmpEqImm { imm: lo8 as i8 },
                0x9 => Bt {
                    disp: (lo8 as i8 as i16) * 2,
                },
                0xB => Bf {
                    disp: (lo8 as i8 as i16) * 2,
                },
                0xD => Bts {
                    disp: (lo8 as i8 as i16) * 2,
                },
                0xF => Bfs {
                    disp: (lo8 as i8 as i16) * 2,
                },
                _ => Illegal,
            }
        }
        0x9 => MovWPc {
            disp: lo8 as u16 * 2,
            n,
        },
        0xA => Bra { disp: sext12(op) },
        0xB => Bsr { disp: sext12(op) },
        0xC => {
            let d = lo8 as u16;
            match n {
                0x0 => MovStoreGbr {
                    size: Size::B,
                    disp: d,
                },
                0x1 => MovStoreGbr {
                    size: Size::W,
                    disp: d * 2,
                },
                0x2 => MovStoreGbr {
                    size: Size::L,
                    disp: d * 4,
                },
                0x3 => Trapa { imm: lo8 },
                0x4 => MovLoadGbr {
                    size: Size::B,
                    disp: d,
                },
                0x5 => MovLoadGbr {
                    size: Size::W,
                    disp: d * 2,
                },
                0x6 => MovLoadGbr {
                    size: Size::L,
                    disp: d * 4,
                },
                0x7 => Mova { disp: d * 4 },
                0x8 => TstImm { imm: lo8 },
                0x9 => AndImm { imm: lo8 },
                0xA => XorImm { imm: lo8 },
                0xB => OrImm { imm: lo8 },
                0xC => TstB { imm: lo8 },
                0xD => AndB { imm: lo8 },
                0xE => XorB { imm: lo8 },
                _ => OrB { imm: lo8 },
            }
        }
        0xD => MovLPc {
            disp: lo8 as u16 * 4,
            n,
        },
        0xE => MovImm { imm: lo8 as i8, n },
        _ => decode_fpu(op, n, m),
    }
}

fn sext12(op: u16) -> i16 {
    (((op & 0xFFF) << 4) as i16 >> 4) * 2
}

fn decode4(op: u16, n: R, m: R) -> Insn {
    use Insn::*;
    match op & 15 {
        0xC => return Shad { m, n },
        0xD => return Shld { m, n },
        0xF => return MacW { m, n },
        _ => {}
    }
    match op & 0xFF {
        0x00 => Shll { n },
        0x01 => Shlr { n },
        0x02 => StsL { reg: Sys::Mach, n },
        0x03 => StcL { reg: Ctrl::Sr, n },
        0x04 => Rotl { n },
        0x05 => Rotr { n },
        0x06 => LdsL {
            reg: Sys::Mach,
            m: n,
        },
        0x07 => LdcL {
            reg: Ctrl::Sr,
            m: n,
        },
        0x08 => ShllN { bits: 2, n },
        0x09 => ShlrN { bits: 2, n },
        0x0A => Lds {
            reg: Sys::Mach,
            m: n,
        },
        0x0B => Jsr { m: n },
        0x0E => Ldc {
            reg: Ctrl::Sr,
            m: n,
        },
        0x10 => Dt { n },
        0x11 => CmpPz { n },
        0x12 => StsL { reg: Sys::Macl, n },
        0x13 => StcL { reg: Ctrl::Gbr, n },
        0x15 => CmpPl { n },
        0x16 => LdsL {
            reg: Sys::Macl,
            m: n,
        },
        0x17 => LdcL {
            reg: Ctrl::Gbr,
            m: n,
        },
        0x18 => ShllN { bits: 8, n },
        0x19 => ShlrN { bits: 8, n },
        0x1A => Lds {
            reg: Sys::Macl,
            m: n,
        },
        0x1B => Tas { n },
        0x1E => Ldc {
            reg: Ctrl::Gbr,
            m: n,
        },
        0x20 => Shal { n },
        0x21 => Shar { n },
        0x22 => StsL { reg: Sys::Pr, n },
        0x23 => StcL { reg: Ctrl::Vbr, n },
        0x24 => Rotcl { n },
        0x25 => Rotcr { n },
        0x26 => LdsL { reg: Sys::Pr, m: n },
        0x27 => LdcL {
            reg: Ctrl::Vbr,
            m: n,
        },
        0x28 => ShllN { bits: 16, n },
        0x29 => ShlrN { bits: 16, n },
        0x2A => Lds { reg: Sys::Pr, m: n },
        0x2B => Jmp { m: n },
        0x2E => Ldc {
            reg: Ctrl::Vbr,
            m: n,
        },
        0x4A => Ldc {
            reg: Ctrl::Tbr,
            m: n,
        },
        0x4B => JsrN { m: n },
        0x52 => StsL { reg: Sys::Fpul, n },
        0x56 => LdsL {
            reg: Sys::Fpul,
            m: n,
        },
        0x5A => Lds {
            reg: Sys::Fpul,
            m: n,
        },
        0x62 => StsL { reg: Sys::Fpscr, n },
        0x66 => LdsL {
            reg: Sys::Fpscr,
            m: n,
        },
        0x6A => Lds {
            reg: Sys::Fpscr,
            m: n,
        },
        0x80 => Mulr { n },
        0x81 => Clipu { size: Size::B, n },
        0x84 => Divu { n },
        0x85 => Clipu { size: Size::W, n },
        0x8B => MovR0StoreInc { size: Size::B, n },
        0x91 => Clips { size: Size::B, n },
        0x94 => Divs { n },
        0x95 => Clips { size: Size::W, n },
        0x9B => MovR0StoreInc { size: Size::W, n },
        0xAB => MovR0StoreInc { size: Size::L, n },
        0xCB => MovR0LoadDec {
            size: Size::B,
            m: n,
        },
        0xDB => MovR0LoadDec {
            size: Size::W,
            m: n,
        },
        0xEB => MovR0LoadDec {
            size: Size::L,
            m: n,
        },
        0xE1 => Stbank { n },
        0xE5 => Ldbank { m: n },
        0xF0 => MovmuPush { m: n },
        0xF1 => MovmlPush { m: n },
        0xF4 => MovmuPop { n },
        0xF5 => MovmlPop { n },
        _ => Illegal,
    }
}

fn decode_fpu(op: u16, n: R, m: R) -> Insn {
    use Insn::*;
    match op & 15 {
        0x0 => Fadd { m, n },
        0x1 => Fsub { m, n },
        0x2 => Fmul { m, n },
        0x3 => Fdiv { m, n },
        0x4 => FcmpEq { m, n },
        0x5 => FcmpGt { m, n },
        0x6 => FmovLoadR0 { m, n },
        0x7 => FmovStoreR0 { m, n },
        0x8 => FmovLoad { m, n },
        0x9 => FmovLoadInc { m, n },
        0xA => FmovStore { m, n },
        0xB => FmovStoreDec { m, n },
        0xC => Fmov { m, n },
        0xE => Fmac { m, n },
        0xD => match m {
            0x0 => Fsts { n },
            0x1 => Flds { m: n },
            0x2 => Float { n },
            0x3 => Ftrc { m: n },
            0x4 => Fneg { n },
            0x5 => Fabs { n },
            0x6 => Fsqrt { n },
            0x8 => Fldi0 { n },
            0x9 => Fldi1 { n },
            0xA if n & 1 == 0 => Fcnvsd { n },
            0xB if n & 1 == 0 => Fcnvds { m: n },
            0xF if n == 3 => Fschg,
            _ => Illegal,
        },
        _ => Illegal,
    }
}

/// Decodes a 32-bit instruction from its two words. `first` must decode to [`Insn::Ext32`].
pub fn decode32(first: u16, second: u16) -> Insn {
    use Insn::*;
    let n = n8(first);
    let m = m4(first);
    let disp = second & 0xFFF;
    match (first >> 12, first & 15) {
        (0x0, 0x0) => Movi20 {
            imm: sext20(((first as u32 & 0xF0) << 12) | second as u32),
            n,
        },
        (0x0, 0x1) => Movi20 {
            imm: sext20(((first as u32 & 0xF0) << 12) | second as u32) << 8,
            n,
        },
        (0x3, 0x1) => match second >> 12 {
            0x0 => MovStoreDisp12 {
                size: Size::B,
                m,
                disp,
                n,
            },
            0x1 => MovStoreDisp12 {
                size: Size::W,
                m,
                disp: disp * 2,
                n,
            },
            0x2 => MovStoreDisp12 {
                size: Size::L,
                m,
                disp: disp * 4,
                n,
            },
            0x3 => FmovStoreDisp12 { m, disp, n },
            0x4 => MovLoadDisp12 {
                size: Size::B,
                m,
                disp,
                n,
            },
            0x5 => MovLoadDisp12 {
                size: Size::W,
                m,
                disp: disp * 2,
                n,
            },
            0x6 => MovLoadDisp12 {
                size: Size::L,
                m,
                disp: disp * 4,
                n,
            },
            0x7 => FmovLoadDisp12 { m, disp, n },
            0x8 => MovuLoadDisp12 {
                size: Size::B,
                m,
                disp,
                n,
            },
            0x9 => MovuLoadDisp12 {
                size: Size::W,
                m,
                disp: disp * 2,
                n,
            },
            _ => Illegal,
        },
        (0x3, 0x9) if first & 0x80 == 0 => {
            let op = match second >> 12 {
                0x0 => BitOp::Bclr,
                0x1 => BitOp::Bset,
                0x2 => BitOp::Bst,
                0x3 => BitOp::Bld,
                0x4 => BitOp::Band,
                0x5 => BitOp::Bor,
                0x6 => BitOp::Bxor,
                0xB => BitOp::Bldnot,
                0xC => BitOp::Bandnot,
                0xD => BitOp::Bornot,
                _ => return Illegal,
            };
            BitMem {
                op,
                bit: ((first >> 4) & 7) as u8,
                disp,
                n,
            }
        }
        _ => Illegal,
    }
}

/// MOVI20/MOVI20S: the 20-bit immediate is sign-extended (for MOVI20S before the shift by 8).
fn sext20(v: u32) -> i32 {
    ((v << 12) as i32) >> 12
}

/// A table of all decoded first words.
pub struct Decoder {
    table: Box<[Insn]>,
}

impl Decoder {
    /// The shared table, built on first use.
    pub fn get() -> &'static Decoder {
        static TABLE: OnceLock<Decoder> = OnceLock::new();
        TABLE.get_or_init(|| Decoder {
            table: (0..=u16::MAX).map(decode).collect(),
        })
    }

    /// The decoded first word.
    #[inline]
    pub fn first(&self, op: u16) -> Insn {
        self.table[op as usize]
    }
}

impl fmt::Display for Insn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use Insn::*;
        match *self {
            MovImm { imm, n } => write!(f, "mov #{imm},r{n}"),
            MovWPc { disp, n } => write!(f, "mov.w @({disp},pc),r{n}"),
            MovLPc { disp, n } => write!(f, "mov.l @({disp},pc),r{n}"),
            Mov { m, n } => write!(f, "mov r{m},r{n}"),
            MovStore { size, m, n } => write!(f, "mov.{} r{m},@r{n}", size.suffix()),
            MovLoad { size, m, n } => write!(f, "mov.{} @r{m},r{n}", size.suffix()),
            MovStoreDec { size, m, n } => write!(f, "mov.{} r{m},@-r{n}", size.suffix()),
            MovLoadInc { size, m, n } => write!(f, "mov.{} @r{m}+,r{n}", size.suffix()),
            MovStoreDisp { size, m, disp, n } => {
                write!(f, "mov.{} r{m},@({disp},r{n})", size.suffix())
            }
            MovLoadDisp { size, m, disp, n } => {
                write!(f, "mov.{} @({disp},r{m}),r{n}", size.suffix())
            }
            MovStoreR0 { size, m, n } => write!(f, "mov.{} r{m},@(r0,r{n})", size.suffix()),
            MovLoadR0 { size, m, n } => write!(f, "mov.{} @(r0,r{m}),r{n}", size.suffix()),
            MovStoreGbr { size, disp } => write!(f, "mov.{} r0,@({disp},gbr)", size.suffix()),
            MovLoadGbr { size, disp } => write!(f, "mov.{} @({disp},gbr),r0", size.suffix()),
            MovR0StoreInc { size, n } => write!(f, "mov.{} r0,@r{n}+", size.suffix()),
            MovR0LoadDec { size, m } => write!(f, "mov.{} @-r{m},r0", size.suffix()),
            Mova { disp } => write!(f, "mova @({disp},pc),r0"),
            MovmlPush { m } => write!(f, "movml.l r{m},@-r15"),
            MovmlPop { n } => write!(f, "movml.l @r15+,r{n}"),
            MovmuPush { m } => write!(f, "movmu.l r{m},@-r15"),
            MovmuPop { n } => write!(f, "movmu.l @r15+,r{n}"),
            Movrt { n } => write!(f, "movrt r{n}"),
            Movt { n } => write!(f, "movt r{n}"),
            Nott => write!(f, "nott"),
            Pref { n } => write!(f, "pref @r{n}"),
            SwapB { m, n } => write!(f, "swap.b r{m},r{n}"),
            SwapW { m, n } => write!(f, "swap.w r{m},r{n}"),
            Xtrct { m, n } => write!(f, "xtrct r{m},r{n}"),
            Add { m, n } => write!(f, "add r{m},r{n}"),
            AddImm { imm, n } => write!(f, "add #{imm},r{n}"),
            Addc { m, n } => write!(f, "addc r{m},r{n}"),
            Addv { m, n } => write!(f, "addv r{m},r{n}"),
            CmpEqImm { imm } => write!(f, "cmp/eq #{imm},r0"),
            Cmp { cond, m, n } => {
                let c = match cond {
                    self::Cmp::Eq => "eq",
                    self::Cmp::Hs => "hs",
                    self::Cmp::Ge => "ge",
                    self::Cmp::Hi => "hi",
                    self::Cmp::Gt => "gt",
                };
                write!(f, "cmp/{c} r{m},r{n}")
            }
            CmpPl { n } => write!(f, "cmp/pl r{n}"),
            CmpPz { n } => write!(f, "cmp/pz r{n}"),
            CmpStr { m, n } => write!(f, "cmp/str r{m},r{n}"),
            Clips { size, n } => write!(f, "clips.{} r{n}", size.suffix()),
            Clipu { size, n } => write!(f, "clipu.{} r{n}", size.suffix()),
            Div1 { m, n } => write!(f, "div1 r{m},r{n}"),
            Div0s { m, n } => write!(f, "div0s r{m},r{n}"),
            Div0u => write!(f, "div0u"),
            Divs { n } => write!(f, "divs r0,r{n}"),
            Divu { n } => write!(f, "divu r0,r{n}"),
            DmulsL { m, n } => write!(f, "dmuls.l r{m},r{n}"),
            DmuluL { m, n } => write!(f, "dmulu.l r{m},r{n}"),
            Dt { n } => write!(f, "dt r{n}"),
            Exts { size, m, n } => write!(f, "exts.{} r{m},r{n}", size.suffix()),
            Extu { size, m, n } => write!(f, "extu.{} r{m},r{n}", size.suffix()),
            MacL { m, n } => write!(f, "mac.l @r{m}+,@r{n}+"),
            MacW { m, n } => write!(f, "mac.w @r{m}+,@r{n}+"),
            MulL { m, n } => write!(f, "mul.l r{m},r{n}"),
            Mulr { n } => write!(f, "mulr r0,r{n}"),
            MulsW { m, n } => write!(f, "muls.w r{m},r{n}"),
            MuluW { m, n } => write!(f, "mulu.w r{m},r{n}"),
            Neg { m, n } => write!(f, "neg r{m},r{n}"),
            Negc { m, n } => write!(f, "negc r{m},r{n}"),
            Sub { m, n } => write!(f, "sub r{m},r{n}"),
            Subc { m, n } => write!(f, "subc r{m},r{n}"),
            Subv { m, n } => write!(f, "subv r{m},r{n}"),
            And { m, n } => write!(f, "and r{m},r{n}"),
            AndImm { imm } => write!(f, "and #{imm},r0"),
            AndB { imm } => write!(f, "and.b #{imm},@(r0,gbr)"),
            Not { m, n } => write!(f, "not r{m},r{n}"),
            Or { m, n } => write!(f, "or r{m},r{n}"),
            OrImm { imm } => write!(f, "or #{imm},r0"),
            OrB { imm } => write!(f, "or.b #{imm},@(r0,gbr)"),
            Tas { n } => write!(f, "tas.b @r{n}"),
            Tst { m, n } => write!(f, "tst r{m},r{n}"),
            TstImm { imm } => write!(f, "tst #{imm},r0"),
            TstB { imm } => write!(f, "tst.b #{imm},@(r0,gbr)"),
            Xor { m, n } => write!(f, "xor r{m},r{n}"),
            XorImm { imm } => write!(f, "xor #{imm},r0"),
            XorB { imm } => write!(f, "xor.b #{imm},@(r0,gbr)"),
            Rotl { n } => write!(f, "rotl r{n}"),
            Rotr { n } => write!(f, "rotr r{n}"),
            Rotcl { n } => write!(f, "rotcl r{n}"),
            Rotcr { n } => write!(f, "rotcr r{n}"),
            Shad { m, n } => write!(f, "shad r{m},r{n}"),
            Shal { n } => write!(f, "shal r{n}"),
            Shar { n } => write!(f, "shar r{n}"),
            Shld { m, n } => write!(f, "shld r{m},r{n}"),
            Shll { n } => write!(f, "shll r{n}"),
            Shlr { n } => write!(f, "shlr r{n}"),
            ShllN { bits, n } => write!(f, "shll{bits} r{n}"),
            ShlrN { bits, n } => write!(f, "shlr{bits} r{n}"),
            Bf { disp } => write!(f, "bf {disp:+}"),
            Bfs { disp } => write!(f, "bf/s {disp:+}"),
            Bt { disp } => write!(f, "bt {disp:+}"),
            Bts { disp } => write!(f, "bt/s {disp:+}"),
            Bra { disp } => write!(f, "bra {disp:+}"),
            Braf { m } => write!(f, "braf r{m}"),
            Bsr { disp } => write!(f, "bsr {disp:+}"),
            Bsrf { m } => write!(f, "bsrf r{m}"),
            Jmp { m } => write!(f, "jmp @r{m}"),
            Jsr { m } => write!(f, "jsr @r{m}"),
            JsrN { m } => write!(f, "jsr/n @r{m}"),
            JsrNTbr { disp } => write!(f, "jsr/n @@({disp},tbr)"),
            Rts => write!(f, "rts"),
            RtsN => write!(f, "rts/n"),
            RtvN { m } => write!(f, "rtv/n r{m}"),
            Clrt => write!(f, "clrt"),
            Clrmac => write!(f, "clrmac"),
            Ldbank { m } => write!(f, "ldbank @r{m},r0"),
            Ldc { reg, m } => write!(f, "ldc r{m},{}", ctrl(reg)),
            LdcL { reg, m } => write!(f, "ldc.l @r{m}+,{}", ctrl(reg)),
            Lds { reg, m } => write!(f, "lds r{m},{}", sys(reg)),
            LdsL { reg, m } => write!(f, "lds.l @r{m}+,{}", sys(reg)),
            Nop => write!(f, "nop"),
            Resbank => write!(f, "resbank"),
            Rte => write!(f, "rte"),
            Sett => write!(f, "sett"),
            Sleep => write!(f, "sleep"),
            Stbank { n } => write!(f, "stbank r0,@r{n}"),
            Stc { reg, n } => write!(f, "stc {},r{n}", ctrl(reg)),
            StcL { reg, n } => write!(f, "stc.l {},@-r{n}", ctrl(reg)),
            Sts { reg, n } => write!(f, "sts {},r{n}", sys(reg)),
            StsL { reg, n } => write!(f, "sts.l {},@-r{n}", sys(reg)),
            Trapa { imm } => write!(f, "trapa #{imm}"),
            Bclr { bit, n } => write!(f, "bclr #{bit},r{n}"),
            Bset { bit, n } => write!(f, "bset #{bit},r{n}"),
            Bld { bit, n } => write!(f, "bld #{bit},r{n}"),
            Bst { bit, n } => write!(f, "bst #{bit},r{n}"),
            Fabs { n } => write!(f, "fabs fr{n}"),
            Fadd { m, n } => write!(f, "fadd fr{m},fr{n}"),
            Fsub { m, n } => write!(f, "fsub fr{m},fr{n}"),
            Fmul { m, n } => write!(f, "fmul fr{m},fr{n}"),
            Fdiv { m, n } => write!(f, "fdiv fr{m},fr{n}"),
            FcmpEq { m, n } => write!(f, "fcmp/eq fr{m},fr{n}"),
            FcmpGt { m, n } => write!(f, "fcmp/gt fr{m},fr{n}"),
            Fcnvds { m } => write!(f, "fcnvds dr{m},fpul"),
            Fcnvsd { n } => write!(f, "fcnvsd fpul,dr{n}"),
            Fldi0 { n } => write!(f, "fldi0 fr{n}"),
            Fldi1 { n } => write!(f, "fldi1 fr{n}"),
            Flds { m } => write!(f, "flds fr{m},fpul"),
            Fsts { n } => write!(f, "fsts fpul,fr{n}"),
            Float { n } => write!(f, "float fpul,fr{n}"),
            Ftrc { m } => write!(f, "ftrc fr{m},fpul"),
            Fmac { m, n } => write!(f, "fmac fr0,fr{m},fr{n}"),
            Fneg { n } => write!(f, "fneg fr{n}"),
            Fsqrt { n } => write!(f, "fsqrt fr{n}"),
            Fschg => write!(f, "fschg"),
            Fmov { m, n } => write!(f, "fmov fr{m},fr{n}"),
            FmovLoad { m, n } => write!(f, "fmov @r{m},fr{n}"),
            FmovLoadInc { m, n } => write!(f, "fmov @r{m}+,fr{n}"),
            FmovLoadR0 { m, n } => write!(f, "fmov @(r0,r{m}),fr{n}"),
            FmovStore { m, n } => write!(f, "fmov fr{m},@r{n}"),
            FmovStoreDec { m, n } => write!(f, "fmov fr{m},@-r{n}"),
            FmovStoreR0 { m, n } => write!(f, "fmov fr{m},@(r0,r{n})"),
            Ext32 => write!(f, "(32-bit)"),
            Movi20 { imm, n } => write!(f, "movi20 #{imm},r{n}"),
            MovStoreDisp12 { size, m, disp, n } => {
                write!(f, "mov.{} r{m},@({disp},r{n})", size.suffix())
            }
            MovLoadDisp12 { size, m, disp, n } => {
                write!(f, "mov.{} @({disp},r{m}),r{n}", size.suffix())
            }
            MovuLoadDisp12 { size, m, disp, n } => {
                write!(f, "movu.{} @({disp},r{m}),r{n}", size.suffix())
            }
            FmovStoreDisp12 { m, disp, n } => write!(f, "fmov fr{m},@({disp}*s,r{n})"),
            FmovLoadDisp12 { m, disp, n } => write!(f, "fmov @({disp}*s,r{m}),fr{n}"),
            BitMem { op, bit, disp, n } => {
                let name = match op {
                    BitOp::Bclr => "bclr",
                    BitOp::Bset => "bset",
                    BitOp::Bst => "bst",
                    BitOp::Bld => "bld",
                    BitOp::Band => "band",
                    BitOp::Bor => "bor",
                    BitOp::Bxor => "bxor",
                    BitOp::Bldnot => "bldnot",
                    BitOp::Bandnot => "bandnot",
                    BitOp::Bornot => "bornot",
                };
                write!(f, "{name}.b #{bit},@({disp},r{n})")
            }
            Illegal => write!(f, ".word ?"),
        }
    }
}

fn ctrl(c: Ctrl) -> &'static str {
    match c {
        Ctrl::Sr => "sr",
        Ctrl::Gbr => "gbr",
        Ctrl::Vbr => "vbr",
        Ctrl::Tbr => "tbr",
    }
}

fn sys(s: Sys) -> &'static str {
    match s {
        Sys::Mach => "mach",
        Sys::Macl => "macl",
        Sys::Pr => "pr",
        Sys::Fpul => "fpul",
        Sys::Fpscr => "fpscr",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_examples() {
        assert_eq!(decode(0xE37F), Insn::MovImm { imm: 127, n: 3 });
        assert_eq!(decode(0x006B), Insn::RtsN);
        assert_eq!(decode(0x434B), Insn::JsrN { m: 3 });
        assert_eq!(decode(0x0009), Insn::Nop);
        assert_eq!(decode(0xAFFE), Insn::Bra { disp: -4 });
        assert_eq!(decode(0x8BF4), Insn::Bf { disp: -24 });
        assert_eq!(decode(0x8BF4).text_at(0x0C08_0000), "bf 0xc07ffec");
        assert_eq!(decode(0xD312).text_at(0x0C08_0822), "mov.l 0xc08086c,r3");
        assert_eq!(decode(0x9001).text_at(0x0C08_0822), "mov.w 0xc080828,r0");
        assert_eq!(decode(0x0009).text_at(0), "nop");
        assert_eq!(decode(0xF3FD), Insn::Fschg);
        assert_eq!(decode(0x8678), Insn::Bset { bit: 0, n: 7 });
    }

    #[test]
    fn decodes_32_bit() {
        // movi20 #-53248,r8 (0x08F0 0x3000) and movi20s #65792,r1 (0x0101 0x0101).
        assert_eq!(decode(0x08F0), Insn::Ext32);
        assert_eq!(decode32(0x08F0, 0x3000), Insn::Movi20 { imm: -53248, n: 8 });
        assert_eq!(decode32(0x0101, 0x0101), Insn::Movi20 { imm: 65792, n: 1 });
        // movu.w @(0,r3),r3 (0x3331 0x9000)
        assert_eq!(
            decode32(0x3331, 0x9000),
            Insn::MovuLoadDisp12 {
                size: Size::W,
                m: 3,
                disp: 0,
                n: 3
            }
        );
        // bset.b #2,@(4,r5) (0x3529 0x1004)
        assert_eq!(
            decode32(0x3529, 0x1004),
            Insn::BitMem {
                op: BitOp::Bset,
                bit: 2,
                disp: 4,
                n: 5
            }
        );
    }

    #[test]
    fn every_word_decodes_without_panicking() {
        let d = Decoder::get();
        let defined = (0..=u16::MAX)
            .filter(|&op| d.first(op) != Insn::Illegal)
            .count();
        assert!(defined > 40_000, "{defined}");
    }
}
