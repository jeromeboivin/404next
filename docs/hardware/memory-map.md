# Memory map (SP-404SX/A, SH7263)

The address decoding is the SH7263's (section 9.3.1 of its hardware manual). External areas CS0–CS7
are 64 MB each from 0x00000000, cached. The same areas appear uncached at +0x20000000. On-chip RAM
and peripherals sit at the top. What the SP-404 connects to each area comes from the 1.07 image
(static scan, see [soc.md](soc.md)) and from EXTRAfirmware's notes. E4's access log will confirm or
correct each row.

| Address (cached / uncached) | Area | Contents | Evidence | Confidence |
|---|---|---|---|---|
| 0x00000000 / **0x20000000** | CS0 | **NOR flash**, probably 4 MB: 0x20000000–0x203FFFFF | The app's flash routines (around 0x0C0D23E0) issue commands at base 0x20000000. A probe loop is bounded by 0x20400000. | Location high, size medium |
| ↳ 0x20000000–0x2007FFFF | | Roland bootloader (not in the update file) | EXTRAfirmware; the app's last literals there are 0x2007F514 and 0x2007FFD0 | High |
| ↳ 0x20080000– | | compressed application: the update file, as the updater writes it | EXTRAfirmware; updater literal 0x20080000 | High |
| ↳ 0x203D0000, 0x203E0000, 0x203F0000 | | stored data in the top 64 KB sectors (probably system settings) | The app reads 4-byte values from 0x203E0000 and 0x203F0000 and uses 0x203D0000 (around 0x0C083B1C) | Medium |
| 0x04000000 / 0x24000000 | CS1 | nothing found | no credible reference | Low (static only) |
| 0x08000000 / 0x28000000 | CS2 | nothing found | no credible reference | Low (static only) |
| **0x0C000000** / 0x2C000000 | CS3 | **SDRAM, 16 MB**: 0x0C000000–0x0CFFFFFF | The reset vector's SP is 0x0D000000. Literal pointers reach up to 0x0CE33C50. | High (size medium) |
| ↳ 0x0C000000–0x0C07FFFF | | below the image. 0x0C001000–0x0C07FFFF is unused by the app (EXTRAfirmware uses it) | EXTRAfirmware | Medium |
| ↳ 0x0C080000–0x0C138FF3 | | unpacked application image (code and data). VBR = 0x0C080000: the vector table is filled at run time | update file, reset vector | High |
| ↳ 0x0C138FF4–0x0CFFFFFF | | BSS, heap, sample buffers, stack (top 0x0D000000) | literal pointers (0x0C13…, 0x0C17…, 0x0CDA…–0x0CE3…) | Medium |
| 0x10000000 / **0x30000000** | CS4 | **WSP mixing/effects DSP** (Roland custom), accessed uncached: two register banks (+0x000, +0x200), the interface word (+0x1800), the block windows to (+0x2400) and from (+0x3000) the WSP. See [wsp.md](wsp.md) | Literals 0x30000000–0x30000038, 0x30000200–0x30000238, 0x30001800–0x30001814, 0x30002400 and 0x30003000; EXTRAfirmware; E9 traces | High |
| 0x14000000 / 0x34000000 | CS5 | nothing found | no credible reference | Low (static only) |
| 0x18000000 / 0x38000000 | CS6 | nothing found | no credible reference | Low (static only) |
| 0x1C000000 / 0x3C000000 | CS7 | nothing found | no credible reference | Low (static only) |
| 0xF0000000 | cache | instruction cache address array (purge with A = 1: 0xF0000008) | literals | High |
| 0xF0800000 | cache | operand cache address array (purge: 0xF0800008) | literals | High |
| **0xFFF80000–0xFFF8FFFF** | on-chip | **64 KB high-speed RAM** (4 pages of 16 KB). 1.07 uses 0xFFF80000–0xFFF8293B: its last buffer, at 0xFFF8213C, has 2,048 bytes. 404Next's drums use 0xFFF88000–0xFFF8FFFF (`drums.ld`) | literals; every access logged in all the scripted sessions | High |
| **0xFFFC0000–0xFFFFFFFF** | on-chip | **peripheral registers**: see [soc.md](soc.md) for the modules in use | static scan named from the SH7263 register list | High |

## Peripheral pages in use

| Base | Module |
|---|---|
| 0xFFFE0000 | WDT; STBCR2 at 0xFFFE0018 |
| 0xFFFE0400 | STBCR3–5 |
| 0xFFFE0800, 0xFFFE0C00 | INTC: PINTER, IPR05–IPR16 |
| 0xFFFE1000 | DMAC |
| 0xFFFE3800 | PFC and I/O ports B, C, E, F |
| 0xFFFE4000 | MTU2: channel 2 and TSTR at 0xFFFE4280 |
| 0xFFFE5800 | ADC |
| 0xFFFE8000 | SCIF0 (MIDI) |
| 0xFFFEC000 | CMT (1 ms tick) |
| 0xFFFEE400 | IIC3 channel 1 |
| 0xFFFF3000 | SDHI (NDA; TMIO-compatible layout) |

## Still open

- **Flash part and geometry**: the command set is known (E4). It is the AMD/Spansion 16-bit set:
  unlock 0xAA at word 0x555 and 0x55 at word 0x2AA, then 0xA0 to program, 0x80/0x30 to erase a
  sector, and 0xF0 to reset. The app reads the geometry through a CFI query (0x98 at word 0x55,
  erase regions from word 0x2C). The part and its sector layout are not known. The emulator reports
  4 MB in 64 uniform 64 KB sectors. The app checks the update file stored at 0x20080000 with its
  16-bit sum (0x0C0EFE88).
- **CS1/CS2/CS5–CS7**: the static scan found nothing; E4 logs any access.
- **What the bootloader leaves set up**: FRQCR and the BSC/SDRAM registers are never read by the app,
  so direct boot leaves them at their reset values. The module-standby bits for MTU2 and SDHI0
  (STBCR3.MSTP35 and MSTP34) must be clear, because the app uses both modules without enabling them.
  Direct boot clears them.
