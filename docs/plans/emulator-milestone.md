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
| What the missing bootloader leaves set up (bus/SDRAM/clock registers, interrupt state) | E4 | Partly resolved: the app sets SR, SP and VBR itself, and runs MTU2 and SDHI0 without enabling their clocks, so direct boot clears STBCR3.MSTP35/34. BSC and FRQCR stay at their reset values, since the app never reads them. A wrong guess will show as a hang, not a crash |
| RTOS (task/event-flag/lock API; µITRON-like) | E5 | Partly resolved: the interrupt prologue and epilogue, the tick handler, task delay and event-flag set are named in `symbols/1.07.sym`. Task creation and the rest of the API are still unnamed |
| ~~SD card interface: the SH7263 SDHI at 0xFFFF3000 (E2). Its register behaviour is under NDA at Renesas.~~ | E6 | Resolved as far as 1.07 uses it: TMIO behaviour from Linux and U-Boot, checked against 1.07's driver (`docs/hardware/sd.md`). Open: the VERSION value, real timing |
| Flash part, size (probably 4 MB) and command set | E4/E6 | Command set resolved: AMD/Spansion 16-bit, with the geometry read through CFI. The part and its real sector layout are still unknown; the app adapts to whatever CFI reports |
| ~~Panel scan: which port pins drive the decoders, LEDs, 7-segment and keys; knob A/D channels~~ | E7 | Resolved (`docs/hardware/panel.md`). Open: LED 67, PF bits 5, 10, 12 and 13, and the names marked provisional there |
| ~~How sample blocks reach the WSP (DMA vs CPU writes), what the WSP reports back, and who drives the audio codec (CPU SSI or the WSP itself)~~ | E9 | Resolved (`docs/hardware/wsp.md`): the CPU mixes 12 voices into four stereo buses, and DMA channel 1 sends them to the WSP block by block, one 16-byte unit per WSP request. Channel 0 brings the input back the same way. The WSP paces both streams, so it most likely drives the converters; 1.07 never touches the CPU's SSI. The I²C device at address 0x20 is the illumination's PWM generator (`docs/hardware/panel.md`) |
| ~~MIDI port (which SCIF channel), USB~~ | E8 | Resolved (`docs/hardware/midi.md`): MIDI IN on SCIF0; no MIDI OUT and no USB |

## Repository shape

```
Cargo.toml                 Rust workspace (MIT)
crates/
  four0four-next-image/             update file: LZSS unpack/pack, checksum, tag, minimal-change repack
  sh2a/                    SH-2A CPU: decoder, interpreter, FPU, register banks, exceptions; no machine knowledge
  four0four-next-machine/           bus + memory map, on-chip peripherals, NOR flash, SDRAM, SD card, panel, DSP stand-ins,
                           scheduler, tracing, save states; no UI, no audio backend
  four0four-next-emu/               binary: headless commands (run, trace, script, gate) and the egui virtual panel + cpal audio
firmware/                  hard fork of EXTRAfirmware (C, patcher), imported unchanged in E0
docs/hardware/             memory map, SoC, peripherals, panel, DSP interface: written as facts are confirmed
tests/scripts/             scripted panel sessions used by the flash gate
official/                  Roland's file (gitignored)
```

