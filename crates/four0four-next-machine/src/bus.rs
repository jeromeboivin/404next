//! The system bus: the SH7263 address map as the SP-404SX/A wires it (`docs/hardware/memory-map.md`).
//!
//! Each address is SDRAM, on-chip RAM, the NOR flash, the cache address arrays, a modelled
//! peripheral register, a **stand-in**, or **unknown**.
//! - Modelled peripherals: INTC, CMT, MTU2, DMAC, IIC3, the I/O ports, the A/D converter, SCIF0
//!   and the SD host with behaviour; BSC, CPG, power-down, PFC and cache control as latches; the
//!   WSP DSP's audio path ([`crate::wsp`]).
//! - Stand-ins are devices latched so the firmware can get past them: the unused serial ports
//!   1–3, and the WSP's registers beyond its audio path (programs, tables, effect settings).
//! - Unknown: an unmapped area, or a peripheral register no model handles.
//!
//! Stand-in and unknown accesses go into the [`AccessLog`]. Under [`UnknownAccess::Stop`] the first
//! unknown one also becomes the bus [`Fault`] that stops the machine.
//!
//! The bus also keeps the machine's time for its devices, the next time one of them needs
//! attention, and the interrupt request the INTC would send.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use sh2a::{Bus, Decoder, Insn, decode32};

use crate::adc::{self, Adc};
use crate::clock::NEVER;
use crate::cmt::{self, Cmt};
use crate::code::{CodeCache, Entry, Kind};
use crate::dmac::{self, Dmac};
use crate::flash::{self, Flash};
use crate::iic3::{self, Iic3};
use crate::intc::{self, Intc, Request};
use crate::machine::LOOP_FIRST_WORDS;
use crate::mtu2::{self, Mtu2};
use crate::panel::{self, Button};
use crate::ports::{self, Ports};
use crate::record::Recorder;
use crate::registers::{Register, Registers};
use crate::regs::{self, Regs};
use crate::scif::{self, Scif};
use crate::sdhi::{self, Sdhi};
use crate::wsp::{self, Wsp};

pub const SDRAM_BASE: u32 = 0x0C00_0000;
pub const SDRAM_SIZE: usize = 16 << 20;
pub const ON_CHIP_BASE: u32 = 0xFFF8_0000;
pub const ON_CHIP_SIZE: usize = 64 << 10;
/// Start of the on-chip peripheral registers.
pub const IO_BASE: u32 = 0xFFFC_0000;

/// Peripheral modules with no behaviour beyond holding what is written: their registers are
/// latches. Any other module is unknown until a later step models it.
const LATCHED_MODULES: &[&str] = &["BSC", "CPG", "Power-down", "PFC", "Cache"];

/// Peripheral modules latched as stand-ins until a later step models them. SCIF0 is modelled
/// (MIDI IN); channels 1–3 are unused.
const STAND_IN_MODULES: &[&str] = &["SCIF"];

/// The analog inputs at power-on: the knobs at their centre (CTRL 1–3 on AN2, AN1, AN0) and
/// the supply on the AC adaptor (AN3).
const DEFAULT_ANALOG: [u16; 8] = [512, 512, 512, 1023, 0, 0, 0, 0];

/// An SD host offset the model has no register for.
const SDHI_OTHER: Unknown = Unknown::Device("SDHI register the model does not know");

/// The WSP DSP's chip select, beyond what [`Wsp`] models.
const WSP: Unknown = Unknown::Device("WSP DSP on CS4");

/// What an access to something unknown does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UnknownAccess {
    /// Log it and stop the machine at the first one.
    #[default]
    Stop,
    /// Log it and carry on: writes are latched, reads return the last write (or the register's
    /// reset value, or 0). For surveys of what the firmware touches.
    Latch,
}

/// One data access, as seen on the bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Access {
    pub addr: u32,
    /// 1, 2 or 4 bytes.
    pub size: u8,
    pub value: u32,
    pub write: bool,
}

impl fmt::Display for Access {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let dir = if self.write { "W" } else { "R" };
        let v = match self.size {
            1 => format!("{:02X}", self.value),
            2 => format!("{:04X}", self.value),
            _ => format!("{:08X}", self.value),
        };
        write!(f, "{dir}{} {:08X}={v}", self.size * 8, self.addr)
    }
}

