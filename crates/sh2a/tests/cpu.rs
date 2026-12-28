//! Unit tests for behaviour the GDB simulator cannot check: exceptions, delay slots, register
//! banks, interrupts, TBR, MAC saturation, the manual's Rm = Rn cases, and the SH2A-FPU's
//! rounding, flag and trap rules. Programs are hand-encoded; each word has its assembly beside it.

use sh2a::cpu::{Bus, Cpu, sr, vector};
use sh2a::{BANKS, Banking, Step};

const CODE: u32 = 0x1000;
const STACK: u32 = 0xF000;
/// Exception vector `v` points to `HANDLERS + 0x10 * v`.
const HANDLERS: u32 = 0x8000;

struct Ram(Vec<u8>);

impl Bus for Ram {
    fn read8(&mut self, a: u32) -> u8 {
        self.0[a as usize]
    }
    fn read16(&mut self, a: u32) -> u16 {
        u16::from_be_bytes([self.0[a as usize], self.0[a as usize + 1]])
    }
    fn read32(&mut self, a: u32) -> u32 {
        u32::from_be_bytes(self.0[a as usize..a as usize + 4].try_into().unwrap())
    }
    fn write8(&mut self, a: u32, v: u8) {
        self.0[a as usize] = v;
    }
    fn write16(&mut self, a: u32, v: u16) {
        self.0[a as usize..a as usize + 2].copy_from_slice(&v.to_be_bytes());
    }
    fn write32(&mut self, a: u32, v: u32) {
        self.0[a as usize..a as usize + 4].copy_from_slice(&v.to_be_bytes());
    }
}

/// A CPU at CODE running `code`, with SP at STACK and every vector pointing into HANDLERS.
fn setup(code: &[u16]) -> (Cpu, Ram) {
    let mut ram = Ram(vec![0; 0x10000]);
    for v in 0..256 {
        ram.write32(v * 4, HANDLERS + 0x10 * v);
    }
    poke(&mut ram, CODE, code);
    let mut cpu = Cpu::new();
    cpu.pc = CODE;
    cpu.r[15] = STACK;
    cpu.sr = 0;
    (cpu, ram)
}

fn poke(ram: &mut Ram, addr: u32, words: &[u16]) {
    for (i, w) in words.iter().enumerate() {
        ram.write16(addr + 2 * i as u32, *w);
    }
}

fn handler(v: u32) -> u32 {
    HANDLERS + 0x10 * v
}

/// The exception frame at the top of the stack: (saved PC, saved SR).
fn frame(cpu: &Cpu, ram: &mut Ram) -> (u32, u32) {
    (ram.read32(cpu.r[15]), ram.read32(cpu.r[15] + 4))
}

#[test]
fn reset_reads_vectors() {
    let mut ram = Ram(vec![0; 0x100]);
    ram.write32(0, 0x0C08_0800);
    ram.write32(4, 0xFFF8_8000);
    let mut cpu = Cpu::new();
    cpu.reset(&mut ram);
    assert_eq!((cpu.pc, cpu.r[15], cpu.vbr), (0x0C08_0800, 0xFFF8_8000, 0));
    assert_eq!(cpu.imask(), 15);
    assert_eq!(cpu.fpscr, 0x0004_0001);
    assert_eq!(cpu.bn, 0);
}

// ---------------------------------------------------------------------------------------------
// Delay slots and exceptions

#[test]
fn pc_relative_loads_in_a_delay_slot_use_the_slot_address() {
    let (mut cpu, mut ram) = setup(&[
        0xA003, // 1000 bra 100a
        0x9100, // 1002 mov.w @(0,pc),r1   -> 1006
        0x0009, // 1004
        0x1234, // 1006 literal
        0x0009, // 1008
        0xA003, // 100a bra 1014
        0xD200, // 100c mov.l @(0,pc),r2   -> (1010 & ~3) = 1010
        0x0009, // 100e
        0xCAFE, // 1010 literal
        0xF00D, // 1012
    ]);
    assert_eq!(cpu.step(&mut ram), Step::Executed);
    assert_eq!((cpu.pc, cpu.r[1]), (0x100A, 0x1234));
    cpu.step(&mut ram);
    assert_eq!((cpu.pc, cpu.r[2]), (0x1014, 0xCAFE_F00D));
    assert_eq!(cpu.instructions, 4);
}