`sh2a` and `four0four-next-machine` must not depend on egui, cpal or the file system layout, so the flash gate can run headless in CI. Gate tests skip themselves when `official/` is absent.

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
*Status: done.* `crates/four0four-next-machine` and `four0four-next-emu run` / `four0four-next-emu debug`.
- **Bus.** SDRAM (16 MB, cached and uncached views), on-chip RAM, the cache address arrays (writes accepted, nothing cached), and the NOR flash on CS0. Configuration-only modules (BSC, CPG, power-down, PFC, cache control) are latches that start at their reset values. Everything else is an *unknown access*: other peripheral modules, the WSP DSP on CS4, empty areas. The register names come from `data/sh7263-registers.tsv`: section 34 of the SH7263 manual, plus the SDHI's TMIO names.
- **Flash.** 16-bit, AMD command set with a CFI query: that is what the app's flash code uses (0x0C0D1DC4 and on). The real part is unknown. The model answers CFI with 4 MB in 64 uniform 64 KB sectors, which fits every flash address the app uses. Program and erase complete at once.
- **Direct boot.** The update file goes in flash at 0x20080000, as the updater writes it, and the image goes in SDRAM. The rest of the flash is erased (no bootloader). STBCR3 starts with MTU2 and SDHI0 clocked. PC and SP come from the image's vectors.
- **Tracing.** Every unknown access is logged with its first and last PC. The machine keeps the last 64 instructions with their data accesses, and `--trace` writes every instruction. The trace hash covers each instruction address and each data access. It is the same whether a run goes in one call or step by step (`tests/boot.rs`).
- **Symbols.** `symbols/1.07.sym` was seeded from EXTRAfirmware's notes. An address gets a name only within that symbol's size (default 0x100 bytes), because a sparse list otherwise names the wrong function.
- **Debugger window** (eframe 0.35): registers, disassembly with click-to-toggle breakpoints, memory, trace, the unknown-access log and the stop report, next to the inert panel view. F5 runs or pauses, F10 steps.
- **Result on 1.07.** The stock file stops after 7,060,253 instructions, at the first peripheral access that needs behaviour: a 16-bit read of DMAC DMAOR at 0x0C0E49B8. `--latch` shows what comes next before the first task:
  - INTC: IPR05/06/08/12/16, PINTER, IBNR;
  - DMAC channels 0 and 1, between on-chip RAM and the WSP;
  - port data registers B, C, E and F;
  - WSP program and table uploads;
  - a wait on IIC3 channel 1's ICSR at 0x0C0AEE00, which never ends on a latch. **E5 therefore also needs a minimal IIC3**, not only the modules listed below.
- **Speed.** About 25–30 M instructions per second in a release build, with history and hash; the bare interpreter does about 40. Real time needs much more: see E9 (since E9, real time is reached).

**E5: Interrupts, timers and the RTOS.** INTC, CMT, MTU2, DMAC, CPG and WDT, as far as the firmware uses them, on a single scheduler that orders CPU time and device events deterministically.
*Done when* the RTOS tick runs, tasks switch, and the start task reaches the card-wait loop at 0x0C0F127C.
*Status: done.*
- **Machine time.** Time counts CPU cycles (Iφ = 200 MHz, Pφ = Iφ/6), one cycle per instruction. Devices compute their state from the time when the CPU touches them, and tell the bus when they next change on their own. The machine services them at that moment, and checks for an interrupt before each instruction. A sleeping CPU jumps to the next device event. There is no cycle accuracy, but the order of instructions and device events is fixed, so the trace hash covers interrupts too.
- **INTC.** Sources, vectors and IPR fields from tables 6.3 and 6.4. Table 6.4 gives TCI4V the wrong IPR11 field; table 6.3 is followed. The highest level wins, and ties go to the lower vector. IBNR and IBCR choose register banking (1.07 banks every interrupt). IRQ and PINT pins and NMI are not driven yet.
- **CMT** (both channels), **MTU2** channels 0–4 (internal clocks, compare match, clearing, overflow; no capture, buffering, PWM or external clocks), **DMAC** (all eight channels; auto request moves the whole block at once, external request moves one unit per DREQ, peripheral requests and reload are not modelled), and a minimal **IIC3** (master only; every byte goes out at once and is acknowledged; reads give 0xFF; transfers are logged and shown in the report).
- **CPG and WDT**: the CPG stays a latch, since the firmware never writes FRQCR. The firmware doesn't touch the WDT in the first 10 s, so it is not modelled.
- **Stand-ins.** The I/O ports (E7), the A/D converter (E7), the SD host (E6), the serial ports (E8) and the WSP DSP (E9, its audio path modelled since) hold what is written, so boot can get past them. Their accesses are in the log, marked as stand-ins, and never stop a run.
- **Result on 1.07.** The kernel first dispatches the start task after 103 ms of machine time. Its card wait runs 30 task delays of 100 ms, while the 1 ms task runs about 100 times in each. With no card, it gives up at 3.10 s, sets event flag 0x8000 and releases the other tasks (620.6 M instructions, 3,067 ticks). The run continues with MTU2 channel 2 and SCIF0 configured, and goes 10 s of machine time with no unknown access. `tests/boot.rs` checks the card wait, the task switching and determinism; it skips without `official/`.
- **MTU2's tick.** The first MTU2 model set the compare-match flag when TCNT reached TGRA. The hardware sets it on the count that leaves TGRA, as the counter clears. 1.07's handler shortens every sixth period by writing TGRA = 519 while TCNT still read 520, so the counter missed the match and wrapped: one tick in 126 ms instead of one per ms. Matching on the count that leaves the value fixed it. Six seconds of machine time now give 5,964 CMT0 ticks and 2,797 MTU2 ticks, which is one per ms from the moment each timer starts.
- **Card detection.** `card_ready` (0x0C0EF484) reads a flag in RAM that the SD task sets once a card is initialised; with the SD host still a stand-in, no card ever arrives. E6 found the real signal: the SDHI's insert interrupt.

