//! The machine: CPU and bus, direct boot, stepping and the trace.

use std::collections::BTreeMap;
use std::fmt;
use std::io::Write;

use four0four_next_image::{TAG_LEN, UpdateFile};
use sh2a::cpu::vector;
use sh2a::{Cpu, Decoder, Insn, Step, decode32};

use crate::bus::{Access, Fault, SDRAM_BASE, SystemBus, UnknownAccess};
use crate::clock::{CYCLES_PER_INSTRUCTION, NEVER};
use crate::code::{Entry, Kind};
use crate::flash::{self, Flash};
use crate::intc;
use crate::registers::Registers;

/// Where the application image runs.
pub const IMAGE_BASE: u32 = 0x0C08_0000;
/// Where the updater writes the update file in the flash (offset from the flash base).
pub const APP_IN_FLASH: usize = 0x8_0000;

/// Busy-wait loops that [`Machine::step`] runs many passes of at once. Each only reads RAM and
/// changes registers, so until the next device event (the only thing that can change what it
/// reads) each pass does the same. Matched by their instructions, not their address, so they
/// work on any build.
#[derive(Debug, Clone, Copy)]
enum BusyLoop {
    /// `mov r3,r4; add #-1,r3; cmp/pl r4; bt` back to the first: 1.07's `delay_loop`. With
    /// r3 = n at the top it makes n + 1 passes (one if n ≤ 0).
    Countdown,
    /// `tst r3,r3; bt <wait>; mov.b @r5,r4; tst r4,r4; bt/s` back to the first, `add #-1,r3` in
    /// the slot: `ms_task_wait` counting passes while the tick flag at r5 is 0.
    TickCount,
    /// `mov.b @r5,r4; tst r4,r4; bf <done>; tst r3,r3; bt` back to the first: the same wait once
    /// the count reached 0.
    TickWait,
}

/// The first words of [`BUSY_LOOPS`], to rule most instructions out at once.
pub(crate) const LOOP_FIRST_WORDS: [u16; 3] =
    [BUSY_LOOPS[0].0[0], BUSY_LOOPS[1].0[0], BUSY_LOOPS[2].0[0]];

const BUSY_LOOPS: [(&[u16], BusyLoop); 3] = [
    (&[0x6433, 0x73FF, 0x4415, 0x89FB], BusyLoop::Countdown),
    (
        &[0x2338, 0x89FA, 0x6450, 0x2448, 0x8DFA, 0x73FF],
        BusyLoop::TickCount,
    ),
    (
        &[0x6450, 0x2448, 0x8B05, 0x2338, 0x89FA],
        BusyLoop::TickWait,
    ),
];

#[derive(Debug, Clone)]
pub struct Options {
    pub unknown: UnknownAccess,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            unknown: UnknownAccess::Stop,
        }
    }
}

/// Recent steps kept for reports and the debugger (a power of two: the history is a ring
/// whose size is fixed, to keep each step cheap), with up to 8 data accesses each.
pub const HISTORY: usize = 64;

/// Why a run stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// An access to something the emulator does not model.
    Unknown(Fault),
    /// A CPU exception no correct run raises (illegal instruction, address error…). `pc` is the
    /// instruction that raised it.
    Exception {
        vector: u32,
        pc: u32,
    },
    /// SLEEP (at `pc`), and no device event will ever wake the CPU.
    Sleep {
        pc: u32,
    },
    Breakpoint(u32),
    /// A data write touched a watched address (`addr`), made by the instruction at `pc`.
    Watchpoint {
        addr: u32,
        pc: u32,
    },
    /// The instruction budget ran out.
    Limit,
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stop::Unknown(fault) => {
                let a = fault.access;
                let dir = if a.write { "write of" } else { "read" };
                write!(f, "unknown access: {}-bit {dir}", a.size * 8)?;
                if a.write {
                    write!(f, " {:#x}", a.value)?;
                }
                write!(f, " at {:#010x}, {}", a.addr, fault.what)
            }
            Stop::Exception { vector, .. } => {
                write!(f, "CPU exception: {}", exception_name(*vector))
            }
            Stop::Sleep { .. } => write!(f, "SLEEP, and no device event can wake the CPU"),
            Stop::Breakpoint(a) => write!(f, "breakpoint at {a:#010x}"),
            Stop::Watchpoint { addr, pc } => {
                write!(f, "write to watched address {addr:#010x} by {pc:#010x}")
            }
            Stop::Limit => write!(f, "instruction limit reached"),
        }
    }
}