#[test]
fn slot_illegal_saves_the_branch_target() {
    let (mut cpu, mut ram) = setup(&[
        0xA003, // 1000 bra 100a
        0xA000, // 1002 bra (in a slot)
    ]);
    cpu.sr = sr::T;
    let step = cpu.step(&mut ram);
    assert_eq!(
        step,
        Step::Exception {
            vector: vector::SLOT_ILLEGAL,
            pc: 0x100A
        }
    );
    assert_eq!(cpu.pc, handler(vector::SLOT_ILLEGAL));
    assert_eq!(frame(&cpu, &mut ram), (0x100A, sr::T));
    assert_eq!(cpu.r[15], STACK - 8);
}

#[test]
fn thirty_two_bit_and_divide_instructions_are_slot_illegal() {
    for slot in [
        0x0100u16, /* movi20 */
        0x4184,    /* divu r0,r1 */
        0x005B,    /* resbank */
    ] {
        let (mut cpu, mut ram) = setup(&[0xA003, slot, 0x0000]);
        assert_eq!(
            cpu.step(&mut ram),
            Step::Exception {
                vector: vector::SLOT_ILLEGAL,
                pc: 0x100A
            },
            "{slot:04x}"
        );
    }
}

#[test]
fn general_illegal_saves_its_own_address() {
    let (mut cpu, mut ram) = setup(&[0x0009, 0xFFFF]);
    cpu.step(&mut ram);
    assert_eq!(
        cpu.step(&mut ram),
        Step::Exception {
            vector: vector::ILLEGAL,
            pc: 0x1002
        }
    );
    assert_eq!(cpu.pc, handler(vector::ILLEGAL));
}

#[test]
fn misaligned_data_access_raises_an_address_error_after_the_instruction() {
    let (mut cpu, mut ram) = setup(&[
        0x6212, // mov.l @r1,r2
    ]);
    cpu.r[1] = 0x2002;
    cpu.r[2] = 0x5555;
    assert_eq!(
        cpu.step(&mut ram),
        Step::Exception {
            vector: vector::ADDRESS_ERROR,
            pc: 0x1002
        }
    );
    assert_eq!(
        cpu.r[2], 0,
        "the instruction completes; the read is not performed"
    );
}

#[test]
fn odd_fetch_raises_an_address_error_at_that_address() {
    let (mut cpu, mut ram) = setup(&[]);
    cpu.pc = 0x1001;
    assert_eq!(
        cpu.step(&mut ram),
        Step::Exception {
            vector: vector::ADDRESS_ERROR,
            pc: 0x1001
        }
    );
}

#[test]
fn trapa_then_rte_with_the_slot_running_under_the_restored_sr() {
    let (mut cpu, mut ram) = setup(&[
        0xC328, // 1000 trapa #40
    ]);
    poke(
        &mut ram,
        handler(40),
        &[
            0x0018, // sett
            0x002B, // rte
            0x0129, // movt r1 (slot)
        ],
    );
    cpu.sr = 0x0000_00F0;
    assert_eq!(
        cpu.step(&mut ram),
        Step::Exception {
            vector: 40,
            pc: 0x1002
        }
    );
    assert_eq!(frame(&cpu, &mut ram), (0x1002, 0xF0));
    cpu.step(&mut ram);
    assert!(cpu.t());
    cpu.step(&mut ram);
    assert_eq!((cpu.pc, cpu.r[15], cpu.sr), (0x1002, STACK, 0xF0));
    assert_eq!(cpu.r[1], 0, "slot saw the restored T = 0");
}

