//! Direct boot, stops, the report and determinism. Synthetic update files run everywhere; the
//! checks on Roland's 1.07 file are skipped when `official/` does not hold it.

use std::path::Path;

use four0four_next_image::{Tag, pack};
use four0four_next_machine::{Machine, Options, Stop, Symbols, Unknown, UnknownAccess, report};
use sh2a::cpu::vector;

const TAG: &[u8; 48] = b"Roland MI059APLIVER.0.00-BLD.00000 0000 00 00 00";

/// An update file whose image has the reset vectors, `code` at 0x0C080800 and `literals` at
/// 0x0C080900 (for `mov.l @(disp,pc)`).
fn update_file(code: &[u16], literals: &[u32]) -> Vec<u8> {
    image_file(code, literals, &[])
}

/// As [`update_file`], with `words` (image offset, value) stored too: vector table entries.
fn image_file(code: &[u16], literals: &[u32], words: &[(usize, u32)]) -> Vec<u8> {
    let mut image = vec![0u8; 0x1000];
    image[0..4].copy_from_slice(&0x0C08_0800u32.to_be_bytes());
    image[4..8].copy_from_slice(&0x0D00_0000u32.to_be_bytes());
    for &(at, w) in words {
        image[at..at + 4].copy_from_slice(&w.to_be_bytes());
    }
    for (i, w) in code.iter().enumerate() {
        image[0x800 + 2 * i..][..2].copy_from_slice(&w.to_be_bytes());
    }
    for (i, l) in literals.iter().enumerate() {
        image[0x900 + 4 * i..][..4].copy_from_slice(&l.to_be_bytes());
    }
    pack(&image, &Tag::parse(TAG).unwrap())
}

/// `mov.l` of literal `i` into `rn`, for an instruction at index `at` of the code.
fn mov_l(at: usize, i: usize, n: u16) -> u16 {
    let pc = 0x0C08_0800 + 2 * at as u32;
    let disp = (0x0C08_0900 + 4 * i as u32 - ((pc + 4) & !3)) / 4;
    0xD000 | n << 8 | disp as u16
}

/// `bra` from instruction `from` to instruction `to`.
fn bra(from: usize, to: usize) -> u16 {
    0xA000 | ((to as i32 - from as i32 - 2) as u16 & 0x0FFF)
}

const SLEEP: u16 = 0x001B;
/// SSU SSCRH_0: a register of a module no step models yet.
const SSCRH_0: u32 = 0xFFFE_7000;

#[test]
fn stops_at_the_first_unknown_peripheral_with_a_report() {
    // r1 = SSCRH_0; r0 = 1; mov.b r0,@r1
    let file = update_file(&[mov_l(0, 0, 1), 0xE001, 0x2100, SLEEP], &[SSCRH_0]);
    let mut m = Machine::direct_boot(&file, &Options::default()).unwrap();
    let stop = m.run(100, &[]);
    let Stop::Unknown(fault) = &stop else {
        panic!("{stop:?}")
    };
    assert_eq!(
        (fault.pc, fault.access.addr, fault.access.value),
        (0x0C08_0804, SSCRH_0, 1)
    );
    assert!(matches!(fault.what, Unknown::Register(r) if r.name == "SSCRH_0"));

    let text = report::report(&m, &stop, &Symbols::parse("0C080800 entry").unwrap());
    assert!(
        text.contains(
            "stopped: unknown access: 8-bit write of 0x1 at 0xfffe7000, SSU register SSCRH_0"
        ),
        "{text}"
    );
    assert!(
        text.contains("0C080804 <entry+0x4>  mov.b r0,@r1"),
        "{text}"
    );
    assert!(text.contains("FFFE7000  SSU        SSCRH_0"), "{text}");
}

#[test]
fn latch_mode_logs_and_carries_on() {
    let file = update_file(&[mov_l(0, 0, 1), 0xE001, 0x2100, 0x6210, SLEEP], &[SSCRH_0]);
    let options = Options {
        unknown: UnknownAccess::Latch,
    };
    let mut m = Machine::direct_boot(&file, &options).unwrap();
    assert_eq!(m.run(100, &[]), Stop::Sleep { pc: 0x0C08_0808 });
    assert_eq!(m.cpu.r[2], 1); // read back the latched write
    let e = &m.bus.log[&SSCRH_0];
    assert_eq!((e.reads, e.writes, e.stand_in), (1, 1, false));
}

