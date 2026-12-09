//! The emulated SP-404SX/A: bus and memory map, on-chip peripherals, NOR flash, SD card, panel,
//! DSP stand-in and the scheduler. It depends on no UI, no audio backend and no host file layout,
//! so the flash gate can run headless.
//!
//! So far (milestone steps E4–E5): the memory map with SDRAM, on-chip RAM and the NOR flash,
//! direct boot, latched configuration registers, the interrupt controller, the CMT and MTU2
//! timers, the DMAC and a minimal I²C interface on a deterministic clock, stand-ins for devices
//! later steps model, the access log, the instruction history, the trace and its hash, symbols
//! and the stop report.

pub mod bus;
pub mod clock;
pub mod cmt;
pub mod dmac;
pub mod flash;
pub mod iic3;
pub mod intc;
pub mod machine;
pub mod mtu2;
pub mod registers;
pub mod regs;
pub mod report;
pub mod symbols;

pub use bus::{Access, AccessLog, Fault, SystemBus, Unknown, UnknownAccess};
pub use machine::{BootError, IMAGE_BASE, Machine, Options, Record, Stop};
pub use symbols::Symbols;
