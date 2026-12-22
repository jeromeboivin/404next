# WSP probe: measure the effects DSP on the SP-404A

**Goal:** learn what the WSP's instructions do by running our own small programs on the real chip and reading the
results back, so that the emulator can later run Roland's effect programs (`docs/hardware/wsp.md`). Statistics on
four firmwares located the instruction's fields and its four step formats; they can't say what each operation
computes. The chip can.

This is the method `giulioz/roland-dsps` used for the CSP: drive the chip from its host, feed it known values,
and read what comes out.

**Not a release.** The probe is a debug build, never shipped to owners.

**Inputs:** the extension loader (ADR 0004, ADR 0007) and the browser's file calls (`docs/firmware/card.md`);
1.07's WSP driver, named in `symbols/1.07.sym`; `docs/hardware/wsp.md`; the emulator; the owner's SP-404A.

## Decisions (2026-12-14)

As settled with the owner:

- **A separate debug file.** The probe is a probe-only extension file, built on request (`build.py --probe`, as
  `probe/BROWSER.BIN` next to the update file) from the same commit as the update file it runs with, so the
  loader accepts its magic. The owner copies it to the card as `/404NEXT/BROWSER.BIN` (the name the loader
  reads until 3.01's `404NEXT.BIN`) for a test session and puts the browser's back afterwards. FUNC + SUB PAD
  opens the probe instead of the browser. The released firmware doesn't change.
- **Experiments come from a card file.** The probe is a small interpreter. It reads `/404NEXT/PROBE.IN` (program
  steps to write, memory to preset, waits, what to read back) and writes `/404NEXT/PROBE.OUT`. A PC script makes
  the experiment files and decodes the results, so a new round of questions needs a card trip, not a new build.
- **Audio safety.**
  - The owner unplugs the outputs and headphones (or turns the volume to zero) for a run.
  - The probe touches only the effects core (core 1, registers at +0x200) and leaves core 0's mixer program alone.
  - It saves core 1's program and working RAM before the first experiment and writes them back at the end. A
    power cycle restores everything in any case, since nothing is kept.
  - 1.07 itself rewrites core 1's program and working RAM while it runs, with no stop or start around it, when an
    effect is switched (FX 2 to FX 5; FX 1 writes core 0's registers +0x04 and +0x12C). The probe writes the same way.
- **The first round covers four areas:** the memory map and the moving base; single-step operations; the external
  SDRAM and delay lines; and capture of the stream the WSP sends back.

## How the probe works

### The chip side

The probe drives the WSP's memories through Roland's own `CWSPDrv` methods, which mask interrupts around each
access, so 1.07's own writes can't come between an index and its data (driver objects 0x0CDA95C0 for core 0 and
0x0CDA95CC for core 1):

| Call | Address | Use |
|---|---|---|
| `wsp_write_step` / `wsp_read_step` | 0x0C0A46A8 / 0x0C0A4714 | program steps (indexes 0x1000–0x27FF) |
| `wsp_write_coef` | 0x0C0A4764 | a coefficient alone |
| `wsp_write_iram` / `wsp_read_iram` | 0x0C0A44CC / 0x0C0A4504 | 32-bit words: data memory 0x000–0x3FF, working RAM 0x3000–0x30BF, tables 0x4000–0x47FF |

Registers are read and written directly (`READREG`, `REG`). Session 1 reads only those 1.07 reads itself: +0x04
and +0x1E at power-on, and +0x34 (`wsp_read_reg_34`, 0x0C0A4A9C).

Capture swaps the block-end callback of DMA channel 0's stream object (0x0C179330, word 2) for a hook that copies
the buffer just filled (word 1, plus 1024 bytes if byte 0 is set, as 1.07's recording callback reads it) and then
calls 1.07's callback.

Send (from session 44) puts a hook in the audio interrupt's mixer pointer (0xFFF80F94), as the browser's preview
does: it calls 1.07's mixer, then writes its pattern over the whole block the CPU sends next (all 8 channels of
32 frames). `SEND 0`, the end of the experiments, or an error puts 1.07's mixer back.

### The experiment file

`PROBE.IN` is a list of fixed-size binary records that `scripts/wsp-probe.py` assembles from a readable text form.
The binary forms of both files are described at the top of `firmware/src/firmware/probe/probe.c`.

| Command | Effect |
|---|---|
| `MARK id` | labels what follows in the results |
| `STEP core n hw0 hw1 hw2` | writes a program step |
| `COEF core n v` | writes a coefficient alone |
| `CLEAR core first count` | writes steps as 0000 0000 0000, as 1.07 clears them at power-on |
| `MEM core index value` | writes a 32-bit word through the index register |
| `FILL core index count value` | writes the same word to a range |
| `REG core offset size value` | writes a register |
| `WAIT ms` | waits on the 100 ms tick |
| `SPIN loops` | a busy loop inside the tick, for sub-tick timing (at most 10⁷ loops) |
| `READMEM core from count` | reads words into the results |
| `READDIFF core from count value` | reads words, and keeps the index and value of those that differ from `value` |
| `READSTEP core from count` | reads steps back |
| `READREG core offset size count` | reads a register `count` times as fast as possible, for values that change per sample |
| `CAPTURE blocks` | copies the next blocks the WSP sends on DMA channel 0 (8 channels × 32 frames each) |
| `SEND pattern` | from the next block on, what the CPU sends the WSP: 0 what 1.07 mixes, 1 channel c (0–7) at (c + 1) × 0x0800 in every frame, 2 that plus the frame's number (0–31) |
| `RESTORE core` | writes back the program and working RAM saved at start |

Writes (`MEM`, `FILL`, `REG`, `STEP`, `COEF`, `CLEAR`, `RESTORE`) are refused on core 0 (`E03`).

`PROBE.OUT` holds the results as tagged records. The script decodes them into a table per experiment.

### Running a session

1. The owner copies the probe (as `BROWSER.BIN`) and a `PROBE.IN` to `/404NEXT/`, unplugs the outputs, powers on
   and presses FUNC + SUB PAD.
2. The display shows the experiment number while it runs, then `End` (or `E` and a code on an error).
3. The owner powers off, brings the card to the PC, and runs the script on `PROBE.OUT`.

## The first round of experiments

- **A. Memory map and moving base.**
  - Read +0x34 many times in a row and over several ticks: does it count samples?
  - With the stock effects off, then with each on, read data memory twice and compare.
  - Write a marker word at a data address with a test program that only stores or only reads, and watch where
    it shows up. This settles whether operand addresses are relative to a base that moves each sample.
  - Confirm that the CPU's data-memory index and the program's operand address are the same space.
- **B. Single-step operations.**
  - In an emptied stretch of core 1's program, run one test step at a time between steps that load known inputs
    (from preset data memory) and store results.
  - Sweep the first halfword's common values (about 60 cover most of 1.07's steps), bits 12–10 of the operands
    (read or store, and the rest), the scale bits and second-halfword bit 15.
  - Inputs include zero, small and large values of both signs, so that saturation and rounding show.
  - Chains of two or three steps show the pipeline: does a store write this step's result or the previous one's,
    as the XP's does?
- **C. External SDRAM and delays.**
  - Point a working-RAM word at a known SDRAM area, write a value through a test program, and read it back after
    a delay, to find which steps and fields reach the SDRAM and how the 24-bit pointers advance.
  - The Fantom-G and V-Synth GT test strings ("WSP PROGRAM DUMP", "WSP/SDRAM TEST") suggest Roland tested the same
    way. Their test code is a reference for the sequence, read on the PC only.
- **D. Output stream capture.**
  - Capture blocks from DMA channel 0 with a test program that writes known values to its outputs, to see which
    operand addresses feed which of the 8 channels, and to watch results sample by sample.

## Steps

- **P0. Emulator (done 2026-12-14).** The WSP stand-in keeps what is written through the index and data
  registers (program, data memory, working RAM, tables) and returns it when read, without running anything. The
  probe's file handling and calls then run in the emulator. Results can't be checked there, but crashes and bad
  accesses can.
- **P1. The probe skeleton (done 2026-12-14).** A `--probe` build in `build.py` producing the debug extension file
  (1.5 KB); FUNC + SUB PAD opens it; it reads `PROBE.IN`, runs `MARK`, `MEM`, `READMEM`, `REG`, `READREG` and
  `WAIT`, and writes `PROBE.OUT`. `crates/four0four-next-machine/tests/wsp_probe.rs` runs it in the emulator with
  a card holding an experiment file, and checks its errors.
- **P2. Program commands (done 2026-12-14).** `STEP`, `COEF`, `CLEAR`, `READSTEP`, `RESTORE`, `FILL`, `READDIFF`,
  `SPIN`, and the save at start and restore at the end.
- **P3. Capture (done 2026-12-14).** `CAPTURE`, taking blocks from 1.07's own stream callback rather than
  reprogramming the DMA. The emulator test feeds the line input and finds it, frame for frame, in the blocks.
- **P4. The PC script (done 2026-12-14).** `scripts/wsp-probe.py`: the text form, the assembler, the result
  decoder, and session 1's experiments. Later sessions' are written from each session's results.
- **P5. Session 1 on the SP-404A** with the owner ([checklist](wsp-probe-session-1.md)): set A, and a pilot of B
  (a cleared program, then single test steps of our own in each format). It runs to the end in the emulator.
  *Done 2026-12-15*: it ran to the end on the chip with no error; findings in `wsp.md` (On the chip: probe
  session 1), with what session 2 should try.
- **P6. Sessions 2 and later** for sets B, C and D, each designed from the previous results. Session 2
  ([checklist](wsp-probe-session-2.md), `scripts/wsp-probe.py session2`): the line input captured, the word width,
  the storing step, bits 12–10 and the ring. *Run 2026-12-15*, no error; findings in `wsp.md` (On the chip: probe
  session 2). Session 3 ([checklist](wsp-probe-session-3.md), `session3`): what the stores store, the ring's
  direction, the width and the ports below 0x200, and the failing accesses above 0x1FF. *Run 2026-12-15*, no error;
  findings in `wsp.md` (On the chip: probe session 3). Session 4 ([checklist](wsp-probe-session-4.md), `session4`):
  what sets the stored value, the ring's direction read while it grows, the banks' swap rate, and which bank the
  chip writes. *Run 2026-12-15*, no error; findings in `wsp.md` (On the chip: probe session 4). Session 5
  ([checklist](wsp-probe-session-5.md), `session5`): which reads load, bit 15, formats 01, 10 and 11, the other two
  stores, and the bank swaps in ring words. *Run 2026-12-15*, no error; findings in `wsp.md` (On the chip: probe
  session 5). Session 6 ([checklist](wsp-probe-session-6.md), `session6`): the first halfword's bits, format 01 with
  bit 15 clear, what sets the registers stores 2 and 3 write, and the CPU's side of the banks. *Run 2026-12-15*, no
  error; most parts missed (they rested on a wrong reading of bit 15), findings in `wsp.md` (On the chip: probe
  session 6). Session 7 ([checklist](wsp-probe-session-7.md), `session7`): session 6's questions again, each test
  opening with a bit 15 step. *Run 2026-12-15*, no error; findings in `wsp.md` (On the chip: probe session 7).
  Session 8 ([checklist](wsp-probe-session-8.md), `session8`): all sixteen values of bits 3–0, what bits 2 and 3
  follow, where format 11 sends a store, and what format 10 reads. *Run 2026-12-15*, no error; findings in `wsp.md`
  (On the chip: probe session 8). Session 9 ([checklist](wsp-probe-session-9.md), `session9`): format 11's target
  and condition, what format 10 writes, and how bits 3–0 = 4 and 12 scale. *Run 2026-12-15*, no error; findings in
  `wsp.md` (On the chip: probe session 9). Session 10 ([checklist](wsp-probe-session-10.md), `session10`): what
  makes format 11 skip and how far, what zeroed session 8's ring, and what sets K. *Run 2026-12-15*, no error;
  findings in `wsp.md` (On the chip: probe session 10). Then a study of 1.07's own programs (`wsp.md`, How 1.07's
  programs use the fields). Session 11 ([checklist](wsp-probe-session-11.md), `session11`): bits 6–4 = 7, format 10
  and 11 as 1.07 writes them, and the boot programs' last step. *Run 2026-12-15*, no error; findings in `wsp.md` (On
  the chip: probe session 11). Session 12 ([checklist](wsp-probe-session-12.md), `session12`): sums in stores 2 and
  3, format 11's skip count, and K against format 10. *Run 2026-12-15*, no error; findings in `wsp.md` (On the chip:
  probe session 12). Session 13 ([checklist](wsp-probe-session-13.md), `session13`): store 3's register, and format
  11 against the word and its address. *Run 2026-12-15*, no error; findings in `wsp.md` (On the chip: probe session
  13). Session 14 ([checklist](wsp-probe-session-14.md), `session14`): format 11's jump condition, and the second
  and third registers from a known start. *Run 2026-12-15*, no error; findings in `wsp.md` (On the chip: probe
  session 14). Session 15 ([checklist](wsp-probe-session-15.md), `session15`): the jump's sense bit, its condition
  over time, and the word bits 6–4 = 6 take. *Run 2026-12-15*, no error; findings in `wsp.md` (On the chip: probe
  session 15). Session 16 ([checklist](wsp-probe-session-16.md), `session16`): format 11's condition as a timeline,
  idle and after 1.07's program, and bits 6–4 = 1 to 5. *Run 2026-12-15*, no error; findings in `wsp.md` (On the
  chip: probe session 16). Session 17 ([checklist](wsp-probe-session-17.md), `session17`): format 11's condition
  bits and low nibble against the result and the held word, and which kind writes the third register. *Run
  2026-12-15*, no error; findings in `wsp.md` (On the chip: probe session 17). Session 18
  ([checklist](wsp-probe-session-18.md), `session18`): what format 11's condition codes test, the held word or the
  second register. *Run 2026-12-15*, no error; findings in `wsp.md` (On the chip: probe session 18). Session 19
  ([checklist](wsp-probe-session-19.md), `session19`): format 11's lag, what its bits write, and codes 4 and 5. *Run
  2026-12-15*, no error; findings in `wsp.md` (On the chip: probe session 19). Session 20
  ([checklist](wsp-probe-session-20.md), `session20`): format 11's arithmetic and its carry. *Run 2026-12-15*, no
  error; findings in `wsp.md` (On the chip: probe session 20). Session 21 ([checklist](wsp-probe-session-21.md),
  `session21`): format 10 as a hidden-register write (after Roland's CSP), 0x3C0–0x3FF as a program sees it, and
  format 11's bit 8 with the result and the third register. *Run 2026-12-15*, no error; findings in `wsp.md` (On
  the chip: probe session 21). Session 22 ([checklist](wsp-probe-session-22.md), `session22`): session 21's
  open ends: format 10 at 0x008 read directly, 1.07's format 10 pair with the ring watched, the third register
  around format 11 writers, and bits 3–0 = 12 and 8. *Run 2026-12-15*, no error; findings in `wsp.md` (On the
  chip: probe session 22). Session 23 ([checklist](wsp-probe-session-23.md), `session23`), for the
  [WSP run milestone](wsp-run-milestone.md): the fields Filter+Drive uses that no session measured (kinds 5–7, bits
  1–0, format 00's bits 7, 8, 9, 12, K, code 6). *Run 2026-12-15*, no error; findings in `wsp.md` (On the chip:
  probe session 23). Session 24 ([checklist](wsp-probe-session-24.md), `session24`): the core model's last three
  guesses for Filter+Drive: which data word R is, kinds 5–7 against the working RAM (most of Filter+Drive's point
  at 0x0C0–0x0FF), and code 6 after the second register's sum saturates. *Run 2026-12-15*, no error; findings in `wsp.md` (On
  the chip: probe session 24). Session 25 ([checklist](wsp-probe-session-25.md), `session25`): which word the R and
  B latches take, and first-halfword bit 10. *Run 2026-12-15*, no error; findings in `wsp.md` (On the chip: probe
  session 25). Session 26 ([checklist](wsp-probe-session-26.md), `session26`): values 3, 6 and 7 of bits 10–8 with
  R, B and C apart, and where kind 7's change to R comes from, with the ring holding a ramp the program writes. *Run
  2026-12-16*, no error; findings in `wsp.md` (On the chip: probe session 26). Session 27 ([checklist](wsp-probe-session-27.md),
  `session27`): which half of C bits 1–0 take, by mode and input, and bits 1–0 = 2 with bit 15. *Run 2026-12-16*, no
  error; findings in `wsp.md` (On the chip: probe session 27). Session 28 ([checklist](wsp-probe-session-28.md), `session28`): the step forms
  1.07's Isolator leans on that no session measured (bits 6–4 = 1 with an addend; bits 1–0 = 3 with bit 15; 1 with
  bit 15 at ×4 with a register write). Run 2026-12-16: all 7 marks, no error; findings in `wsp.md` (1.07's
  Isolator on the core model).
  Session 29 ([checklist](wsp-probe-session-29.md), `session29`): format 01's second operand, and the delay
  memory's ports at 0x308–0x30F with Delay's working-RAM table. Run 2026-12-16: all 21 marks, no error;
  findings in `wsp.md` (On the chip: probe session 29).
  Session 30 ([checklist](wsp-probe-session-30.md), `session30`), with DELAY on: how 1.07 moves Delay's taps as
  TIME turns; a latch beside a load; where 0x309–0x30B come back. Run 2026-12-16: all 17 marks, no error, but
  DELAY was off, so the watch (marks 1–6) read nothing; findings in `wsp.md` (On the chip: probe session 30).
  Session 31 ([checklist](wsp-probe-session-31.md), `session31`): the watch again, with DELAY on. Run 2026-12-16: all
  9 marks, no error; nothing moved while the probe ran, but TIME had set the taps 4132 samples behind; findings in
  `wsp.md` (On the chip: probe session 31).
  Session 32 ([checklist](wsp-probe-session-32.md), `session32`), with DJFX LOOPER on: the Looper's read request,
  and format 01 with both operands in the ring. Run 2026-12-17: all 15 marks, no error; the request reads two
  neighbouring words and the fraction, 7 and 8 samples back for 0x308's word + 2, but not with two kind-0 steps
  just before it; ring operands each take their own word; findings in `wsp.md` (On the chip: probe session 32).
  Session 33 ([checklist](wsp-probe-session-33.md), `session33`): format 01 steps that write a register, and format
  11 with an addend, as Voice Trans has them. Run 2026-12-17: all 17 marks, no error; every register as the model
  predicted; findings in `wsp.md` (On the chip: probe session 33).
  Session 34 ([checklist](wsp-probe-session-34.md), `session34`), with VOICE TRANS on: 1.07's program run on the
  chip with our steps copying its counter, length and phases out. Run 2026-12-17: all 6 marks, no error; the counter
  saturates as on the model, but the length wraps (bit 13) and the phases move; findings in `wsp.md` (On the chip:
  probe session 34).
  Session 35 ([checklist](wsp-probe-session-35.md), `session35`), with DJFX LOOPER on: the guesses left in 1.07's
  five effects on the model, each form with our own words (read requests, Delay's write ports, bit 13, format 10
  0x9100, low-half products, Voice Trans's step 262). Run 2026-12-17: all 27 marks, no error; 26 as the model
  predicted. Format 10 with code 9 didn't write after a write to the third register: conditions test the last
  register write. Findings in `wsp.md` (On the chip: probe session 35).
  Session 36 ([checklist](wsp-probe-session-36.md), `session36`), with VOICE TRANS on: the loop through Voice
  Trans's step 262 (stored at ring 0x04B, read back the next sample as 0x04C), forced on the chip to 0, a negative
  and a positive value, each watched for 1 s after. Run 2026-12-18: all 10 marks, no error; 0 stayed 0 and a
  positive value went back to 0x00300000, as on the model. The negative value wasn't really tried (written in one
  bank only). Findings in `wsp.md` (On the chip: probe session 36).
  Session 37 ([checklist](wsp-probe-session-37.md), `session37`), no effect on: how a product drops its low bits
  (the scale before or after the shift, rounding or not), with products that fall between two integers. Run
  2026-12-18: all 12 marks, no error; the scale applies before the shift, which rounds down. Findings in `wsp.md`
  (On the chip: probe session 37).
  Session 38 ([checklist](wsp-probe-session-38.md), `session38`), no effect on: products with C's low half at
  scales ×1 to ×16, in the forms Isolator uses, to see whether they also scale before the shift. Run 2026-12-18:
  all 11 marks, no error; they scale first, and C's lowest 8 bits take no part. Findings in `wsp.md` (On the chip:
  probe session 38).
  Session 39 ([checklist](wsp-probe-session-39.md), `session39`), no effect on, nothing written: Filter+Drive's
  output words with silence in, against the model's steady offset (0x0044A360, 0x0044A358). Run 2026-12-18: all
  4 marks, no error; the chip's values were 0x0044A370 and 0x0044A358, so the offset is the chip's own. Findings in
  `wsp.md` (On the chip: probe session 39).
  Session 40 ([checklist](wsp-probe-session-40.md), `session40`), no effect on, core 0 only read: what a program
  load from the 16-bit area (0x380–0x3BF) gets, where core 0 loads C 18 times a sample, and whether 1.07's
  register pair (+0x04, +0x12C) writes there. Run 2026-12-18: all 7 marks, no error; a load gets the halfword in
  the top half, a C load from the area in format 01 takes its own word, and the pair is the area's index and
  value. Findings in `wsp.md` (On the chip: probe session 40).
  Session 41 ([checklist](wsp-probe-session-41.md), `session41`), no effect on: core 0's three format 10 forms the
  probe hasn't measured (0x8200, 0x8400, 0x9060), each with its condition holding and not. Run 2026-12-18: all 8
  marks, no error, every word as the model had it; format 10's address bits 9–4 don't jump. Findings in `wsp.md`
  (On the chip: probe session 41).
  Session 42 ([checklist](wsp-probe-session-42.md), `session42`), no effect on: core 0's five format 01 forms with
  a register write the probe hasn't measured (0x4073, 0x4079, 0x407B, 0x417B, 0x4600), as core 0 uses them. Run
  2026-12-18: all 8 marks, no error, every word as the model had it. Findings in `wsp.md` (On the chip: probe
  session 42).
  Session 43 ([checklist](wsp-probe-session-43.md), `session43`), no effect on: core 1 stores markers that name
  their own address at core 0's input words, its other words and 0x3E0–0x3E7, and both cores' words and the blocks
  the WSP sends the CPU are read. Run 2026-12-18: all 6 marks, no error. 0x200–0x23F is a ring of 64 words the two
  cores share, moving with the base; 0x3E0 up reaches nothing the CPU reads. Findings in `wsp.md` (On the chip:
  probe session 43).
  Session 44 ([checklist](wsp-probe-session-44.md), `session44`), no effect on: the new `SEND` writes a known value
  on each of the 8 channels the CPU sends (then that plus the frame's number), while our program on core 1 copies
  0x3E0–0x3FF where the CPU can read them, and core 0's ring and the blocks the WSP sends back are read. Run
  2026-12-18: all 5 marks, no error. The pattern reached core 0 (its ring, and the way back to the CPU through a
  high-pass near 1 Hz); core 1 read 0 at 0x3E0–0x3FF throughout. Findings in `wsp.md` (On the chip: probe session
  44).
  Session 45 ([checklist](wsp-probe-session-45.md), `session45`), no effect on: the ten format 01 forms with a
  register write that 1.07's MFX use and the probe hadn't measured, each as session 42 measured core 0's. Run
  2026-12-18: all 13 marks, no error, every word as the model had it. Findings in `wsp.md` (On the chip: probe
  session 45).
  Session 46 ([checklist](wsp-probe-session-46.md), `session46`), no effect on: C's low half with inputs other
  than X, bits 1–0 = 2 with the second register's input and no bit 15, and format 10 conditions right after a write
  to the third register, as MFX 2, 16 and 19 use them. Run 2026-12-18: all 16 marks, no error. The low half and
  the conditions as the model had them; the second-register input with bits 1–0 = 2 and no bit 15 is the third
  register × 0.125. Findings in `wsp.md` (On the chip: probe session 46).
  Session 47 ([checklist](wsp-probe-session-47.md), `session47`), DJFX LOOPER on: read requests at the ten ports
  MFX 20 and 21 use, format 11 0xC200 (MFX 11), and the third register × 0.125 with the third negative (MFX 16).
  Run 2026-12-18: all 17 marks, no error. Every port read as 0x20A; a request reads only in its own sample (the
  model had kept it); 0xC200 and the signed product as the model had them. Findings in `wsp.md` (On the chip: probe
  session 47).
  Session 48 ([checklist](wsp-probe-session-48.md), `session48`), the knobs fully right: the probe presses the
  keys (KEY, new) to choose 15 effects and resample a test sound (`sound48`) through each onto its own pad, for
  `scripts/compare-resamples.py` to compare with the same session on the core model. Run 2026-12-19: all 16 marks,
  no error, every pad resampled. EQUALIZER, ISOLATOR and SUBSONIC match the model to the last bits; three are
  silent on the model (PITCH, COMP, DJFX LOOPER). Findings in `wsp.md` (On the chip: probe session 48).
  Afterwards, from 1.07's tables: core 1 has two places for an effect, each with its own delay table and ports, and
  a table's control word says which ports read; with both on the model, the three sound and 8 of the 15 effects
  match the chip within 0.5 dB part by part. To measure: the second place's table and ports, and whether the delay
  memory is cleared when the effect changes.
  Session 49 ([checklist](wsp-probe-session-49.md), `session49`): part 1 repeats session 48's LOOPER-then-TAPE
  ECHO steps and reads the delay ports while nothing plays; part 2, our own programs: tables at 0x3014 and 0x3050,
  the control word's read start, read requests at 0x232 and 0x247, Reverb's form of control word, and a table
  cleared and set again. The probe now writes core 1 back from its background task (in the UI task, where a
  session with KEYs runs, 1.07 stopped in the emulator). Run 2026-12-19: all 12 marks, no error. The second place
  as the model had it (a table at 0x3050, ports and requests 0x28 higher); a request reads with either table; a
  table word's bit 21 says write, not the control word's low byte; Tape Echo after the Looper read 0, but the two
  didn't share a table this time; the table-clearing test read nothing (its words had bit 21 set). Findings in
  `wsp.md` (On the chip: probe session 49). Reverb's tail followed without a session, from 1.07's tables and
  session 48's recording (`wsp.md`, 1.07's Reverb on the model): 9 of the 15 now match within 0.5 dB. Then the
  plain sound (`wsp.md`, The plain sound and Filter+Drive on the model): 10 of the 15, FILTER+DRIVE close.
  Session 50 ([checklist](wsp-probe-session-50.md), `session50`): the 15 MFX never compared and five off ones
  resampled as in session 48, the probe turning the knobs after each choice with its new KNOB command (1.07's
  knob-scan report, knob 0-2 and a position 0-127). Run 2026-12-19: all 22 marks, no error. The working RAM the
  same word for word on both sides after every choice; the knobs change COMP, VOICE TRANS, DISTORTION and PITCH on
  the chip and on the model alike. Of the 15 MFX, C.CANCELER, RING MOD, FUZZ and OVERDRIVE match within 0.3 to
  2.5 dB; the modulation effects, WAH, VINYL SIM, the pitch shifters' high bands and COMP are off; BPM LOOPER was
  silent on both. Findings in `wsp.md` (On the chip: probe session 50).
  Session 51 ([checklist](wsp-probe-session-51.md), `session51`): COMP's curve from a 440 Hz staircase (−60 to 0
  dBFS) resampled through it, then single steps of our own: bits 10–8 = 4 to 7 with negative registers (the
  magnitude), and the forms COMP's detector and gain use, with their inputs' signs changed. Run 2026-12-20: all 46
  marks, no error; every single step as the model has it; COMP 2.0–2.3 dB loud above its knee on the model, which
  the detector's level parameter × 1.32 accounts for. Findings in `wsp.md` (On the chip: probe session 51).
  Session 52 ([checklist](wsp-probe-session-52.md), `session52`): core 1's program, data and working RAM read after
  each effect still off on the model is chosen and the knobs turned, with C.CANCELER as a control. Run 2026-12-20:
  all 12 marks, no error; programs and working RAM the same on both sides for all 11. The level-dependent effects'
  gaps come from the send: core 1 gets the bus × 4/3, its output comes back × 3/4. Findings in `wsp.md` (On the
  chip: probe session 52, and the send's gain).
  Session 53 ([checklist](wsp-probe-session-53.md), `session53`): an observer of our own after 1.07's program,
  where its pass end was, copies the ring words PHASER, FLANGER and VINYL SIM store each sample to where the host
  reads them in one piece; compared with the same observer on the model. Run 2026-12-21: all 5 marks, no error.
  Two words of PHASER's carry what the ring held when it started. Its other differences came from the observer
  itself, which made the pass longer than a sample holds (session 54). Findings in `wsp.md` (On the chip: probe
  session 53).
  Session 54 ([checklist](wsp-probe-session-54.md), `session54`): test programs of our own after 1.07's program
  for the product forms session 53 pointed at, and steps emptied in 1.07's PHASER, FLANGER and VINYL SIM one at a
  time, under a shorter observer. Run 2026-12-21: all 21 marks, no error. The test programs agree with the model
  to the bit. A pass of 1177 steps doesn't fit in a sample, 1105 does. The second register's input without bit 15
  squares it, and a negated result takes the bits its product shifted off. Findings in `wsp.md` (On the chip:
  probe session 54).
  Session 55 ([checklist](wsp-probe-session-55.md), `session55`): VINYL SIM's signal path again, while pad A1
  plays a tone, under observers of three steps a word that end the pass by step 1105. Run 2026-12-21: all 6 marks,
  no error. Format 10 makes a product too when bits 1–0 ask for one, which was VINYL SIM's +1.5 dB (On the chip:
  probe session 55).
  `wsp.md` records what holds. The decode table they
  build is the input to the next milestone: running Roland's programs in the emulator.

