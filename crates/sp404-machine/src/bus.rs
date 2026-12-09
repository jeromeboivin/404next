//! The system bus: the SH7263 address map as the SP-404SX/A wires it (`docs/hardware/memory-map.md`).
//!
//! Each address is SDRAM, on-chip RAM, the NOR flash, the cache address arrays, a modelled
//! peripheral register, or **unknown**: an unmapped area, a device the emulator does not model yet
//! (the WSP DSP) or a peripheral register whose module is not modelled. Every unknown access goes
//! into the [`AccessLog`]. Under [`UnknownAccess::Stop`] the first one also becomes the bus
//! [`Fault`] that stops the machine.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use sh2a::Bus;

use crate::flash::{self, Flash};
use crate::registers::{Register, Registers};

pub const SDRAM_BASE: u32 = 0x0C00_0000;
pub const SDRAM_SIZE: usize = 16 << 20;
pub const ON_CHIP_BASE: u32 = 0xFFF8_0000;
pub const ON_CHIP_SIZE: usize = 64 << 10;
/// Start of the on-chip peripheral registers.
pub const IO_BASE: u32 = 0xFFFC_0000;

/// Peripheral modules with no behaviour beyond holding what is written: their registers are
/// latches. Any other module is unknown until a later step models it.
const LATCHED_MODULES: &[&str] = &["BSC", "CPG", "Power-down", "PFC", "Cache"];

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
    /// A device the emulator does not model yet.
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
            Unknown::Device(d) => write!(f, "{d} (not modelled)"),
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
    Unknown(Unknown),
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
                4 => Target::Unknown(Unknown::Device("WSP DSP on CS4")),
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

fn get(mem: &[u8], at: usize, size: u8) -> u32 {
    mem[at..at + size as usize]
        .iter()
        .fold(0, |v, b| v << 8 | *b as u32)
}

fn put(mem: &mut [u8], at: usize, size: u8, v: u32) {
    for (i, b) in mem[at..at + size as usize].iter_mut().enumerate() {
        *b = (v >> (8 * (size as usize - 1 - i))) as u8;
    }
}

fn mask(size: u8) -> u32 {
    if size == 4 {
        u32::MAX
    } else {
        (1 << (8 * size)) - 1
    }
}

#[derive(Clone)]
pub struct SystemBus {
    pub sdram: Vec<u8>,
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
    /// Data accesses of the current instruction (instruction fetches excluded).
    pub accesses: Vec<Access>,
}

impl SystemBus {
    pub fn new(unknown: UnknownAccess) -> SystemBus {
        let mut bus = SystemBus {
            sdram: vec![0; SDRAM_SIZE],
            on_chip: vec![0; ON_CHIP_SIZE],
            flash: Flash::erased(),
            latches: HashMap::new(),
            unknown,
            log: AccessLog::new(),
            fault: None,
            pc: 0,
            accesses: Vec::with_capacity(32),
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

    pub fn read(&mut self, a: u32, size: u8) -> u32 {
        let value = match decode(a) {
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
            Target::Io => match self.io_kind(a) {
                None => self.latch_read(a, size),
                Some(what) => self.unknown(a, size, None, what),
            },
            Target::Unknown(what) => self.unknown(a, size, None, what),
        };
        self.accesses.push(Access {
            addr: a,
            size,
            value,
            write: false,
        });
        value
    }

    pub fn write(&mut self, a: u32, size: u8, value: u32) {
        let value = value & mask(size);
        self.accesses.push(Access {
            addr: a,
            size,
            value,
            write: true,
        });
        match decode(a) {
            Target::Sdram(o) => put(&mut self.sdram, o, size, value),
            Target::OnChip(o) => put(&mut self.on_chip, o, size, value),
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
            Target::Io => match self.io_kind(a) {
                None => self.latch_write(a, size, value),
                Some(what) => {
                    self.unknown(a, size, Some(value), what);
                }
            },
            Target::Unknown(what) => {
                self.unknown(a, size, Some(value), what);
            }
        }
    }

    /// `None` for a latched register, else what the unknown peripheral address is.
    fn io_kind(&self, a: u32) -> Option<Unknown> {
        match Registers::sh7263().find(a) {
            Some(r) if latched(r) => None,
            Some(r) => Some(Unknown::Register(r)),
            None => Some(Unknown::UnnamedIo),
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

    /// Logs an unknown access; returns the value a read sees.
    fn unknown(&mut self, a: u32, size: u8, write: Option<u32>, what: Unknown) -> u32 {
        let pc = self.pc;
        let e = self.log.entry(a).or_insert(LogEntry {
            what,
            reads: 0,
            writes: 0,
            first_pc: pc,
            last_pc: pc,
            last_write: None,
            sizes: 0,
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
        if self.unknown == UnknownAccess::Stop && self.fault.is_none() {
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
}

fn latched(r: &Register) -> bool {
    LATCHED_MODULES.contains(&r.module)
}

impl Bus for SystemBus {
    fn read8(&mut self, a: u32) -> u8 {
        self.read(a, 1) as u8
    }
    fn read16(&mut self, a: u32) -> u16 {
        self.read(a, 2) as u16
    }
    fn read32(&mut self, a: u32) -> u32 {
        self.read(a, 4)
    }
    fn write8(&mut self, a: u32, v: u8) {
        self.write(a, 1, v as u32)
    }
    fn write16(&mut self, a: u32, v: u16) {
        self.write(a, 2, v as u32)
    }
    fn write32(&mut self, a: u32, v: u32) {
        self.write(a, 4, v)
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
        bus.write(0xFFFE_C002, 2, 0x0040); // CMT CMCSR0
        bus.pc = 0x0C0E_0004;
        bus.read(0x3000_000A, 2); // WSP
        let f = bus.fault.unwrap();
        assert_eq!(
            (f.pc, f.access.addr, f.access.write),
            (0x0C0E_0000, 0xFFFE_C002, true)
        );
        assert!(matches!(f.what, Unknown::Register(r) if r.name == "CMCSR0"));
        assert_eq!(bus.log.len(), 2);
        assert_eq!(
            bus.log[&0x3000_000A].what,
            Unknown::Device("WSP DSP on CS4")
        );
    }

    #[test]
    fn latch_mode_reads_back_writes() {
        let mut bus = SystemBus::new(UnknownAccess::Latch);
        bus.write(0xFFFE_C006, 2, 4165);
        assert_eq!(bus.read(0xFFFE_C006, 2), 4165);
        assert_eq!(bus.read(0xFFFE_0C14, 2), 0); // IPR16, reset value 0
        assert!(bus.fault.is_none());
        assert_eq!(bus.log[&0xFFFE_C006].writes, 1);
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
