# WSP: the audio DSP

This page covers what the emulator models of the SP-404SX/A's audio path (milestone step E9), and the evidence
for each part. The WSP is Roland's mixing and effects DSP on CS4. The audio converters sit behind it.

Code:
- `crates/four0four-next-machine/src/wsp.rs`: the DSP stand-in;
- `wav.rs`: WAV files;
- `crates/four0four-next-emu/src/audio_out.rs`: host audio.

Addresses are in the 1.07 image, and `symbols/1.07.sym` names them.

## The chip

Roland's *SP-404SX Service Notes* (Sep. 2009, last revised Apr. 2017), page 20, the block diagram (the parts list
gives no main board ICs, and the 2017 revision removed the main board's circuit diagrams):

- **IC18: WSP**, with no part number or maker given. No datasheet, instruction set or register map is public:
  what this page says of its registers comes from what 1.07 does.
- **Wired to the CPU** on chip select XCS4 and the 16-bit data bus, with DREQ0/1 and DACK0/1 (DMA channels 0 and
  1, which carry the blocks), and SYNC, XWSPWAIT (a wait line) and XWSPINT (an interrupt line). The bus clock
  (BUSCK) goes to it too.
- **Its own memory**: IC19, an 8 MB SDRAM, on a bus marked 14-bit, probably the effects' delay buffers. The CPU
  doesn't see it.
- **Its own clock**: crystal X2 at 16.9344 MHz, 384 × 44.1 kHz. The audio clock is the WSP's, not the CPU's.
- **Its own core supply**: 1.5 V from IC26, an LDO (UPD120N15).
- **The converters**: IC13, an AKM AK4556 codec, between the WSP and the analog stages.

The original SP-404 (2005) had another DSP: its service notes list IC10 as "TC220CCA0AF-B01(MR3)". The SX's
notes give no marking for IC18.

## What 1.07 does with it

1.07 uses the WSP at 0x30000000, the uncached view of CS4 (0x10000000).
It has two cores, with their registers at +0x000 and +0x200.

- **Uploads.** At power-on, 1.07 writes the programs and tables through an index at +0x0C and data at +0x08
  (32-bit) or +0x0A (16-bit). The emulator keeps what is written and returns it when read (below), and with
  effects on it runs both programs on the core model.
- **Busy flag.** After starting an operation, 1.07 writes 0x0400 to +0x1E (or +0x21E). It then polls until the
  register reads 0, giving up after 1,000 passes (0x0C0EED6C).
- **Rate.** Register +0x7E sets the frame rate:

  | Value | Rate |
  |---|---|
  | 0x543F | 44.1 kHz (the value 1.07 writes) |
  | 0x743F | 48 kHz |
  | 0x741F | 96 kHz |

  Bit 13 selects the 48 kHz family, and clearing bit 5 doubles the rate.
- **Interface word.** 1.07 writes the interface word at 0x1800–0x1817 (`wsp_control_write` and its
  neighbours). Read as a 32-bit word, bit 29 lets the WSP request DMA channel 0 (WSP → CPU), and bit 30 DMA
  channel 1 (CPU → WSP). 1.07 writes 0xCF2E0000, 0x8F2E0000, 0xAF2E0000 and 0xEF2E0000.
- **Streams.** DMA channels 0 and 1 each move one 16-byte unit per WSP request, 32 units to a 512-byte block,
  with an interrupt at the end of each block (`docs/hardware/soc.md`).
  - Channel 0 reads 0x30003000 into on-chip RAM, at 0xFFF8113C and 0xFFF8153C in turn.
  - Channel 1 writes 0xFFF8193C and 0xFFF81D3C in turn to 0x30002400.
  - The DMA end handlers (`dma0_end`, `dma1_end`) hand each block to a callback through the stream objects
    (`stream_from_wsp`, `stream_to_wsp`).
  - The audio task (`audio_task`) restarts a stream that has stalled (`audio_watchdog`).
- **Blocks.** A block holds 8 channels of 32 big-endian 16-bit samples, one channel after another.
  - To the WSP: four stereo buses, on channels 0/1, 4/5, 2/3 and 6/7. Each voice goes on one bus.
  - From the WSP: channels 0/1 carry what 1.07 records when sampling.
- **Mixer.** Channel 1's callback (`audio_out_block`) calls the mixer (`mixer`, at 0x0C093000) with the
  buffer and 32 frames. The mixer adds up 12 voices, each as sample × level × gain >> 17.
  - At level 127 with no effects, that is (s × 127) >> 10: 1.07 leaves headroom for 12 voices.
  - A voice fades in and out over its first and last samples (fewer than 128 frames each way).
- **Recording.** Channel 0's callback (`sampling_block`) copies channels 0/1 into the recording buffer
  (`sampling_copy_stereo`) while sampling.

## The model

- **Frame clock.** The clock starts when 1.07 writes the rate. Frame k falls at machine time
  k × 200 MHz / rate.
  - Each frame raises DREQ on each enabled channel.
  - It plays one output frame and takes one line input frame.
- **Mix, with effects off.** When the last byte of a block arrives at 0x2400, the stand-in adds up the four buses and multiplies
  the sum by 8 (`OUTPUT_GAIN`), saturating at 16 bits. The result is queued for output.
  - With the gain of 8, one voice at level 127 comes out at about its sample's own level: (s × 127 >> 10) × 8.
  - The real output gain is not known.
- **Mix, with effects on** (`wsp_effects.rs`; on in `play`, `debug` and `run`, off with `--no-effects` and in
  tests unless switched on). 1.07's own two programs run on the core model, on a thread of their own: core 0's, the
  mixer, and core 1's, the effect that is on. No level or word of the mix is ours but the output gain.
  - Core 0 finds the block's eight channels at 0x3F0–0x3F7 and the line input at 0x2C2/0x2C3. It stores what the
    converters play at 0x2C4/0x2C5 and what the CPU gets back at 0x3E0/0x3E1 (24 bits): the line input, or the mix
    while resampling ("Core 0, the mixer, in the emulator").
  - The two cores share the ring at 0x200, as on the chip: core 0's sends and returns are its own.
  - The model starts from the cores' memories, and every later CPU write is passed on in order with the blocks. The
    CPU's reads of data words come from the model.
  - The mix comes out one block (32 frames) later, so the thread works while the CPU makes the next block.
  - The output gain is 8 × 32/43, as core 0 scales the buses by 43/32: a voice at level 127 comes out at about its
    sample's own level, as with effects off.
  - The line input is heard when EXT SOURCE is on, as core 0 lets it through; with effects off it never is.
  - Checked against the chip's own resamples of all 29 effects (sessions 48 and 50): the dry one is the same bit for
    bit. The same section has the table.
  - The mixer meets no counted guess on the model, nor do the effects (session 47); the short programs 1.07 runs in
    the first half second after power-on do, in silence.
  - When the queue is empty after audio has started, the frame is silent and counts as a dropout.
- **Line input.** Frames from the host wait in a queue, which can start at a given machine time. They come back
  in the next block read from 0x3000, on channels 0/1. The other channels read 0.