pub fn exception_name(v: u32) -> String {
    match v {
        vector::ILLEGAL => "general illegal instruction (vector 4)".into(),
        vector::SLOT_ILLEGAL => "slot illegal instruction (vector 6)".into(),
        vector::ADDRESS_ERROR => "address error (vector 9)".into(),
        vector::FPU => "FPU exception (vector 13)".into(),
        vector::BANK_OVERFLOW => "register bank overflow (vector 15)".into(),
        vector::BANK_UNDERFLOW => "register bank underflow (vector 16)".into(),
        vector::DIVIDE_BY_ZERO => "integer divide by zero (vector 17)".into(),
        vector::DIVIDE_OVERFLOW => "integer divide overflow (vector 18)".into(),
        v => format!("vector {v}"),
    }
}

/// One step in the history: an executed instruction, or an accepted interrupt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Record {
    /// Steps before this one (instructions, interrupts and sleep skips).
    pub seq: u64,
    /// Instructions executed before this one.
    pub n: u64,
    /// The instruction's address, or the interrupted address.
    pub pc: u32,
    /// The vector, for an accepted interrupt.
    pub interrupt: Option<u32>,
}

/// The name of an interrupt vector, for traces and reports.
pub fn interrupt_name(vector: u32) -> String {
    match intc::source(vector) {
        Some(s) => format!("{} ({vector})", s.name),
        None => format!("vector {vector}"),
    }
}

#[derive(Debug)]
pub enum BootError {
    File(four0four_next_image::Error),
    TooLarge(usize),
    /// The flash holds no update file at 0x20080000 (its length field is erased or too large).
    NoApp,
}

impl fmt::Display for BootError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BootError::File(e) => write!(f, "{e}"),
            BootError::TooLarge(n) => write!(f, "{n} bytes do not fit in the flash after 0x80000"),
            BootError::NoApp => write!(f, "no update file in the flash at 0x20080000"),
        }
    }
}

impl std::error::Error for BootError {}

/// The update file the flash holds at 0x20080000, if its length field is plausible: the bytes up
/// to the end of its tag.
pub fn app_in_flash(flash: &[u8]) -> Option<&[u8]> {
    let app = &flash[APP_IN_FLASH..];
    let tag_offset = u32::from_be_bytes(app[..4].try_into().unwrap()) as usize;
    app.get(..tag_offset.checked_add(TAG_LEN)?)
}

pub struct Machine {
    pub cpu: Cpu,
    pub bus: SystemBus,
    trace: Option<Box<dyn Write + Send>>,
    /// Interrupts accepted, by vector.
    pub interrupts: BTreeMap<u32, u64>,
    /// Addresses whose writes stop [`Machine::run`] (watchpoints).
    pub watch: Vec<u32>,
    /// Run the passes of known busy-wait loops at once (on by default). The result is the same
    /// either way, except for the trace hash and the trace's lines; off, every pass is executed.
    pub fast_forward: bool,
    /// Per cent of the time an instruction takes here, 100 at first: more is a slower CPU, as the chip's is with its
    /// caches and its SDRAM.
    pub slowness: u64,
    /// The session's record, if one is made (`operate::wait` keeps it). A copy of the machine has none.
    pub timeline: Option<Box<crate::timeline::Timeline>>,
}

