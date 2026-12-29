//! What the drums cost the SP-404's processor, in estimated cycles (`docs/plans/drums-performance.md`). The emulator
//! counts instructions; this follows the ones it executes, 1.07's and ours, through a model of the SH-2A's two-way
//! pipeline and FPU (software manual REJ09B0051, section 8, table 8.1) and of the SH7263's two 8 KB caches (hardware
//! manual, section 8), with the SDRAM's time as a parameter. An estimate, not a measurement: the model leaves out the
//! fetch unit's own waits, DMA on the bus and SDRAM refresh.
//!
//! By hand, since the scenarios take a while (they run in parallel):
//! `cargo test --release -p four0four-next-machine --test drums_cycles -- --ignored --nocapture`
//! with the cross compiler on PATH, or `FIRMWARE_BUILD` (see `common`), and `DRUMS_NM`: a file with what `nm` says of
//! that build's `firmware/src/firmware/drums/drums.elf`.

use std::collections::BTreeMap;

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{display, format_card, power_on, stock_import, tap, wait};
use four0four_next_machine::panel::{Button, button};
use four0four_next_machine::wav;
use sh2a::Bus;
use sh2a::decode::{Ctrl, Decoder, Insn, Size, Sys, decode32};

mod common;
use common::build;

/// Cycles from one block of 32 frames to the next: 200 MHz × 32 / 44,100.
const BLOCK: f64 = 200e6 * 32.0 / 44_100.0;
/// The drums' slot of the extension's memory (browser/host.c).
const SLOT: std::ops::Range<u32> = 0x0CE3_DC54..0x0CE5_8454;
/// What drums.ld puts in the on-chip RAM.
const FAST: std::ops::Range<u32> = 0xFFF8_4000..0xFFF9_0000;
const DMA1_END: u32 = 0x0C08_985C;

/// Cycles (Iφ) a line takes to come from the SDRAM, best, likely and worst: 9, 12 and 16 bus clocks of 3.
const MISS: [u64; 3] = [27, 36, 48];
/// The likely one's place in it.
const LIKELY: usize = 1;
/// A dirty line on its way out holds the bus this long, in the background.
const WRITE_BACK: u64 = 27;
/// A read or write of the WSP or an on-chip peripheral.
const UNCACHED: u64 = 30;

// ---------------------------------------------------------------- caches

#[derive(Clone)]
struct Cache {
    /// Four ways of 128 lines, most recently used first: tag × 2 + dirty, or none.
    sets: Vec<[u32; 4]>,
    misses: u64,
}

impl Cache {
    fn new() -> Cache {
        Cache {
            sets: vec![[u32::MAX; 4]; 128],
            misses: 0,
        }
    }
    /// Looks a byte's line up and brings it in. (missed, a dirty line left).
    fn access(&mut self, addr: u32, write: bool) -> (bool, bool) {
        let line = (addr & 0x1FFF_FFFF) >> 4;
        let set = &mut self.sets[(line & 127) as usize];
        let (w, hit) = match set.iter().position(|&e| e != u32::MAX && e >> 1 == line) {
            Some(w) => (w, true),
            None => (3, false),
        };
        let old = set[w];
        set.copy_within(0..w, 1);
        set[0] = line << 1 | (hit && old & 1 == 1 || write) as u32;
        self.misses += !hit as u64;
        (!hit, !hit && old != u32::MAX && old & 1 == 1)
    }
}

// ---------------------------------------------------------------- instructions

const FR: usize = 16;
const T: usize = 32;
const FPUL: usize = 33;
const MAC: usize = 34;
const PR: usize = 35;
const FPSCR: usize = 36;

const MEM: u8 = 1;
const FARITH: u8 = 2;
const FLS: u8 = 4;
const SHIFT: u8 = 8;
const BRANCH: u8 = 16;
const MUL: u8 = 32;
const DIV: u8 = 64;

/// What an instruction needs and gives: registers read; registers written, each with its latency; pipelines; how
/// long it keeps the next instruction from starting (1: another may start with it).
#[derive(Clone, Default)]
struct Op {
    src: Vec<usize>,
    dst: Vec<(usize, u64)>,
    pipes: u8,
    states: u64,
}

fn op(src: &[usize], dst: &[(usize, u64)], pipes: u8, states: u64) -> Op {
    Op {
        src: src.to_vec(),
        dst: dst.to_vec(),
        pipes,
        states,
    }
}

fn sys(r: Sys) -> usize {
    match r {
        Sys::Mach | Sys::Macl => MAC,
        Sys::Pr => PR,
        Sys::Fpul => FPUL,
        Sys::Fpscr => FPSCR,
    }
}

