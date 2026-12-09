//! Differential tests against independent references:
//!
//! - the decoder against GNU objdump, on every 16-bit first word;
//! - execution against the GDB SuperH simulator (`sh-elf-run`), on random instruction blocks.
//!   The simulator has no TBR and rejects PC-relative loads in delay slots, so those are left
//!   to the unit tests.
//!
//! The tools are looked up in the directories listed in `SH2A_TOOLS` (colon-separated), then
//! in `PATH`. Binutils may use any of the prefixes in [`PREFIXES`] and must support
//! `-isa=sh2a`. Each test prints a notice and passes when a tool is missing.
//!
//! `SH2A_DIFF_CASES` sets the number of random blocks (default 300), `SH2A_DIFF_SEED` the first
//! seed. A failing block is printed with its assembly and the differing state.

use sh2a::cpu::{Bus, Cpu};
use sh2a::{Insn, decode, decode32};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const PREFIXES: [&str; 4] = ["sh-elf-", "sh4-linux-gnu-", "sh4-elf-", "sh-linux-gnu-"];

fn find(names: &[String]) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var("SH2A_TOOLS")
        .map(|v| v.split(':').map(PathBuf::from).collect())
        .unwrap_or_default();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    dirs.iter()
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

fn binutil(tool: &str) -> Option<PathBuf> {
    find(
        &PREFIXES
            .iter()
            .map(|p| format!("{p}{tool}"))
            .collect::<Vec<_>>(),
    )
}

struct Tools {
    as_: PathBuf,
    ld: PathBuf,
    run: PathBuf,
}

fn tools() -> Option<Tools> {
    let t = Tools {
        as_: binutil("as")?,
        ld: binutil("ld")?,
        run: find(&["sh-elf-run".into(), "sh-run".into()])?,
    };
    Some(t)
}

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sh2a-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// ---------------------------------------------------------------------------------------------
// Decoder against objdump

#[test]
fn decoder_matches_objdump() {
    let Some(objdump) = binutil("objdump") else {
        eprintln!("skipping: no SuperH objdump (set SH2A_TOOLS)");
        return;
    };
    // Each first word is followed by a second word, so 32-bit instructions decode too; objdump
    // also decodes the second word as an instruction, which is ignored.
    const SECOND: u16 = 0x1004;
    let mut bin = Vec::new();
    let mut ours = Vec::new();
    for w in 0..=u16::MAX {
        let insn = match decode(w) {
            Insn::Ext32 => decode32(w, SECOND),
            i => i,
        };
        bin.extend_from_slice(&w.to_be_bytes());
        bin.extend_from_slice(&SECOND.to_be_bytes());
        ours.push(insn);
    }
    let dir = scratch_dir("objdump");
    let file = dir.join("all.bin");
    std::fs::write(&file, bin).unwrap();
    let out = Command::new(objdump)
        .args(["-D", "-b", "binary", "-m", "sh2a", "-EB"])
        .arg(&file)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert!(out.status.success(), "objdump failed");
    let text = String::from_utf8_lossy(&out.stdout);
    let mut checked = 0;
    let mut failures = Vec::new();
    for line in text.lines() {
        // "   1c:	c3 00 	trapa	#0"
        let mut fields = line.splitn(3, '\t');
        let (Some(addr), Some(_), Some(asm)) = (fields.next(), fields.next(), fields.next()) else {
            continue;
        };
        let Ok(addr) = u32::from_str_radix(addr.trim().trim_end_matches(':'), 16) else {
            continue;
        };
        if addr % 4 != 0 {
            continue;
        }
        let word = (addr / 4) as u16;
        let theirs = normalize_objdump(asm);
        let ours = expected_text(ours[word as usize], addr);
        checked += 1;
        if theirs != ours {
            failures.push(format!("{word:04x}: ours `{ours}`, objdump `{theirs}`"));
        }
    }
    assert_eq!(checked, 65536);
    assert!(
        failures.is_empty(),
        "{} mismatches:\n{}",
        failures.len(),
        failures[..failures.len().min(40)].join("\n")
    );
}

fn normalize_objdump(asm: &str) -> String {
    let asm = asm.split('!').next().unwrap();
    let mut s = asm.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.starts_with(".word") {
        return ".word ?".into();
    }
    for (from, to) in [("movi20s", "movi20"), ("bt.s", "bt/s"), ("bf.s", "bf/s")] {
        if let Some(rest) = s.strip_prefix(from) {
            s = format!("{to}{rest}");
        }
    }
    s
}

/// Our disassembly, with PC-relative operands resolved the way objdump prints them.
fn expected_text(insn: Insn, addr: u32) -> String {
    let pc4 = addr + 4;
    let branch =
        |name: &str, disp: i16| format!("{name} 0x{:x}", pc4.wrapping_add(disp as i32 as u32));
    match insn {
        Insn::Bra { disp } => branch("bra", disp),
        Insn::Bsr { disp } => branch("bsr", disp),
        Insn::Bt { disp } => branch("bt", disp),
        Insn::Bf { disp } => branch("bf", disp),
        Insn::Bts { disp } => branch("bt/s", disp),
        Insn::Bfs { disp } => branch("bf/s", disp),
        Insn::MovWPc { disp, n } => format!("mov.w 0x{:x},r{n}", pc4 + disp as u32),
        Insn::MovLPc { disp, n } => format!("mov.l 0x{:x},r{n}", (pc4 & !3) + disp as u32),
        Insn::Mova { disp } => format!("mova 0x{:x},r0", (pc4 & !3) + disp as u32),
        Insn::FmovLoadDisp12 { m, disp, n } => format!("fmov.s @({},r{m}),fr{n}", disp * 4),
        Insn::FmovStoreDisp12 { m, disp, n } => format!("fmov.s fr{m},@({},r{n})", disp * 4),
        i => i.to_string(),
    }
}