/// The cycles from instruction `from` to instruction `to`. Counted from the first one, so that nothing is lost by rounding.
#[inline(always)]
fn time(from: u64, to: u64, slowness: u64) -> u64 {
    if slowness == 100 {
        (to - from) * CYCLES_PER_INSTRUCTION
    } else {
        to * slowness / 100 - from * slowness / 100
    }
}

/// A copy of the whole machine, for trying something from the same state. The copy writes no
/// trace.
impl Clone for Machine {
    fn clone(&self) -> Machine {
        Machine {
            cpu: self.cpu.clone(),
            bus: self.bus.clone(),
            trace: None,
            interrupts: self.interrupts.clone(),
            watch: self.watch.clone(),
            fast_forward: self.fast_forward,
            slowness: self.slowness,
            timeline: None,
        }
    }
}

impl Machine {
    pub fn new(cpu: Cpu, bus: SystemBus) -> Machine {
        Machine {
            cpu,
            bus,
            trace: None,
            interrupts: BTreeMap::new(),
            watch: Vec::new(),
            fast_forward: true,
            slowness: 100,
            timeline: None,
        }
    }

    /// Starts the application as Roland's bootloader would leave it, without the bootloader:
    /// - the update file sits in the flash at 0x20080000, as the updater writes it, and the rest
    ///   of the flash is erased (we do not have the bootloader);
    /// - then as [`Machine::boot`].
    pub fn direct_boot(update_file: &[u8], options: &Options) -> Result<Machine, BootError> {
        UpdateFile::parse(update_file).map_err(BootError::File)?;
        if update_file.len() > flash::SIZE - APP_IN_FLASH {
            return Err(BootError::TooLarge(update_file.len()));
        }
        let mut flash = Flash::erased();
        flash.load(APP_IN_FLASH, update_file);
        Machine::boot(flash, options)
    }

    /// Powers on with `flash`, standing in for Roland's bootloader:
    /// - the update file at 0x20080000 is checked and its image unpacked into SDRAM at
    ///   0x0C080000;
    /// - the module clocks the application uses without enabling them are on: MTU2 and SDHI0
    ///   (STBCR3.MSTP35 and MSTP34 cleared);
    /// - the CPU starts at the image's reset vector with its stack pointer, IMASK = 15.
    ///
    /// What the real bootloader does with a bad update file is unknown; here it is an error.
    pub fn boot(mut flash: Flash, options: &Options) -> Result<Machine, BootError> {
        let file = app_in_flash(flash.contents()).ok_or(BootError::NoApp)?;
        let file = UpdateFile::parse(file).map_err(BootError::File)?;
        flash.power_on();
        let mut bus = SystemBus::new(options.unknown);
        bus.flash = flash;
        let at = (IMAGE_BASE - SDRAM_BASE) as usize;
        bus.sdram[at..at + file.image.len()].copy_from_slice(&file.image);
        let stbcr3 = Registers::sh7263().find(0xFFFE_0408).expect("STBCR3");
        bus.set_register(stbcr3, 0x7E & !0x30);

        let mut cpu = Cpu::new();
        let word = |i: usize| u32::from_be_bytes(file.image[i..i + 4].try_into().unwrap());
        cpu.pc = word(0);
        cpu.r[15] = word(4);
        Ok(Machine::new(cpu, bus))
    }

    /// Turns the machine off and on again: the flash and the card in the slot keep their
    /// contents, everything else starts over (with effects on or off as they were).
    pub fn power_cycle(self, options: &Options) -> Result<Machine, BootError> {
        let effects = self.bus.wsp.effects();
        let card = self.bus.sdhi.card.map(|c| c.contents);
        let mut m = Machine::boot(self.bus.flash, options)?;
        m.bus.wsp.set_effects(effects);
        if let Some(c) = card {
            m.bus.sdhi.insert(c);
        }
        Ok(m)
    }

    /// Writes one line per instruction to `out` from now on: count, address, opcode, disassembly
    /// and data accesses.
    pub fn set_trace(&mut self, out: Option<Box<dyn Write + Send>>) {
        self.trace = out;
    }