**E6: SD card and flash gate v1.**
- Emulate the SD interface found in E6's trace, plus the SD protocol, over a FAT32 card image. Also offer "card from a directory": a builder that makes the image from a folder such as a copy of your real card.
- Emulate the updater writing to the NOR flash.
- Add `four0four-next-emu gate <file>`. For both the stock file and a patched build, it checks that:
  1. boot reaches the update check 0x0C0F0F78, with and without an update file on the card;
  2. with the stock file on the card, the emulated update flashes it and the flash re-decodes to the stock image (the way back works);
  3. then boot continues to the first page.

*Done when* the stock file and EXTRAfirmware v2.30 both pass, and a deliberately broken build that faults before the update check fails the gate.
*Status: done.* `docs/hardware/sd.md` has the details.
- **SD host** (`sdhi.rs`): the TMIO register set, plus EXT_SWAP from U-Boot. Every command completes at once, data moves through SD_BUF0, and card detect and access interrupts go to vectors 228 and 229. SD_INFO2.CBSY reads 0 (never busy); a CBSY stuck at 1 costs 1.07 a 100 ms timeout per clock change. Where TMIO leaves a behaviour open, 1.07 decides: EXT_SWAP puts the first byte in the upper half of each 16-bit read, which is what makes the MBR and FAT parse.
- **SD card** (`sd.rs`): the protocol states and registers (CID, CSD v1/v2, OCR, SCR, SD status, CMD6 switch). Standard capacity up to 2 GB, SDHC above.
- **Card contents** (`card.rs`): sparse 512-byte sectors, with an MBR and FAT16/FAT32 written by the `fatfs` crate. Cards can be blank, made from a folder (`--card <dir>`) or loaded from a raw image, and can be written back out (`--card-out`).
- **The SP-404's mark.** 1.07 runs an update only from a card formatted on an SP-404: its formatter writes the FAT library's name at byte 32 of the MBR, and 0x0C0E26D0 checks for it. Emulated cards carry the mark, unless made with `Card::formatted_on_pc`.
- **Flash writes**: the E4 flash model already completes program and erase at once. The updater erases 9 sectors and programs 512 KB.
- **Power cycle**: `Machine::boot` starts from whatever the flash holds, standing in for the bootloader: it decodes the update file at 0x20080000. `Machine::power_cycle` keeps the flash and the card.
- **The gate** (`gate.rs`, `four0four-next-emu gate <file>`) boots the build three times from power-on, each with a fresh 4 GB card:
  1. a card without an update file must reach the update check (0.30 s) and then the Play page (`set_page` slot 1, 2.82 s);
  2. with the stock file on the card, boot must reach the update check, and the update must show FIN with the flash holding the stock file, which decodes to the stock image (FIN at 2.79 s);
  3. with the file taken off the card, a power cycle must boot the flashed firmware to the Play page.
  Any unknown access or CPU exception fails the check it happens in, and the checks that depend on it are skipped.
