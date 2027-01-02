//! The emulated SP-404SX/A: bus and memory map, on-chip peripherals, NOR flash, SD card, panel,
//! DSP stand-in and the scheduler. It depends on no UI, no audio backend and no host file layout,
//! so the flash gate can run headless.
//!
//! So far (milestone steps E4–E10): the memory map with SDRAM, on-chip RAM and the NOR flash,
//! direct boot and power cycles, latched configuration registers, the interrupt controller, the
//! CMT and MTU2 timers, the DMAC, a minimal I²C interface with the illumination's PWM
//! generator on it, the SD host with an SD card and its
//! FAT contents, the I/O ports with the panel (keys, LEDs, display) and the A/D converter with
//! the knobs, MIDI IN on SCIF0 with MIDI files, the WSP's audio path with WAV files, all on a
//! deterministic clock; operating the panel (`operate`); stand-ins for devices later steps model,
//! the access log, the instruction history, the trace and its hash, symbols, the stop report,
//! scripted panel sessions (`script`) and the flash gate.

pub mod adc;
pub mod bus;
pub mod card;
pub mod clock;
pub mod cmt;
mod code;
pub mod dmac;
pub mod flash;
pub mod gate;
pub mod iic3;
pub mod illum;
pub mod intc;
pub mod machine;
pub mod midi;
pub mod mtu2;
pub mod operate;
pub mod panel;
pub mod ports;
mod record;
pub mod registers;
pub mod regs;
pub mod report;
pub mod scif;
pub mod script;
pub mod sd;
pub mod sdhi;
pub mod symbols;
pub mod timeline;
pub mod wav;
pub mod wsp;
pub mod wsp_core;
pub mod wsp_effects;

pub use bus::{Access, AccessLog, Fault, SystemBus, Unknown, UnknownAccess};
pub use machine::{BootError, IMAGE_BASE, Machine, Options, Record, Stop};
pub use symbols::Symbols;
