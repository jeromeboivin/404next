//! The readable report printed when a run stops.

use std::fmt::Write;

use crate::bus::{AccessLog, Unknown};
use crate::machine::{Machine, Stop};
use crate::symbols::Symbols;

/// Where the run stopped, the CPU registers, the last instructions with their data accesses, and
/// the unknown-access log.
pub fn report(m: &Machine, stop: &Stop, symbols: &Symbols) -> String {
    let mut out = String::new();
    let at = match stop {
        Stop::Unknown(f) => Some(f.pc),
        Stop::Exception { pc, .. } | Stop::Sleep { pc } => Some(*pc),
        Stop::Breakpoint(_) | Stop::Limit => None,
    };
    let _ = writeln!(out, "stopped: {stop}");
    if let Some(pc) = at {
        let _ = writeln!(out, "  by {}", line(m, symbols, pc));
    }
    let _ = writeln!(
        out,
        "  after {} instructions; trace hash {:016x}",
        m.cpu.instructions,
        m.trace_hash()
    );
    let _ = writeln!(out, "  next {}", line(m, symbols, m.cpu.pc));

    let _ = writeln!(out, "\nregisters:");
    out.push_str(&registers(m, symbols));

    let _ = writeln!(out, "\nlast instructions:");
    for r in m.history() {
        let mut l = format!("  {:>10} {}", r.n, line(m, symbols, r.pc));
        for a in m.accesses_of(r.n) {
            let _ = write!(l, "  {a}");
        }
        let _ = writeln!(out, "{l}");
    }

    let _ = writeln!(out, "\nunknown accesses ({} addresses):", m.bus.log.len());
    out.push_str(&access_log(&m.bus.log, symbols));
    out
}

/// `0C0E6200 <name+0x40>  mov.w r1,@r2`
pub fn line(m: &Machine, symbols: &Symbols, pc: u32) -> String {
    let (text, _) = m.disassemble(pc);
    let sym = symbols.describe(pc);
    if sym.is_empty() {
        format!("{pc:08X}  {text}")
    } else {
        format!("{pc:08X} {sym}  {text}")
    }
}

pub fn registers(m: &Machine, symbols: &Symbols) -> String {
    let c = &m.cpu;
    let mut out = String::new();
    for row in 0..4 {
        let regs: Vec<String> = (0..4)
            .map(|i| row * 4 + i)
            .map(|i| format!("r{i:<2} {:08X}", c.r[i]))
            .collect();
        let _ = writeln!(out, "  {}", regs.join("  "));
    }
    let _ = writeln!(
        out,
        "  pc  {:08X}  sr  {:08X}  gbr {:08X}  vbr {:08X}",
        c.pc, c.sr, c.gbr, c.vbr
    );
    let _ = writeln!(
        out,
        "  pr  {:08X}  mach {:08X} macl {:08X}  tbr {:08X}  bank {}",
        c.pr, c.mach, c.macl, c.tbr, c.bn
    );
    let sym = symbols.describe(c.pr);
    if !sym.is_empty() {
        let _ = writeln!(out, "  pr is {sym}");
    }
    out
}

pub fn access_log(log: &AccessLog, symbols: &Symbols) -> String {
    let mut out = String::new();
    for (addr, e) in log {
        let what = match e.what {
            Unknown::Register(r) => format!("{:<10} {:<8}", r.module, r.name),
            other => format!("{other}"),
        };
        let written = e
            .last_write
            .map_or(String::new(), |v| format!(" last write {v:#x}"));
        let _ = writeln!(
            out,
            "  {addr:08X}  {what}  r{} w{}{written}  first by {:08X} {}",
            e.reads,
            e.writes,
            e.first_pc,
            symbols.describe(e.first_pc)
        );
    }
    out
}