/// Table 8.1, for what the compilers of 1.07 and of ours write. Branches' states are for a branch not taken.
fn describe(i: Insn) -> Op {
    use Insn::*;
    let r = |x: u8| x as usize;
    let f = |x: u8| x as usize + FR;
    match i {
        MovImm { n, .. } | Movi20 { n, .. } => op(&[], &[(r(n), 1)], 0, 1),
        Mov { m, n } => op(&[r(m)], &[(r(n), 0)], 0, 1),
        Mova { .. } => op(&[], &[(0, 1)], 0, 1),
        MovWPc { n, .. } | MovLPc { n, .. } => op(&[], &[(r(n), 2)], MEM, 1),
        MovLoad { m, n, .. } => op(&[r(m)], &[(r(n), 2)], MEM, 1),
        MovLoadInc { m, n, .. } => op(&[r(m)], &[(r(m), 1), (r(n), 2)], MEM, 1),
        MovLoadDisp { size, m, n, .. } => op(
            &[r(m)],
            &[(if size == Size::L { r(n) } else { 0 }, 2)],
            MEM,
            1,
        ),
        MovLoadDisp12 { m, n, .. } | MovuLoadDisp12 { m, n, .. } => {
            op(&[r(m)], &[(r(n), 2)], MEM, 1)
        }
        MovLoadR0 { m, n, .. } => op(&[r(m), 0], &[(r(n), 2)], MEM, 1),
        MovLoadGbr { .. } => op(&[], &[(0, 2)], MEM, 1),
        MovStore { m, n, .. } | MovStoreDisp { m, n, .. } | MovStoreDisp12 { m, n, .. } => {
            op(&[r(m), r(n)], &[], MEM, 1)
        }
        MovStoreDec { m, n, .. } => op(&[r(m), r(n)], &[(r(n), 1)], MEM, 1),
        MovStoreR0 { m, n, .. } => op(&[r(m), r(n), 0], &[], MEM, 1),
        MovStoreGbr { .. } => op(&[0], &[], MEM, 1),
        MovmlPop { n } | MovmuPop { n } => {
            let k = if matches!(i, MovmlPop { .. }) {
                n as u64 + 1
            } else {
                16 - n as u64
            };
            op(&[15], &[(15, 1)], MEM, k)
        }
        MovmlPush { m } | MovmuPush { m } => {
            let k = if matches!(i, MovmlPush { .. }) {
                m as u64 + 1
            } else {
                16 - m as u64
            };
            op(&[15], &[(15, 1)], MEM, k)
        }
        Movt { n } | Movrt { n } => op(&[T], &[(r(n), 1)], 0, 1),
        Add { m, n }
        | Sub { m, n }
        | And { m, n }
        | Or { m, n }
        | Xor { m, n }
        | Xtrct { m, n } => op(&[r(m), r(n)], &[(r(n), 1)], 0, 1),
        AddImm { n, .. } => op(&[r(n)], &[(r(n), 1)], 0, 1),
        AndImm { .. } | OrImm { .. } | XorImm { .. } => op(&[0], &[(0, 1)], 0, 1),
        Addc { m, n }
        | Subc { m, n }
        | Negc { m, n }
        | Div1 { m, n }
        | Addv { m, n }
        | Subv { m, n } => op(&[r(m), r(n), T], &[(r(n), 1), (T, 1)], 0, 1),
        Neg { m, n }
        | Not { m, n }
        | SwapB { m, n }
        | SwapW { m, n }
        | Exts { m, n, .. }
        | Extu { m, n, .. } => op(&[r(m)], &[(r(n), 1)], 0, 1),
        Cmp { m, n, .. } | CmpStr { m, n } | Tst { m, n } | Div0s { m, n } => {
            op(&[r(m), r(n)], &[(T, 1)], 0, 1)
        }
        CmpEqImm { .. } | TstImm { .. } => op(&[0], &[(T, 1)], 0, 1),
        CmpPl { n } | CmpPz { n } => op(&[r(n)], &[(T, 1)], 0, 1),
        Dt { n } => op(&[r(n)], &[(r(n), 1), (T, 1)], 0, 1),
        Sett | Clrt | Div0u | Nott => op(&[], &[(T, 1)], 0, 1),
        Shad { m, n } | Shld { m, n } => op(&[r(m), r(n)], &[(r(n), 1)], SHIFT, 1),
        Shll { n } | Shlr { n } | Shal { n } | Shar { n } | Rotl { n } | Rotr { n } => {
            op(&[r(n)], &[(r(n), 1), (T, 1)], SHIFT, 1)
        }
        Rotcl { n } | Rotcr { n } => op(&[r(n), T], &[(r(n), 1), (T, 1)], SHIFT, 1),
        ShllN { n, .. } | ShlrN { n, .. } => op(&[r(n)], &[(r(n), 1)], SHIFT, 1),
        MulL { m, n } | DmulsL { m, n } | DmuluL { m, n } => op(&[r(m), r(n)], &[(MAC, 3)], MUL, 2),
        MulsW { m, n } | MuluW { m, n } => op(&[r(m), r(n)], &[(MAC, 2)], MUL, 1),
        MacW { m, n } | MacL { m, n } => op(
            &[r(m), r(n)],
            &[(MAC, 5), (r(m), 1), (r(n), 1)],
            MUL | MEM,
            4,
        ),
        Mulr { n } => op(&[0, r(n)], &[(r(n), 4)], MUL, 2),
        Divu { n } | Divs { n } => op(&[0, r(n)], &[(r(n), 35)], 0, 35),
        Bf { .. } | Bt { .. } | Bfs { .. } | Bts { .. } => op(&[T], &[], BRANCH, 1),
        Bra { .. } => op(&[], &[], BRANCH, 2),
        Bsr { .. } => op(&[], &[(PR, 2)], BRANCH, 2),
        Braf { m } | Jmp { m } => op(&[r(m)], &[], BRANCH, 2),
        Bsrf { m } | Jsr { m } => op(&[r(m)], &[(PR, 2)], BRANCH, 2),
        Rts => op(&[PR], &[], BRANCH, 2),
        JsrN { m } | RtvN { m } => op(&[r(m)], &[(PR, 2)], BRANCH, 3),
        RtsN => op(&[PR], &[], BRANCH, 3),
        JsrNTbr { .. } => op(&[], &[(PR, 2)], BRANCH | MEM, 5),
        Lds { reg, m } => {
            let s = sys(reg);
            op(
                &[r(m)],
                &[(s, if s == FPSCR { 4 } else { 1 })],
                if s == PR { 0 } else { MEM },
                1,
            )
        }
        LdsL { reg, m } => {
            let s = sys(reg);
            op(
                &[r(m)],
                &[(s, if s == FPSCR { 4 } else { 2 }), (r(m), 1)],
                MEM,
                1,
            )
        }
        Sts { reg, n } => op(
            &[sys(reg)],
            &[(r(n), if sys(reg) == PR { 1 } else { 2 })],
            MUL,
            1,
        ),
        StsL { reg, n } => op(&[sys(reg), r(n)], &[(r(n), 1)], MEM, 1),
        Ldc { reg, m } => op(&[r(m)], &[], 0, if reg == Ctrl::Sr { 3 } else { 1 }),
        LdcL { reg, m } => op(
            &[r(m)],
            &[(r(m), 1)],
            MEM,
            if reg == Ctrl::Sr { 5 } else { 1 },
        ),
        Stc { reg, n } => op(&[T], &[(r(n), 2)], 0, if reg == Ctrl::Sr { 2 } else { 1 }),
        StcL { n, .. } => op(&[r(n), T], &[(r(n), 1)], MEM, 2),
        Rte => op(&[15], &[], BRANCH | MEM, 6),
        Resbank => op(&[], &[], MEM, 9),
        Trapa { .. } => op(&[], &[], MEM, 5),
        AndB { .. } | OrB { .. } | XorB { .. } | TstB { .. } | Tas { .. } | BitMem { .. } => {
            op(&[0], &[(T, 3)], MEM, 3)
        }
        Fadd { m, n } | Fsub { m, n } | Fmul { m, n } => {
            op(&[f(m), f(n), FPSCR], &[(f(n), 3)], FARITH, 1)
        }
        Fmac { m, n } => op(&[FR, f(m), f(n), FPSCR], &[(f(n), 3)], FARITH, 1),
        Fdiv { m, n } => op(&[f(m), f(n), FPSCR], &[(f(n), 12)], FARITH | DIV, 1),
        Fsqrt { n } => op(&[f(n), FPSCR], &[(f(n), 11)], FARITH | DIV, 1),
        Float { n } => op(&[FPUL, FPSCR], &[(f(n), 3)], FARITH, 1),
        Ftrc { m } => op(&[f(m), FPSCR], &[(FPUL, 3)], FARITH, 1),
        FcmpEq { m, n } | FcmpGt { m, n } => op(&[f(m), f(n), FPSCR], &[(T, 2)], FARITH, 1),
        Fabs { n } | Fneg { n } => op(&[f(n)], &[(f(n), 0)], FLS, 1),
        Fldi0 { n } | Fldi1 { n } => op(&[], &[(f(n), 0)], FLS, 1),
        Fmov { m, n } => op(&[f(m)], &[(f(n), 0)], FLS, 1),
        Flds { m } => op(&[f(m)], &[(FPUL, 0)], FLS, 1),
        Fsts { n } => op(&[FPUL], &[(f(n), 0)], FLS, 1),
        FmovLoad { m, n } | FmovLoadDisp12 { m, n, .. } => op(&[r(m)], &[(f(n), 2)], MEM | FLS, 1),
        FmovLoadInc { m, n } => op(&[r(m)], &[(r(m), 1), (f(n), 2)], MEM | FLS, 1),
        FmovLoadR0 { m, n } => op(&[r(m), 0], &[(f(n), 2)], MEM | FLS, 1),
        FmovStore { m, n } | FmovStoreDisp12 { m, n, .. } => op(&[f(m), r(n)], &[], MEM | FLS, 1),
        FmovStoreDec { m, n } => op(&[f(m), r(n)], &[(r(n), 1)], MEM | FLS, 1),
        FmovStoreR0 { m, n } => op(&[f(m), r(n), 0], &[], MEM | FLS, 1),
        _ => op(&[], &[], 0, 1),
    }
}