// ---------------------------------------------------------------------------------------------
// Execution against the GDB simulator

const TEXT: u32 = 0x1000;
const DATA: u32 = 0x4_0000;
const INIT: u32 = DATA;
const SCRATCH: u32 = DATA + 0x400;
const SCRATCH_LEN: u32 = 0x1000;
const R14_BASE: u32 = SCRATCH + 0x800;
const R15_BASE: u32 = SCRATCH + 0xE00;
/// Floating-point transfers use r14 + [FP_AREA, FP_AREA + 0x200), filled with ordinary values:
/// random words would be NaNs and denormals, where the SH2A-FPU and the simulator differ by
/// design (DN = 1, SH NaN encoding).
const FP_AREA: u32 = 0x600;
const DUMP: u32 = SCRATCH + SCRATCH_LEN;
const DUMP_LEN: u32 = 0x100;
/// GBR byte operations stay above the saved registers.
const GBR_FREE: u32 = 0xA8;

/// xorshift64*.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + self.below((hi - lo + 1) as u64) as i64
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
    /// An interesting 32-bit value.
    fn word(&mut self) -> u32 {
        match self.below(6) {
            0 => self.range(-8, 8) as u32,
            1 => *self.pick(&[
                0,
                1,
                0x7FFF_FFFF,
                0x8000_0000,
                0xFFFF_FFFF,
                0x7F,
                0x80,
                0xFF,
                0x7FFF,
                0x8000,
                0xFFFF,
            ]),
            2 => self.next() as u32 & 0xFFFF,
            3 => (self.next() as u32 & 0xFF) as i8 as u32,
            _ => self.next() as u32,
        }
    }
    /// A float with a short mantissa and a moderate exponent.
    fn float(&mut self) -> f32 {
        let m = self.range(-4096, 4096) as f32;
        m * f32::powi(2.0, self.range(-12, 6) as i32)
    }
}

/// The floating-point setup of a block.
#[derive(Clone, Copy)]
struct FpuMode {
    double: bool,
    pair_moves: bool,
}

struct Gen {
    rng: Rng,
    asm: String,
    /// Words pushed below R15_BASE.
    depth: i64,
    fpu: Option<FpuMode>,
}

/// Destination registers: r14 and r15 stay addresses.
fn dst(rng: &mut Rng) -> u32 {
    rng.below(14) as u32
}

fn src(rng: &mut Rng) -> u32 {
    rng.below(16) as u32
}

impl Gen {
    fn line(&mut self, s: impl AsRef<str>) {
        self.asm.push('\t');
        self.asm.push_str(s.as_ref());
        self.asm.push('\n');
    }

    fn set_r0(&mut self, v: i64) {
        self.line(format!("movi20\t#{v},r0"));
    }

    fn reset_r14(&mut self) {
        self.line(format!("movi20\t#{R14_BASE},r14"));
    }

    /// An instruction that is legal in a delay slot and does not move r14 or r15.
    fn slot_insn(&mut self) -> String {
        let r = &mut self.rng;
        let (m, n) = (src(r), dst(r));
        match r.below(12) {
            0 => format!("add\tr{m},r{n}"),
            1 => format!("mov\t#{},r{n}", r.range(-128, 127)),
            2 => format!("xor\tr{m},r{n}"),
            3 => format!("shll\tr{n}"),
            4 => format!("movt\tr{n}"),
            5 => format!("addc\tr{m},r{n}"),
            6 => "sett".into(),
            7 => "clrt".into(),
            8 => format!("mov.l\t@({},r14),r{n}", r.range(0, 15) * 4),
            9 => format!("sts\tpr,r{n}"),
            10 => format!("dt\tr{n}"),
            _ => format!("cmp/gt\tr{m},r{n}"),
        }
    }