/// A program that starts CMT channel 0 (100 counts of Pφ/8), unmasks it at level 7 and sleeps;
/// its handler counts in r10 and clears CMF.
fn timer_file() -> Vec<u8> {
    let lit = |c: &Vec<u16>, i, n| mov_l(c.len(), i, n);
    let mut c = vec![];
    c.push(lit(&c, 4, 0)); // r0 = 0x0C080000
    c.push(0x402E); // ldc r0,vbr
    for (reg, value) in [(0, 99u16), (1, 0x40), (2, 0x70), (3, 1)] {
        c.push(lit(&c, reg, 1)); // r1 = CMCOR0, CMCSR0, IPR08, CMSTR
        c.push(0xE000 | value); // mov #value,r0
        c.push(0x2101); // mov.w r0,@r1
    }
    c.push(0xE000); // mov #0,r0
    c.push(0x400E); // ldc r0,sr: IMASK 0
    let sleep = c.len();
    c.push(SLEEP);
    c.push(bra(c.len(), sleep));
    c.push(0x0009);
    // The handler, at instruction 32.
    c.resize(32, 0x0009);
    c.push(lit(&c, 1, 1)); // r1 = CMCSR0
    c.push(0x6011); // mov.w @r1,r0: read CMF = 1
    c.push(0xE040); // mov #0x40,r0
    c.push(0x2101); // mov.w r0,@r1: clear CMF, keep CMIE
    c.push(0x7A01); // add #1,r10
    c.push(0x002B); // rte
    c.push(0x0009);
    image_file(
        &c,
        &[
            0xFFFE_C006,
            0xFFFE_C002,
            0xFFFE_0C04,
            0xFFFE_C000,
            0x0C08_0000,
        ],
        &[(142 * 4, 0x0C08_0800 + 2 * 32)],
    )
}

#[test]
fn a_timer_interrupt_wakes_the_sleeping_cpu() {
    let file = timer_file();
    let mut m = Machine::direct_boot(&file, &Options::default()).unwrap();
    let rte = 0x0C08_0800 + 2 * 37;
    let started = 16;
    for i in 1..=5u64 {
        assert_eq!(m.run(1000, &[rte]), Stop::Breakpoint(rte));
        assert_eq!(m.cpu.r[10], i as u32);
        // Each tick is 100 × 8 Pφ cycles after the last; the handler is a few instructions in.
        let tick = 100 * 8 * four0four_next_machine::clock::P_DIVIDER;
        assert!((started + i * tick..started + i * tick + 10).contains(&m.bus.now));
    }
    assert_eq!(m.interrupts.get(&142), Some(&5));
    assert!(m.bus.log.is_empty(), "{:?}", m.bus.log);
    // SR comes back from the stack: unmasked again, and the CPU sleeps until the next tick.
    m.step();
    assert_eq!(m.cpu.sr & 0xF0, 0);
}

#[test]
fn illegal_instructions_stop() {
    let file = update_file(&[0x0009, 0xFFFF], &[]);
    let mut m = Machine::direct_boot(&file, &Options::default()).unwrap();
    assert_eq!(
        m.run(100, &[]),
        Stop::Exception {
            vector: vector::ILLEGAL,
            pc: 0x0C08_0802
        }
    );
}

#[test]
fn direct_boot_sets_up_flash_and_the_bootloader_state() {
    // CFI query: 0x98 at word 0x55; r2 = word 0x10 ('Q'); 0xF0 back to array mode.
    let code = [
        mov_l(0, 0, 1), // r1 = 0x200000AA
        0xE098,         // mov #0x98,r0
        0x2101,         // mov.w r0,@r1
        mov_l(3, 1, 3), // r3 = 0x20000020
        0x6231,         // mov.w @r3,r2
        0xE0F0,         // mov #0xF0,r0
        0x2301,         // mov.w r0,@r3
        SLEEP,
    ];
    let file = update_file(&code, &[0x2000_00AA, 0x2000_0020]);
    let mut m = Machine::direct_boot(&file, &Options::default()).unwrap();
    assert_eq!(m.run(100, &[]), Stop::Sleep { pc: 0x0C08_080E });
    assert_eq!(m.cpu.r[2], b'Q' as u32);
    // The update file sits at 0x20080000; the bootloader area is erased.
    assert_eq!(
        m.bus.peek(0x2008_0000, 4),
        Some(u32::from_be_bytes(file[0..4].try_into().unwrap()))
    );
    assert_eq!(m.bus.peek(0x2000_0020, 2), Some(0xFFFF));
    // MTU2 and SDHI0 clocked, as the bootloader leaves them.
    assert_eq!(m.bus.read(0xFFFE_0408, 1), 0x4E);
    assert_eq!(m.cpu.r[15], 0x0D00_0000);
}