/// The memory an instruction is about to touch: address, bytes, whether it writes.
fn touches(i: Insn, pc: u32, r: &[u32; 16], gbr: u32) -> Option<(u32, u32, bool)> {
    use Insn::*;
    let x = |n: u8| r[n as usize];
    let b = Size::bytes;
    Some(match i {
        MovWPc { disp, .. } => (pc + 4 + disp as u32 * 2, 2, false),
        MovLPc { disp, .. } => ((pc & !3) + 4 + disp as u32 * 4, 4, false),
        MovLoad { size, m, .. } | MovLoadInc { size, m, .. } => (x(m), b(size), false),
        MovLoadDisp { size, m, disp, .. } => {
            (x(m).wrapping_add(disp as u32 * b(size)), b(size), false)
        }
        MovLoadR0 { size, m, .. } => (x(m).wrapping_add(r[0]), b(size), false),
        MovLoadDisp12 { size, m, disp, .. } | MovuLoadDisp12 { size, m, disp, .. } => {
            (x(m).wrapping_add(disp as u32 * b(size)), b(size), false)
        }
        MovLoadGbr { size, disp } => (gbr.wrapping_add(disp as u32 * b(size)), b(size), false),
        MovStore { size, n, .. } => (x(n), b(size), true),
        MovStoreDec { size, n, .. } => (x(n).wrapping_sub(b(size)), b(size), true),
        MovStoreDisp { size, n, disp, .. } => {
            (x(n).wrapping_add(disp as u32 * b(size)), b(size), true)
        }
        MovStoreDisp12 { size, n, disp, .. } => {
            (x(n).wrapping_add(disp as u32 * b(size)), b(size), true)
        }
        MovStoreR0 { size, n, .. } => (x(n).wrapping_add(r[0]), b(size), true),
        MovStoreGbr { size, disp } => (gbr.wrapping_add(disp as u32 * b(size)), b(size), true),
        LdsL { m, .. } | LdcL { m, .. } => (x(m), 4, false),
        StsL { n, .. } | StcL { n, .. } => (x(n).wrapping_sub(4), 4, true),
        MovmlPop { .. } | MovmuPop { .. } | Rte => (r[15], 8, false),
        MovmlPush { m } => (
            r[15].wrapping_sub(4 * (m as u32 + 1)),
            4 * (m as u32 + 1),
            true,
        ),
        MovmuPush { m } => (
            r[15].wrapping_sub(4 * (16 - m as u32)),
            4 * (16 - m as u32),
            true,
        ),
        FmovLoad { m, .. } | FmovLoadInc { m, .. } => (x(m), 4, false),
        FmovLoadR0 { m, .. } => (x(m).wrapping_add(r[0]), 4, false),
        FmovStore { n, .. } => (x(n), 4, true),
        FmovStoreDec { n, .. } => (x(n).wrapping_sub(4), 4, true),
        FmovStoreR0 { n, .. } => (x(n).wrapping_add(r[0]), 4, true),
        _ => return None,
    })
}