#[test]
fn integer_division_exceptions_save_the_division_address() {
    let (mut cpu, mut ram) = setup(&[0x4184 /* divu r0,r1 */]);
    cpu.r[1] = 10;
    assert_eq!(
        cpu.step(&mut ram),
        Step::Exception {
            vector: vector::DIVIDE_BY_ZERO,
            pc: CODE
        }
    );
    assert_eq!(cpu.r[1], 10);

    let (mut cpu, mut ram) = setup(&[0x4194 /* divs r0,r1 */]);
    cpu.r[0] = -1i32 as u32;
    cpu.r[1] = 0x8000_0000;
    assert_eq!(
        cpu.step(&mut ram),
        Step::Exception {
            vector: vector::DIVIDE_OVERFLOW,
            pc: CODE
        }
    );

    let (mut cpu, mut ram) = setup(&[0x4194 /* divs r0,r1 */]);
    cpu.r[0] = 3;
    cpu.r[1] = -7i32 as u32;
    cpu.step(&mut ram);
    assert_eq!(cpu.r[1], -2i32 as u32, "truncates toward zero");
}

#[test]
fn bsr_and_jsr_n_set_pr() {
    let (mut cpu, mut ram) = setup(&[
        0xB003, // 1000 bsr 100a
        0x0009, // 1002
    ]);
    cpu.step(&mut ram);
    assert_eq!((cpu.pc, cpu.pr), (0x100A, 0x1004));

    let (mut cpu, mut ram) = setup(&[0x434B /* jsr/n @r3 */]);
    cpu.r[3] = 0x2000;
    cpu.step(&mut ram);
    assert_eq!((cpu.pc, cpu.pr, cpu.instructions), (0x2000, 0x1002, 1));
}

#[test]
fn jsr_n_through_tbr_and_rtv_n() {
    let (mut cpu, mut ram) = setup(&[
        0x4A4A, // 1000 ldc r10,tbr
        0x8302, // 1002 jsr/n @@(8,tbr)
    ]);
    cpu.r[10] = 0x3000;
    ram.write32(0x3008, 0x2000);
    poke(&mut ram, 0x2000, &[0x057B /* rtv/n r5 */]);
    cpu.r[5] = 77;
    cpu.step(&mut ram);
    cpu.step(&mut ram);
    assert_eq!((cpu.pc, cpu.pr, cpu.tbr), (0x2000, 0x1004, 0x3000));
    cpu.step(&mut ram);
    assert_eq!((cpu.pc, cpu.r[0]), (0x1004, 77));
}

#[test]
fn sleep_waits_for_an_interrupt_and_resumes_after_it() {
    let (mut cpu, mut ram) = setup(&[0x001B /* sleep */, 0x0009]);
    assert_eq!(cpu.step(&mut ram), Step::Executed);
    assert_eq!(cpu.step(&mut ram), Step::Sleeping);
    assert!(cpu.accepts(3));
    cpu.interrupt(&mut ram, 100, 3, Banking::Off);
    assert!(!cpu.sleeping);
    assert_eq!(frame(&cpu, &mut ram), (0x1002, 0));
    assert_eq!((cpu.pc, cpu.imask()), (handler(100), 3));
}

// ---------------------------------------------------------------------------------------------
// Interrupts and register banks

fn fill(cpu: &mut Cpu, base: u32) {
    for i in 0..15 {
        cpu.r[i] = base + i as u32;
    }
    cpu.gbr = base + 100;
    cpu.mach = base + 101;
    cpu.macl = base + 102;
    cpu.pr = base + 103;
}

#[test]
fn interrupt_saves_to_a_bank_and_resbank_restores() {
    let (mut cpu, mut ram) = setup(&[0x005B /* resbank */]);
    poke(&mut ram, handler(70), &[0x005B /* resbank */]);
    fill(&mut cpu, 1000);
    cpu.r[15] = STACK;
    assert!(cpu.accepts(5));
    let taken = cpu.interrupt(
        &mut ram,
        70,
        5,
        Banking::On {
            overflow_exception: true,
        },
    );
    assert_eq!(taken, 70);
    assert_eq!(cpu.bn, 1);
    assert_eq!(cpu.banks[0].r[14], 1014);
    assert_eq!((cpu.banks[0].pr, cpu.banks[0].vto), (1103, 70 * 4));
    assert_eq!(cpu.imask(), 5);
    assert!(!cpu.accepts(5) && cpu.accepts(6) && cpu.accepts(16));
    assert_eq!(frame(&cpu, &mut ram), (CODE, 0));
    fill(&mut cpu, 0);
    cpu.r[15] = STACK - 8;
    cpu.step(&mut ram);
    assert_eq!(
        (cpu.r[0], cpu.r[14], cpu.gbr, cpu.pr, cpu.bn),
        (1000, 1014, 1100, 1103, 0)
    );
}

