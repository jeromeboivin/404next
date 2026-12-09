# Milestone 1: the emulator

**Goal:** a Rust emulator of the whole SP-404SX/A that runs Roland's 1.07 update file and patched builds, with a virtual panel, an emulated SD card and dry audio, and that enforces the flash gate before anything goes to the SP-404A. See [ADR 0002](../adr/0002-rust-machine-emulator-as-flash-gate.md). Browser work starts only after this milestone is done.

**Inputs:** `official/sp404sx_sys_v107/sp404sx_up.bin` (MD5 `96a4e2622738acd48cbbbfc667ebcfe5`, local only, never committed) and EXTRAfirmware's reverse-engineering notes (`docs/DEV_NOTES.md` in the fork).

## What we already know (2026-12-08)

| Fact | Source | Confidence |
|---|---|---|
| Update file layout: u32 length, u32 unpacked size 0xB8FF4, Okumura LZSS (N=4096, F=18), 16-bit sum, 48-byte tag `Roland MI059APLI` + `VER.1.07-BLD.03712` | EXTRAfirmware; our own decoder agrees (checksum OK) | High |
| Image runs from SDRAM at 0x0C080000, VBR = 0x0C080000, reset PC 0x0C080800, SP 0x0D000000 | EXTRAfirmware; first two words of our unpacked image | High |
| NOR flash at 0x20000000: Roland bootloader 0x20000000–0x2007FFFF (**not in the update file, we don't have it**), compressed app at 0x20080000 | EXTRAfirmware | High |
| CPU: SH-2A with FPU, big-endian (movi20, jsr/n, rts/n, disp12 moves in use) | EXTRAfirmware | High |
| SoC: **Renesas SH7263 with SDHI** (R5S72631P200FP or R5S72633P200FP). Pφ = 33.33 MHz; Iφ bounded at 33.33–200 MHz, probably 200 MHz. See `docs/hardware/soc.md` and `memory-map.md`. | E2 static scan against the SH7263/SH7203 manuals | High (part), bounded (Iφ) |
| "WSP" mixing/effects DSP: register banks 0x30000000 / 0x30000200 (an uncached CS4 mirror if the map is SH7203's), indexed access (index +0x0C, data +0x0A/+0x08). Firmware uploads 192-word programs and 1536-entry tables. A second effects DSP is driven by `CXVDSPDrv`. | EXTRAfirmware | Medium |
| Samples stream from SD into 4096-frame 16-bit L/R blocks on the CPU and are handed toward the DSP at 0x0C08EE9C | EXTRAfirmware | Medium |
| Boot order: start task 0x0C0F1558 → card wait (≤3 s) → update check 0x0C0F0F78 → event flag 0x8000 releases the other tasks | EXTRAfirmware | High |
| Panel: LED/key matrix through TC74VHC238 decoders; 3-character 7-segment display; 3 knobs (CTRL 1–3, likely on the A/D) | Service notes, EXTRAfirmware | Medium |
| Test-mode device list: NOR FLASH, SDRAM1, SDRAM2, SDRAM (WSP), WSP, SD CARD, MIDI, AUDIO DEVICE | Service notes | High |

## Unknowns, and where each gets resolved

| Unknown | Needed by | How we find out |
|---|---|---|
| ~~Exact SoC part number and CPU clock~~ | E2 | Resolved: SH7263 with SDHI; Pφ 33.33 MHz, Iφ probably 200 MHz (`docs/hardware/soc.md`) |
| What the missing bootloader leaves set up (bus/SDRAM/clock registers, interrupt state) | E4 | Read the app's start-up code for the registers it assumes are already set; emulate a "direct boot" that sets those values |
| RTOS (task/event-flag/lock API; µITRON-like) | E5 | Trace task creation and event flags; name the kernel calls in our symbol file |
| SD card interface: the SH7263 SDHI at 0xFFFF3000 (E2). Its register behaviour is under NDA at Renesas. | E6 | Take the behaviour from the public TMIO/Renesas SDHI drivers (Linux, U-Boot) and the SD Simplified Specification; check each register against what the firmware does with it |
| Flash part, size (probably 4 MB) and command set | E4/E6 | Read the app's flash routines (around 0x0C0D23E0) |
| Panel scan: which port pins drive the decoders, LEDs, 7-segment and keys; knob A/D channels | E7 | Trace the LED scan routine 0x0C0ADEF8 and the knob source 0x0C0AD538 |
| How sample blocks reach the WSP (DMA vs CPU writes), what the WSP reports back, and who drives the audio codec (CPU SSI or the WSP itself) | E9 | Trace `CWSPDrv` / `CXVDSPDrv` methods and the DMAC channels during pad playback |
| MIDI port (which SCIF channel), USB | E8 | Trace the MIDI receiver 0x0C0F2528 back to its interrupt |

## Repository shape

```
Cargo.toml                 Rust workspace (MIT)
crates/
  sp404-image/             update file: LZSS unpack/pack, checksum, tag, minimal-change repack
  sh2a/                    SH-2A CPU: decoder, interpreter, FPU, register banks, exceptions; no machine knowledge
  sp404-machine/           bus + memory map, on-chip peripherals, NOR flash, SDRAM, SD card, panel, DSP stand-ins,
                           scheduler, tracing, save states; no UI, no audio backend
  sp404-emu/               binary: headless commands (run, trace, script, gate) and the egui virtual panel + cpal audio
firmware/                  hard fork of EXTRAfirmware (C, patcher), imported unchanged in E0
docs/hardware/             memory map, SoC, peripherals, panel, DSP interface: written as facts are confirmed
tests/scripts/             scripted panel sessions used by the flash gate
official/                  Roland's file (gitignored)
```

`sh2a` and `sp404-machine` must not depend on egui, cpal or the file system layout, so the flash gate can run headless in CI. Gate tests skip themselves when `official/` is absent.

## Steps

Each step ends with something runnable and a check that proves it.

**E0: Repository bootstrap.** Run `git init`. Set up the workspace, MIT licence, `.gitignore`, and CI that builds, runs clippy and runs the tests. Import EXTRAfirmware (pinned at b486e78) under `firmware/` with its licence and a note on where it came from.
*Done when* CI is green, and `firmware/`'s Python build reproduces EXTRAfirmware v2.30 byte for byte from the local 1.07 file.

**E1: Update file crate.** Unpack, pack, checksum, tag and a minimal-change repack, in Rust.
*Done when* the stock file round-trips byte for byte, a re-pack of EXTRAfirmware's v2.30 output matches it, and corrupted inputs (bad checksum, truncated, wrong tag) are rejected with clear errors.
*Status: done.* Okumura's original binary-tree LZSS encoder, with the ring zero-filled instead of space-filled, reproduces Roland's compressed stream exactly, so `pack` rebuilds the stock file byte for byte. `repack` keeps the original token stream and reproduces EXTRAfirmware v2.30 exactly.

**E2: SoC identification.** Get Renesas's SH-2A software manual and the candidate hardware manuals. Build a register-access fingerprint of the image (static scan, refined by E4 traces). Write `docs/hardware/soc.md` and `memory-map.md`, giving a confidence level for each region.
*Done when* one part number explains every peripheral address the firmware uses, and the clock is known or bounded.
*Status: done.* SH7263 with SDHI. The SD driver uses an SD host at 0xFFFF3000 and sets the SDHI priority field of IPR16, which the SH7203 lacks. Every other register the scan found is in the SH7263 register list. Pφ = 33.33 MHz from the 1 ms CMT tick and the MIDI baud setting; Iφ ≤ 200 MHz is set by the bootloader.

**E3: SH-2A CPU core.** Cover the full SH-2A + FPU instruction set: delay slots, register banks (RESBANK/RESBANK-less interrupts), `movi20/movi20s`, bit instructions, `divu/divs`, `clips/clipu`, `jsr/n`, `rts/n`, `ldbank/stbank`, single and double FPU, exceptions, interrupt priority masking, and VBR.
- Tests: per-instruction unit tests, plus differential tests against an independent reference. Candidates are the GNU sim's SH target and small SH-2A programs built with the `sh4` GCC that EXTRAfirmware already uses, compared via register dumps; choose whichever covers SH-2A in E3.
- Speed: a decoded-instruction cache from the start. Real-time audio needs roughly the real CPU's instruction rate.

*Done when* the CPU runs the image's reset code from 0x0C080800 to the RTOS start with no illegal-instruction or address-error exception, and the differential suite passes.
*Status: done.* `crates/sh2a` follows the SH-2A software manual's pseudo-code. The 1.07 reset code reaches the first task dispatch at 0x0C0F1558 after 26.5 million instructions with no exception at all, on a smoke bus whose I/O reads alternate between the last written value and its complement (`tests/image.rs`). The interpreter decodes through a table of all 65,536 first words and runs about 50 million instructions per second in a release build: below the real CPU's rate, so E9 will need a faster path (a block cache) for real-time audio.
- The decoder agrees with GNU objdump (`-m sh2a`) on every first word, operands included.
- Random 48-instruction blocks match the GDB 15.2 SuperH simulator (`sh-elf-run`) on registers, FPU registers and memory; 3,000 blocks pass. Built with `scripts/build-sh-sim.sh`.
- The simulator is not the hardware. Where it departs from the manual, the random blocks avoid the case and `tests/cpu.rs` covers it from the manual: no TBR, PC-relative loads rejected in delay slots, `MOV @Rm+,Rm` incremented, signed `CLIPU`, a 10-bit MACH in `MAC.W` (SH-1), no `MAC.L` saturation with S = 1, `FMAC` rounded twice, denormals kept (the SH2A-FPU flushes them, DN = 1), host NaN encodings and host results for out-of-range `FTRC`. The comparison accepts the last three as documented deviations.
- The simulator caught two of our bugs, now fixed to the manual: `DIV1 Rn,Rn` reads Rm after the shift, and `MOV Rm,@-Rm` stores the value before the decrement.
- Two behaviours follow the manual's pseudo-code where it may be wrong: `MAC.L` with S = 1 keeps MACH's upper half, and `MAC.W` with S = 1 sets MACH to 1 whenever MACL's sign changes. E4's trace will show whether 1.07 ever runs MAC with SR.S set.

**E4: Machine skeleton and tracing.**
- Bus with the E2 memory map: SDRAM, on-chip RAM, NOR flash with its command set, preloaded with the compressed app at 0x20080000.
- Direct boot: unpack the app into SDRAM and set up the bootloader-provided state.
- Logging of every unmapped or unknown access, an instruction/memory trace, and a symbol file seeded from EXTRAfirmware's notes (routines, tasks, pages).
- The egui window opens here as a debugger: registers, disassembly, memory, trace and the unknown-access log. The panel view sits next to it, still inert.

*Done when* a run is deterministic (same inputs give the same trace hash) and stops at the first missing peripheral, with a readable report.

**E5: Interrupts, timers and the RTOS.** INTC, CMT, MTU2, DMAC, CPG and WDT, as far as the firmware uses them, on a single scheduler that orders CPU time and device events deterministically.
*Done when* the RTOS tick runs, tasks switch, and the start task reaches the card-wait loop at 0x0C0F127C.

**E6: SD card and flash gate v1.**
- Emulate the SD interface found in E6's trace, plus the SD protocol, over a FAT32 card image. Also offer "card from a directory": a builder that makes the image from a folder such as a copy of your real card.
- Emulate the updater writing to the NOR flash.
- Add `sp404-emu gate <file>`. For both the stock file and a patched build, it checks that:
  1. boot reaches the update check 0x0C0F0F78, with and without an update file on the card;
  2. with the stock file on the card, the emulated update flashes it and the flash re-decodes to the stock image (the way back works);
  3. then boot continues to the first page.

*Done when* the stock file and EXTRAfirmware v2.30 both pass, and a deliberately broken build that faults before the update check fails the gate.

**E7: Panel.**
- Model the key/LED matrix and 7-segment scan from E7's traces, with the three knobs on the A/D.
- The egui panel becomes live: 12 pads with velocity-less clicks and keyboard shortcuts, every button, three knobs, LEDs and the display. It also supports power-on key combos: MARK shows the version, CANCEL turns protection off, plus the factory-reset combo.

*Done when* power-on shows `- - -` then the BPM, MARK at power-on shows `1.07` (or `2.30` for EXTRAfirmware), bank and pad presses light what they light on the hardware, and SHIFT + pad 3 with an empty IMPORT folder shows `ENP`.

**E8: MIDI and USB.** SCIF-based MIDI in and out, connected to a host MIDI port or a file. USB is reported as not connected. *Done when* MIDI notes play pads (as far as is visible without audio) and MIDI clock is accepted.

**E9: Audio, dry.**
- Stand-ins for the WSP and the effects DSP. They accept program and table uploads, implement the register protocol the firmware relies on, and mix the voice blocks with every effect bypassed.
- Codec output goes to cpal and to a WAV capture, and line input comes from a WAV file for sampling and resampling.

*Done when*:
- a single pad at level 127 with no effects comes out sample-exact against its WAV file (allowing for an offset);
- 12-voice polyphony and the 6 stereo voices play without dropouts in headless runs;
- sampling from a WAV input writes a pad file that plays back the same audio.

**E10: Scripted sessions and flash gate v2.**
- A script format for panel sessions: press, hold, release, turn knob, insert or remove card, power cycle, wait until the display shows X, expect LED Y, capture audio.
- A golden-test runner.
- The gate now also runs the scripts in `tests/scripts/`. This milestone ships the scripts for the stock behaviours above. The browser milestone adds its own.

*Done when* `sp404-emu gate` runs headless in CI (skipped without `official/`), and its report says pass or fail, with the reason for each failure.

## Milestone exit criteria

- [ ] The stock 1.07 file and EXTRAfirmware v2.30 pass the full gate.
- [ ] Dry audio plays from pads and patterns in the virtual panel, close to real time on a typical desktop.
- [ ] `docs/hardware/` documents every peripheral the emulator implements, with its evidence.
- [ ] A broken build is caught by the gate (negative test in CI).

## Risks

- **Bootloader state is invisible.** We never see Roland's bootloader, so the direct boot must guess what it set up. A wrong guess shows up as firmware hangs, not crashes; E4's unknown-access log is the main tool against it.
- **The DSP protocol could be richer than "accept and mix".** The firmware may wait on DSP-computed results, such as levels or BPM-looper state. The stand-in then grows case by case, which could become the longest step.
- **Real-time speed.** If the real CPU runs near 200 MHz, an interpreter may fall short of real time. Headless gate runs don't need real time; the virtual panel may need a block-translation cache later.
- **SX vs A hardware.** The emulator models what the SX image expects. It cannot prove that the SP-404A's board matches (ADR 0003 accepts this).
- **Roland licence.** Roland's download agreement forbids reverse engineering and modification (clause 3(a)). The project accepted this knowingly when the file was downloaded. Never commit or redistribute Roland's file or data derived from it (unpacked images, traces with code bytes, symbol files that embed code).