// ---------------------------------------------------------------- the pipeline

/// `ON_CHIP`: places (hexadecimal, from-to, commas between) to count as if they were in the on-chip RAM, which takes
/// a cycle: what moving them there would gain.
fn on_chip() -> Vec<(u32, u32)> {
    let hex = |s: &str| u32::from_str_radix(s, 16).unwrap();
    std::env::var("ON_CHIP")
        .iter()
        .flat_map(|v| v.split(','))
        .filter_map(|r| r.split_once('-'))
        .map(|(a, b)| (hex(a), hex(b)))
        .collect()
}

#[derive(Clone)]
struct Core {
    miss: u64,
    now: u64,
    /// Instructions started this cycle, and the pipelines they use.
    slots: u8,
    pipes: u8,
    ready: [u64; 37],
    div_free: u64,
    bus_free: u64,
    line: u32,
    on_chip: Vec<(u32, u32)>,
    ic: Cache,
    dc: Cache,
}

impl Core {
    fn new(miss: u64) -> Core {
        Core {
            miss,
            now: 0,
            slots: 0,
            pipes: 0,
            ready: [0; 37],
            div_free: 0,
            bus_free: 0,
            line: u32::MAX,
            on_chip: on_chip(),
            ic: Cache::new(),
            dc: Cache::new(),
        }
    }
    fn inside(&self, a: u32) -> bool {
        (0xFFF8_0000..0xFFF9_0000).contains(&a)
            || self.on_chip.iter().any(|r| (r.0..r.1).contains(&a))
    }
    fn to(&mut self, t: u64) {
        if t > self.now {
            self.now = t;
            self.slots = 0;
            self.pipes = 0;
        }
    }
    fn fill(&mut self, dirty: bool) {
        let start = self.now.max(self.bus_free);
        self.to(start + self.miss);
        self.bus_free = self.now + if dirty { WRITE_BACK } else { 0 };
    }
    fn run(
        &mut self,
        pc: u32,
        o: &Op,
        mem: Option<(u32, u32, bool)>,
        taken: bool,
        plain_cond: bool,
    ) {
        if pc >> 4 != self.line {
            self.line = pc >> 4;
            if !self.inside(pc) && self.ic.access(pc, false).0 {
                self.fill(false);
            }
        }
        let mut t = self.now;
        for &s in &o.src {
            t = t.max(self.ready[s]);
        }
        if o.pipes & DIV != 0 {
            t = t.max(self.div_free);
        }
        if t == self.now && (self.slots == 2 || self.pipes & o.pipes != 0) {
            t += 1;
        }
        self.to(t);
        if let Some((a, size, write)) = mem {
            match a >> 24 {
                0x00..=0x1F if self.inside(a) => {}
                0x00..=0x1F => {
                    for l in (a >> 4)..=((a + size - 1) >> 4) {
                        let (miss, dirty) = self.dc.access(l << 4, write);
                        if miss {
                            self.fill(dirty);
                        }
                    }
                }
                0xFF if a < 0xFFFC_0000 => {}
                _ => self.to(self.now + UNCACHED),
            }
        }
        self.slots += 1;
        self.pipes |= o.pipes;
        for &(d, l) in &o.dst {
            self.ready[d] = self.now + l;
        }
        if o.pipes & DIV != 0 {
            self.div_free = self.now + 10;
        }
        let states = if taken && o.states == 1 {
            if plain_cond { 3 } else { 2 }
        } else {
            o.states
        };
        if states > 1 {
            self.to(self.now + states);
        }
    }
}

// ---------------------------------------------------------------- following a machine

#[derive(Default, Clone)]
struct Tally {
    n: u64,
    sum: u64,
    max: u64,
}
impl Tally {
    fn add(&mut self, x: u64) {
        self.n += 1;
        self.sum += x;
        self.max = self.max.max(x);
    }
}

/// One core model's figures, in cycles.
#[derive(Clone)]
struct Meter {
    core: Core,
    /// This block's: the whole output interrupt, and the drums in it.
    irq: u64,
    drums: u64,
    irqs: Tally,
    drum: Tally,
    /// From the first instruction of the drums' in the interrupt, and to their last: what measure.h times.
    hook: Option<(u64, u64)>,
    /// That without the drums: 1.07's mixer.
    mixer: Tally,
    /// All interrupts, and everything but waiting.
    in_irq: u64,
    busy: u64,
    misses: [u64; 2],
}

struct Follow {
    code: BTreeMap<u32, (Insn, u32, Op)>,
    /// The interrupts being served: whether each is the output block's.
    nest: Vec<bool>,
    meters: Vec<Meter>,
    drum_insns: Tally,
    /// The functions of the drums, by address; this block's cycles in each at the likely SDRAM time, the average's
    /// and the longest block's.
    names: Vec<(u32, String)>,
    now_in: Vec<u64>,
    all_in: Vec<u64>,
    max_in: Vec<u64>,
}