    fn integer(&mut self) {
        let r = &mut self.rng;
        let (m, n) = (src(r), dst(r));
        let line = match r.below(10) {
            0 | 1 => {
                let op = r.pick(&[
                    "mov", "add", "addc", "addv", "sub", "subc", "subv", "and", "or", "xor", "tst",
                    "cmp/eq", "cmp/hs", "cmp/ge", "cmp/hi", "cmp/gt", "cmp/str", "div0s", "div1",
                    "dmuls.l", "dmulu.l", "mul.l", "muls.w", "mulu.w", "neg", "negc", "not",
                    "swap.b", "swap.w", "xtrct", "exts.b", "exts.w", "extu.b", "extu.w", "shad",
                    "shld",
                ]);
                format!("{op}\tr{m},r{n}")
            }
            2 => {
                let op = *r.pick(&[
                    "dt", "cmp/pl", "cmp/pz", "rotl", "rotr", "rotcl", "rotcr", "shal", "shar",
                    "shll", "shlr", "shll2", "shll8", "shll16", "shlr2", "shlr8", "shlr16", "movt",
                    "movrt", "clips.b", "clips.w", "clipu.b", "clipu.w",
                ]);
                if op.starts_with("clipu") {
                    // The simulator compares signed; the manual's CLIPU is unsigned. Agree on
                    // non-negative values only.
                    self.line(format!("shlr\tr{n}"));
                }
                format!("{op}\tr{n}")
            }
            3 => {
                let op = r.pick(&["bclr", "bset", "bst", "bld"]);
                format!("{op}\t#{},r{n}", r.below(8))
            }
            4 => match r.below(7) {
                0 => format!("mov\t#{},r{n}", r.range(-128, 127)),
                1 => format!("add\t#{},r{n}", r.range(-128, 127)),
                2 => format!(
                    "{}\t#{},r0",
                    r.pick(&["and", "or", "xor", "tst"]),
                    r.below(256)
                ),
                3 => format!("cmp/eq\t#{},r0", r.range(-128, 127)),
                4 => format!("movi20\t#{},r{n}", r.range(-(1 << 19), (1 << 19) - 1)),
                5 => format!("movi20s\t#{},r{n}", r.range(-(1 << 19), (1 << 19) - 1) << 8),
                _ => format!("mulr\tr0,r{n}"),
            },
            5 => r
                .pick(&["clrt", "sett", "nott", "clrmac", "div0u", "nop"])
                .to_string(),
            6 => {
                // Non-zero, non-(-1) divisor, so no division exception.
                let k = r.range(1, 127) * if r.chance(30) { -1 } else { 1 };
                let k = if k == -1 { 3 } else { k };
                let n = 1 + r.below(13);
                let op = if r.chance(50) { "divs" } else { "divu" };
                self.line(format!("mov\t#{k},r0"));
                format!("{op}\tr0,r{n}")
            }
            7 => match r.below(8) {
                0 => format!("lds\tr{m},{}", r.pick(&["mach", "macl", "pr"])),
                1 => format!("sts\t{},r{n}", r.pick(&["mach", "macl", "pr"])),
                2 => format!("ldc\tr{m},vbr"),
                3 => format!("stc\t{},r{n}", r.pick(&["vbr", "gbr", "sr"])),
                4 => {
                    // Only bits that exist: the simulator keeps any value.
                    let v = r.next() as u32 & 0x63F3;
                    self.line(format!("movi20\t#{v},r1"));
                    "ldc\tr1,sr".into()
                }
                _ => format!(
                    "{}\tr{m},r{n}",
                    r.pick(&["add", "sub", "addc", "subc", "xor"])
                ),
            },
            _ => {
                // DIV1 step sequence with a 16-bit divisor (the documented use).
                let (q, d) = (1 + r.below(13), 1 + r.below(13));
                if q == d {
                    return;
                }
                self.line(format!("shll16\tr{d}"));
                self.line("div0u");
                for _ in 0..self.rng.range(1, 16) {
                    self.line(format!("div1\tr{d},r{q}"));
                }
                format!("rotcl\tr{q}")
            }
        };
        self.line(line);
    }

    fn memory(&mut self) {
        let r = &mut self.rng;
        let n = dst(r);
        let m = r.below(14);
        let s = *r.pick(&["b", "w", "l"]);
        let unit = match s {
            "b" => 1,
            "w" => 2,
            _ => 4,
        };
        let line = match r.below(14) {
            0 => {
                let disp = r.range(0, 15) * unit;
                if s == "l" {
                    format!("mov.l\tr{m},@({disp},r14)")
                } else {
                    format!("mov.{s}\tr0,@({disp},r14)")
                }
            }
            1 => {
                let disp = r.range(0, 15) * unit;
                let n = if s == "l" { n } else { 0 };
                format!("mov.{s}\t@({disp},r14),r{n}")
            }
            2 => format!("mov.{s}\tr{m},@r14"),
            3 => format!("mov.{s}\t@r14,r{n}"),
            // Post-increment and pre-decrement go through r12, freshly pointed into scratch, so
            // r14 stays aligned. Rm = r12 and Rn = r12 are interesting cases.
            4 => {
                let a = R14_BASE as i64 + r.range(-64, 64) * 4;
                self.line(format!("movi20\t#{a},r12"));
                format!("mov.{s}\tr{m},@-r12")
            }
            5 => {
                // Not into r12: the manual skips the increment when Rm = Rn; the simulator
                // increments.
                let a = R14_BASE as i64 + r.range(-64, 64) * 4;
                let n = if n == 12 { 13 } else { n };
                self.line(format!("movi20\t#{a},r12"));
                format!("mov.{s}\t@r12+,r{n}")
            }
            6 => {
                let k = r.range(-16, 16) * unit;
                self.set_r0(k);
                if self.rng.chance(50) {
                    format!("mov.{s}\tr{m},@(r0,r14)")
                } else {
                    format!("mov.{s}\t@(r0,r14),r{n}")
                }
            }
            7 => {
                let disp = r.range(0, 0x500 / unit) * unit;
                match r.below(3) {
                    0 => format!("mov.{s}\tr{m},@({disp},r14)"),
                    1 => format!("mov.{s}\t@({disp},r14),r{n}"),
                    _ if s != "l" => format!("movu.{s}\t@({disp},r14),r{n}"),
                    _ => format!("mov.l\t@({disp},r14),r{n}"),
                }
            }
            8 => {
                let k = r.range(GBR_FREE as i64 / unit, (DUMP_LEN as i64 - 4) / unit) * unit;
                if r.chance(50) {
                    format!("mov.{s}\tr0,@({k},gbr)")
                } else {
                    format!("mov.{s}\t@({k},gbr),r0")
                }
            }
            9 => {
                let k = r.range(GBR_FREE as i64, DUMP_LEN as i64 - 1);
                let op = *r.pick(&["and.b", "or.b", "xor.b", "tst.b"]);
                let imm = r.below(256);
                self.set_r0(k);
                format!("{op}\t#{imm},@(r0,gbr)")
            }
            10 => match r.below(2) {
                0 => "tas.b\t@r14".into(),
                _ => {
                    let op = r.pick(&[
                        "bclr.b",
                        "bset.b",
                        "bst.b",
                        "bld.b",
                        "band.b",
                        "bor.b",
                        "bxor.b",
                        "bldnot.b",
                        "bandnot.b",
                        "bornot.b",
                    ]);
                    format!("{op}\t#{},@({},r14)", r.below(8), r.range(0, 0x400))
                }
            },
            11 => {
                let a = R14_BASE as i64 + r.range(-64, 64) * 4;
                let store = r.chance(50);
                self.line(format!("movi20\t#{a},r12"));
                if store {
                    format!("mov.{s}\tr0,@r12+")
                } else {
                    format!("mov.{s}\t@-r12,r0")
                }
            }
            12 => {
                // MAC.L on two scratch arrays, with SR.S clear. The simulator's MAC.W keeps a
                // 10-bit MACH (SH-1) and its MAC.L ignores the S=1 saturation, so those are left
                // to the unit tests.
                let (a, b) = (r.range(0, 0x100) * 4, r.range(0x100, 0x200) * 4);
                let op = "mac.l";
                let sr = r.next() as u32 & 0x63F1;
                self.line(format!("movi20\t#{sr},r1"));
                self.line("ldc\tr1,sr");
                self.line(format!("movi20\t#{},r12", SCRATCH as i64 + a));
                self.line(format!("movi20\t#{},r13", SCRATCH as i64 + b));
                for _ in 0..self.rng.range(1, 3) {
                    self.line(format!("{op}\t@r12+,@r13+"));
                }
                return;
            }
            _ => return self.stack(),
        };
        self.line(line);
    }

