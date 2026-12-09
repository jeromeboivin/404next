//! Machine time.
//!
//! Time is counted in CPU clock (Iφ) cycles from power-on. Each executed instruction costs
//! [`CYCLES_PER_INSTRUCTION`]; while the CPU sleeps, time jumps to the next device event. The
//! peripheral clock Pφ is Iφ / [`P_DIVIDER`]. The real CPU's cycle counts depend on the cache and
//! the bus, which are not modelled: what the scheduler guarantees is a fixed, repeatable order of
//! instructions and device events, not cycle accuracy.

/// Iφ, Hz (`docs/hardware/soc.md`: probably 200 MHz).
pub const CPU_HZ: u64 = 200_000_000;
/// Iφ / Pφ (Pφ = 33.33 MHz).
pub const P_DIVIDER: u64 = 6;
/// Iφ cycles charged for each instruction.
pub const CYCLES_PER_INSTRUCTION: u64 = 1;
/// "No event scheduled".
pub const NEVER: u64 = u64::MAX;

/// Iφ cycles in `ms` milliseconds.
pub const fn ms(ms: u64) -> u64 {
    CPU_HZ / 1000 * ms
}