    /// Whether the machine keeps its hash and its last steps ([`Machine::trace_hash`],
    /// [`Machine::history`]), as it does unless told otherwise. Off, both stay as they are and the
    /// machine runs faster; what it does is the same.
    pub fn set_recording(&mut self, on: bool) {
        self.bus.record.on = on;
    }

    /// A hash of every executed instruction's address and every data access, in order.
    pub fn trace_hash(&self) -> u64 {
        self.bus.record.hash
    }

    /// Recent instructions, oldest first.
    pub fn history(&self) -> impl Iterator<Item = &Record> {
        self.bus.record.steps.iter()
    }

    /// The data accesses of a step in the history.
    pub fn accesses_of(&self, r: &Record) -> impl Iterator<Item = &Access> {
        let seq = r.seq;
        self.bus
            .record
            .accesses
            .iter()
            .filter(move |(i, _)| *i == seq)
            .map(|(_, a)| a)
    }

    /// Takes one step, or returns why the machine can't go on. A step is one of:
    /// - accepting the interrupt the INTC sends, if the CPU's mask lets it in;
    /// - while the CPU sleeps, moving time on to the next device event;
    /// - executing one instruction (a delayed branch with its slot), then servicing the devices
    ///   if their next event is due;
    /// - or the passes of a busy-wait loop up to the next device event, at once
    ///   ([`Machine::fast_forward`]).
    pub fn step(&mut self) -> Option<Stop> {
        self.bus.keep_accesses = self.trace.is_some();
        self.advance()
    }

    /// [`Machine::step`]; the caller says whether the bus keeps the step's accesses.
    #[inline(never)]
    fn advance(&mut self) -> Option<Stop> {
        self.bus.intc.bank_number = self.cpu.bn as u8;
        if let Some(req) = self.bus.interrupt()
            && self.cpu.accepts(req.level)
        {
            self.accept(req);
            return self.bus.fault.take().map(Stop::Unknown);
        }
        if self.cpu.sleeping {
            if self.bus.next_event == NEVER {
                return Some(Stop::Sleep {
                    pc: self.cpu.pc.wrapping_sub(2),
                });
            }
            self.bus.now = self.bus.next_event;
            self.bus.update();
            self.bus.record.mix(0xFFFF_FFFF);
            self.bus.record.mix(self.bus.now as u32);
            self.bus.record.seq += 1;
            return None;
        }

        let pc = self.cpu.pc;
        // SDRAM and on-chip RAM code comes decoded from the bus's cache; anything else goes the CPU's own way.
        let entry = if pc & 1 == 0 {
            self.bus.code_entry(pc)
        } else {
            None
        };
        let may_loop = entry.is_none_or(|e| e.kind == Kind::MayLoop);
        if may_loop && self.skip_busy_loop() {
            return None;
        }
        let n = self.cpu.instructions;
        self.bus.pc = pc;
        if self.bus.keep_accesses {
            self.bus.accesses.clear();
        }
        self.bus.record.instruction(n, pc);
        let result = match entry {
            Some(e) => self.cpu.step_decoded(&mut self.bus, e.insn, e.len as u32),
            None => self.cpu.step(&mut self.bus),
        };
        self.bus.now += time(n, self.cpu.instructions, self.slowness);
        if self.trace.is_some() {
            self.write_trace(n, pc, None);
        }
        self.bus.record.seq += 1;
        self.settle(pc, result)
    }

    /// What follows an instruction at `pc`: the devices' next event, if it is due, and a stop.
    #[inline]
    fn settle(&mut self, pc: u32, result: Step) -> Option<Stop> {
        if self.bus.now >= self.bus.next_event {
            self.bus.update();
        }
        if self.bus.fault.is_some() {
            return self.bus.fault.take().map(Stop::Unknown);
        }
        match result {
            Step::Exception { vector, .. } if fatal(vector) => Some(Stop::Exception { vector, pc }),
            _ => None,
        }
    }