    fn stack(&mut self) {
        let r = &mut self.rng;
        let push = self.depth < 64 && (self.depth < 16 || r.chance(50));
        if push {
            match r.below(4) {
                0 => {
                    let m = r.below(16);
                    self.depth += m as i64 + 1;
                    self.line(format!("movml.l\tr{m},@-r15"));
                }
                1 => {
                    let m = r.below(16);
                    self.depth += 16 - m as i64;
                    self.line(format!("movmu.l\tr{m},@-r15"));
                }
                2 => {
                    self.depth += 1;
                    let reg = r.pick(&["mach", "macl", "pr", "fpul"]);
                    self.line(format!("sts.l\t{reg},@-r15"));
                }
                _ => {
                    self.depth += 1;
                    let reg = r.pick(&["sr", "gbr", "vbr"]);
                    self.line(format!("stc.l\t{reg},@-r15"));
                }
            }
        } else {
            match r.below(4) {
                0 if self.depth >= 14 => {
                    let n = r.below(14);
                    self.depth -= n as i64 + 1;
                    self.line(format!("movml.l\t@r15+,r{n}"));
                }
                1 if self.depth >= 16 => {
                    let n = 1 + r.below(14);
                    self.depth -= 16 - n as i64;
                    self.line(format!("movmu.l\t@r15+,r{n}"));
                    self.reset_r14();
                }
                2 if self.depth >= 1 => {
                    self.depth -= 1;
                    let reg = r.pick(&["mach", "macl", "pr", "fpul"]);
                    self.line(format!("lds.l\t@r15+,{reg}"));
                }
                3 if self.depth >= 1 => {
                    self.depth -= 1;
                    if r.chance(50) {
                        // A stacked SR with only existing bits.
                        let v = r.next() as u32 & 0x63F3;
                        self.line(format!("movi20\t#{v},r1"));
                        self.line("mov.l\tr1,@-r15");
                        self.line("ldc.l\t@r15+,sr");
                    } else {
                        self.line("ldc.l\t@r15+,vbr");
                    }
                }
                _ => {}
            }
        }
    }

    fn branch(&mut self) {
        let r = &mut self.rng;
        match r.below(6) {
            0 | 1 => {
                let op = r.pick(&["bt", "bf"]);
                self.line(format!("{op}\t1f"));
                self.integer();
                self.asm.push_str("1:\n");
            }
            2 | 3 => {
                let op = *r.pick(&["bra", "bt/s", "bf/s", "bsr"]);
                self.line(format!("{op}\t1f"));
                let slot = self.slot_insn();
                self.line(slot);
                self.integer();
                self.asm.push_str("1:\n");
            }
            4 => {
                // PC-relative loads of a literal placed after the code.
                let n = dst(r);
                let v = r.word();
                let op = r.below(3);
                // Not in the delay slot: the simulator rejects PC-relative loads there, which the
                // SH-2A allows (the unit tests cover that case).
                match op {
                    0 => self.line(format!("mov.l\t2f,r{n}")),
                    1 => self.line(format!("mov.w\t2f,r{n}")),
                    _ => self.line("mova\t2f,r0"),
                }
                self.line("bra\t3f");
                self.line("nop");
                self.asm.push_str("\t.align 2\n");
                if op == 1 {
                    let _ = writeln!(self.asm, "2:\t.word\t{}\n\t.align 2", v & 0xFFFF);
                } else {
                    let _ = writeln!(self.asm, "2:\t.long\t{v}");
                }
                self.asm.push_str("3:\n");
                if op == 2 {
                    // Make r0 position-independent: keep the low bits only.
                    self.line("and\t#3,r0");
                }
            }
            _ => {
                // JSR/N and RTS/N through a subroutine placed inline.
                let n = dst(r);
                self.line("bra\t3f");
                self.line("nop");
                self.asm.push_str("\t.align 2\n2:\n");
                self.line(format!("add\t#1,r{n}"));
                let ret = if self.rng.chance(50) {
                    "rts/n".to_string()
                } else {
                    format!("rtv/n\tr{n}")
                };
                self.line(ret);
                self.asm.push_str("3:\n");
                self.line("mov.l\t4f,r1");
                self.line("sts.l\tpr,@-r15");
                self.line("jsr/n\t@r1");
                self.line("lds.l\t@r15+,pr");
                self.line("bra\t5f");
                self.line("nop");
                self.asm.push_str("\t.align 2\n4:\t.long\t2b\n5:\n");
            }
        }
    }