- **Resample routing** (with effects off; with effects on, core 0's program does it). 1.07 chooses what it records by rewriting words of the WSP's program: an index write at
  +0x0C, then three 16-bit data writes at +0x0A. Some of these writes change one field: 1.07 reads the step back
  first, so what it writes depends on what the WSP returns.
  - With the program kept (below), starting a recording writes 0008 9065 1550 to the step at 0x19DC and ending it
    0008 B065 4000, for resampling and line-in sampling alike. Line-in sampling first sets the coefficient at
    0x1007 (the step at 0x1004) to the input level, 0x0020 by default; resampling leaves it at 0xFFE0, its value
    from power-on. No other write differs between the two.
  - So while the step at 0x19DC has scale bits 0 and that coefficient is 0xFFE0, the stand-in returns the frames
    it plays, at the output gain, in place of the line input.
  - Before the memories were kept, the read-backs returned the last halfword written, and the step at 0x19DC
    seemed to hold 0x9F00 for resampling and the input level for line-in sampling.
  - The routine that chooses is 1.07's 0x0C0AAED4(4, v): v 0 for the input, 1 for line-in sampling, 2 for what is played. 0x0C0A9E5C(1) tells
    whether an effect is on. The drums' render through an effect calls both (`firmware/src/firmware/drums/capture.h`): in the emulator only so far.

  Evidence: the trace of both flows on 1.07, and the owner's resample on the SP-404A,
  whose clean tones came out at 1999 of 2000 (the stand-in's gain gives about 1985).
- **Busy flags** read 0 at once. The rate register reads back what was written.
- **Determinism.** The WSP's events are on the machine clock like any other device's. Headless runs with audio
  are as reproducible as before, and the trace hash covers them.
- **Memories (for the probe, `docs/plans/wsp-probe-milestone.md`).** Each core's index and data registers
  reach a memory that keeps what is written. A 32-bit access reads or writes the word at the index; a 16-bit
  access reads or writes one halfword at the index and steps it by one, so a step's three halfwords go to 0x1000
  + 4n, +1 and +2, and the coefficient written alone at +3 is the third. The 32-bit and 16-bit memories are kept
  apart outside the program. These are guesses that only read back what 1.07 wrote; the probe will check them.
- **The rest stays a stand-in**: the other registers and, with effects off, the effects (a resample records the
  mix dry) and the input gain that CTRL 3 sets. The report lists the stand-in accesses as before.

## Host side

- **WAV.** `wav::read` takes 8-, 16- and 24-bit PCM, mono or stereo, including WAVE_FORMAT_EXTENSIBLE.
  `wav::write` writes 16-bit PCM.
- **`run`.**
  - `--line-in <file.wav>` plays a 44.1 kHz file into the line input, from `--line-in-at` (3500 ms by
    default).
  - `--audio-out <file.wav>` writes everything played.
  - The report gains a WSP line: frames, blocks each way, dropouts, line input frames.
- **`debug`.** The debugger takes the same options and plays the output on the host's default device through
  cpal.
  - The sound is resampled to the device's rate by linear interpolation, with at most 0.25 s of latency.
  - The window paces the machine by the wall clock and shows the speed. Below real time, the sound has gaps.
  - The MIDI port moved to midir 0.11, so that midir and cpal 0.18 link the same ALSA library.

## Findings

These were found while writing the tests.

- **Import.** The stock import puts every file in /ROLAND/IMPORT on successive pads, starting with the pad
  chosen. A second import with an empty folder stays on its page.
- **Recordings.** 1.07 turns GATE and LOOP on for what it records, so the pad plays only while held. It wrote
  the recording as `C0000001.WAV` on a card the SP-404 formatted.

## The DSP's memory (investigation, not modelled)

What 1.07's writes through the index (+0x0C) and data (+0x0A 16-bit, +0x08 32-bit) registers show, traced in the
emulator on 1.07 at power-on and while effects are switched and their knobs turned. Each data write advances the
index by one. The two cores have the same layout. No values from 1.07 are recorded here.

- **Program: indexes 0x1000–0x27FF, 1536 slots of four.** 1.07 fills three halfwords of each slot (slot+0 to
  slot+2) and writes slot+3 alone. The third halfword is a coefficient: a knob's new value, written at slot+3, is
  what the upload put in slot+2 for the same knob position. So slot+3 probably updates the coefficient alone,
  perhaps through a ramp. That leaves a 32-bit instruction and a 16-bit coefficient per step, which is the XP's
  layout (a 28-bit instruction paired with a 16-bit coefficient; `giulioz/roland-dsps`, as indexed by DeepWiki).
- **The second instruction halfword ends in a memory address.** Its low byte varies like an operand address, and
  in a block of code repeated four times it steps by one each time. Filter+Drive's addresses are 0xC0–0xD8. The XP
  addresses its ramped working RAM (IRAM3) at 0xC0–0xFF.
- **Working RAM: indexes 0x3000–0x30BF, 192 words of 32 bits** (written at +0x08). That is the XP's three blocks
  of 64 × 32-bit working RAM.
- **Indexes 0x4000–0x47FF: 2048 halfwords,** written once at power-on. Not identified (tables?).
- **Speed.** 1536 steps a sample at 44.1 kHz is 4 × 384 × 44.1 kHz: four times the WSP's 16.9344 MHz crystal,
  one step a cycle. This is only arithmetic: nothing shows that every slot runs each sample.
- **Effects.** FX 1's program (Filter+Drive) is in core 1 from power-on, and switching it on writes only a few
  control registers (+0x004, +0x12C). FX 2 to FX 5 upload their own program into core 1 when switched on, about
  1,750 slots each.
- **Knobs write coefficients, not code.** With Filter+Drive: CTRL 1 (cutoff) rewrites one coefficient, rising
  non-linearly over its travel; CTRL 2 (resonance) two, one going from −1.0 toward 0 in Q15, like a filter's
  damping term, and one falling like a gain compensation; CTRL 3 (drive) three, two rising (input gains) and one
  falling (output level). Moving a knob quickly gives two writes a step, as if 1.07 smooths it.
- **Writes 1.07 repeats.** Core 0's coefficients at 0x1A6B, 0x1A87, 0x1ABB and 0x1ADB are rewritten all the
  time, alternating between two values. The resample routing word at 0x19DC (above) is one of core 0's slots, and
  the 0x1007 and 0x19F7 writes are coefficient updates of slots 0x1004 and 0x19F4.

- **Program shape.** Each effect is 160–350 non-empty steps. All five share a frame at 0x1000–0x1030 and
  0x209C–0x20C4; each effect's own code lies between 0x1034 and 0x1964. Filter+Drive runs its left and right
  channels as two copies of the same code, their per-channel operands four addresses apart.
- **A multiplier bit?** Over the five effects and core 0's program (1,151 distinct instructions), bit 15 of the
  second halfword goes with a non-zero coefficient in 81% of the steps that set it, and the coefficient is 0 in
  88% of those that don't.
- **No load/store field found.** No single field of one or two bits in the 32-bit instruction splits operands into
  writes and reads that match up (every program reading what it writes), whether exactly or one address apart:
  the best splits barely beat random ones. Operand addresses may be relative to a base that moves each sample,
  or stores implicit in the pipeline (the XP stores the previous step's result), which dataflow alone can't
  show.
- **One knob switches.** FX 3's CTRL 1 flips between two states: it writes the same two 32-bit values to one of
  two pairs of working-RAM words, and changes the sign of two coefficients.

### What 1.07's driver shows

The driver's methods (`CWSPDrv`, vtable 0x0C113950; named in `symbols/1.07.sym` as `wsp_*`) write steps,
coefficients and working RAM, and some of them change one field of a step: they read the step back, mask and
write it again. Their masks are the first fields known for certain.

- **Programs are tables.** Each effect's program is a table in the 1.07 image, written eight steps a call. Before
  the first program, 1.07 clears every step with one constant word. The step reads back through the data
  register, so the WSP's program memory is readable.
- **Second halfword**: bits 9–0 are an operand address (`wsp_set_operand`). Bits 14–13 scale the coefficient:
  `wsp_set_coef_scale` takes a scale of 0, 1, 2 or 4 and stores 0, 1, 2 or 3, the XP's coefficient shift table
  ×1/×2/×4/×16 moved from the coefficient into the instruction. Bit 15 seems to select the multiply by the
  coefficient (see above: of the steps with it set, 80% have a non-zero coefficient; of those without, 85% have 0);
  on the chip, a step writes its product only with bit 15 set (session 6, below). Bits 12–10 would then be an
  operation, eight values, not identified.
- **Third halfword**: a coefficient, written alone at step + 3 (`wsp_write_coef`). Some steps use it otherwise:
  the driver also sets its bits 15–13 alone (`wsp_set_coef_top`) and its bits 9–0 alone (`wsp_set_coef_low`), a
  second address.
- **The routing step at 0x19DC** changes the coefficient and its scale, not the operation: a coefficient of about
  1/6 at scale ×1 while recording (resampling or line-in sampling), and 0.5 at scale ×2 (1.0) otherwise (reading
  coefficients as Q15).
- **Working RAM holds 24-bit data and external RAM addresses.** One method writes a value shifted left by 8 (24-bit
  data in the top of the word). Another changes only bits 20–0 of a word (`wsp_set_iram_addr`): 2^21 words of 4
  bytes is the WSP's 8 MB SDRAM, so these are delay-line pointers. FX 3's switch moves between two of them.
- **More registers.** 1.07 keeps a 10-bit value and a flag in bit 10 from what +0x34 reads back, perhaps the moving
  base of the operand addresses; on the chip it read 0 throughout session 1 (below). +0x04 takes an index (n −
  0x380) and +0x12C a 32-bit value (two 16-bit halves) for it: this is what switching FX 1 on writes.
- **The first halfword is never changed by the driver.** The relocated copies below show that it holds no
  address.

### Operand addresses

- **The data memory is at indexes 0x000–0x3FF, readable by the CPU:** 32 bits wide up to 0x37F, then 64
  halfwords and 64 words that read as 0 (session 1, below; to a program, 0x3C0–0x3DF hold constants: session 21).
  1.07 reads indexes
  0x240–0x243 regularly through +0x08 (`wsp_read_iram`), and those are operand addresses only core 0's program
  uses.
- **How the programs share it.** Every effect uses the same handful of addresses (0x006, 0x00D, 0x00E, 0x020,
  0x0C0, 0x160–0x163, 0x203, 0x224, 0x226, 0x248, 0x300–0x302, 0x3D6, 0x3F1): the I/O and control locations. The
  frame common to all effects moves 0x020, 0x0C0 and 0x160 to 0x300, 0x301 and 0x302. Beyond these, FX 1, 3 and
  4 work in 0x0C0–0x11F and FX 2 and 5 in 0x020–0x09F. Core 0's program (the mixer) uses both areas, and alone
  0x0A0–0x0BF, 0x120–0x15F and most addresses above 0x200, so the cores share the memory or mirror it. (Session
  43: they share 0x200–0x23F, a ring of 64 words.)
- **Filter+Drive, read with these fields.** Its cutoff coefficient multiplies at scale ×2 (so 0x4000 is 1.0), and
  its resonance coefficient at ×1. The four drive and gain stages are one block of five steps repeated, each
  multiplying at ×2 by the coefficient CTRL 2 or CTRL 3 sets. The shared end of every program multiplies by 1.0
  as 0x0800 at scale ×16.

### Relocated copies of one program

The effects' programs are stored in the 1.07 image at 0x0C0FA0BC–0x0C11958F, followed by the coefficient tables. 40
programs have a header of two or four pointers, then two copies of the step table, the same length. The upload
(0x0C0A661C, called from 43 places) takes the copy for the area the effect will run in. The two copies are the
same program built for two operand areas: in most steps they differ by 0xA0, which moves 0x020–0x09F to
0x0C0–0x13F.

The GR-55's firmware holds a third copy of one of them (below). Over 6,792 pairs of steps lined up between copies,
4,260 of them different, the differences are:

- **First halfword: never.** It holds no address, so the operation and the control bits are there.
- **Second halfword: bits 8–0 only**, the operand address (bits 9–0; no move crossed 0x200). Bits 15–10 never
  change: the scale, bit 15 and bits 12–10 belong to the operation.
- **Third halfword: bits 9–0 only when bit 14 of the first halfword is set** (369 pairs, no exception). Such a
  step has a second operand address there, as `wsp_set_coef_low` suggests. When bit 14 is clear, the third
  halfword is a coefficient, and the copies differ only in its value (33 pairs, mostly bits 14–12). 483 of 1.07's
  6,595 table steps have bit 14 set.

### Step formats

Bits 15–14 of the first halfword choose what the other two halfwords hold. Counts are over 1.07's 6,688
non-empty table steps, then checked on the programs that line up with 1.07's in the GR-55 (4 programs) and
the V-Synth GT (3):

| Bits 15–14 | Steps | Second halfword | Third halfword |
|---|---|---|---|
| 00 | 5,992 | bit 15, scale (bits 14–13), bits 12–10, address | coefficient |
| 01 | 353 | the same | a second operand: bits 12–10 and an address, bits 15–13 zero in all 353 (54 of 54 in the V-Synth GT; 60 of 67 in the GR-55, the other 7 being coefficient tables past the end of a program) |
| 10 | 208 | an address alone: bits 15–10 zero in 205 | mostly near full scale (0x7C00–0x7FFF) or 0 |
| 11 | 135 | bit 15, scale, address | coefficient |

- **Bits 12–10 of an operand** take the values 2 (1,423 uses) and 4 (1,518) far more than the others (0: 312, 1: 249,
  3: 216, 5: 405, 6: 76, 7: 337). Most local addresses are used with one value only within a program. The XP's
  `st` field (no access, read, external read, store) suggests a read and a store, but the dataflow doesn't settle
  which is which. Addresses used with only one of the two tend to sit an odd distance apart. A base that moves by
  one each sample, as suspected above, would put more reads one above a store than one below: there are as many
  each way (86 and 74).
- **Other first-halfword bits.** Steps with bit 0 set almost never have a coefficient (2%). Bits 3 and 2 go with bit
  15 of the second halfword in 79% and 89% of steps, and usually with a coefficient.
- **The XP, for comparison** (`giulioz/roland-dsps`, `xp/README.md`, as DeepWiki gives it): a 28-bit word with
  external control (bits 27–25), an external-RAM write bit (24), an external-RAM address part (23–16), `st` (15–14),
  an internal-RAM address (13–6) and the operation `col` (5–0). In `col`, the high bits choose what the multiplier
  takes with the coefficient (the previous input, the stored register, the value read, the external-RAM value), and
  the low nibble how the stored register is updated (add the value read, add the product, load either, load their
  sum, add the coefficient). Its store writes the previous step's result.

### On the chip: probe session 1 (2026-12-15)

The first run of the probe ([plan](../plans/wsp-probe-milestone.md), [checklist](../plans/wsp-probe-session-1.md)) on
the SP-404A, under 404Next 3.00, outputs unplugged, no effect on. It ran to the end with no error, put core 1 back
(program and working RAM read back the same as before), and the effects worked afterwards. The results stay off
git (they hold 1.07's programs); what they show:

- **Program memory reads back as written.** All twelve test steps read back exactly, all three halfwords. Both
  programs read back over 1536 steps without repeating: core 0's last non-empty step is 721 and core 1's 1073.
  Both programs, and both cores' working RAM, are exactly what 1.07 writes in the emulator by the same point
  (session 1 run there too, `WSP_PROBE_FIRMWARE`): the emulator sees every write that sets them up, and nothing
  else changes them.
- **+0x34, +0x04 and +0x1E don't move.** Read 2000 (or 200) times in a row on each core, and again 100 ms later,
  each gives one value: +0x34 is 0 on both cores (also with core 1's program cleared), +0x04 is 0x0010 on core 0
  and 0 on core 1, +0x1E is 0. So +0x34 is not a sample counter or a visible moving base, at least read 16 bits
  wide. (1.07 reads it through `read_reg_34`; what for is open.)
- **Data words hold 32 bits.** Values such as 0x7FFFFFFF, 0x80000000 and words with every byte non-zero occur
  in core 0's data memory, and a 32-bit marker written by the CPU (0x005A5A00) reads back unchanged at every
  index from 0x000 to 0x37F that nothing else writes. Most words (964 of 1024 on core 0) are 24-bit values
  sign-extended to 32 bits; the others look like addresses or flags.
- **The top of the data memory is different.**
  - **0x380–0x3BF: 64 halfwords.** The marker 0x005A5A00 reads back as 0x5A005A00: only the low 16 bits are
    kept, and a 32-bit read returns them twice. Core 0's words there read as a halfword repeated too.
  - **0x3C0–0x3FF: read as 0** on both cores, whatever was written: write-only, or not memory. (Session 1's
    width test wrote at 0x3F8–0x3FD, so it learnt only this.) (Session 21: a program reads constants at
    0x3C0–0x3DF, and 0 at 0x3E0–0x3FF.)
- **The cores don't share the data memory.** Where both cores' words are non-zero they differ, in every area.
  (Session 43: they share 0x200–0x23F, a ring that moves, so two reads at different times differ anyway.)
- **Something outside core 1's program writes 0x200–0x243.** With core 1's program cleared, these 68 words
  are written with 0, and one or two of them with −1 (0xFFFFFFFF) at a place that changes from run to run.
  Core 0 (the mixer) feeding core 1 there would look like this, with silence playing. (Session 43: it is core 0,
  through the ring 0x200–0x23F the cores share.) Words 0x244–0x37F were
  also written with 0 at scattered places in the first runs after clearing, fewer each run, and not at all from
  the eighth test step on: lost CPU writes, session 2 found (below).
- **The running effects program (FX 1, off) writes about 700 words in 100 ms** of 0x000–0x37F, starting at once,
  across both halves: most areas get 0, and a few a run of values that fall by a constant step from word to word.
- **A test step that stores: format 00 or 01 with bits 12–10 = 2.** As step 0 of a cleared program, with the
  address 0x100, it writes the same value (0x00005400, with the coefficient 0x4000 at scale ×1, or the second
  operand 0x101) to **every word of 0x000–0x1FF** within 100 ms, 0x100 and 0x101 included, and nothing above
  0x1FF. One step writing 512 words means the address moves each sample and wraps in 512 words: the moving
  base, in a ring of 0x000–0x1FF (the relocated copies' moves never cross 0x200 either; session 43 found a second
  ring at 0x200–0x23F). With bits 12–10 = 0 or
  4, the same step changes nothing visible, so those don't store (reads?); formats 10 and 11 change nothing
  with any of the three values. Where 0x5400 comes from is open: the cleared steps leave nothing to store.
- **Capture.** The four blocks the WSP sent while nothing played were all 0, before and after clearing core 1:
  the path works, but silence says nothing about the channels.

For session 2 ([checklist](../plans/wsp-probe-session-2.md)): the width test again inside 0x000–0x37F; the store
step with other values (the coefficient, the scale, an accumulator first loaded by a read) to see what it stores;
when the ring moves, from two reads a known time apart; bits 12–10 at 1, 3, 5, 6 and 7; and a capture with sound
playing.

### On the chip: probe session 2 (2026-12-15)

The second run ([checklist](../plans/wsp-probe-session-2.md)), designed from the first: music into LINE IN with
EXT SOURCE on, outputs unplugged. All 33 parts ran with no error; core 1's program and working RAM read back at the
end exactly as at boot in session 1, and the effects worked afterwards.

- **The WSP sends the line input on channels 0 and 1** of the eight in each block, 16-bit, a stereo pair (peaks
  about 2,300 and 3,300, the music at a normal level); channels 2–7 were 0 in every block of both sessions. It
  comes the same with core 1's program cleared, so the stream is not taken after the effects core: it is what core
  0 routes to the CPU (the routing step at 0x19DC), the input while not resampling.
- **The input reaches core 1's data memory at 0x200–0x243.** With core 1 cleared and music playing, a few of these
  words hold values like audio samples (0x200, 0x22F–0x231, 0x240–0x241), where session 1, in silence, found 0
  and −1. Written from outside core 1, as session 1 found. With EXT SOURCE on, 0x246 also held 0x40000000 (0.5)
  in every run.
- **CPU writes above 0x1FF are not reliable** (two banks that swap, session 3 found below). Of the two test values
  written at 0x2F0 and 0x2F1 before each run, one or both were missing in 12 of the 25 runs that read them back (the
  marker written just before stayed), and one word the CPU wrote at 0x375 read back as 0 at once, yet was there 100
  ms later in place of the next fill. Writes at 0x100 and 0x101 never failed (the 12 runs that don't store over
  them), and the fills of 0x000–0x1FF have always held. Lost fills explain session 1's scattered zeros above 0x244,
  fewer each run: each fill landed where the last ones hadn't. So the width test failed again (0x370–0x374 read 0,
  0x372 its 0x80000000), and test data goes below 0x200 from now on. Why the upper half loses accesses is open: it
  is the half other hardware also writes.
- **0x380–0x3BF keeps the low halfword**, now from a known write: 0x12345678 reads 0x56785678. A halfword written
  through the 16-bit port (index, then two halfwords at +0x0A) lands as one word: at 0x376, 0x03761234, the second
  halfword low and the index's value high (to check below 0x200).
- **Bits 12–10 of the operand, now all eight** (format 00, address 0x100; format 01 the same):

  | Bits 12–10 | Writes the ring 0x000–0x1FF | With |
  |---|---|---|
  | 0 | no | |
  | 1 | yes | 0x00200000, in both formats |
  | 2 | yes | 0 here, in all 13 variants; 0x00005400 in session 1 |
  | 3 | yes | 0x11E3C000, in both formats |
  | 4, 5, 6, 7 | no | |

  So bit 12 set means no store. Bits 11–10 seemed to choose what is stored, but session 3 found 1 and 3 storing
  the same value and the value changing between runs (below). It doesn't
  follow the coefficient (0, 0x2000, 0x7FFF, 0xC000), the scale, bit 15, first-halfword bits 0 and 3–2, or the
  address, and a read step before it changes nothing. 0x00200000 is the value at 0x101 or 0.5 × the value at
  0x100; the bits-12–10 = 2 value changed between sessions as if it were state left over from 1.07's program.
- **The ring moves steadily.** The storing step run for 3,000, 30,000 and 300,000 busy loops of the CPU, then
  cleared, wrote 5, 35 and 352 consecutive words (wrapping from 0x1FF to 0x000), from a different place each time:
  1.17 words per 1,000 loops. At one word a sample that is 19 ns a loop, about 4 cycles at 200 MHz, a fair
  figure for the loop (`dt`, `bf`). Which way it goes is open.
- **Addresses from 0x200 up don't move.** The same step at address 0x300 wrote 0x300 alone; at 0x3C0 it changed
  nothing readable, and nothing came out on the eight channels. So only 0x000–0x1FF is relative to the moving
  base, which is why the relocated copies never cross 0x200. (Session 43: 0x200–0x23F moves too, a ring of its
  own.)

For session 3 ([checklist](../plans/wsp-probe-session-3.md)): what bits 11–10 store (the value at the address, a
neighbour, or the accumulator: change the words at 0x100/0x101 and the coefficient with bits 12–10 = 1 and 3); the
ring's direction (two stores of different values, one after the other); the 16-bit port and the width test below
0x200; and whether CPU accesses above 0x1FF fail with core 0's link quiet.

### On the chip: probe session 3 (2026-12-15)

The third run ([checklist](../plans/wsp-probe-session-3.md)): outputs unplugged, no line input, core 1's program
cleared for all of it. All 25 parts ran with no error, core 1 was put back, and the effects worked afterwards.

- **Data words are 32 bits.** Below 0x200, 0xFFFFFFFF, 0x12345678, 0x80000000, 0x000000FF, 0x7FFFFF00 and
  0xA5C3E1F0 all read back exactly.
- **How the two data ports make up a word.** The 32-bit port doesn't step the index: three reads after one index
  gave the same word. In halfwords, a word is written when its low half is written at +0x0A; its high half is
  then the last halfword written at +0x08 (0xAAAA, then 0xBBBB at +0x0A, gave 0xAAAABBBB), or the index itself if
  only the index was written since (0x01F81234 at 0x1F8, as 0x03761234 at 0x376 in session 2). A halfword at
  +0x08 alone writes nothing, and two halfwords at +0x0A both go to the same word, the second one kept. Read as
  halfwords, +0x08 gives the high half and +0x0A the low. (In the program area, 1.07 writes a step's three
  halfwords after one index, so there the index does step.)
- **0x200–0x37F is two banks that swap.** One word at 0x2F8, written three times and then read 50 times in a row,
  read as its value and as 0 in turn, about seven reads each way (`1110000000111111100000001111111100000001111111
  0000`). 50 writes at 0x2F0 read back right at once 41 times, and after a pause often read as the write before:
  the CPU reaches whichever bank is current, and the other keeps what was written while it was. At 0x0F0 and at
  0x3A0 (the 16-bit area) all 50 read back right. This is what sessions 1 and 2 saw as lost writes. The area
  core 0 writes and the input arrives in (0x200–0x243) is in the swapped half, as if each core worked in one bank
  while the other is filled; how often they swap isn't measured (the reads aren't timed).
- **The value a store writes is state, not set by the step.** Bits 12–10 = 1 and 3 both stored 0x00006200 in
  most runs, whatever the words at 0x100 and 0x101 (0x00400000 or 0x00100000, and 0x00300000), the coefficient
  (0x4000 or 0x2000) or the address (0x080, with its neighbours set); MARK 7 repeated at the end stored 0, and
  so did the store after a read. Formats 10 and 11 stored nothing, again. With sessions 1 and 2 (0x00005400,
  0x00200000, 0x11E3C000, 0, with and without music), the stored value is a register the store reads, which
  something other than these steps changes: the accumulator left by what ran before, or a value from outside.
  (Session 4: a product left over, below.)
- **The ring's direction, probably down** (down, session 4 confirmed). Bits 12–10 = 1 for a time, then 3 for as
  long, then cleared: three times the words written split at the middle (34 and 35, 34 and 35, 113 and 122 words),
  0x6200 at the lower addresses and 0 above. Just before, the store with 3 had stored 0x6200 and the one with 1 had
  stored 0. If that held here, the later words are the lower ones: the address goes down by one a sample, the base
  decreasing. The rate was the same as in session 2, 1.15–1.17 words per 1,000 loops.

For session 4 ([checklist](../plans/wsp-probe-session-4.md)): what sets the value a store writes (the line input on
and off, a read with a large coefficient before the store, the 1.07 program's last value); the ring's direction with
two stores of values we set; how often the two banks swap, against the ring.

### On the chip: probe session 4 (2026-12-15)

The fourth run ([checklist](../plans/wsp-probe-session-4.md)): outputs unplugged, no line input, core 1's program
cleared for all of it. All 29 parts ran with no error, core 1's program and working RAM read back at the end as at
boot, and the effects worked afterwards. Known words were first written twelve times at 0x2F0–0x2F3 and 0x300, and
read back the same twelve times: in both banks. 0x2F8, written once, read as its value and 0 in turn.

- **A store writes a product: a held value × the coefficient × the scale, saturated.** With a step before the
  store (bits 12–10 = 1) that reads 0x2F0 (0x40000000) with bits 12–10 = 4 and bit 15, the store wrote 0x20000000
  (×0.5). After it, steps with bits 12–10 = 0 gave the same value times their own coefficient: 0x2000 gave
  0x10000000, 0x7FFF gave 0x3FFF8000, scale 1 gave 0x40000000 (×2), and scale 3 saturated at 0x7FFFFFFF. So the
  coefficient is Q15 (0x4000 = 0.5), scale 1 doubles, and the result saturates.

  | Step before the store | Stored | Reading |
  |---|---|---|
  | none (the first test) | 0x00007000 | left over |
  | bits 12–10 = 0, bit 15, coefficient 0x4000 (the first read) | 0x00003800 | 0x7000 × 0.5: the held value was the leftover |
  | bits 12–10 = 4, bit 15, 0x4000, from 0x2F0 | 0x20000000 | 0x40000000 × 0.5: it loads the held value from memory (for the next step: session 5) |
  | bits 12–10 = 0 from 0x2F1 or 0x2F3 | 0x20000000 | the address is not read: 0x40000000 × 0.5 again |
  | bits 12–10 = 0, coefficient 0x2000, 0x7FFF; scale 1, 3 | 0x10000000, 0x3FFF8000, 0x40000000, 0x7FFFFFFF | the held value × the coefficient × the scale |
  | two reads with bits 12–10 = 0 | 0x20000000 | no sum: the product replaces |
  | format 10, coefficient 0x7FFF | 0x20000000 | unchanged: format 10 doesn't multiply |

  This explains the earlier sessions' values: each store wrote whatever product was left over. Bits 12–10 = 5, 6
  and 7, bit 15 off, and format 11 ran after the held value was already 0x40000000 and gave its product too, so
  whether they load, and what bit 15 does, is still open.
- **The other two stores write other registers.** After the same read, bits 12–10 = 2 stored 0 and 3 stored
  0x00007000, the value left over at the start, which no step of ours changed. (Sessions 1 to 3 saw them store
  other values, with no product of ours behind them.)
- **The ring goes down: the moving base decreases by one each sample.** The store read twice while it ran: each
  time the run of words written had grown at its lower end (0x0DC–0x11F, then 0x07C–0x11F; and twice through
  0x000 into 0x1FF), its upper end the place it started.
- **The banks swap faster than the ring moves** (for the chip, once a ring word: session 5). While a store ran, 100
  reads of 0x2F8 (in one bank) changed value 16 and 17 times, as the ring wrote 24 and 23 words: about 0.7 swaps a
  ring word, mostly every 7 reads. If the ring moves once a sample, the banks swap every 1.5 samples or so, which no
  clock explains yet: whether the ring moves exactly once a sample is itself unproven (it rests on the CPU's
  busy-loop speed).
- **A store at a fixed address fills both banks.** The store at 0x300 (0x77777777 in both banks) read back
  0x20000000 twenty times out of twenty.

For session 5 ([checklist](../plans/wsp-probe-session-5.md)): which read kinds load the held value (bits 12–10 = 4
to 7 and 0 from different words, each after a known reset), what bit 15 does, what formats 01 and 11 compute (two
operands: a sum, or a product of two words?), and the ring against a known clock (the 32-sample capture blocks).

### On the chip: probe session 5 (2026-12-15)

The fifth run ([checklist](../plans/wsp-probe-session-5.md)): outputs unplugged, no line input, core 1's program
cleared. All 30 parts ran with no error, core 1 was put back as at boot, and the effects worked afterwards. Each
test ran a reset first (step 0: a read of 0x2F2 = 0x10000000 with bits 12–10 = 4, bit 15 and coefficient 0x4000),
then the step under test (step 1), then the store (step 2, bits 12–10 = 1). Alone, the reset makes the store write
0x08000000.

- **Bits 12–10 = 4 loads; 0, 5, 6 and 7 don't.** A read of 0x2F0 (0x40000000) as step 1 changed what the store
  wrote only with bits 12–10 = 4 and bit 15 clear: 0x20000000, 0x40000000 × 0.5. With 0, 5, 6 or 7, either way
  of bit 15, the store wrote the reset's 0x08000000: no load, and their own product of the held 0x10000000 × 0.5
  is the same value.
- **Bit 15 set: the step multiplies the value held before it loads.** With bits 12–10 = 4 and bit 15 set, step 1
  gave 0x08000000: the product used the value the reset had loaded, and the new word only reached the steps after
  (in session 4, with this read alone in the program, the value held was the one it loaded the sample before: the
  same word, so it looked immediate). With bit 15 clear the step multiplies the word it has just loaded. So bit 15
  is a pipeline bit, not "multiply or not": every step with a coefficient multiplies. (Wrong: session 6 found that a
  step with bit 15 clear writes no product, and the 0x20000000 came from the reset in the next sample, which
  multiplied the word the step had loaded.)
- **Format 11 multiplies the held value and doesn't load.** With bits 12–10 = 4 from 0x2F0 it gave 0x08000000 with
  coefficient 0x4000 and 0x04000000 with 0x2000: 0x10000000 × its own coefficient. (Whether it loads, these tests
  can't show: session 6.)
- **Format 01 with bit 15 set stores 0;** with two operands of kinds 4/4, 4/0 and 0/4, and with the words at
  0x2F2/0x2F3 as well. Its third halfword is an operand, so it has no coefficient, as if the coefficient were 0.
  With bit 15 clear (kinds 4/4, 0x2F0 and 0x2F1) the store wrote 0x20000000: 0x2F1's word, or 0x2F0's × 0.5.
  (Session 6: no product of its own; it loaded 0x2F0, which the reset multiplied in the next sample.)
- **Format 10 makes no product (with bit 15 clear, as every step: session 6).** Reading 0x2F0 with bits 12–10 = 4,
  third halfword 0x7FFF or 0, it left the reset's 0x08000000 for the store.
- **Stores with bits 12–10 = 2 and 3 write registers our steps don't reach.** 2 stored 0 and 3 stored 0x11E3C000,
  after one product or two. 0x11E3C000 was the value left over at the start of this session, and what 3 stored in
  session 2: a register that keeps its value from 1.07's program, through power cycles too.
- **The chip sees the two banks in turn, one each sample.** A read of 0x2F8 (0x13572468 in one bank, 0x7F000000 in
  the other) with bits 12–10 = 4 and bit 15 clear, then the store: the 512 ring words alternate exactly,
  0x09AB9234 and 0x3F800000 (each word × 0.5), twice. So the bank the chip reads changes with every ring word. The
  CPU's side looked slower in session 4 (about 0.7 changes a ring word, runs of 7 reads): how the CPU's bank
  follows the chip's is open.

For session 6 ([checklist](../plans/wsp-probe-session-6.md)): the first halfword's bits 13–0, one at a time, on a
load after a known product; format 01 with bit 15 clear, with words that tell its candidates apart; format 01 and
10 before the stores with bits 12–10 = 2 and 3; and the CPU's side of the banks, idle and against the chip's.

### On the chip: probe session 6 (2026-12-15)

The sixth run ([checklist](../plans/wsp-probe-session-6.md)): outputs unplugged, no line input, core 1's program
cleared. All 34 parts ran with no error, and core 1's program and working RAM read back at the end as at boot (the
effects check after it was skipped). Most parts didn't measure what they were meant to: they rested on session 5's
reading that a step with bit 15 clear multiplies the word it loads, and every step of theirs had bit 15 clear. What
they found instead corrects that reading.

- **A step writes its product only with bit 15 set.** The reset (bits 12–10 = 4, bit 15 clear, from 0x2F5 =
  0x60000000), then the store, wrote 0x122D6A00, a value left over from 1.07's program, not 0x30000000; with a
  load of 0x2F0 after the reset, the same. With bit 15 set, the product is the word held before the step's own load
  × the coefficient × the scale (session 5), and a step with bits 12–10 = 4 loads either way. This explains
  sessions 4 and 5 entirely:

  | Program, each sample | Stored | Why |
  |---|---|---|
  | load 0x2F2 (bit 15 set), store | 0x08000000 | the step multiplies 0x10000000, held since its own load the sample before |
  | load 0x2F2 (set), load 0x2F0 (set), store | 0x08000000 | the second step multiplies 0x10000000, which the first loaded |
  | load 0x2F2 (set), load 0x2F0 (clear), store | 0x20000000 | only the first step writes: it multiplies 0x40000000, loaded the sample before |
  | load 0x2F2 (set), format 01 (clear) reading 0x2F0, store | 0x20000000 | the same: format 01 loaded 0x2F0 and wrote nothing |
  | load 0x2F5 (clear), load 0x2F0 (clear), store | left over | nothing writes |

  So bits 12–10 = 4 are the only kind that loads (a kind 5, 6 or 7 step with bit 15 clear in session 5 would have
  given 0x20000000 had it loaded). Format 10 and 11, and format 01 with bit 15 clear, are unknown again: their
  tests had bit 15 clear, or followed a load that hides theirs.
- **The first halfword's bits 0, 1 and 2 change the stored value, with no bit 15.** On the load after the reset,
  with bit 15 clear, the store wrote: 0 with bit 0 set; 0xEDD29600 with bit 1, the left-over 0x122D6A00 negated;
  0xFFFFFD83 with bit 2. With bit 3 set it wrote 0x0294C6DF, and so with each of bits 4 to 13 and with every format
  01 test after: they wrote nothing, or the same value, which this session can't tell apart. So bits 2–0 look like
  an operation on the accumulator that doesn't need bit 15; their operands are still unknown. (Session 7: bits 3–0
  write from elsewhere, bits 13–4 do nothing visible.)
- **The stores with bits 12–10 = 2 and 3 both wrote 0** after format 01 and format 10 steps, all with bit 15
  clear. Store 3 wrote 0x11E3C000 in sessions 2 and 5; here it wrote 0, after the tests of bits 0–2: something
  among those steps changed its register.
- **The CPU's side of the banks swaps on its own rhythm, idle or not.** 200 reads of 0x2F8 with core 1's program
  cleared changed value 31 times, in runs of mostly 7 reads; with a step loading 0x2F8 each sample, 34 times, in
  the same runs, while the ring moved 40 words (5 reads a word). That is a swap every 1.4 ring words or so, as in
  session 4, while the chip's own side swaps every word (session 5). Comparing the two moment by moment failed:
  that test's store had no bit 15 step to give it a value, and wrote 0.

For session 7 ([checklist](../plans/wsp-probe-session-7.md)): the first halfword's bits again, each with a bit 15
step before it giving a known product, both with and without bit 15 on the tested step; format 01, 10 and 11 with
bit 15 set, each after a known held value; stores 2 and 3 after each of the bits 0–2; and the CPU's side of the
banks against the chip's, with a bit 15 load of 0x2F8 this time.

### On the chip: probe session 7 (2026-12-15)

The seventh run ([checklist](../plans/wsp-probe-session-7.md)): outputs unplugged, no line input, core 1's program
cleared. All 54 parts ran with no error, and core 1's program and working RAM read back at the end as at boot.
Every test opened with the base: a load of 0x2F5 (0x60000000), bit 15 set, × 0.5.

- **Session 6's rule holds.** The base, then the store, wrote 0x30000000 into all 512 ring words: the word held
  from the sample before × 0.5. A step after it reading 0x2F0 without loading, × 0.125, bit 15 set, wrote
  0x0C000000 (0x60000000 × 0.125: the held word, not 0x2F0's, and the product replaces the base's); with bit 15
  clear, the base's 0x30000000 stayed.
- **Bits 3–0 of the first halfword do something; bits 13–4 don't, here.** On that step:

  | First halfword | Bit 15 set | Bit 15 clear |
  |---|---|---|
  | 0 | 0x0C000000 (the product) | 0x30000000 (the base kept) |
  | bit 0 | 0 | 0 |
  | bit 1 | 0 | 0 |
  | bit 2 | 0xFFFFFC80 | 0 |
  | bit 3 | 0x0245AD40 | 0 |
  | bits 4 to 13, each | 0x0C000000 | 0x30000000 |

  None of these is a sum, a difference or a negation of the base and the product (0x3C000000, 0x24000000,
  0xDC000000, 0xF4000000, 0xD0000000). So bits 3–0 are not an operation on these two: with any of them the step
  writes even with bit 15 clear, and what it writes comes from elsewhere, 0 or a fixed value (the same in all 512
  words, and in session 6 other fixed values). Perhaps a field that selects a source other than the multiplier:
  four of its sixteen values are tried.
- **Format 01 loads its first operand and writes 0.** With bit 15 set, both operands kind 4 (0x2F0, 0x2F1), it
  wrote 0; with the held-value step after it, that wrote 0x20000000: 0x2F0 was loaded, so the first operand.
  Kinds 0/0: 0, and the held-value step found nothing new loaded (0x30000000). With bit 15 clear it loaded 0x2F0
  too. Its own result was 0 every time, a product with a coefficient of 0, or a source that is. (Session 21: with
  the first operand of kind 0 and the second of kind 4, X changed: the second operand loads too.)
- **Format 11 is format 00 with something added.** Alone, not loading, × 0.125, it wrote 0x0C000000 as format 00
  does; loading 0x2F0, it wrote 0. And followed by another step (the held-value step), the store after it wrote
  nothing into 0x000–0x1FF at all, loading or not. Format 11 changes what a later step does: perhaps where the
  store writes (outside the ring), or whether it runs.
- **Format 10 loads something other than the word at its address.** With bit 15 set it wrote 0; with the held-value
  step after it, the ring held 0xB4, 0x5A and 0x2D (57, 256 and 199 words). 0xB4 is the ring's marker 0x005A5A00
  shifted down 15 bits, and the others are it halved once and twice: format 10 seems to load from the ring
  (relative to the moving base, not 0x2F0), and as a smaller word.
- **The stores with bits 12–10 = 2 and 3 wrote 0 every time,** with first-halfword 0, bit 0, 1 or 2 on the step
  before. Store 3's 0x11E3C000 of sessions 2 and 5 didn't come back: its register isn't set by 1.07's boot alone.
- **The CPU's side of the banks runs at about 0.7 of the chip's.** While a bit 15 load of 0x2F8 filled the ring,
  the 39 ring words alternated exactly between the two banks' words; the CPU's 200 reads of 0x2F8 at the same
  time changed 28 times, in runs of 7 reads (about 5 reads a ring word). That is 0.72 swaps a ring word, as in
  sessions 4 and 6 (0.67 to 0.85). The CPU sees the banks on a clock of its own, slower than the sample.

For session 8 ([checklist](../plans/wsp-probe-session-8.md)): all sixteen values of bits 3–0, what bits 2 and 3
follow, all of data memory searched after format 11, and format 10 against a ring of known blocks.

### On the chip: probe session 8 (2026-12-15)

The eighth run ([checklist](../plans/wsp-probe-session-8.md)): outputs unplugged, no line input, core 1's program
cleared. All 54 parts ran with no error, and core 1's program and working RAM read back at the end as at boot.
Every test opened with the base (a load of 0x2F5 = 0x60000000, bit 15 set, × 0.5, writing 0x30000000). Two fills
of the marker ran while the previous test's program still stored into the ring (it wasn't cleared first): 80
words left in one search, 58 in the format 10 ring; both are told apart below.

- **Bits 3–0 of the first halfword, all sixteen values,** on a step after the base reading 0x2F0 without loading,
  × 0.125 (its product 0x0C000000):

  | Bits 3–0 | Bit 15 set | Bit 15 clear |
  |---|---|---|
  | 0 | 0x0C000000, the product | 0x30000000, the base kept |
  | 4 | 0xFFFFFC80 | 0 |
  | 12 | 0x06000000, the product × 0.5 | 0 |
  | 1–3, 5–11, 13–15 | 0 | 0 |

  Any value but 0 makes the step write, even with bit 15 clear, and writes 0 unless bit 15 is set. Bit 3 alone
  gave 0x0245AD40 in session 7 and 0 here: that value came from a state this session didn't have. (Session 21:
  bits 3–0 = 8 multiply the coefficient by the second register.)
- **Bits 3–0 = 4 multiply the coefficient by a fixed −7168.** 0xFFFFFC80 is −896: the same with the held word
  0x08000000, with address 0x2F1, and with a load; with coefficient 0x4000 it was −3584 (0xFFFFF200), four times
  as much. So the step multiplies its coefficient by a value of its own, −7168 (0xE400 as 16 bits) × 0.125, and
  not the held word. Which register holds −7168 is open.
- **Format 11 behaves like a jump with one delay slot** (with its address field at 0x2F0; at 0 to 7 it does nothing
  of the kind: session 9). With all of data memory but 0x2F0–0x2FF filled with a marker in both banks, then
  searched:

  | Program | Written |
  |---|---|
  | base, format 11, store | the ring: 512 × 0x0C000000 (format 11's own product) |
  | base, format 11, store, the held-value step | the same |
  | base, format 11, the held-value step (bit 15 set or clear), store | nothing, anywhere searched |
  | base, format 11, two held-value steps, store | nothing |
  | base, format 11 loading 0x2F0, store | the ring: 512 × 0 |

  (0x200–0x243, where the input arrives, and 0x370–0x372 changed in every test, the program's or not.) The step
  right after format 11 runs; a store any later doesn't run at all. So format 11 ends the pass, or jumps
  elsewhere, after one more step; it also multiplies, as format 00 does. Where it jumps to (perhaps its address
  field, here 0x2F0) is open.
- **Format 10 reads the ring at the moving base, as its word's top 16 bits.** The ring was filled with 32 blocks of
  16 words, block b holding (b + 1) << 24; format 10 at 0x2F0, the held-value step, then the store at 0x300. 0x300,
  read 30 times about 7 samples apart, held 0xE80, 0xE80, 0xE00, 0xD80, … down to 0x980: (b + 1) << 7, so what
  format 10 loaded is the ring word shifted down 16 bits ((b + 1) << 8, × 0.5 by the held-value step), from block 28
  down to block 18, one block every 16 samples or so: the place it reads moves down with the ring. (Session 7's 0x2D
  is the marker 0x005A5A00 shifted the same way, × 0.5.) (Session 10: the same program loaded the whole word, not
  its top 16 bits.)
- **Something wrote 0 over the whole ring during the format 10 tests,** one word a sample: after them all 512 words
  read 0, and 0x300 read 0 from the 21st read on, and in the next two tests (format 10 at 0x000, and with third
  halfword 0x4000), which so tell nothing. The only other store was at 0x300. So format 10 most likely writes where
  it reads, a read-then-write as a delay line does; what it writes (0 here) is open. (Session 9: format 10 alone
  writes nothing, at 0x000 or 0x080. Session 10: nor this test's own program, rebuilt step by step; the zeroing
  didn't happen again.)

For session 9 ([checklist](../plans/wsp-probe-session-9.md)): format 11's address field set to land the jump on a
store or past it; format 10 alone, with the ring watched, to see what it writes and where against what it reads;
bits 3–0 = 4 and 12 with other coefficients and scales; and which value of bits 3–0 the ring of 1.07's own program
uses.

### On the chip: probe session 9 (2026-12-15)

The ninth run ([checklist](../plans/wsp-probe-session-9.md)): outputs unplugged, no line input, core 1's program
cleared, and cleared again before every fill. All 50 parts ran with no error, and core 1's program and working RAM
read back at the end as at boot.

- **Format 11's address field is not a step number.** After the base, format 11 (bit 15 set, × 0.5), an empty
  step, then stores at 0x300, 0x310, 0x320 and 0x330 (steps 3 to 6): with the address field at 0, 3, 4, 5, 6 or 7,
  all four stores ran, as with no format 11. Only at 0x2F0 (as in session 8) did none run, anywhere in those
  sixteen words. A jump to step 4 or 7 would have skipped stores; a jump to 0 would have kept any from running.
  So 0x2F0 is likely an operand, as in other steps (it holds 0x40000000 here), and what format 11 does depends on
  it: the rest of the pass skipped on some condition of that word, perhaps, or a jump whose target is elsewhere.
- **The conditions part tells nothing.** It set the address field to 4, which (above) never skips: with bits
  12–10 = 0 to 7, after a positive, a zero or a negative result, both stores always ran (and wrote 0x30000000, 0
  and 0xE0000000: format 11's product, × 0.5, of the word loaded before).
- **Format 10 alone writes nothing.** The ring of 32 numbered blocks read back unchanged twice while format 10 ran
  alone: loading or not, bit 15 clear or set, third halfword 0 or 0x4000, at 0x000 or 0x080, and after the base.
  Session 8's ring was zeroed by something else in its program: format 10 at 0x2F0, or the steps after it.
- **Bits 3–0 = 4: the signed coefficient × a value K, × the scale; K changes.** The same step as session 8's gave
  0xFFFFE400 (−7168) with coefficient 0x1000, eight times session 8's −896:

  | Coefficient | Scale | Stored | Coefficient × −1.75 × scale |
  |---|---|---|---|
  | 0x1000 | 0 | −7168 | −7168 |
  | 0x2000 | 0 | −14336 | −14336 |
  | 0x7FFF | 0 | −57343 | −57342 |
  | 0x8000 | 0 | 57344 | 57344 (0x8000 is −32768) |
  | 0x1000 | 1 | −14336 | −14336 (× 2) |
  | 0x1000 | 3 | −114688 | −114688 (× 16) |

  So the coefficient is signed, and scale 1 and 3 are × 2 and × 16, as for a product. K was −1.75 here and −0.21875
  in sessions 7 and 8: a register no step of ours sets directly. Format 10 and 11 ran before it in both sessions,
  with different words in the ring; K may come from there (session 10: it doesn't; K is set before the probe runs).
- **Bits 3–0 = 12: half the product, signed coefficient and scale included.** 0x60000000 × 0.25 (coefficient
  0x2000) × 0.5 = 0x0C000000; × −1 (0x8000) × 0.5 = 0xD0000000; × 0.125 × 2 (scale 1) × 0.5 = 0x0C000000; and
  after a base holding 0x08000000, × 0.125 × 0.5 = 0x00800000. (Session 21: 0 throughout. Session 22: it is the
  coefficient × the result the step before left, here the base's X × 0.5.)

For session 10 ([checklist](../plans/wsp-probe-session-10.md)): format 11 and format 10 with their address fields
across 0x000 to 0x3FF (at words holding 0, a positive and a negative value), to find what the field means for them;
K for bits 3–0 = 4 read before and after each format 10 and format 11 step, to find what sets it.

### On the chip: probe session 10 (2026-12-15)

The tenth run ([checklist](../plans/wsp-probe-session-10.md)): outputs unplugged, no line input, core 1's program
cleared, and cleared again before every fill. All 33 parts ran with no error, and core 1's program and working RAM
read back at the end as at boot.

- **K is set before the probe runs, and nothing of ours changes it.** The K step (bits 3–0 = 4, coefficient
  0x1000) wrote −7168 (K = −1.75) in all 512 ring words every time: as the session started, again, without the
  base, after format 10 at 0x2F0 and at 0x000 had run over a numbered ring, after format 11 had run, after a store
  at 0x300, in a program with format 10 itself (20 reads), and at the end; with coefficient 0x2000, −14336. It was
  −0.21875 in sessions 7 and 8 and −1.75 in 9 and 10: a register set by 1.07's program, or by what the unit did
  between sessions (an effect used, say), that our steps and the probe's clear don't touch. (Sessions 23 and 24: K is
  a latch, R, which kind 5–7 steps set and which held something different each session.)
- **Format 10's load changed between sessions too.** Session 8's program (format 10 loading at 0x2F0, the
  held-value step, the store at 0x300) over a numbered ring now stored 0x04800000: the whole of block 8's
  0x09000000 × 0.5, where session 8 got the top 16 bits. Like K, a state that came with the session.
- **Session 8's zeroed ring didn't come back.** Over a numbered ring, read twice while each ran: format 10 at
  0x2F0 alone, with the held-value step, with that and the store at 0x300, and the base with the store at 0x300
  alone. The ring read back unchanged in all four (so a store at 0x300 doesn't touch the ring).
- **Format 11 at 0x2F0 or 0x2F7 skips at least steps 4 to 15, but not step 750 or the end.** Stores before it (step
  1), after it (steps 4–15), at steps 750–755 and at 1530–1535, all at fixed addresses read twice: the one before it
  ran, the twelve after it didn't, and the twelve far after did, in both banks. Without the empty step, the store
  right after format 11 (step 3) ran, and so did the one at step 9, but not 4–8 or 10–14. So the skip ends somewhere
  between step 16 and 750, and isn't a plain "skip the next N steps". (Session 13: a jump by the address's bits
  9–4.)
- **What makes format 11 skip isn't the word's sign or size.** The base, format 11 at a word, an empty step, then
  stores at 0x300, 0x310, 0x320 and 0x330, each read twice:

  | Format 11 at | Word | Stores that ran |
  |---|---|---|
  | 0x2F0, 0x2F1, 0x2F7 | 0x40000000, 0x10000000, 0 | none |
  | 0x380 | the 16-bit area | none |
  | 0x2F9, 0x2FA, 0x2F3 | 1, −1, 0xC0000000 | all four |
  | 0x2F5 | 0x60000000 | 0x310, in the second read only |
  | 0x2FB | 0x80000000 | 0x310 and 0x320 |
  | 0x080 | the ring | 0x310 |
  | 0x200 | the input area | 0x310, in the first read only |
  | 0x3C0 | the zero area | 0x320 |

  In session 9, at 0 and at 3 to 7, all four ran. Some stores here wrote one bank only: they ran on some samples,
  not all. Whether format 11 skips seems to vary from one sample to the next, by something these tests don't
  hold still.

So three things come with a session (K, format 10's shift, and perhaps what format 11 tests), from 1.07's program
or the unit's state, not from our steps. Probing them blind has stopped paying; reading how 1.07's own programs use
formats 10 and 11, and bits 3–0, would say more, and would show which values to set before the next session.

### How 1.07's programs use the fields (2026-12-15)

After session 10, counted over 1.07's own programs: the 42 step tables in the image (6,745 steps) and the two
boot programs read back in session 1 (core 0: 719 steps used, core 1: 261), 7,668 steps that aren't empty. Only
the counts are kept here. They show that sessions 5 to 10 mostly tried shapes 1.07 never uses.

- **Bits 6–4 of the first halfword are a switch, and probably mean "add to the result".** They are 0 in 3,258 steps
  of format 00 and 7 in 3,146, any other value in 510. In a run of steps with bit 15 set (the steps that write a
  product), the first has 0 (440 runs, 67 with 7) and the ones after have 7 (1,522 steps, 325 with 0); the step
  after a run of 7s is mostly a store (bits 12–10 = 2 or 3). That is multiply-and-add: the first product replaces
  the result, the next ones are added to it, then the sum is stored. The probe only ever tried bits 4, 5 and 6 alone
  (session 7: no visible effect), values 1.07 uses in under 110 steps. (Sessions 11 and 12: they don't add; they
  move the result into the register a store with bits 12–10 = 2 writes.)
- **Format 10 has one shape.** Of 239 steps, 177 have first halfword 0x8060 (bits 6 and 5 set, bit 4 clear) and
  23 0x80E0; the second halfword is an address alone (bits 15–10 zero in 230), 0x009 (117), 0x006 (71) or 0x008
  (44); the third is 0x7FFF (117) or 0 (111). The probe's format 10 tests used address 0x2F0, 0x000 or 0x080,
  bits 6–5 clear, and third halfwords 0x1000 or 0x4000: nothing 1.07 does. Three fixed addresses, a full-scale or
  zero value, and the same bits 6–5 as many steps beside format 11: perhaps the access to the delay memory, with
  0x006, 0x008 and 0x009 as its registers.
- **Format 11 ends each boot program, and is something else inside the effects.** Both boot programs end with the
  same step: format 11, bits 12–10 = 3, address 0x3F1, bit 15 clear, coefficient 0, first halfword 0xC000; no
  step used after it. In the effect tables (135 steps, in 24 of 42 programs) it sits inside the code, with bits
  12–10 = 0 in 131: first halfword 0xC000 (49; addresses mostly 0x028 and 0x029, coefficient 0), 0xC160 (42; bit
  15 clear, a coefficient, addresses 0x168, 0x188, 0x1A8, 0x1C8, 0x1E8, 32 apart, as taps) or 0xE960 (11, at
  0x028). The steps before and after it are often first halfword 0x1060, bits 6–5 again. The probe's format 11
  had bit 15 set, coefficient 0x4000 and addresses at 0x2F0 and up, again nothing 1.07 does.
- **Bits 3–0 go with bit 15.** Values 4, 8 and 12 have bit 15 set in 129 of 130, 702 of 708 and 355 of 355 steps.
  4 comes with bits 6–4 = 7 in 109 of 130 (first halfword 0x0474 most often), 8 with 0 or 7 about equally, 12
  with 0 (354 of 355). The values the probe found (4: the coefficient × K; 12: half the product) are the ones 1.07
  uses with bits 6–4 = 0 least.

For session 11 ([checklist](../plans/wsp-probe-session-11.md)), the shapes 1.07 uses, each after a known result as
before: bits 6–4 = 7 after the base (is the result 0x30000000 plus the product?), chains of them, and bits 3–0 = 4
and 8 with bits 6–4 = 7; format 10 as 1.07 writes it (first halfword 0x8060, address 0x006, 0x008 or 0x009, third
halfword 0x7FFF or 0) with a store after; the boot programs' last step placed early in a program, with stores after
it.

### On the chip: probe session 11 (2026-12-15)

The eleventh run ([checklist](../plans/wsp-probe-session-11.md)), with the shapes 1.07's programs use: outputs
unplugged, no line input, core 1's program cleared, and cleared again before every fill. All 33 parts ran with no
error, and core 1's program and working RAM read back at the end as at boot. The base (a load of 0x2F5 =
0x60000000, × 0.5) writes 0x30000000; "a product" is a step reading 0x2F0 without loading, bit 15 set, so the held
0x60000000 × its coefficient.

- **The boot programs' last step ends the pass, after one more step.** Placed early (the base, a store, the last
  step, then stores at steps 3–14, 750–755 and 1530–1535), followed by an empty step: the store before it ran, and
  none after it, not even at the end of the program. Without the empty step, the store right after it ran, and a
  few later ones (0x307 to 0x309, 0x340 to 0x342) in one read but not the other: they ran on some samples only, as
  in session 10. With an empty step in its place, all of them ran.
- **Bits 6–4 = 7 don't add into what a store with bits 12–10 = 1 writes.** After the base, a product × 0.125 with
  bits 6–4 = 7 stored 0x0C000000, the product alone; chains of two and three such products stored the last one
  alone (0x06000000, 0x03000000). With coefficient −1, 0xA0000000; with 0x7FFF, 0x5FFF4000; bits 6–4 = 6, with bit
  10, or with bits 12, 10 and 8: the product alone. With bit 15 clear, the base's 0x30000000 stayed. A load with
  bits 6–4 = 7 alone stored 0x0C000000 in every ring word, so nothing grows from one sample to the next either. In
  1.07, chains of 7s end in a store with bits 12–10 = 2 or 3 (above), the stores that wrote 0 or a left-over value
  in sessions 5 to 7: the sum may be in the register those write, not in the product a store with 1 writes.
- **Format 10 as 1.07 writes it changes nothing the probe sees.** 0x8060 at 0x006, 0x008 or 0x009 with 0x7FFF or
  0, and 0x80E0 at 0x009, between the base and the held-value step: the store at 0x300 read 0x30000000 every
  time (the held word still 0x60000000), and no word of the ring changed. Format 10 doesn't load the held word or
  write the data memory; an access to the delay memory would fit. (Session 21: at 0x008 it writes the second
  register, which no store here read.)
- **Format 11 in 1.07's shapes skips steps after one more.** Between the base and four stores (no empty step):
  0xC000 at 0x028 (coefficient 0) left the stores at steps 2, 4 and 5 running and skipped step 3's; 0xC160 at
  0x188 (coefficient 0x2000) ran step 2's and skipped all three after; 0xE960 at 0x028 skipped none. In session 10
  the probe's own shape skipped at least twelve steps but not step 750. What sets how many, and whether at all,
  is open: the address, the coefficient and the first halfword all differ between these.
- **K changed again, and bits 3–0 = 8 now halve.** The K step stored 0xF0002000 at the start and after the format 10
  tests (K = 0x80010000 as a 32-bit word: about −1 at full scale, where sessions 7 to 10 had −7168 and −57344); with
  bits 6–4 = 7 too, and as 0x0474, the same. Bits 3–0 = 8 stored the product × 0.5 (0x06000000), where session 8
  stored 0 and session 7 0x0245AD40. Both are states that come with the session. (Session 21: bits 3–0 = 8 are
  the coefficient × the second register, which would have held 0x30000000 here.)

For session 12 ([checklist](../plans/wsp-probe-session-12.md)): chains of bits 6–4 = 7 ending in stores with bits
12–10 = 2 and 3, as 1.07 writes them (is the sum there?); and format 11's skip, one field at a time between the
shapes above.

### On the chip: probe session 12 (2026-12-15)

The twelfth run ([checklist](../plans/wsp-probe-session-12.md)), in 1.07's shapes: outputs unplugged, no line
input, core 1's program cleared, and cleared again before every fill. All 36 parts ran with no error, and core 1's
program and working RAM read back at the end as at boot. The base writes 0x30000000; a product × 0.125 with bits
6–4 = 7 is 0x0C000000, a second × 0.0625 is 0x06000000.

- **Bits 6–4 = 7 move the result into a second register, and a store with bits 12–10 = 2 writes that one.** Into the
  ring and at 0x300 alike:

  | Before the store with bits 12–10 = 2 | Stored | That is |
  |---|---|---|
  | the base alone | 0x00006200 | left over: no step with 7 ran |
  | the base, a product with 7 | 0x30000000 | the base's result, from before the product |
  | the base, two products with 7 | 0x0C000000 | the first product, from before the second |
  | the base, a step with 7 and bit 15 clear | 0x30000000 | the base's result, moved without a product |
  | the base with 7, a product with 7 | 0x30000000 | the base's result |

  No sum appears: each step with 7 copies the result as it was into the second register, then (bit 15 set) writes
  its own product. 1.07's programs fit: the step right before a store with bits 12–10 = 2 is most often one with
  bits 6–4 = 7 and bit 15 clear (387 of 896), the shape that moves the result and nothing else.
- **A store with bits 12–10 = 3 wrote 0x00006200 every time**, the same value the second register held before
  any step with 7: a third register, which none of these steps reach.
- **Format 11's skip depends on its address and on the data, not on the other fields.** The base, format 11, then
  ten stores (steps 2–11), the ring filled with 0, each read three times, all three reads the same unless said:

  | Format 11 | Skipped |
  |---|---|
  | 0xC000 at 0x028, coefficient 0 (session 11: one) | step 3 only |
  | the same with first halfword 0xC160, or coefficient 0x2000, or bit 15 set | step 3 only |
  | 0xC000 at 0x029 | step 3 only |
  | 0xC000 at 0x048 | none |
  | 0xC000 at 0x188, or 0xC160 at 0x188 with 0x2000 (session 11: three or more) | steps 3 to 11, all |
  | 0xE960 at 0x028 (session 11: none) | none |
  | 0xC000 at 0x028, the ring holding 0x40000000 | none |
  | 0xC160 at 0x188 with 0x2000, the ring holding 0x40000000 | steps 3–11, or 5–11, from one read to the next |

  Step 2, right after format 11, always ran. The first halfword's bits 8, 6 and 5, the coefficient and bit 15 don't
  change the skip; its bits 13 and 11 (0xE960) turn it off; the address and the ring's contents decide how many
  steps go. (Session 13: the address is a jump distance, bits 9–4; the ring's word didn't matter there.) With bit 15
  set the stores wrote another value (the product, format 11 multiplying as before).
- **K is not what format 10 reads.** The K step wrote 0xFFFFFDD0 (K = −4480) before, after, and with format 10 in
  each of 1.07's six shapes before it, alone or two in a row: the same in every ring word. K's values so far are
  −7168, −57344, about −2^31 and −4480, one a session.

For session 13 ([checklist](../plans/wsp-probe-session-13.md)): what store 3's register holds and which step fills
it (bits 6–4 = 6, which 1.07 puts before format 10 and 11; format 01; two steps with 7 in a row with bit 15 clear);
and format 11 over a ring of numbered words, with addresses between 0x028 and 0x188, to see which word it tests and
how the count follows.

### On the chip: probe session 13 (2026-12-15)

The thirteenth run ([checklist](../plans/wsp-probe-session-13.md)), in 1.07's shapes: outputs unplugged, no line
input, core 1's program cleared, and cleared again before every fill. All 36 parts ran with no error, and core 1's
program and working RAM read back at the end as at boot.

- **Format 11 is a relative jump: its address's bits 9–4 count the steps.** With the ring all 0, the base at step
  0, format 11 0xC000 at step 1 and twenty stores at steps 2–21, read three times:

  | Address | Address >> 4 | Steps skipped after step 2 |
  |---|---|---|
  | 0x008 | 0 | none |
  | 0x018 | 1 | none |
  | 0x028 | 2 | 1 (step 3) |
  | 0x038 | 3 | 2 |
  | 0x048 | 4 | 3 |
  | 0x088 | 8 | 7 |
  | 0x108 | 16 | 15 (14 in one read) |
  | 0x188 | 24 | all 19 traced |

  So after format 11 at step n, step n + 1 runs, and the pass goes on at step n + 1 + (address >> 4). That fits
  session 10's skip (above): format 11 at step 2 with address 0x2F0 or 0x2F7 (both 47) goes on at step 50, so steps
  4–15 were skipped and 750–755 weren't; and session 9's addresses 0 and 3 to 7 (distance 0) skipped nothing.
- **The word in the ring doesn't matter here.** Filled with 0, 1, −1, 0x40000000, 0xC0000000 or 0x7FFFFFFF, the ring
  left the jump the same, at 0x028 (one skipped) and at 0x188 (all skipped) alike. But in session 12 the same step
  at 0x048, and at 0x028 over a ring of 0x40000000, didn't jump; and in session 10 addresses with low nibble 3, 9
  and A didn't, where 0, 1 and 7 did. So whether it jumps depends on something else, perhaps a condition in the low
  four bits (1.07 uses 8 and 9) tested on a state that came with those sessions. (Session 14: bit 0 of the address
  turns the condition the other way.)
- **The second and third registers keep their values from one test to the next.** Both held 0x00007000 at the
  start (0x00006200 in session 12). A test changes them only if one of its steps writes them, so each value below
  is the test's own or a carry-over from the test before:

  | Step between the base and the stores | Second register (store with 2) | Third (store with 3) |
  |---|---|---|
  | nothing | 0x00007000 | 0x00007000 |
  | a copy; two copies | 0x30000000, the base's result | 0x00007000 |
  | a product with bits 6–4 = 6 | 0x10000000 | 0x00007000 |
  | bits 6–4 = 6 with bit 15 clear; after a copy; format 01 0x4000 | 0x10000000 (carried, or set again) | 0x00007000 |
  | format 01 0x6000 (bit 13 set) | 0 | 0x00007000 |
  | format 10 0x8060 | 0 | 0x00007000 |
  | format 11 0xE960 (bit 13 set) | 0xA0000000 | 0x00007000 |
  | a product with first halfword 0x0400 | 0xA0000000 | 0x00007000 |
  | a product with first halfword 0x1000 | 0xA0000000 | 0 |
  | a product with first halfword 0x2000 | 0 | 0 |

  So bits 6–4 = 6 write the second register too (0x10000000 is 0x2F0's 0x40000000 less the base's 0x30000000, or
  0x2F1's word: not settled); first-halfword bit 13 writes it in three formats (0 with format 01 0x6000 and with
  0x2000, 0xA0000000, the held 0x60000000 negated, with 0xE960); format 10 0x8060, which has bits 6–4 = 6, wrote 0
  (session 14: carried over; it leaves the register alone); and bit 12 seems to clear the third (session 23: bit
  12 sends the write to the third register, here 0). That a copy left
  the third register alone, and that two copies didn't move the second into it, rules out a chain of copies.

For session 14 ([checklist](../plans/wsp-probe-session-14.md)): the jump's condition, with format 11 at 0x028 and
low nibbles 0 to 15, after results that are positive, zero and negative; and the second and third registers, each
test opening with a copy so the second starts from a known value.

### On the chip: probe session 14 (2026-12-15)

The fourteenth run ([checklist](../plans/wsp-probe-session-14.md)), in 1.07's shapes: outputs unplugged, no line
input, core 1's program cleared, and cleared again before every fill. All 41 parts ran with no error, and core 1's
program and working RAM read back at the end as at boot.

- **Format 11 is a conditional jump, and bit 0 of its address chooses the sense.** The base, format 11 0xC000 at
  0x020 to 0x02F (distance 2), eight stores, each read three times: at every odd address it jumped over one step, at
  every even one it didn't, the same in all three reads. In session 13 the even addresses jumped (0x008 to 0x188),
  and in session 12 0x028 and 0x029 both did. So the jump tests a condition that comes from outside our steps and
  changes from session to session, and perhaps within one; bit 0 turns it the other way. (Session 15: it drifts
  within a session too.)
- **The result before it isn't the condition.** At 0x028 (no jump this session) and 0x029 (a jump), after a result
  that was positive (0x30000000), zero, negative (0xD0000000), or a load that wrote nothing: the same in all four.
  (Session 16: not for 0xC000; 0xE960 at 0x029 and 0xC020 at 0x028 do test it.)
- **0xE960 turns it the other way too.** In this session 0xE960 at 0x028 (as the candidate below, at step 4) skipped
  the store two steps after it, where 0xC000 at 0x028 didn't jump; in sessions 12 and 13 it was the other way round
  (0xC000 jumped, 0xE960 didn't). One of the bits 0xE960 adds to 0xC000 (13, 11, 8, 6, 5) inverts the condition, as
  bit 0 does. 1.07 writes 0xC000 at 0x028 and 0x029 and 0xE960 at 0x028: both senses. (Session 15: not shown; the
  condition drifts during a session, and these were compared at different times.)
- **What writes the second register (the one a store with bits 12–10 = 2 writes).** A known start: the base, a
  product with first halfword 0x1000 (0x0C000000), a copy (the second register takes 0x0C000000), a product × 0.0625
  (the result 0x06000000); then one candidate, a store with 3 at 0x300 and one with 2 into the ring:

  | Candidate | Second register | So |
  |---|---|---|
  | nothing (twice, first and last) | 0x0C000000 | the start holds |
  | nothing, the start without the 0x1000 step | 0x30000000 | the copy took the base's result |
  | a copy | 0x06000000 | a copy takes the result as it is |
  | bits 6–4 = 6, bit 15 set or clear | 0x10000000 | not the result: the coefficient 0x1000 (session 15) |
  | first halfword 0x2000, bit 15 set or clear | 0 | bit 13 clears it |
  | first halfword 0x0800 | 0 | bit 11 clears it |
  | first halfword 0x1000, 0x0400 | 0x0C000000 | untouched |
  | format 01 0x6000 | 0 | bit 13 again |
  | format 10 0x8060 (bits 6–4 = 6) | 0x0C000000 | untouched: session 13's 0 was carried over |

  Session 13's 0xA0000000 after 0xE960 came with a jump the other way, so it stays unexplained.
- **The third register (a store with bits 12–10 = 3) read 0 in every test,** with or without the step with 0x1000
  before. None of these candidates writes it; it held 0x00006200 and 0x00007000 at the start of sessions 12 and 13.

For session 15 ([checklist](../plans/wsp-probe-session-15.md)): the jump's sense, with 0xC000 and 0xE960 and the
bits between them one at a time, at even and odd addresses, several times through the session to see the condition
change; and bits 6–4 = 6 at other addresses, to see which word they load into the second register.

### On the chip: probe session 15 (2026-12-15)

The fifteenth run ([checklist](../plans/wsp-probe-session-15.md)): outputs unplugged, no line input, core 1's
program cleared, and cleared again before every fill. All 34 parts ran with no error (about a minute), and core
1's program and working RAM read back at the end as at boot. The distinct words at 0x2EC–0x2F7 read back as
written.

- **Format 11's condition changes during a session.** The base, format 11 0xC000 at 0x028 and at 0x029 (distance
  2), five stores, each read three times, a few ms apart; "J" a jump, "–" none:

  | When | 0x028 | 0x029 |
  |---|---|---|
  | at the start (marks 3–6) | J J J | – – – |
  | after the sense tests (19–20) | – – – | J J – |
  | after the bits 6–4 tests (29–30) | J J J | – – – |
  | after ten seconds with core 1 cleared (32–33) | J J J | – – – |

  Bit 0 gives the two senses, as in session 14, and the condition flipped and flipped back while the session ran.
  Over the sense tests between (marks 7–18), the jumps at 0x028 grew rarer (in 3, 1, 3, 2, 1, 0 and 0 of the 3
  reads), and 0x029 began to jump at the end: a state that drifts over seconds, not one our steps set. Something
  like a counter or a slow oscillator in the chip, tested by format 11, would do that. (Session 16: no drift in
  eighty points of one unchanging program.)
- **So which of 0xE960's bits turns it is still open.** Each pair below ran in sequence, not at once, while the
  condition drifted:

  | Format 11 | at 0x028 | at 0x029 |
  |---|---|---|
  | 0xC000 | J J J | – – – |
  | 0xE000 | – J – | – – – |
  | 0xC800 | J J J | – – – |
  | 0xC100 | – J J | – – – |
  | 0xC040 | – – J | – – – |
  | 0xC020 | – – – | – – – |
  | 0xE960 | – – – | J J J |

  0xE960 behaved like 0xC000 after the flip (marks 19–20), and sessions 12 to 14 compared the two at different
  times too, so "0xE960 turns the condition the other way" (session 14) isn't shown. 0xC020 jumped at neither
  address: perhaps bit 5 matters, perhaps the condition was between states.
- **Bits 6–4 = 6 put the step's coefficient into the second register, as its top half.** The base, a step with
  first halfword 0x2000 (clears the second register), a step with bits 6–4 = 6 and bit 15 clear, then a store with
  bits 12–10 = 2 at 0x300 and one with 1 at 0x301, each read three times:

  | Step with bits 6–4 = 6 at | Coefficient | Second register | Result |
  |---|---|---|---|
  | 0x2F0, 0x2F1, 0x2F3, 0x2F5, 0x2F6, 0x2EF, 0x080 | 0x1000 | 0x10000000 | 0x0C000000 |
  | 0x2F0 | 0x4000 | 0x40000000 | 0x0C000000 |

  The address made no difference; the coefficient did (0x1000 → 0x10000000, 0x4000 → 0x40000000). The result
  stayed the 0x2000 step's product (0x0C000000), bit 15 clear. Session 14's "the word at 0x2F1?" was the
  coefficient 0x1000.

For session 16 ([checklist](../plans/wsp-probe-session-16.md)): the condition as a timeline, with format 11 at 0x028
and 0x029 in one program (and 0xE960, 0xC020 beside them, so each pair is compared on the same samples), read every
100 ms for half a minute; and what a store with bits 12–10 = 3 writes, after bits 6–4 values other than 0, 6 and 7.

### On the chip: probe session 16 (2026-12-15)

The sixteenth run ([checklist](../plans/wsp-probe-session-16.md)): outputs unplugged, no line input. All 24 parts
ran with no error (about a minute and a half), and core 1's program and working RAM read back at the end as at
boot. One thing went other than planned, and helped: 0x2F5 was written with three fills instead of twelve writes,
and it seems to have landed in one bank only. The base then wrote 0x30000000 on some samples and 0 on the others,
and the stores after it showed both, so every point compared the two.

- **Format 11 tests the result, and the jump's shape picks the test.** (Session 17: or the held word, which was 0 or
  not with it; and the steps before change what it tests.) One program: the base, then six blocks of format 11
  (distance 2), a store, and a store its jump skips; forty points 0.6 s apart with core 1 otherwise idle, then forty
  more after 1.07's boot program had run for ten seconds. Counted over all eighty, against the value the block's
  first store wrote on the same read:

  | Format 11 | Result 0x30000000 | Result 0 |
  |---|---|---|
  | 0xC000 at 0x028 | jumped 42 of 42 | jumped 38 of 38 |
  | 0xC000 at 0x029 | 0 of 47 | 0 of 33 |
  | 0xE960 at 0x028 | 50 of 50 | 30 of 30 |
  | 0xE960 at 0x029 | 1 of 48 | 28 of 32 |
  | 0xC020 at 0x028 | 42 of 52 | 3 of 28 |
  | 0xC020 at 0x029 | 0 of 41 | 0 of 39 |

  So 0xE960 at 0x029 jumps when the result is 0, 0xC020 at 0x028 when it isn't, and the other four ignored it
  here. The few exceptions fit a read that caught the value of one sample and the skip of another. 1.07's boot
  program running between the two timelines changed nothing, and nothing drifted in either: 0xC000 at 0x028
  jumped at every point. Session 15's drift came while its programs changed from test to test, which these
  didn't; and session 14's "the result isn't the condition" tested 0xC000 only, which doesn't look at it.
- **Bits 6–4 choose what goes into the second register.** The base, a step with 0x2000 (clears the second
  register), then a step with bits 6–4 = v and coefficient 0x1000, then stores with bits 12–10 = 3, 2 and 1:

  | Bits 6–4 | Second register | So |
  |---|---|---|
  | 0, 1 | 0 | left alone (cleared before), or 0 |
  | 2 | 0x122D5C00 | the third register's value |
  | 3 | 0x60000000 (bit 15 clear), 0 (set) | the held word, 0x60000000 or 0 by the sample, as above |
  | 4 | 0x00100000 | the coefficient << 8 |
  | 5 | 0x01000000 | the coefficient << 12 |
  | 6 | 0x10000000 | the coefficient << 16 (session 15) |
  | 7 | the result | session 12 |

  The same with bit 15 clear and set except 3, where the read can't tell the held word's two values apart.
- **The third register held 0x122D5C00 in every one of those tests,** after 1.07's boot program had run; it was
  0 through session 14 and 0x00006200 and 0x00007000 at the start of sessions 12 and 13. None of our steps has
  written it; 1.07's program does.

For session 17 ([checklist](../plans/wsp-probe-session-17.md)): format 11's condition codes, with the result
positive, zero and negative on alternate samples, and the first halfword's bits 13, 11, 8, 6 and 5 and the address's
bits 3–0 one at a time; and what writes the third register, from the steps 1.07's boot program uses (in kinds of
step, not copied).

### On the chip: probe session 17 (2026-12-15)

The seventeenth run ([checklist](../plans/wsp-probe-session-17.md)): outputs unplugged, no line input, core 1's
program cleared (all 64 steps) before every fill. All 23 parts ran with no error, and core 1's program and working
RAM read back at the end as at boot. The words at 0x2F0–0x2F5 read back as written. The marker fills over the
stores didn't always hold: a skipped store often still showed the previous test's value. So below, a block
jumped when its second store didn't hold this test's value (its first store's), read three times.

- **In a program of fourteen blocks, format 11 followed the held word X, not the result.** (Session 18: through the
  second register, which the blocks before wrote from X.) X and the result set before the blocks: both positive,
  both 0, both negative, X positive with the result 0, X negative with the result positive. J a jump, – none, per
  read:

  | Format 11 | X+ R+ | X0 R0 | X− R− | X+ R0 | X− R+ | So, at 0x028 / 0x029 |
  |---|---|---|---|---|---|---|
  | 0xC000 at 0x028 | – – – | J J – | – – J | – – – | – J J | X ≤ 0, unsteadily |
  | 0xE000 at 0x028 | – – – | J J J | – J J | – – – | J J – | X ≤ 0, unsteadily |
  | 0xC800, 0xC100, 0xC020, 0xE960 at 0x028 | J J J | J J J | J J J | J J J | J J J | always |
  | 0xC040 at 0x028 | J J J | J J J | – – – | J J J | – – – | X ≥ 0 |
  | 0xC000, 0xE000, 0xC800, 0xC040, 0xC020 at 0x029 | – – – | – – – | – – – | – – – | – – – | never |
  | 0xC100 at 0x029 | – – – | – – – | J J J | – – – | J J J | X < 0 |
  | 0xE960 at 0x029 | J J J | – – – | – – – | J J J | – – – | X > 0 |

  The last two columns tell X from the result: where they differ, the jumps went with X. In session 16, where X and
  the result were 0 or positive together, the same 0xE960 at 0x029 jumped on the 0 samples instead: the opposite.
- **The address's low four bits are a condition code.** Sixteen blocks of one shape at 0x020–0x02F, X and the
  result positive, 0 and negative:

  | Low four bits | 0, 1, 7, F | 6, E | 2, C | 3, D | 4 | 5 | 8 | 9 | A | B |
  |---|---|---|---|---|---|---|---|---|---|---|
  | 0xE960, X > 0 | J | – | – | J | – | J | – | J | – | J |
  | 0xE960, X = 0 | J | – | J | – | J | – | J | – | – | J |
  | 0xE960, X < 0 | J | – | – | J | – | J | J | – | J | – |
  | 0xC020, all three | J | – | J | – | – | J | J | – | – | J |

  With 0xE960: 0, 1, 7 and F always jump, 6 and E never; 2, 4 and C jump when X is 0 and 3, 5 and D when it isn't;
  8 when X ≤ 0, 9 when X > 0, A when X < 0, B when X ≥ 0. Pairs that differ in bit 0 are opposite tests, as
  session 14 found. 0xC020's blocks gave the same answers for all three X, as though they tested a value our
  steps didn't move (it read "0" for 2 and C, "not 0" for 5, and ≤ 0 and ≥ 0 at once for 8 and B).
- **What came before matters.** 0xE960 at 0x028 with X positive jumped in the fourteen-block program and didn't in
  the sixteen-block one, 0xC000 at 0x028 jumped at every point of session 16 and rarely here, and 0xE960 at 0x029
  jumped for X = 0 in session 16 and for X > 0 here. The tested value isn't X alone: the steps before change it.
  Format 11's own bits 6–4 write the second register (2 in 0xC020, 6 in 0xE960), so that register is a candidate.
  (Session 18: it is; format 11 tests the second register as the step before left it.)
- **Kinds 0, 5, 6 and 7 don't write the third register.** The base, then a step of each kind at 0x2F0 with
  coefficient 0x1000, then stores with bits 12–10 = 3, 2 and 1: the third register read 0 and the second
  0x40000000 in all nine; the result was the base's 0x30000000 with bit 15 clear and 0x0C000000 (X × 0.125) with
  it set, the same for all four kinds; 0x2F0–0x2F5 read back unchanged.

For session 18 ([checklist](../plans/wsp-probe-session-18.md)): whether format 11 tests the second register, by
setting it (bits 6–4 = 4 to 7) to positive, 0 and negative just before one block of each condition code, with X held
steady; and blocks read with a marker that's sure to hold (written twelve times).

### On the chip: probe session 18 (2026-12-15)

The eighteenth run ([checklist](../plans/wsp-probe-session-18.md)): outputs unplugged, no line input, core 1's
program cleared (64 steps) before every fill. All 20 parts ran with no error, and core 1's program and working RAM
read back at the end as at boot. The words at 0x2F0–0x2F6 read back as written, and the markers held this time
(written six times): every skipped store read the marker. The stores held X × 0.5, not the first load's 0x20000000
or 0x04000000: the first step's product is the X held before it, set by the program's own load (bit 15 clear) on the
sample before, as session 6's rule has it.

- **Format 11 tests the second register, not X.** X positive, 0 or negative × the second register positive, 0 or
  negative, then 0xC000 (bits 6–4 = 0, so it leaves the register alone) at twelve condition codes, each read three
  times. The three rows for one value of the second register were the same whatever X was:

  | Low four bits | 0 | 2 | 3 | 4 | 5 | 6 | 8 | 9 | A | B | C | D |
  |---|---|---|---|---|---|---|---|---|---|---|---|---|
  | second register > 0 | J | – | J | – | J | – | J | – | J | – | – | J |
  | second register = 0 | J | J | – | – | J | – | J | – | – | J | J | – |
  | second register < 0 | J | – | J | – | J | – | – | J | – | J | – | J |

  So 2 and C jump when it is 0, 3 and D when it isn't; 8 when it is ≥ 0, 9 when < 0, A when > 0, B when ≤ 0; 0
  always (and 1, 7, F in session 17), 6 never (and E). 4 never and 5 always here: they test something these
  steps didn't move (session 17 saw 4 jump and 5 not, once).
- **Format 11 sees the second register as it was one step earlier.** 0xC000 at 0x028 (≥ 0) four times in one
  program, the register set positive, 0, negative, positive just before each: J, J, J, –. That is the answer for the
  value set before the previous block (the first block saw the previous test's 0), not the one right before it.
  (Session 19: exactly one step; one step between is enough.) With the register held at 0 and X set positive, 0,
  negative, positive before each, all four jumped.
- **0xE960 and 0xC020 write the second register too, and the next format 11 sees it.** At codes 2, 3, 8, 9, A and B
  with the register set before each block, the answers didn't follow the value set (which, one step late, their jump
  couldn't see): 0xE960 (X positive) answered "< 0" in all three tests, as if the block before had left −X, the
  value session 13 saw 0xE960 write; 0xC020 answered "0", the third register's value this session (its bits 6–4 = 2,
  session 16).
- **Sessions 16 and 17 fit, read this way.** Each format 11 sees the second register as the block before it left it:
  0xE960 writes −X (session 20: its coefficient << 16, 0 in 1.07's, less X), 0xC020 the third register, 0xE000 and
  0xC800 0 (session 14: bits 13 and 11 clear it), 0xC040 its coefficient << 8 (0), and 0xC100 apparently X (bit 8).
  Session 17's fourteen-block table follows block by block (0xC040 at 0x028, after 0xC100, jumped when X ≥ 0; 0xE960
  at 0x029, after 0xE960 at 0x028, when −X < 0). In session 16, a store showed the result of the X loaded on the
  sample before (the product is X held before the load), so "0" there meant X positive now: 0xE960 at 0x029 jumped
  then (−X < 0), and 0xC020 at 0x028 when X was 0.

So a format 11 step jumps forward by its address's bits 9–4 when the condition in bits 3–0 holds for the second
register as the step before left it, and writes the register itself, by its other first-halfword bits, for the next
one to test. The boot programs' last step, 0xC000 at 0x3F1, is code 1 (always) and 63 steps.

For session 19 ([checklist](../plans/wsp-probe-session-19.md)): whether the value format 11 tests is the second
register at the step before it (a step between the setting and the jump, then none), what format 11's bits 13, 11
and 8 each write (0xC100's X), and what codes 4 and 5 test.

### On the chip: probe session 19 (2026-12-15)

The nineteenth run ([checklist](../plans/wsp-probe-session-19.md)): outputs unplugged, no line input, core 1's
program cleared (64 steps) before every fill. All 22 parts ran with no error, and core 1's program and working RAM
read back at the end as at boot. The words at 0x2F0–0x2F6 read back as written; every skipped store read the
marker, and every store that ran held this test's value.

- **Format 11 is exactly one step late.** The second register set negative then positive (or the other way), then
  0, 1 or 2 plain steps (bit 15 clear, writing nothing), then 0xC000 at codes 8 (≥ 0) and 9 (< 0), each read three
  times:

  | Set | Plain steps | Code 8 (≥ 0) | Code 9 (< 0) | So the first jump saw |
  |---|---|---|---|---|
  | −, then + | 0 | – – – | – – – | − (and the second jump, three steps on, +) |
  | −, then + | 1, 2 | J J J | – – – | + |
  | +, then − | 0 | J J J | J J J | + (and the second −) |
  | +, then − | 1, 2 | – – – | J J J | − |

  A format 11 doesn't see what the step right before it wrote into the register; one step between is enough.
- **What a format 11 writes into the second register, by its first halfword's bits.** X set, the register set
  positive, then a format 11 at 0x000 (code 0, distance 0: it goes on to the next step either way) with
  coefficient 0x1000, a plain step, then 0xC000 at codes 2, 8, 9, A, 4 and 5:

  | Format 11 | X > 0 | X = 0 | X < 0 | Code 4 / 5 |
  |---|---|---|---|---|
  | 0xE000 (bit 13) | 0 | | 0 | – / J |
  | 0xC800 (bit 11) | 0 | | 0 | J / – |
  | 0xC100 (bit 8) | > 0 | 0 | < 0 | – / J |
  | 0xC030 (bits 6–4 = 3) | > 0 | 0 | < 0 | – / J |
  | 0xE960 (13, 11, 8, 6–4 = 6) | < 0 | > 0 | > 0 | – / J, but J / – for X = 0 |

  So bit 8 and bits 6–4 = 3 each put X there (session 16: 3 is the held word), and bits 13 and 11 alone each leave 0
  (session 14 saw the same from format 00). 0xE960 left the register positive with X = 0, so it isn't −X (session
  13): it is the register less X, 0x20000000 − X here (< 0 for X = 0x60000000, > 0 for 0 and for 0xC0000000). In
  sessions 13 and 16–18 the register held 0, or less than X, before it, which read the same as −X in those tests.
  (Session 20: no; it is the coefficient << 16 less X, and doesn't read the register.)
- **Codes 4 and 5 test another flag, which the write sets.** 4 jumped only after 0xC800 and after 0xE960 with X = 0;
  5 in every other case. A carry out of a subtraction (set when nothing is borrowed) fits both: 0xE960's 0x20000000
  − X borrows for X = 0x60000000 and for 0xC0000000 (taken unsigned) and not for 0; and 0xC800, if bit 11 alone is
  the register less itself, leaves 0 with no borrow. The others, which don't subtract, leave it clear. That's a
  reading of thirteen cases, not yet shown.

For session 20 ([checklist](../plans/wsp-probe-session-20.md)): the arithmetic format 11's bits choose, with the
second register set to several values before 0xE960 (is it S − X?), bits 13, 11 and 8 in each combination, and code
4 after subtractions that borrow and ones that don't.

### On the chip: probe session 20 (2026-12-15)

The twentieth run ([checklist](../plans/wsp-probe-session-20.md)): outputs unplugged, no line input, core 1's
program cleared (64 steps) before every fill. All 16 parts ran with no error, and core 1's program and working RAM
read back at the end as at boot. The words at 0x2F0–0x2F6 read back as written; every skipped store read the
marker (written five times), and every three reads agreed. Each case: X loaded, the second register set, a plain
step, a format 11 "writer" at 0x000 (code 0, distance 0) with coefficient 0x1000, a plain step, then 0xC000 at
codes 2, 8, A and 4.

- **The writer doesn't read the second register.** 0xE960 after the register set to 0x70000000, 0x20000000, 0 or
  0xE0000000 gave the same answers for each X: negative for X = 0x60000000; positive with code 4 for X = 0;
  positive without it for X = 0xC0000000. With coefficient 0x1000, that is 0x10000000 − X: the coefficient << 16
  (bits 6–4 = 6, session 15) less X. Session 13's 0xA0000000 was the same with 1.07's coefficient 0: 0 −
  0x60000000. Session 19's "the register less X" read a preset 0x20000000 where the chip used 0x10000000; both are
  positive, so the signs couldn't tell them apart.
- **Bits 13, 11 and 8 in each combination**, each after (register, X) = (0x20000000, 0x60000000), (0x70000000,
  0xC0000000) and (0, 0x60000000):

  | Format 11 | Wrote | Code 4 |
  |---|---|---|
  | 0xE000 (13) | 0, 0, 0 | never |
  | 0xC800 (11), 0xE800 (13, 11) | 0, 0, 0 | always |
  | 0xC100 (8), 0xE100 (13, 8) | > 0, < 0, > 0: X | never |
  | 0xC900 (11, 8), 0xE900 (13, 11, 8) | < 0, > 0, < 0: −X | never |
  | 0xE960 (13, 11, 8, 6–4 = 6) | < 0, > 0, < 0: 0x10000000 − X | never (X ≠ 0) |

  Bit 13 changed nothing here. Read together with sessions 15, 16 and 19: the write is a value chosen by bits 6–4
  (0 for 0, the third register for 2, X for 3, the coefficient << 8, 12 or 16 for 4, 5, 6, the result for 7),
  plus X with bit 8, or less X with bits 8 and 11; bit 11 alone subtracts 0. Code 4 is the carry out of that
  subtraction: set when nothing is borrowed (0 − 0; 0x10000000 − 0), clear when something is (0x10000000 −
  0x60000000, 0 − X for X ≠ 0) and after an addition. 0xC000 (none of these bits) left the register alone in
  sessions 18 and 19; 0xE000 wrote 0.
- **The arithmetic's lag test (mark 15) said nothing**: it varied the register before 0xE960, which doesn't read
  it.

So a format 11 step, read as a whole: it computes A ± X into the second register (A from bits 6–4, X with bit 8,
minus with bit 11, the carry kept), and jumps forward by its address's bits 9–4 if the condition in bits 3–0 held
for the register as the step before left it (the zero, sign and carry tests of session 18 and 19). 1.07's 0xE960 at
0x028 with coefficient 0, for instance, writes −X and jumps over one step when the register was ≥ 0 before it.

For session 21: whether bits 6–4 = 2, 7 and bit 8 add (the third register + X, the result + X), whether
format 00 steps write the register the same way (sessions 14–16 saw them do some of it), and what bit 13 does.
(Session 21: 7 adds and subtracts X as expected; 2 isn't settled.)

### On the chip: probe session 21 (2026-12-15)

The twenty-first run ([checklist](../plans/wsp-probe-session-21.md)): outputs unplugged, no line input, core 1's
program cleared (64 or 128 steps) before every fill. All 21 parts ran with no error, and core 1's program and
working RAM read back at the end as at boot. The words at 0x2F0–0x2F6 read back as written, and every three reads
agreed except where said. The observer: X loaded (0x60000000), the result 0x30000000, the format 10 steps under
test, then eleven steps with coefficient 0x1000 (× 0.125), each stored.

- **Format 10 at 0x008 writes the second register, and bits 3–0 = 8 multiply the coefficient by it.** The
  observer's step with bits 3–0 = 8 stored, in the order the tests ran:

  | Before it | Stored | So the register held (stored × 8) |
  |---|---|---|
  | nothing (mark 3) | 0 | 0 |
  | 0x8060 at 0x006 = 0x7FFF, then 0x8060 at 0x009 = 0 | 0 | 0 |
  | 0x8060 at 0x008 = 0x7FFF, then 0x8060 at 0x009 = 0 | 0x0FFFE000 | 0x7FFF0000: the coefficient << 16 |
  | 0x8060 at 0x006 = 0x4000 | 0x0FFFE000 | kept |
  | 0x8060 at 0x008 = 0x4000 | 0x08000000 | 0x40000000 |
  | 0x8060 at 0x009; then (after marks 9–11) 0x80E0 at 0x009, 0x8070 at 0x006; each = 0x4000 | 0x08000000 | kept |
  | 0x8030 at 0x008 = 0x4000 (bits 6–4 = 3) | 0x0C000000 | 0x60000000: X |
  | 0x8100 at 0x008 = 0, then 0x8200 at 0x009 = 0 | 0x0C000000 | kept, or 0 + X (bit 8) |
  | nothing, after marks 16–19 (mark 20) | 0 | 0 |

  So format 10 at 0x008 writes the value its bits 6–4 choose (6: the coefficient << 16; 3: X), as format 11's
  write does, and the register keeps it from one test to the next. It was 0 again at the end, after tests whose
  only register writes were format 11's into the second register, the last of them 0. That makes it the second
  register; a store with bits 12–10 = 2 after format 10 at 0x008 would show it directly. Format 10 at 0x006 and
  0x009 (0x8060, 0x80E0, 0x8070) changed nothing the observer sees. Session 11's "bits 3–0 = 8 halve" fits a
  second register of 0x30000000 then, the base's result copied there. (Session 22: confirmed by store 2; 0x006
  and 0x009 are conditions that didn't hold.)
- **The rest of the observer, the same in every mark:** bits 3–0 = 0, the product (0x0C000000); 1, 2, 9 and 10: 0;
  4 (the coefficient × K): 0, so K = 0 this session; 12: 0, where sessions 8 and 9 had half the product, so its
  factor comes with the session too (session 22: the result before it, here the step with 10's 0); kind 7 (bits 12–10 = 7): the product. Format 01 wrote 0. The plain step after
  it, which repeats the first one, wrote 0 too: X had changed. Format 01's third halfword (0x1000) is a second
  operand of kind 4 at 0x000, so format 01 loads its second operand (session 7 saw the first loaded, with both of
  kind 4), here a ring word holding 0.
- **Once, that ring word held data.** After 1.07's pair (0x8060 at 0x006 = 0x7FFF, then at 0x009 = 0; mark 4), the
  step after format 01 wrote 0xFFAEC394 and 0xFFC71D0C in the second and third reads (0 in the first): X about
  −0.020 and −0.014 of full scale, different each time, as audio would be. With 0x008 in place of 0x006 (mark 5),
  or 0x006 alone (mark 6), it stayed 0. A delay-memory read that the pair sets up, landing in the ring, would look
  like this; one mark doesn't show it. (Session 22: the pair writes no ring word; most likely a word 1.07 left in
  the unfilled ring.)
- **A program reads constants at 0x3C0–0x3DF, where the host reads 0.** Each word loaded and written back
  unchanged, after 0x2F5 and 0x2F3, which came out first and in order:

  | Address | Word | So |
  |---|---|---|
  | 0x3C0–0x3D7 | 0x00000100 << n, n = 0 to 23 | each bit of a 24-bit sample alone; 0x3D6, which every 1.07 effect reads, is 0x40000000 |
  | 0x3D8 | 0x7B94E400, 0x7B94DD00, 0x7B94CF00; later (mark 11) 0x7B726C00, 0x7B726800, 0x7B726400 | about 0.965, falling slowly |
  | 0x3D9 | 0x2394EF00, 0x5D94EF00, 0x7994EF00; later 0x6B276F00, 0x0B276F00, 0x13276F00 | different at every read |
  | 0x3DA, 0x3DB, 0x3DE | 0 | |
  | 0x3DC | 0x6487ED00 | π/4 |
  | 0x3DD | 0x56FC2A00 | e/4 |
  | 0x3DF | 0xFFFFFF00 | all 24 bits set (−1 LSB) |
  | 0x3E0–0x3FF | 0 | to a program too |

  After 1.07's pair at 0x006 and 0x009 (mark 11), the constants were the same, and 0x3D8 and 0x3D9 moved as they
  do anyway: no sign that format 10 changes what is there.
- **Format 11's bits 6–4 = 7 with bit 8 add X to the result; with bit 11 too, they subtract it.** The result
  ±0x08000000, X loaded, the writer, then 0xC000 at codes 2 (= 0), 8 (≥ 0) and A (> 0):

  | Result | X | 0xC170 wrote | 0xC970 wrote |
  |---|---|---|---|
  | −0x08000000 | 0x08000000 | 0 | < 0 |
  | −0x08000000 | 0x40000000 | > 0 | < 0 |
  | −0x08000000 | 0 | < 0 | < 0 |
  | +0x08000000 | 0x08000000 | > 0 | 0 |

  The result + X and the result − X, in all eight. (0xC170's first read showed 0 at two skipped stores: the marker,
  filled twice, hadn't reached that bank.)
- **Bits 6–4 = 2 (the third register) don't agree with themselves.** The result +0x08000000, then:

  | X | 0xC120 (+ X) wrote | 0xC920 (− X) wrote |
  |---|---|---|
  | 0x40000000 | > 0 | < 0 |
  | 0xC0000000 | < 0 | > 0 |
  | 0 | > 0 | 0 |

  0xC120 says the third register was positive and under 0x40000000 (session 16 saw 0x122D5C00); 0xC920, run in
  the next program, says it was 0 (every row fits 0 − X). Either the register changed between the two, or bits
  6–4 = 2 don't give the same value with bit 11. The controls without bit 8 (0xC020, 0xC070) were cut to fit the
  session, so there is no reading of the register alone to settle it. (Session 22: the register read 0 all session
  and every writer gave exactly A ± X; this 0xC120 case stays unexplained.)

So format 10, in the one shape tested at 0x008, is a register write like format 11's without the jump: the value
bits 6–4 choose, into the second register. What it does at 0x006 and 0x009, 1.07's other two addresses, still
shows nowhere the probe looks, except perhaps the ring word of mark 4. (Session 22: the address's low four bits
are a condition, and those two didn't hold.) Bits 3–0 = 8 multiply the coefficient by the
second register, which explains their changing from session to session. And the programs read a table of constants
and two moving values at 0x3C0–0x3DF that the host can't see.

**A related chip.** No WSP datasheet turned up. The closest documented relative found is Roland's CSP, the effects
chip of the JD-990 and JV-2080, emulated in gearmulator (`source/ronaldo/custom_chips/csp`; GPLv3, read for ideas
only). It shares with the WSP a program window at 0x1000 + 4n with three instruction bytes and a 16-bit coefficient
a step, 24-bit data with a 24 × 16 multiplier, data memory addressed from a moving position, and effects that
arrive a few steps late. In the CSP, stores to 0x170–0x1FF set hidden registers (delay-memory latches and variable
coefficients), which is why this session tested format 10 that way. Its delay-memory scheme, checked against
1.07's programs, didn't fit the WSP. Roland's older ESP is a more distant relative.

Open for session 22: the second register read directly after format 10 at 0x008 (a store with bits 12–10 = 2);
format 10 at 0x006 and 0x009 with the ring watched (mark 4's data) and with stores 2 and 3 after; the third
register read alone before and after 0xC120 and 0xC920; bits 3–0 = 12 against the second and third registers.

### On the chip: probe session 22 (2026-12-15)

The twenty-second run ([checklist](../plans/wsp-probe-session-22.md)): outputs unplugged, no line input, core 1's
program cleared (128 steps) before every fill. All 15 parts ran with no error, and core 1's program and working RAM
read back at the end as at boot. The words at 0x2F0–0x2F6 read back as written, and all three reads of every part
were the same. Format 10 blocks: X = 0x60000000, the result 0x30000000, the second register preset to 0x10000000,
a plain step, format 10, a plain step, then a store with bits 12–10 = 2 ("store 2"; store 3 the third register).

- **Format 10 at 0x008 writes the second register, as format 11 does.** Store 2 after each, coefficient 0x4000
  unless said:

  | Format 10 at 0x008 | Store 2 | So |
  |---|---|---|
  | none | 0x10000000 | the preset holds |
  | 0x8060 (bits 6–4 = 6) = 0x4000, 0x7FFF, 0 | 0x40000000, 0x7FFF0000, 0 | the coefficient << 16 |
  | 0x8000 (0) | 0 | 0 |
  | 0x8010 (1) | 0x10000000 | left alone |
  | 0x8020 (2) | 0 | the third register (0 this session) |
  | 0x8030 (3) | 0x60000000 | X |
  | 0x8040 (4), 0x8050 (5) | 0x00400000, 0x04000000 | the coefficient << 8, << 12 |
  | 0x8070 (7) | 0x30000000 | the result |
  | 0x80E0 (bit 7, 6) | 0xC0000000 | −(the coefficient << 16), or that with bit 31 set |
  | 0x8100 (bit 8) = 0 | 0x60000000 | 0 + X |
  | 0x8900 (bits 11, 8) = 0 | 0xA0000000 | 0 − X |
  | 0x8800 (bit 11) = 0 | 0 | 0 − 0 |
  | 0x8160, 0x8960 = 0x1000 | 0x70000000, 0xB0000000 | 0x10000000 + X, − X |
  | 0x8200 (bit 9) = 0 | 0 | as 0x8000 |
  | 0xA060 (bit 13) | 0x40000000 | as 0x8060 |

  Bits 6–4, 8 and 11 are format 11's (session 20). A store right after format 10 already read 0x40000000: no
  step of lag. Bit 7, which only 1.07's 0x80E0 sets, negates the value, if it isn't bit 31 alone; 1.07's
  0x80E0 with 0x7FFF would give −0x7FFF0000.
- **The address's low four bits are a condition, as in format 11, and format 10 writes only when it holds.**
  0x8060 = 0x4000 at other addresses, the second register 0x10000000 (positive) before each:

  | Address | 0x000 | 0x004 | 0x006 | 0x007 | 0x008 | 0x009 | 0x00A | 0x00F | 0x018 | 0x108 |
  |---|---|---|---|---|---|---|---|---|---|---|
  | Code | 0 | 4 | 6 | 7 | 8 (≥ 0) | 9 (< 0) | A (> 0) | F | 8 | 8 |
  | Wrote | – | – | – | W | W | – | W | W | W | W |

  (0x006 and 0x009 from marks 8–11, which left the preset alone.) This matches format 11's codes (session 18) for 4
  (the carry, clear after an addition), 6 (never), 7 and F (always), 8, 9 and A, but not for 0, which jumps
  always in format 11 and didn't write here. Bits 9–4 count nothing: 0x018 and 0x108 wrote like 0x008, and the
  step after was not skipped. So session 21's format 10 steps at 0x006 and 0x009 changed nothing because their
  conditions failed: 6 never held, and the register was never negative before 0x009. 1.07's pairs read as
  clamps: "if 6, the register takes 0x7FFF0000; if it is < 0, 0" (or −0x7FFF0000, with 0x80E0). Code 6 never held
  in any test so far; an overflow flag, set by arithmetic that saturates, would fit that use.
- **1.07's pair writes nothing to the ring.** The ring filled with 0x00C3C300, then no format 10, 1.07's pair
  (0x006 = 0x7FFF, then 0x009 = 0), each alone, the pair the other way round, and 0x008 = 0x7FFF with 0x009 = 0:
  no ring word changed in 100 ms, the twelve ring words loaded after it read the marker, and stores 3, 2 and 1
  read 0, the preset (0x7FFF0000 after 0x008) and 0x30000000. Session 21's data in the ring after the pair was not
  from the pair; that session didn't fill the ring, so it was most likely a word 1.07's boot program left there.
- **The third register was 0 all session, and each writer gave exactly A ± X.** Store 3 read 0 before, after
  every block and at the end, in marks 3–6, 13 and 14 alike:

  | X | 0xC020 | 0xC120 | 0xC920 | 0xC820 | 0xC070 | 0xC170 | 0xC970 |
  |---|---|---|---|---|---|---|---|
  | 0x40000000 | 0 | 0x40000000 | 0xC0000000 | 0 | 0x30000000 | 0x70000000 | 0xF0000000 |
  | 0 | 0 | 0 | 0 | 0 | 0x30000000 | 0x30000000 | 0x30000000 |

  The third register (0) plus or minus X, and the result (0x30000000) plus or minus X, the same at the start and
  the end. Session 21's 0xC920 fits a third register of 0; its 0xC120 with X = 0, which read positive, still
  doesn't, unless the register held a positive value during that one test.
- **Bits 3–2 of the first halfword choose what the coefficient multiplies.** The steps with bits 3–0 = 12 and 8
  (coefficient 0x1000), with the second register set to 0, 0x40000000 and 0xC0000000, the same for X = 0x60000000
  and 0x08000000:

  | Second register | 0 | 0x40000000 | 0xC0000000 |
  |---|---|---|---|
  | 8 stored | 0 | 0x08000000 | 0xF8000000 |
  | 12 stored | 0xFF000000 | 0 | 0x01000000 |
  | The result before the step with 12 | 0xF8000000 | 0 | 0x08000000 |

  8 is the coefficient × the second register. 12 is the coefficient × the result as the step before left it:
  each block's step with 12 followed the previous block's step with 8, so it saw 0xF8000000, 0, 0x08000000 (the
  first block's "previous" is the last block of the sample before). Sessions 8 and 9's "half the product" was the
  coefficient × the base's result, X × 0.5; session 21's 0 followed a step that wrote 0. With 0 (the held word X)
  and 4 (K, still unidentified), bits 3–2 pick the multiplier's other input: X, K, the second register, the
  result.

So the WSP has three registers a program writes besides the data memory: the result (each product), the second
register (formats 10 and 11: A ± X; format 00 with bits 6–4 = 2 to 7: A), and the third, which none of our steps
has written. Format 10 is a conditional write of the second register: format 11's write without the jump, made only when
the address's condition holds. Format 11 writes always and jumps on the condition.

Open after this session: what code 6 tests (overflow?) and why code 0 differs between formats 10 and 11; K, bits
3–0 = 1, 2, 9 and 10, and bits 12–10 = 5 and 6; what writes the third register; and where the audio comes in and
goes out, which running 1.07's effects needs.

### On the chip: probe session 23 (2026-12-15)

The twenty-third run ([checklist](../plans/wsp-probe-session-23.md)), for the [WSP run
milestone](../plans/wsp-run-milestone.md): the fields 1.07's Filter+Drive uses that no session had measured.
Outputs unplugged, no line input, core 1's program cleared (64 steps) before every fill. All 32 parts ran with no
error, and core 1's program and working RAM read back at the end as at boot. The words at 0x2F0–0x2F7 read back as
written, and all three reads of every part were the same. Each part ran one step under test in a full observer:
data memory 0x000–0x2EF filled with 0x00C3C300, X = 0x60000000, the result 0x30000000, the second register
0x10000000, a plain step, the step under test, a plain step, then stores of the result, the second and third
registers and X, and every changed word of 0x000–0x2EF. Besides 0x200–0x243 (written from outside, session 1) and a
few zeros in the first part, no word changed in any part. The third register held 0xFFFFF200 at the start.

- **Kinds 5, 6 and 7 change nothing a program or the host can see.** At 0x2F7 with bits 6–4 = 7 and bit 15 clear,
  with bit 15 set and a coefficient, and at ring address 0x010: X, the result, the second and third registers and
  every data word were as after a plain step (kind 4, beside them, loaded 0x20000000). They neither load nor store
  data memory. Accesses to the delay memory, which the probe can't see, would look like this.
- **"K" is a data word, R, and bits 1–0 multiply by its top 16 bits** (session 24: R and V are latches, which
  held 0x00C3C300 here because every word did). With the whole ring holding 0x00C3C300, call
  that word R and its top 16 bits V (0x00C3, as a Q15 coefficient):

  | Step (first halfword), coefficient 0 unless said | Result | Fits |
  |---|---|---|
  | input K, bit 15 set, coefficient 0x4000 (0x0074) | 0x0061E180 | R × 0.5 |
  | input K, bits 1–0 = 1 (0x0005) | 0x00012A3B | R × V |
  | input the second register, bits 1–0 = 1 (0x0009) | 0x00186000 | 0x10000000 × V |
  | input the second register, bits 1–0 = 3 (0x000B) | 0xFFFFFFEA | the third register (−3584) × V |
  | input X, bits 1–0 = 2 (0x0002, 0x0072) | 0xFF3D673B | R × (V − 1.0): X not used |

  Each is exact to the bit. So bits 1–0 swap the step's coefficient for one read from data memory (as the CSP's
  "variable coefficients"), and bits 1–0 = 2 and 3 also change the input. K, which changed from session to session
  (sessions 9–12), was R: whatever data word it reads, which differed each session. Which word R is, and whether
  V comes from the same one, the uniform fill can't tell; the step's own address in the ring is the nearest guess.
- **Format 00's bits 8, 9, 12 and 7 work on the second register's write.** Each with bits 6–4 = 7 (the result,
  0x30000000), bit 15 clear:

  | Bit | Second register | Third register | So |
  |---|---|---|---|
  | 8 (0x0170) | 0x7FFFFFFF | kept | the result + X, saturated (0x90000000 doesn't fit) |
  | 9 (0x0270) | 0x30C3C300 | kept | the result + R |
  | 12 (0x1070) | kept | 0x30000000 | the write goes to the third register |
  | 7 (0x00F0) | 0xD0000000 | kept | −(the result): bit 7 negates (session 22's 0x80E0) |

  With bits 6–4 = 0 and the result as input, bit 15 set (0x010C, 0x020C, 0x030C): bit 8 wrote 0 + X; bit 9, and
  bits 9 and 8 together, wrote 0 + R; the product was the result × 0.5 each time. And 0x1078 (bit 12, the second
  register as input, bit 15 set) wrote the result into the third register while its product took the second
  register × 0.5. So bit 12 is what reaches the third register, which no session had seen written (session 13's
  "bit 12 clears it" was 0 written there).
- **Code 6 isn't the result's overflow, and E isn't its opposite.** Format 10 0x8060 at 0x006 right after a
  product that saturated (the result 0x7FFFFFFF) and after one that didn't, and at 0x00E after a saturating one:
  none wrote. 6 and E have never held.
- **One write unexplained.** After the K step of the table (0x0074, kind 2 at 0x2F7), the third register held
  0x60000000, X's value, and kept it; that step has no bit 12. The step stored the second register as it stood
  before the step (0x10000000) at 0x2F7, as the model has it.

So, with session 22, every field Filter+Drive uses has a reading except kinds 5–7 (likely the delay memory) and
code 6. What the multiplier takes: bits 3–2 pick X, R, the second register or the result; bits 1–0 = 1 swap the
coefficient for V, 2 make it R × (V − 1), 3 the third register × V. What the second register takes: bits 6–4 pick
A, bit 7 negates it, bits 8 and 9 add X or R (bit 11 subtracts), saturated; bit 12 sends it to the third register.

Open after this session (session 24: R and V come from latches, not the step's address): which data word R and V come from (a ring of distinct words would say); kinds 5–7 against
the delay memory; the third register's write in the K step; code 6.

### On the chip: probe session 24 (2026-12-15)

The twenty-fourth run ([checklist](../plans/wsp-probe-session-24.md)), for the [WSP run
milestone](../plans/wsp-run-milestone.md): the three readings the core model still guessed for Filter+Drive. All 21
parts ran with no error, all three reads of every part agreed, and core 1's program and working RAM read back at the
end as at boot. The ring was filled in four quarters by absolute address (0x01000000 to 0x04000000), 0x244–0x2EF
with 0x05000000; in parts 4–16 the working RAM's three blocks of 64 with 0x0A000000, 0x0B000000 and 0x0C000000, and
words 0x03 and 0x23 of each marked (0x0A030000, 0x0A230000, …).

- **Code 6 is the second register's overflow; E is its opposite.** Format 10 0x8060 (= 0x4000) at 0x006 wrote
  0x40000000 after the second register's sum saturated (0x30000000 + 0x60000000 with bit 8: 0x7FFFFFFF), and
  didn't after a sum that fits (0x38000000). At 0x00E after a saturated sum it didn't. With session 23 (a saturated
  product sets nothing), the flag is the register write's, not the multiplier's.
- **R is not the word at the step's address: it is a latch.** In part 3 the R input gave 0xFFFFE400 (R × 0.5 × 2,
  so R = −7168) at ring 0x010, at 0x010 with coefficient 0x4080 (0xFFFFE3C8, R × 1.0078), at 0x2F7 (0x20000000) and
  at 0x2F8 (0x12340000): one value, held by no word we wrote. It stayed through the next part, a plain program, and
  changed only in parts with a kind 5, 6 or 7 step; between them it carried from one program to the next (part 20,
  without such a step, read what part 16 left). Session 23's ring held 0x00C3C300 everywhere and its kind 5–7 parts
  ran first, which is why R looked like the word at the address. Sessions 9–12's K changing between sessions fits
  too: the latch held whatever 1.07 left in it.
- **Bit 9 adds a second latch, B, and V is B's top half** (session 25: V is a third latch's, C's, set here from the
  same word as B). In part 3 bit 9's write (0 + B) gave 0xFFFFF200, not
  R's 0xFFFFE400. In part 20, with R = 0x03000000 and B = 0x04000000, the second register (0x40000000) × V gave
  0x02000000: 0x40000000 × 0x0400 / 0x8000, B's top half, not R's (0x01800000). Part 3's second register × V gave
  0, which neither latch's top half (0xFFFF) gives: not understood.
- **Which kind sets which latch, from where: open.** R and B after each part:

  | Part | Step | R | B |
  |---|---|---|---|
  | 3, 4 | none | 0xFFFFE400 | 0xFFFFF200 |
  | 5 | kind 5 at 0x0C3 | kept | 0x01000000 |
  | 6 | kind 6 at 0x0C3 | 0x03000000 | kept |
  | 7 | kind 7 at 0x0C3 | 0x02000000 | kept |
  | 8 | kind 5, bit 10 | kept | 0x02000000 |
  | 9–11 | kind 6, 7 with bit 10; kind 7 with a product | 0x03000000 | 0x01000000 |
  | 13, 14 | kind 7 at 0x0E3; kind 6 with bit 10 | 0x03000000 | 0x01000000 |
  | 15 | kind 7, then kind 5, bit 10, at 0x0C3 | 0x03000000 | 0x04000000 |
  | 16 | kind 7 at ring 0x020 | 0x03000000 | 0x04000000 |

  Kind 5 setting B and kinds 6 and 7 setting R fits every part but 9. The values are ring quarter values, or the
  working RAM's word 3 (0x030000) moved up 8 bits: the 24-bit working RAM (below) lost the block byte the marks
  were told apart by, and the ring's position at each part isn't known. A ring of more distinct words and markers
  within 24 bits will say.
- **Kinds 5–7 don't write the working RAM,** and nothing else moved it during a part: every word read back as
  written, in all thirteen parts.
- **The working RAM holds 24 bits.** 0x0A000000 read back 0x00000000 and 0x0A030000 0x00030000: the top byte is
  dropped (the host's word, at least).
- **A plain load at 0x0C3 reads the ring** (0x04000000), not the working RAM.

Open after this session: which word each latch takes, and whether in the same pass; kind 6 with bit 10 and B;
part 3's V (session 25: C held 0). And first-halfword bit 10 (session 25: bits 10–8 pick the addend), which no session had measured: Filter+Drive sets it in 56 steps, and the
field count of the [run milestone](../plans/wsp-run-milestone.md)'s step 1 left it out. Run on the model with the
latches, Filter+Drive's input reaches the second register and is overwritten at the next step with bit 10.

### On the chip: probe session 25 (2026-12-15)

The twenty-fifth run ([checklist](../plans/wsp-probe-session-25.md)): which word the latches take, and first-halfword
bit 10. All 17 parts ran with no error and core 1 read back at the end as at boot. The ring was filled in sixteen
blocks of 32 words ((i + 1) × 0x00110000 by absolute block), and each part loaded the words its steps used in the
same pass, so their values were known. In every part all 512 ring words read back as filled: no kind writes the
ring.

- **Kind 5 sets B, kind 6 sets R, and kind 7 sets a third latch, C, each to the word at the step's address.** B
  took the word every time (seven parts), and R with kind 6 every time (three parts, at 0x0C3 and ring 0x020;
  with bit 10 too). Kind 7 left R as it was in six parts, and in three (0x0C3, 0x0E3, 0x2F8) changed it to a ring
  word that wasn't the one at its address; that is open. B and the R input took effect within the pass.
- **V is C's top half, and bits 1–0 = 2 are B × (V − 1.0).** With B = 0x00880000 and C set by kind 7 from a word
  0x00770000, the step 0x0002 gave 0xFF787E70: 0x00880000 × (0x0077 − 0x8000) / 0x8000, exact. Session 24's part
  20 (C and B set from one word) and its part 3 (V = 0 while B wasn't: C held 0) fit.
- **Bits 10–8 are one field: what the register write adds.** With the result 0x30000000, the second register
  0x10000000, X 0x60000000 and the third register 0x11E3C000: 0x0470 (A = the result, field 4) wrote 0x40000000,
  the result + the second register; 0x0400 (A = 0) wrote 0x10000000; 0x0570 (field 5) 0x41E3C000, the result + the
  third register; 0x0C70 (field 4, bit 11) 0x20000000, the result − the second register. With sessions 13 and 23:
  1 adds X, 2 B, 4 the second register, 5 the third. Session 23's 3 (0x030C) added a latch while all three were
  equal; 6 and 7 are unmeasured. (Session 26: 3 adds R, 6 and 7 the second and third registers.) Filter+Drive uses all seven.

Open after this session: fields 3, 6 and 7 of bits 10–8; kind 7's change to R (both answered by session 26).

### On the chip: probe session 26 (2026-12-16)

The twenty-sixth run ([checklist](../plans/wsp-probe-session-26.md)): values 3, 6 and 7 of bits 10–8, and kind 7's
change to R. All 26 parts ran with no error and core 1 read back at the end as at boot. Three steps ran all
session, adding 0x100 to the third register each sample and storing it in ring word 0; the ring read back as the
ramp that makes (each word 0x100 below its newer neighbour), so the ring value a step takes says where it came
from.

- **Bits 10–8 = 3 add R; 6 adds the second register and 7 the third, as 4 and 5 do.** With C, R and B set from
  0x08000000, 0x02000000 and 0x04000000, X 0x60000000, the result 0x30000000 and the second register 0x10000000:
  0x0300 wrote 0x02000000, 0x0600 0x10000000, 0x0700 the third register (the count); with the result (bits 6–4 =
  7) 0x32000000, 0x40000000 and 0x30000000 + the count; 0x0B70 (bit 11) 0x2E000000. So with bit 10 set, bit 8
  picks the second or the third register and bit 9 is ignored. Value 3 still adds R when the same step loads X
  (kind 4) or sets B (kind 5), and 6 still adds the second register with a load: the word the step reads doesn't
  enter.
- **Kind 7 doesn't change R.** With R set to 0x02000000 first, kind 7 at ring 0x0C3 and at 0x2F3, 0x2F4, 0x2F8,
  after a kind 5, twice in a row, and read one and three steps on: R stayed 0x02000000 in every part. Without that,
  kind 7 left R at the value it had before the session (0xFFFFEE80) in two parts. Session 25's changes happened
  between parts, while the program was being rewritten, not within a pass.
- **With the X input, bits 1–0 = 1 take C's low half, as an unsigned fraction.** (Session 27: the step had bit 15,
  and that is what picks the low half.) After kind 7 at ring 0x0C3, 0x0E3
  or 0x0C3 again, X × V read 0x3F600000, 0x49200000 and 0x0C000000 (X = 0x60000000): X × 0xA900, 0xC300 and
  0x2000 / 0x10000, and those are the low halves of the ring words at the addresses (within the sample or two
  between the probe's reads). After kind 7 from words whose low half is 0 (0x00330000, 0x00880000, 0x12340000,
  0x08000000), it read 0, though their top halves aren't 0. Session 23 (R, second and third register inputs, all
  latches assumed equal) and session 25 (bits 1–0 = 2) fit C's top half instead; the input, or the mode, may pick
  which half.
- **Bits 1–0 = 2 with bit 15 and coefficient 0 wrote 0**, where B × (V − 1.0) isn't 0 whichever half V is. The
  plain product (X × 0) fits; so does the special product times the coefficient.

With these in the model, Filter+Drive's response barely moves (the run milestone's table). Taking C's low half for
the R and second-register inputs as well makes it saturate, so those steps probably do take the top half.

Open after this session: which half of C bits 1–0 = 1 take with the R and second-register inputs (1.07's Filter+Drive
uses only these two, 20 steps a sample), and what bits 1–0 = 2 make with bit 15 and a coefficient (11 steps). Session 27
answered both, and showed the low half came from bit 15, not from the X input.

### On the chip: probe session 27 (2026-12-16)

The twenty-seventh run ([checklist](../plans/wsp-probe-session-27.md)): which half of C each bits 1–0 mode takes.
All 8 marks ran with no error and core 1 read back at the end as at boot. With X 0x60000000, the result 0x30000000,
the second register 0x10000000, the third 0x08000000, R 0x40000000 and B 0x04000000, C was set from 0x1000C000,
0x60002000, 0xC0004000 and 0 (top halves 0.125, 0.75, −0.5, 0; low halves 0xC000, 0x2000, 0x4000, 0), and each
part ran twelve steps whose products were stored:

| Step (bits 1–0, input, bit 15, coefficient) | C = 0x1000C000 | 0x60002000 | 0xC0004000 | 0 |
|---|---|---|---|---|
| 1, result | 0x06000000 | 0x24000000 | 0xE8000000 | 0 |
| 1, X | 0x0C000000 | 0x48000000 | 0xD0000000 | 0 |
| 1, R | 0x08000000 | 0x30000000 | 0xE0000000 | 0 |
| 1, second register | 0x02000000 | 0x0C000000 | 0xF8000000 | 0 |
| 1, X, bit 15, 0.5 | 0x48000000 | 0x0C000000 | 0x18000000 | 0 |
| 2, X | 0xFC800000 | 0xFF000000 | 0xFE000000 | 0xFC000000 |
| 2, second register | 0x01000000 | 0x01000000 | 0x01000000 | 0x01000000 |
| 2, X, bit 15, 0.5 | 0x02000000 | 0x02000000 | 0x02000000 | 0x02000000 |
| 2, X, bit 15, 0.25 | 0x01000000 | 0x01000000 | 0x01000000 | 0x01000000 |
| 2, second register, bit 15, 0.5 | 0x04000000 | 0x04000000 | 0x04000000 | 0x04000000 |
| 3, second register | 0x01000000 | 0x06000000 | 0xFC000000 | 0 |
| 3, X | 0x00800000 | 0x03000000 | 0xFE000000 | 0 |

A sixth part, C set from a ring word filled with 0x1000C000, gave the first column again: kind 7 reads the ring as
it reads 0x200–0x37F.

- **Bits 1–0 = 1: the input × V, C's top half, signed, for all four inputs.** With bit 15 the product is X × C's low
  half as an unsigned fraction (0.75, 0.125, 0.25), and the coefficient is unused. Session 26's readout step had bit
  15 set: that, not the X input, is why it saw the low half.
- **Bits 1–0 = 2 and 3 don't use the input bits 3–2 pick: the X input gives B, the second register's gives the third
  register.** 3 is that register × V. 2 with bit 15 is that register × the coefficient (B × 0.5, B × 0.25, the third
  register × 0.5). 2 without bit 15 is B × V with its sign bit set: −0.875, −0.25, −0.5 and −1.0 here, which is V −
  1.0 for V ≥ 0 (session 25's case). With the second register's input and no bit 15 it gave 0x01000000 whatever C
  held, which nothing above explains; 1.07's Filter+Drive doesn't use it. (Session 46: it is the third register ×
  0.125.)



### On the chip: probe session 30 (2026-12-16)

The thirtieth run ([checklist](../plans/wsp-probe-session-30.md)): all 17 marks, no error; core 1 read back at the end
as at boot. DELAY wasn't on when it ran, so part A (marks 1–6, reads only, meant to watch 1.07 move Delay's taps as
TIME turned) read core 1 with no effect: all zeros. In the emulator, opening the probe with DELAY on keeps Delay's
table, so a run with it on will show it.

- **Format 01's two operands share one word when both reach 0x200 up.** With the ring filled with 0x0C003000: a load
  of 0x2F7 (0x50000000) beside a kind 7 at 0x2F4 (0x20000800) left C = 0x50000000; swapped, X and C both took
  0x20000800; beside a kind 5 or 6, B or R took 0x50000000; a store of the result (0x30000000) beside a kind 7 left
  C = 0x30000000. So the second operand takes the first's word, the word it reads or the register it stores, and
  session 29's second store landed nowhere. With one operand in the ring and one at 0x200 up (a load of ring 0x010
  beside kind 7 at 0x2F4; a load of 0x2F7 beside kind 7 at ring 0x044) each took its own word, and a kind 7 at ring
  0x0F4 alone took the ring's marker. Two operands both in the ring weren't tried; 1.07's Delay has six a sample (a
  load beside a latch) and works only if each takes its own word.
- **The delay memory, port 0x309:** with Delay's table and a count stored at 0x309 each sample, 0x30E and 0x30F
  returned it 88,202 samples later (two reads, ±1): 0x4B886 − 0x36000 = 0x15886 = 88,198, and 4 samples more, as 0x308
  to 0x30C in session 29. The count + 0x40000000 stored at 0x30A and the count negated at 0x30B came back at no read
  port in 2.6 s (their table words, 0x24C000 and 0x24E000, are no read port's). The table didn't move.

### On the chip: probe session 31 (2026-12-16)

The thirty-first run ([checklist](../plans/wsp-probe-session-31.md)): all 9 marks, no error; DELAY on, TIME turned
fully left before the probe opened and turned to fully right while it watched; core 1 read back at the end as at boot.

- **Nothing moved while the probe ran.** Over 80 reads (16 s), Delay's table, the delay ports' table words and steps
  0–99 stayed the same: 1.07 doesn't act on knobs while the probe holds the CPU.
- **TIME, turned before, set the read taps.** All four read taps sat 4132 samples behind their writes (0x30C/0x30D
  behind 0x308, 0x30E/0x30F behind 0x309), where the table sessions 29 and 30 wrote (the emulator's) had 88,198. With
  the 4-sample latency that is 4136 samples, 93.8 ms. This is the first table 1.07 itself set on the chip. Steps 57
  and 63 held the positive direction.
- **How 1.07 changes the taps** (seen in the emulator, which logs the CPU's WSP accesses): on each TIME change it
  writes one tap of each pair (0x3019 or 0x301A, and 0x301B or 0x301C, taking turns) and flips the direction of steps
  57 and 63 (positive toward 0x3019/0x301B), so the WSP crossfades from the old tap to the new one in about 10 ms.
  When DELAY is switched on it writes a 1 s distance, then the one TIME gives.
- **The distance is TIME's note at the current tempo**, in whole samples, capped at 2 s, minus 2: the tap word is the
  write word plus that. With a tempo of 120 (a 2 s tone imported on a pad and played, in the emulator), `t32` gave
  2754 (a 32nd note, 2756.25 samples), the knob's middle `t8t` 7348 (an eighth-note triplet, 7350) and `t1` 88,198 (a
  whole note, 88,200, the cap). With no tempo (a freshly formatted card, the Play page showing `---`) every note gives
  the cap, which is why the emulator, booted on such a card, always gave 2 s. The chip's 4132 is a 32nd note at 80:
  4134.4 samples. The unit's card has pad A1 at 80.0 (PAD_INFO.BIN, the pad's record: the words at 0x18 and 0x1C both
  800, BPM × 10; empty pads have 120.0), and the unit takes its tempo from the first pad when it reads the card. The echo comes back 2 samples after the note's length (−2 in the table, +4 latency).

On the model, `wsp-run --delay-distance 4132` sets the four read taps as the chip had them. An impulse through Delay
then comes back every 0.094 s, each echo half the one before (FEEDBACK at 12 o'clock).

### 1.07's Filter+Drive on the core model

With sessions 1–27 in the core model (`wsp_core.rs`), core 1's Filter+Drive program, as the emulated firmware
leaves it, runs offline (`four0four-next-emu wsp-run`) with no guess left on its signal path, and behaves as the
Reference Manual describes the effect: a four-pole-like resonant low-pass whose cutoff follows CTRL 1 from about
0.7 kHz to fully open, a peak at the cutoff that CTRL 2 raises to +30 dB, and gain into a clipper with CTRL 3
(`docs/plans/wsp-run-milestone.md`, step 3, has the table). It reads its input at 0x205 and 0x207 and stores its
output at 0x214 and 0x216. Two things a run has to allow for: the program fades its output in over a few thousand
samples after the effect is switched on, and the firmware keeps an effect's stored settings until a knob moves.

### 1.07's Isolator on the core model

Isolator (FX 4) reads its input at 0x201 and 0x203 and stores its output at 0x210 and 0x212. It splits each channel
into three bands, scales each by a gain word that eases toward its knob's setting, and sums the bands. Probe session
28 (2026-12-16; all 7 marks, no error) measured the step forms it needed:

- **Bits 6–4 = 1 are the second register**, with an addend too (0x0110 wrote 0x10000000 + X), and also when bit
  12 sends the write to the third (0x1110 wrote the second register + X there, not the third + X).
- **Bits 1–0 = 3 with bit 15 take C's low half**, unsigned, as 1 does; the coefficient is unused.
- **A register write takes a low-half product's result >> 15**: after X × the low half × 4 = 0x18000000 (stored
  whole by the next step), a bit-12 write of the result put 0x00003000 in the third register (0x1800, 0xFFFF for
  the other two C words). So C works as a 32-bit coefficient: the top half's product, plus the low half's >> 15.

With these, Isolator is flat at 0 dB with the knobs at 12 o'clock, left and right alike; each knob removes its
band at 0 and raises it 12 dB at 1023 (table in `docs/plans/wsp-run-milestone.md`, step 7).

### 1.07's DJFX Looper on the core model (2026-12-17)

DJFX Looper (FX 5) reads its input at 0x201 and 0x203 and stores its output at 0x210 and 0x212, as Isolator does.
Its table in working RAM has the control word (0x1F8808; Delay's ends in C) and two write words, 0x220000 for 0x308
and 0x222800 for 0x309, 10,240 words apart; it has no read word, which is why the model gave silence. The knobs
change only coefficients.

- **How it reads.** Four times a sample the program puts an address in the second register (word address from bit
  12 up, a fraction below), then a kind-0 step at 0x200 plus a port (0x20A, 0x210, 0x20D, 0x213), then reads that
  port and the next two as C, X and B (latches). Kind 0 does nothing else in the model, so the step looks like the
  read's request; the two words and the fraction make sense as two neighbouring samples and how far between them.
- **What the addresses do** (on the model, with the rule below). With the loop off and SPEED 1.0, the address stays
  2 words past 0x308's write word: the live signal. With the loop on, SPEED 0.0 adds one word a sample, so the read
  stays still in the memory as the pointer moves; −1.0 adds two, playing backward; the address jumps back by the
  loop's length when it reaches the end. A third address (0x20D) eases over about a second toward a limit that LEN
  sets.
- **The model's rule** (`wsp_core.rs`; session 32 measured it at one address, session 35 at the four ports 1.07
  uses and other addresses; other ports are counted as a guess): a kind-0 step at 0x20A–0x21F takes the second register as that group's read address; at the end of each
  sample the port gets the delay memory's word at the pointer plus the word address, with a 4-sample read latency
  (one more than the table's read ports), the next port the word after, and the third port the fraction (12 bits,
  at the top of V). Delay and Voice Trans also have kind-0 steps there, two a sample; Delay's output stays bit for
  bit the same, Voice Trans's changes but still passes its input at about its own level.
- **Result.** In the emulator, a tone played on a pad with the loop turned on while it plays keeps sounding at the
  same level after the pad stops (`tests/wsp_effects.rs`). With SPEED at 0.0 the output is silent, loop on or off.
  On the unit (session 32) both hold, and SPEED behaves as on the model: silence at 0.0, backward at −1.0.

### Core 0, the mixer, in the emulator (2026-12-21)

With session 55's rule the core model had every form core 0 uses, so the emulator now runs 1.07's mixer in place of
its own sum. That took finding which words are its inputs and outputs, and one more rule.

- **The block's channels** are at 0x3F0–0x3F7 in plain order, channel c at 0x3F0 + c, a 16-bit sample in the top
  half. Session 44's pattern run again on the model gives 0x2B29D194 at 0x20C and 0x40A9BC14 at 0x20E, where the
  chip had 0x2ABA–0x2B72 and 0x4037–0x40FA in the top half: that session's open question is settled. Bus 2/3 is
  summed into bus 0/1 there, × 43/32.
- **What the CPU gets back** (channels 0/1 of a block from the WSP) is 0x3E0/0x3E1, stored by steps 553 and 554, 24
  bits. It goes through a high-pass near 1 Hz, as session 44 saw.
- **What the converters play** is 0x2C4/0x2C5 (steps 634 and 635, and 656 and 657).
- **While resampling**, 1.07 raises the way back by 6 (steps 546 and 547) and the way out too (588 and 589), then
  takes the way out down again by 6 (631 and 632: the step at 0x19DC the stand-in watches). What is heard keeps its
  level: 5612 before and 5607 while resampling, RMS, for one tone.
- **The line input** is at 0x2C2/0x2C3, scaled by a level in the ring (0x037) that rests at −1.0 with EXT SOURCE on
  and at 0 with it off. Sampled through core 0 a tone comes back at its own level (within 0.02 dB). No recording of
  a known signal on the unit confirms that level yet.
- **Format 10 can stop a ramp at 0.** Core 0 ends its level ramps with the second register written to itself,
  condition 1, and the second halfword's bits 12–10 = 1, which session 41 hadn't tried (it had them at 0). Without
  this the level of the place that isn't in use ran down to −1.0 on the model and its return was subtracted. The
  reads of core 0's memory in sessions 1 and 2 already held the answer:

  | Word | Address bit 4 | Its ramp | On the chip |
  |---|---|---|---|
  | 0x057, the place not in use | 0 | down | 0 (session 1) |
  | 0x059, the place in use | 0 | up | 0x7FFFFFFF (session 1) |
  | 0x037, EXT SOURCE off | 1 | up | 0 (session 1) |
  | 0x037, EXT SOURCE on | 1 | down | 0x80000000 (session 2) |
  | 0x04F | 1 | down | 0x80000000 (both) |

  So with bit 4 clear the value stays at 0 or above, and with it set at 0 or below. This is read from where the
  words rest, not from a program of our own.

**Against the chip.** Sessions 48 and 50 run again through the full mixer, all 29 effects and the dry sound,
compared with the pads the unit recorded. The residual is what is left after subtracting one recording from the
other, against the chip's level; the band is the worst difference in level among those above −50 dB.

| Effect | Residual | Worst band |
|---|---|---|
| Dry | none: every sample the same | 0.0 dB |
| EQUALIZER, C.CANCELER, DISTORTION, SUBSONIC, OVERDRIVE | −101 to −110 dB | 0.0 dB |
| ISOLATOR, FUZZ, FILTER+DRIVE | −82 to −96 dB | 0.0 dB |
| COMP | −66 dB | 0.0 dB |
| CHORUS, OCTAVE, RING MOD, DELAY, TAPE ECHO, WAH, BIT CRASH, RADIO TUNING, DJFX LOOPER | — | within 0.4 dB |
| VOICE TRANS, FLANGER, PHASER | — | within 1.2 dB |
| PITCH | — | 0.3 dB (session 48), 1.4 dB (50) |
| TREMOLO/PAN, SLICER+FLG | — | −2.0 dB, −2.2 dB |
| REVERB | — | −2.9 dB on the 440 Hz tone, within 0.1 dB elsewhere |
| CHROMATIC PS | — | +7.8 dB on the 440 Hz tone, within 1.4 dB elsewhere |
| NOISE GEN, VINYL SIM | — | by level over time instead: within 0.2 dB where the sound is loud |
| BPM LOOPER | — | silent on both |

- An effect with a slow oscillator, a delay time that moves, or noise doesn't null: where it stands when the sound
  starts differs from one time to the next, on the chip as well.
- DISTORTION, FILTER+DRIVE and COMP null less far in session 48 (−46 to −51 dB); why isn't known.
- CHROMATIC PS's tone is chance: two shifted voices of one steady tone add or cancel by where each reads, which hangs
  on what the memory held before. On the model, 14 different contents gave levels from −2.1 to +6.2 dB.
- REVERB's tone was −3.0 dB before the mixer ran too. Its cause isn't known.

### On the chip: probe session 55 (2026-12-21)

Session 55 ([checklist](../plans/wsp-probe-session-55.md)) watched VINYL SIM's signal path while pad A1 played a
tone, under observers short enough to end the pass by step 1105. All 6 marks ran with no error.

- **Format 10 makes a product when bits 1–0 ask for one,** whether or not its condition holds. VINYL SIM's two
  steps that add X to 0 when the last write was negative, with bits 1–0 = 1, also leave X × V in the result; the
  model left the result alone. The word that first parted from the model's, the effect's blend, is on the chip X −
  X·V + X²·V, each product shifted right by 15 and rounded down: exact in the 13 rows of 26 read within one sample.
  None of the other programs read from the chip uses such a step.
- **In the emulator** (session 50 run again), VINYL SIM's +1.5 dB is gone: within 0.1 dB of the chip through the
  sweep and the tone, where the music covers its noise. No other effect moved.
- The other words watched are noise and slow ramps that depend on when they started, so they don't compare word for
  word; started from the chip's values, 0x0F0 moves with the chip's step and slope.

### On the chip: probe session 54 (2026-12-21)

Session 54 ([checklist](../plans/wsp-probe-session-54.md)) ran test programs of our own after 1.07's program, then
emptied steps in 1.07's PHASER, FLANGER and VINYL SIM one at a time, under a shorter observer than session 53's.
All 21 marks ran with no error.

- **Our test programs agree with the model to the bit,** in all 11. 0x000A takes the third register and 0x0002
  takes B as the step before left them, written 1 to 5 steps earlier. VINYL SIM's order (format 10 0x9060 and
  0x90E0, then 0x000A, in five variants) gives what the model gives. So do FLANGER's and PHASER's orders around
  the stores session 53 pointed at.
- **A pass of 1177 steps or more doesn't fit in a sample.** Session 53's observers ended the pass at 1177 to 1189
  steps; session 54's ends it at 1105. With the shorter one, PHASER's 0x058 holds 0x3FFE0000 and FLANGER's 0x100
  holds 0x7FFFFFFF, as on the model; the first and last word of a row also agree far more often. So session 53's
  phase in those words, and VINYL SIM's steady 0x0F0, came from a pass running past its sample. Where the limit
  lies between 1105 and 1177 isn't known; 1.07's programs end at 1073. The model doesn't limit a pass.
- **The second register's input without bit 15 squares it.** Bits 3–2 = 2, bits 1–0 = 0, hw1 bit 15 clear: the
  result is the second register × its own top half (signed), shifted right by 15, rounding down. The model wrote
  0 (sessions 7–8, whose second register was 0). 1.07's effects that session 52 read use this form 6 times, all
  with coefficient 0: PHASER (two steps), FLANGER (two) and VINYL SIM (two).
- **A negated result is one less when its product shifted bits off.** PHASER negates the square (bit 7, the
  result) before its coefficient is made, and the chip's value is one below the exact negation. FLANGER takes the
  square without negating it and matches it exactly. So the result keeps the bits below the ones stored, and a
  negation takes them along; session 23's 0x30000000 became 0xD0000000 because it had none.
- **With these two, the model gives the chip's words exactly.** PHASER's coefficient at all 7 phases read (2 as
  1.07 runs, 5 with steps 31, 56 and 68 emptied); FLANGER's 0x0F6 at all 6 (4 and 2), with 0x100 reading 0 once
  step 386 is emptied, as on the model. VINYL SIM's 0x0F0 with steps 439 and 440 emptied is 0xD8005000
  (−0.3125 × 0x80010000), as on the model. As 1.07 runs it, VINYL SIM's 0x0F0 is a slow ramp that starts at a time
  of its own, so it doesn't compare word for word.
- **In the emulator** (session 50 run again): FLANGER is within 0.5 dB of the chip in every band (it was up to 6.2
  dB over), and PHASER within −0.9 to +1.1 dB (it was −2.4 to +5.6). No other effect moved by 0.1 dB. VINYL SIM
  is still +1.5 dB: the cause is open.

### On the chip: probe session 53 (2026-12-21)

Session 53 ([checklist](../plans/wsp-probe-session-53.md)) put an observer of our own where 1.07's pass end was
(step 1073), after PHASER, FLANGER and VINYL SIM were chosen. Each sample it copied the ring words the program
stores to 0x260 up, where the host reads them in one piece. All 5 marks ran with no error. Each observer was in
place before its reads, and all 90 reads were made. The same observer ran on the model on the emulator's programs,
which are 1.07's as session 52 read them.

- **Reading the rows.** The phase words, which step by 0xEDC5A a sample, date each word read: a row of 17 to 19
  words spans about one sample.
- **Values carried from the start.** PHASER's 0x051 holds 0x7FFFF7F9 on the chip and 0 on the model, and its 0x053
  holds 0 on the chip and the increment on the model; FLANGER's 0x0ED is as 0x053. The program carries each from
  sample to sample through the ring, so it keeps what the ring held when the effect started. Seeded with the
  chip's values (0x052, 0x056, 0x057), the model gives the chip's. 0x051's sign picks the triangle's direction,
  positive on both.
- **The rest came from the observer's length.** PHASER's 0x058 and FLANGER's 0x100 held the phase of the same
  sample, though the steps storing them come before it is computed, and VINYL SIM's 0x0F0 held a steady
  0x27FFB000. Session 54 found these gone with a shorter observer: these observers made the pass 1177 to 1189
  steps long, more than a sample holds.

### Core 0's send and return, traced on the model (2026-12-21)

Core 0's program as 1.07 leaves it at the Play page, run on the model with its first bus's two loads (0x3F0, 0x3F1,
which read 0 on the model) moved to words we set, shows where session 52's gain comes from:

- **Each bus is scaled by 43/32 as it is read.** The first bus's two words are loaded and multiplied by 0x0AC0 at
  scale ×16 (step 457 for the left, 458 for the right): 2752 × 16 / 32768 = 1.34375, exact for a 16-bit sample
  in the top half. The third bus's load (steps 318–319) carries the same coefficient. So the fit's 4/3 is 43/32:
  COMP's staircase put it between 1.32 and 1.34.
- **The send.** The scaled bus is stored in the ring, multiplied by the send level at 0x388 (× 2 at scale ×2:
  0x4000 is ×1) and by one of two crossfade gains the ring holds (0x57, 0x59), and stored at 0x200/0x202 and
  0x204/0x206, the two places' input words. Core 1 gets the bus × 43/32.
- **The return** is loaded at 0x211/0x213 and 0x215/0x217 and multiplied by the levels at 0x387 and 0x38A (0x4000,
  ×1), crossfaded the same way, and added to the scaled bus × the dry level at 0x389. So the return comes back
  at ×1 while the dry sound keeps its 43/32: against the dry sound, which the emulator's output gain is matched
  to, the effect's output is × 32/43.
- **The scaled bus also goes to 0x20C/0x20E**, whatever the levels: what reads it there isn't known.
- The crossfade gains rest at 0 and 1.0, not −1.0 and 1.0 as the model had them then (above).
- **The levels are the same for every effect.** In the emulator, with each of 12 MFX chosen and the knobs turned,
  core 0's 16-bit area read 0x4000 at 0x388 and 0 at 0x389 every time (0 and 0x4000 with no effect chosen).
  Choosing an effect changes 2 of core 0's steps, every other effect, as the two places alternate. So VINYL
  SIM's and NOISE GEN's dry path isn't core 0's: it is in their own programs.

The emulator's send gain was then set to 43/32; since the same day core 0 itself runs there (above). Sessions 48, 50 and 51 run again against the chip:
OVERDRIVE, FUZZ, DISTORTION, RADIO TUNING, COMP and FILTER+DRIVE within 0.1 dB in every band, the same −0.1 dB the
dry resample shows in every run; COMP's staircase within 0.1 dB at every level. The others are as with 4/3.

### On the chip: probe session 52, and the send's gain (2026-12-20)

The fifty-second run ([checklist](../plans/wsp-probe-session-52.md)): all 12 marks, no error. For each effect still
off on the model, and C.CANCELER as a control, the probe chose it, turned the knobs as in session 50, and read core
1's program, data memory and working RAM. The same session in the emulator read what 1.07 left there.

- **1.07 leaves the same programs on both sides.** For all 11 effects the program, coefficients included, and the
  working RAM are the same word for word on the chip and in the emulator. So session 51's guess was wrong: COMP's
  2.4 dB isn't a parameter 1.07 writes differently. The chip's data memory, which the program keeps running (one
  second of silence), agrees with the model's too: COMP's smoothed detector parameter is 0.7 on both, and the
  smoothed gain settles at the same 0x7FFFFC00. (The host's read of 1024 words takes several samples, so the ring
  moves under it.)
- **The send's gain: core 1 gets the bus × 4/3, and its output comes back × 3/4.** With the programs and every
  measured step the same, the one thing left between the bus and core 1 is the routing, which core 0 does on the
  chip and the emulator doesn't model: it put 1.07's frames straight into core 1's input words. A gain there, undone
  on the way back, changes nothing for a linear effect, and everything for one that depends on level. Run offline
  on the chip's own dry resample (session 50) and on the staircase (session 51), with core 1's input × 4/3 and its
  output × 3/4, the level-dependent effects match the chip:

  | Effect (session 50) | Before, the worst band | With the send's gain |
  |---|---|---|
  | MFX 8 OVERDRIVE | +2.5 dB | within 0.1 dB in every band |
  | MFX 9 FUZZ | +1.4 dB | within 0.1 dB |
  | MFX 7 DISTORTION | +1.9 dB | within 0.1 dB |
  | MFX 17 RADIO TUNING | +2.6 dB | within 0.2 dB |
  | MFX 12 COMP | +2.1 dB | within 0.1 dB; the staircase to 0.0 dB at every level |
  | FX 1 FILTER+DRIVE | +2.5 dB | within 0.1 dB |
  | MFX 3 CHORUS (linear) | within 0.4 dB | the same |

  1.32 fits COMP's staircase within 0.1 dB, and 4/3 to 0.0 dB. The emulator now puts the gain where it hands
  frames to core 1 (`wsp_effects.rs`). Sessions 48, 50 and 51 run again in the emulator, against the chip:
  - Session 50: OVERDRIVE, FUZZ, DISTORTION, RADIO TUNING, COMP and FILTER+DRIVE within 0.1 dB in every band
    (FILTER+DRIVE's top bands were +2.5 dB). The linear effects are as they were. NOISE GEN's and VINYL SIM's tails,
    their noise alone, went from +2.5 dB to 0.0, but their sweeps' low bands from −1 to −3.5 dB and from −16 to
    −18.5 dB: something else is off in those two.
  - Session 48 (the knobs not turned): DISTORTION from +2.5 to 0.0 dB, COMP from +2.1 to 0.0, FILTER+DRIVE from
    +2.5 to 0.0. All 15 within 0.3 dB, but VOICE TRANS's lowest band (−1.2 dB) and REVERB's tone (−3 dB), as before.
  - Session 51: COMP's staircase within 0.1 dB at every level, attack and release.
- **Open:** FLANGER and PHASER (as before), and VINYL SIM and NOISE GEN's dry path. Where core 0 makes the gain:
  found (above: 43/32, not 4/3).

### On the chip: probe session 51 (2026-12-20)

The fifty-first run ([checklist](../plans/wsp-probe-session-51.md)): all 46 marks, no error. Part 1 resampled a
440 Hz staircase (−60 to 0 dBFS in 6 dB steps, then 0, −12, −24 dBFS without gaps) through MFX 12 COMP with the
knobs fully right; parts 2 and 3 ran 43 single steps of our own in an observer, as in session 42.

- **The magnitude is measured.** Bits 10–8 = 6 and 7 add |second register| and |third register|, alone, after the
  result, taken from it with bit 11, into the third register with bit 12, after the negated result, in format 01,
  and with a product written; 4 and 5 add them as they are. The magnitude of 0x80000000 saturates to 0x7FFFFFFF.
  The model had all of it (from session 50's recordings), and no longer counts it as a guess.
- **COMP's forms behave as modelled, with either sign:** 0x0009 (×2), 0x0079, 0x1470, 0x000A × −1.0 (0x80000000
  saturates to 0x7FFFFFFF), 0x007A, 0x007B, 0x000C at ×4, 0x00F2, 0x00F1 and 0x0100. A word stored into the ring,
  loaded into C by the next step and used as V by the one after reads the new word, with or without a plain step
  between. Format 11's jump on a negative second register doesn't see a write made on the step just before it, and
  does see one made two or three steps before. All 43 parts match the model word for word.
- **COMP's curve: the model is 2.0–2.3 dB loud above the knee, the same at every level.** Below it (−60 and −54
  dBFS) the chip and the model are within 0.1 dB, so the output path and the makeup are right. Above it, the
  steady level, the attack (50–100 ms into each tone) and the release after each step down are all off by the same
  amount, with the same slope. Run offline on the staircase, core 1's program read out of the emulator reproduces
  the emulator; changing one thing at a time against the chip:

  | Change | Gap above the knee (model − chip) |
  |---|---|
  | none | +2.0 to +2.3 dB |
  | attack × 2 / × 4 | +1.5 to +0.8 / +0.9 to −0.3 dB (the attack's start fits at × 4, the steady level doesn't) |
  | release halved | +1.9 to +0.8 dB, and the lowest steps compress |
  | threshold × 0.76 / × 0.5 | +0.8 to +1.0 / −1.1 to −0.2 dB, and −54 dBFS compresses |
  | **the detector's level parameter × 1.32** | **within 0.1 dB at every level, attack, steady and release** |

  So the chip's detector runs 2.4 dB hotter than the model's: as if the parameter 1.07 smooths into the detector
  (0.7, times 16, against the threshold) were about 0.92. Every step on that path now matches the chip on its own,
  so the difference is in the parameter's value, which 1.07 writes into the program from the knobs, or in something
  1.07 computes it from. Session 50 pointed the same way: turning the knobs made COMP 5.5 dB louder on the chip
  and 3.9 dB in the emulator, although working RAM was the same on both. Core 1's program as 1.07 leaves it on the
  chip, with COMP chosen and the knobs turned, would tell.

### A register's magnitude, and the effects it fixed (2026-12-20)

Found from session 50's recordings of the chip, without a new probe session: core 1's program and memory read out
of the emulator after 1.07 chose an effect with the knobs turned, then run offline through the core model on the
chip's own dry resample, which reproduces the emulator's resample of COMP, DISTORTION, OVERDRIVE and FUZZ to −58
dB or better. (Effects 1.07 keeps writing to as they play, or whose LFO starts elsewhere, need the whole emulator.)

- **Bit 9 of bits 10–8 takes the register's magnitude.** With bit 10 set, 6 adds |second register| and 7 adds
  |third register| (4 and 5 add them as they are). Session 26 measured 6 and 7 only with positive registers, so
  the bit looked ignored. Tremolo/Pan, knobs fully right, shows it plainly: its gain is a pulse, on while R + the
  phase of a ramp is positive (R = −0x58000000, steps that add the third register with 7). The pulses rise at the
  same sample on the chip and the model, but last 464 samples on the chip against 232: on the chip they stay on past
  the ramp's wrap until its magnitude falls under 0x58000000, as R + |phase| does. With the magnitude, the widths
  match to the sample in both channels.
- **COMP's detector is full-wave.** Its step taking |second register| turns the compressor's level detector
  (the input × the gain × 0.7 × 16, against a threshold) from half-wave to full-wave, so it compresses more: from
  5.3 dB too loud to 2.1 dB. Ruled out for the rest, on the model: the release (the gain climbs back by 1/32768 a
  sample; onsets after a gap overshoot alike on both), the output path (the first 50 ms match), the 16-sample
  look-ahead (no change at 0 or 64), latches landing a step later, a different scale on core 1's input (it fixes
  COMP but leaves the drive effects 1 to 6 dB quiet), and the form of the knob's parameter. What is left is in
  the detector and attack steps; our own steps on the chip would tell.
- RADIO TUNING's static now has the chip's statistics (kurtosis 3.3 on both; it was 6.0), but is 2.4 dB louder.

On the model now, against the chip (session 50, levels of every part of the sound; before → now):

| Effect | Before | Now |
|---|---|---|
| MFX 3 CHORUS | −2.2 to −0.9 dB | −0.2 to 0 dB |
| MFX 6 TREMOLO/PAN | −4.5 to −2.7 dB | −0.7 to 0 dB (−2 dB at 8.5–15 kHz) |
| MFX 10 WAH | −37 to +10 dB | −0.4 to +0.1 dB (residual −13 dB) |
| MFX 18 SLICER+FLG | −2.1 to +52 dB | −1.4 to +0.4 dB |
| MFX 20 CHROMATIC PS | −1.0 to +10.5 dB | −1.2 to +0.3 dB (residual −11 dB) |
| MFX 21 PITCH | −1.4 to +11 dB | −0.9 to +0.2 dB |
| FX 2 VOICE TRANS | −2.3 to −0.1 dB | −0.2 to +0.5 dB |
| MFX 12 COMP | +0.2 to +5.3 dB | +0.1 to +2.1 dB (residual −14 dB) |
| MFX 8 OVERDRIVE | −0.1 to +2.5 dB | +0.3 to +2.5 dB (residual −15 dB, was −12) |

- Unchanged: FLANGER (−2.2 to +7 dB), PHASER (−2.4 to +5.6), VINYL SIM (−17.6 at 156–277 Hz), NOISE GEN (−1.1
  to +3.2), RADIO TUNING (+2.2 to +2.6), FUZZ (up to +1.3), DISTORTION (up to +1.9), FILTER+DRIVE.
- Session 48's set: PITCH now within 0.3 dB, VOICE TRANS within 1.2 dB, COMP +2 dB; the effects that matched
  match as before (EQ, ISOLATOR, SUBSONIC, DELAY, TAPE ECHO, BIT CRASH, OCTAVE, REVERB, the plain sound).
- FILTER+DRIVE, and the start-up program a resample goes through with no effect on, use the magnitude too, about
  six times a sample: Filter+Drive's 8.5–15 kHz band went from +4.3 to +2.2 dB; the plain sound is as it was.
  The model counts the magnitude as a guess whenever the register is negative, so it is now a guess on a step
  every pass runs (`tests/wsp_run.rs` names it), until a probe measures one step with a negative register. (Session 51
  measured it: no longer a guess.)
- **Open:** COMP's 2 dB, RADIO TUNING's level, the drive effects' 1–2.5 dB at the lowest and highest bands,
  FLANGER, PHASER, VINYL SIM and NOISE GEN.

### On the chip: probe session 50 (2026-12-19)

The fiftieth run ([checklist](../plans/wsp-probe-session-50.md)): all 22 marks, no error. As in session 48, the
probe chose each effect and resampled the 3 s test sound through it; this time it also turned the three CTRL knobs
after each choice, to 0 and then fully right, with its new KNOB command (it calls 1.07's knob-scan report, the
function pointer at 0x0C138998, with a knob 0–2 and a position 0–127). The same session ran in the emulator on the
core model (`session_50_the_other_effects_with_the_knobs_turned`), and `scripts/compare-resamples.py` compared the
21 pads. Channel 0 below; channel 1 is the same within 0.5 dB, except CHORUS (−2.3 to +1.2 dB) and TREMOLO/PAN.

- **1.07 sets every effect up alike on both.** The working RAM read after each choice (192 words from 0x3000,
  delay tables included) is the same word for word on the chip and in the emulator, for all 21.
- **The knobs matter, and the model follows them.** Against session 48 (knobs not moved after the choice), the
  chip's own resamples changed: COMP 5.5 dB louder, VOICE TRANS 6.7 dB, DISTORTION 12 dB, PITCH different,
  FILTER+DRIVE the same to −50 dB. The emulator's moved the same way (COMP +3.9 dB, VOICE TRANS +3.8, DISTORTION
  +10.3, FILTER+DRIVE the same). So the gaps left are in how the model runs the programs, not in settings.

| Effect | Residual | Levels, the model against the chip |
|---|---|---|
| none (dry) | −38 dB | within 0.1 dB, as after the plain-sound fix |
| MFX 22 C.CANCELER | −28 dB | within 0.1 dB |
| MFX 19 RING MOD | +3 dB | within 0.3 dB in every part; the waveform differs |
| MFX 9 FUZZ | −15 dB | within 1.3 dB (the most at 50–88 Hz) |
| MFX 8 OVERDRIVE | −12 dB | within 0.3 dB above 156 Hz, +2.5 dB at 50–88 Hz |
| FX 1 FILTER+DRIVE | −14 dB | within 0.7 dB from 156 Hz to 8.5 kHz, +2 dB below, +4.3 dB above (as before) |
| MFX 7 DISTORTION | −11 dB | 0.3 to 2 dB louder (was 2.4–3.6) |
| FX 2 VOICE TRANS | 0 dB | 0.1 to 2.3 dB quieter |
| MFX 17 RADIO TUNING | +4 dB | 1.6 to 2.4 dB louder throughout |
| MFX 3 CHORUS | −2 dB | 0.9 to 2.2 dB quieter |
| MFX 15 NOISE GEN | −2 dB | −1.1 to +3.2 dB |
| MFX 6 TREMOLO/PAN | +2 dB | 2.7 to 4.5 dB quieter |
| MFX 5 PHASER | +2 dB | −2.4 to +5.6 dB |
| MFX 12 COMP | −5 dB | 4.2 to 5.3 dB louder from 88 Hz up (as in session 48) |
| MFX 4 FLANGER | +5 dB | −2.2 to +7 dB |
| MFX 21 PITCH | +3 dB | within 0.3 dB below 2.7 kHz except 277–490 Hz (−1.4); +3.6 and +11 dB at 2.7–8.5 kHz |
| MFX 20 CHROMATIC PS | +4 dB | within 1 dB below 8.5 kHz, +10.5 dB above |
| MFX 16 VINYL SIM | +4 dB | −17.6 dB at 156–277 Hz, up to +5 dB elsewhere |
| MFX 10 WAH | +5 dB | −37 to +10 dB: the filter's sweep falls elsewhere |
| MFX 18 SLICER+FLG | +2 dB | within 2 dB below 8.5 kHz, +52 dB above |
| MFX 24 BPM LOOPER | — | silent on both (−86 dB on the chip): the test sound doesn't start a loop |

- A residual near 0 dB or above with levels that agree (RING MOD, NOISE GEN) means the same sound with a different
  waveform: a modulation's phase, or noise. The modulation effects (CHORUS, FLANGER, PHASER, TREMOLO/PAN, WAH,
  SLICER+FLG) start their LFO wherever it is when the pad starts, which may explain part of their level
  differences too (a guess: not measured).
- BPM LOOPER needs a test of its own.
- **Open:** COMP's +5 dB, the high bands of PITCH, CHROMATIC PS and SLICER+FLG, WAH and VINYL SIM; and how each
  modulation effect's LFO starts.

### The plain sound and Filter+Drive on the model (2026-12-19)

The resample with no effect on lost almost everything above 1.5 kHz on the model (−20 to −77 dB against the chip),
and Filter+Drive came out the same. Found in the emulator and checked against session 48's recording; no new probe
session.

- **A resample goes through core 1 with no effect on.** 1.07 puts the voices on the first bus (channels 0/1) while
  resampling, as it does with an effect on: a 6 kHz tone played normally comes out as with effects off, resampled
  it went through Filter+Drive.
- **The emulator's session turned no knob.** It set the CTRL knobs fully right before power-on, so 1.07 never saw
  them move and kept its stored settings, a low cutoff. On the unit they are turned on the Play page before a
  session. Turned there in the emulator too, Filter+Drive matches the chip within 0.7 dB from 156 Hz to 8.5 kHz
  (+2 dB below, +4.3 dB from 8.5 to 15 kHz).
- **Core 0 takes the first bus from the return or as it is.** Of its levels in the 16-bit area (session 40), 0x388
  and 0x389 swap as an effect goes on and off: 0x4000 and 0 with FX 1 on, 0 and 0x4000 with none, also while
  resampling. Its program multiplies by 0x388 next to core 1's return (loaded at 0x217) and by 0x389 elsewhere. So
  with no effect on, core 1's output isn't heard; the emulator had taken it always. It now takes the first bus as
  the return × 0x388 plus the bus × 0x389 (0x4000 as 1.0).
- **On the model now,** the plain resample matches the chip within 0.1 dB in every band (residual −38 dB, nearly
  the same samples), and the 14 effects are as they were.
- **Open:** what core 0's other levels do, and whether the levels change at once (session 40 saw one ramp).

### 1.07's Reverb on the model (2026-12-19)

Reverb had no tail on the model. Found from 1.07's tables and programs (read in the emulator, kept in `out/`), then
checked against session 48's recording of the chip; no new probe session.

- **Tables are longer than eight words.** Session 48's notes counted eight because only eight were printed. On the
  chip (session 48's reads of the working RAM), Reverb's table has 34 words (13 writes, 21 reads) and runs to a zero
  word; Filter+Drive's (FX 1) has 40 writes and no read, the most one place has ports for (40 writes 0x1000 apart
  overwrite the whole delay memory in about 1.2 s, perhaps how 1.07 clears it); the others have 2 to 8.
- **Reads and writes are numbered from their own first ports.** The writes (bit 21 set) go in order from the
  control word's bits 14–8, the reads (bit 21 clear) from its low byte. Reverb's 0x08 makes its 13 writes 0x308 to
  0x314 and its 21 reads 0x308 to 0x31C: just the ports its program stores (13) and loads (21), and it loads each
  of the 13 before storing it. Delay's 0x0C (4 and 4) and Comp's 0x0A (2 and 2) give the ports sessions 29–31 and
  48 found.
- **A read arrives 3 samples after it is made.** Session 30 measured reads 3 samples later than the table's
  distance gives; the model had read 3 words further on instead. The two are the same unless another write is in
  between, and in Reverb it is: each of its delay stages is read 2 words below the next stage's write, so 3 words
  further on is a word the next stage overwrote a sample earlier, and from its fifth stage on the model read zeros.
- **On the model now,** REVERB against the chip (session 48, knobs fully right): within 0.1 dB in every sweep band
  and the noise, its tail within 0.3 dB from 3 to 6 s, falling as the chip's to −85 dB; the 440 Hz tone 3 dB
  low. The other 14 effects are unchanged.
- **Open:** a third table at 0x3000 in every effect (control word 0x1F8000, two writes at the start of each
  place's area), which Reverb's program stores ports 0x300–0x302 for; the model ignores it. Whether a table can be
  longer than 40 words, and whether the 3 samples are the read's or the writes', no probe has tested.

### On the chip: probe session 49 (2026-12-19)

The forty-ninth run ([checklist](../plans/wsp-probe-session-49.md)): all 12 marks, no error; the probe pressed the
keys, the knobs fully right. Part 1, 1.07's effects: the DJFX Looper chosen and A1 resampled through it, then Tape
Echo chosen, the delay ports read while nothing played. Part 2, our own programs and tables (a count stored at a
write port each sample, the ports loaded).

- **The second place measured** (marks 7, 8): with a table at 0x3050 only (control word 0x1FB030, one word
  0x250000), the count stored at 0x330 went to the delay memory, and read requests at 0x232 and 0x247 read ports
  0x332–0x334 and 0x347–0x349: the count from 7 and 8 samples before, then the fraction 0x40000000, as 0x20A reads
  0x30A–0x30C.
- **A request reads whichever place's table is set** (mark 6): with only the table at 0x3014, a request at 0x232 for
  0x20002800 read the count stored at 0x308, 7 and 8 samples back. The requests read the delay memory by address.
- **Words with bit 21 set read nothing** (marks 4, 5, 9, 10): with 0x1F880A and words 0x22000A and 0x23000A third
  and fourth, 0x30A and 0x30B never got the count; with 0x1F8808 and eight words, 0x22000A fifth, 0x30C kept our
  marker. Every word we gave had bit 21 set. In 1.07's tables every write word has it (0x22xxxx, 0x25xxxx) and
  every read word has it clear (Delay's 0x21CB4 and 0x37CB4, sessions 29–31; Comp's 0x020010 and 0x030010):
  **bit 21 says write**. (First written here as "the low byte doesn't make a read port": it does, for the words
  with bit 21 clear; see "1.07's Reverb on the model" below.)
- **Tape Echo after the Looper read 0** (mark 2): over 2 s with nothing playing, Tape Echo's ports (the second place
  this time; the Looper had been in the first) held 0 in every audio word, and only the fraction ports moved (its
  wow). Playing the pad through it (mark 3), the read ports followed the write ports, as on the model. The two
  tables' words didn't overlap, so this doesn't show whether the chip keeps another effect's writes.
- **Mark 11 tested nothing**: its read words had bit 21 set too, so 0x30A never read, before or after the table
  was cleared. Whether clearing a table clears the delay memory or stops its pointer is still open.
- In the reads of data memory, a few words (0x30A, 0x30C, 0x30F) alternated between our marker and older values
  from one read to the next, as if the CPU read either of the two banks (session 4).

On the model: a table word with bit 21 set writes, with it clear reads; the second place's table, ports and
requests are measured, no longer guesses.

### On the chip: probe session 48 (2026-12-19)

The forty-eighth run ([checklist](../plans/wsp-probe-session-48.md)): all 16 marks, no error. The probe pressed
the keys itself (KEY): with the knobs fully right, the unit chose 15 effects and resampled a 3 s test sound
(`scripts/wsp-probe.py sound48`: a click, a sweep from 50 Hz to 15 kHz, a 440 Hz tone, a noise burst) through each.
The same session ran in the emulator on the core model, and `scripts/compare-resamples.py` compared the pads
(residual: the difference's level against the chip's, once aligned; then the level of each part of the sound).

| Effect | Residual | On the model |
|---|---|---|
| MFX 13 EQUALIZER | −39 dB | the same to the last bits |
| FX 4 ISOLATOR | −40 dB | the same |
| MFX 23 SUBSONIC | −34 dB | the same |
| MFX 2 TAPE ECHO | −2 dB | every part at the same level (within 0.2 dB), echoes in the tail too; the waveform drifts apart |
| MFX 14 BIT CRASH | −3 dB | every part at the same level; the waveform differs |
| MFX 11 OCTAVE | 0 dB | every part at the same level; the waveform differs |
| MFX 1 REVERB | −3 dB | louder by 1–4 dB below 1.5 kHz, quieter above; no tail after 3 s (the chip's: −46 dB) |
| MFX 7 DISTORTION | −8 dB | 2–4 dB louder throughout |
| FX 2 VOICE TRANS | +3 dB | 4 dB louder from 88 Hz to 1.5 kHz |
| FX 3 DELAY | −5 dB | about the dry sound: no echo, no tail (the chip's: −43 dB) |
| FX 1 FILTER+DRIVE | −5 dB | a far steeper low-pass (−98 dB against −30 dB at 8.5–15 kHz); the same as the model's dry sound |
| none, before any effect | −2 dB | the same low-pass; on the chip the sound is dry, flat at −15.3 dB |
| MFX 21 PITCH, MFX 12 COMP, FX 5 DJFX LOOPER | 0 dB | silent; the chip's are about as loud as the sound |

- The three exact matches are the first whole effects checked against the chip end to end: 1.07's own program,
  chosen by 1.07, on the model, through 1.07's resampling. The model's level is 0.06 dB under the chip's (a gain
  of 1.007 to match), in all three.
- **Before any effect is chosen, core 1 passes the sound dry on the chip.** The model runs the program core 1 holds
  at start-up, which shapes it as Filter+Drive does on the model. That program is where the model's start-up
  guesses are (format 01 with a register write, about 48,000 a second).
- The model's Filter+Drive is its start-up sound: Filter+Drive with the knobs fully right is a gentle low-pass on
  the chip.
- Tape Echo, Bit Crash and Octave keep every level: what differs is the phase or timing (a modulation's phase,
  where a sample-rate reduction falls, the pitch shifter's grains), which a residual counts in full.
- The recordings start at different times before the sound: 0.26 s on the unit, 0.75 s in the emulator; the
  emulated recordings are 0.5 s longer.

**Why three effects were silent: the delay tables** (found in the emulator from 1.07's own programs and tables,
after the session; working RAM read back on the unit after each effect was chosen matched the emulator's word for
word, so 1.07 sets every effect up alike on both, and the differences are the model's):

- **1.07 loads an effect in one of two places on core 1**, alternating from one effect to the next. In the first,
  the program reads its input at 0x201/0x203 and stores its output at 0x210/0x212; its delay table is at 0x3014,
  its delay ports from 0x308, its read requests at 0x20A–0x21F. In the second (where Filter+Drive is at start-up),
  0x205/0x207 and 0x214/0x216, a table at 0x3050, ports from 0x330 and requests from 0x232: all 0x28 higher. The
  table words move by 0x30000 (Comp: 0x220000, 0x230000 in the first; 0x250000, 0x260000 in the second). 1.07
  clears the table of the place it leaves. Each of the 34 effects stores its output at one pair or the other.
  The model knew only the first place: an effect in the second had no delay memory. In session 48 that silenced
  Pitch and the DJFX Looper and took Delay's echoes away. (Tape Echo, in the first place, echoed all along; first
  written here as in the second.)
- **Which table words read.** The model had taken the first four ports as writes always, so Comp (its program
  stores 0x308 and 0x309 and loads 0x30A and 0x30B) read nothing and multiplied its input by 0. The control
  word's low byte is the first read port (Comp's 0x1F880A); which words read, their bit 21 says (session 49), and
  Reverb's table, read here as eight words, has 34 ("1.07's Reverb on the model" below).
- **Results on the fixed model**, the same session in the emulator (parts above −60 dB, the model against the chip):
  Delay within 0.3 dB, its echoes and tail too; the DJFX Looper within 0.3 dB; Tape Echo within 0.2 dB, tail too;
  Pitch from −0.9 to +4 dB; Comp 4.5–5 dB louder throughout; Reverb from −2.0 to +0.7 dB but still no tail (its table read as
  eight words; with all 34, within 0.1 dB and its tail too: "1.07's Reverb on the model").
- **What is left in the delay memory.** On the model, Tape Echo played 0.75 s of an earlier sound (−29 to −43 dB)
  before the test sound; the chip's recording is silent there. (Not the Looper's recording through a shared table,
  as first written here: the unit's working RAM shows the Looper in the second place and Tape Echo in the first.)
  On the model the delay memory is one ring with one pointer, so each write port sweeps all of it in 2^21 samples
  (47.5 s) and a read can meet any effect's writes from about that long before. See session 49.

### On the chip: probe session 47 (2026-12-18)

The forty-seventh run ([checklist](../plans/wsp-probe-session-47.md)): all 17 marks, no error; DJFX LOOPER on, the
knobs untouched. The last guesses of MFX 11, 16, 20 and 21, in our own program on core 1. The Looper's table read
as the emulator leaves it.

- **Every port MFX 20 and 21 use reads as 0x20A does** (marks 2–11): with the Looper's table and the address
  0x20002800, 0x20C, 0x20F, 0x212, 0x215, 0x216, 0x218, 0x219, 0x21B, 0x21C and 0x21F each gave the count from 7
  samples before, the next word 8, and the fraction 0x40000000 (a few reads 6 or 16–18 samples, as in session 35:
  the probe reads while the chip runs). So the ports needn't be 3 apart from 0x20A: any of these takes the request.
- **A request reads only in the sample it is made.** Before the session, the Looper's own program made requests at
  0x20D, 0x210 and 0x213 each sample. After it was cleared, they no longer wrote over 0x20C's, 0x20F's and 0x212's
  second and third words, as the model had expected (it kept a request's address until another replaced it).
- **Format 11 0xC200 writes B to the second register whether it jumps or not** (marks 12, 13), as format 00 would:
  with the second register positive, code 8 jumped (the two stores in the steps it skips left 0x5A5A5A5A); with it
  negative, no jump. Either way the second register read 0x04000000.
- **The third register × 0.125 is signed** (marks 14–16): 0x80000000, 0xC0000000 and 0xF8000000 gave 0xF0000000,
  0xF8000000 and 0xFF000000, with the coefficient 0 or 0x2000 and with 0x006A.

On the model: a read request now lasts one sample; the ten ports, 0xC200 and the negative third register are no
longer guesses. Every one of 1.07's 29 effects runs on the model without a counted guess from its choice on (see
"1.07's 29 effects on the core model").

### On the chip: probe session 46 (2026-12-18)

The forty-sixth run ([checklist](../plans/wsp-probe-session-46.md)): all 16 marks, no error; no effect on. Three of
the guesses MFX 2, 16 and 19 made, in our own program on core 1. X 0x60000000, the result 0x30000000, the second
register 0x10000000, the third 0x08000000, R 0x40000000, B 0x04000000 and C 0x1000C000 unless said otherwise.

- **Bits 1–0 = 1 with bit 15 take C's low half with every input** (marks 2, 3), as session 27 saw with X: with a low
  half of 0.75, the result, R, second-register and X inputs gave 0x24000000, 0x30000000, 0x0C000000 and 0x48000000;
  with 0.125, 0x06000000, 0x08000000, 0x02000000 and 0x0C000000. MFX 2's 0x0079 too.
- **Bits 1–0 = 2 with the second register's input and no bit 15: the third register × 0.125** (marks 4–7). 0x000A
  gave 0x01000000 with the third 0x08000000, as in session 27, and 0x04000000 with 0x20000000; the same with the
  coefficient 0 or 0x2000, B 0x04000000 or 0x10000000, and C 0x1000C000 or 0x20000000. MFX 16's 0x006A the same,
  with its register write (the second = 0x20000000) as format 00's. Only a positive third register was tried.
- **Format 10's condition tests the third register when it was the last written** (marks 8–15), two steps before,
  as session 35 saw once: 0x8100 with codes 9 and 10, 0x9060 with code 8 and 0x90E0 with code 9 each followed the
  third register's sign, not the second's, with the two of each sign in turn. 0x90E0 writes the third register as
  format 00's 0x10E0 would (−0x12340000).
- The read after core 1 was put back is the same as session 45's.

On the model: C's low half with any input, the third register × 0.125, and format 10's condition on the last write
are no longer guesses (format 11's after a third-register write, and the product with a negative third register,
still are), and 0x90E0 joins format 10's measured forms. Of the 29 effects, 25 now meet no guess (see "1.07's 29
effects on the core model").

### On the chip: probe session 45 (2026-12-18)

The forty-fifth run ([checklist](../plans/wsp-probe-session-45.md)): all 13 marks, no error; no effect on. The ten
format 01 forms with a register write that 1.07's MFX use and the probe hadn't measured (0x4071, 0x4100, 0x4170,
0x4290, 0x4470, 0x4471, 0x44B0, 0x5070, 0x5570, 0x6170), each with bit 15 clear and scale ×1 and operands of the kinds
the MFX give them, in our own program on core 1, set up as session 42's. Every word read was the model's.

- **These forms write the registers as format 00's bits say**, with X, the result and the others as they stood
  before the step (session 33's rule). With X 0x30000000, the result 0x18000000, the second 0x10000000, the third
  0x08000000 and B 0x01234567: 0x4071 and 0x4471 put X × V (0x0C000000) in the result; the second register read
  0x18000000 after 0x4071, 0x30000000 after 0x4100, 0x48000000 after 0x4170 and 0x6170, 0xF1234567 after 0x4290,
  0x28000000 after 0x4470 and 0x4471, and 0xE0000000 after 0x44B0; 0x5070 and 0x5570 left it and wrote the third
  register (0x18000000 and 0x20000000).
- **A store of the second register beside them takes the second as it stood before the step** (0x10000000 in every
  ring word, and at 0x266 with 0x5070), as session 42 found for the result.
- The read after core 1 was put back is the same as session 44's.

On the model the ten forms join the measured list, and no longer count as guesses. Of the 29 effects, 23 now meet
no guess (see "1.07's 29 effects on the core model").

### 1.07's 29 effects on the core model (2026-12-18)

The SP-404A has 29 effects (the manual): the five buttons (FX 1–5), and MFX 1–24, chosen by holding MFX and pressing
pad 1–12 (with DJFX LOOPER, FX 5, held too for 13–24). In the emulator, each was chosen that way, a test tone played
through it at three knob settings (all three knobs at 0, at the middle and at full), and the guesses the core model
made were counted. Each choice put a different program in core 1. About 48,000 guesses, all of one kind (a format 01
register write), are made during start-up before any effect is chosen, in every run alike; they are left out here.

- **No guess (18 of 29):** FX 1–5, and MFX 3 CHORUS, 4 FLANGER, 5 PHASER, 6 TREMOLO/PAN, 7 DISTORTION, 8 OVERDRIVE,
  9 FUZZ, 10 WAH, 12 COMP, 13 EQUALIZER, 17 RADIO TUNING, 23 SUBSONIC and 24 BPM LOOPER. That they use only forms the
  probe measured doesn't make them exact: none is compared with the unit.
- **COMP (MFX 12) is silent in the emulator.** It is the only effect that loads more than its two input words: it
  loads 0x20D and 0x20F as well, and stores at its input words 0x201 and 0x203. Core 0 stores 0x20C and 0x20E, which
  no other program loads (session 43's ring: they arrive at 0x20D and 0x20F a sample later), so COMP most likely
  takes a second feed from core 0, which the emulator doesn't give it.
  *Not so (session 48):* COMP's delay table reads two ports where the model wrote them; with the control word read
  as it is now, COMP sounds on the model without any feed from core 0.
- **Every program's input and output words are the same:** 0x201/0x203 in, 0x210/0x212 out, and 0x224/0x226 stored,
  except Filter+Drive's (0x205/0x207 in, 0x214/0x216 out).
  *Session 48:* these are the two places 1.07 loads an effect in, alternately; Filter+Drive, the start-up program,
  was in the second, the others here in the first. Chosen after another effect, any of them can be in either.
- **With guesses (11):**

  | Effect | What the model guesses |
  |---|---|
  | MFX 1 REVERB, 14 BIT CRASH, 15 NOISE GEN, 18 SLICER+FLG, 22 C.CANCELER | format 01 register writes the probe hasn't measured |
  | MFX 2 TAPE ECHO | bits 1–0 = 1 with bit 15 and an input other than X |
  | MFX 11 OCTAVE | format 01 register writes; format 10/11 with bits 10–8 above 1, or bit 12 |
  | MFX 16 VINYL SIM | a condition after a write to the third register; bits 1–0 = 2 with the second-register input and no bit 15; format 10/11 with bits 10–8 above 1, or bit 12; format 01 register writes |
  | MFX 19 RING MOD | a condition after a write to the third register; format 01 register writes |
  | MFX 20 CHROMATIC PS, 21 PITCH | read requests at ports sessions 32 and 35 didn't measure |

- **The format 01 forms not measured were ten,** in 29 steps of 8 effects, every one with bit 15 clear and scale ×1:
  0x4071 (MFX 1, 15, 16), 0x4100 (MFX 1), 0x4170 (MFX 14), 0x4290 (MFX 18), 0x4470 (MFX 14, 16, 19), 0x4471 (MFX 16),
  0x44B0 (MFX 16), 0x5070 (MFX 22), 0x5570 (MFX 11) and 0x6170 (MFX 16). Their operands load X, B, R or C, or store
  the second register; all but one are in the ring. Session 45 measured them all (below).
- **After session 45: 23 of 29 meet no guess.** Counted from each effect's choice on (the start-up guesses left out),
  MFX 1, 14, 15, 18 and 22 no longer meet any. Six still do: MFX 2 TAPE ECHO (C's low half with an input other than
  X), 11 OCTAVE (format 10/11 bits 10–8 above 1, or bit 12), 16 VINYL SIM (a condition after a write to the third
  register; the second-register input with bits 1–0 = 2 and no bit 15; format 10/11 bits 10–8 or 12), 19 RING MOD (a
  condition after a write to the third register), and 20 CHROMATIC PS and 21 PITCH (read requests at ports not
  measured).
- **After session 46: 25 of 29 meet no guess.** MFX 2 and 19 no longer meet any. Four still do: MFX 11 OCTAVE
  (format 10/11 bits 10–8 above 1, or bit 12), 16 VINYL SIM (its product of the third register × 0.125, when the
  third register is negative: session 46 measured it positive), and 20 CHROMATIC PS and 21 PITCH (read requests at
  ports not measured).
- **After session 47: all 29 meet no guess** from their choice on. The start-up guesses above, made before any
  effect is chosen, are the only ones left in these runs.

### On the chip: probe session 44 (2026-12-18)

The forty-fourth run ([checklist](../plans/wsp-probe-session-44.md)), the fifth for core 0: all 5 marks, no error;
no effect on, outputs unplugged. The probe's new `SEND` wrote a pattern over the whole block the CPU sends (channel c
at (c + 1) × 0x0800 in every frame, then that plus the frame's number), while our program on core 1 loaded
0x3E0–0x3FF each sample and stored them where the CPU reads them. Core 0's ring and the blocks the WSP sends back
were read too. Core 0's program loads 0x3F0–0x3F7 as four pairs, the first word of each into X and the second into
B, at four places: four stereo inputs, most likely the four buses.

- **The pattern reached the chip, and core 0.** With silence (mark 1) core 0's ring and the captured blocks were 0.
  With `SEND 1` and `SEND 2` every ring word core 0's stores reach was set: most to about +0.5 of full scale
  (0x40370000 to 0x40FA0000), with a small ripple from word to word, and the one or two words at the head of each
  run, the newest, to about +0.33 (0x2ABA0000 to 0x2B720000). After `SEND 0` they read 0xFFFFFFFE (−2), the head
  words 0xFFFFFFFF, not 0.
- **Core 1 doesn't see it.** Our program read 0 at every word of 0x3E0–0x3FF in every mark, the pattern on or off,
  while 0x2F5 and 0x2F3 came out first as set (0x60000000, 0xC0000000): the copy worked. Whatever core 0 reads at
  0x3F0–0x3F7, core 1 reads 0 there.
- **The way back to the CPU (channels 0 and 1) takes the pattern through a high-pass.** Mark 2's two blocks went
  from 16877 to 16715 on the left, falling by the same factor each sample (0.99985: a time constant of about 0.15
  s, a high-pass near 1 Hz); left and right differed by 1 or 2 though the pattern's left and right channels
  differ. Mark 3's blocks read about 4385, falling at the same rate: the same decay, later (adding the frame's
  number is a step of under 0.5%). Channels 2–7 stayed 0.
- **The model's core 0 doesn't give the same yet.** Fed the pattern at 0x3F0–0x3F7 (channel c at 0x3F0 + c), core 0
  on the model stored 0 to 0x200–0x206 and only a small, slowly swinging value to 0x3E0 and 0x3E1. So either the
  channels reach other words, in another order, or the model's core 0 still differs from the chip. A steady pattern
  says little through a high-pass: a changing one, a channel at a time, would show the mapping.
  *Settled 2026-12-21:* the channels are in that order, and the ring word was 0x20C, not 0x200 (no effect was on, so
  the sends were closed); see "Core 0, the mixer, in the emulator".
- The read after core 1 was put back is the same as session 43's.

The model is unchanged.

### On the chip: probe session 43 (2026-12-18)

The forty-third run ([checklist](../plans/wsp-probe-session-43.md)), the fourth for core 0: all 6 marks, no error;
no effect on, outputs unplugged. Core 1, its program cleared, stored markers that name their own address (0x02100000
at 0x210) each sample: at 0x210–0x216 (where the effects put their output), 0x200–0x206 and 0x21C–0x222 (words core
0 stores) and 0x3E0–0x3E7. Both cores' words 0x200–0x24F were read eight times for each, and blocks the WSP sends the
CPU were captured at marks 1, 2 and 5. The model had no answer to set beside these: it had no link between the
cores.

- **0x200–0x23F is a second ring, of 64 words, that moves with the first.** The markers at 0x210–0x216 left a trail
  in every read: 0x210's at two words, 0x212's at the next two, 0x214's at two, then 0x216's at about six, at a
  different place each read and wrapping from 0x23F to 0x200. That is a store at the same address each sample
  landing one word further on each time: what is stored at a is at a + 1 the sample after, as in the ring
  0x000–0x1FF (session 4's direction). No word from 0x240 up ever held a marker, so 0x240 up stays put (session 2
  found the same of 0x300).
- **The two cores share it.** Core 0's reads showed core 1's markers just as core 1's did. And core 0's own stores
  wipe them: the markers at 0x200–0x206 and 0x21C–0x222, words core 0 stores too, showed only now and then, one
  word each, never a trail, while those at 0x210–0x216, which core 0 only loads, trailed in every read.
- **So each even store and the odd load above it are one word, a sample apart.** Core 0 stores the effect's input
  at 0x200/0x202 (0x204/0x206 for Filter+Drive), which core 1 loads at 0x201/0x203 (0x205/0x207) the sample after;
  core 1 stores its output at 0x210/0x212 (0x214/0x216), which core 0 loads at 0x211/0x213 (0x215/0x217). Core 0
  does the same with itself at 0x21C–0x223, as one-sample delays. A store at a and a load at a + 1 the next sample
  meet whichever core runs first. Where core 1's other stores, 0x224 and 0x226, go is open: no core loads 0x225 or
  0x227.
- **Session 1's moving −1 is core 0's.** With silence and core 1 cleared, one or two words of 0xFFFFFFFF moved from
  read to read: a word core 0 stores, riding the ring.
- **0x3E0–0x3E7 reach nothing the CPU reads.** Mark 5's markers showed in no word 0x200–0x24F of either core, and
  every captured block (8 channels × 32 samples) was 0, as at marks 1 and 2. So 0x3E0 up is neither memory a
  program or the CPU reads back nor part of what the WSP sends the CPU: the converters, most likely, which would
  make core 0's two stores there each sample (the second and the third register) its stereo output. A recording
  of the unit's output while a marker is stored there would show it.
- The read after core 1 was put back is the same as session 42's.

The model now moves 0x200–0x23F with the base as a ring of 64 words. One core runs at a time, so the sharing itself
isn't modelled. Core 1's programs never load a ring word they store (Filter+Drive stores 0x214, 0x216, 0x224 and
0x226 and loads 0x205 and 0x207), so their runs are unchanged. The effects thread writes the input at the words core
1 loads before the sample, as before, and takes the output after it one word up, where core 0 loads it. Core 0's
stores to 0x3E0 and 0x3E1 are still a guess on the model.

### On the chip: probe session 42 (2026-12-18)

The forty-second run ([checklist](../plans/wsp-probe-session-42.md)), the third for core 0: all 8 marks, no error;
no effect on. Core 0's five format 01 forms with a register write that the probe hadn't measured (0x4073, 0x4079,
0x407B, 0x417B, 0x4600), each in our own program on core 1 as core 0 uses it: a product with V (C's top half, no
bit 15) and a write to the second register, beside two loads, one of them from the 16-bit area. Every word read was
the model's.

- **The product takes C as it stood before the step's own load into C.** B, the second register and the third ×
  V gave 0x0091A2B3, 0x08000000 and 0x04000000 at ×2 with V = 0.25 (C before the step), though the step loaded C =
  0x40000000 (V = 0.5) from the area; X × V after the step read 0.5's.
- **The register write takes the result as it stood before the step's own product.** The second register read
  0x18000000, the result before, in 0x4073, 0x4079 and 0x407B; 0x417B's result + X read 0x48000000, the result
  and X before (0x18000000 + 0x30000000).
- **0x4600 leaves the second register as it was** (0x10000000), as in format 00; its two loads landed (C 0x60000000,
  X 0x08000000 from the area).
- **A store beside them takes the result before the step** (0x18000000 at 0x266, with 0x4073).
- So these forms are as in format 00, with the registers as they stood before the step (session 33's rule). Core 0
  meets one guess left on the model: its two stores, of the second and the third register, to 0x3E0 and 0x3E1.

### On the chip: probe session 41 (2026-12-18)

The forty-first run ([checklist](../plans/wsp-probe-session-41.md)), the second for core 0: all 8 marks, no error;
no effect on. Core 0's three format 10 forms the probe hadn't measured, each in our own program on core 1, with the
last register write (the second register) positive and negative. Every word read was the model's.

- **0x8200, condition 8: the second register = B** (0x01234567) when the second was 0x10000000; it stayed
  0xA0000000 when it was negative.
- **0x8400, condition 1: the second register stays as it was** (0x10000000): 0 plus the second register, as in
  format 00.
- **0x9060, condition 8: the third register = the coefficient << 16** (0x12340000) when the second was positive; it
  stayed 0x08000000 when the second was negative.
- **Format 10 doesn't jump.** 0x8400 with the address bits 9–4 = 3, which in format 11 skip the two steps after the
  next, ran both: the second register was stored at 0x264 and 0x265.
- So bits 10–8 and 12 mean in these forms of format 10 what they mean in format 00. With them, core 0 meets no
  format 10 or 11 guess on the model; two guesses are left, in 12 steps: format 01 with a register write (10) and
  stores to 0x3C0–0x3FF (2).

### On the chip: probe session 40 (2026-12-18)

The fortieth run ([checklist](../plans/wsp-probe-session-40.md)), the first for core 0: all 7 marks, no error; no
effect on. Core 0's program (the mixer) loads C from the 16-bit area (0x381–0x390) 18 times a sample. The area was set
on core 1, through the 32-bit register and through the area's own register pair, and loaded by our own programs.
Core 0 was only read.

- **A program load from the area gets the halfword in the top half**, the low half 0: the words the CPU wrote as
  0x00004000, 0x12345678, 0x0000C000, 0x00007FFF, 0x00000001 and 0x00008000 loaded into X as 0x40000000,
  0x56780000, 0xC0000000, 0x7FFF0000, 0x00010000 and 0x80000000. The CPU reads the same words as the halfword
  twice (0x40004000, 0x56785678, ..., as session 2 found).
- **So C from the area is a Q15 coefficient in its top half.** X = 0x10000000 × V (C's top half) gave 0x08000000,
  0x0ACF0000, 0xF8000000 and 0x0FFFE000 for 0x4000, 0x5678, 0xC000 and 0x7FFF; × C's low half gave 0 for all four.
- **In format 01, a C load from the area takes its own word.** X from 0x2F0 and C from 0x381 in one step: X ×
  V gave 0x0ACF0000 (0x381's 0x5678), not the 0x02000000 that C would give with X's word, as at 0x200 up
  (session 30). X was 0x10000000. Two of core 0's 18 loads take this form.
- **Registers +0x04 and +0x12C are the area's index and value.** On core 1, +0x04 = 7 and then +0x12C =
  0x11112222 left 0x22222222 at 0x387: the value's low halfword, at 0x380 + the index. +0x04 reads back the
  index. Core 0's area read as the 18 writes 1.07 makes there at power-on leave it, and the one it makes later
  (index 0x10, 0x7FFC): 0x4000 at eight words, 0x7FFC at 0x390, 0 at the rest; +0x04 read 0x0010.
- **One write didn't land as it was written.** +0x04 = 6 and then +0x12C = 0x2000 left 0x386 at 0x00B8, then
  0x0114 a read later, rising, as if it moved toward 0x2000 a step at a time. 0x387, written just after, held its
  value at once. Why is open: a ramp on level changes would fit 0x386, but not 0x387.

### On the chip: probe session 39 (2026-12-18)

The thirty-ninth run ([checklist](../plans/wsp-probe-session-39.md)): all 4 marks, no error; no effect on, nothing
playing; nothing written. Core 1's program and working RAM read once, its words 0x200–0x21F every 50 ms for 3 s.

- **The program was the emulator's Filter+Drive at its stored settings**, every step.
- **Its output with silence in carries the model's offset.** The words read only two values besides 0: 0x0044A358
  (173 times), the model's right output (0x216) exactly, and 0x0044A370 (79 times), 16 above the model's left
  (0x214, 0x0044A360). So the offset is the chip's own, not a misreading of the model's; 16 in a 32-bit word is
  far below anything audible. The 5 Hz high-pass in the emulator stays, standing in for the outputs' coupling.
- **Where they read is the banks' doing.** The values came in runs of about seven reads, across any of the 32 words,
  between runs of 0, as the CPU's side of the banks swaps every seven reads or so (sessions 4–7): one side read 0
  throughout (the area core 0 writes, silent here), the other Filter+Drive's values at words it doesn't store, each
  run starting with 0x0044A370 and going on with 0x0044A358. So this read can't place the two values at 0x214 and
  0x216; the model's values make the left one 0x0044A370.
- **The input words** read 0 whenever the zero side was read; on the other side they read the same two values, so
  they can't be told apart from the output there.

### On the chip: probe session 38 (2026-12-18)

The thirty-eighth run ([checklist](../plans/wsp-probe-session-38.md)): all 11 marks, no error; no effect on; core
1's program read back at the end as 1.07's Filter+Drive. Nine products with C's low half (first halfword bits 1–0 =
1 or 3, bit 15), C and B latched and X loaded from words written eight times so both banks held them.

- **They scale before the shift, as session 37's products do.** X 3 × a low half of 0x8000 gave 1 at ×1, 3 at ×2,
  6 at ×4 and 24 (0x18) at ×16; −3 at ×4 gave −6. Isolator's two forms at ×4 gave 6 too: 0x0071 (X × C's low
  half, the result to the second register) and 0x1073 (B × C's low half, to the third), as did 0x0003.
- **C's lowest 8 bits take no part.** 0x12345679 × a low half of 0x0001 × 4 gave 0, not 0x48D1. X keeps all its
  bits (session 37), so the low half counts from bit 8: either the latch C drops its low byte, or this product
  does. Every earlier session's C had a low byte of 0.
- **The registers read 0**, as the model has it: a register write takes such a result shifted right by 15 more.

The model now leaves C's low byte out of this product, and no longer counts the scale there as a guess. All five
effects come out bit for bit as before (their C words have a low byte of 0), and none meets a counted guess.

### On the chip: probe session 37 (2026-12-18)

The thirty-seventh run ([checklist](../plans/wsp-probe-session-37.md)): all 12 marks, no error; no effect on; core
1's program read back at the end as 1.07's Filter+Drive. Ten products of our own that fall between two integers, X
loaded from words written eight times so both banks held them (they read back with all 32 bits), each result
stored, and written to the second register.

- **The scale applies before the shift, and the shift rounds down.** 3 × 0.5 gave 1 at ×1, 3 at ×2 and 24 (0x18)
  at ×16; 0x4000 × 2⁻¹⁵ × 2 gave 1; 0x7FFFFFFF × 0.5 × 2 gave 0x7FFFFFFF, as sessions 34 and 36 copied it. So
  the multiplier keeps X × the coefficient × the scale whole and drops the low 15 bits after.
- **Rounding down, not to nearest nor toward 0:** 5 × 0.5 gave 2, −3 × 0.5 and 3 × −0.5 gave −2, −1 × 2⁻¹⁵
  gave −1 (0xFFFFFFFF), 0x12345679 × 0.5 gave 0x091A2B3C.
- **The register write took the same value** as the result in every part.

The model shifted first and scaled after, which lost up to scale − 1 at the bottom. It now scales first. Filter+Drive's
output moves by up to about one millionth of full scale on a sweep; the other four by at most 16 in the 32-bit
word. A product with C's low half (a shift of 16) at a scale above ×1, which session 37 didn't try, is scaled first
too and counted as a guess; Isolator has six a sample. (Session 38: they scale first too.)

### On the chip: probe session 36 (2026-12-18)

The thirty-sixth run ([checklist](../plans/wsp-probe-session-36.md)): all 10 marks, no error; VOICE TRANS on, FORMANT
fully left, EFFECT LEVEL fully right, DIRECT LEVEL fully left; core 1 read back at the end as at boot. 1.07's Voice
Trans ran with our steps after it copying eight ring words out each sample, as in session 34, and a store that
could set ring 0x04B after step 262's own.

- **Step 262's word is a loop.** What it stores at ring 0x04B comes back the next sample as 0x04C, which steps 243,
  247 and 253 read and nothing stores. On the model the jumps at 249 and 255 pick a path by its sign: once 0 it
  stays 0, from a positive value it gives 0x00300000, and a negative value passes through.
- **On the chip it read 0x00300000 at every read** (mark 3), as in session 34; **set to 0, it stayed 0** for the
  whole second after (mark 5); **set positive, it went back to 0x00300000** (mark 9). Both as the model has them.
- **The negative case wasn't tried.** The forced value was written once at 0x2F0, in the two banks that swap
  (0x200–0x37F, session 2), so the other bank kept the value before it: the force alternated between 0xF0000000 and
  0 (mark 6), then 0x01000000 and an older value (mark 8), and the word ended at 0 after mark 6. Earlier sessions
  wrote such words twelve times with pauses so that both banks hold them.
- **So no rule of the model differs here; its start did.** The offline runner `wsp-run` started the model from the
  emulator's memories, where nothing the program stores is kept: the ring was all 0, and the loop stayed 0. In the
  emulator the model runs from power-on, through Filter+Drive (core 1's program with no effect on) and 1.07's
  rewrite of the program, and the loop is at 0x00300000 within 50 ms of pressing VOICE TRANS. `wsp-run` now takes
  that core. The two states sound different: on a 220 Hz sine, Voice Trans's output was about 1.5 times louder
  with the loop at 0.
- **A copy of a saturated word is exact on the chip.** The counter's copy (X × 0.5 × 2) read 0x7FFFFFFF, as in
  session 34; the model gave 0x7FFFFFFE, because it shifted a product by 15 before the scale. Either the chip
  applies the scale first, or it rounds; this word couldn't tell. (Session 37: the scale first, rounding down.)
- **Mark 1's read of the ring** (0x000–0x1FF while Voice Trans runs) can't be laid beside the model's word for word:
  the ring moves one word a sample while the CPU reads its 512 words.

### On the chip: probe session 35 (2026-12-17)

The thirty-fifth run ([checklist](../plans/wsp-probe-session-35.md)): all 27 marks, no error; DJFX LOOPER on, the
knobs untouched; core 1 read back at the end as at boot. Each guess the model still made for 1.07's five effects,
tried with our own words in the forms 1.07 uses. 26 of the 27 marks gave the model's answers.

- **Read requests at 0x20D, 0x210 and 0x213 read as at 0x20A** (marks 2–4): with the Looper's table and the address
  0x20002800, each port got the count from 7 samples before, the next 8, the third 0x40000000. Address 0x20002000
  gave a fraction of 0 (mark 5), and 0x203E8000 the count from 1005 samples before (mark 6, 1000 words further).
  (Some reads gave 6 or 16 samples instead of 7: the probe reads the ports and the count while the chip runs.)
- **One step between the address and the request doesn't stop it** (marks 7–9): a filler (kind 0 at 0x2F0), a
  load, or a step writing the second register with itself, each read as with none. So session 32's marks that read
  nothing (two filler steps between) are still unexplained; 1.07 never does it, and the model doesn't block them.
- **Delay's write ports 0x30A and 0x30B write at their table words** (marks 10, 11): with Delay's table, a count
  stored at 0x30A, read by a request at 0x4C002800 (its word 0x24C000 + 2, half a word), came back 7 and 8 samples
  later; 0x30B at 0x4E002800 the same. With sessions 29 and 30, all eight table ports are now seen.
- **Bit 13 makes the sum wrap, in every form 1.07 uses** (marks 12–18): 0x2470 (the result + the second register)
  0x30000000 + 0x60000000 gave 0x90000000, and 0xD0000000 + 0xA0000000 gave 0x70000000; 0x2270 (+ B), 0x2150 (the
  coefficient << 12 + X: 0x83000000), format 01 0x6470, format 10 0xA460 and 0x2C70 (a subtraction) wrapped alike.
- **Format 10 0x9100 writes X to the third register** when its condition holds (mark 19, code 15), and not with code
  9 when the second register was positive (mark 20). **But not with code 9 after the second register was set
  negative** (mark 21): the program then wrote the third register 0x08000000, positive, six steps before format 10.
  Every probe so far fits conditions that test the last register write, to the second register or the third (the
  sessions that measured the codes wrote only the second). The model now does; it changes none of 1.07's five
  effects bit for bit, and a condition that would have come out otherwise is counted as a guess.
- **A product with C's low half reaches the second register >> 15, as the third** (marks 22–24): X × C's low half,
  then 0x0470 gave 0x10000C00 (0x06000000 >> 15 + 0x10000000), 0x0473 (Isolator's form) the same, and 0x1470 the
  third register as in session 28.
- **0x0472 with bit 15 writes the result from before its own product** (mark 25: 0x40000000, not 0x14000000), and
  **format 11 with code 8 saw the second register as two steps back** (mark 26: 0 there, 0xA0000000 five steps back;
  it jumped). Both as the model has them, so neither explains Voice Trans's step 262 (session 34).

On the model, these are no longer counted as guesses: read requests at the four ports, the delay memory's ports,
bit 13's wrap, format 10's 0x9100 and 0xA460, and a low-half result into the second register.

### On the chip: probe session 34 (2026-12-17)

The thirty-fourth run ([checklist](../plans/wsp-probe-session-34.md)): all 6 marks, no error; VOICE TRANS on, FORMANT
fully left, EFFECT LEVEL fully right, DIRECT LEVEL fully left; core 1 read back at the end as at boot. 1.07's Voice
Trans ran on the chip with its end step moved from 1073 to 1105 and our own steps in 1073–1104 copying eight ring
words to 0x2E0–0x2E7 each sample, read 60 times over 3 s.

- **The program on the chip is the emulator's** at steps 1060–1109, ending at 1073, and its working RAM to 0x303F.
- **The counter saturates, as on the model:** 0x7FFFFFFF this sample and last, at every read; the word step 285
  latches, 0x1FFFFFFF.
- **The length doesn't: it wraps.** This sample's length minus last sample's was 0x03FFE000 at nearly every read
  (0x571D4000 and 0x531D6000), the values all over the 32-bit range from one read to the next: a sum that wraps.
  The model saturated it at 0x7FFFFFFF. Its step (288) has first-halfword bit 13 set, which no session had tried
  with a sum that overflows; with bit 13 the model now wraps (counted as a guess), and the copies follow the chip's.
- **The phases move**, between 0 and 0x01F80000, the second 0x01000000 from the first (the model's were stuck at 0).
- **What step 262 stores is 0x00300000** on the chip at every read; 0 on the model.

### On the chip: probe session 33 (2026-12-17)

The thirty-third run ([checklist](../plans/wsp-probe-session-33.md)): all 17 marks, no error; no effect on; core 1
read back at the end as at boot.

- **Format 01 writes a register as format 00 does.** The six forms Voice Trans uses (first halfwords 0x5170,
  0x4270, 0x41F0, 0x44F0, 0x6470, 0x4070), each from session 30's registers, with no memory operand and with the
  operands 1.07 gives it, left every register as the model had predicted: bit 12 sends the write to the third
  register, bits 10–8 add X, B or the second register, bit 7 negates the result, bit 13 changes nothing here,
  the sum saturates (0x30000000 + 0x60000000 gave 0x7FFFFFFF), and X is the one from before the step's own load
  (0x41F0 with 0x0C000000 loaded gave −0x30000000 + 0x60000000). 0x5170's two stores of the second register
  both landed in the ring (0x10000000 at 0x010 and 0x044).
- **Format 11 0xC400 writes nothing visible and jumps as modelled.** With the addend 4 (the second register) and
  select 0, the second register was unchanged; with its condition false all nine steps after it ran, with condition
  15 only the one after the jump.

So the model's answers were right for every mark, and these forms are no longer counted as guesses. On the model,
Voice Trans now leans on no guess but its two read requests.

### Voice Trans on the core model (2026-12-17)

Voice Trans (FX 2) changes a voice's formant (the manual: FORMANT, EFFECT LEVEL, DIRECT LEVEL); it isn't a pitch
shifter. It reads its input at 0x201 and 0x203 and stores its output at 0x210 and 0x212; its working-RAM table is the
Looper's (0x308 writes at 0x220000, 0x309 at 0x222800, no read word). On the model its effect sound has the input's
spectrum at every FORMANT setting, so the formant doesn't move. What the model shows:

- **How it reads.** Each sample it stores the input at 0x308 and asks for two reads (0x20A and 0x20D), at
  0x20000000 plus a phase × 0x80, the phases kept in ring words. FORMANT sets how far a phase moves each sample
  (the coefficients of steps 329 and 337: 0.5, 0 or −1 from left to right).
- **The phase stops.** Steps 324–331 reset a phase to 0 unless a length (ring word 0x052) grew since the sample
  before; otherwise they add FORMANT's step. The length adds up a counter (steps 262–268) that adds 0x03000000 each
  sample and saturates after 43 samples, so the length saturates within 100 samples, and from then on the
  phase is reset every sample (step 330 ran on 37 samples of 2000). The counter's steps don't depend on the input,
  nothing else in the program stores that word, and 1.07 writes nothing to core 1 while the effect runs (2 s watched
  in the emulator).
- **On the chip (session 34) the counter saturates too, but the length wraps.** The step that writes it (288) has
  first-halfword bit 13, and with bit 13 the sum wraps instead of saturating: the length is a sawtooth that grows by
  0x03FFE000 a sample (the saturated counter's share) and repeats every 64 samples, and the phases move. With that in
  the model, its copies of those words follow the chip's: the length's step, the phases' 0x80000 a sample within
  0–0x01F80000, the second head 0x01000000 from the first.
- **The sound.** FORMANT now changes the effect sound on the model (`tests/wsp_effects.rs`); with a vowel-like input
  (a 140 Hz pulse through 700 and 1200 Hz resonances) the effect sound's spectrum spreads, its centroid about
  1400 Hz at 12 o'clock, 1600 Hz fully left and 2100 Hz fully right. The program reads with two heads a few words
  apart, the grain 64 samples long, so its formant change is not a clean shift of the envelope; whether the model
  sounds as the unit does isn't checked. What step 262 stores was 0x00300000 on the chip and 0 in `wsp-run`:
  session 36 found it is a word the program feeds back to itself, which `wsp-run` started at 0. The model
  running in the emulator lands on the chip's value, and `wsp-run` now starts from that model.

### On the chip: probe session 32 (2026-12-17)

The thirty-second run ([checklist](../plans/wsp-probe-session-32.md)): all 15 marks, no error; DJFX LOOPER on, the
knobs untouched; core 1 read back at the end as at boot. Then a listen with headphones.

- **The Looper on the chip is the emulator's.** Its working RAM to 0x303F and steps 0–127 read back as the emulated
  1.07 leaves them: the table has two write words and no read word.
- **A kind-0 step at 0x20A is a read request.** With the Looper's table, a count stored at 0x308 each sample, the
  second register set to 0x20002800 and the step right after: 0x30A returned the count from 7 samples before, 0x30B
  from 8 samples before, and 0x30C 0x40000000 (the fraction 0x800, half a word, from bit 19), steady over 0.5 s.
  0x308's word is 0x20000 (0x220000 modulo 2^21), so the read is 2 words behind it and 5 samples late: one sample
  more than the table's read ports.
- **With two other kind-0 steps between, nothing was read.** The same with two of the probe's filler steps (kind 0
  at 0x2F0, coefficient 0x4000) between the address and the request: the ports kept old words for
  the whole mark, whatever the address (0x20002000, 0x20002C00, 1000 words further), the port (0x210) or the table
  (Delay's), and also with no request at all. They changed at the marks' edges, while the probe cleared and wrote
  the program, with the last address (0x60000000 in the fraction port after 0x20002C00), so the request worked
  whenever those two steps were gone. Not known: whether any kind-0 step at 0x200–0x2FF just before stops it, how
  near it must be (one or two steps did, five didn't), or something else in those steps. In 1.07's programs (Voice
  Trans, Delay, the Looper), the nearest kind-0 step at 0x200–0x2FF before a request is 9 steps away or more.
- **Format 01 with both operands in the ring: each takes its own word.** With 0x50000000 stored at ring 0x010 and
  0x20000800 at 0x044 in the same sample, a load from one and a latch (C, or B) from the other gave X = the load's
  word and the latch the other, in both orders: as the model had it (Delay's last guess on its signal path).
- **The listen** (DJFX Looper, pad A1): with the loop off, SPEED at 0.0 gave silence and 1.0 the sample. With the
  loop turned on while A1 played, the sound kept repeating after the pad was let go; turning SPEED to 12 o'clock
  slowed it down until it stopped; fully left played it backward. All as on the model.

On the model, the read latency became 4 (the model's answers for marks 3–14 were right but one sample early at mark
9), the ring rule is no longer counted as a guess, and the request still is at other addresses and when other
kind-0 steps come just before.

### On the chip: probe session 29 (2026-12-16)

The twenty-ninth run ([checklist](../plans/wsp-probe-session-29.md)): all 21 marks, no error; core 1's program and
working RAM read back at the end as at boot. Words the probe writes to 0x200–0x37F reach one of the two banks (session
3), so only words a program stored (both banks) are read below.

- **Format 01 has two memory operands of the same kinds,** the second halfword's and the third's: with an empty
  first operand, the second stored the result, the second or the third register (kinds 1–3), loaded X (4) and set
  B, R or C (5–7), as the first operand does. With two stores both landed; with two loads X held the first operand's
  word. 0x4000 alone changed no register; 0x4001 wrote the product X × V, with X and C as they stood before.
- **One read beside another took another word.** A load of 0x50000000 by the first operand beside a kind 7 at
  0x2F4 (0x20000800) by the second left C with a low half of 0, as if the latch took the load's word, or a ring word
  (0x2F4 & 0x1FF). 1.07's Delay pairs a load from a delay port with a kind 7 at a ring word and multiplies the two,
  which only makes sense if the latch takes its own word; untested.
- **The delay memory moves words on its own, once a sample.** With core 1's working RAM at 0x3014–0x301C as 1.07's
  Delay leaves it (a control word; 0x220000, 0x236000, 0x24C000, 0x24E000; 0x35886 twice, 0x4B886 twice), a counter
  stored at 0x308 came back at 0x30C and 0x30D about 88,200 samples later: 0x35886 − 0x20000 (0x220000 modulo 2^21)
  = 0x15886 = 88,198, so each port reads or writes the 8 MB memory at its table word plus a pointer that goes down
  by one a sample, as the ring's base does. The transfers ran with no program step at the ports (a stopped program's
  last word at 0x308 kept arriving), plain loads read the ports as format 01 does, and a port's word changed during
  a pass (a later load saw the next sample's). With the table cleared nothing moved. 0x30E and 0x30F (0x4B886,
  0x15886 after 0x309's 0x36000) read nothing: no part stored at 0x309. Stores at 0x30A and 0x30B came back nowhere
  in the session.
- **On the model** (`wsp_core.rs`): format 01's second operand, and the delay memory as above (counted as a guess
  beyond 0x308 to 0x30C). 1.07's Delay then echoes at 2.000 s and 4.000 s, the second half as loud; but its TIME
  knob, synced to the tempo (the display shows note values: `t1`, `t4`, `t8t`, `t32`), changes no table word and only
  two coefficients slightly, so how the delay time is set is open. Voice Trans still passes its input dry; DJFX
  Looper (a table of two words, no read port) stays silent.

### Other Roland firmware

The WSP name is on chips in other Roland instruments from about 2007 to 2011. The GR-55 (2011) has one marked
R05011845 WSP, beside an R8A02021ABG (photos in a 2018 Reverse Engineering StackExchange question). A StackExchange
answer gives the V-Synth GT's as T6TZ3XBG-0001. A post about the SD-80 on chrisoft.org lists two T6TZ3AFG-0001 (WSP)
in the Fantom-G, "w/ 64 Mbit RAM each": 8 MB each, as here. None of these sources gives a datasheet or an instruction
set.

Roland's GR-55 1.50, Fantom-G 1.50 and V-Synth GT 2.00 updates are kept in `official/other/`, which is
gitignored, like 1.07.

**GR-55** (`gr55_sys_v150.zip`): an LHA archive of an SH image, `appli.bin`.

- **The same effects library.** The class names include 1.07's effect classes (`CMfxSUPFIL`, `CMfxRING`,
  `CMfxSLICER`, `CMfxSPACED`, `CMfxSTPH`, `CMfxSTFLG` and others), the same `CXVDSPDrv` base driver, and a
  `CEZUtilWSP` page. There is no `CWSPDrv` name, but there is a `CSSCDSPDrv`.
- **The same coefficient tables.** 47 KB from 0x0C119590 and 20 KB from 0x0C126560 in 1.07 are byte for byte in
  the GR-55 image, right after its own program tables.
- **The same instruction format.** The GR-55's programs are tables of three-halfword steps, laid out like 1.07's.
  One program that the GR-55 shares with 1.07 lines up step for step: the first halfwords are all the same, the
  addresses in the effect area move by 0xF4, and those above 0x200 by other amounts. The shared I/O address 0x3D6
  doesn't move. Other programs line up only in parts.
- **Which chip runs them is not shown.** The GR-55 has both a WSP and an R8A02021ABG, and its code names an SSC
  DSP driver.

**Fantom-G** (`fantom-g_v150.zip`), with two WSPs:

- **The code image, `fan_g_upa.bin`, is LZSS-compressed** after an 8-byte header (the compressed and unpacked
  lengths, big-endian): a 4 KB window, flag bits taken
  low bit first (1 for a literal byte), and a reference of two bytes giving a 12-bit position and a 4-bit length (3
  to 18 bytes), in a window that starts zeroed and fills from 4096 − 18. It unpacks to 19.5 MB of little-endian SH
  code and data, loaded at 0x88200008. The second image, `fan_g_upc.bin`, is eight LZH archives whose names say
  panel, sequencer, sample and sound data; they were not unpacked.
- **The same driver and a larger effects library**: `CWSPDrv`, `CXVDSPDrv`, and many more `CMfx…` classes than 1.07
  has.
- **The same instruction format and coefficient tables**, stored as little-endian halfwords. The programs fill
  0x459C00–0x46C000 in the unpacked image, about 12,000 steps, followed by both coefficient tables. The two opening
  steps of 1.07's two base programs occur four times, which would fit two WSPs. Code points to the tables directly,
  with no header, and few of 1.07's programs appear whole: one matches its pattern of operations in 85% of its
  steps.
- **The fields hold.** Pairs of repeated stretches inside one image (copies, and blocks repeated with other
  operands) give 1,954 pairs of steps in the Fantom-G and 18,364 in 1.07. In both, the first halfword never
  differs, and the second differs only in bits 9–0. When bit 14 of the first halfword is set, the third halfword
  differs only in bits 9–0 in all 79 of the Fantom-G's pairs, and in 999 of 1.07's 1,016. The 17 exceptions are
  blocks repeated with other parameters, not copies: the copies with headers had none.

**V-Synth GT** (`V_Synth_GT_Ver_200.zip`), with one WSP:

- **`vsynth_gt.bin` is a chain of blocks**, each with the Fantom-G's 8-byte header and LZSS, separated by 40-byte
  version tags (`I035UPDT…`, `I035APLI…`). The first block (0.47 MB) is a loader; the second unpacks to 11 MB of
  little-endian SH code and data, loaded at 0x88080008. The remaining 105 MB, after an `I035APLI` tag, were not
  unpacked.
- **The same driver and test pages**: `CWSPDrv`, `CXVDSPDrv`, 269 `CMfx…` class names, and test-mode strings for a
  WSP program dump and a WSP SDRAM test.
- **The same instruction format and coefficient tables**, little-endian, with the programs just before the tables.
  The two opening steps occur twice, as in 1.07, which also has one WSP. Its tables start after a list of pointers,
  not the two-pointer header of 1.07's.
- **Two of 1.07's programs appear whole.** The one the GR-55 also has lines up in all its steps, another in 93%. In
  the steps where they differ, the first halfword never changes, the second only in bits 8–0 (operands move mostly
  by 0x9C), and, when bit 14 is set, the third only in bits 9–0 (43 pairs). Its own copies move by 0x96.
- **The fields hold.** Its repeated stretches give 30,424 pairs of steps. The first halfword never differs, and the
  second only in bits 9–0. When bit 14 is set, the third differs only in bits 9–0 in 2,563 of 2,631 pairs. The 68
  exceptions, mostly in bit 11, are again blocks repeated with other parameters.

To emulate an effect, the rest of the instruction would have to be decoded: bits 13–0 of the first halfword, which
hold the operation; bits 12–10 of each operand; and how the program reaches the 8 MB SDRAM. Dataflow alone has not
settled these. Comparing the same effect across firmwares, or a decoded guess against a recording of the effect on
an SP-404A, would test them.

## Tests

`tests/audio.rs` uses tones imported with the stock import: 12 mono tones on bank A and 6 stereo tones on bank B,
from 220 Hz up in steps of 55 Hz. Each test is skipped without `official/`.

- **One pad.** Past the fades, pad A3 plays (s × 127 >> 10) × 8 for every frame of its sample, at some offset,
  then silence.
- **Twelve mono pads**, pressed together, give each tone at the expected level on both sides (within 5%), with no
  dropout.
- **Six stereo pads.** Each tone is at the expected level on the left and at half that level on the right.
- **Sampling.** REC, BANK C/H, pad 1, then REC starts recording and REC stops it, with a second of stereo noise
  played into the line input in between. The file 1.07 writes holds the noise exactly. Pad C1, held, plays the
  recording back at level 127.

## Speed

With 1.07 and a release build, on a quiet 2015 desktop CPU (Xeon E3-1245 v5, 3.5 GHz), 2 s of machine time, best
of three runs (2026-12-22). "Before" is the same measurement without that day's changes, the last two rows of the
next table:

| On the Play page | Before | Share of real time |
|---|---|---|
| Idle, effects off | 116% | 207% |
| One stereo pad, effects off | 108% | 187% |
| Twelve stereo pads, effects off | 83% | 136% |
| Idle, FILTER+DRIVE | 112% | 151% |
| One stereo pad, FILTER+DRIVE | 104% | 143% |
| Twelve stereo pads, FILTER+DRIVE | 79% | 121% |
| Twelve stereo pads, DELAY | 78% | 127% |

`cargo run --release -p four0four-next-machine --example speed` measures them again. It also prints a fingerprint
of what ran and of the sound: a change that only makes the emulator faster leaves both as they were.

Once the audio streams run, 1.07's mixer processes 12 voices for every block, playing or not. Most of the host
time goes there: about 38 million interpreted steps per second of machine time, 50 million with twelve pads. At
E9's commit idling ran at 45% of real time. These changes made the difference, and none of them changes what runs:
the trace hashes are the same as before. (The first rows were timed on another day than the last two.)

| Change | Host time for 1 s idle |
|---|---|
| E9 as committed | 2.35 s |
| Memory words read and written whole, not byte by byte | 2.13 s |
| The busy-loop check reads one word, and the rest only on a match | 1.84 s |
| Decoded instructions cached on the bus (below), fetched once per step | 1.22 s |
| Register numbers masked to 4 bits, so indexing needs no bounds check | 1.09 s |
| A fast path for SDRAM and on-chip RAM accesses | 1.06 s |
| The instruction step inlined into the machine's step | 0.91 s |
| Fixed-size history rings (64 steps, 512 accesses) | 0.83 s |
| Accesses hashed and kept as they happen (`record.rs`), not gathered and gone through after each step | 0.72 s |
| Interrupts, devices and stops looked at only when they can have changed (`Machine::burst`) | 0.48 s |

**Bursts.** `Machine::run` executes instructions in a tight loop until one reaches a device's register, changes
the CPU's interrupt mask, sleeps or raises an exception, or until the next device event is due. Nothing else can
let an interrupt in or stop the machine. Runs with a breakpoint, a watchpoint or a trace go one step at a time.
`tests/boot.rs` checks that 1.07 starts up the same way in bursts, with a watchpoint and in single steps.

With effects on, the WSP's two programs run on a second thread, and the CPU waits for it when it falls behind.

The two emulator crates are built as one codegen unit each in release builds (`Cargo.toml`). Fat LTO over
the whole binary was no faster and took 4 minutes to link.

**Decoded instructions** (`code.rs`). The bus keeps the decoded form of each instruction fetched from SDRAM or
on-chip RAM in a direct-mapped table of 64K slots, keyed by address.
- Every write to either empties the slots it may touch, including a 32-bit instruction starting in the halfword
  before, so rewritten code runs as rewritten (`tests/boot.rs` checks this).
- Code in the flash is decoded at each fetch.
- A copy of the machine starts with an empty table.

**The drums** (2026-12-27) take far more than 1.07 does: they make their sound with floating point, from code they
put in the on-chip RAM. A pattern of theirs ran at 35 to 40% of real time, one from the generator at 26 to 30%. The
heaviest generated pattern tried runs 102 million interpreted steps per second of machine time, and making a new set
of drums and patterns 180 million, for half a second. What changed, with the share of real time of one generated
pattern, effects off:

| Change | Share of real time |
|---|---|
| Before | 28% |
| Code in the on-chip RAM is kept decoded, as SDRAM's is | 71% |
| The host's own arithmetic for FADD, FSUB, FMUL, FMAC and FDIV on ordinary singles, flags included (`fpu.rs`, `quick_…`) | 82% |
| No hash and no history in the play window (`Machine::set_recording`) | 97% |
| PC and instruction count held by the burst; one flag for all that ends it; delay slots kept decoded | 105% |
| A short path for instructions that only work on registers (`Insn::plain`, `Cpu::exec_plain`) | 115% |
| The same for more of them, quick FCMP, shorter memory accesses | 125% |

- With effects on it is about 113%. Paced as the play window is, six generated sets then played with 2 to 4 short
  gaps in 20 s, where there were 46. Making a set still holds the sound up for about 0.4 s.
- What runs and the sound are the same after each change: the fingerprints didn't move.
- `crates/sh2a` checks the quick operations against the general ones on a million operand pairs in both rounding
  modes, and the short path against the long one for every plain instruction.
- Tried without gain: the compiler's options for newer CPUs, the instruction code as a function of its own (slower),
  a function for each memory and FPU instruction. What is left is mostly the host's mispredicted jump to each
  instruction's code. Only translating blocks to host code would avoid it.

**Busy loops.** `Machine::step` recognises three of 1.07's busy loops by their code and runs as many passes at
once as the next device event allows. The result is the same, and only the trace hash differs, since fewer
steps are recorded.

| Loop | What it does |
|---|---|
| Countdown (`delay_loop`) | counts a register down |
| Tick count (`ms_task_wait`) | counts idle passes until the 1 ms flag is set |
| Tick wait | waits for that flag |

`Machine::fast_forward` (on by default) turns the skip off for comparison. `tests/boot.rs` checks that the
machine state is identical with it on and off.