/// A loop that stores to SDRAM and reads it back, then sleeps.
fn busy_file() -> Vec<u8> {
    // r1 = 0x0C100000; r2 = 1000; loop: mov.l r2,@r1; mov.l @r1,r3; add #4,r1; dt r2; bf loop
    update_file(
        &[
            mov_l(0, 0, 1),
            mov_l(1, 1, 2),
            0x2122,
            0x6312,
            0x7104,
            0x4210,
            0x8BFA,
            SLEEP,
        ],
        &[0x0C10_0000, 1000],
    )
}

#[test]
fn runs_are_deterministic_and_independent_of_how_they_are_split() {
    let file = busy_file();
    let run = |chunk: u64| {
        let mut m = Machine::direct_boot(&file, &Options::default()).unwrap();
        let stop = loop {
            match m.run(chunk, &[]) {
                Stop::Limit => continue,
                stop => break stop,
            }
        };
        (stop, m.cpu.instructions, m.trace_hash())
    };
    let whole = run(u64::MAX);
    assert!(matches!(whole.0, Stop::Sleep { .. }));
    assert_eq!(whole.1, 2 + 5 * 1000 + 1);
    assert_eq!(run(1), whole);
    assert_eq!(run(7), whole);
    // A different program gives a different hash.
    let other = update_file(&[0x0009, SLEEP], &[]);
    let mut m = Machine::direct_boot(&other, &Options::default()).unwrap();
    m.run(10, &[]);
    assert_ne!(m.trace_hash(), whole.2);
}

#[test]
fn countdown_loops_run_at_once_with_the_same_result() {
    // r3 = 100000; loop: mov r3,r4; add #-1,r3; cmp/pl r4; bt loop; then sleep.
    let n = 100_000u32;
    let file = update_file(
        &[mov_l(0, 0, 3), 0x6433, 0x73FF, 0x4415, 0x89FB, SLEEP],
        &[n],
    );
    let run = |chunk: u64, fast: bool| {
        let mut m = Machine::direct_boot(&file, &Options::default()).unwrap();
        m.fast_forward = fast;
        let stop = loop {
            match m.run(chunk, &[]) {
                Stop::Limit => continue,
                stop => break stop,
            }
        };
        (
            stop,
            m.cpu.instructions,
            m.bus.now,
            m.cpu.r[3],
            m.cpu.r[4],
            m.cpu.sr,
            m.trace_hash(),
        )
    };
    let whole = run(u64::MAX, true);
    assert_eq!(whole.0, Stop::Sleep { pc: 0x0C08_080A });
    // n + 1 passes of 4 instructions, as the interpreter counts them.
    assert_eq!(whole.1, 1 + 4 * (n as u64 + 1) + 1);
    assert_eq!(whole.2, whole.1);
    assert_eq!((whole.3, whole.4), (u32::MAX, 0));
    assert_eq!(run(1, true), whole);
    assert_eq!(run(3, true), whole);
    // Executed pass by pass: the same machine, only the hash differs.
    let slow = run(u64::MAX, false);
    assert_eq!(
        (&slow.0, slow.1, slow.2, slow.3, slow.4, slow.5),
        (&whole.0, whole.1, whole.2, whole.3, whole.4, whole.5)
    );
    assert_ne!(slow.6, whole.6);
}