    /// Takes steps as [`Machine::advance`] does, up to `end` instructions and `steps` steps, but
    /// leaves out what can't matter from one instruction to the next: an interrupt's request, the
    /// devices and a stop change only when an instruction reaches a device, changes the CPU's
    /// mask, sleeps or raises an exception, or when the next event is due. Any of these ends the
    /// burst, and so does code outside the cache of decoded instructions.
    ///
    /// Returns whether it took any step, and why the machine can't go on, if it can't. The bus
    /// must not keep accesses, nor the machine write a trace.
    ///
    /// `RECORD` says whether the recorder is on: off, the steps are only counted at the end.
    #[inline(always)]
    fn burst<const RECORD: bool>(&mut self, end: u64, steps: u64) -> (bool, Option<Stop>) {
        if self.cpu.sleeping {
            return (false, None);
        }
        if let Some(req) = self.bus.interrupt()
            && self.cpu.accepts(req.level)
        {
            return (false, None);
        }
        self.bus.attention = false;
        self.bus.intc.bank_number = self.cpu.bn as u8;
        const { assert!(CYCLES_PER_INSTRUCTION == 1) };
        let to_event = self.bus.next_event.saturating_sub(self.bus.now);
        // A step is at least one instruction, so this also keeps to `steps`.
        let slowness = self.slowness;
        let to_event = if slowness == 100 {
            to_event
        } else {
            to_event * 100 / slowness + 1
        };
        let left = to_event.min(steps - self.bus.record.seq);
        let end = end.min(self.cpu.instructions.saturating_add(left));
        // Kept here, not in the CPU and the bus, while nothing else needs them. Time goes with the
        // instructions.
        let (mut n, mut pc) = (self.cpu.instructions, self.cpu.pc);
        let (n0, now0) = (n, self.bus.now);
        let mut taken = 0;
        let mut last = (pc, Step::Executed);
        loop {
            let Some(&Entry { insn, len, kind }) = self.bus.code.get(pc) else {
                break;
            };
            if kind == Kind::Plain {
                if RECORD {
                    self.bus.record.instruction(n, pc);
                    self.bus.record.seq += 1;
                } else {
                    taken += 1;
                }
                pc = match self.cpu.exec_plain(insn, pc) {
                    Some(target) => target,
                    None => pc.wrapping_add(2),
                };
                n += 1;
                if n >= end {
                    break;
                }
                continue;
            }
            self.bus.now = now0 + time(n0, n, slowness);
            if kind == Kind::MayLoop {
                if pc & 1 != 0 {
                    break;
                }
                (self.cpu.instructions, self.cpu.pc) = (n, pc);
                if self.skip_busy_loop() {
                    // It stops short of the next event.
                    (n, pc) = (self.cpu.instructions, self.cpu.pc);
                    if n >= end {
                        break;
                    }
                    continue;
                }
            }
            self.bus.pc = pc;
            if RECORD {
                self.bus.record.instruction(n, pc);
            }
            let at = pc;
            let result = (self.cpu).step_at(&mut self.bus, insn, len as u32, &mut pc, &mut n);
            if RECORD {
                self.bus.record.seq += 1;
            } else {
                taken += 1;
            }
            if n >= end || self.bus.attention || result != Step::Executed {
                last = (at, result);
                break;
            }
        }
        (self.cpu.instructions, self.cpu.pc) = (n, pc);
        self.bus.now = now0 + time(n0, n, slowness);
        self.bus.record.seq += taken;
        if n == n0 {
            return (false, None);
        }
        (true, self.settle(last.0, last.1))
    }

    /// The first watched address the last step wrote to.
    fn watched_write(&self) -> Option<u32> {
        self.bus.accesses.iter().filter(|a| a.write).find_map(|a| {
            self.watch
                .iter()
                .copied()
                .find(|&w| (a.addr..a.addr + a.size as u32).contains(&w))
        })
    }