    fn fpu(&mut self, mode: FpuMode) {
        let r = &mut self.rng;
        let pick = if mode.double {
            |r: &mut Rng| (r.below(8) * 2) as u32
        } else {
            |r: &mut Rng| r.below(16) as u32
        };
        let prefix = if mode.double { "dr" } else { "fr" };
        let (m, n) = (pick(r), pick(r));
        let line = match r.below(9) {
            // FMAC is fused on the SH2A-FPU and rounds twice in the simulator: unit tests only.
            0 | 1 | 2 | 6 => {
                let op = r.pick(&["fadd", "fsub", "fmul", "fdiv", "fcmp/eq", "fcmp/gt"]);
                format!("{op}\t{prefix}{m},{prefix}{n}")
            }
            3 => {
                let op = r.pick(&["fneg", "fabs", "fsqrt"]);
                if *op == "fsqrt" {
                    self.line(format!("fabs\t{prefix}{n}"));
                }
                format!("{op}\t{prefix}{n}")
            }
            4 if !mode.double => {
                let op = r.pick(&["fldi0", "fldi1"]);
                format!("{op}\tfr{n}")
            }
            4 => {
                let op = r.pick(&["fcnvsd\tfpul,", "fcnvds\t"]);
                if op.starts_with("fcnvsd") {
                    // FPUL holds a single produced by FCNVDS, not a random word.
                    self.line(format!("fcnvds\tdr{m},fpul"));
                    format!("fcnvsd\tfpul,dr{n}")
                } else {
                    format!("fcnvds\tdr{m},fpul")
                }
            }
            5 => match r.below(4) {
                0 if !mode.double => format!("flds\tfr{m},fpul"),
                1 if !mode.double => {
                    self.line(format!("flds\tfr{m},fpul"));
                    format!("fsts\tfpul,fr{n}")
                }
                2 => {
                    let v = r.range(-100_000, 100_000);
                    self.line(format!("movi20\t#{v},r1"));
                    self.line("lds\tr1,fpul");
                    format!("float\tfpul,{prefix}{n}")
                }
                _ => format!("ftrc\t{prefix}{m},fpul"),
            },
            7 => {
                let (m, n) = if mode.pair_moves {
                    ((m & !1), (n & !1))
                } else {
                    (m, n)
                };
                let p = if mode.pair_moves { "dr" } else { "fr" };
                format!("fmov\t{p}{m},{p}{n}")
            }
            _ => {
                // Transfers through scratch memory.
                let (m, n) = if mode.pair_moves {
                    ((m & !1), (n & !1))
                } else {
                    (m, n)
                };
                let p = if mode.pair_moves { "dr" } else { "fr" };
                let size = if mode.pair_moves { 8 } else { 4 };
                let suffix = if mode.pair_moves { "d" } else { "s" };
                let disp = FP_AREA as i64 + r.range(0, 0x200 / size - 1) * size;
                match r.below(4) {
                    0 => format!("fmov.{suffix}\t{p}{m},@({disp},r14)"),
                    1 => format!("fmov.{suffix}\t@({disp},r14),{p}{n}"),
                    2 => {
                        self.set_r0(disp);
                        format!("fmov.{suffix}\t{p}{m},@(r0,r14)")
                    }
                    _ => {
                        self.set_r0(disp);
                        format!("fmov.{suffix}\t@(r0,r14),{p}{n}")
                    }
                }
            }
        };
        self.line(line);
    }

    fn body_insn(&mut self) {
        let fpu = self.fpu;
        match self.rng.below(10) {
            0..=3 => self.integer(),
            4..=5 => self.memory(),
            6 => self.branch(),
            7 => self.stack(),
            _ => match fpu {
                Some(mode) => self.fpu(mode),
                None => self.integer(),
            },
        }
    }
}

/// One generated test block: the body is a list of units (an instruction with any setup it
/// needs), so a prefix of it can be run to find the first unit that differs.
struct Block {
    prologue: String,
    units: Vec<String>,
    epilogue: String,
}

impl Block {
    fn source(&self, units: usize) -> String {
        let mut s = self.prologue.clone();
        for u in &self.units[..units] {
            s.push_str(u);
        }
        s.push_str(&self.epilogue);
        s
    }

    fn full(&self) -> String {
        self.source(self.units.len())
    }
}