/// What an unknown address is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unknown {
    /// A register of a peripheral module the emulator does not model yet.
    Register(&'static Register),
    /// Peripheral space where the manual lists no register.
    UnnamedIo,
    /// A device the emulator does not model (or only stands in for).
    Device(&'static str),
    /// An area with nothing connected (or beyond the memory fitted).
    Unmapped(&'static str),
    /// An instruction fetch from an address that cannot hold code.
    Fetch,
}

impl fmt::Display for Unknown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unknown::Register(r) => write!(f, "{} register {}", r.module, r.name),
            Unknown::UnnamedIo => write!(f, "peripheral space with no register in the manual"),
            Unknown::Device(d) => write!(f, "{d}"),
            Unknown::Unmapped(a) => write!(f, "{a} (nothing connected)"),
            Unknown::Fetch => write!(f, "instruction fetch from a non-code area"),
        }
    }
}

/// The access that stopped the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fault {
    pub access: Access,
    /// Address of the instruction that made it.
    pub pc: u32,
    pub what: Unknown,
}

/// Accesses to one unknown address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    pub what: Unknown,
    pub reads: u64,
    pub writes: u64,
    pub first_pc: u32,
    pub last_pc: u32,
    /// The last value written, if any.
    pub last_write: Option<u32>,
    pub sizes: u8,
    /// A stand-in: latched, and never a fault.
    pub stand_in: bool,
}

/// Unknown accesses by address. Ordered, so reports are deterministic.
pub type AccessLog = BTreeMap<u32, LogEntry>;

/// Where an address leads.
enum Target {
    Sdram(usize),
    OnChip(usize),
    Flash(usize),
    CacheArray,
    Io,
    Wsp(u32),
    StandIn(Unknown),
    Unknown(Unknown),
}

/// The on-chip RAM offset of `a`, if `a` is in on-chip RAM.
#[inline]
fn on_chip_offset(a: u32) -> Option<usize> {
    let o = a.wrapping_sub(ON_CHIP_BASE) as usize;
    (o < ON_CHIP_SIZE).then_some(o)
}

/// The SDRAM offset of `a`, if `a` is in SDRAM (CS3, cached or uncached).
#[inline]
fn sdram_offset(a: u32) -> Option<usize> {
    const { assert!(SDRAM_SIZE == 1 << 24) };
    (a & 0xDF00_0000 == 0x0C00_0000).then_some((a & 0x00FF_FFFF) as usize)
}

fn decode(a: u32) -> Target {
    match a >> 26 {
        // CS0–CS7, cached (0x0000_0000–0x1FFF_FFFF) and uncached (+0x2000_0000).
        area @ 0..=15 => {
            let offset = (a & 0x03FF_FFFF) as usize;
            match area & 7 {
                0 if offset < flash::SIZE => Target::Flash(offset),
                0 => Target::Unknown(Unknown::Unmapped("CS0 beyond the flash")),
                3 if offset < SDRAM_SIZE => Target::Sdram(offset),
                3 => Target::Unknown(Unknown::Unmapped("CS3 beyond the SDRAM")),
                4 if wsp::handles(offset as u32) => Target::Wsp(offset as u32),
                4 => Target::StandIn(WSP),
                1 => Target::Unknown(Unknown::Unmapped("CS1")),
                2 => Target::Unknown(Unknown::Unmapped("CS2")),
                5 => Target::Unknown(Unknown::Unmapped("CS5")),
                6 => Target::Unknown(Unknown::Unmapped("CS6")),
                _ => Target::Unknown(Unknown::Unmapped("CS7")),
            }
        }
        _ if (0xF000_0000..0xF100_0000).contains(&a) => Target::CacheArray,
        _ if (ON_CHIP_BASE..ON_CHIP_BASE + ON_CHIP_SIZE as u32).contains(&a) => {
            Target::OnChip((a - ON_CHIP_BASE) as usize)
        }
        _ if a >= IO_BASE => Target::Io,
        _ => Target::Unknown(Unknown::Unmapped("reserved space")),
    }
}

/// The big-endian value of `size` bytes (1, 2 or 4) at `at`.
#[inline]
fn get(mem: &[u8], at: usize, size: u8) -> u32 {
    match size {
        1 => mem[at] as u32,
        2 => u16::from_be_bytes([mem[at], mem[at + 1]]) as u32,
        _ => u32::from_be_bytes(mem[at..at + 4].try_into().unwrap()),
    }
}

