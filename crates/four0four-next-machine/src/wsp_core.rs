//! One WSP core run as a program, from what the probe measured on the chip (`docs/hardware/wsp.md`,
//! "On the chip"). The emulator plays through it when effects are on (`wsp_effects.rs`), and the WSP
//! run milestone (`docs/plans/wsp-run-milestone.md`) uses it offline.
//!
//! A step is three halfwords. The first halfword's bits 15–14 are the format:
//! - **00**: a product and a register write. The multiplier takes the input bits 3–2 pick (X, R,
//!   the second register, the result) × the coefficient (third halfword, signed Q15) × the scale
//!   (second halfword bits 14–13: ×1, ×2, ×4, ×16), shifted right after the scale, rounding down
//!   (session 37), and saturated; with second-halfword bit 15 set it
//!   becomes the result. Without bit 15 the R and result inputs write 0 (sessions 7–8), and the
//!   second register's is squared: × its own top half (session 54). A product keeps the bits it
//!   shifts off, so the result negated in a register write is one less when they aren't 0 (54). R, B and C are latches that kinds 6, 5 and 7 set (sessions 24–26); V is
//!   C's top half, signed. Bits 1–0 = 1 swap the coefficient for V (with bit 15, for C's low half
//!   as an unsigned fraction, its lowest 8 bits left out: session 38); 2 and 3 take B for the X
//!   input and the third register for the second register's, times V with its sign bit set (2; V − 1.0 for V ≥ 0), the coefficient (2
//!   with bit 15) or V (3; with bit 15, C's low half as for 1); all three write the result even
//!   without bit 15 (sessions 23–28). A register write takes the result of a product with C's low
//!   half >> 15, as the low part of a 32-bit coefficient, where a store takes it whole (session
//!   28). Bits 6–4 pick a value A for the register write (1: the second register, even when the
//!   write goes to the third; session 28), bit 7 negates it, bits 10–8 pick what is added (X, B, R for 1, 2,
//!   3; with bit 10, the second or the third register by bit 8, its magnitude with bit 9) and bit 11
//!   subtracts it instead, saturated, or with bit 13 wrapped (sessions 34, 35); bit 12 sends the write to the third
//!   register (sessions 12–28). The kind
//!   (second halfword bits 12–10) loads X (4), stores the result, the second or the third register
//!   (1, 2, 3) at the address (bits 9–0), or sets a latch to the word there (5, 6, 7), touching
//!   no data word nor the working RAM (sessions 23–25).
//! - **10**: the second register's write alone, made only when the condition in the address's bits
//!   3–0 holds (sessions 6, 22). Bits 1–0 = 1 make a product too, X × V, whether or not it holds
//!   (session 55). Bits 9–4 don't jump, as they do in format 11 (41). With bits 12–10 = 1 and
//!   condition 1, the value written stops at 0: from above with address bit 4 clear, from below with
//!   it set, as core 0's levels rest on the chip (sessions 1 and 2's reads). A condition tests the value the last register write
//!   gave, to the second register or the third (session 35), as it stood two steps back.
//! - **11**: the write, always, and a jump forward by the address's bits 9–4 after one more step,
//!   when the condition holds (sessions 13, 17–20). Kind 3 ends the pass after one more step
//!   (session 11).
//! - **01**: two operands, the kind and address in the second halfword and the same in the third,
//!   which acts first: loads, stores and latches alike (sessions 7, 21, 29). When both reach
//!   0x200 up, the second takes the first's word; a ring operand beside one takes its own (30),
//!   and two ring operands each take their own (32), as does a second in the 16-bit area (40).
//!   0x4000 makes no product nor write; 0x4001 the product X × V. Bits 13–4 write a register as
//!   in format 00, with X and the rest as they stood before the step's operands (session 33),
//!   and a product with V takes C as it stood before them too (session 42).
//!
//! Memory: 0x000–0x1FF is a ring addressed from a base that goes down by one each sample;
//! 0x200–0x23F a ring of 64 words on the same base, which the two cores share on the chip (session
//! 43: what one stores at a, the other loads at a + 1 the sample after); 0x240–0x37F absolute (the
//! CPU's two banks are one memory here: a program's store fills both, session 4); 0x380–0x3BF a
//! halfword a word, which a load gets in its top half (session 40); 0x3C0–0x3DF constants a
//! program reads (session 21). In core 0, 0x3F0–0x3F7 give the block's eight channels and what is
//! stored at 0x3E0 and 0x3E1 goes back to the CPU (sessions 44, 48); the rest of 0x3E0–0x3FF reads
//! 0.
//!
//! What the probe hasn't measured is modelled by the nearest reading and counted in
//! [`Core::unmodelled`], so a run says which guesses it leaned on:
//! - stores write the registers as they stood before the step's own writes;
//! - the multiplier's second-register and result inputs see the step before (no lag);
//! - format 10's condition sees the last write two steps back, as format 11's does;
//! - format 11's condition tests the last register write when it went to the third register, as
//!   format 10's does (sessions 35 and 46);
//! - the latches take the word at once;
//! - a read request (a kind-0 step at 0x20A–0x21F) at a port none of sessions 32, 35 and 47
//!   measured (those 1.07's effects use); and the requests read whatever comes before them
//!   (session 35: with one step between, of three kinds; session 32's two steps between, which
//!   read nothing, aren't modelled);
//! - bits 1–0 = 2 and 3 take B for the R and result inputs, as for X;
//! - bits 10–8 and 12 mean in formats 10 and 11 what they mean in format 00 (session 33 measured
//!   format 11 with the addend 4, session 35 format 10 0x9100 and 0xA460, session 41 format 10
//!   0x8200, 0x8400 and 0x9060, session 46 0x90E0; session 47 format 11 0xC200);
//! - format 01's register write in forms other than those sessions 33, 42 and 45 measured (those
//!   1.07's effects, core 0 and the MFX use);
//! - a delay table's reads start at its control word's low byte when that isn't the fifth port
//!   (Comp's at the third, Reverb's at the first), as they do at the fifth (sessions 29-31); and a
//!   table longer than eight words (Reverb's 34) runs to its first zero word; and its reads are
//!   made at their words and arrive 3 samples later, not made 3 words further on (session 30's
//!   3 samples; Reverb's stages need it so), which no probe has told apart;
//! - the overflow (code 6, session 24) is lagged as the second register is;
//! - a store to the 16-bit area keeps the word whole, and a first operand there in format 01
//!   shares its word as at 0x200 up; the two moving constants do nothing but count.
//!   (Session 23's one unexplained write, the third register taking X after an R-input step with
//!   kind 2, isn't modelled.)

use std::collections::BTreeMap;

/// The read request ports the probe measured (sessions 32, 35 and 47): each reads as 0x20A does.
const MEASURED_PORTS: [u16; 14] = [
    0x20A, 0x20D, 0x210, 0x213, // sessions 32, 35
    0x20C, 0x20F, 0x212, 0x215, 0x216, 0x218, 0x219, 0x21B, 0x21C, 0x21F, // session 47
];

/// Format 01 first halfwords (bits 13–0) whose register write the probe measured: as format 00's,
/// with the registers (X included) as they stood before the step's own memory operands. Session
/// 33: those 1.07's effects use; session 42: core 0's, a product with V beside them; session 45:
/// the MFX's, bit 15 clear and scale ×1.
const MEASURED_01: [u16; 21] = [
    0x1170, 0x0270, 0x01F0, 0x04F0, 0x2470, 0x0070, // session 33
    0x0073, 0x0079, 0x007B, 0x017B, 0x0600, // session 42
    0x0071, 0x0100, 0x0170, 0x0290, 0x0470, 0x0471, 0x04B0, 0x1070, 0x1570,
    0x2170, // session 45
];

use crate::wsp::Memories;

/// Program steps a core holds.
pub const STEPS: usize = 1536;
/// Data memory words.
pub const WORDS: usize = 1024;
/// Working RAM words, from index 0x3000.
pub const RAM_WORDS: usize = 192;
/// The delay memory's words (8 MB).
const DELAY_WORDS: usize = 1 << 21;
/// The ports one place has, so the words its table can have: the second place's are 0x28 above
/// the first's.
const PLACE_PORTS: usize = SECOND as usize;

/// The delay tables in the working RAM, one for each of the two places 1.07 loads an effect
/// (session 48, from 1.07's tables; session 49 measured the second): the first at 0x3014, for an
/// effect fed at 0x201, with its ports from 0x308 and its read requests at 0x20A–0x21F; the
/// second at 0x3050, for an effect fed at 0x205, with all of these 0x28 higher. 1.07 alternates
/// between the two from one effect to the next and clears the table it leaves.
const TABLES: [usize; 2] = [0x14, 0x50];
/// How much higher the second place's ports and read requests are.
const SECOND: u16 = 0x28;
/// Read-port groups a request can reach, by offset from 0x300 (the second place's to 0x347).
const REQUESTS: usize = 0x48;

/// The scale field's factors (second halfword bits 14–13; session 9).
const SCALE: [i64; 4] = [1, 2, 4, 16];

/// What a program reads at 0x3C0–0x3DF (session 21). 0x3D8 and 0x3D9 change on the chip; their
/// first reads stand in.
fn constant(a: u16) -> u32 {
    match a {
        0x3C0..=0x3D7 => 0x100 << (a - 0x3C0),
        0x3D8 => 0x7B94_E400,
        0x3D9 => 0x2394_EF00,
        0x3DC => 0x6487_ED00,
        0x3DD => 0x56FC_2A00,
        0x3DF => 0xFFFF_FF00,
        _ => 0,
    }
}

/// What the multiplier writes to the result.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Product {
    /// Nothing.
    #[default]
    None,
    /// The input × the coefficient × the scale.
    Times,
    /// The second register × its own top half.
    Square,
    /// 0.
    Zero,
}

/// A memory operand whose address moves plainly: data word `offset` + ((base × `moves` + `a`) & `mask`).
#[derive(Clone, Copy, Debug, Default)]
struct Operand {
    kind: u8,
    moves: u16,
    a: u16,
    mask: u16,
    offset: u16,
}

/// Where [`Core::plain`] keeps the registers: 0, X, B, R, the second and the third register, the
/// result, C, and the result as a register write takes it.
const X: usize = 1;
const B: usize = 2;
const R: usize = 3;
const SECOND_REGISTER: usize = 4;
const THIRD: usize = 5;
const RESULT: usize = 6;
const C: usize = 7;
const WRITTEN: usize = 8;

/// A program step decoded, for [`Core::plain`]: only the forms that need no guess, condition,
/// jump or read request, and whose addresses are ordinary words ([`Plain::of`]); the others run
/// through [`Core::step`], which does the same for these too.
#[derive(Clone, Copy, Debug, Default)]
struct Plain {
    /// The step's halfwords this was decoded from.
    raw: [u16; 3],
    /// Whether the step is one of these forms.
    is: bool,
    /// Whether it writes a register: slot `a` + `constant` (the coefficient as bits 6–4 = 4, 5
    /// or 6 take it), negated or not, ± slot `y` or its magnitude, into slot `to`.
    writes: bool,
    a: u8,
    constant: i32,
    negate: bool,
    /// Whether a negation takes the bits the result's product shifted off (session 54).
    takes_frac: bool,
    y: u8,
    magnitude: bool,
    sub: bool,
    wrap: bool,
    to: u8,
    product: Product,
    /// The multiplier's input slot and its coefficient (its own, V, C's low half, V with its sign
    /// bit set).
    input: u8,
    times: u8,
    coef: i32,
    scale: u8,
    shift: u8,
    low: bool,
    first: Operand,
    second: Operand,
}

impl Operand {
    /// The operand of kind `kind` at `addr`, if its address moves plainly.
    fn of(kind: u16, addr: u16) -> Option<Operand> {
        let (moves, mask, offset) = match addr {
            _ if kind == 0 => (0, 0, 0),
            0x000..=0x1FF => (1, 0x1FF, 0),
            0x200..=0x23F => (1, 0x3F, 0x200),
            0x240..=0x37F => (0, 0x3FF, 0),
            _ => return None,
        };
        Some(Operand {
            kind: kind as u8,
            moves,
            a: addr,
            mask,
            offset,
        })
    }
}

impl Plain {
    fn of(raw: [u16; 3]) -> Plain {
        let other = Plain {
            raw,
            ..Plain::default()
        };
        let [hw0, hw1, hw2] = raw;
        let format = hw0 >> 14;
        let (kind, addr) = (hw1 >> 10 & 7, hw1 & 0x3FF);
        let (kind2, addr2) = match format {
            0 => (0, 0),
            1 if hw0 & 0x3FFE == 0 || MEASURED_01.contains(&(hw0 & 0x3FFF)) => {
                (hw2 >> 10 & 7, hw2 & 0x3FF)
            }
            _ => return other,
        };
        // Two operands that share a word, and the read requests.
        if kind != 0 && kind2 != 0 && addr >= 0x200 && addr2 >= 0x200
            || kind == 0 && (0x200..0x250).contains(&addr)
        {
            return other;
        }
        let (Some(first), Some(second)) = (Operand::of(kind2, addr2), Operand::of(kind, addr))
        else {
            return other;
        };
        let coef = if format == 1 { 0 } else { hw2 };
        let bit15 = hw1 & 0x8000 != 0;
        let (from, mode) = (hw0 >> 2 & 3, hw0 & 3);
        let (mut times, mut value, mut shift) = (0, coef as i16 as i32, 15);
        let mut input = [X, R, SECOND_REGISTER, RESULT][from as usize];
        match (mode, bit15) {
            (0, _) => {}
            (1, false) => times = 1,
            (1, true) => (times, shift) = (2, 16),
            _ if from & 1 != 0 => return other, // a guess
            _ => {
                input = if from == 0 { B } else { THIRD };
                match (mode, bit15) {
                    (2, true) => {}
                    (2, false) if from == 2 => value = 0x1000,
                    (2, false) => times = 3,
                    (_, true) => (times, shift) = (2, 16),
                    (_, false) => times = 1,
                }
            }
        }
        let product = if bit15 || mode != 0 {
            Product::Times
        } else if from == 2 {
            if coef != 0 {
                return other; // a guess
            }
            Product::Square
        } else if from != 0 {
            Product::Zero
        } else {
            Product::None
        };
        let (select, addend) = ((hw0 >> 4 & 7) as usize, (hw0 >> 8 & 7) as usize);
        let bit = |n: u16| hw0 >> n & 1 != 0;
        let c = hw2 as i16 as i32;
        Plain {
            raw,
            is: true,
            writes: select >= 2 || addend != 0 || bit(11) || bit(12) || bit(13),
            a: [0, SECOND_REGISTER, THIRD, X, 0, 0, 0, WRITTEN][select] as u8,
            negate: bit(7),
            takes_frac: select == 7,
            y: [0, X, B, R, SECOND_REGISTER, THIRD, SECOND_REGISTER, THIRD][addend] as u8,
            magnitude: addend >= 6,
            sub: bit(11),
            wrap: bit(13),
            to: if bit(12) { THIRD } else { SECOND_REGISTER } as u8,
            constant: match select {
                4 => c << 8,
                5 => c << 12,
                6 => c << 16,
                _ => 0,
            },
            product,
            input: input as u8,
            times,
            coef: value,
            scale: [0, 1, 2, 4][(hw1 >> 13 & 3) as usize],
            shift,
            low: bit15 && mode & 1 != 0,
            first,
            second,
        }
    }
}