impl Follow {
    fn new() -> Follow {
        let meters = MISS
            .iter()
            .map(|&miss| Meter {
                core: Core::new(miss),
                irq: 0,
                drums: 0,
                irqs: Tally::default(),
                drum: Tally::default(),
                hook: None,
                mixer: Tally::default(),
                in_irq: 0,
                busy: 0,
                misses: [0; 2],
            })
            .collect();
        let names = names();
        let zero = vec![0; names.len()];
        Follow {
            code: BTreeMap::new(),
            nest: vec![],
            meters,
            drum_insns: Tally::default(),
            now_in: zero.clone(),
            all_in: zero.clone(),
            max_in: zero,
            names,
        }
    }

    fn decoded(&mut self, m: &Machine, pc: u32) -> &(Insn, u32, Op) {
        self.code.entry(pc).or_insert_with(|| {
            let w = m.bus.peek(pc, 2).unwrap_or(9) as u16;
            let (i, len) = match Decoder::get().first(w) {
                Insn::Ext32 => (decode32(w, m.bus.peek(pc + 2, 2).unwrap_or(9) as u16), 4),
                i => (i, 2),
            };
            (i, len, describe(i))
        })
    }

    /// One step of the machine, then of the models.
    fn step(&mut self, m: &mut Machine) {
        let (pc, regs, gbr, n, sleeping) = (
            m.cpu.pc,
            m.cpu.r,
            m.cpu.gbr,
            m.cpu.instructions,
            m.cpu.sleeping,
        );
        assert!(m.step().is_none(), "stopped at {pc:08X}");
        let ran = m.cpu.instructions - n;
        if ran == 0 {
            if !sleeping {
                self.nest.push(false); // an interrupt accepted: about ten cycles, registers to a bank
                for t in &mut self.meters {
                    let to = t.core.now + 10;
                    t.core.to(to);
                }
            }
            return;
        }
        if ran > 2 {
            return; // passes of a waiting loop, at once: idle
        }
        if pc == DMA1_END
            && let Some(top) = self.nest.last_mut()
        {
            *top = true;
        }
        let (i, len, o) = self.decoded(m, pc).clone();
        let taken = m.cpu.pc != pc + len && i.modifies_pc() || i.is_delayed_branch() && ran == 2;
        let plain = matches!(i, Insn::Bf { .. } | Insn::Bt { .. });
        let slot = (ran == 2).then(|| self.decoded(m, pc + 2).clone());
        let drums = SLOT.contains(&(pc & 0x1FFF_FFFF)) || FAST.contains(&pc);
        let output = self.nest.contains(&true);
        let mem = touches(i, pc, &regs, gbr);
        let slot_mem = slot.as_ref().and_then(|s| touches(s.0, pc + 2, &regs, gbr));
        let end = matches!(i, Insn::Rte);
        let place = if output && drums {
            self.names.partition_point(|n| n.0 <= pc)
        } else {
            0
        };
        for (k, t) in self.meters.iter_mut().enumerate() {
            let from = t.core.now;
            let misses = [t.core.ic.misses, t.core.dc.misses];
            t.core.run(pc, &o, mem, taken, plain);
            if let Some(s) = &slot {
                t.core.run(pc + 2, &s.2, slot_mem, false, false);
            }
            let spent = t.core.now - from;
            t.busy += spent;
            if !self.nest.is_empty() {
                t.in_irq += spent;
            }
            if output {
                t.irq += spent;
                if drums {
                    t.drums += spent;
                    t.hook = Some((t.hook.map_or(from, |h| h.0), t.core.now));
                    if k == LIKELY && place > 0 {
                        self.now_in[place - 1] += spent;
                    }
                    t.misses[0] += t.core.ic.misses - misses[0];
                    t.misses[1] += t.core.dc.misses - misses[1];
                }
            }
        }
        if output && drums {
            self.drum_insns.sum += ran;
        }
        if end
            && let Some(o) = self.nest.pop()
            && o
        {
            self.drum_insns.n += 1;
            if self.meters[LIKELY].drums > self.meters[LIKELY].drum.max {
                self.max_in.clone_from(&self.now_in);
            }
            for (a, x) in self.all_in.iter_mut().zip(&mut self.now_in) {
                *a += std::mem::take(x);
            }
            for t in &mut self.meters {
                t.irqs.add(t.irq);
                t.drum.add(t.drums);
                if let Some((from, to)) = t.hook.take() {
                    t.mixer.add((to - from).saturating_sub(t.drums));
                }
                (t.irq, t.drums) = (0, 0);
            }
        }
    }
}

/// Follows `m` for `t` and returns a line for each SDRAM time.
fn measure(name: &str, m: &mut Machine, t: u64) -> String {
    let mut f = Follow::new();
    let warm = m.bus.now + ms(5);
    while m.bus.now < warm || !f.nest.is_empty() {
        f.step(m);
    }
    let cores: Vec<Core> = f.meters.iter().map(|x| x.core.clone()).collect();
    let code = std::mem::take(&mut f.code);
    f = Follow::new();
    f.code = code;
    for (x, c) in f.meters.iter_mut().zip(cores) {
        x.core = c;
    }
    let from = m.bus.now;
    while m.bus.now < from + t {
        f.step(m);
    }
    let blocks = (m.bus.now - from) as f64 / BLOCK;
    let pc = |x: f64| 100.0 * x / BLOCK;
    let mut s = format!(
        "{name}: {:.0} blocks, {} instructions of the drums a block, underruns {}\n",
        blocks,
        f.drum_insns.sum / f.drum_insns.n.max(1),
        m.bus.wsp.stats.underruns
    );
    for x in &f.meters {
        s += &format!(
            "  miss {:2}: drums {:4.1} % (max {:4.1}), output interrupt {:4.1} % (max {:4.1}), all interrupts {:4.1} %, all work {:4.1} %, mixer {:4.1} % (max {:4.1}); \
             misses of the drums a block: {} code, {} data\n",
            x.core.miss,
            pc(x.drum.sum as f64 / x.drum.n.max(1) as f64),
            pc(x.drum.max as f64),
            pc(x.irqs.sum as f64 / x.irqs.n.max(1) as f64),
            pc(x.irqs.max as f64),
            pc(x.in_irq as f64 / blocks),
            pc(x.busy as f64 / blocks),
            pc(x.mixer.sum as f64 / x.mixer.n.max(1) as f64),
            pc(x.mixer.max as f64),
            x.misses[0] / x.drum.n.max(1),
            x.misses[1] / x.drum.n.max(1),
        );
    }
    let mut top: Vec<usize> = (0..f.names.len()).filter(|&i| f.max_in[i] > 0).collect();
    top.sort_by_key(|&i| std::cmp::Reverse(f.max_in[i]));
    for i in top.into_iter().take(6) {
        let mean = f.all_in[i] as f64 / f.drum_insns.n.max(1) as f64;
        s += &format!(
            "    {:22} {:4.1} % on average, {:4.1} % of the longest\n",
            f.names[i].1,
            pc(mean),
            pc(f.max_in[i] as f64)
        );
    }
    s
}