#[inline]
fn put(mem: &mut [u8], at: usize, size: u8, v: u32) {
    match size {
        1 => mem[at] = v as u8,
        2 => mem[at..at + 2].copy_from_slice(&(v as u16).to_be_bytes()),
        _ => mem[at..at + 4].copy_from_slice(&v.to_be_bytes()),
    }
}

fn mask(size: u8) -> u32 {
    if size == 4 {
        u32::MAX
    } else {
        (1 << (8 * size)) - 1
    }
}

/// A write to CS4: (machine time, address, size, value, PC).
pub type Cs4Write = (u64, u32, u8, u32, u32);

#[derive(Clone)]
pub struct SystemBus {
    /// The SDRAM. Write it through the bus once the CPU runs: the bus keeps decoded
    /// instructions, and only its writes clear them.
    pub sdram: Vec<u8>,
    pub(crate) code: CodeCache,
    pub on_chip: Vec<u8>,
    pub flash: Flash,
    /// Peripheral latches by byte address: the latched modules, and unknown registers under
    /// [`UnknownAccess::Latch`].
    latches: HashMap<u32, u8>,
    pub unknown: UnknownAccess,
    pub log: AccessLog,
    /// The first unknown access under [`UnknownAccess::Stop`], until the machine takes it.
    pub fault: Option<Fault>,
    /// Address of the instruction being executed, for the log.
    pub pc: u32,
    /// The run's fingerprint and the recent accesses, which the CPU's data accesses go into.
    pub(crate) record: Recorder,
    /// Data accesses since the machine last cleared them (instruction fetches excluded), if
    /// `keep_accesses` is on: a trace or a watchpoint needs them all.
    pub(crate) accesses: Vec<Access>,
    pub(crate) keep_accesses: bool,

    pub intc: Intc,
    pub cmt: Cmt,
    pub mtu2: Mtu2,
    pub dmac: Dmac,
    pub iic3: Iic3,
    pub ports: Ports,
    pub adc: Adc,
    pub scif: Scif,
    pub sdhi: Sdhi,
    pub wsp: Wsp,
    /// When set, every write to CS4 (the WSP), in order. For research; off unless a caller sets it.
    pub cs4_writes: Option<Vec<Cs4Write>>,
    /// Machine time in CPU cycles ([`crate::clock`]).
    pub now: u64,
    /// When a device next changes state on its own.
    pub next_event: u64,
    /// The INTC's request, recomputed when `irq_dirty`.
    irq: Option<Request>,
    /// A device's state changed, or `fault` was set.
    pub(crate) irq_dirty: bool,
    /// Something happened that [`crate::Machine`]'s bursts end for: `irq_dirty` was set, or the CPU
    /// changed what interrupts it takes.
    pub(crate) attention: bool,
    requesting: Vec<u32>,
}

/// What a peripheral-space address is.
enum Io {
    Latch,
    StandIn(Unknown),
    Unknown(Unknown),
}

impl SystemBus {
    pub fn new(unknown: UnknownAccess) -> SystemBus {
        let mut bus = SystemBus {
            sdram: vec![0; SDRAM_SIZE],
            code: CodeCache::default(),
            on_chip: vec![0; ON_CHIP_SIZE],
            flash: Flash::erased(),
            latches: HashMap::new(),
            unknown,
            log: AccessLog::new(),
            fault: None,
            pc: 0,
            record: Recorder::default(),
            accesses: Vec::new(),
            keep_accesses: false,
            intc: Intc::new(),
            cmt: Cmt::new(),
            mtu2: Mtu2::new(),
            dmac: Dmac::new(),
            iic3: Iic3::new(),
            ports: Ports::new(),
            adc: Adc::with_inputs(DEFAULT_ANALOG),
            scif: Scif::new(),
            sdhi: Sdhi::new(),
            wsp: Wsp::new(),
            cs4_writes: None,
            now: 0,
            next_event: NEVER,
            irq: None,
            irq_dirty: false,
            attention: false,
            requesting: Vec::with_capacity(16),
        };
        for r in Registers::sh7263().iter().filter(|r| latched(r)) {
            bus.set_register(r, r.init.unwrap_or(0));
        }
        bus
    }

    /// Sets a latched register's value (direct boot stands in for the bootloader with this).
    pub fn set_register(&mut self, r: &Register, value: u32) {
        for i in 0..r.bytes {
            let shift = 8 * (r.bytes - 1 - i);
            self.latches.insert(r.addr + i, (value >> shift) as u8);
        }
    }