#[test]
fn bank_overflow_saves_to_the_stack_when_the_exception_is_masked() {
    let (mut cpu, mut ram) = setup(&[]);
    poke(&mut ram, handler(70), &[0x005B /* resbank */]);
    cpu.bn = BANKS;
    fill(&mut cpu, 500);
    cpu.interrupt(
        &mut ram,
        70,
        9,
        Banking::On {
            overflow_exception: false,
        },
    );
    assert_eq!(cpu.bn, BANKS);
    assert!(cpu.sr & sr::BO != 0);
    assert_eq!(cpu.r[15], STACK - 4 * (2 + 19));
    // Order on the stack from the top: R0 ... R14, PR, GBR, MACH, MACL, PC, SR.
    assert_eq!(ram.read32(cpu.r[15]), 500);
    assert_eq!(ram.read32(cpu.r[15] + 4 * 15), 603);
    fill(&mut cpu, 0);
    cpu.r[15] = STACK - 4 * (2 + 19);
    cpu.step(&mut ram);
    assert_eq!(
        (cpu.r[0], cpu.r[14], cpu.pr, cpu.gbr, cpu.mach, cpu.macl),
        (500, 514, 603, 600, 601, 602)
    );
    assert_eq!(cpu.r[15], STACK - 8);
    assert!(cpu.sr & sr::BO != 0, "RESBANK leaves BO alone");
}

#[test]
fn bank_overflow_exception_replaces_the_interrupt() {
    let (mut cpu, mut ram) = setup(&[]);
    cpu.bn = BANKS;
    let taken = cpu.interrupt(
        &mut ram,
        70,
        9,
        Banking::On {
            overflow_exception: true,
        },
    );
    assert_eq!(taken, vector::BANK_OVERFLOW);
    assert_eq!(
        (cpu.pc, cpu.imask(), cpu.r[15]),
        (handler(vector::BANK_OVERFLOW), 9, STACK - 8)
    );
}

#[test]
fn resbank_with_no_saved_bank_underflows() {
    let (mut cpu, mut ram) = setup(&[0x0009, 0x005B /* resbank */]);
    cpu.step(&mut ram);
    assert_eq!(
        cpu.step(&mut ram),
        Step::Exception {
            vector: vector::BANK_UNDERFLOW,
            pc: 0x1002
        }
    );
}

#[test]
fn nmi_uses_no_bank_and_masks_everything() {
    let (mut cpu, mut ram) = setup(&[]);
    cpu.sr = 0xF0;
    assert!(cpu.accepts(16));
    cpu.interrupt(&mut ram, vector::NMI, 16, Banking::Off);
    assert_eq!((cpu.bn, cpu.imask(), cpu.pc), (0, 15, handler(vector::NMI)));
}

#[test]
fn ldbank_and_stbank_address_banks_and_entries() {
    let (mut cpu, mut ram) = setup(&[
        0x41E1, // stbank r0,@r1
        0x42E5, // ldbank @r2,r0
    ]);
    cpu.r[0] = 0xABCD;
    cpu.r[1] = (3 << 7) | (17 << 2); // bank 3, PR
    cpu.r[2] = (7 << 7) | (16 << 2); // bank 7, VTO
    cpu.banks[7].vto = 0x123;
    cpu.step(&mut ram);
    assert_eq!(cpu.banks[3].pr, 0xABCD);
    cpu.step(&mut ram);
    assert_eq!(cpu.r[0], 0x123);
}

// ---------------------------------------------------------------------------------------------
// Data operations where the manual is the reference

