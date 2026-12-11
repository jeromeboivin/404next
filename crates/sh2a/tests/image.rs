//! Runs the reset code of Roland's 1.07 image up to the RTOS's first task dispatch. Skipped
//! when `official/` does not hold the update file (it is not ours to redistribute).
//!
//! This checks the CPU only. Memory is flat SDRAM, on-chip RAM and erased flash; peripheral
//! registers keep what is written and read back alternately that value and its complement, so
//! status polls complete. The machine model with real peripherals is milestone E4.

use four0four_next_image::UpdateFile;
use sh2a::cpu::{Bus, Cpu};
use sh2a::{Decoder, Step};
use std::collections::HashMap;
use std::path::Path;

const IMAGE_BASE: u32 = 0x0C08_0000;
/// Where the kernel dispatches the first task (found by static analysis of 1.07).
const FIRST_TASK: u32 = 0x0C0F_1558;
const BUDGET: u64 = 40_000_000;

struct Smoke {
    sdram: Vec<u8>,
    on_chip: Vec<u8>,
    io: HashMap<u32, (u32, u64)>,
}

impl Smoke {
    fn memory(&mut self, a: u32, len: u32) -> Option<&mut [u8]> {
        let (base, mem) = match a {
            // CS3 SDRAM, cached and uncached.
            0x0C00_0000..=0x0CFF_FFFF | 0x2C00_0000..=0x2CFF_FFFF => {
                (a & 0x0FFF_FFFF, &mut self.sdram)
            }
            0xFFF8_0000..=0xFFF8_FFFF => (a, &mut self.on_chip),
            _ => return None,
        };
        let off = (base & (mem.len() as u32 - 1)) as usize;
        mem.get_mut(off..off + len as usize)
    }

    fn read(&mut self, a: u32, len: u32) -> u32 {
        if let Some(bytes) = self.memory(a, len) {
            return bytes.iter().fold(0, |v, b| v << 8 | *b as u32);
        }
        let mask = if len == 4 {
            u32::MAX
        } else {
            (1 << (8 * len)) - 1
        };
        if a >= 0xFFFC_0000 {
            let (last, reads) = self.io.entry(a).or_default();
            *reads += 1;
            return if *reads % 2 == 0 {
                !*last & mask
            } else {
                *last & mask
            };
        }
        // Erased flash and anything else.
        mask
    }

    fn write(&mut self, a: u32, len: u32, v: u32) {
        if let Some(bytes) = self.memory(a, len) {
            for (i, b) in bytes.iter_mut().enumerate() {
                *b = (v >> (8 * (len as usize - 1 - i))) as u8;
            }
        } else if a >= 0xFFFC_0000 {
            self.io.entry(a).or_default().0 = v;
        }
    }
}

impl Bus for Smoke {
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
        (a < 0xFFFC_0000).then(|| self.read(a, 2) as u16)
    }
}

#[test]
fn reset_code_reaches_the_first_task() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../official/sp404sx_sys_v107/sp404sx_up.bin");
    let Ok(file) = std::fs::read(&path) else {
        eprintln!("skipped: {} not found (see README)", path.display());
        return;
    };
    let image = UpdateFile::parse(&file).expect("1.07 update file").image;
    let mut bus = Smoke {
        sdram: vec![0; 16 << 20],
        on_chip: vec![0; 64 << 10],
        io: HashMap::new(),
    };
    let at = (IMAGE_BASE - 0x0C00_0000) as usize;
    bus.sdram[at..at + image.len()].copy_from_slice(&image);

    // The image starts with its reset vectors (PC, SP), as the bootloader jumps to it.
    let mut cpu = Cpu::new();
    cpu.pc = bus.read32(IMAGE_BASE);
    cpu.r[15] = bus.read32(IMAGE_BASE + 4);
    assert_eq!(cpu.pc, 0x0C08_0800);

    while cpu.pc != FIRST_TASK {
        assert!(
            cpu.instructions < BUDGET,
            "stuck at {:#010x} after {} instructions",
            cpu.pc,
            cpu.instructions
        );
        let pc = cpu.pc;
        if let Step::Exception { vector, .. } = cpu.step(&mut bus) {
            let word = bus.read16(pc);
            panic!(
                "exception {vector} at {pc:#010x}: {:04x} {}",
                word,
                Decoder::get().first(word)
            );
        }
    }
    assert_eq!(cpu.vbr, IMAGE_BASE);
    eprintln!("first task reached after {} instructions", cpu.instructions);
}