    /// Reads memory without side effects or logging (debugger, disassembly). Unknown and
    /// peripheral addresses read as `None`.
    pub fn peek(&self, a: u32, size: u8) -> Option<u32> {
        match decode(a) {
            Target::Sdram(o) if o + size as usize <= SDRAM_SIZE => Some(get(&self.sdram, o, size)),
            Target::OnChip(o) if o + size as usize <= ON_CHIP_SIZE => {
                Some(get(&self.on_chip, o, size))
            }
            Target::Flash(o) if o + size as usize <= flash::SIZE => {
                Some(get(self.flash.contents(), o, size))
            }
            _ => None,
        }
    }

    /// Reads as the DMAC or a debugger does: the access is not part of the run's record.
    pub fn read(&mut self, a: u32, size: u8) -> u32 {
        self.load(a, size, false)
    }

    /// Writes as the DMAC or a debugger does: the access is not part of the run's record.
    pub fn write(&mut self, a: u32, size: u8, value: u32) {
        self.store(a, size, value, false)
    }

    /// A read, `recorded` if an instruction makes it.
    #[inline(always)]
    fn load(&mut self, a: u32, size: u8, recorded: bool) -> u32 {
        // Memory first: most accesses are to SDRAM or on-chip RAM.
        let value = if let Some(o) = sdram_offset(a) {
            get(&self.sdram, o, size)
        } else if let Some(o) = on_chip_offset(a) {
            get(&self.on_chip, o, size)
        } else {
            self.read_other(a, size)
        };
        self.accessed(a, size, value, false, recorded);
        value
    }

    #[inline(always)]
    fn accessed(&mut self, addr: u32, size: u8, value: u32, write: bool, recorded: bool) {
        let access = Access {
            addr,
            size,
            value,
            write,
        };
        if self.record.on | self.keep_accesses {
            self.note(access, recorded);
        }
    }

    #[inline(always)]
    fn note(&mut self, access: Access, recorded: bool) {
        if recorded {
            self.record.access(access);
        }
        if self.keep_accesses {
            self.keep(access);
        }
    }

    #[cold]
    #[inline(never)]
    fn keep(&mut self, access: Access) {
        self.accesses.push(access);
    }

    #[cold]
    #[inline(never)]
    fn read_other(&mut self, a: u32, size: u8) -> u32 {
        match decode(a) {
            Target::Sdram(o) => get(&self.sdram, o, size),
            Target::OnChip(o) => get(&self.on_chip, o, size),
            Target::Flash(o) => match size {
                1 => self.flash.read8(o) as u32,
                2 => self.flash.read16(o) as u32,
                _ => (self.flash.read16(o) as u32) << 16 | self.flash.read16(o + 2) as u32,
            },
            Target::CacheArray => {
                self.unknown(a, size, None, Unknown::Device("cache address array"))
            }
            Target::Io => match self.device(a, size, None, false) {
                Some(v) => v,
                None => match self.io_kind(a) {
                    Io::Latch => self.latch_read(a, size),
                    Io::StandIn(what) => self.stand_in(a, size, None, what),
                    Io::Unknown(what) => self.unknown(a, size, None, what),
                },
            },
            Target::Wsp(o) => self.wsp.read(o, size),
            Target::StandIn(what) => self.stand_in(a, size, None, what),
            Target::Unknown(what) => self.unknown(a, size, None, what),
        }
    }

    /// A write, `recorded` if an instruction makes it.
    #[inline(always)]
    fn store(&mut self, a: u32, size: u8, value: u32, recorded: bool) {
        let value = value & mask(size);
        self.accessed(a, size, value, true, recorded);
        if let Some(o) = sdram_offset(a) {
            put(&mut self.sdram, o, size, value);
            self.code.written(o, size);
        } else if let Some(o) = on_chip_offset(a) {
            put(&mut self.on_chip, o, size, value);
            self.code.written(o, size);
        } else {
            self.write_other(a, size, value, recorded);
        }
    }