/// The functions of the drums, from `DRUMS_NM`: what `nm` says of the build's `drums.elf`. None without it.
fn names() -> Vec<(u32, String)> {
    let Ok(path) = std::env::var("DRUMS_NM") else {
        return vec![];
    };
    let text = std::fs::read_to_string(path).unwrap();
    let mut v: Vec<(u32, String)> = text
        .lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            let (a, t, n) = (w.next()?, w.next()?, w.next()?);
            matches!(t, "t" | "T").then(|| (u32::from_str_radix(a, 16).unwrap(), n.to_string()))
        })
        .collect();
    v.sort();
    v
}

// ---------------------------------------------------------------- scenarios

fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

/// 1.07's Play page with twelve four-second mono samples on bank A, and the extension with its plugins.
fn machine() -> Machine {
    let build = build().expect("the build");
    let mut c = format_card(&build.update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
    build.install(&mut c);
    let mut x = 1u32;
    for i in 0..12 {
        let v: Vec<i16> = (0..44_100 * 4)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 20) as i16 - 2048
            })
            .collect();
        c.write_file(
            &format!("/ROLAND/IMPORT/M{i:02}.WAV"),
            &wav::write(44_100, 1, &v),
        )
        .unwrap();
    }
    let mut m = power_on(&build.update, Some(c), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(3200)).unwrap();
    stock_import(&mut m, b("1")).unwrap();
    wait(&mut m, ms(1500)).unwrap();
    m
}

/// From 1.07's Play page to the drums'.
fn page(m: &mut Machine) {
    m.bus.button(b("FUNC"), true);
    wait(m, ms(100)).unwrap();
    tap(m, b("SUB PAD")).unwrap();
    m.bus.button(b("FUNC"), false);
    wait(m, ms(1500)).unwrap();
    m.bus.knob(0, 600);
    wait(m, ms(500)).unwrap();
    tap(m, b("REC")).unwrap();
    wait(m, ms(500)).unwrap();
}

/// Opens the drums, plays their first pattern, and leaves them playing for 1.07's Play page.
fn drums(m: &mut Machine) {
    page(m);
    // The sections' loops of noise are made meanwhile, with interrupts out for a while at a time: how long, in
    // instructions? The last of them is the cymbal's.
    let (last, from) = (symbol("mem") + 29 * 8, m.bus.now);
    let (mut out, mut most) = (0u32, 0u32);
    while m.bus.peek(last, 4) == Some(0) {
        assert!(m.bus.now < from + ms(10_000), "the loops are not made");
        assert!(m.step().is_none());
        out = if m.cpu.sr >> 4 & 15 == 15 { out + 1 } else { 0 };
        most = most.max(out);
    }
    println!(
        "loops made in {:.1} s, at most {most} instructions with interrupts out",
        (m.bus.now - from) as f64 / ms(1000) as f64
    );
    tap(m, b("SUB PAD")).unwrap();
    for _ in 0..2 {
        tap(m, b("CANCEL")).unwrap(); // the menu, then 1.07's page
        wait(m, ms(200)).unwrap();
    }
}

const PADS: [&str; 12] = [
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12",
];

fn pads(m: &mut Machine) {
    for p in PADS {
        m.bus.button(b(p), true);
    }
    wait(m, ms(300)).unwrap();
}

/// 1.07's own resample onto B4 (the drums play on), with pads A1 to A11.
fn resample(m: &mut Machine) {
    for t in ["RESAMPLE", "REC", "BANK B/G", "4", "REC", "BANK A/F"] {
        tap(m, b(t)).unwrap();
        wait(m, ms(300)).unwrap();
    }
    assert!(display(m).reads("rEC"), "not recording: {}", display(m));
    for p in ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11"] {
        m.bus.button(b(p), true);
    }
    wait(m, ms(300)).unwrap();
}

/// The drums' page, listening for a transfer: a tone comes in, with as many zero crossings as a real one.
fn receive(m: &mut Machine) {
    page(m);
    m.bus.button(b("BANK E/J"), true);
    wait(m, ms(100)).unwrap();
    tap(m, b("EXT SOURCE")).unwrap();
    m.bus.button(b("BANK E/J"), false);
    let tone: Vec<[i16; 2]> = (0..44_100u32)
        .map(|i| [if i / 6 % 2 == 0 { 9000 } else { -9000 }; 2])
        .collect();
    m.bus.wsp.line_in(tone);
    wait(m, ms(100)).unwrap();
}

/// What the drums play in a scenario: a pattern of the first bank, or the heaviest we know how to make, with an
/// effect (0 none) on every step.
#[derive(Clone, Copy)]
enum Play {
    Nothing,
    Kit(u32),
    Heavy,
    /// The bank's cymbal, 96 partials and four loops of noise, on all four lanes.
    Partials,
    /// The heaviest with a cowbell's metal on all four lanes.
    Metal,
    /// A pattern of the first bank with a bass note on every step: its sound, and its first wave (4: the supersaw).
    Bass(u32, u8, u8),
}