/// Builds one test block.
fn generate(seed: u64, insns: usize) -> Block {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let fpu = match rng.below(4) {
        0 => None,
        1 => Some(FpuMode {
            double: true,
            pair_moves: rng.chance(50),
        }),
        _ => Some(FpuMode {
            double: false,
            pair_moves: rng.chance(30),
        }),
    };
    let mut g = Gen {
        rng,
        asm: String::new(),
        depth: 0,
        fpu,
    };

    // Data: initial register values and float values.
    let mut data = String::new();
    let _ = writeln!(data, "\t.data\n\t.align 3\ninit:");
    for _ in 0..14 {
        let v = g.rng.word();
        let _ = writeln!(data, "\t.long\t{v}");
    }
    for _ in 0..4 {
        let v = g.rng.word();
        let _ = writeln!(data, "\t.long\t{v}"); // mach, macl, pr, fpul
    }
    for _ in 0..8 {
        if fpu.is_some_and(|f| f.double) {
            let v = (g.rng.float() as f64 * (1.0 + g.rng.float() as f64 / 7.0)).to_bits();
            let _ = writeln!(data, "\t.long\t{}\n\t.long\t{}", (v >> 32) as u32, v as u32);
        } else {
            let (a, b) = (g.rng.float().to_bits(), g.rng.float().to_bits());
            let _ = writeln!(data, "\t.long\t{a}\n\t.long\t{b}");
        }
    }
    let fp_area = (R14_BASE - SCRATCH + FP_AREA) / 4..(R14_BASE - SCRATCH + FP_AREA + 0x200) / 4;
    let double = fpu.is_some_and(|f| f.double || f.pair_moves);
    let mut scratch_words: Vec<String> = Vec::new();
    while (scratch_words.len() as u32) < SCRATCH_LEN / 4 {
        if !fp_area.contains(&(scratch_words.len() as u32)) {
            scratch_words.push(g.rng.word().to_string());
        } else if double {
            let d = (g.rng.float() as f64 * (1.0 + g.rng.float() as f64 / 7.0)).to_bits();
            scratch_words.push(((d >> 32) as u32).to_string());
            scratch_words.push((d as u32).to_string());
        } else {
            scratch_words.push(g.rng.float().to_bits().to_string());
        }
    }
    let _ = writeln!(data, "\t.org\t{}", SCRATCH - DATA);
    for chunk in scratch_words.chunks(8) {
        let _ = writeln!(data, "\t.long\t{}", chunk.join(","));
    }
    let _ = writeln!(data, "\t.org\t{}\n\t.space\t{DUMP_LEN}", DUMP - DATA);

    // Prologue.
    let fpscr = match fpu {
        Some(f) => 0x0004_0000 | (f.double as u32) << 19 | (f.pair_moves as u32) << 20,
        None => 0x0004_0000,
    };
    g.asm.push_str("\t.text\n\t.global start\nstart:\n");
    g.line(format!("movi20s\t#{fpscr},r1"));
    g.line("lds\tr1,fpscr");
    g.line(format!("movi20\t#{INIT},r0"));
    g.line("add\t#56,r0");
    g.line("lds.l\t@r0+,mach");
    g.line("lds.l\t@r0+,macl");
    g.line("lds.l\t@r0+,pr");
    g.line("lds.l\t@r0+,fpul");
    if fpu.is_some_and(|f| f.pair_moves) {
        for i in (0..16).step_by(2) {
            g.line(format!("fmov.d\t@r0+,dr{i}"));
        }
    } else {
        for i in 0..16 {
            g.line(format!("fmov.s\t@r0+,fr{i}"));
        }
    }
    g.line(format!("movi20\t#{DUMP},r1"));
    g.line("ldc\tr1,gbr");
    let sr = g.rng.below(2) as u32 | (g.rng.below(2) as u32) << 8 | (g.rng.below(2) as u32) << 9;
    g.line(format!("movi20\t#{sr},r1"));
    g.line("ldc\tr1,sr");
    let vbr = g.rng.next() as u32 & 0x7FFFC;
    g.line(format!("movi20\t#{vbr},r1"));
    g.line("ldc\tr1,vbr");
    g.line(format!("movi20\t#{R14_BASE},r14"));
    g.line(format!("movi20\t#{R15_BASE},r15"));
    g.line(format!("movi20\t#{INIT},r0"));
    for i in (1..14).rev() {
        g.line(format!("mov.l\t@({},r0),r{i}", i * 4));
    }
    g.line("mov.l\t@r0,r0");

    let prologue = std::mem::take(&mut g.asm);
    let mut units = Vec::new();
    for _ in 0..insns {
        g.body_insn();
        units.push(std::mem::take(&mut g.asm));
    }

    // Epilogue: dump the state at DUMP (GBR), then write scratch and dump out.
    g.line("mov.l\tr0,@(0,gbr)");
    g.line("stc\tgbr,r0");
    for i in 1..16 {
        g.line(format!("mov.l\tr{i},@({},r0)", i * 4));
    }
    g.line("add\t#64,r0");
    // The simulator has no TBR: its slot stays zero.
    for (i, reg) in [
        "sr", "gbr", "mach", "macl", "pr", "vbr", "tbr", "fpul", "fpscr",
    ]
    .iter()
    .enumerate()
    {
        if *reg == "tbr" {
            continue;
        }
        let op = if ["sr", "gbr", "vbr", "tbr"].contains(reg) {
            "stc"
        } else {
            "sts"
        };
        g.line(format!("{op}\t{reg},r1"));
        g.line(format!("mov.l\tr1,@({},r0)", i * 4));
    }
    g.line("mov\t#0,r1");
    g.line("lds\tr1,fpscr");
    g.line("add\t#36,r0");
    for i in 0..16 {
        g.line(format!("fmov.s\tfr{i},@r0"));
        g.line("add\t#4,r0");
    }
    g.line(format!("movi20\t#{SCRATCH},r6"));
    g.line(format!("movi20\t#{},r7", SCRATCH_LEN + DUMP_LEN));
    g.line("mov\t#4,r4");
    g.line("mov\t#1,r5");
    g.line("trapa\t#34");
    g.line("mov\t#1,r4");
    g.line("mov\t#0,r5");
    g.line("trapa\t#34");
    g.asm.push_str(&data);
    Block {
        prologue,
        units,
        epilogue: g.asm,
    }
}