    #[cold]
    #[inline(never)]
    fn write_other(&mut self, a: u32, size: u8, value: u32, recorded: bool) {
        match decode(a) {
            Target::Sdram(o) => {
                put(&mut self.sdram, o, size, value);
                self.code.written(o, size);
            }
            Target::OnChip(o) => {
                put(&mut self.on_chip, o, size, value);
                self.code.written(o, size);
            }
            Target::Flash(o) => match size {
                1 => self.flash.write16(o & !1, value as u16),
                2 => self.flash.write16(o, value as u16),
                _ => {
                    self.flash.write16(o, (value >> 16) as u16);
                    self.flash.write16(o + 2, value as u16);
                }
            },
            // Writes purge or invalidate lines; caches are not modelled, so there is nothing to do.
            Target::CacheArray => {}
            Target::Io => {
                if self.device(a, size, Some(value), recorded).is_none() {
                    match self.io_kind(a) {
                        Io::Latch => self.latch_write(a, size, value),
                        Io::StandIn(what) => {
                            self.stand_in(a, size, Some(value), what);
                        }
                        Io::Unknown(what) => {
                            self.unknown(a, size, Some(value), what);
                        }
                    }
                }
            }
            Target::Wsp(o) => {
                if let Some(t) = &mut self.cs4_writes {
                    t.push((self.now, a, size, value, self.pc));
                }
                self.wsp.write(o, size, value, self.now);
                self.changed();
            }
            Target::StandIn(what) => {
                if let Some(t) = &mut self.cs4_writes {
                    t.push((self.now, a, size, value, self.pc));
                }
                self.stand_in(a, size, Some(value), what);
            }
            Target::Unknown(what) => {
                self.unknown(a, size, Some(value), what);
            }
        }
    }

    /// An access to a modelled device's register: the value read (0 for a write), or `None` if
    /// no device model has a register at `a`. A write may start DMA transfers, `recorded` as the
    /// write is.
    fn device(&mut self, a: u32, size: u8, write: Option<u32>, recorded: bool) -> Option<u32> {
        fn go<R: Regs>(r: &mut R, a: u32, size: u8, write: Option<u32>, now: u64) -> Option<u32> {
            match write {
                None => regs::read(r, a, size, now),
                Some(v) => regs::write(r, a, size, v, now).then_some(0),
            }
        }
        let now = self.now;
        let v = if intc::contains(a) {
            go(&mut self.intc, a, size, write, now)
        } else if cmt::contains(a) {
            go(&mut self.cmt, a, size, write, now)
        } else if mtu2::contains(a) {
            go(&mut self.mtu2, a, size, write, now)
        } else if dmac::contains(a) {
            go(&mut self.dmac, a, size, write, now)
        } else if iic3::contains(a) {
            go(&mut self.iic3, a, size, write, now)
        } else if sdhi::contains(a) {
            go(&mut self.sdhi, a, size, write, now)
        } else if ports::contains(a) {
            go(&mut self.ports, a, size, write, now)
        } else if adc::contains(a) {
            go(&mut self.adc, a, size, write, now)
        } else if scif::contains(a) {
            go(&mut self.scif, a, size, write, now)
        } else {
            return None;
        };
        if v.is_some() {
            if write.is_some() {
                self.run_dma(recorded);
            }
            self.changed();
        }
        v
    }

    /// Moves data for every DMA channel that may transfer now.
    fn run_dma(&mut self, recorded: bool) {
        while let Some(i) = self.dmac.ready() {
            let (src, dst, unit) = self.dmac.transfer_unit(i);
            let (size, n) = if unit == 16 { (4, 4) } else { (unit as u8, 1) };
            for k in 0..n {
                let v = self.load(src + 4 * k, size, recorded);
                self.store(dst + 4 * k, size, v, recorded);
            }
        }
    }

    /// A device's state changed: its interrupt requests and next event may have too.
    fn changed(&mut self) {
        self.irq_dirty = true;
        self.attention = true;
        self.next_event = self
            .cmt
            .next_event()
            .min(self.mtu2.next_event())
            .min(self.adc.next_event())
            .min(self.scif.next_event())
            .min(self.wsp.next_event())
            .min(self.sdhi.next_event());
    }

    /// Brings the devices up to `now` (called when `now` reaches `next_event`).
    pub fn update(&mut self) {
        self.cmt.update(self.now);
        self.mtu2.update(self.now);
        self.adc.update(self.now);
        self.scif.update(self.now);
        self.sdhi.update(self.now);
        while let Some(requests) = self.wsp.tick(self.now) {
            for i in 0..2 {
                if requests >> i & 1 != 0 {
                    self.dmac.dreq(i);
                }
            }
            self.run_dma(false);
        }
        self.changed();
    }

    /// Presses or releases a panel button.
    pub fn button(&mut self, b: &Button, down: bool) {
        if down {
            self.ports.panel.press(b);
        } else {
            self.ports.panel.release(b);
        }
    }