/// Where the plugin's `name` is, from `DRUMS_NM`.
fn symbol(name: &str) -> u32 {
    let text = std::fs::read_to_string(std::env::var("DRUMS_NM").expect("DRUMS_NM")).unwrap();
    let line = text
        .lines()
        .find(|l| l.split_whitespace().nth(2) == Some(name))
        .unwrap_or_else(|| panic!("no {name}"));
    u32::from_str_radix(line.split_whitespace().next().unwrap(), 16).unwrap()
}

/// Changes the bank in memory, as the page would (struct dr_bank and struct de, seq.h), and says what then plays.
fn play(m: &mut Machine, what: Play, fx: u8) -> String {
    let (bank, e) = (symbol("B"), symbol("E"));
    let pats = bank + 4 + 16 * 84;
    let n = match what {
        Play::Nothing => return String::new(),
        Play::Kit(n) | Play::Bass(n, ..) => n - 1,
        Play::Heavy | Play::Partials | Play::Metal => 15,
    };
    let p = pats + n * 226;
    if n == 15 {
        // Every sound: a saw with a fast sine on its pitch, worked out for each oversampled sample; noise, in bursts
        // and never decaying; the shaper and the EQ. The order of voice.h's DV_*.
        let sound: [f32; 21] = [
            1.0, 0.62, 0.0, 1.0, 0.5, 0.95, 1.0, 0.5, 0.6, 0.3, 1.0, 0.5, 1.0, 0.5, 0.5, 0.5, 0.9,
            0.7, 0.0, 0.0, 0.0,
        ];
        for k in 0..32 {
            for (i, v) in (0u32..).zip(sound) {
                m.bus
                    .write16(bank + 4 + k * 42 + i * 2, (v * 65535.0) as u16);
            }
        }
        if let Play::Partials | Play::Metal = what {
            // struct dx_sound: metal, section, the 21 numbers. struct dx_mem: the section's two parts (extra.h, seq.h).
            let (dx, mem) = (symbol("dx_kit"), symbol("mem"));
            let from = if let Play::Metal = what { 15 } else { 29 };
            let words = |m: &Machine, a: u32, n: u32| -> Vec<u32> {
                (0..n).map(|i| m.bus.peek(a + i * 4, 4).unwrap()).collect()
            };
            let (d, l) = (words(m, dx + from * 52, 13), words(m, mem + from * 8, 2));
            assert!(d[0] != 0 || l[0] != 0, "the loops are not made yet");
            for k in 0..32 {
                for (i, w) in (0u32..).zip(&d) {
                    m.bus.write32(dx + k * 52 + i * 4, *w);
                }
                for (i, w) in (0u32..).zip(&l) {
                    m.bus.write32(mem + k * 8 + i * 4, *w);
                }
                if d[0] != 0 {
                    for (i, v) in (0u32..).zip(sound) {
                        m.bus.write16(dx + k * 52 + 8 + i * 2, (v * 65535.0) as u16);
                    }
                }
            }
        }
        // struct dr_bank's extra: the sounds that play as their struct dx_sound, all or none.
        let extra = if let Play::Heavy = what { 0 } else { 0xFF };
        m.bus.write8(pats + 16 * 226 + 37, extra);
        m.bus.write8(pats + 16 * 226 + 38, extra);
        for lane in 0..4 {
            for step in 0..16 {
                m.bus.write8(p + lane * 48 + step, 0x88); // eight times in the step, accented
            }
        }
        m.bus.write8(pats + 16 * 226 + 32, 240); // BPM
    }
    for step in 0..16 {
        m.bus
            .write8(p + 192 + step, if fx == 16 { 0xF0 } else { fx });
    }
    // struct bl_bank (bline.h): the sounds' settings, then a line for each pattern.
    let lines = symbol("BB") + 4 + 16 * 12;
    for step in 0..16 {
        let at = lines + n * 68 + step * 4;
        let note = if let Play::Bass(..) = what { 48 } else { 0 };
        for (i, v) in (0u32..).zip([note, 1, (step & 1) as u8, 100]) {
            m.bus.write8(at + i, v);
        }
    }
    if let Play::Bass(_, sound, wave) = what {
        m.bus.write8(lines + n * 68 + 64, sound);
        m.bus.write8(symbol("BB") + 4 + u32::from(sound) * 12, wave);
    }
    m.bus.write8(pats + 16 * 226 + 40, n as u8); // the chain: this pattern
    m.bus.write8(e + 1438, n as u8); // and now
    for lane in 0..4 {
        m.bus.write8(e + 4 + lane * 352 + 328, 255); // no sound yet: the next hit works it out
    }
    wait(m, ms(600)).unwrap();
    let modes: Vec<u32> = (0..4)
        .map(|l| m.bus.peek(e + 4 + l * 352 + 311, 1).unwrap())
        .collect();
    format!(
        " [playing {}, effect {}, sine modulation {modes:?}]",
        m.bus.peek(e + 1437, 1).unwrap(),
        m.bus.peek(e + 1440, 1).unwrap()
    )
}

/// The one time we have from the chip: the probe's busy loop took 26.6 ns a pass (sessions 2 and 3,
/// `docs/hardware/wsp.md`). It is `bra; dt; bt`, four cycles here: 20 ns at 200 MHz, and the rest is 1.07's work.
#[test]
fn the_probes_busy_loop_takes_four_cycles() {
    let mut c = Core::new(MISS[LIKELY]);
    let loop_ = [
        Insn::Bra { disp: -3 },
        Insn::Dt { n: 8 },
        Insn::Bt { disp: -9 },
    ]
    .map(describe);
    let mut pass = |n: u32| {
        for _ in 0..n {
            c.run(0x0C00_0008, &loop_[0], None, true, false);
            c.run(0x0C00_000A, &loop_[1], None, false, false);
            c.run(0x0C00_0006, &loop_[2], None, false, true);
        }
        c.now
    };
    let warm = pass(10);
    assert_eq!(pass(1000) - warm, 4000);
}