#[test]
fn post_increment_into_the_address_register_does_not_increment() {
    let (mut cpu, mut ram) = setup(&[
        0x6116, // mov.l @r1+,r1
        0x2226, // mov.l r2,@-r2
    ]);
    cpu.r[1] = 0x2000;
    ram.write32(0x2000, 0x1234_5678);
    cpu.r[2] = 0x3000;
    cpu.step(&mut ram);
    assert_eq!(cpu.r[1], 0x1234_5678);
    cpu.step(&mut ram);
    assert_eq!(
        (cpu.r[2], ram.read32(0x2FFC)),
        (0x2FFC, 0x3000),
        "stores Rn before the decrement"
    );
}

#[test]
fn clip_instructions_saturate_and_set_cs() {
    let (mut cpu, mut ram) = setup(&[
        0x4181, // clipu.b r1
        0x4291, // clips.b r2
        0x4395, // clips.w r3
    ]);
    cpu.r[1] = 0xFFFF_FFD3; // unsigned: above 0xFF
    cpu.r[2] = -256i32 as u32;
    cpu.r[3] = 0x7FFF;
    cpu.step(&mut ram);
    assert_eq!(cpu.r[1], 0xFF);
    assert!(cpu.sr & sr::CS != 0);
    cpu.sr = 0;
    cpu.step(&mut ram);
    assert_eq!(cpu.r[2], -128i32 as u32);
    cpu.sr = 0;
    cpu.step(&mut ram);
    assert_eq!(
        (cpu.r[3], cpu.sr & sr::CS),
        (0x7FFF, 0),
        "in range: unchanged, CS untouched"
    );
}

#[test]
fn mac_w_saturates_macl_and_flags_mach_when_s_is_set() {
    let (mut cpu, mut ram) = setup(&[0x421F /* mac.w @r1+,@r2+ */]);
    cpu.sr = sr::S;
    cpu.macl = 0x7FFF_FFF0;
    cpu.mach = 0;
    cpu.r[1] = 0x2000;
    cpu.r[2] = 0x2002;
    ram.write16(0x2000, 0x0100);
    ram.write16(0x2002, 0x0100);
    cpu.step(&mut ram);
    assert_eq!(
        (cpu.macl, cpu.mach, cpu.r[1], cpu.r[2]),
        (0x7FFF_FFFF, 1, 0x2002, 0x2004)
    );
}

#[test]
fn mac_w_without_s_accumulates_64_bits() {
    let (mut cpu, mut ram) = setup(&[0x421F /* mac.w @r1+,@r2+ */]);
    cpu.macl = 0xFFFF_FFFF;
    cpu.mach = 0x0000_1234;
    cpu.r[1] = 0x2000;
    cpu.r[2] = 0x2002;
    ram.write16(0x2000, 2);
    ram.write16(0x2002, 3);
    cpu.step(&mut ram);
    assert_eq!((cpu.mach, cpu.macl), (0x1235, 5));
}

#[test]
fn mac_l_saturates_to_48_bits_when_s_is_set() {
    let (mut cpu, mut ram) = setup(&[0x021F /* mac.l @r1+,@r2+ */]);
    cpu.sr = sr::S;
    cpu.mach = 0xABCD_7FFF; // upper half is kept (manual pseudo-code)
    cpu.macl = 0xFFFF_FFF0;
    cpu.r[1] = 0x2000;
    cpu.r[2] = 0x2004;
    ram.write32(0x2000, 0x100);
    ram.write32(0x2004, 0x100);
    cpu.step(&mut ram);
    assert_eq!((cpu.mach, cpu.macl), (0xABCD_7FFF, 0xFFFF_FFFF));
}