    /// Turns knob `k` (0 = CTRL 1 … 2 = CTRL 3) to `position`, 0–1023.
    pub fn knob(&mut self, k: usize, position: u16) {
        self.adc.inputs[panel::KNOBS[k].1] = position.min(1023);
    }

    /// Sends `bytes` to MIDI IN (SCIF0's RxD), starting now or after the bytes already queued.
    pub fn midi_in(&mut self, bytes: &[u8]) {
        self.midi_in_at(self.now, bytes);
    }

    /// Sends `bytes` to MIDI IN, starting no earlier than machine time `at`.
    pub fn midi_in_at(&mut self, at: u64, bytes: &[u8]) {
        for &b in bytes {
            self.scif.receive(at, b);
        }
        self.changed();
    }

    /// A DREQ edge on DMA channel `i` (0–3).
    pub fn dreq(&mut self, i: usize) {
        self.dmac.dreq(i);
        self.run_dma(false);
        self.changed();
    }

    /// The interrupt the INTC sends to the CPU now, if any.
    #[inline]
    pub fn interrupt(&mut self) -> Option<Request> {
        if self.irq_dirty {
            self.select_interrupt();
        }
        self.irq
    }

    #[cold]
    fn select_interrupt(&mut self) {
        self.irq_dirty = false;
        let mut v = std::mem::take(&mut self.requesting);
        v.clear();
        self.cmt.requests(&mut v);
        self.mtu2.requests(&mut v);
        self.dmac.requests(&mut v);
        self.iic3.requests(&mut v);
        self.sdhi.requests(&mut v);
        self.adc.requests(&mut v);
        self.scif.requests(&mut v);
        self.irq = self.intc.select(v.iter().copied());
        self.requesting = v;
    }

    fn io_kind(&self, a: u32) -> Io {
        match Registers::sh7263().find(a) {
            Some(r) if latched(r) => Io::Latch,
            Some(r) if STAND_IN_MODULES.contains(&r.module) => Io::StandIn(Unknown::Register(r)),
            Some(r) => Io::Unknown(Unknown::Register(r)),
            None if sdhi::contains(a) => Io::Unknown(SDHI_OTHER),
            None => Io::Unknown(Unknown::UnnamedIo),
        }
    }

    fn latch_read(&self, a: u32, size: u8) -> u32 {
        (0..size as u32).fold(0, |v, i| {
            let byte = self.latches.get(&(a + i)).copied().unwrap_or_else(|| {
                // Not written yet: the register's reset value.
                Registers::sh7263()
                    .find(a + i)
                    .and_then(|r| Some((r.init? >> (8 * (r.addr + r.bytes - 1 - (a + i)))) as u8))
                    .unwrap_or(0)
            });
            v << 8 | byte as u32
        })
    }

    fn latch_write(&mut self, a: u32, size: u8, value: u32) {
        for i in 0..size as u32 {
            self.latches
                .insert(a + i, (value >> (8 * (size as u32 - 1 - i))) as u8);
        }
    }

    /// Logs a stand-in access and latches it; returns the value a read sees.
    fn stand_in(&mut self, a: u32, size: u8, write: Option<u32>, what: Unknown) -> u32 {
        self.log(a, size, write, what, true);
        match write {
            Some(v) => {
                self.latch_write(a, size, v);
                0
            }
            None => self.latch_read(a, size),
        }
    }

    /// Logs an unknown access; returns the value a read sees.
    fn unknown(&mut self, a: u32, size: u8, write: Option<u32>, what: Unknown) -> u32 {
        let pc = self.pc;
        self.log(a, size, write, what, false);
        if self.unknown == UnknownAccess::Stop && self.fault.is_none() {
            self.irq_dirty = true;
            self.attention = true;
            let value = write.unwrap_or(0);
            self.fault = Some(Fault {
                access: Access {
                    addr: a,
                    size,
                    value,
                    write: write.is_some(),
                },
                pc,
                what,
            });
        }
        match write {
            Some(v) => {
                self.latch_write(a, size, v);
                0
            }
            None => self.latch_read(a, size),
        }
    }

    fn log(&mut self, a: u32, size: u8, write: Option<u32>, what: Unknown, stand_in: bool) {
        let pc = self.pc;
        let e = self.log.entry(a).or_insert(LogEntry {
            what,
            reads: 0,
            writes: 0,
            first_pc: pc,
            last_pc: pc,
            last_write: None,
            sizes: 0,
            stand_in,
        });
        e.last_pc = pc;
        e.sizes |= size;
        match write {
            Some(v) => {
                e.writes += 1;
                e.last_write = Some(v);
            }
            None => e.reads += 1,
        }
    }
}

