//! Renesas SH-2A CPU core with FPU, big-endian. It knows nothing about the SP-404 machine: the
//! machine supplies memory and I/O through [`Bus`] and delivers interrupts with
//! [`Cpu::interrupt`].
//!
//! - [`decode`]: instruction decoding, a table of all decoded first words, and disassembly.
//! - [`cpu`]: registers, register banks, execution, exceptions and interrupt acceptance.
//! - [`fpu`]: SH2A-FPU arithmetic with the manual's flag, rounding and trap rules.

pub mod cpu;
pub mod decode;
pub mod fpu;

pub use cpu::{BANKS, Bank, Banking, Bus, Cpu, Step};
pub use decode::{Decoder, Insn, decode, decode32};