/// Flat memory for our CPU.
struct Ram {
    mem: Vec<u8>,
}

impl Ram {
    fn at(&mut self, a: u32, len: usize) -> &mut [u8] {
        let a = a as usize;
        assert!(
            a + len <= self.mem.len(),
            "access out of test memory at {a:#x}"
        );
        &mut self.mem[a..a + len]
    }
}

impl Bus for Ram {
    fn read8(&mut self, a: u32) -> u8 {
        self.at(a, 1)[0]
    }
    fn read16(&mut self, a: u32) -> u16 {
        u16::from_be_bytes(self.at(a, 2).try_into().unwrap())
    }
    fn read32(&mut self, a: u32) -> u32 {
        u32::from_be_bytes(self.at(a, 4).try_into().unwrap())
    }
    fn write8(&mut self, a: u32, v: u8) {
        self.at(a, 1)[0] = v;
    }
    fn write16(&mut self, a: u32, v: u16) {
        self.at(a, 2).copy_from_slice(&v.to_be_bytes());
    }
    fn write32(&mut self, a: u32, v: u32) {
        self.at(a, 4).copy_from_slice(&v.to_be_bytes());
    }
}

/// Loads the PT_LOAD segments of a big-endian ELF32 file; returns the entry point.
fn load_elf(elf: &[u8], ram: &mut Ram) -> u32 {
    let u16_at = |o: usize| u16::from_be_bytes([elf[o], elf[o + 1]]) as usize;
    let u32_at = |o: usize| u32::from_be_bytes(elf[o..o + 4].try_into().unwrap());
    assert_eq!(&elf[..6], b"\x7fELF\x01\x02", "not a big-endian ELF32 file");
    let (phoff, phentsize, phnum) = (u32_at(28) as usize, u16_at(42), u16_at(44));
    for i in 0..phnum {
        let ph = phoff + i * phentsize;
        if u32_at(ph) != 1 {
            continue;
        }
        let (offset, vaddr, filesz) = (
            u32_at(ph + 4) as usize,
            u32_at(ph + 8),
            u32_at(ph + 16) as usize,
        );
        ram.at(vaddr, filesz)
            .copy_from_slice(&elf[offset..offset + filesz]);
    }
    u32_at(24)
}

/// Runs our CPU from the entry point to the first `trapa #34`; returns the output region.
fn run_ours(elf: &[u8]) -> Result<Vec<u8>, String> {
    let mut ram = Ram {
        mem: vec![0; 0x8_0000],
    };
    let mut cpu = Cpu::new();
    cpu.pc = load_elf(elf, &mut ram);
    for _ in 0..1_000_000 {
        let word = ram.read16(cpu.pc);
        if decode(word) == (Insn::Trapa { imm: 34 }) {
            return Ok(ram.at(SCRATCH, (SCRATCH_LEN + DUMP_LEN) as usize).to_vec());
        }
        let pc = cpu.pc;
        if let sh2a::Step::Exception { vector, .. } = cpu.step(&mut ram) {
            return Err(format!("exception {vector} at {pc:#x}"));
        }
    }
    Err("did not finish".into())
}

const DUMP_NAMES: [&str; 25] = [
    "r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7", "r8", "r9", "r10", "r11", "r12", "r13", "r14",
    "r15", "sr", "gbr", "mach", "macl", "pr", "vbr", "tbr", "fpul", "fpscr",
];

/// Single-precision results where the SH2A-FPU and the simulator differ by design: the FPU
/// flushes denormals to zero (FPSCR.DN = 1) and encodes NaNs the other way round.
fn fp_deviation(ours: u32, sim: u32) -> bool {
    let nan = |v: u32| v & 0x7F80_0000 == 0x7F80_0000 && v & 0x7F_FFFF != 0;
    let flushed = ours & 0x7FFF_FFFF == 0 && f32::from_bits(sim).abs() < f32::MIN_POSITIVE;
    flushed || (nan(ours) && nan(sim))
}

fn zero_pair(hi: u32, lo: u32) -> bool {
    hi & 0x7FFF_FFFF == 0 && lo == 0
}

fn nan_pair(hi: u32, lo: u32) -> bool {
    hi & 0x7FF0_0000 == 0x7FF0_0000 && (hi & 0xF_FFFF != 0 || lo != 0)
}