#[test]
fn movml_and_movmu_push_and_pop_pr_in_place_of_r15() {
    let (mut cpu, mut ram) = setup(&[
        0x4FF1, // movml.l r15,@-r15   (R0..R14 and PR)
        0x4EF5, // movml.l @r15+,r14   (R0..R14)
        0x4CF0, // movmu.l r12,@-r15   (PR, R14, R13, R12)
    ]);
    fill(&mut cpu, 10);
    cpu.r[15] = STACK;
    cpu.step(&mut ram);
    assert_eq!(cpu.r[15], STACK - 64);
    assert_eq!(
        (ram.read32(STACK - 4), ram.read32(STACK - 64)),
        (113, 10),
        "PR first, R0 lowest"
    );
    cpu.r[3] = 0;
    cpu.step(&mut ram);
    assert_eq!((cpu.r[3], cpu.r[15]), (13, STACK - 4));
    cpu.step(&mut ram);
    assert_eq!(cpu.r[15], STACK - 20);
    assert_eq!((ram.read32(STACK - 8), ram.read32(STACK - 20)), (113, 22));
}

#[test]
fn bit_operations_on_memory() {
    let (mut cpu, mut ram) = setup(&[
        0x3519, 0x1004, // bset.b #1,@(4,r5)
        0x3539, 0xC004, // bandnot.b #3,@(4,r5)
    ]);
    cpu.r[5] = 0x2000;
    ram.write8(0x2004, 0x08);
    cpu.sr = sr::T;
    cpu.step(&mut ram);
    assert_eq!(ram.read8(0x2004), 0x0A);
    cpu.step(&mut ram);
    assert!(!cpu.t(), "T & !bit3 = 1 & 0");
}

// ---------------------------------------------------------------------------------------------
// FPU

fn fpu(code: &[u16], fr: &[(usize, u32)]) -> (Cpu, Ram) {
    let (mut cpu, ram) = setup(code);
    for &(i, v) in fr {
        cpu.fr[i] = v;
    }
    (cpu, ram)
}

const ONE: u32 = 0x3F80_0000;
const FLAG_V: u32 = 1 << 6;
const FLAG_Z: u32 = 1 << 5;
const FLAG_O: u32 = 1 << 4;
const FLAG_U: u32 = 1 << 3;
const FLAG_I: u32 = 1 << 2;
const CAUSE_V: u32 = 1 << 16;

#[test]
fn fmac_is_fused() {
    // (1 + 2^-12)^2 - (1 + 2^-11) = 2^-24 exactly; rounding the product first gives 0.
    let (mut cpu, mut ram) = fpu(
        &[0xF21E /* fmac fr0,fr1,fr2 */],
        &[(0, 0x3F80_0800), (1, 0x3F80_0800), (2, 0xBF80_1000)],
    );
    cpu.step(&mut ram);
    assert_eq!(cpu.fr[2], 0x3380_0000);
    assert_eq!(cpu.fpscr & FLAG_I, 0);
}

#[test]
fn denormal_sources_are_flushed_in_their_register() {
    let (mut cpu, mut ram) = fpu(&[0xF210 /* fadd fr1,fr2 */], &[(1, 0x8000_0001), (2, ONE)]);
    cpu.step(&mut ram);
    assert_eq!((cpu.fr[1], cpu.fr[2]), (0x8000_0000, ONE));
}

#[test]
fn invalid_operation_gives_the_default_qnan() {
    let (mut cpu, mut ram) = fpu(
        &[0xF210 /* fadd fr1,fr2 */],
        &[(1, 0x7F80_0000), (2, 0xFF80_0000)],
    );
    cpu.step(&mut ram);
    assert_eq!(cpu.fr[2], 0x7FBF_FFFF);
    assert_eq!(cpu.fpscr & (FLAG_V | CAUSE_V), FLAG_V | CAUSE_V);
}

#[test]
fn signalling_nan_is_the_one_with_the_fraction_msb_set() {
    // 0x7FC00000 is signalling on the SH (quiet on x86): FADD is invalid.
    let (mut cpu, mut ram) = fpu(&[0xF210 /* fadd fr1,fr2 */], &[(1, 0x7FC0_0000), (2, ONE)]);
    cpu.step(&mut ram);
    assert!(cpu.fpscr & FLAG_V != 0);
    // 0x7F800001 is quiet: no flag, default qNaN result.
    let (mut cpu, mut ram) = fpu(&[0xF210], &[(1, 0x7F80_0001), (2, ONE)]);
    cpu.step(&mut ram);
    assert_eq!((cpu.fr[2], cpu.fpscr & FLAG_V), (0x7FBF_FFFF, 0));
}