**Size.** The probe is 2.8 KB in the 16 KB extension RAM, which it has to itself since it replaces the normal
file; it asks Roland's heap for up to 282 KB for the experiments, the saved program and the results. The script is
about 250 lines of Python. P0 to P4 come before any hardware session.

## What can go wrong

- **Loud output** if the outputs are left connected: see the safety rule above.
- **A stuck WSP or CPU** from a bad program or register write. A power cycle clears it. The probe never writes
  flash, and the card updater still runs first at power-on, so a bad probe file can't brick the unit.
- **Timing.** The probe works from the 100 ms tick. Per-sample behaviour is measured with `READREG` bursts and
  `CAPTURE`, not with waits. Long busy-waits inside the tick may upset 1.07's own tasks, so they stay short.
- **Unknown control.** There is no known way to stop or single-step a core. Experiments rely on the program
  running every sample with constant inputs, so results settle, and on reads repeated over time to tell
  accumulation from steady state.

## Data rules

- Experiments are our own programs, and their results are measurements of the chip: both can be committed.
- An experiment that copies steps from 1.07 (for example, to run one of Roland's effects with known inputs) reads
  them from the owner's update file at run time and is never committed, under the same rule as the rest of the
  repository's Roland data.
- The other firmwares' WSP test code is read on the PC only, like 1.07.