#[test]
fn rewritten_code_runs_as_rewritten() {
    // The bus keeps decoded instructions; a write must replace what runs next. The program
    // runs `mov #1,r0` at 0x0C080806, rewrites it to `mov #7,r0` through the uncached view and
    // runs it again.
    let code = [
        mov_l(0, 0, 1), // r1 = 0x2C080806
        mov_l(1, 1, 2), // r2 = mov #7,r0
        0xE300,         // r3 = 0
        0xE001,         // 0x0C080806: mov #1,r0
        0x6603,         // r6 = r0
        0x7301,         // r3 += 1
        0x2121,         // mov.w r2,@r1
        0x6033,         // r0 = r3
        0x8801,         // cmp/eq #1,r0
        0x89F8,         // bt 0x0C080806
        SLEEP,
    ];
    let file = update_file(&code, &[0x2C08_0806, 0xE007]);
    let mut m = Machine::direct_boot(&file, &Options::default()).unwrap();
    assert_eq!(m.run(1000, &[]), Stop::Sleep { pc: 0x0C08_0814 });
    assert_eq!((m.cpu.r[3], m.cpu.r[6]), (2, 7));

    // And the same from the on-chip RAM, which rewrites itself there.
    let mut m = Machine::direct_boot(&file, &Options::default()).unwrap();
    for (i, &w) in code.iter().enumerate() {
        m.bus.write(0xFFF8_0000 + 2 * i as u32, 2, w.into());
    }
    m.bus.write(0xFFF8_0100, 4, 0xFFF8_0006);
    m.bus.write(0xFFF8_0104, 4, 0xE007);
    m.cpu.pc = 0xFFF8_0000;
    assert_eq!(m.run(1000, &[]), Stop::Sleep { pc: 0xFFF8_0014 });
    assert_eq!((m.cpu.r[3], m.cpu.r[6]), (2, 7));
}

#[test]
fn breakpoints_and_the_trace() {
    let file = busy_file();
    let mut m = Machine::direct_boot(&file, &Options::default()).unwrap();
    let out = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    struct Shared(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Shared {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    m.set_trace(Some(Box::new(Shared(out.clone()))));
    assert_eq!(m.run(100, &[0x0C08_0808]), Stop::Breakpoint(0x0C08_0808));
    m.set_trace(None);
    let text = String::from_utf8(out.lock().unwrap().clone()).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 4, "{text}");
    assert!(
        lines[2].contains("0C080804 2122") && lines[2].contains("mov.l r2,@r1"),
        "{text}"
    );
    assert!(lines[2].ends_with("W32 0C100000=000003E8"), "{text}");
    assert!(lines[0].contains("mov.l 0xc080900,r1") && lines[0].contains("R32 0C080900=0C100000"));
}

fn stock() -> Option<Vec<u8>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../official/sp404sx_sys_v107/sp404sx_up.bin");
    let file = std::fs::read(&path);
    if file.is_err() {
        eprintln!("skipped: {} not found (see README)", path.display());
    }
    file.ok()
}

/// 1.07 addresses for the boot checks (`symbols/1.07.sym`).
mod v107 {
    /// In `card_wait`, after each 100 ms task delay.
    pub const CARD_WAIT_PASS: u32 = 0x0C0F_1294;
    /// In `card_wait`, after the 3 s wait ran out and event flag 0x8000 released the other tasks.
    pub const TASKS_RELEASED: u32 = 0x0C0F_12BA;
    /// The 1 ms task, each time a tick has woken it.
    pub const TICK_TASK: u32 = 0x0C0E_75EA;
}

/// 1.07's busy-wait loops run at once leave the machine as executing every pass would: the same
/// CPU, time and memory each time the 1 ms task wakes.
#[test]
fn stock_busy_loops_run_at_once_change_nothing() {
    let Some(file) = stock() else { return };
    let run = |fast: bool| {
        let mut m = Machine::direct_boot(&file, &Options::default()).unwrap();
        m.fast_forward = fast;
        let mut states = Vec::new();
        for _ in 0..40 {
            loop {
                match m.run(u64::MAX, &[v107::TICK_TASK]) {
                    Stop::Breakpoint(_) => break,
                    Stop::Limit => continue,
                    stop => panic!("{stop}"),
                }
            }
            let c = &m.cpu;
            states.push((
                c.r,
                c.sr,
                c.pc,
                c.pr,
                c.gbr,
                c.mach,
                c.macl,
                c.instructions,
                m.bus.now,
            ));
        }
        (states, m.bus.sdram, m.bus.on_chip)
    };
    let fast = run(true);
    let slow = run(false);
    assert_eq!(fast.0, slow.0);
    assert!(fast.1 == slow.1 && fast.2 == slow.2, "memory differs");
}

#[test]
fn stock_boot_is_deterministic() {
    let Some(file) = stock() else { return };
    let run = || {
        let mut m = Machine::direct_boot(&file, &Options::default()).unwrap();
        let stop = m.run(40_000_000, &[]);
        (stop, m.cpu.instructions, m.bus.now, m.trace_hash())
    };
    let first = run();
    assert_eq!(first.0, Stop::Limit);
    assert_eq!(run(), first);
}