/// One core: its program, data memory and registers.
#[derive(Clone)]
pub struct Core {
    pub program: Vec<[u16; 3]>,
    /// Data memory, by absolute index.
    pub data: Vec<u32>,
    pub ram: Vec<u32>,
    /// The rings' base: ring address a is data word (base + a) mod 0x200, and a in 0x200–0x23F is
    /// 0x200 + (base + a) mod 0x40.
    pub base: u16,
    /// The word held by the last load.
    pub x: i32,
    pub result: i32,
    pub second: i32,
    pub third: i32,
    /// The carry out of the second register's last write (set when a subtraction borrows nothing).
    pub carry: bool,
    /// Whether the result came from a product with C's low half (bits 1–0 = 1 or 3, bit 15).
    pub result_low: bool,
    /// Whether the product the result came from had bits below the ones kept, which a negation
    /// takes with it (session 54).
    pub result_frac: bool,
    /// Whether the last register write saturated (code 6; session 24).
    pub overflow: bool,
    /// R, the latch the R input reads (kinds 6 and 7 set it; session 24).
    pub r: i32,
    /// B, the latch bit 9 adds and V is the top half of (kind 5 sets it; session 24).
    pub b: i32,
    /// C, the latch V is the top half of (kind 7 sets it; session 25).
    pub c: i32,
    /// The last register write's value, the second register, carry and overflow as two steps back
    /// left them: what conditions test.
    lagged: [(i32, i32, bool, bool); 2],
    /// The value the last register write gave, to the second or the third register (session 35).
    pub written: i32,
    /// The 8 MB delay memory, in words (allocated when first used), and its pointer.
    pub delay: Vec<u32>,
    pub delay_pointer: u32,
    /// Read addresses a program set for groups of three read ports (by the first port's
    /// offset from 0x300), as the second register held them: word address above bit 12, fraction
    /// below.
    pub read_address: [Option<u32>; REQUESTS],
    /// The delay tables' reads of the last three samples, by port (offset from 0x300), as they
    /// arrive at their ports three samples after they are read.
    reads: [[Option<u32>; 0x80]; 3],
    /// The slot of `reads` the oldest are in.
    oldest: usize,
    /// What a program loads at 0x3F0-0x3F7: on core 0, the eight channels of the block the CPU
    /// sends, a sample in the top half (sessions 44 and 55); core 1 reads 0 there.
    pub bus: [u32; 8],
    /// What core 0 last stored at 0x3E0 and 0x3E1: channels 0 and 1 of the block the CPU gets
    /// back, 24 bits.
    pub returned: [u32; 2],
    /// The program's steps decoded, each as it last ran.
    decoded: Vec<Plain>,
    unmodelled: BTreeMap<&'static str, u64>,
}

impl Core {
    /// An empty core: no program, memory all 0.
    pub fn new() -> Core {
        Core {
            program: vec![[0; 3]; STEPS],
            data: vec![0; WORDS],
            ram: vec![0; RAM_WORDS],
            base: 0,
            x: 0,
            result: 0,
            second: 0,
            third: 0,
            carry: false,
            result_low: false,
            result_frac: false,
            overflow: false,
            r: 0,
            b: 0,
            c: 0,
            lagged: [(0, 0, false, false); 2],
            written: 0,
            delay: Vec::new(),
            delay_pointer: 0,
            read_address: [None; REQUESTS],
            reads: [[None; 0x80]; 3],
            oldest: 0,
            bus: [0; 8],
            returned: [0; 2],
            decoded: vec![Plain::default(); STEPS],
            unmodelled: BTreeMap::new(),
        }
    }

    /// A core with the program, data memory and working RAM of `m`, as the emulator holds them.
    pub fn from_memories(m: &Memories) -> Core {
        let mut c = Core::new();
        for n in 0..STEPS {
            c.program[n] = m.step(n as u16);
        }
        for i in 0..WORDS {
            c.data[i] = m.word(i as u16);
        }
        for i in 0..RAM_WORDS {
            c.ram[i] = m.word(0x3000 + i as u16);
        }
        c
    }

