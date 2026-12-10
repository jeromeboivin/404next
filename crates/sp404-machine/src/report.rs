//! The readable report printed when a run stops.

use std::fmt::Write;

use crate::bus::{AccessLog, Unknown};
use crate::machine::{Machine, Record, Stop, interrupt_name};
use crate::symbols::Symbols;

/// Where the run stopped, the CPU registers, the last instructions with their data accesses, and
/// the unknown-access log.
pub fn report(m: &Machine, stop: &Stop, symbols: &Symbols) -> String {
    let mut out = String::new();
    let at = match stop {
        Stop::Unknown(f) => Some(f.pc),
        Stop::Exception { pc, .. } | Stop::Sleep { pc } => Some(*pc),
        Stop::Breakpoint(_) | Stop::Watchpoint { .. } | Stop::Limit => None,
    };
    let _ = writeln!(out, "stopped: {stop}");
    if let Some(pc) = at {
        let _ = writeln!(out, "  by {}", line(m, symbols, pc));
    }
    let _ = writeln!(
        out,
        "  after {} instructions, {:.3} ms of machine time; trace hash {:016x}",
        m.cpu.instructions,
        m.bus.now as f64 * 1000.0 / crate::clock::CPU_HZ as f64,
        m.trace_hash()
    );
    let _ = writeln!(out, "  next {}", line(m, symbols, m.cpu.pc));

    if !m.interrupts.is_empty() {
        let counts: Vec<String> = m
            .interrupts
            .iter()
            .map(|(&v, n)| format!("{} ×{n}", interrupt_name(v)))
            .collect();
        let _ = writeln!(out, "  interrupts accepted: {}", counts.join(", "));
    }

    let _ = writeln!(out, "\nregisters:");
    out.push_str(&registers(m, symbols));

    let _ = writeln!(out, "\nlast instructions:");
    for r in m.history() {
        let _ = writeln!(out, "  {}", history_line(m, symbols, r));
    }

    let i2c = &m.bus.iic3.log;
    if !i2c.is_empty() {
        let _ = writeln!(
            out,
            "\nI²C transfers (last {} of the log):",
            i2c.len().min(16)
        );
        for t in &i2c[i2c.len().saturating_sub(16)..] {
            let bytes: Vec<String> = t.bytes.iter().map(|b| format!("{b:02X}")).collect();
            let _ = writeln!(out, "  channel {}: {}", t.channel, bytes.join(" "));
        }
    }

    let sd = &m.bus.sdhi;
    if sd.card.is_some() || sd.commands > 0 {
        let card = match &sd.card {
            Some(c) => format!(
                "{} MB {}",
                c.contents.bytes() >> 20,
                if c.high_capacity() { "SDHC" } else { "SD" }
            ),
            None => "none".into(),
        };
        let _ = writeln!(
            out,
            "\nSD card: {card}; {} commands, {} blocks read, {} written; last {}:",
            sd.commands,
            sd.blocks_read,
            sd.blocks_written,
            sd.log.len().min(24)
        );
        for c in &sd.log[sd.log.len().saturating_sub(24)..] {
            let _ = writeln!(
                out,
                "  {}{:<2} {:#010x}{}",
                if c.app { "ACMD" } else { "CMD" },
                c.index,
                c.arg,
                if c.answered { "" } else { "  no answer" }
            );
        }
    }

    let s = &m.bus.scif;
    if s.received + s.dropped + s.overruns > 0 || s.pending() > 0 {
        let _ = writeln!(
            out,
            "\nMIDI IN: {} bytes received, {} lost with the receiver off, {} overruns, {} still to come",
            s.received,
            s.dropped,
            s.overruns,
            s.pending()
        );
    }

    let w = &m.bus.wsp.stats;
    if w.frames > 0 {
        let _ = writeln!(
            out,
            "\nWSP: {} frames at {} Hz ({:.2} s), {} blocks mixed, {} read, {} dropouts, {} line input frames",
            w.frames,
            m.bus.wsp.rate,
            w.frames as f64 / m.bus.wsp.rate.max(1) as f64,
            w.blocks_in,
            w.blocks_out,
            w.underruns,
            w.line_in
        );
    }

    let _ = writeln!(
        out,
        "\nstand-in and unknown accesses ({} addresses):",
        m.bus.log.len()
    );
    out.push_str(&access_log(&m.bus.log, symbols));
    out
}

/// One step of the history with its data accesses.
pub fn history_line(m: &Machine, symbols: &Symbols, r: &Record) -> String {
    let mut l = match r.interrupt {
        None => format!("{:>10} {}", r.n, line(m, symbols, r.pc)),
        Some(v) => format!("{:>10} {:08X}  interrupt {}", r.n, r.pc, interrupt_name(v)),
    };
    for a in m.accesses_of(r) {
        let _ = write!(l, "  {a}");
    }
    l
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
        let kind = if e.stand_in { "stand-in " } else { "" };
        let _ = writeln!(
            out,
            "  {addr:08X}  {kind}{what}  r{} w{}{written}  first by {:08X} {}",
            e.reads,
            e.writes,
            e.first_pc,
            symbols.describe(e.first_pc)
        );
    }
    out
}