fn latched(r: &Register) -> bool {
    LATCHED_MODULES.contains(&r.module)
}

impl SystemBus {
    /// The instruction at `a`, decoded from memory as [`Bus::fetch_insn`]'s default does.
    fn decode_insn(&mut self, a: u32) -> Option<(Insn, u32)> {
        let first = self.fetch16(a)?;
        match Decoder::get().first(first) {
            Insn::Ext32 => {
                let second = self.fetch16(a.wrapping_add(2))?;
                Some((decode32(first, second), 4))
            }
            insn => Some((insn, 2)),
        }
    }

    /// The decoded instruction at `a` (even) in SDRAM or on-chip RAM, from the cache or decoded into it:
    /// what [`Bus::fetch_insn`] gives, with no side effect. `None` elsewhere (and in their
    /// last bytes), where a fetch may have one.
    #[inline(always)]
    pub(crate) fn code_entry(&mut self, a: u32) -> Option<Entry> {
        match self.code.get(a) {
            Some(e) => Some(*e),
            None => self.decode_entry(a),
        }
    }

    #[cold]
    #[inline(never)]
    fn decode_entry(&mut self, a: u32) -> Option<Entry> {
        let (mem, o) = match on_chip_offset(a) {
            Some(o) => (&self.on_chip, o),
            None => (&self.sdram, sdram_offset(a)?),
        };
        if o + 4 > mem.len() {
            return None;
        }
        let word = get(mem, o, 2) as u16;
        let (insn, len) = match Decoder::get().first(word) {
            Insn::Ext32 => (decode32(word, get(mem, o + 2, 2) as u16), 4),
            insn => (insn, 2),
        };
        let kind = if LOOP_FIRST_WORDS.contains(&word) {
            Kind::MayLoop
        } else if insn.plain() && len == 2 {
            Kind::Plain
        } else {
            Kind::Other
        };
        let e = Entry { insn, len, kind };
        self.code.put(a, e);
        Some(e)
    }
}

impl Bus for SystemBus {
    #[inline(always)]
    fn read8(&mut self, a: u32) -> u8 {
        self.load(a, 1, true) as u8
    }
    #[inline(always)]
    fn read16(&mut self, a: u32) -> u16 {
        self.load(a, 2, true) as u16
    }
    #[inline(always)]
    fn read32(&mut self, a: u32) -> u32 {
        self.load(a, 4, true)
    }
    #[inline]
    fn write8(&mut self, a: u32, v: u8) {
        self.store(a, 1, v as u32, true)
    }
    #[inline]
    fn write16(&mut self, a: u32, v: u16) {
        self.store(a, 2, v as u32, true)
    }
    #[inline(always)]
    fn write32(&mut self, a: u32, v: u32) {
        self.store(a, 4, v, true)
    }

    fn fetch_insn(&mut self, a: u32) -> Option<(Insn, u32)> {
        match self.code_entry(a) {
            Some(e) => Some((e.insn, e.len as u32)),
            None => self.decode_insn(a),
        }
    }

    #[inline]
    fn fetch_slot(&mut self, a: u32) -> Option<Insn> {
        if let Some(e) = self.code_entry(a) {
            // A 32-bit instruction's first word decodes as Ext32 on its own.
            return Some(if e.len == 4 { Insn::Ext32 } else { e.insn });
        }
        let word = self.fetch16(a)?;
        Some(Decoder::get().first(word))
    }

    #[inline(always)]
    fn cpu_changed(&mut self) {
        self.attention = true;
    }