    /// The fields met that the probe hasn't measured, with how many times each was met.
    pub fn unmodelled(&self) -> &BTreeMap<&'static str, u64> {
        &self.unmodelled
    }

    /// C's low half as a product takes it, an unsigned fraction of 0x10000: without C's lowest 8 bits
    /// (session 38: 0x12345679 × a low half of 0x0001 × 4 gave 0).
    fn c_low(&self) -> i64 {
        (self.c & 0xFF00) as i64
    }

    /// Starts the count of [`Core::unmodelled`] again.
    pub fn forget_guesses(&mut self) {
        self.unmodelled.clear();
    }

    fn guess(&mut self, what: &'static str) {
        *self.unmodelled.entry(what).or_insert(0) += 1;
    }

    /// The data word program address `a` reaches: 0x000–0x1FF and 0x200–0x23F (session 43) move
    /// with the base, each wrapping in its own size.
    fn index(&self, a: u16) -> usize {
        match a {
            0x000..=0x1FF => ((self.base as usize) + a as usize) & 0x1FF,
            0x200..=0x23F => 0x200 + (((self.base as usize) + a as usize) & 0x3F),
            _ => a as usize,
        }
    }

    /// The word a load from `a` gets.
    pub fn read(&mut self, a: u16) -> u32 {
        match a {
            // Session 40: the low halfword, in the top half.
            0x380..=0x3BF => self.data[a as usize] << 16,
            0x3D8 | 0x3D9 => {
                self.guess("moving constant 0x3D8/0x3D9");
                constant(a)
            }
            0x3F0..=0x3F7 => self.bus[a as usize - 0x3F0],
            0x3C0..=0x3FF => constant(a),
            _ => self.data[self.index(a)],
        }
    }

    /// A store of `v` at `a`.
    pub fn write(&mut self, a: u16, v: u32) {
        match a {
            0x380..=0x3BF => {
                self.guess("a store to the 16-bit area 0x380-0x3BF");
                self.data[a as usize] = v;
            }
            0x3E0 | 0x3E1 => self.returned[a as usize - 0x3E0] = v,
            0x3C0..=0x3FF => self.guess("store to 0x3C0-0x3FF"),
            _ => {
                let i = self.index(a);
                self.data[i] = v;
            }
        }
    }

    /// V, the coefficient bits 1–0 take: C's top half, signed (sessions 23, 25, 27).
    fn v(&self) -> i64 {
        (self.c >> 16) as i16 as i64
    }

    /// Whether condition `code` holds, on the last register write and the carry two steps back
    /// (sessions 17–20). The last write, to the second register or the third: session 35's format
    /// 10 with code 9 didn't write after the second register was set negative and the third
    /// positive, and session 46's format 10 with codes 8, 9 and 10 followed the third register
    /// written two steps before, of either sign, against the second.
    fn holds(&mut self, code: u16, format10: bool) -> bool {
        let (written, second, carry, overflow) = self.lagged[0];
        let on = Self::condition(code, format10, written, carry, overflow);
        if !format10 && on != Self::condition(code, format10, second, carry, overflow) {
            self.guess("a condition after a write to the third register");
        }
        on
    }

    fn condition(code: u16, format10: bool, s: i32, carry: bool, overflow: bool) -> bool {
        match code {
            0 if format10 => false,
            0 | 1 | 7 | 0xF => true,
            2 | 0xC => s == 0,
            3 | 0xD => s != 0,
            4 => carry,
            5 => !carry,
            6 => overflow,
            0xE => !overflow,
            8 => s >= 0,
            9 => s < 0,
            0xA => s > 0,
            _ => s <= 0,
        }
    }

    /// The register write of a step with first halfword `hw0` and coefficient `coef`, if it makes
    /// one: A (bits 6–4), negated with bit 7, ± X (bit 8) or B (bit 9), minus with bit 11,
    /// saturated; with the carry, the overflow, and whether it goes to the third register (bit 12).
    fn register_write(
        &mut self,
        hw0: u16,
        coef: u16,
        format: u16,
    ) -> Option<(i32, bool, bool, bool)> {
        let select = hw0 >> 4 & 7;
        let bit = |n: u16| hw0 >> n & 1 != 0;
        let addend = hw0 >> 8 & 7;
        let (sub, clear, third) = (bit(11), bit(13), bit(12));
        let writes = match format {
            2 => select != 1 || addend != 0 || sub || third,
            _ => select >= 2 || addend != 0 || sub || clear || third,
        };
        if !writes {
            return None;
        }
        // Sessions 33, 42 and 45 measured the format 01 forms with a register write, 33 format 11 with
        // the addend 4 (the second register), session 35 its format 10 0x9100 and 0xA460, session
        // 41 core 0's format 10 0x8200, 0x8400 and 0x9060, session 46 MFX 16's 0x90E0: as in
        // format 00.
        let measured = match format {
            1 => MEASURED_01.contains(&(hw0 & 0x3FFF)),
            2 => [0x1100, 0x2460, 0x0200, 0x0400, 0x1060, 0x10E0].contains(&(hw0 & 0x3FFF)), // 35, 41, 46
            3 => [0x0400, 0x0200].contains(&(hw0 & 0x3FFF)), // sessions 33, 47
            _ => false,
        };
        // Format 01's own forms count as "format 01 with a register write".
        if format >= 2 && (addend >= 2 || third) && !measured {
            self.guess("bits 10-8 above 1, or bit 12, in format 10/11");
        }
        let c = coef as i16 as i32;
        let mut a = match select {
            // Alone, 1 leaves the register as it is (sessions 13, 17): taken here as the register
            // itself, so with an addend it accumulates.
            1 => self.second, // also when bit 12 sends the write to the third (session 28)
            2 => self.third,
            3 => self.x,
            4 => c << 8,
            5 => c << 12,
            6 => c << 16,
            // Session 28: the result of a product with C's low half reaches a register >> 15 (as
            // the low part of a 32-bit coefficient would), though a store takes it whole.
            7 if self.result_low => self.result >> 15, // into the third or the second (35)
            7 => self.result,
            _ => 0,
        };
        let mut overflow = false;
        if bit(7) {
            overflow = a == i32::MIN;
            a = a.saturating_neg(); // sessions 22–23
            // Session 54: the result negated takes the bits its product shifted off with it, so
            // what is kept is one less (0x30000000 became 0xD0000000 in session 23: none there).
            if select == 7 && !self.result_low && self.result_frac && !overflow {
                a -= 1;
            }
        }
        // Bits 10–8 pick what is added (sessions 13, 23 and 25). With bit 10 set, bit 8 picks the
        // second or third register (session 26) and bit 9 takes its magnitude, 0x80000000's
        // saturated (session 51; session 50's recordings of Tremolo, Chorus and Pitch first).
        let y = match addend {
            0 => 0,
            1 => self.x,
            2 => self.b,
            3 => self.r,
            4 => self.second,
            5 => self.third,
            6 => self.second.saturating_abs(),
            _ => self.third.saturating_abs(),
        };
        let (v, carry, over) = if sub {
            (
                a.checked_sub(y),
                (a as u32) >= (y as u32),
                a.checked_sub(y).is_none(),
            )
        } else {
            (a.checked_add(y), false, a.checked_add(y).is_none())
        };
        let v = match v {
            Some(v) => v,
            // Sessions 34, 35: with bit 13 the sum wraps.
            None if clear => {
                if sub {
                    a.wrapping_sub(y)
                } else {
                    a.wrapping_add(y)
                }
            }
            None => {
                if (y < 0) != sub {
                    i32::MIN
                } else {
                    i32::MAX
                }
            }
        };
        Some((v, carry, overflow || over, third))
    }

    /// The multiplier's input bits 3–2 pick: X, R, the second register, the result.
    fn input(&self, hw0: u16) -> i32 {
        match hw0 >> 2 & 3 {
            0 => self.x,
            1 => self.r,
            2 => self.second,
            _ => self.result,
        }
    }

    /// Runs one sample: the program from step 0 to the pass end, then the ring moves.
    pub fn run_sample(&mut self) {
        self.pass(true, |_, _| {});
    }

    /// Runs one sample as `run_sample` does, calling `watch` after each step with its number and
    /// the core as it left it.
    pub fn run_sample_watched(&mut self, watch: impl FnMut(usize, &Core)) {
        self.pass(false, watch);
    }

    /// One pass. With `skip`, a run of empty steps is taken at once (and not watched): an empty
    /// step writes, stores and moves nothing but the lagged register, which two steps fill.
    fn pass(&mut self, skip: bool, mut watch: impl FnMut(usize, &Core)) {
        // A request reads in the sample it is made only (session 47: after the Looper's program was
        // cleared, its requests at 0x20D, 0x210 and 0x213 no longer wrote over 0x20C's ports).
        self.read_address = [None; REQUESTS];
        // Out of the core while its steps run on it; made anew in a copy taken by `watch`.
        let mut decoded = std::mem::take(&mut self.decoded);
        decoded.resize(STEPS, Plain::default());
        let mut pc = 0usize;
        let mut jump: Option<usize> = None; // where the pass goes after the step that runs next
        let mut end_after = false;
        while pc < STEPS {
            let [hw0, hw1, hw2] = self.program[pc];
            if hw0 | hw1 | hw2 == 0 && jump.is_none() && !end_after {
                let mut end = pc + 1;
                if skip {
                    while end < STEPS && self.program[end] == [0; 3] {
                        end += 1;
                    }
                }
                for _ in 0..(end - pc).min(2) {
                    self.lagged = [
                        self.lagged[1],
                        (self.written, self.second, self.carry, self.overflow),
                    ];
                }
                if !skip {
                    watch(pc, self);
                }
                pc = end;
                continue;
            }
            if jump.is_none() && !end_after {
                let to = self.plain(&mut decoded, pc, !skip);
                if to != pc {
                    watch(pc, self);
                    pc = to;
                    continue;
                }
            }
            let next = match jump.take() {
                Some(to) => to,
                None => pc + 1,
            };
            let ends = end_after;
            let (j, e) = self.step(hw0, hw1, hw2, pc);
            watch(pc, self);
            if ends {
                break;
            }
            jump = j;
            end_after = e;
            pc = next;
        }
        self.decoded = decoded;
        self.delay_transfers();
        self.base = self.base.wrapping_sub(1) & 0x1FF;
    }

    /// Runs the steps from `pc` on that are of the forms [`Plain`] decodes, as [`Core::step`]
    /// runs them, up to the first that isn't (or one step only); returns where it stopped.
    fn plain(&mut self, decoded: &mut [Plain], mut pc: usize, one: bool) -> usize {
        let low = |low: bool, result: i32| if low { result >> 15 } else { result };
        let mut r = [0i32; 16];
        (r[X], r[B], r[R], r[C]) = (self.x, self.b, self.r, self.c);
        (r[SECOND_REGISTER], r[THIRD], r[RESULT]) = (self.second, self.third, self.result);
        r[WRITTEN] = low(self.result_low, self.result);
        let (mut result_low, mut frac) = (self.result_low, self.result_frac);
        let (mut written, mut carry, mut overflow) = (self.written, self.carry, self.overflow);
        let mut lagged = self.lagged;
        let base = self.base;
        let data: &mut [u32; WORDS] = (&mut self.data[..]).try_into().expect("1024 words");
        while pc < STEPS {
            let raw = self.program[pc];
            let d = &mut decoded[pc];
            if d.raw != raw {
                *d = Plain::of(raw);
            }
            if !d.is {
                break;
            }
            let before = [0, r[RESULT], r[SECOND_REGISTER], r[THIRD]];
            let mut write = (0, false, false);
            if d.writes {
                let mut a = r[(d.a & 15) as usize].wrapping_add(d.constant);
                let mut over = false;
                if d.negate {
                    over = a == i32::MIN;
                    a = a.saturating_neg() - (d.takes_frac && frac && !result_low && !over) as i32;
                }
                let y = r[(d.y & 15) as usize];
                let y = if d.magnitude { y.saturating_abs() } else { y };
                let add = if d.sub { -(y as i64) } else { y as i64 };
                let sum = a as i64 + add;
                let near = sum.clamp(i32::MIN as i64, i32::MAX as i64);
                write = (
                    if d.wrap { sum } else { near } as i32,
                    d.sub && a as u32 >= y as u32,
                    over | (near != sum),
                );
            }
            match d.product {
                Product::None => {}
                Product::Times => {
                    let v = r[C] >> 16;
                    let coef = match d.times {
                        0 => d.coef,
                        1 => v,
                        2 => r[C] & 0xFF00,
                        _ => (v as u16 | 0x8000) as i16 as i32,
                    };
                    let full = (r[(d.input & 15) as usize] as i64 * coef as i64) << (d.scale & 7);
                    let p = full >> (d.shift & 31);
                    let near = p.clamp(i32::MIN as i64, i32::MAX as i64);
                    r[RESULT] = near as i32;
                    r[WRITTEN] = low(d.low, near as i32);
                    result_low = d.low;
                    frac = full & ((1 << (d.shift & 31)) - 1) != 0 && near == p;
                }
                Product::Square => {
                    let second = r[SECOND_REGISTER];
                    let full = second as i64 * (second >> 16) as i64;
                    let p = full >> 15;
                    let near = p.clamp(i32::MIN as i64, i32::MAX as i64);
                    (r[RESULT], r[WRITTEN]) = (near as i32, near as i32);
                    (result_low, frac) = (false, full & 0x7FFF != 0 && near == p);
                }
                Product::Zero => {
                    (r[RESULT], r[WRITTEN]) = (0, 0);
                    (result_low, frac) = (false, false);
                }
            }
            for o in [&d.first, &d.second] {
                if o.kind != 0 {
                    let i = o.offset + ((base * o.moves + o.a) & o.mask);
                    let word = &mut data[i as usize & (WORDS - 1)];
                    if o.kind >= 4 {
                        r[[X, B, R, C][(o.kind & 3) as usize]] = *word as i32;
                    } else {
                        *word = before[(o.kind & 3) as usize] as u32;
                    }
                }
            }
            if d.writes {
                r[(d.to & 15) as usize] = write.0;
                (written, carry, overflow) = write;
            }
            lagged = [lagged[1], (written, r[SECOND_REGISTER], carry, overflow)];
            pc += 1;
            if one {
                break;
            }
        }
        (self.x, self.b, self.r, self.c) = (r[X], r[B], r[R], r[C]);
        (self.second, self.third, self.result) = (r[SECOND_REGISTER], r[THIRD], r[RESULT]);
        (self.result_low, self.result_frac) = (result_low, frac);
        (self.written, self.carry, self.overflow) = (written, carry, overflow);
        self.lagged = lagged;
        pc
    }

    /// One step at `pc`: returns where a format 11 jumps (after one more step) and whether the
    /// pass ends after one more step.
    fn step(&mut self, hw0: u16, hw1: u16, hw2: u16, pc: usize) -> (Option<usize>, bool) {
        let format = hw0 >> 14;
        let addr = hw1 & 0x3FF;
        let kind = hw1 >> 10 & 7;
        let before = (self.result, self.second, self.third);
        let mut jump = None;
        let mut ends = false;

        // The second register's write, for every format; format 10's only if its condition holds.
        let write = match format {
            2 => {
                let write = if self.holds(addr & 0xF, true) {
                    self.register_write(hw0, hw2, 2)
                } else {
                    None
                };
                match (kind, addr & 0xF) {
                    (0, _) => write,
                    // Core 0 ends its level ramps so. The chip's own words (sessions 1 and 2, read
                    // again after session 55) show what it does: with address bit 4 clear the value
                    // stays at 0 or above, with it set at 0 or below.
                    (1, 1) if addr & 0x10 == 0 => write.map(|(v, c, o, t)| (v.max(0), c, o, t)),
                    (1, 1) => write.map(|(v, c, o, t)| (v.min(0), c, o, t)),
                    // Writing 0, there is nothing to stop.
                    _ if matches!(write, None | Some((0, ..))) => write,
                    _ => {
                        self.guess("format 10 with bits 12-10 set");
                        write
                    }
                }
            }
            1 => {
                // Sessions 7, 21 and 29 measured 0x4000 and 0x4001, which write no register.
                if hw0 & 0x3FFE != 0 && !MEASURED_01.contains(&(hw0 & 0x3FFF)) {
                    self.guess("format 01 with a register write");
                }
                self.register_write(hw0, hw2, 1)
            }
            _ => self.register_write(hw0, hw2, format),
        };

        if format == 2 && hw0 & 3 != 0 {
            // Session 55: format 10 makes a product too when bits 1-0 ask for one, whether or not
            // its condition holds: MFX 16's steps leave X x V in the result.
            if hw0 & 0xF != 1 || hw1 & 0xE000 != 0 {
                self.guess("format 10 with a product other than X x V");
            }
            let full = self.input(hw0) as i64 * self.v();
            let p = full >> 15;
            self.result = p.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
            self.result_low = false;
            self.result_frac = full & 0x7FFF != 0 && self.result as i64 == p;
        }

        if format != 2 {
            // The product: the input bits 3–2 pick × the coefficient, or what bits 1–0 put in
            // their place (session 23).
            let coef = if format == 1 { 0 } else { hw2 as i16 as i64 };
            let (input, coef, shift) = match hw0 & 3 {
                0 => (self.input(hw0) as i64, coef, 15),
                // Session 27: the input × V; with bit 15, × C's low half as an unsigned
                // fraction, the coefficient unused (seen with X; session 46 with every input).
                1 if hw1 & 0x8000 == 0 => (self.input(hw0) as i64, self.v(), 15),
                1 => (self.input(hw0) as i64, self.c_low(), 16),
                // Session 27: bits 1–0 = 2 and 3 take B for the X input and the third register
                // for the second register's. 2: × the coefficient with bit 15, else × V with its
                // sign bit set (V − 1.0 for V ≥ 0); 3: × V.
                mode => {
                    let input = match hw0 >> 2 & 3 {
                        0 => self.b,
                        2 => self.third,
                        _ => {
                            self.guess("bits 1-0 = 2 or 3 with the R or result input: B");
                            self.b
                        }
                    } as i64;
                    let (coef, shift) = match (mode, hw1 & 0x8000 != 0) {
                        (2, true) => (coef, 15),
                        // Sessions 27, 46, 47: with the second register's input, the third
                        // register × 0.125, signed, whatever the coefficient, B and C.
                        (2, false) if hw0 >> 2 & 3 == 2 => (0x1000, 15),
                        (2, false) => ((self.v() as u16 | 0x8000) as i16 as i64, 15),
                        // Session 28: 3 with bit 15 takes C's low half, as 1 does.
                        (_, true) => (self.c_low(), 16),
                        (_, false) => (self.v(), 15),
                    };
                    (input, coef, shift)
                }
            };
            // Sessions 37, 38: the scale applies before the shift, which rounds down, with a Q15
            // coefficient and with C's low half alike.
            let scale = SCALE[(hw1 >> 13 & 3) as usize];
            let full = input * coef * scale;
            let p = full >> shift;
            let product = p.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
            let frac = full & ((1 << shift) - 1) != 0 && product as i64 == p;
            if hw1 & 0x8000 != 0 || hw0 & 3 != 0 {
                self.result = product;
                self.result_low = hw1 & 0x8000 != 0 && hw0 & 3 & 1 != 0;
                self.result_frac = frac;
            } else if hw0 >> 2 & 3 == 2 {
                // Session 54: the second register's input without bit 15 is squared: × its own top
                // half, signed, rounding down (session 8's 0 came with the second at 0).
                if coef != 0 {
                    self.guess("the second register squared, with a coefficient");
                }
                let full = self.second as i64 * (self.second >> 16) as i64;
                let p = full >> 15;
                self.result = p.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
                self.result_low = false;
                self.result_frac = full & 0x7FFF != 0 && self.result as i64 == p;
            } else if hw0 & 0xC != 0 {
                self.result = 0; // sessions 7–8: these write, and write 0 without bit 15
                self.result_low = false;
                self.result_frac = false;
            }

            // The kind: a load, or a store of a register as the step began. Format 01's third
            // halfword is a second operand of the same kinds (session 29), acting first. When both
            // reach 0x200 up (the banked half), the second takes the first's word: the word it
            // reads, or the register it stores; a ring operand beside one there takes its own
            // (session 30), and two ring operands each take their own (session 32).
            if format == 1 {
                let (kind2, addr2) = (hw2 >> 10 & 7, hw2 & 0x3FF);
                // Session 40: a second operand in the 16-bit area takes its own word.
                let area = 0x380..0x3C0;
                if kind != 0 && kind2 != 0 && area.contains(&addr) && addr2 >= 0x200 {
                    self.guess("format 01 with a first operand in the 16-bit area");
                }
                if kind != 0
                    && kind2 != 0
                    && addr >= 0x200
                    && addr2 >= 0x200
                    && !area.contains(&addr2)
                {
                    let word = match kind {
                        1 => before.0 as u32,
                        2 => before.1 as u32,
                        3 => before.2 as u32,
                        _ => self.read(addr),
                    } as i32;
                    match kind2 {
                        4 => self.x = word,
                        5 => self.b = word,
                        6 => self.r = word,
                        7 => self.c = word,
                        _ => {} // two stores: only the first landed (session 29)
                    }
                } else {
                    self.operand(kind2, addr2, before);
                }
            }
            if format != 3 || kind != 3 {
                self.operand(kind, addr, before);
            }
            // A read request (session 32): a kind-0 step at 0x200 + a port takes the second
            // register as an address for that port and the two after it. DJFX Looper gives the
            // address just before, and reads the three ports just after. Sessions 32 and 35
            // measured the ports 1.07's five effects use, session 47 those of MFX 20 and 21.
            // The second place's requests are 0x28 higher (session 49: 0x232 and 0x247 read as
            // 0x20A does, with either place's table).
            if format != 3 && kind == 0 && (0x20A..0x220).contains(&addr) {
                if !MEASURED_PORTS.contains(&addr) {
                    self.guess("a read request at a port sessions 32, 35 and 47 didn't measure");
                }
                self.read_address[(addr - 0x200) as usize] = Some(before.1 as u32);
            }
            if format != 3 && kind == 0 && (0x20A + SECOND..0x220 + SECOND).contains(&addr) {
                if !MEASURED_PORTS.contains(&(addr - SECOND)) {
                    self.guess("a read request at a port sessions 32, 35 and 47 didn't measure");
                }
                self.read_address[(addr - 0x200) as usize] = Some(before.1 as u32);
            }

            if format == 3 {
                if kind == 3 {
                    ends = true;
                } else if self.holds(addr & 0xF, false) {
                    // On at step pc + 1 + distance; 0 and 1 skip nothing (session 13).
                    jump = Some(pc + 1 + (addr as usize >> 4).max(1));
                }
            }
        }

        if let Some((v, carry, overflow, third)) = write {
            if third {
                self.third = v;
            } else {
                self.second = v;
            }
            self.written = v;
            self.carry = carry;
            self.overflow = overflow;
        }
        self.lagged = [
            self.lagged[1],
            (self.written, self.second, self.carry, self.overflow),
        ];
        (jump, ends)
    }
}

impl Core {
    /// A memory operand: kind 4 loads X, 1–3 store the result, the second or the third register
    /// as they stood before the step, 5–7 set B, R or C (R left alone by 7: session 26).
    fn operand(&mut self, kind: u16, addr: u16, before: (i32, i32, i32)) {
        match kind {
            4 => self.x = self.read(addr) as i32,
            1 => self.write(addr, before.0 as u32),
            2 => self.write(addr, before.1 as u32),
            3 => self.write(addr, before.2 as u32),
            5 => self.b = self.read(addr) as i32,
            6 => self.r = self.read(addr) as i32,
            7 => self.c = self.read(addr) as i32,
            _ => {}
        }
    }

    /// The delay memory's transfers, once a sample (session 29): with a table in the working RAM
    /// (a control word, then one word a port: [`TABLES`]), data words from the first write port are
    /// written to, and from the first read port read from, the 8 MB memory at the port's word + a
    /// pointer that goes down by one a sample, modulo 2^21. Seen with 1.07's Delay table: 0x30C
    /// reading what 0x308 held, and 0x30E what 0x309 held, 0x15886 + 4 samples before (sessions 29,
    /// 30), and 0x30A and 0x30B writing at their words (read back by a request, session 35); nothing
    /// moving with the table cleared.
    ///
    /// A table's words with bit 21 set write, those with it clear read (every one of 1.07's
    /// tables has it so; session 49: words with it set read nothing). The control word's bits 14–8
    /// are the first write port and bits 7–0 the first read port, by offset from 0x300, and each
    /// kind is numbered from its own: Delay's 0x0C writes 0x308–0x30B and reads 0x30C–0x30F
    /// (sessions 29–31); Comp's 0x0A writes 0x308 and 0x309 and reads 0x30A and 0x30B; Reverb's
    /// 0x08 writes 0x308–0x314 and reads 0x308–0x31C, its 13 stores and its 21 loads (1.07's
    /// tables and programs, session 48). All the writes go first, so a port both takes what the
    /// program stored there and gives it the read (Reverb loads each before storing it). A table
    /// runs to its first zero word, 40 at most (Filter+Drive's 40 writes). Guesses: reads from a
    /// port other than the fifth, and a table longer than the eight words the probe tried.
    fn delay_transfers(&mut self) {
        let active = TABLES.map(|t| self.ram[t] != 0);
        if !active.contains(&true) {
            return;
        }
        if self.delay.is_empty() {
            self.delay = vec![0; DELAY_WORDS];
        }
        let p = self.delay_pointer;
        let mut reads = [None; 0x80];
        for (&t, _) in TABLES.iter().zip(active).filter(|(_, on)| *on) {
            let control = self.ram[t];
            let length = self.ram[t + 1..t + 1 + PLACE_PORTS]
                .iter()
                .position(|&e| e == 0)
                .unwrap_or(PLACE_PORTS);
            let mut copy = [0; PLACE_PORTS];
            copy[..length].copy_from_slice(&self.ram[t + 1..t + 1 + length]);
            let words = &copy[..length];
            if length > 8 {
                self.guess("a delay table longer than eight words, to its first zero word");
            }
            let reads_from = (control & 0xFF) as usize;
            if words.iter().any(|&e| e & 0x20_0000 == 0)
                && reads_from != (control >> 8 & 0x7F) as usize + 4
            {
                self.guess("a delay table's reads from a port other than its fifth");
            }
            let at = |e: u32, late: u32| {
                (p.wrapping_add(e).wrapping_add(late) as usize) & (DELAY_WORDS - 1)
            };
            let mut port = 0x300 + (control >> 8 & 0x7F) as usize;
            for &e in words.iter().filter(|&&e| e & 0x20_0000 != 0) {
                if port < 0x380 {
                    self.delay[at(e, 0)] = self.data[port];
                }
                port += 1;
            }
            let mut port = reads_from;
            for &e in words.iter().filter(|&&e| e & 0x20_0000 == 0) {
                if port < 0x80 {
                    reads[port] = Some(self.delay[at(e, 0)]);
                }
                port += 1;
            }
        }
        // A read arrives at its port 3 samples after it is made (session 30 measured the 3
        // samples; that they are the read's and not its address's is Reverb's: its reads are 2
        // words below the next stage's writes, which 3 words further on would have overwritten).
        let slot = self.oldest;
        self.oldest = (slot + 1) % 3;
        for (port, v) in std::mem::replace(&mut self.reads[slot], reads)
            .into_iter()
            .enumerate()
        {
            if let Some(v) = v {
                self.data[0x300 + port] = v;
            }
        }
        // A read address gives its port the word there, the next port the word after (older),
        // and the third the fraction, 12 bits from bit 19: as a count stored at 0x308 came back
        // 7 and 8 samples later for 0x308's word + 2 (session 32), one sample more than the
        // table's read ports take.
        for (port, a) in self.read_address.into_iter().enumerate() {
            let Some(a) = a else { continue };
            let word =
                |n: u32| (p.wrapping_add(a >> 12).wrapping_add(n + 4) as usize) & (DELAY_WORDS - 1);
            let (s0, s1) = (self.delay[word(0)], self.delay[word(1)]);
            let at = 0x300 + port;
            if at + 2 < 0x380 {
                self.data[at] = s0;
                self.data[at + 1] = s1;
                self.data[at + 2] = (a & 0xFFF) << 19;
            }
        }
        self.delay_pointer = p.wrapping_sub(1);
    }
}

