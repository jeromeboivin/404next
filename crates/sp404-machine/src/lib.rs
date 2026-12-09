//! The emulated SP-404SX/A: bus and memory map, on-chip peripherals, NOR flash, SD card, panel,
//! DSP stand-in and the scheduler. It depends on no UI, no audio backend and no host file layout,
//! so the flash gate can run headless.
//!
//! So far (milestone step E4): the memory map with SDRAM, on-chip RAM and the NOR flash, direct
//! boot, latched configuration registers, the unknown-access log, the instruction history, the
//! trace and its hash, symbols and the stop report. Peripherals with behaviour come from E5 on.

pub mod bus;
pub mod flash;
pub mod machine;
pub mod registers;
pub mod report;
pub mod symbols;

pub use bus::{Access, AccessLog, Fault, SystemBus, Unknown, UnknownAccess};
pub use machine::{BootError, IMAGE_BASE, Machine, Options, Record, Stop};
pub use symbols::Symbols;