#[test]
fn division_by_zero_gives_infinity_and_z() {
    let (mut cpu, mut ram) = fpu(&[0xF213 /* fdiv fr1,fr2 */], &[(1, 0x8000_0000), (2, ONE)]);
    cpu.step(&mut ram);
    assert_eq!(cpu.fr[2], 0xFF80_0000);
    assert!(cpu.fpscr & FLAG_Z != 0);
}

#[test]
fn round_to_zero_truncates_and_flags_inexact() {
    let third = |rm: u32| {
        let (mut cpu, mut ram) = fpu(&[0xF213 /* fdiv fr1,fr2 */], &[(1, 0x4040_0000), (2, ONE)]);
        cpu.fpscr = 0x0004_0000 | rm;
        cpu.step(&mut ram);
        (cpu.fr[2], cpu.fpscr & FLAG_I != 0)
    };
    assert_eq!(third(0), (0x3EAA_AAAB, true));
    assert_eq!(third(1), (0x3EAA_AAAA, true));
}

#[test]
fn overflow_in_round_to_zero_gives_the_largest_finite() {
    let (mut cpu, mut ram) = fpu(
        &[0xF212 /* fmul fr1,fr2 */],
        &[(1, 0x7F00_0000), (2, 0x7F00_0000)],
    );
    cpu.fpscr = 0x0004_0001;
    cpu.step(&mut ram);
    assert_eq!(cpu.fr[2], 0x7F7F_FFFF);
    assert_eq!(cpu.fpscr & (FLAG_O | FLAG_I), FLAG_O | FLAG_I);
}

#[test]
fn tiny_results_flush_to_zero_with_underflow() {
    let (mut cpu, mut ram) = fpu(
        &[0xF212 /* fmul fr1,fr2 */],
        &[(1, 0x0080_0000), (2, 0x3F00_0000)],
    );
    cpu.fpscr = 0x0004_0000;
    cpu.step(&mut ram);
    assert_eq!(cpu.fr[2], 0);
    assert_eq!(cpu.fpscr & (FLAG_U | FLAG_I), FLAG_U | FLAG_I);
}

#[test]
fn enabled_invalid_traps_after_the_instruction_without_writing() {
    let (mut cpu, mut ram) = fpu(&[0xF210 /* fadd fr1,fr2 */], &[(1, 0x7FC0_0000), (2, ONE)]);
    cpu.fpscr = 0x0004_0800; // enable V
    assert_eq!(
        cpu.step(&mut ram),
        Step::Exception {
            vector: vector::FPU,
            pc: 0x1002
        }
    );
    assert_eq!(cpu.fr[2], ONE);
}

#[test]
fn enabled_inexact_traps_even_when_exact() {
    // Manual: with an O/U/I enable set, the normal path always traps.
    let (mut cpu, mut ram) = fpu(&[0xF210 /* fadd fr1,fr2 */], &[(1, ONE), (2, ONE)]);
    cpu.fpscr = 0x0004_0080;
    assert_eq!(
        cpu.step(&mut ram),
        Step::Exception {
            vector: vector::FPU,
            pc: 0x1002
        }
    );
    assert_eq!(cpu.fr[2], ONE);
}

#[test]
fn ftrc_saturates_out_of_range_values() {
    let (mut cpu, mut ram) = fpu(&[0xF13D /* ftrc fr1,fpul */], &[(1, 0x4F00_0000)]); // 2^31
    cpu.step(&mut ram);
    assert_eq!(cpu.fpul, 0x7FFF_FFFF);
    assert!(cpu.fpscr & FLAG_V != 0);
    let (mut cpu, mut ram) = fpu(&[0xF13D], &[(1, 0xCF00_0000)]); // -2^31 is in range
    cpu.step(&mut ram);
    assert_eq!((cpu.fpul, cpu.fpscr & FLAG_V), (0x8000_0000, 0));
}