/// Describes the differences between two output regions; empty when they agree.
fn compare(ours: &[u8], theirs: &[u8]) -> Vec<String> {
    let word = |b: &[u8], i: usize| u32::from_be_bytes(b[i..i + 4].try_into().unwrap());
    let mut diffs = Vec::new();
    let dump = SCRATCH_LEN as usize;
    for i in (0..SCRATCH_LEN as usize).step_by(4) {
        let (a, b) = (word(ours, i), word(theirs, i));
        if a != b {
            diffs.push(format!(
                "mem {:#x}: ours {a:#010x}, sim {b:#010x}",
                SCRATCH as usize + i
            ));
        }
    }
    for (k, name) in DUMP_NAMES.iter().enumerate() {
        let (mut a, mut b) = (word(ours, dump + 4 * k), word(theirs, dump + 4 * k));
        if *name == "fpul" && (fp_deviation(a, b) || (a == 0x7FFF_FFFF && b == 0x8000_0000)) {
            // FTRC of a positive out-of-range value: the manual saturates, the simulator uses the
            // host (x86) conversion.
            continue;
        }
        if *name == "fpscr" {
            // The simulator keeps no cause or flag bits; DN always reads 1 on the SH2A-FPU.
            let mask = !(0x3_F07C | 1 << 18);
            a &= mask;
            b &= mask;
        }
        if a != b {
            diffs.push(format!("{name}: ours {a:#010x}, sim {b:#010x}"));
        }
    }
    let fr: Vec<(u32, u32)> = (0..16)
        .map(|i| {
            (
                word(ours, dump + 4 * (25 + i)),
                word(theirs, dump + 4 * (25 + i)),
            )
        })
        .collect();
    for i in 0..16 {
        let (a, b) = fr[i];
        let (hi, lo) = (fr[i & !1], fr[i | 1]);
        let as_double = |h: u32, l: u32| f64::from_bits((h as u64) << 32 | l as u64);
        let accepted = a == b
            || fp_deviation(a, b)
            || (zero_pair(hi.0, lo.0) && as_double(hi.1, lo.1).abs() < f32::MIN_POSITIVE as f64)
            || (nan_pair(hi.0, lo.0) && nan_pair(hi.1, lo.1));
        if !accepted {
            diffs.push(format!(
                "fr{i}: ours {a:#010x} ({}), sim {b:#010x} ({})",
                f32::from_bits(a),
                f32::from_bits(b)
            ));
        }
    }
    for i in (dump + 4 * 41..dump + DUMP_LEN as usize).step_by(4) {
        let (a, b) = (word(ours, i), word(theirs, i));
        if a != b {
            diffs.push(format!(
                "gbr area {:#x}: ours {a:#010x}, sim {b:#010x}",
                SCRATCH as usize + i
            ));
        }
    }
    diffs
}

fn build(tools: &Tools, dir: &Path, name: &str, asm: &str) -> Vec<u8> {
    let (s, o, elf) = (
        dir.join(format!("{name}.s")),
        dir.join(format!("{name}.o")),
        dir.join(format!("{name}.elf")),
    );
    std::fs::write(&s, asm).unwrap();
    let out = Command::new(&tools.as_)
        .args(["-isa=sh2a", "-big", "-o"])
        .arg(&o)
        .arg(&s)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "as failed:\n{}\n{asm}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = Command::new(&tools.ld)
        .args([
            "-EB",
            "-e",
            "start",
            &format!("-Ttext={TEXT:#x}"),
            &format!("-Tdata={DATA:#x}"),
            "-o",
        ])
        .arg(&elf)
        .arg(&o)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "ld failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read(elf).unwrap()
}

/// Assembles and runs one program on both sides; returns the differences.
fn run_both(tools: &Tools, dir: &Path, seed: u64, asm: &str) -> Vec<String> {
    let elf = build(tools, dir, &format!("case{seed}"), asm);
    let sim = Command::new(&tools.run)
        .arg(dir.join(format!("case{seed}.elf")))
        .output()
        .unwrap();
    let theirs = sim.stdout;
    if theirs.len() != (SCRATCH_LEN + DUMP_LEN) as usize {
        return vec![format!(
            "simulator wrote {} bytes: {}",
            theirs.len(),
            String::from_utf8_lossy(&sim.stderr)
        )];
    }
    match run_ours(&elf) {
        Ok(ours) => compare(&ours, &theirs),
        Err(e) => vec![e],
    }
}

/// With `SH2A_DIFF_BISECT=<seed>`, prints the first unit of that block after which the two
/// sides differ.
#[test]
fn bisect_block() {
    let Some(seed) = std::env::var("SH2A_DIFF_BISECT")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    else {
        return;
    };
    let tools = tools().expect("tools");
    let dir = scratch_dir("bisect");
    let block = generate(seed, 48);
    for k in 0..=block.units.len() {
        let diffs = run_both(&tools, &dir, seed, &block.source(k));
        if !diffs.is_empty() {
            let context: String = block.units[k.saturating_sub(3)..k].concat();
            panic!(
                "seed {seed} differs after unit {k}:\n{context}\n  {}",
                diffs.join("\n  ")
            );
        }
    }
    eprintln!("seed {seed}: no difference");
}

#[test]
fn random_blocks_match_gdb_simulator() {
    let Some(tools) = tools() else {
        eprintln!("skipping: needs SuperH binutils with -isa=sh2a and sh-elf-run (set SH2A_TOOLS)");
        return;
    };
    let cases: u64 = std::env::var("SH2A_DIFF_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    let first: u64 = std::env::var("SH2A_DIFF_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let dir = scratch_dir("diff");
    let mut failures: Vec<(u64, Vec<String>, String)> = Vec::new();
    for seed in first..first + cases {
        let block = generate(seed, 48);
        let asm = block.full();
        let diffs = run_both(&tools, &dir, seed, &asm);
        if !diffs.is_empty() {
            failures.push((seed, diffs, asm));
        }
    }
    std::fs::remove_dir_all(&dir).ok();
    if let Some((_, _, asm)) = failures.first() {
        let summary: Vec<String> = failures
            .iter()
            .map(|(seed, diffs, _)| {
                format!(
                    "seed {seed}:\n  {}",
                    diffs[..diffs.len().min(4)].join("\n  ")
                )
            })
            .collect();
        panic!(
            "{} of {cases} blocks differ:\n{}\nfirst block:\n{asm}",
            failures.len(),
            summary.join("\n")
        );
    }
}