- **Result**: the stock file and EXTRAfirmware v2.30 pass, in about 65 s of host time each. A build with an illegal instruction at the start task fails the first check: the report gives the exception and its address (`tests/gate.rs`, skipped without `official/`).
- **Tools**: `run` gains `--card`, `--card-size`, `--card-out`, `--watch <addr>` (stop on a data write), and `--from <addr>` (trace, breakpoints and watchpoints start there). The report lists the SD commands. `debug` takes `--card` too.

**E7: Panel.**
- Model the key/LED matrix and 7-segment scan from E7's traces, with the three knobs on the A/D.
- The egui panel becomes live: 12 pads with velocity-less clicks and keyboard shortcuts, every button, three knobs, LEDs and the display. It also supports power-on key combos: MARK shows the version, CANCEL turns protection off, plus the factory-reset combo.

*Done when* power-on shows `- - -` then the BPM, MARK at power-on shows `1.07` (or `2.30` for EXTRAfirmware), bank and pad presses light what they light on the hardware, and SHIFT + pad 3 with an empty IMPORT folder shows `ENP`.
*Status: done, with three corrections to the done-when.* `docs/hardware/panel.md` has the details.
- **Corrections.** On a fresh card the Play page stays at `---`: there is no BPM to show. The shift button is FUNC (SHIFT is the SP-404MK2's name). `ENP` and `EMP` look the same, because 1.07 draws M and N alike. The message is most likely `EMP`, which is in 1.07's strings.
- **Keys** (`panel.rs`, `ports.rs`): the 8 × 6 matrix behind a row decoder on PE14, PE15 and PB8, read on PE8–PE13, plus one key on PB1. Ports B, C, E and F are now real port registers. The pins come from the panel, and the PR registers read the pins.
- **LEDs and display**: the port F multiplex (three digits and three LED rows) and the two serial LED chains on PB9–PB11. Brightness is each LED's share of on-time over 48 ms, so blinking shows.
- **A/D converter** (`adc.rs`): single, multi and scan modes, conversion time from CKS, and ADF with the ADI interrupt (vector 171). AN0–AN2 are the knobs. AN3 is the supply voltage, held at the AC adaptor's level.
- **Button names** come from what 1.07 does with each id: the battery gauge and the format page for the banks; the PAD_INFO.BIN fields toggled by LO-FI, GATE, LOOP and REVERSE; the version and protection messages for MARK and CANCEL. `panel.md` marks the names that are still provisional: HOLD (SUB PAD and EXT SOURCE were settled in E8), MIC, TAP TEMPO, MFX, LENGTH/QUANTIZE, RESAMPLE, and the order of FX 1–5.
- **Cards.** 1.07 works with samples only on a card the SP-404 formatted: the MBR mark is not enough. It also wants Roland's folders and PAD_INFO.BIN/STPINFO.BIN, and shows `EJC` on any other card. `operate::format_card` has the emulated firmware format a card through the panel: bank button, bank button again, then DEL. The emulator therefore never imitates Roland's files.
- **Debugger window**: a live panel with pads, buttons, knobs (drag; double-click centres), LEDs and the display. A click presses a button, and a right-click keeps it held, through resets too, for the power-on combinations. Keyboard: pads on Q W E R / A S D F / Z X C V, effects on 1–5, banks on 6–0.
- **Tests**: `tests/panel.rs` covers `---` at power-on, MARK showing `1.07` and `2.30`, CANCEL showing `P.oF`, the bank LEDs, REC blinking the pads, SUB PAD and EXT SOURCE, `EMP` from an empty IMPORT folder and `EJC` from a PC-formatted card. It is skipped without `official/` and takes about 90 s.
- **Open**: LED 67 and PF bits 5, 10, 12 and 13; the factory test page (FUNC + TAP TEMPO at power-on); the factory-reset combination.

**E8: MIDI and USB.** SCIF-based MIDI in and out, connected to a host MIDI port or a file. USB is reported as not connected. *Done when* MIDI notes play pads (as far as is visible without audio) and MIDI clock is accepted.
*Status: done.* `docs/hardware/midi.md` has the details.
- **No MIDI OUT, no USB.** The SP-404SX/A has a MIDI IN jack only (owner's manual, specifications). 1.07 never enables SCIF0's transmitter, and never touches the USB module. So "USB reported as not connected" needs nothing: no USB host ever appears. The transmitter is modelled minimally, for a build that would use it.
- **SCIF0** (`scif.rs`): registers, the 16-byte receive FIFO, the trigger level, RDF, DR, ORER, and the RXI0, ERI0 and BRI0 interrupts (vectors 194, 193, 192). Bytes reach RxD at the programmed rate (31,566 baud: 317 µs a byte), so a burst queues as on a cable. Bytes that arrive while the receiver is off are lost. Channels 1–3 stay stand-ins.
- **MIDI sources**: `midi.rs` reads Standard MIDI Files (formats 0 and 1, tempo maps, SMPTE time, running status, SysEx) and schedules them in machine time, so a file run is deterministic. `run --midi <file> [--midi-at <ms>]` plays a file from 3.5 s by default. `debug` takes the same options and also connects a host MIDI port through midir; live input reaches the machine at the time it has reached, so it is not deterministic. The report counts the bytes received, lost and still to come.
- **What 1.07 does with it**, checked against the owner's manual (p. 47–48): channel 1 (the default pad base channel) notes 47–106 play banks A–E, pads 1–12 in each bank, and channel 2 plays banks F–J. Running status works. Note 46 switches EXT SOURCE on. With MIDI SYNC at Auto (the default), clock sets the tempo: 102.00 BPM with no clock, 150.00 under a 150 BPM clock. 1.07 measures the clock in whole milliseconds, so 90 BPM reads 89.8–90.4. FUNC + pad 10 shows the setting (`AUt`), and CTRL 3 turned fully up gives `oFF`; after that, clock leaves the tempo alone.
- **Button names**: note 46 showed that the button named HOLD in E7 is EXT SOURCE. The one named EXT SOURCE replays the last pad, so it is SUB PAD. HOLD is the remaining one.
- **Importing samples** (`operate::stock_import`): FUNC + pad 3, a pad, then REC puts the first file in /ROLAND/IMPORT on that pad. With a sample on a pad, the Play page shows its tempo (`120` for a half-second sample), which is the BPM that E7's done-when expected after power-on.
- **Tests**: `tests/midi.rs` imports a generated tone onto pad A1. It checks that channel 1 note 47 lights pad 1 while note 48 and channel 2 don't; that note 46 lights EXT SOURCE; that clock from a MIDI file sets the tempo to 150.00 and about 90; and that MIDI SYNC Off ignores clock. The tests are skipped without `official/`.
- **Not checked**: a live session with a real keyboard (on this Linux host midir lists the ports, ALSA's Midi Through and a sound card's MPU-401, and connects; no notes were played through a port); Start, Stop and Continue, which need a pattern; the 40–200 BPM sync range.

**E9: Audio, dry.**
- Stand-ins for the WSP and the effects DSP. They accept program and table uploads, implement the register protocol the firmware relies on, and mix the voice blocks with every effect bypassed.
- Codec output goes to cpal and to a WAV capture, and line input comes from a WAV file for sampling and resampling.

*Done when*:
- a single pad at level 127 with no effects comes out sample-exact against its WAV file (allowing for an offset);
- 12-voice polyphony and the 6 stereo voices play without dropouts in headless runs;
- sampling from a WAV input writes a pad file that plays back the same audio.

*Status: done, with one correction to the done-when and three gaps.* `docs/hardware/wsp.md` has the details.
- **Correction.** No pad comes out equal to its WAV file, because 1.07 itself scales each voice by
  level × 128 / 2¹⁷, which is 127/1024 at level 127, leaving room for 12 voices. It also fades each sample in
  and out over fewer than 128 frames. The test therefore checks every frame past the fades against
  (s × 127 >> 10) × 8, where 8 is the stand-in's output gain: exact, at an offset.
- **The WSP stand-in** (`wsp.rs`): the frame clock from the rate register (44.1 kHz), DMA requests on the
  channels the interface word enables, the four buses summed with every effect bypassed, the line input
  returned on channels 0/1, and busy flags that clear at once. The uploads and the other registers stay
  stand-ins. No second chip carries audio: CS4 is the only device 1.07 reaches besides flash and SDRAM. The
  "second effects DSP" EXTRAfirmware names (`CXVDSPDrv`) is most likely the WSP's second core at +0x200, which
  stays a stand-in.
- **Host side**: `wav.rs` reads and writes WAV. `run` and `debug` take `--line-in`, `--line-in-at` and
  `--audio-out`. The debugger plays the output through cpal 0.18 and paces the machine by the wall clock.
  midir moved to 0.11 so both link the same ALSA library. The report gains a WSP line.
- **Busy loops**: three of 1.07's busy loops run at once, for the same result. Boot to the Play page now takes
  about its machine time on the host, and the flash gate takes 6 s instead of 65.
- **Tests**: `tests/audio.rs` checks the three done-when items: pad A3 exact past the fades; 12 mono pads
  and 6 stereo pads at once, each tone at its level and no dropout; sampling a second of noise from the line
  input, which the recorded file holds exactly and pad C1 plays back exactly. `tests/boot.rs` checks that
  the busy-loop skip leaves the machine state unchanged. Skipped without `official/`; about 40 s.
- **Gaps**:
  - ~~**Speed.** With the audio streams running, emulation is at about 40% of real time, playing or not, since
    1.07's mixer handles 12 voices per block. The debugger's sound has gaps.~~ Closed after E9: 121% of real
    time on a 2015 desktop CPU, idle or playing, with the same trace hashes (`docs/hardware/wsp.md`, Speed).
    A cache of decoded instructions, an inlined step, cheaper memory accesses and fixed-size history rings
    did it; no translation to native code was needed.
  - **Resampling and input monitoring.** Resampling (recording what the pads play) and EXT SOURCE monitoring
    need WSP routing bits that the stand-in ignores. They are not modelled.
  - **Input gain.** The line input reaches 1.07 at unity: the CTRL 3 input level is applied in the WSP and
    not modelled.
- **Found on the way**: the stock import puts every file in the IMPORT folder on successive pads. 1.07 turns
  GATE and LOOP on for what it records.

**E10: Scripted sessions and flash gate v2.**
- A script format for panel sessions: press, hold, release, turn knob, insert or remove card, power cycle, wait until the display shows X, expect LED Y, capture audio.
- A golden-test runner.
- The gate now also runs the scripts in `tests/scripts/`. This milestone ships the scripts for the stock behaviours above. The browser milestone adds its own.

*Done when* `four0four-next-emu gate` runs headless in CI (skipped without `official/`), and its report says pass or fail, with the reason for each failure.

*Status: done.* `tests/scripts/README.md` describes the format.
- **Scripts** (`script.rs`): TOML, one action per `[[step]]`. The actions:
  - tap, hold or release buttons (several together if listed), turn a knob;
  - pull or put back the card, power-cycle with buttons held;
  - send MIDI bytes, play a sound into the line input;
  - wait, wait until the display shows a text or a card folder is empty;
  - expect a display text, lit or dark LEDs;
  - capture the output and expect a sound in it as a pad at level 127 plays it; expect a pad's sample file
    to hold a sound.

  A script declares its card (formatted by the build under test, formatted on a computer, or none), the
  buttons held at power-on, sounds made at run time (tones and noise), and files put on the card before
  power-on. Unknown keys, unknown buttons, text the display cannot show and missing sounds are errors with
  the file and line.
- **Runner**: no golden files. Expectations are written in the scripts, so nothing recorded from Roland's
  firmware is stored. A failure gives the file, the line of the step, the step and the reason (what the
  display showed meanwhile, which LED was dark, how many dropouts). The card the build formats is made once
  per run and copied; sessions run in parallel, one per core.
- **The scripts**: fourteen, for the stock behaviours of E7–E9 that every build must keep:
  - power-on to the Play page; CANCEL at power-on; the bank LEDs; REC arming the pads; SUB PAD and EXT
    SOURCE;
  - the import with an empty folder (`EMP`); a computer-formatted card (`EJC`); a pulled card (`EJC`, then
    back after a power cycle);
  - a pad playing its imported sample exactly, and again after a power cycle; sampling from the line input
    and playing it back;
  - MIDI notes on channels 1 and 2 and note 46; the MIDI SYNC setting with CTRL 3;
  - a pattern: recording a pad into it, playing it back exactly, and again after a power cycle (added
    after E10 for the exit criteria; it also settled which of LENGTH and QUANTIZE is which).

  MARK showing the version and the MIDI clock tempo (read from 1.07's memory) stay in the Rust tests.
- **Gate v2**: checks 1–5 as before, then one check per script. The scripts need the Play page, so they run
  once check 2 passes, alongside checks 3–5. `four0four-next-emu gate` reads `tests/scripts/` (or `--scripts`), and
  `four0four-next-emu script` runs chosen scripts. 1.07 and EXTRAfirmware v2.30 pass in about 17 s each on this
  host. `tests/gate.rs` runs the gate with the scripts on both, checks that a broken build skips them, and
  checks a failing script's message.
- **CI**: the gate runs as `scripts/flash-gate.sh`, which gates 1.07 and the fork's build and says
  "skipped" without `official/`, as on CI. CI had failed since E5, because its newest clippy (1.100) had a
  lint 1.94 lacks. It now uses 1.94.1, the local toolchain, and installs the ALSA headers cpal needs.
- **Found on the way**:
  - 1.07 reads the card's folders when it starts: a file added while it runs is not seen until the next
    power-on.
  - With the card pulled, the display blinks its dots. A card put back is used only after a power cycle,
    which may be the emulated slot's doing (gap).
  - A MIDI note can take more than 60 ms to light its LED.

## Milestone exit criteria

- [x] The stock 1.07 file and EXTRAfirmware v2.30 pass the full gate (E10: checks 1–5 and the fourteen scripts).
- [x] Dry audio plays from pads and patterns in the virtual panel, close to real time on a typical desktop. The
  window runs the same machine and audio path as the headless runs, which show it: pads at 121% of real time on a
  2015 desktop CPU then, and faster since (`docs/hardware/wsp.md`, Speed), and a recorded pattern played back exactly at about 124%
  (`tests/scripts/pattern-records-and-plays.toml`). Listening in the window itself has not been tried with a
  pattern.
- [x] `docs/hardware/` documents every peripheral the emulator implements, with its evidence: `core.md` (time,
  boot, INTC, CMT, MTU2, DMAC, IIC3, flash, latches and stand-ins), `sd.md`, `panel.md` (ports, A/D),
  `midi.md` (SCIF0) and `wsp.md` (DSP, audio DMA).
- [x] A broken build is caught by the gate (negative test in CI). CI never has Roland's file, so `tests/gate.rs`
  checks the gate there on homemade builds: a few hand-assembled instructions at the addresses the gate watches.
  The gate fails one that faults at once, one that sleeps forever, one with a bad checksum, and one that reaches
  the Play page but has no updater, each with its reason. The 1.07 build broken at its start task, and the stock
  and v2.30 builds that must pass, run locally only. That is a limit: before anything is flashed, run
  `sh scripts/flash-gate.sh` on a machine that has Roland's file.

## Risks

- **Bootloader state is invisible.** We never see Roland's bootloader, so the direct boot must guess what it set up. A wrong guess shows up as firmware hangs, not crashes; E4's unknown-access log is the main tool against it.
- **The DSP protocol could be richer than "accept and mix".** The firmware may wait on DSP-computed results, such as levels or BPM-looper state. The stand-in then grows case by case, which could become the longest step.
- **Real-time speed.** If the real CPU runs near 200 MHz, an interpreter may fall short of real time. Headless gate runs don't need real time; the virtual panel may need a block-translation cache later.
- **SX vs A hardware.** The emulator models what the SX image expects. It cannot prove that the SP-404A's board matches (ADR 0003 accepts this).
- **Roland licence.** Roland's download agreement forbids reverse engineering and modification (clause 3(a)). The project accepted this knowingly when the file was downloaded. Never commit or redistribute Roland's file or data derived from it (unpacked images, traces with code bytes, symbol files that embed code).