    fn fetch16(&mut self, a: u32) -> Option<u16> {
        match decode(a) {
            Target::Sdram(o) => Some(get(&self.sdram, o, 2) as u16),
            Target::OnChip(o) => Some(get(&self.on_chip, o, 2) as u16),
            Target::Flash(o) => Some(self.flash.read16(o)),
            _ => {
                self.unknown(a, 2, None, Unknown::Fetch);
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sdram_is_mirrored_uncached() {
        let mut bus = SystemBus::new(UnknownAccess::Stop);
        bus.write(0x0C08_0000, 4, 0x1234_5678);
        assert_eq!(bus.read(0x2C08_0000, 2), 0x1234);
        assert_eq!(bus.read(0x0C08_0003, 1), 0x78);
        assert!(bus.fault.is_none() && bus.log.is_empty());
    }

    #[test]
    fn latched_registers_start_at_their_reset_value() {
        let mut bus = SystemBus::new(UnknownAccess::Stop);
        assert_eq!(bus.read(0xFFFE_0408, 1), 0x7E); // STBCR3
        bus.write(0xFFFE_0408, 1, 0x4E);
        assert_eq!(bus.read(0xFFFE_0408, 1), 0x4E);
        assert_eq!(bus.read(0xFFFC_0010, 4), 0x36DB_0600); // CS3BCR
        assert!(bus.fault.is_none());
    }

    #[test]
    fn first_unknown_access_faults_and_everything_is_logged() {
        let mut bus = SystemBus::new(UnknownAccess::Stop);
        bus.pc = 0x0C0E_0000;
        bus.read(0x3000_0034, 2); // WSP: a stand-in
        assert!(bus.fault.is_none());
        bus.pc = 0x0C0E_0002;
        bus.write(0xFFFE_7000, 1, 0x30); // SSU SSCRH_0
        bus.pc = 0x0C0E_0004;
        bus.write(0xFFFE_C002, 2, 0x0040); // CMT CMCSR0: modelled
        bus.read(0xFFFE_7000, 1);
        let f = bus.fault.unwrap();
        assert_eq!(
            (f.pc, f.access.addr, f.access.write),
            (0x0C0E_0002, 0xFFFE_7000, true)
        );
        assert!(matches!(f.what, Unknown::Register(r) if r.module == "SSU"));
        assert_eq!(bus.log.len(), 2);
        assert!(bus.log[&0x3000_0034].stand_in);
        assert_eq!(bus.log[&0xFFFE_7000].reads, 1);
    }

    #[test]
    fn latch_mode_reads_back_writes() {
        let mut bus = SystemBus::new(UnknownAccess::Latch);
        bus.write(0xFFFE_7000, 1, 0x30);
        assert_eq!(bus.read(0xFFFE_7000, 1), 0x30);
        assert!(bus.fault.is_none());
        assert_eq!(bus.log[&0xFFFE_7000].writes, 1);
    }

    #[test]
    fn timer_interrupt_through_the_intc() {
        let mut bus = SystemBus::new(UnknownAccess::Stop);
        bus.write(0xFFFE_C006, 2, 99); // CMCOR0
        bus.write(0xFFFE_C002, 2, 0x40); // CMIE, Pφ/8
        bus.write(0xFFFE_0C04, 2, 0x70); // IPR08: CMI0 at 7
        bus.write(0xFFFE_C000, 2, 1);
        assert_eq!(bus.next_event, 100 * 8 * crate::clock::P_DIVIDER);
        assert_eq!(bus.interrupt(), None);
        bus.now = bus.next_event;
        bus.update();
        assert_eq!(
            bus.interrupt(),
            Some(Request {
                vector: 142,
                level: 7
            })
        );
        bus.write(0xFFFE_C002, 2, 0x40);
        assert_eq!(bus.interrupt(), None);
        assert!(bus.log.is_empty());
    }

    #[test]
    fn auto_request_dma_copies_memory() {
        let mut bus = SystemBus::new(UnknownAccess::Stop);
        for i in 0..8 {
            bus.write(0x0C00_0000 + i, 1, i + 1);
        }
        bus.write(0xFFFE_1000, 4, 0x0C00_0000);
        bus.write(0xFFFE_1004, 4, 0xFFF8_0000);
        bus.write(0xFFFE_1008, 4, 4);
        bus.write(0xFFFE_1200, 2, 1);
        bus.write(0xFFFE_100C, 4, 0x5409); // auto, words, increment both, DE
        assert_eq!(bus.read(0xFFF8_0000, 4), 0x0102_0304);
        assert_eq!(bus.read(0xFFF8_0004, 4), 0x0506_0708);
        assert_eq!(bus.read(0xFFFE_100C, 4), 0x8_540B, "HE and TE set");
    }

    #[test]
    fn flash_commands_go_through_the_uncached_view() {
        let mut bus = SystemBus::new(UnknownAccess::Stop);
        bus.write(0x2000_00AA, 2, 0x98);
        assert_eq!(bus.read(0x2000_0020, 2), b'Q' as u32);
        bus.write(0x2000_0000, 2, 0xF0);
        assert_eq!(bus.read(0x0000_0000, 4), 0xFFFF_FFFF);
    }
}