/// `run` leaves out the checks that can't matter from one instruction to the next. Stepping one at
/// a time makes them all, and so does running with a watchpoint: 1.07's start-up, with its
/// interrupts, device accesses and task switches, goes the same way in all three, and in a machine
/// that doesn't record.
#[test]
fn runs_go_as_single_steps_do() {
    let Some(file) = stock() else { return };
    let start = Machine::direct_boot(&file, &Options::default()).unwrap();
    let seen = |m: &Machine| {
        let steps: Vec<_> = m
            .history()
            .map(|r| (*r, m.accesses_of(r).copied().collect::<Vec<_>>()))
            .collect();
        let c = &m.cpu;
        (
            (m.trace_hash(), m.bus.now, c.instructions, c.r, c.sr, c.pc),
            m.interrupts.clone(),
            steps,
        )
    };
    let (mut run, mut watched, mut unrecorded) = (start.clone(), start.clone(), start.clone());
    let mut stepped = start;
    unrecorded.set_recording(false);
    let before = unrecorded.trace_hash();
    // Nothing is connected there: a write would stop the machine anyway.
    watched.watch = vec![0x1400_0000];
    for _ in 0..5 {
        assert_eq!(run.run(8_000_000, &[]), Stop::Limit);
        assert_eq!(watched.run(8_000_000, &[]), Stop::Limit);
        assert_eq!(unrecorded.run(8_000_000, &[]), Stop::Limit);
        while stepped.cpu.instructions < run.cpu.instructions {
            assert_eq!(stepped.step(), None);
        }
        assert_eq!(seen(&run), seen(&stepped));
        assert_eq!(seen(&watched), seen(&stepped));
        let state = |m: &Machine| {
            let c = &m.cpu;
            (
                m.bus.now,
                c.instructions,
                c.r,
                c.sr,
                c.pc,
                m.interrupts.clone(),
            )
        };
        assert_eq!(state(&unrecorded), state(&stepped));
    }
    assert_eq!(unrecorded.trace_hash(), before);
    assert!(unrecorded.bus.sdram == stepped.bus.sdram, "memory differs");
    assert!(run.interrupts.values().sum::<u64>() > 100);
    assert!(run.bus.sdram == stepped.bus.sdram, "memory differs");
}

/// E5's exit check: the RTOS tick runs, tasks switch, and the start task waits for a card for
/// 3 s (30 task delays of 100 ms, with the 1 ms task running in between), then releases the
/// other tasks, which start the MTU2 tick. Nothing unknown is touched on the way, only
/// stand-ins.
#[test]
fn stock_boot_waits_for_a_card_then_releases_the_tasks() {
    let Some(file) = stock() else { return };
    let mut m = Machine::direct_boot(&file, &Options::default()).unwrap();
    let (mut passes, mut ticks, mut ticks_between) = (0, 0, vec![]);
    let breakpoints = [v107::CARD_WAIT_PASS, v107::TICK_TASK, v107::TASKS_RELEASED];
    loop {
        match m.run(1_000_000_000, &breakpoints) {
            Stop::Breakpoint(v107::CARD_WAIT_PASS) => {
                passes += 1;
                ticks_between.push(std::mem::take(&mut ticks));
            }
            Stop::Breakpoint(v107::TICK_TASK) => ticks += 1,
            Stop::Breakpoint(v107::TASKS_RELEASED) => break,
            stop => panic!("{stop}\n{}", report::report(&m, &stop, &Symbols::default())),
        }
    }
    assert_eq!(passes, 30);
    // While the start task waits 100 ms, the 1 ms task runs about 100 times.
    for &n in &ticks_between[1..] {
        assert!((95..=105).contains(&n), "{ticks_between:?}");
    }
    let seconds = m.bus.now as f64 / four0four_next_machine::clock::CPU_HZ as f64;
    assert!((3.0..3.3).contains(&seconds), "{seconds}");
    assert!(m.interrupts[&142] >= 3000, "{:?}", m.interrupts);

    // The released tasks start MTU2 channel 2 at about 3.2 s: a second 1 ms interrupt.
    assert_eq!(m.run(240_000_000, &[]), Stop::Limit);
    let mtu2_ms = m.bus.now as f64 * 1000.0 / four0four_next_machine::clock::CPU_HZ as f64 - 3203.0;
    let tgi2a = m.interrupts[&157] as f64;
    assert!((tgi2a - mtu2_ms).abs() < 5.0, "{tgi2a} in {mtu2_ms} ms");
    let unknown: Vec<_> = m.bus.log.iter().filter(|(_, e)| !e.stand_in).collect();
    assert!(unknown.is_empty(), "{unknown:?}");
}