    /// Interrupt exception processing for `req`.
    #[cold]
    #[inline(never)]
    fn accept(&mut self, req: intc::Request) {
        let pc = self.cpu.pc;
        let n = self.cpu.instructions;
        self.bus.pc = pc;
        self.bus.accesses.clear();
        let hash = self.bus.record.hash;
        let banking = self.bus.intc.banking(req.level);
        let taken = self
            .cpu
            .interrupt(&mut self.bus, req.vector, req.level, banking);
        *self.interrupts.entry(taken).or_default() += 1;
        self.bus.record.interrupt(hash, n, pc, taken);
        if self.trace.is_some() {
            self.write_trace(n, pc, Some(taken));
        }
        self.bus.record.seq += 1;
    }

    #[cold]
    fn write_trace(&mut self, n: u64, pc: u32, interrupt: Option<u32>) {
        let line = match interrupt {
            None => self.trace_line(n, pc),
            Some(v) => format!(
                "{n:>10} {pc:08X} interrupt {:<31} -> {:08X}",
                interrupt_name(v),
                self.cpu.pc
            ),
        };
        if let Some(out) = &mut self.trace {
            // A failing trace writer must not change the run; drop the trace instead.
            if writeln!(out, "{line}").is_err() {
                self.trace = None;
            }
        }
    }

    /// Runs until something stops it, at most `max` more instructions (and at most `max` more
    /// steps, so a CPU that sleeps through timer events with interrupts masked still stops).
    pub fn run(&mut self, max: u64, breakpoints: &[u32]) -> Stop {
        let end = self.cpu.instructions.saturating_add(max);
        let steps = self.bus.record.seq.saturating_add(max);
        let (any_break, any_watch) = (!breakpoints.is_empty(), !self.watch.is_empty());
        self.bus.keep_accesses = any_watch || self.trace.is_some();
        let bursts = !any_break && !self.bus.keep_accesses;
        while self.cpu.instructions < end && self.bus.record.seq < steps {
            if bursts {
                let burst = if self.bus.record.on {
                    self.burst::<true>(end, steps)
                } else {
                    self.burst::<false>(end, steps)
                };
                match burst {
                    (_, Some(stop)) => return stop,
                    (true, None) => continue,
                    (false, None) => {}
                }
            }
            if let Some(stop) = self.advance() {
                return stop;
            }
            if any_break && breakpoints.contains(&self.cpu.pc) {
                return Stop::Breakpoint(self.cpu.pc);
            }
            if any_watch && let Some(addr) = self.watched_write() {
                return Stop::Watchpoint {
                    addr,
                    pc: self.bus.pc,
                };
            }
        }
        Stop::Limit
    }