/// A minute's worth of scenarios. `CYCLES`: those with this in their names instead, of all of them ("effect" is the
/// longest: every effect, four minutes).
#[test]
#[ignore = "by hand: an estimate to read, not a check"]
fn estimated_cycles() {
    if build().is_none() {
        return;
    }
    let only = std::env::var("CYCLES").unwrap_or_default();
    let base = machine();
    let mut on = base.clone();
    drums(&mut on);
    let (mut base_pads, mut on_pads, mut on_resample, mut on_receive) =
        (base.clone(), on.clone(), on.clone(), on.clone());
    std::thread::scope(|s| {
        s.spawn(|| pads(&mut base_pads));
        s.spawn(|| pads(&mut on_pads));
        s.spawn(|| resample(&mut on_resample));
        s.spawn(|| receive(&mut on_receive));
    });
    let [base, base_pads, on, on_pads, on_resample, on_receive] =
        [base, base_pads, on, on_pads, on_resample, on_receive].map(std::sync::Mutex::new);
    let mut all: Vec<(String, &std::sync::Mutex<Machine>, Play, u8)> = vec![
        ("1.07 alone".into(), &base, Play::Nothing, 0),
        ("1.07 alone, 12 pads".into(), &base_pads, Play::Nothing, 0),
        // 1.07 fades a pad out for some 20 ms as it stops, and that is its dearest work.
        (
            "1.07 alone, 12 pads let go".into(),
            &base_pads,
            Play::Nothing,
            0,
        ),
        (
            "pattern 2, 12 pads let go".into(),
            &on_pads,
            Play::Kit(2),
            0,
        ),
        (
            "pattern 2, resampled with 11 pads".into(),
            &on_resample,
            Play::Kit(2),
            0,
        ),
        ("a transfer coming in".into(), &on_receive, Play::Nothing, 0),
    ];
    for (with, m) in [("", &on), (", 12 pads", &on_pads)] {
        for n in 1..=8 {
            all.push((format!("pattern {n}{with}"), m, Play::Kit(n), 0));
        }
        for (what, sound, wave) in [("two waves", 8, 0), ("acid", 14, 0), ("a supersaw", 14, 4)] {
            for n in [4, 6] {
                all.push((
                    format!("bass, {what}, pattern {n}{with}"),
                    m,
                    Play::Bass(n, sound, wave),
                    0,
                ));
            }
        }
        for fx in 0..=16 {
            all.push((format!("heaviest, effect {fx}{with}"), m, Play::Heavy, fx));
        }
        all.push((format!("pattern 4, effect 5{with}"), m, Play::Kit(4), 5));
        // The effects that work on the new sounds: drive, longer, the EQ's sweep; and the hats' morph.
        for (n, fx) in [(6, 2), (6, 3), (6, 6), (2, 3), (2, 7)] {
            all.push((
                format!("pattern {n}, effect {fx}{with}"),
                m,
                Play::Kit(n),
                fx,
            ));
        }
        for fx in [0, 2, 3, 5, 6] {
            all.push((
                format!("partials, effect {fx}{with}"),
                m,
                Play::Partials,
                fx,
            ));
            all.push((format!("metal, effect {fx}{with}"), m, Play::Metal, fx));
        }
    }
    const SHORT: [&str; 20] = [
        "partials, effect 0",
        "partials, effect 5",
        "metal, effect 0",
        "metal, effect 5",
        "1.07 alone, 12 pads let go",
        "pattern 2, 12 pads let go",
        "1.07 alone",
        "1.07 alone, 12 pads",
        "pattern 2, resampled with 11 pads",
        "a transfer coming in",
        "pattern 2",
        "pattern 6",
        "heaviest, effect 0",
        "heaviest, effect 5",
        "pattern 2, 12 pads",
        "pattern 4, 12 pads",
        "pattern 6, 12 pads",
        "pattern 4, effect 5, 12 pads",
        "heaviest, effect 0, 12 pads",
        "heaviest, effect 5, 12 pads",
    ];
    all.retain(|x| {
        if only.is_empty() {
            SHORT.contains(&x.0.as_str())
        } else {
            x.0.contains(&only)
        }
    });
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new(BTreeMap::new());
    std::thread::scope(|s| {
        for _ in
            0..std::thread::available_parallelism().map_or(4, |n| n.get().saturating_sub(1).max(1))
        {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((name, m, what, fx)) = all.get(i) else {
                        break;
                    };
                    let mut m = m.lock().unwrap().clone();
                    let state = play(&mut m, *what, *fx);
                    let mut t = ms(500);
                    if name.contains("let go") {
                        for p in PADS {
                            m.bus.button(b(p), false);
                        }
                        wait(&mut m, ms(10)).unwrap(); // the panel's own delay, and measure's 5 ms
                        t = ms(35);
                    }
                    let mut line = measure(&format!("{name}{state}"), &mut m, t);
                    // The FPU's stack starts as zeros and grows down.
                    let stack = symbol("dr_stack");
                    let used = (0..768)
                        .find(|i| m.bus.peek(stack + i * 4, 4) != Some(0))
                        .map_or(0, |i| 3072 - i * 4);
                    line += &format!("  the drums' stack: {used} of 3072 bytes used\n");
                    done.lock().unwrap().insert(i, line);
                }
            });
        }
    });
    for line in done.lock().unwrap().values() {
        print!("{line}");
    }
}