impl Default for Core {
    fn default() -> Self {
        Core::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Steps as the probe wrote them (scripts/wsp-probe.py).
    fn op(kind: u16, bit15: bool, addr: u16, coef: u16, hw0: u16, scale: u16) -> [u16; 3] {
        [
            hw0,
            (if bit15 { 0x8000 } else { 0 }) | scale << 13 | kind << 10 | addr,
            coef,
        ]
    }
    fn load(a: u16) -> [u16; 3] {
        op(4, false, a, 0x4000, 0, 0)
    }
    fn product(coef: u16) -> [u16; 3] {
        op(0, true, 0x2F0, coef, 0, 0)
    }
    fn store(a: u16, f: u16) -> [u16; 3] {
        op(f, false, a, 0x4000, 0, 0)
    }
    const PLAIN: [u16; 3] = [0, 0x02F0, 0x4000];
    fn preset(coef: u16) -> [u16; 3] {
        op(0, false, 0x2F0, coef, 0x0060, 0)
    }

    /// A core with the probe's words at 0x2F0–0x2F7 and `program`, run for `samples`.
    fn run(program: &[[u16; 3]], samples: usize) -> Core {
        let mut c = Core::new();
        for (a, v) in [
            (0x2F0, 0x4000_0000u32),
            (0x2F3, 0xC000_0000),
            (0x2F5, 0x6000_0000),
            (0x2F6, 0x0800_0000),
            (0x2F7, 0x2000_0000),
        ] {
            c.data[a] = v;
        }
        c.program[..program.len()].copy_from_slice(program);
        for _ in 0..samples {
            c.run_sample();
        }
        c
    }

    #[test]
    fn the_base_multiplies_the_word_loaded_before_it() {
        // Session 6–7: a load, a product × 0.5 (0x30000000), stored; × 0.125 is 0x0C000000.
        let c = run(
            &[
                load(0x2F5),
                product(0x4000),
                store(0x300, 1),
                product(0x1000),
                store(0x301, 1),
            ],
            2,
        );
        assert_eq!(c.data[0x300], 0x3000_0000);
        assert_eq!(c.data[0x301], 0x0C00_0000);
    }

    #[test]
    fn a_loading_step_multiplies_the_word_held_before_it() {
        // Session 6: with bit 15 set, a load's product is of the X from before the load.
        let c = run(
            &[
                op(4, true, 0x2F5, 0x4000, 0, 0),
                store(0x300, 1),
                op(4, true, 0x2F6, 0x4000, 0, 0),
                store(0x301, 1),
            ],
            3,
        );
        assert_eq!(c.data[0x300], 0x0400_0000); // the 0x08000000 loaded at the end of the sample before
        assert_eq!(c.data[0x301], 0x3000_0000);
    }

    #[test]
    fn scale_and_saturation() {
        // Session 9: × 16; sessions 11: −1 and 0x7FFF.
        let c = run(
            &[
                load(0x2F6),
                op(0, true, 0x2F0, 0x1000, 0, 3),
                store(0x300, 1),
                load(0x2F5),
                product(0x8000),
                store(0x301, 1),
                product(0x7FFF),
                store(0x302, 1),
                op(0, true, 0x2F0, 0x4000, 0, 3),
                store(0x303, 1),
            ],
            2,
        );
        assert_eq!(c.data[0x300], 0x1000_0000);
        assert_eq!(c.data[0x301], 0xA000_0000);
        assert_eq!(c.data[0x302], 0x5FFF_4000);
        assert_eq!(c.data[0x303], 0x7FFF_FFFF);
    }

    #[test]
    fn a_product_is_scaled_before_its_low_bits_drop() {
        // Session 37: X × the coefficient × the scale, shifted right by 15 after the scale and
        // rounded down; each result as the chip stored it.
        for (x, coef, scale, want) in [
            (3u32, 0x4000u16, 0u16, 1u32),
            (5, 0x4000, 0, 2),
            (0xFFFF_FFFD, 0x4000, 0, 0xFFFF_FFFE),
            (3, 0xC000, 0, 0xFFFF_FFFE),
            (3, 0x4000, 1, 3),
            (3, 0x4000, 3, 24),
            (0x7FFF_FFFF, 0x4000, 1, 0x7FFF_FFFF),
            (0x4000, 0x0001, 1, 1),
            (0xFFFF_FFFF, 0x0001, 0, 0xFFFF_FFFF),
            (0x1234_5679, 0x4000, 0, 0x091A_2B3C),
        ] {
            let mut c = run(
                &[
                    load(0x2F9),
                    PLAIN,
                    PLAIN,
                    op(0, true, 0x2F0, coef, 0, scale),
                    PLAIN,
                    store(0x260, 1),
                ],
                0,
            );
            c.data[0x2F9] = x;
            c.run_sample();
            c.run_sample();
            assert_eq!(
                c.data[0x260], want,
                "{x:#x} × {coef:#x}, scale field {scale}"
            );
        }
    }

    #[test]
    fn a_product_with_c_low_half_scales_first_without_c_lowest_byte() {
        // Session 38: X × C's low half (bits 1–0 = 1, bit 15) × the scale, shifted right by 16
        // after the scale; C's lowest 8 bits take no part.
        for (x, c_word, scale, want) in [
            (3u32, 0x0000_8000u32, 0u16, 1u32),
            (3, 0x8000, 1, 3),
            (3, 0x8000, 2, 6),
            (3, 0x8000, 3, 24),
            (0xFFFF_FFFD, 0x8000, 2, 0xFFFF_FFFA),
            (0x1234_5679, 0x0001, 2, 0),
        ] {
            let mut c = run(
                &[
                    op(7, false, 0x2FA, 0, 0, 0),
                    load(0x2F9),
                    PLAIN,
                    PLAIN,
                    op(0, true, 0x2F0, 0, 0x0001, scale),
                    PLAIN,
                    store(0x260, 1),
                ],
                0,
            );
            c.data[0x2F9] = x;
            c.data[0x2FA] = c_word;
            c.run_sample();
            c.run_sample();
            assert_eq!(
                c.data[0x260], want,
                "{x:#x} × C {c_word:#x}, scale field {scale}"
            );
        }
    }

    /// The session 40 programs' area: the words the CPU's 32-bit writes left at 0x380–0x385.
    fn with_area(program: &[[u16; 3]]) -> Core {
        let mut c = run(program, 0);
        c.data[0x2F1] = 0x1000_0000;
        for (i, v) in [0x4000u32, 0x5678, 0xC000, 0x7FFF, 0x0001, 0x8000]
            .into_iter()
            .enumerate()
        {
            c.data[0x380 + i] = v | v << 16;
        }
        c.run_sample();
        c.run_sample();
        c
    }

    #[test]
    fn a_load_from_the_16_bit_area_gets_the_halfword_on_top() {
        // Session 40: X from 0x380–0x385, × 1.0.
        let mut program = Vec::new();
        for i in 0..6 {
            program.extend([
                load(0x380 + i),
                PLAIN,
                PLAIN,
                op(0, true, 0x2F0, 0x4000, 0, 1),
                PLAIN,
                PLAIN,
                PLAIN,
                store(0x260 + i, 1),
            ]);
        }
        let c = with_area(&program);
        assert_eq!(
            c.data[0x260..0x266],
            [
                0x4000_0000,
                0x5678_0000,
                0xC000_0000,
                0x7FFF_0000,
                0x0001_0000,
                0x8000_0000
            ]
        );
        assert!(c.unmodelled().is_empty(), "{:?}", c.unmodelled());
    }

    #[test]
    fn c_from_the_16_bit_area_has_no_low_half() {
        // Session 40: C from the area, X = 0x10000000 × V (C's top half), then × C's low half.
        for (hw0, bit15, from, want) in [
            (
                1u16,
                false,
                [0x380u16, 0x381, 0x382, 0x383],
                [0x0800_0000u32, 0x0ACF_0000, 0xF800_0000, 0x0FFF_E000],
            ),
            (1, true, [0x380, 0x381, 0x384, 0x385], [0; 4]),
        ] {
            let mut program = Vec::new();
            for (i, a) in from.into_iter().enumerate() {
                program.extend([
                    op(7, false, a, 0, 0, 0),
                    load(0x2F1),
                    PLAIN,
                    PLAIN,
                    op(0, bit15, 0x2F0, 0, hw0, 0),
                    PLAIN,
                    PLAIN,
                    PLAIN,
                    store(0x268 + i as u16, 1),
                ]);
            }
            let c = with_area(&program);
            assert_eq!(c.data[0x268..0x26C], want, "bit 15: {bit15}");
        }
    }

    #[test]
    fn format_01_c_from_the_16_bit_area_takes_its_own_word() {
        // Session 40: X from 0x2F1 and C from 0x381 in one step; X × V, then X × 1.0.
        let c = with_area(&[
            [0x4000, 4 << 10 | 0x2F1, 7 << 10 | 0x381],
            PLAIN,
            PLAIN,
            op(0, false, 0x2F0, 0, 1, 0),
            PLAIN,
            PLAIN,
            PLAIN,
            store(0x270, 1),
            op(0, true, 0x2F0, 0x4000, 0, 1),
            PLAIN,
            PLAIN,
            PLAIN,
            store(0x271, 1),
        ]);
        assert_eq!(c.data[0x270..0x272], [0x0ACF_0000, 0x1000_0000]);
        assert!(c.unmodelled().is_empty(), "{:?}", c.unmodelled());
    }

    #[test]
    fn core_0_format_10_forms_write_as_in_format_00() {
        // Session 41: X 0x30000000, the result X × 0.5, the third register 0x08000000, the second
        // `second` << 16, C, R and B 0x01234567; the format 10 step; the result, the second and
        // the third register stored, and the second two and three steps after the step at 0x264.
        let k = |kind: u16, a: u16| op(kind, false, a, 0, 0, 0);
        for (test, second, want, after) in [
            (
                [0x8200, 0x0008, 0],
                0x1000,
                [0x0123_4567u32, 0x0800_0000],
                0x5A5A_5A5A,
            ),
            (
                [0x8200, 0x0008, 0],
                0xA000,
                [0xA000_0000, 0x0800_0000],
                0x5A5A_5A5A,
            ),
            (
                [0x8400, 0x0001, 0],
                0x1000,
                [0x1000_0000, 0x0800_0000],
                0x5A5A_5A5A,
            ),
            (
                [0x8400, 0x0031, 0],
                0x1000,
                [0x1000_0000, 0x0800_0000],
                0x1000_0000,
            ),
            (
                [0x9060, 0x0008, 0x1234],
                0x1000,
                [0x1000_0000, 0x1234_0000],
                0x5A5A_5A5A,
            ),
            (
                [0x9060, 0x0008, 0x1234],
                0xA000,
                [0xA000_0000, 0x0800_0000],
                0x5A5A_5A5A,
            ),
        ] {
            let mut program = vec![
                k(4, 0x2F5),
                product(0x4000),
                op(0, false, 0x2F0, 0x0800, 0x1060, 0),
                op(0, false, 0x2F0, second, 0x0060, 0),
                k(7, 0x2F3),
                k(6, 0x2F1),
                k(5, 0x2F2),
                PLAIN,
                PLAIN,
                test,
            ];
            if test[1] == 0x0031 {
                program.extend([PLAIN, store(0x264, 2), store(0x265, 2)]);
            }
            program.extend([PLAIN, store(0x260, 1), store(0x261, 2), store(0x262, 3)]);
            let mut c = run(&program, 0);
            for (a, v) in [
                (0x2F1, 0x4000_0000u32),
                (0x2F2, 0x0123_4567),
                (0x2F3, 0x1000_1000),
                (0x2F5, 0x3000_0000),
                (0x264, 0x5A5A_5A5A),
                (0x265, 0x5A5A_5A5A),
            ] {
                c.data[a] = v;
            }
            c.run_sample();
            c.run_sample();
            assert_eq!(c.data[0x260], 0x1800_0000, "{test:04x?}");
            assert_eq!(
                c.data[0x261..0x263],
                want,
                "{test:04x?}, the second {second:#x}"
            );
            assert_eq!(c.data[0x264..0x266], [after; 2], "{test:04x?}");
            assert!(c.unmodelled().is_empty(), "{:?}", c.unmodelled());
        }
    }

    #[test]
    fn core_0_format_01_forms_take_the_registers_before_the_step() {
        // Session 42: X 0x30000000, the result X × 0.5, the third register 0x08000000, the second
        // 0x10000000, C 0x20000000 (V 0.25), R, B 0x01234567; the format 01 step; then the result,
        // the second and the third register stored, X × V and X.
        let k = |kind: u16, a: u16| op(kind, false, a, 0, 0, 0);
        for (hw0, scale, (k1, a1), (k2, a2), want) in [
            (
                0x4073u16,
                1u16,
                (4u16, 0x2F6u16),
                (7u16, 0x380u16),
                [
                    0x0091_A2B3u32,
                    0x1800_0000,
                    0x0800_0000,
                    0x0400_0000,
                    0x0200_0000,
                ],
            ),
            (
                0x4079,
                1,
                (4, 0x2F6),
                (7, 0x380),
                [
                    0x0800_0000,
                    0x1800_0000,
                    0x0800_0000,
                    0x0400_0000,
                    0x0200_0000,
                ],
            ),
            (
                0x407B,
                1,
                (4, 0x2F6),
                (7, 0x380),
                [
                    0x0400_0000,
                    0x1800_0000,
                    0x0800_0000,
                    0x0400_0000,
                    0x0200_0000,
                ],
            ),
            (
                0x417B,
                0,
                (5, 0x2F7),
                (7, 0x380),
                [
                    0x0200_0000,
                    0x4800_0000,
                    0x0800_0000,
                    0x3000_0000,
                    0x1800_0000,
                ],
            ),
            (
                0x4600,
                0,
                (7, 0x2F4),
                (4, 0x381),
                [
                    0x1800_0000,
                    0x1000_0000,
                    0x0800_0000,
                    0x0800_0000,
                    0x0600_0000,
                ],
            ),
            (
                0x4073,
                1,
                (1, 0x266),
                (7, 0x380),
                [
                    0x0091_A2B3,
                    0x1800_0000,
                    0x0800_0000,
                    0x3000_0000,
                    0x1800_0000,
                ],
            ),
        ] {
            let program = [
                k(4, 0x2F5),
                product(0x4000),
                op(0, false, 0x2F0, 0x0800, 0x1060, 0),
                op(0, false, 0x2F0, 0x1000, 0x0060, 0),
                k(7, 0x2F3),
                k(6, 0x2F1),
                k(5, 0x2F2),
                PLAIN,
                PLAIN,
                [hw0, scale << 13 | k1 << 10 | a1, k2 << 10 | a2],
                PLAIN,
                PLAIN,
                PLAIN,
                store(0x260, 1),
                store(0x261, 2),
                store(0x262, 3),
                op(0, false, 0x2F0, 0, 0x0001, 0),
                PLAIN,
                PLAIN,
                PLAIN,
                store(0x264, 1),
                op(0, true, 0x2F0, 0x4000, 0, 1),
                PLAIN,
                PLAIN,
                PLAIN,
                store(0x263, 1),
            ];
            let mut c = run(&program, 0);
            for (a, v) in [
                (0x2F1, 0x4000_0000u32),
                (0x2F2, 0x0123_4567),
                (0x2F3, 0x2000_0000),
                (0x2F4, 0x6000_0000),
                (0x2F5, 0x3000_0000),
                (0x2F6, 0x0400_0000),
                (0x2F7, 0x00AB_CDEF),
                (0x266, 0x5A5A_5A5A),
                (0x380, 0x4000_4000),
                (0x381, 0x0800_0800),
            ] {
                c.data[a] = v;
            }
            c.run_sample();
            c.run_sample();
            assert_eq!(
                c.data[0x260..0x265],
                want,
                "{hw0:#06x}, first operand kind {k1}"
            );
            if k1 == 1 {
                assert_eq!(c.data[0x266], 0x1800_0000);
            }
            assert!(c.unmodelled().is_empty(), "{:?}", c.unmodelled());
        }
    }

    #[test]
    fn the_mfx_format_01_forms_write_as_in_format_00() {
        // Session 45: the registers set as in session 42, the step (bit 15 clear, scale ×1), then
        // the result, the second and the third register stored, X × V and X. A store of the second
        // register by the step itself, in the ring, fills it with the second as it was before.
        let k = |kind: u16, a: u16| op(kind, false, a, 0, 0, 0);
        let same = [
            0x1800_0000u32,
            0x2800_0000,
            0x0800_0000,
            0x0400_0000,
            0x0200_0000,
        ];
        for (hw0, (k1, a1), (k2, a2), want) in [
            (
                0x4071u16,
                (4u16, 0x2F6u16),
                (7u16, 0x380u16),
                [
                    0x0C00_0000u32,
                    0x1800_0000,
                    0x0800_0000,
                    0x0400_0000,
                    0x0200_0000,
                ],
            ),
            (
                0x4100,
                (4, 0x2F6),
                (7, 0x380),
                [
                    0x1800_0000,
                    0x3000_0000,
                    0x0800_0000,
                    0x0400_0000,
                    0x0200_0000,
                ],
            ),
            (
                0x4170,
                (7, 0x2F4),
                (5, 0x381),
                [
                    0x1800_0000,
                    0x4800_0000,
                    0x0800_0000,
                    0x3000_0000,
                    0x2400_0000,
                ],
            ),
            (
                0x4290,
                (4, 0x2F6),
                (2, 0x050),
                [
                    0x1800_0000,
                    0xF123_4567,
                    0x0800_0000,
                    0x0400_0000,
                    0x0100_0000,
                ],
            ),
            (0x4470, (4, 0x2F6), (7, 0x380), same),
            (
                0x4470,
                (6, 0x2F1),
                (5, 0x381),
                [
                    0x1800_0000,
                    0x2800_0000,
                    0x0800_0000,
                    0x3000_0000,
                    0x0C00_0000,
                ],
            ),
            (
                0x4471,
                (4, 0x2F6),
                (7, 0x380),
                [
                    0x0C00_0000,
                    0x2800_0000,
                    0x0800_0000,
                    0x0400_0000,
                    0x0200_0000,
                ],
            ),
            (
                0x44B0,
                (4, 0x2F6),
                (2, 0x050),
                [
                    0x1800_0000,
                    0xE000_0000,
                    0x0800_0000,
                    0x0400_0000,
                    0x0100_0000,
                ],
            ),
            (
                0x5070,
                (2, 0x266),
                (2, 0x050),
                [
                    0x1800_0000,
                    0x1000_0000,
                    0x1800_0000,
                    0x3000_0000,
                    0x0C00_0000,
                ],
            ),
            (
                0x5570,
                (4, 0x2F6),
                (7, 0x380),
                [
                    0x1800_0000,
                    0x1000_0000,
                    0x2000_0000,
                    0x0400_0000,
                    0x0200_0000,
                ],
            ),
            (
                0x6170,
                (5, 0x2F7),
                (2, 0x050),
                [
                    0x1800_0000,
                    0x4800_0000,
                    0x0800_0000,
                    0x3000_0000,
                    0x0C00_0000,
                ],
            ),
        ] {
            let program = [
                k(4, 0x2F5),
                product(0x4000),
                op(0, false, 0x2F0, 0x0800, 0x1060, 0),
                op(0, false, 0x2F0, 0x1000, 0x0060, 0),
                k(7, 0x2F3),
                k(6, 0x2F1),
                k(5, 0x2F2),
                PLAIN,
                PLAIN,
                [hw0, k1 << 10 | a1, k2 << 10 | a2],
                PLAIN,
                PLAIN,
                PLAIN,
                store(0x260, 1),
                store(0x261, 2),
                store(0x262, 3),
                op(0, false, 0x2F0, 0, 0x0001, 0),
                PLAIN,
                PLAIN,
                PLAIN,
                store(0x264, 1),
                op(0, true, 0x2F0, 0x4000, 0, 1),
                PLAIN,
                PLAIN,
                PLAIN,
                store(0x263, 1),
            ];
            let mut c = run(&program, 0);
            for (a, v) in [
                (0x2F1, 0x4000_0000u32),
                (0x2F2, 0x0123_4567),
                (0x2F3, 0x2000_0000),
                (0x2F4, 0x6000_0000),
                (0x2F5, 0x3000_0000),
                (0x2F6, 0x0400_0000),
                (0x2F7, 0x00AB_CDEF),
                (0x266, 0x5A5A_5A5A),
                (0x380, 0x4000_4000),
                (0x381, 0x0800_0800),
            ] {
                c.data[a] = v;
            }
            c.data[..0x200].fill(0x5A5A_5A5A);
            for _ in 0..600 {
                c.run_sample();
            }
            assert_eq!(
                c.data[0x260..0x265],
                want,
                "{hw0:#06x}, operands {k1} and {k2}"
            );
            if k2 == 2 {
                assert!(
                    c.data[..0x200].iter().all(|&w| w == 0x1000_0000),
                    "{hw0:#06x}: the ring"
                );
            }
            if a1 == 0x266 {
                assert_eq!(c.data[0x266], 0x1000_0000);
            }
            assert!(
                c.unmodelled().is_empty(),
                "{hw0:#06x}: {:?}",
                c.unmodelled()
            );
        }
    }

    #[test]
    fn the_ring_goes_down_one_word_a_sample() {
        // Sessions 2–4: a store at ring address 0 writes one word lower each sample.
        let mut c = run(&[load(0x2F5), product(0x4000), store(0x000, 1)], 0);
        c.base = 0x100;
        for _ in 0..3 {
            c.run_sample();
        }
        assert_eq!(
            (c.data[0x100], c.data[0x0FF], c.data[0x0FE]),
            (0x3000_0000, 0x3000_0000, 0x3000_0000)
        );
        assert_eq!(c.data[0x0FD], 0);
        // A word stored at ring address 0 is read at ring address 1 the sample after: a delay.
        assert_eq!(c.index(1), 0x0FE);
    }

    #[test]
    fn the_small_ring_moves_with_the_base_and_wraps_in_64_words() {
        // Session 43: a marker core 1 stored at 0x210 each sample left a trail behind it (0x210's
        // marker at two words, then 0x212's at two, ...), wrapping from 0x23F to 0x200, and
        // nothing past 0x23F: what is stored at a is read at a + 1 the sample after.
        let mut c = run(&[load(0x2F5), product(0x4000), store(0x210, 1)], 0);
        c.base = 0x100;
        let at = c.index(0x210);
        c.run_sample();
        assert_eq!(c.data[at], 0x3000_0000);
        assert_eq!(c.index(0x211), at);
        c.base = 0x101;
        assert_eq!(
            (c.index(0x23F), c.index(0x200), c.index(0x240)),
            (0x200, 0x201, 0x240)
        );
    }

    #[test]
    fn bits_6_4_choose_what_the_second_register_takes() {
        // Sessions 12, 15, 16, 22: 6 the coefficient << 16, 4 << 8, 5 << 12, 3 X, 7 the result, 2 the third.
        for (hw0, want) in [
            (0x0060, 0x1000_0000u32),
            (0x0040, 0x0010_0000),
            (0x0050, 0x0100_0000),
            (0x0030, 0x6000_0000),
            (0x0070, 0x3000_0000),
        ] {
            let c = run(
                &[
                    load(0x2F5),
                    product(0x4000),
                    op(0, false, 0x2F0, 0x1000, hw0, 0),
                    store(0x300, 2),
                ],
                2,
            );
            assert_eq!(c.data[0x300], want, "{hw0:#06x}");
        }
        // Bit 13 writes 0; bits 6–4 = 0 leave it alone.
        let c = run(
            &[
                preset(0x1000),
                op(0, false, 0x2F0, 0, 0x2000, 0),
                store(0x300, 2),
                preset(0x1000),
                PLAIN,
                store(0x301, 2),
            ],
            1,
        );
        assert_eq!((c.data[0x300], c.data[0x301]), (0, 0x1000_0000));
    }

    #[test]
    fn format_10_writes_the_second_register_when_its_condition_holds() {
        // Session 22: 0x8060 at 0x008 (≥ 0) writes; at 0x006 (6) and 0x009 (< 0) it doesn't; 0x8100: 0 + X,
        // 0x8960: the coefficient << 16 − X.
        let block = |f10: [u16; 3]| {
            run(
                &[
                    load(0x2F5),
                    product(0x4000),
                    preset(0x1000),
                    PLAIN,
                    f10,
                    PLAIN,
                    store(0x300, 2),
                ],
                2,
            )
            .data[0x300]
        };
        assert_eq!(block([0x8060, 0x008, 0x4000]), 0x4000_0000);
        assert_eq!(block([0x8060, 0x006, 0x4000]), 0x1000_0000);
        assert_eq!(block([0x8060, 0x009, 0x4000]), 0x1000_0000);
        assert_eq!(block([0x8060, 0x00A, 0x4000]), 0x4000_0000);
        assert_eq!(block([0x8060, 0x000, 0x4000]), 0x1000_0000);
        assert_eq!(block([0x8000, 0x008, 0x4000]), 0);
        assert_eq!(block([0x8010, 0x008, 0x4000]), 0x1000_0000);
        assert_eq!(block([0x8100, 0x008, 0x0000]), 0x6000_0000);
        assert_eq!(block([0x8900, 0x008, 0x0000]), 0xA000_0000);
        assert_eq!(block([0x8960, 0x008, 0x1000]), 0xB000_0000);
        assert_eq!(block([0x8070, 0x008, 0x4000]), 0x3000_0000);
    }

    #[test]
    fn format_11_jumps_by_bits_9_4_after_one_more_step_on_the_lagged_register() {
        // Session 13: after format 11 at step n, step n + 1 runs and the pass goes on at n + 1 + (address >> 4).
        let mut program = vec![preset(0x1000), PLAIN, PLAIN, [0xC000, 0x038, 0]]; // ≥ 0 holds: distance 3
        for k in 0..6 {
            program.push(store(0x300 + k, 2));
        }
        let mut c = run(&program, 0);
        c.data[0x300..0x306].fill(0x005A_5A00);
        c.run_sample();
        assert_eq!(
            &c.data[0x300..0x306],
            &[
                0x1000_0000,
                0x005A_5A00,
                0x005A_5A00,
                0x1000_0000,
                0x1000_0000,
                0x1000_0000
            ]
        );
        // Session 19: the step right before format 11 isn't seen; the one before that is.
        let lag = |plains: usize| {
            let mut p = vec![preset(0x8000)]; // negative
            p.push(preset(0x1000)); // then positive
            p.extend(std::iter::repeat_n(PLAIN, plains));
            p.extend([[0xC000, 0x028, 0], store(0x300, 2), store(0x301, 2)]); // ≥ 0: skip one
            let mut c = run(&p, 0);
            c.data[0x301] = 0x005A_5A00;
            c.run_sample();
            c.data[0x301] == 0x005A_5A00
        };
        assert!(!lag(0)); // saw the negative value
        assert!(lag(1));
    }

    #[test]
    fn subtraction_sets_the_carry_code_4_tests() {
        // Sessions 19–20: 0xE960 with X = 0 (0x10000000 − 0, nothing borrowed) sets it; with X = 0x60000000 not.
        let jumped = |x_at: u16| {
            let mut c = run(
                &[
                    load(x_at),
                    PLAIN,
                    [0xE960, 0x000, 0x1000],
                    PLAIN,
                    [0xC000, 0x024, 0],
                    store(0x300, 2),
                    store(0x301, 2),
                ],
                0,
            );
            c.data[0x301] = 0x005A_5A00;
            c.run_sample();
            c.run_sample();
            c.data[0x301] == 0x005A_5A00
        };
        assert!(jumped(0x2F4));
        assert!(!jumped(0x2F5));
    }

    #[test]
    fn bits_3_2_pick_the_multiplier_input() {
        // Session 22: 8 the coefficient × the second register, 12 × the result as the step before left it.
        let c = run(
            &[
                load(0x2F5),
                product(0x4000),
                preset(0x4000),
                PLAIN,
                op(0, true, 0x2F0, 0x1000, 8, 0),
                store(0x300, 1),
                op(0, true, 0x2F0, 0x1000, 12, 0),
                store(0x301, 1),
            ],
            2,
        );
        assert_eq!(c.data[0x300], 0x0800_0000);
        assert_eq!(c.data[0x301], 0x0100_0000);
    }

    #[test]
    fn the_second_register_s_input_without_bit_15_is_squared() {
        // Session 54: 0x0008 (the second register's input, bits 1–0 = 0, no bit 15, coefficient 0)
        // writes the second × its own top half, rounding down, as PHASER, FLANGER and VINYL SIM
        // use it. Session 8 saw 0 with the second at 0.
        let squared = |second: u16, low: u16| {
            let c = run(
                &[
                    preset(second),
                    [0x0440, 0x02F0, low],
                    PLAIN,
                    [0x0008, 0x02F0, 0],
                    PLAIN,
                    PLAIN,
                    PLAIN,
                    store(0x300, 1),
                ],
                1,
            );
            c.data[0x300]
        };
        assert_eq!(squared(0xA000, 0), 0x4800_0000);
        // 0xA0010100 × 0xA001 is 0x23FF3FA10100, which 2^15 doesn't divide: rounded down.
        assert_eq!(squared(0xA001, 0x01), 0x47FE_7F42);
        assert_eq!(squared(0, 0), 0);
    }

    #[test]
    fn a_negated_result_takes_the_bits_its_product_shifted_off() {
        // Session 54: PHASER's 0x04F0 after its square gave one less than the negated result; with
        // nothing shifted off, the exact negation (session 23's 0xD0000000).
        let negated = |second: u16, low: u16| {
            let c = run(
                &[
                    preset(second),
                    [0x0440, 0x02F0, low],
                    PLAIN,
                    [0x0008, 0x02F0, 0],
                    PLAIN,
                    [0x00F0, 0x02F0, 0x4000],
                    PLAIN,
                    store(0x300, 2),
                ],
                1,
            );
            c.data[0x300]
        };
        assert_eq!(negated(0xA000, 0), 0xB800_0000);
        assert_eq!(negated(0xA001, 0x01), !0x47FE_7F42u32);
    }

    #[test]
    fn a_program_reads_the_constants() {
        // Session 21: powers of two at 0x3C0–0x3D7, π/4 at 0x3DC, 0 above 0x3DF.
        let c = run(
            &[
                load(0x3D6),
                op(0, true, 0x2F0, 0x4000, 0, 1),
                store(0x300, 1),
                load(0x3DC),
                op(0, true, 0x2F0, 0x4000, 0, 1),
                store(0x301, 1),
                load(0x3E5),
                op(0, true, 0x2F0, 0x4000, 0, 1),
                store(0x302, 1),
            ],
            1,
        );
        assert_eq!(
            (c.data[0x300], c.data[0x301], c.data[0x302]),
            (0x4000_0000, 0x6487_ED00, 0)
        );
    }

    #[test]
    fn the_boot_programs_last_step_ends_the_pass_after_one_more() {
        // Session 11: format 11, kind 3, at 0x3F1: the step after it runs, nothing later.
        let mut program = vec![
            load(0x2F5),
            product(0x4000),
            [0xC000, 0x0FF1, 0],
            store(0x300, 1),
            store(0x301, 1),
        ];
        program.resize(1530, PLAIN);
        program.push(store(0x302, 1));
        let c = run(&program, 1);
        assert_eq!(
            (c.data[0x300], c.data[0x301], c.data[0x302]),
            (0x3000_0000, 0, 0)
        );
    }

    /// Session 23's observer: data memory 0x000–0x2EF holding `fill`, X = 0x60000000, the result
    /// 0x30000000, the second register 0x10000000, the third `third`, then `under_test`, then stores of
    /// the result, the second and third registers at 0x300–0x302.
    fn observe(under_test: [u16; 3], third: i32) -> Core {
        let mut c = run(&[], 0);
        c.data[..0x2F0].fill(0x00C3_C300);
        c.third = third;
        // Session 23's kind 5–7 parts ran first, so the latches held the fill (sessions 24–25).
        (c.r, c.b, c.c) = (0x00C3_C300, 0x00C3_C300, 0x00C3_C300);
        c.program[..9].copy_from_slice(&[
            load(0x2F5),
            product(0x4000),
            preset(0x1000),
            PLAIN,
            under_test,
            PLAIN,
            store(0x300, 1),
            store(0x301, 2),
            store(0x302, 3),
        ]);
        c.run_sample();
        c
    }

    #[test]
    fn bits_1_0_take_the_coefficient_from_latch_c() {
        // Session 23, with R = 0x00C3C300 and V = 0x00C3 (Q15).
        let at =
            |hw0: u16, kind: u16| observe(op(kind, false, 0x2F7, 0, hw0, 0), -3584).data[0x300];
        assert_eq!(at(0x0005, 0), 0x0001_2A3B); // R × V
        assert_eq!(at(0x0009, 0), 0x0018_6000); // the second register × V
        assert_eq!(at(0x000B, 0), 0xFFFF_FFEA); // the third register × V
        assert_eq!(at(0x0002, 0), 0xFF3D_673B); // R × (V − 1.0)
        let c = observe(op(2, true, 0x2F7, 0x4000, 0x0074, 0), 0);
        assert_eq!(c.data[0x300], 0x0061_E180); // R × 0.5
        assert_eq!(c.data[0x2F7], 0x1000_0000); // the store: the second register before the step
    }

    #[test]
    fn a_condition_tests_the_last_register_write_either_register() {
        // Session 35: the second register set negative, then the third positive; format 10 0x9100
        // (the third = X) with code 9 (negative) didn't write. Without the third's write, it does.
        let third = |write_third: bool| {
            let mut c = Core::new();
            c.x = 0x6000_0000;
            let set_third = if write_third {
                [0x1060, 0x02F0, 0x0800]
            } else {
                [0; 3]
            };
            c.program[..6].copy_from_slice(&[
                [0x0060, 0x02F0, 0xA000], // the second register = 0xA0000000
                set_third,                // the third = 0x08000000
                [0, 0x02F0, 0],
                [0, 0x02F0, 0],
                [0x9100, 0x0009, 0],
                [0xC000, 0x0C00, 0],
            ]);
            c.run_sample();
            c.third
        };
        assert_eq!(third(true), 0x0800_0000);
        assert_eq!(third(false), 0x6000_0000);
    }

    #[test]
    fn bits_7_8_9_12_shape_the_register_write() {
        // Session 23: bits 6–4 = 7 (the result, 0x30000000) with bit 8, 9, 12 or 7.
        let regs = |hw0: u16| {
            let c = observe(op(0, false, 0x2F0, 0, hw0, 0), 0);
            (c.data[0x301], c.data[0x302])
        };
        assert_eq!(regs(0x0170), (0x7FFF_FFFF, 0)); // + X, saturated
        // Session 34 (seen in Voice Trans's length on the chip): with bit 13 the sum wraps.
        assert_eq!(regs(0x2170), (0x9000_0000, 0));
        assert_eq!(regs(0x0270), (0x30C3_C300, 0)); // + R
        assert_eq!(regs(0x1070), (0x1000_0000, 0x3000_0000)); // into the third register
        assert_eq!(regs(0x00F0), (0xD000_0000, 0)); // negated
        let second = |hw0: u16| observe(op(0, true, 0x2F0, 0x4000, hw0, 0), 0).data[0x301];
        assert_eq!(second(0x010C), 0x6000_0000);
        assert_eq!(second(0x020C), 0x00C3_C300);
        assert_eq!(second(0x030C), 0x00C3_C300);
    }

    #[test]
    fn kinds_5_6_7_set_b_r_c_and_nothing_else() {
        // Sessions 23–25: the word at the address goes to a latch; no register or data word moves.
        let plain = observe(op(0, false, 0x2F7, 0, 0x0070, 0), 0);
        for k in 5..=7 {
            let c = observe(op(k, false, 0x2F7, 0, 0x0070, 0), 0);
            assert_eq!(c.data[0x2F7], 0x2000_0000);
            assert_eq!(c.x, plain.x);
            assert_eq!(c.data[0x300..0x303], plain.data[0x300..0x303]);
            let latch = [c.b, c.r, c.c][k as usize - 5];
            assert_eq!(latch, 0x2000_0000);
        }
    }

    #[test]
    fn bits_10_8_pick_the_addend() {
        // Session 25: the result 0x30000000, the second register 0x10000000, X 0x60000000, the
        // third 0x11E3C000.
        let second = |hw0: u16| observe(op(0, false, 0x2F0, 0, hw0, 0), 0x11E3_C000).data[0x301];
        assert_eq!(second(0x0470), 0x4000_0000); // + the second register
        assert_eq!(second(0x0400), 0x1000_0000); // 0 + the second register
        assert_eq!(second(0x0570), 0x41E3_C000); // + the third register
        assert_eq!(second(0x0C70), 0x2000_0000); // − the second register
    }

    #[test]
    fn bits_1_0_2_take_b_times_v_minus_one() {
        // Session 25, part 16: B = 0x00880000, C = 0x00770000 (V = 0x0077).
        let mut c = observe(PLAIN, 0);
        (c.b, c.c) = (0x0088_0000, 0x0077_0000);
        c.program[4] = op(0, false, 0x2F0, 0, 0x0002, 0);
        c.run_sample();
        assert_eq!(c.data[0x300], 0xFF78_7E70);
    }

    #[test]
    fn the_r_input_and_v_read_the_latches_whatever_the_address() {
        // Session 24, part 20: R = 0x03000000, B and C = 0x04000000 (set from one word).
        let mut c = run(&[], 0);
        (c.r, c.b, c.c) = (0x0300_0000, 0x0400_0000, 0x0400_0000);
        c.data[0x2F0] = 0x4000_0000;
        c.program[..12].copy_from_slice(&[
            op(0, true, 0x010, 0x4000, 0x0004, 1),
            store(0x300, 1),
            op(0, true, 0x2F8, 0x4080, 0x0004, 1),
            store(0x301, 1),
            load(0x2F0),
            preset(0x4000),
            PLAIN,
            op(0, false, 0x010, 0, 0x0009, 0),
            store(0x302, 1),
            op(0, false, 0x010, 0, 0x0200, 0),
            PLAIN,
            store(0x303, 2),
        ]);
        c.run_sample();
        assert_eq!(c.data[0x300], 0x0300_0000);
        assert_eq!(c.data[0x301], 0x0306_0000);
        assert_eq!(c.data[0x302], 0x0200_0000); // 0x40000000 x C's top half, 0x0400
        assert_eq!(c.data[0x303], 0x0400_0000); // 0 + B
    }

    #[test]
    fn code_6_is_the_register_writes_overflow_and_e_its_opposite() {
        // Session 24, parts 17-19: 0x30000000 + 0x60000000 (saturated) or + 0x08000000, then
        // format 10 0x8060 (= 0x4000) at code 6 or E.
        let second = |x_at: u16, code: u16| {
            let mut c = run(&[], 0);
            c.data[0x2F5] = 0x6000_0000;
            c.data[0x2F6] = 0x0800_0000;
            c.program[..9].copy_from_slice(&[
                load(0x2F5),
                product(0x4000),
                load(x_at),
                PLAIN,
                op(0, false, 0x2F0, 0, 0x0170, 0),
                PLAIN,
                [0x8060, code, 0x4000],
                PLAIN,
                store(0x300, 2),
            ]);
            c.run_sample();
            c.data[0x300]
        };
        assert_eq!(second(0x2F5, 0x006), 0x4000_0000);
        assert_eq!(second(0x2F6, 0x006), 0x3800_0000);
        assert_eq!(second(0x2F5, 0x00E), 0x7FFF_FFFF);
    }

    /// Session 26's setup: C, R and B set from 0x2F6, 0x2F1, 0x2F2 in that order, X 0x60000000,
    /// the result 0x30000000, the second register 0x10000000, the third `third`; then
    /// `under_test`; the result and the second register stored at 0x300 and 0x301.
    fn session_26(c_word: u32, third: i32, under_test: [u16; 3]) -> Core {
        let mut c = run(&[], 0);
        for (a, v) in [(0x2F1, 0x0200_0000), (0x2F2, 0x0400_0000), (0x2F6, c_word)] {
            c.data[a] = v;
        }
        c.third = third;
        c.program[..12].copy_from_slice(&[
            load(0x2F5),
            product(0x4000),
            preset(0x1000),
            PLAIN,
            op(7, false, 0x2F6, 0, 0, 0),
            op(6, false, 0x2F1, 0, 0, 0),
            op(5, false, 0x2F2, 0, 0, 0),
            under_test,
            store(0x300, 1),
            store(0x301, 2),
            PLAIN,
            PLAIN,
        ]);
        c.run_sample();
        c
    }

    #[test]
    fn bits_10_8_3_6_7_add_r_the_second_and_the_third_register() {
        // Session 26, parts 13–19: bit 9 is ignored when bit 10 is set.
        let second = |hw0: u16| {
            session_26(0x0800_0000, 0x00DF_EE00, op(0, false, 0x2F9, 0, hw0, 0)).data[0x301]
        };
        assert_eq!(second(0x0300), 0x0200_0000); // R
        assert_eq!(second(0x0600), 0x1000_0000); // the second register
        assert_eq!(second(0x0700), 0x00DF_EE00); // the third register
        assert_eq!(second(0x0370), 0x3200_0000);
        assert_eq!(second(0x0670), 0x4000_0000);
        assert_eq!(second(0x0770), 0x30DF_EE00);
        assert_eq!(second(0x0B70), 0x2E00_0000);
    }

    #[test]
    fn bits_10_8_6_and_7_add_the_registers_magnitude() {
        // Session 51, parts 6, 8, 10 and 14 (the third register negative; the result 0x30000000).
        let second = |third: i32, hw0: u16| {
            session_26(0x0800_0000, third, op(0, false, 0x2F9, 0, hw0, 0)).data[0x301]
        };
        assert_eq!(second(-0x00DF_EE00, 0x0700), 0x00DF_EE00);
        assert_eq!(second(-0x00DF_EE00, 0x0770), 0x30DF_EE00);
        assert_eq!(second(-0x00DF_EE00, 0x0500), (-0x00DF_EE00i32) as u32);
        assert_eq!(second(-0x0C00_0000, 0x0700), 0x0C00_0000);
        assert_eq!(second(-0x0C00_0000, 0x0770), 0x3C00_0000);
        assert_eq!(second(-0x0C00_0000, 0x0F70), 0x2400_0000);
        assert_eq!(second(i32::MIN, 0x0700), 0x7FFF_FFFF);
    }

    #[test]
    fn bits_1_0_1_with_bit_15_take_c_low_half() {
        // Session 26, parts 5 and 7 (the step had bit 15): X × C's low half as an unsigned fraction.
        let result =
            |c_word: u32| session_26(c_word, 0, op(0, true, 0x2F0, 0, 0x0001, 0)).data[0x300];
        assert_eq!(result(0x0032_C300), 0x4920_0000);
        assert_eq!(result(0x0033_0000), 0);
        // Part 24: bits 1–0 = 2 with bit 15 and coefficient 0 gave 0.
        let c = session_26(0x0800_0000, 0, op(0, true, 0x2F9, 0, 0x0702, 0));
        assert_eq!(c.data[0x300], 0);
    }

    #[test]
    fn bits_1_0_by_mode_input_and_bit_15() {
        // Session 27: X 0x60000000, the result 0x30000000, the second register 0x10000000, the
        // third 0x08000000, R 0x40000000, B 0x04000000; C from each word in turn.
        let words = [0x1000_C000u32, 0x6000_2000, 0xC000_4000, 0];
        let products = |hw0: u16, bit15: bool, coef: u16| {
            words.map(|w| {
                let mut c = run(&[], 0);
                for (a, v) in [(0x2F1, 0x4000_0000), (0x2F2, 0x0400_0000), (0x2F6, w)] {
                    c.data[a] = v;
                }
                c.program[..11].copy_from_slice(&[
                    load(0x2F5),
                    product(0x4000),
                    preset(0x1000),
                    op(0, false, 0x2F0, 0x0800, 0x1060, 0),
                    op(7, false, 0x2F6, 0, 0, 0),
                    op(6, false, 0x2F1, 0, 0, 0),
                    op(5, false, 0x2F2, 0, 0, 0),
                    PLAIN,
                    PLAIN,
                    op(0, bit15, 0x2F0, coef, hw0, 0),
                    store(0x300, 1),
                ]);
                c.run_sample();
                c.data[0x300]
            })
        };
        // 1: the input × C's top half; with bit 15, X × the low half, unsigned.
        assert_eq!(
            products(0x000D, false, 0),
            [0x0600_0000, 0x2400_0000, 0xE800_0000, 0]
        );
        assert_eq!(
            products(0x0001, false, 0),
            [0x0C00_0000, 0x4800_0000, 0xD000_0000, 0]
        );
        assert_eq!(
            products(0x0005, false, 0),
            [0x0800_0000, 0x3000_0000, 0xE000_0000, 0]
        );
        assert_eq!(
            products(0x0009, false, 0),
            [0x0200_0000, 0x0C00_0000, 0xF800_0000, 0]
        );
        assert_eq!(
            products(0x0001, true, 0x4000),
            [0x4800_0000, 0x0C00_0000, 0x1800_0000, 0]
        );
        // 2: B × V with its sign bit set; with bit 15, B (or the third register) × the coefficient.
        assert_eq!(
            products(0x0002, false, 0),
            [0xFC80_0000, 0xFF00_0000, 0xFE00_0000, 0xFC00_0000]
        );
        assert_eq!(products(0x0002, true, 0x4000), [0x0200_0000; 4]);
        assert_eq!(products(0x0002, true, 0x2000), [0x0100_0000; 4]);
        assert_eq!(products(0x000A, true, 0x4000), [0x0400_0000; 4]);
        // 3: B or the third register × V.
        assert_eq!(
            products(0x000B, false, 0),
            [0x0100_0000, 0x0600_0000, 0xFC00_0000, 0]
        );
        assert_eq!(
            products(0x0003, false, 0),
            [0x0080_0000, 0x0300_0000, 0xFE00_0000, 0]
        );
    }

    /// Session 28's start: X 0x60000000, the result 0x30000000, the second register 0x10000000,
    /// the third 0x08000000, C from `c_word`, R 0x40000000, B 0x04000000; then `body`.
    fn session_28(c_word: u32, body: &[[u16; 3]]) -> Core {
        let mut c = run(&[], 0);
        for (a, v) in [(0x2F1, 0x4000_0000), (0x2F2, 0x0400_0000), (0x2F3, c_word)] {
            c.data[a] = v;
        }
        let start = [
            load(0x2F5),
            product(0x4000),
            preset(0x1000),
            op(0, false, 0x2F0, 0x0800, 0x1060, 0),
            op(7, false, 0x2F3, 0, 0, 0),
            op(6, false, 0x2F1, 0, 0, 0),
            op(5, false, 0x2F2, 0, 0, 0),
            PLAIN,
            PLAIN,
        ];
        c.program[..start.len()].copy_from_slice(&start);
        c.program[start.len()..start.len() + body.len()].copy_from_slice(body);
        c.run_sample();
        c
    }

    #[test]
    fn session_46_low_half_inputs_third_by_an_eighth_and_conditions() {
        // Session 46: X 0x60000000, the result 0x30000000, the second register 0x10000000, the
        // third 0x08000000 (or as given), R 0x40000000, B 0x04000000 (or as given), C from 0x2F3.
        let set = |third: u16, second: u16, c_word: u32, b_word: u32, steps: &[[u16; 3]]| {
            let mut program = vec![
                load(0x2F5),
                product(0x4000),
                op(0, false, 0x2F0, third, 0x1060, 0),
                op(0, false, 0x2F0, second, 0x0060, 0),
                op(7, false, 0x2F3, 0, 0, 0),
                op(6, false, 0x2F1, 0, 0, 0),
                op(5, false, 0x2F2, 0, 0, 0),
                PLAIN,
                PLAIN,
            ];
            program.extend_from_slice(steps);
            program.extend_from_slice(&[PLAIN, PLAIN, PLAIN, store(0x300, 1)]);
            program.extend_from_slice(&[store(0x301, 2), store(0x302, 3)]);
            let mut c = run(&program, 0);
            for (a, v) in [(0x2F1, 0x4000_0000), (0x2F2, b_word), (0x2F3, c_word)] {
                c.data[a] = v;
            }
            c.run_sample();
            c.run_sample();
            assert!(c.unmodelled().is_empty(), "{:?}", c.unmodelled());
            [c.data[0x300], c.data[0x301], c.data[0x302]]
        };
        let product = |hw0: u16, c_word: u32| {
            set(0x0800, 0x1000, c_word, 0x0400_0000, &[[hw0, 0x82F0, 0]])[0]
        };
        // Bits 1–0 = 1 with bit 15: C's low half (0.75, then 0.125) with every input.
        for (c_word, want) in [
            (
                0x1000_C000,
                [0x2400_0000u32, 0x3000_0000, 0x0C00_0000, 0x4800_0000],
            ),
            (
                0x6000_2000,
                [0x0600_0000, 0x0800_0000, 0x0200_0000, 0x0C00_0000],
            ),
        ] {
            assert_eq!(
                [0x000D, 0x0005, 0x0009, 0x0001].map(|h| product(h, c_word)),
                want
            );
        }
        // Bits 1–0 = 2, the second register's input, no bit 15: the third register × 0.125.
        for (third, c_word, b_word, want) in [
            (0x0800, 0x1000_C000, 0x0400_0000, 0x0100_0000u32),
            (0x2000, 0x1000_C000, 0x0400_0000, 0x0400_0000),
            (0x0800, 0x1000_C000, 0x1000_0000, 0x0100_0000),
            (0x0800, 0x2000_0000, 0x0400_0000, 0x0100_0000),
        ] {
            for coef in [0, 0x2000] {
                let r = set(third, 0x1000, c_word, b_word, &[[0x000A, 0x02F0, coef]]);
                assert_eq!(r[0], want);
            }
            let r = set(third, 0x1000, c_word, b_word, &[[0x006A, 0x02F0, 0x2000]]);
            assert_eq!(r, [want, 0x2000_0000, u32::from(third) << 16]);
        }
        // Format 10 two steps after a write to the third register: the condition tests it.
        for (hw0, code, plus_minus, minus_plus) in [
            (
                0x8100u16,
                9u16,
                [0x6000_0000u32, 0x9000_0000],
                [0xA000_0000, 0x0800_0000],
            ),
            (
                0x8100,
                0xA,
                [0x1000_0000, 0x9000_0000],
                [0x6000_0000, 0x0800_0000],
            ),
            (
                0x9060,
                8,
                [0x1000_0000, 0x9000_0000],
                [0xA000_0000, 0x1234_0000],
            ),
            (
                0x90E0,
                9,
                [0x1000_0000, 0xEDCC_0000],
                [0xA000_0000, 0x0800_0000],
            ),
        ] {
            for (second, third, want) in
                [(0x1000, 0x9000, plus_minus), (0xA000, 0x0800, minus_plus)]
            {
                let r = set(
                    0x0400,
                    second,
                    0x1000_C000,
                    0x0400_0000,
                    &[
                        op(0, false, 0x2F0, third, 0x1060, 0),
                        [0; 3],
                        [hw0, code, 0x1234],
                    ],
                );
                assert_eq!([r[1], r[2]], want, "{hw0:#06x} code {code}");
            }
        }
    }

    #[test]
    fn bits_1_0_3_with_bit_15_and_a_low_half_result_in_a_register() {
        // Session 28, parts 3–5: 3 with bit 15 is B × C's low half, the coefficient unused; a
        // register write takes a low-half product's result >> 15, a store takes it whole.
        let words = [0x1000_1000u32, 0x2000_0800, 0x1000_C000];
        let three = |coef: u16, scale: u16| {
            words.map(|w| {
                session_28(
                    w,
                    &[op(0, true, 0x2F0, coef, 0x0003, scale), store(0x300, 1)],
                )
                .data[0x300]
            })
        };
        assert_eq!(three(0x4000, 0), [0x0040_0000, 0x0020_0000, 0x0300_0000]);
        assert_eq!(three(0x2000, 0), [0x0040_0000, 0x0020_0000, 0x0300_0000]);
        assert_eq!(three(0, 2), [0x0100_0000, 0x0080_0000, 0x0C00_0000]);
        // Isolator's shape: 1 with bit 15 at ×4 (the second register takes the result before it),
        // then 3 with bit 15 at ×4 writing the third with a kind 2 store.
        let isolator = words.map(|w| {
            let c = session_28(
                w,
                &[
                    op(5, true, 0x2F2, 0, 0x0071, 2),
                    store(0x300, 1),
                    PLAIN,
                    store(0x301, 2),
                    op(2, true, 0x302, 0, 0x1073, 2),
                    store(0x303, 1),
                    PLAIN,
                    store(0x304, 3),
                ],
            );
            [0x300, 0x303, 0x304].map(|a| c.data[a])
        });
        assert_eq!(
            isolator,
            [
                [0x1800_0000, 0x0100_0000, 0x0000_3000],
                [0x0C00_0000, 0x0080_0000, 0x0000_1800],
                [0x7FFF_FFFF, 0x0C00_0000, 0x0000_FFFF],
            ]
        );
    }

    #[test]
    fn bits_6_4_1_with_an_addend_are_the_second_register() {
        // Session 28, part 6: from the second register 0x10000000 and the third 0x08000000.
        let write = |hw0: u16, f: u16| {
            session_28(
                0x1000_1000,
                &[op(0, false, 0x2F0, 0, hw0, 0), PLAIN, store(0x300, f)],
            )
            .data[0x300]
        };
        assert_eq!(write(0x0110, 2), 0x7000_0000);
        assert_eq!(write(0x0210, 2), 0x1400_0000);
        assert_eq!(write(0x0310, 2), 0x5000_0000);
        assert_eq!(write(0x0410, 2), 0x2000_0000);
        assert_eq!(write(0x0910, 2), 0xB000_0000);
        assert_eq!(write(0x0010, 2), 0x1000_0000);
        // With bit 12 the write goes to the third, but A is still the second register.
        assert_eq!(write(0x1110, 3), 0x7000_0000);
        assert_eq!(write(0x1510, 3), 0x1800_0000);
    }

    #[test]
    fn format_01_has_a_second_operand_of_every_kind() {
        // Session 29, marks 3-9 and 13: after session 28's start (C 0x10001000), format 01 with an
        // empty first operand and a second of each kind; then both loading.
        let f01 = |kind1: u16, addr1: u16, kind2: u16, addr2: u16| {
            [0x4000, kind1 << 10 | addr1, kind2 << 10 | addr2]
        };
        let run = |test: [u16; 3]| {
            let mut c = session_28(0x1000_1000, &[test]);
            for (a, v) in [
                (0x2F4, 0x2000_0800),
                (0x2F5, 0x6000_0000),
                (0x2F6, 0x0C00_0000),
                (0x2F7, 0x5000_0000),
            ] {
                c.data[a] = v;
            }
            c.run_sample();
            c
        };
        assert_eq!(run(f01(0, 0x2F0, 1, 0x2E0)).data[0x2E0], 0x3000_0000);
        assert_eq!(run(f01(0, 0x2F0, 2, 0x2E1)).data[0x2E1], 0x1000_0000);
        assert_eq!(run(f01(0, 0x2F0, 3, 0x2E2)).data[0x2E2], 0x0800_0000);
        assert_eq!(run(f01(0, 0x2F0, 4, 0x2F7)).x, 0x5000_0000);
        assert_eq!(run(f01(0, 0x2F0, 5, 0x2F6)).b, 0x0C00_0000);
        assert_eq!(run(f01(0, 0x2F0, 6, 0x2F6)).r, 0x0C00_0000);
        assert_eq!(run(f01(0, 0x2F0, 7, 0x2F4)).c, 0x2000_0800);
        assert_eq!(run(f01(4, 0x2F5, 4, 0x2F7)).x, 0x6000_0000);
        // Session 30: both in the absolute half, the second takes the first's word; a ring
        // operand beside an absolute one takes its own.
        let c = run(f01(4, 0x2F7, 7, 0x2F4));
        assert_eq!((c.x, c.c), (0x5000_0000, 0x5000_0000));
        let c = run(f01(7, 0x2F4, 4, 0x2F7));
        assert_eq!((c.x, c.c), (0x2000_0800, 0x2000_0800));
        assert_eq!(run(f01(4, 0x2F7, 5, 0x2F6)).b, 0x5000_0000);
        assert_eq!(run(f01(4, 0x2F7, 6, 0x2F6)).r, 0x5000_0000);
        assert_eq!(run(f01(1, 0x2E0, 7, 0x2F4)).c, 0x3000_0000);
        let mut ring = session_28(0x1000_1000, &[]);
        ring.data
            .iter_mut()
            .take(0x200)
            .for_each(|w| *w = 0x0C00_3000);
        ring.program[9] = f01(4, 0x2F7, 7, 0x044);
        ring.data[0x2F7] = 0x5000_0000;
        ring.run_sample();
        assert_eq!((ring.x, ring.c), (0x5000_0000, 0x0C00_3000));
    }

    #[test]
    fn the_delay_memory_returns_a_port_word_after_the_tables_distance() {
        // Sessions 29 and 30: with 1.07's Delay table, 0x30C read what 0x308 held 0x15886 + 4
        // samples before (0x35886 - 0x220000, modulo 2^21, and a latency); with the table cleared,
        // nothing moves.
        let mut c = Core::new();
        let table = [
            0x001F_880C,
            0x0022_0000,
            0x0023_6000,
            0x0024_C000,
            0x0024_E000,
            0x0003_5886,
        ];
        c.ram[0x14..0x1A].copy_from_slice(&table);
        c.data[0x308] = 0x1234_5600;
        c.run_sample();
        c.data[0x308] = 0;
        for _ in 1..0x15886 + 3 {
            c.run_sample();
            assert_eq!(c.data[0x30C], 0);
        }
        c.run_sample();
        assert_eq!(c.data[0x30C], 0x1234_5600);

        let mut c = Core::new();
        c.data[0x308] = 0x1234_5600;
        c.data[0x30C] = 0x005A_5A00;
        c.run_sample();
        assert_eq!(c.data[0x30C], 0x005A_5A00);
    }

    /// A count stored at `write` each sample comes back at `read`, `distance` + 3 samples later,
    /// with the table `table` at working RAM `at`; and what else `read` held before.
    fn round_trip(at: usize, table: &[u32], write: usize, read: usize, distance: usize) -> Core {
        let mut c = Core::new();
        c.ram[at..at + table.len()].copy_from_slice(table);
        c.data[write] = 0x1234_5600;
        c.run_sample();
        c.data[write] = 0;
        for _ in 1..distance + 3 {
            c.run_sample();
            assert_eq!(c.data[read], 0, "{read:#x}");
        }
        c.run_sample();
        assert_eq!(c.data[read], 0x1234_5600, "{read:#x}");
        c
    }

    #[test]
    fn a_table_numbers_its_reads_from_the_control_words_low_byte() {
        // Delay's: four writes from 0x308, its reads from 0x30C (sessions 29-31); no guess.
        let c = round_trip(
            0x14,
            &[
                0x001F_880C,
                0x0022_0000,
                0x0022_1000,
                0x0022_2000,
                0x0022_3000,
                0x0002_000A,
            ],
            0x308,
            0x30C,
            10,
        );
        assert!(c.unmodelled().is_empty(), "{:?}", c.unmodelled());
        // Comp's: two writes, its reads from 0x30A; a guess.
        let c = round_trip(
            0x14,
            &[0x001F_880A, 0x0022_0000, 0x0023_0000, 0x0002_000A],
            0x308,
            0x30A,
            10,
        );
        assert!(
            c.unmodelled()
                .contains_key("a delay table's reads from a port other than its fifth")
        );
        // Session 49 (marks 4 and 9): words with bit 21 set read nothing, whatever the low byte.
        for (table, port) in [
            (
                &[0x001F_880A, 0x0022_0000, 0x0023_0000, 0x0022_000A][..],
                0x30A,
            ),
            (
                &[
                    0x001F_8808,
                    0x0022_0000,
                    0x0022_1000,
                    0x0022_2000,
                    0x0022_3000,
                    0x0022_000A,
                ][..],
                0x30C,
            ),
        ] {
            let mut c = Core::new();
            c.ram[0x14..0x14 + table.len()].copy_from_slice(table);
            c.data[port] = 0x005A_5A00;
            for t in 0..40u32 {
                c.data[0x308] = t << 8;
                c.run_sample();
            }
            assert_eq!(c.data[port], 0x005A_5A00, "{port:#x}");
        }
    }

    #[test]
    fn reverbs_table_reads_into_the_ports_it_writes() {
        // As Reverb's (session 48): 0x08 with 13 writes and 21 reads, 34 words. The reads start
        // at 0x308 again: the 8th read lands at 0x30F, the write port the program stored 7 later.
        let mut table = vec![0x001F_8808, 0x0022_0000];
        table.extend((1..13).map(|i| 0x0023_0000 + i));
        table.extend([0x0003_0000; 7]);
        table.push(0x0002_000A);
        table.extend([0x0003_0000; 13]);
        assert_eq!(table.len(), 35);
        let c = round_trip(0x14, &table, 0x308, 0x30F, 10);
        assert!(
            c.unmodelled()
                .contains_key("a delay table longer than eight words, to its first zero word")
        );
        // The write takes what the program stored before the read replaces it.
        let mut c = Core::new();
        c.ram[0x14..0x17].copy_from_slice(&[0x001F_8808, 0x0022_0000, 0x0002_0000]);
        c.data[0x308] = 0x1234_5600;
        c.run_sample();
        c.data[0x308] = 0;
        for _ in 0..3 {
            c.run_sample();
        }
        assert_eq!(c.data[0x308], 0x1234_5600);
        // A word after a zero word isn't one of the table's.
        let mut c = Core::new();
        c.ram[0x14..0x18].copy_from_slice(&[0x001F_880A, 0x0022_0000, 0, 0x0002_0001]);
        for t in 1..20u32 {
            c.data[0x308] = t << 8;
            c.run_sample();
            assert_eq!(c.data[0x30A], 0);
        }
    }

    #[test]
    fn the_second_place_has_its_table_at_0x3050_and_its_ports_0x28_higher() {
        // Session 49 (marks 7 and 8): a table at 0x3050 only, the control word 0x1FB030, writes
        // 0x330; read requests at 0x232 and 0x247 read 0x332-0x334 and 0x347-0x349 as 0x20A
        // reads 0x30A-0x30C. As Comp's in the second place, its reads at 0x332 and 0x333.
        let c = round_trip(
            0x50,
            &[0x001F_B032, 0x0025_0000, 0x0026_0000, 0x0005_000A],
            0x330,
            0x332,
            10,
        );
        assert_eq!(c.data[0x308..0x30C], [0; 4]);
        for port in [0x232u16, 0x247] {
            let mut c = Core::new();
            c.ram[0x50..0x52].copy_from_slice(&[0x001F_B030, 0x0025_0000]);
            c.program[..5].copy_from_slice(&[
                [0x0060, 0, 0x5000],
                [0x0450, 0, 0x0002],
                [0x0440, 0, 0x0008],
                [0, port, 0],
                [0xC000, 0x0C00, 0],
            ]);
            for t in 0..20u32 {
                c.data[0x330] = t << 8;
                c.run_sample();
            }
            let at = (port + 0x100) as usize;
            assert_eq!(
                c.data[at..at + 3],
                [13 << 8, 12 << 8, 0x4000_0000],
                "{port:#x}"
            );
            assert_eq!(c.data[0x30A..0x30D], [0; 3]);
            assert!(c.unmodelled().is_empty(), "{:?}", c.unmodelled());
        }
    }

    #[test]
    fn a_kind_0_step_at_0x20a_sets_a_read_address_for_three_ports() {
        // Session 32: the second register 0x20002800 is word 0x20002 (0x308's buffer at 0x220000,
        // modulo 2^21, + 2) and half a word; 0x30A then gets the count 0x308 held 7 samples
        // before (as loaded the next sample), 0x30B 8 samples before, 0x30C the fraction as V.
        let mut c = Core::new();
        c.ram[0x14..0x16].copy_from_slice(&[0x001F_8808, 0x0022_0000]);
        c.program[..5].copy_from_slice(&[
            [0x0060, 0, 0x2000], // second = 0x2000 << 16
            [0x0450, 0, 0x0002], // + 0x0002 << 12
            [0x0440, 0, 0x0008], // + 0x0008 << 8
            [0, 0x020A, 0],
            [0xC000, 0x0C00, 0],
        ]);
        for t in 0..20u32 {
            c.data[0x308] = t << 8;
            c.run_sample();
        }
        // After sample 19 (stored 19): 0x30A holds 13, read in sample 20 as 7 samples late.
        assert_eq!(c.read_address[0x0A], Some(0x2000_2800));
        assert_eq!(c.data[0x30A..0x30D], [13 << 8, 12 << 8, 0x4000_0000]);
        assert!(c.unmodelled().is_empty(), "{:?}", c.unmodelled()); // sessions 32, 35
    }

    #[test]
    fn every_port_mfx_20_and_21_use_reads_as_0x20a_and_only_when_asked() {
        // Session 47: each port, with the Looper's table, read as 0x20A: the count from 7 samples
        // before, the next from 8, the fraction. A request at 0x20D, then gone, doesn't keep
        // reading: 0x20C's three ports keep their own words.
        let run = |ports: &[u16], first: &[u16]| {
            let mut c = Core::new();
            c.ram[0x14..0x16].copy_from_slice(&[0x001F_8808, 0x0022_0000]);
            let program = |ports: &[u16]| {
                let mut p = vec![
                    [0x0060, 0, 0x2000],
                    [0x0450, 0, 0x0002],
                    [0x0440, 0, 0x0008],
                ];
                p.extend(ports.iter().map(|&port| [0, port, 0]));
                p.push([0xC000, 0x0C00, 0]);
                p
            };
            let p = program(first);
            c.program[..p.len()].copy_from_slice(&p);
            c.data[0x308] = 0x7F00;
            c.run_sample();
            c.program[..8].fill([0; 3]);
            let p = program(ports);
            c.program[..p.len()].copy_from_slice(&p);
            for t in 0..20u32 {
                c.data[0x308] = t << 8;
                c.run_sample();
            }
            assert!(c.unmodelled().is_empty(), "{:?}", c.unmodelled());
            c
        };
        for port in [
            0x20C, 0x20F, 0x212, 0x215, 0x216, 0x218, 0x219, 0x21B, 0x21C, 0x21F,
        ] {
            let c = run(&[port], &[]);
            let at = 0x100 + port as usize;
            assert_eq!(
                c.data[at..at + 3],
                [13 << 8, 12 << 8, 0x4000_0000],
                "{port:#05x}"
            );
        }
        let c = run(&[0x20C], &[0x20D]);
        assert_eq!(c.data[0x30C..0x30F], [13 << 8, 12 << 8, 0x4000_0000]);
    }

    #[test]
    fn format_11_0xc200_writes_b_whether_it_jumps_or_not() {
        // Session 47: the second register + (code 8 holds, it jumps: the two stores skipped) or −
        // (no jump); either way the second register = B; and the third × 0.125 is signed.
        for (second, jumped) in [(0x1000u16, true), (0xA000, false)] {
            let mut c = run(
                &[
                    op(0, false, 0x2F0, second, 0x0060, 0),
                    op(5, false, 0x2F2, 0, 0, 0),
                    PLAIN,
                    PLAIN,
                    [0xC200, 0x0048, 0],
                    PLAIN,
                    store(0x264, 2),
                    store(0x265, 2),
                    PLAIN,
                    PLAIN,
                    PLAIN,
                    store(0x260, 2),
                ],
                0,
            );
            c.data[0x2F2] = 0x0400_0000;
            c.data[0x264] = 0x5A5A_5A5A;
            c.data[0x265] = 0x5A5A_5A5A;
            c.run_sample();
            assert_eq!(c.data[0x260], 0x0400_0000);
            let skipped = c.data[0x264] == 0x5A5A_5A5A && c.data[0x265] == 0x5A5A_5A5A;
            assert_eq!(skipped, jumped, "{second:#06x}");
            assert!(c.unmodelled().is_empty(), "{:?}", c.unmodelled());
        }
        for (third, want) in [
            (0x8000u16, 0xF000_0000u32),
            (0xC000, 0xF800_0000),
            (0xF800, 0xFF00_0000),
        ] {
            let mut c = run(
                &[
                    op(0, false, 0x2F0, third, 0x1060, 0),
                    PLAIN,
                    PLAIN,
                    [0x000A, 0x02F0, 0x2000],
                    PLAIN,
                    PLAIN,
                    PLAIN,
                    store(0x260, 1),
                ],
                0,
            );
            c.run_sample();
            assert_eq!(c.data[0x260], want);
            assert!(c.unmodelled().is_empty(), "{:?}", c.unmodelled());
        }
    }

    #[test]
    fn decoded_steps_run_as_undecoded_ones() {
        // Random programs of formats 00 and 01 over the ring and the plain words, run by both.
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed >> 16
        };
        let mut plain = 0;
        for _ in 0..200 {
            let mut a = Core::new();
            for w in a.data[..0x380].iter_mut() {
                *w = random() as u32;
            }
            for n in 0..400 {
                let area = [0, 0x100, 0x200, 0x240][(random() & 3) as usize];
                let hw1 = random() as u16 & 0xFC3F | area;
                a.program[n] = if random() & 3 == 0 {
                    let m = MEASURED_01[random() as usize % MEASURED_01.len()];
                    [0x4000 | m, hw1, random() as u16 & 0x1C3F | area]
                } else {
                    [random() as u16 & 0x3FFF, hw1, random() as u16]
                };
            }
            a.program[400] = [0xC000, 0x0C00, 0];
            plain += a.program.iter().filter(|p| Plain::of(**p).is).count();
            let mut b = a.clone();
            for sample in 0..4 {
                a.run_sample();
                // The same pass, every step by `step`.
                for pc in 0..=401 {
                    let [hw0, hw1, hw2] = b.program[pc];
                    b.step(hw0, hw1, hw2, pc);
                }
                b.base = b.base.wrapping_sub(1) & 0x1FF;
                b.read_address = [None; REQUESTS];
                a.read_address = [None; REQUESTS];
                let state = |c: &Core| (c.x, c.result, c.second, c.third, c.r, c.b, c.c, c.lagged);
                assert_eq!(state(&a), state(&b), "sample {sample}");
                assert!(a.data == b.data, "sample {sample}");
            }
        }
        assert!(plain > 40_000, "{plain}");
    }