#[test]
fn double_precision_arithmetic() {
    // dr2 = dr2 / dr4 with PR = 1: 1 / 3.
    let one = 1.0f64.to_bits();
    let three = 3.0f64.to_bits();
    let (mut cpu, mut ram) = fpu(
        &[0xF243 /* fdiv dr4,dr2 */],
        &[
            (2, (one >> 32) as u32),
            (3, one as u32),
            (4, (three >> 32) as u32),
            (5, three as u32),
        ],
    );
    cpu.fpscr = 0x000C_0000;
    cpu.step(&mut ram);
    let r = (cpu.fr[2] as u64) << 32 | cpu.fr[3] as u64;
    assert_eq!(f64::from_bits(r), 1.0 / 3.0);
}

#[test]
fn precision_mismatched_instructions_are_illegal() {
    let (mut cpu, mut ram) = setup(&[0xF3FD /* fschg */]);
    cpu.fpscr = 0x000C_0000; // PR = 1
    assert_eq!(
        cpu.step(&mut ram),
        Step::Exception {
            vector: vector::ILLEGAL,
            pc: CODE
        }
    );
    let (mut cpu, mut ram) = setup(&[0xF2BD /* fcnvds dr2,fpul */]);
    cpu.fpscr = 0x0004_0000; // PR = 0
    assert_eq!(
        cpu.step(&mut ram),
        Step::Exception {
            vector: vector::ILLEGAL,
            pc: CODE
        }
    );
}

#[test]
fn lds_fpscr_keeps_dn_set() {
    let (mut cpu, mut ram) = setup(&[0x416A /* lds r1,fpscr */]);
    cpu.r[1] = 0xFFFF_FFFF;
    cpu.step(&mut ram);
    assert_eq!(cpu.fpscr, 0x003F_FFFF);
    cpu.r[1] = 0;
    cpu.pc = CODE;
    cpu.step(&mut ram);
    assert_eq!(cpu.fpscr, 0x0004_0000);
}

/// What `Insn::plain` promises: only registers change, and the step does what the short path does.
#[test]
fn plain_instructions_run_the_short_way_as_the_long_way() {
    let mut plain = 0;
    for op in 0..=0xFFFF {
        let insn = sh2a::decode::decode(op);
        if !insn.plain() {
            // It has its own code: anything left out would panic as "not a plain instruction".
            let (mut cpu, mut ram) = setup(&[op, 0x0009]);
            ram.0.resize(0x4_0000, 0);
            cpu.r[..15].fill(0x4000);
            cpu.step(&mut ram);
            continue;
        }
        plain += 1;
        for sr in [0, 1] {
            let mut long = Cpu::default();
            long.pc = 0x100;
            long.sr = sr;
            for i in 0..16 {
                long.r[i] = 0x8000_0001u32.rotate_left(3 * i as u32) ^ i as u32;
                long.fr[i] = 0x3F80_0000 + i as u32;
            }
            let mut short = long.clone();
            let step = long.step_decoded(&mut Nowhere, insn, 2);
            assert_eq!(step, sh2a::Step::Executed, "{insn:?}");
            short.pc = short.exec_plain(insn, 0x100).unwrap_or(0x102);
            short.instructions += 1;
            assert_eq!(format!("{long:?}"), format!("{short:?}"), "{insn:?}");
        }
    }
    assert!(plain > 15_000, "{plain}");
}

/// A bus that nothing may use.
struct Nowhere;

impl Bus for Nowhere {
    fn read8(&mut self, a: u32) -> u8 {
        panic!("read at {a:#x}")
    }
    fn read16(&mut self, a: u32) -> u16 {
        panic!("read at {a:#x}")
    }
    fn read32(&mut self, a: u32) -> u32 {
        panic!("read at {a:#x}")
    }
    fn write8(&mut self, a: u32, _: u8) {
        panic!("write at {a:#x}")
    }
    fn write16(&mut self, a: u32, _: u16) {
        panic!("write at {a:#x}")
    }
    fn write32(&mut self, a: u32, _: u32) {
        panic!("write at {a:#x}")
    }
    fn cpu_changed(&mut self) {
        panic!("a plain instruction changed what interrupts the CPU takes")
    }
}