    /// Runs whole passes of a busy-wait loop ([`BusyLoop`]) at the PC as one step, if there is
    /// one and [`Machine::fast_forward`] is on: the registers, T, the instruction count and
    /// machine time end exactly as if the passes had run one by one. The passes stop short of
    /// the next device event and leave the pass that leaves the loop to the interpreter. No
    /// memory is written, so only breakpoints inside a loop body are passed over. The trace gets
    /// one line for the passes, and the hash one entry, so neither depends on how a run is split.
    ///
    /// 1.07 spends almost all of its time in such loops: the 1 ms task spins on the tick flag,
    /// counting passes for its load figure, and the start task's background loop calls
    /// `delay_loop` (0x0C0F03E4), about 40,000 passes a call, without end.
    #[inline(never)]
    fn skip_busy_loop(&mut self) -> bool {
        if !self.fast_forward {
            return false;
        }
        let pc = self.cpu.pc;
        let Some(first) = self.bus.peek(pc, 2) else {
            return false;
        };
        let at = |m: &Self, words: &[u16]| {
            words[0] as u32 == first
                && words[1..]
                    .iter()
                    .enumerate()
                    .all(|(i, &w)| m.bus.peek(pc + 2 * (i as u32 + 1), 2) == Some(w as u32))
        };
        let Some((words, kind)) = BUSY_LOOPS.iter().find(|(w, _)| at(self, w)) else {
            return false;
        };
        let pass = words.len() as u64;
        let r3 = self.cpu.r[3];
        let flag_clear = || self.bus.peek(self.cpu.r[5], 1) == Some(0);
        let passes = match kind {
            BusyLoop::Countdown => (r3 as i32).max(0) as u64,
            BusyLoop::TickCount if flag_clear() => r3 as u64,
            // Until the next event, which a device always has while 1.07 runs.
            BusyLoop::TickWait if r3 == 0 && flag_clear() => u32::MAX as u64,
            _ => 0,
        };
        let cycles = (pass * CYCLES_PER_INSTRUCTION * self.slowness).div_ceil(100);
        let before_event = self.bus.next_event.saturating_sub(self.bus.now + 1) / cycles;
        let k = passes.min(before_event);
        if k == 0 {
            return false;
        }
        match kind {
            BusyLoop::Countdown => {
                let r3 = (r3 as i32).wrapping_sub(k as i32);
                self.cpu.r[3] = r3 as u32;
                self.cpu.r[4] = r3.wrapping_add(1) as u32;
            }
            BusyLoop::TickCount => {
                self.cpu.r[3] = r3 - k as u32;
                self.cpu.r[4] = 0;
            }
            BusyLoop::TickWait => self.cpu.r[4] = 0,
        }
        self.cpu.set_t(true);
        let first = self.cpu.instructions;
        self.cpu.instructions += pass * k;
        self.bus.now += time(first, self.cpu.instructions, self.slowness);
        self.bus.record.mix(pc | 1);
        self.bus.record.mix(k as u32);
        self.bus.record.seq += 1;
        if let Some(out) = &mut self.trace
            && writeln!(out, "{first:>10} {pc:08X} busy loop: {k} passes at once").is_err()
        {
            self.trace = None;
        }
        true
    }

    /// The instruction at `addr`: its text with PC-relative operands resolved, and its length.
    pub fn disassemble(&self, addr: u32) -> (String, u32) {
        let Some(op) = self.bus.peek(addr, 2) else {
            return ("(no memory)".into(), 2);
        };
        let op = op as u16;
        match Decoder::get().first(op) {
            Insn::Ext32 => {
                let second = self.bus.peek(addr + 2, 2).unwrap_or(0) as u16;
                (decode32(op, second).text_at(addr), 4)
            }
            insn => {
                let mut text = insn.text_at(addr);
                if let (Insn::MovLPc { .. }, Some(t)) = (insn, insn.pc_target(addr))
                    && let Some(v) = self.bus.peek(t, 4)
                {
                    text = format!("{text:<24} ! {v:x}");
                }
                (text, 2)
            }
        }
    }

    fn trace_line(&self, n: u64, pc: u32) -> String {
        let (text, len) = self.disassemble(pc);
        let op = match len {
            4 => format!("{:08X}", self.bus.peek(pc, 4).unwrap_or(0)),
            _ => format!("{:04X}    ", self.bus.peek(pc, 2).unwrap_or(0)),
        };
        let mut line = format!("{n:>10} {pc:08X} {op} {text:<36}");
        for a in &self.bus.accesses {
            line.push(' ');
            line.push_str(&a.to_string());
        }
        line.trim_end().to_string()
    }
}

/// Exceptions a correct run never raises. TRAPA and interrupts are not stops.
fn fatal(v: u32) -> bool {
    matches!(
        v,
        vector::ILLEGAL
            | vector::SLOT_ILLEGAL
            | vector::ADDRESS_ERROR
            | vector::FPU
            | vector::BANK_OVERFLOW
            | vector::BANK_UNDERFLOW
            | vector::DIVIDE_BY_ZERO
            | vector::DIVIDE_OVERFLOW
    )
}
