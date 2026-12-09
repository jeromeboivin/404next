//! Direct boot, stops, the report and determinism. Synthetic update files run everywhere; the
//! checks on Roland's 1.07 file are skipped when `official/` does not hold it.

use std::path::Path;

use sh2a::cpu::vector;
use sp404_image::{Tag, pack};
use sp404_machine::{Machine, Options, Stop, Symbols, Unknown, UnknownAccess, report};

const TAG: &[u8; 48] = b"Roland MI059APLIVER.0.00-BLD.00000 0000 00 00 00";

/// An update file whose image has the reset vectors, `code` at 0x0C080800 and `literals` at
/// 0x0C080900 (for `mov.l @(disp,pc)`).
fn update_file(code: &[u16], literals: &[u32]) -> Vec<u8> {
    let mut image = vec![0u8; 0x1000];
    image[0..4].copy_from_slice(&0x0C08_0800u32.to_be_bytes());
    image[4..8].copy_from_slice(&0x0D00_0000u32.to_be_bytes());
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

const SLEEP: u16 = 0x001B;

#[test]
fn stops_at_the_first_unknown_peripheral_with_a_report() {
    // r1 = CMSTR; r0 = 1; mov.w r0,@r1
    let file = update_file(&[mov_l(0, 0, 1), 0xE001, 0x2101, SLEEP], &[0xFFFE_C000]);
    let mut m = Machine::direct_boot(&file, &Options::default()).unwrap();
    let stop = m.run(100, &[]);
    let Stop::Unknown(fault) = &stop else {
        panic!("{stop:?}")
    };
    assert_eq!(
        (fault.pc, fault.access.addr, fault.access.value),
        (0x0C08_0804, 0xFFFE_C000, 1)
    );
    assert!(matches!(fault.what, Unknown::Register(r) if r.name == "CMSTR"));

    let text = report::report(&m, &stop, &Symbols::parse("0C080800 entry").unwrap());
    assert!(
        text.contains(
            "stopped: unknown access: 16-bit write of 0x1 at 0xfffec000, CMT register CMSTR"
        ),
        "{text}"
    );
    assert!(
        text.contains("0C080804 <entry+0x4>  mov.w r0,@r1"),
        "{text}"
    );
    assert!(text.contains("FFFEC000  CMT        CMSTR"), "{text}");
}

#[test]
fn latch_mode_logs_and_carries_on() {
    let file = update_file(
        &[mov_l(0, 0, 1), 0xE001, 0x2101, 0x6211, SLEEP],
        &[0xFFFE_C000],
    );
    let options = Options {
        unknown: UnknownAccess::Latch,
        ..Options::default()
    };
    let mut m = Machine::direct_boot(&file, &options).unwrap();
    assert_eq!(m.run(100, &[]), Stop::Sleep { pc: 0x0C08_0808 });
    assert_eq!(m.cpu.r[2], 1); // read back the latched write
    assert_eq!(
        (
            m.bus.log[&0xFFFE_C000].reads,
            m.bus.log[&0xFFFE_C000].writes
        ),
        (1, 1)
    );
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

#[test]
fn stock_boot_is_deterministic_and_stops_at_a_missing_peripheral() {
    let Some(file) = stock() else { return };
    let run = || {
        let mut m = Machine::direct_boot(&file, &Options::default()).unwrap();
        let stop = m.run(200_000_000, &[]);
        (stop, m.cpu.instructions, m.trace_hash())
    };
    let first = run();
    // Which peripheral comes first changes as later steps model them; that it is a peripheral
    // register, and not a CPU exception, an unmapped area or the limit, must not.
    let Stop::Unknown(fault) = &first.0 else {
        panic!("{:?}", first.0)
    };
    assert!(matches!(fault.what, Unknown::Register(_)), "{:?}", fault);
    assert_eq!(run(), first);
}