    #[test]
    fn format_10_limits_a_ramp_at_zero_from_either_side() {
        // The second register = the coefficient << 16, then itself again in format 10 with bits
        // 12-10 = 1, condition 1 and address bit 4 clear or set; stored.
        // On the chip core 0's 0x057 rests at 0 and 0x059 at 0x7FFFFFFF after the first, 0x037 at
        // 0 (ramping up) or 0x80000000 (down) after the second.
        for (below, value, out) in [
            (0, 0x8000u16, 0u32),
            (0, 0x7FFF, 0x7FFF_0000),
            (1, 0x7FFF, 0),
            (1, 0x8000, 0x8000_0000),
        ] {
            let mut c = Core::new();
            c.program[0] = [0x0060, 0, value];
            c.program[1] = [2 << 14 | 4 << 8, 1 << 10 | below << 4 | 1, 0];
            c.program[2] = [0, 2 << 10 | 0x260, 0];
            c.program[3] = [0xC000, 0x0C00, 0];
            c.run_sample();
            assert_eq!(c.data[0x260], out, "{below} {value:04x}");
            assert!(c.unmodelled().is_empty(), "{:?}", c.unmodelled());
        }
    }

    #[test]
    fn format_10_makes_a_product_whether_or_not_its_condition_holds() {
        // Session 55: 0 + X if negative, with bits 1-0 = 1, leaves X x V in the result. X from
        // 0x250, V = 0.5 from 0x251, the second register positive (no write), then negative.
        for (second, written) in [(0x1000u16, 0x1000_0000u32), (0xF000, 0x0800_0000)] {
            let mut c = Core::new();
            (c.data[0x250], c.data[0x251]) = (0x0800_0000, 0x4000_0000);
            c.program[0] = [0x0060, 4 << 10 | 0x250, second];
            c.program[1] = [0, 7 << 10 | 0x251, 0];
            c.program[2] = [0; 3];
            c.program[3] = [2 << 14 | 1 << 8 | 1, 9, 0];
            c.program[4] = [0, 1 << 10 | 0x260, 0];
            c.program[5] = [0, 2 << 10 | 0x261, 0];
            c.program[6] = [0xC000, 0x0C00, 0];
            c.run_sample();
            assert_eq!((c.data[0x260], c.data[0x261]), (0x0400_0000, written));
            assert!(c.unmodelled().is_empty(), "{:?}", c.unmodelled());
        }
    }
}
