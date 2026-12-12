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
  (32-bit) or +0x0A (16-bit). The stand-in keeps none of it: the programs are never run.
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
- **Mix.** When the last byte of a block arrives at 0x2400, the stand-in adds up the four buses and multiplies
  the sum by 8 (`OUTPUT_GAIN`), saturating at 16 bits. The result is queued for output.
  - With the gain of 8, one voice at level 127 comes out at about its sample's own level: (s × 127 >> 10) × 8.
  - The real output gain is not known.
  - When the queue is empty after audio has started, the frame is silent and counts as a dropout.
- **Line input.** Frames from the host wait in a queue, which can start at a given machine time. They come back
  in the next block read from 0x3000, on channels 0/1. The other channels read 0.
- **Resample routing.** 1.07 chooses what it records by rewriting words of the WSP's program: an index write at
  +0x0C, then three 16-bit data writes at +0x0A. Entering the resample page, and REC for line-in sampling, rewrite
  the same nine words; only the one at index 0x19DC differs. Its second halfword is 0x9F00 for resampling, the input
  level for line-in sampling (0x20 by default, with +0x1007 set to it first), and 0xBF00 or 0xBFE0 when recording
  ends. While it is 0x9F00, the stand-in returns the frames it plays, at the output gain, in place of the line
  input. The bus still treats these registers as stand-ins and shows the writes to the model
  (`Wsp::program_write`). Evidence: the trace of both flows on 1.07, and the owner's resample on the SP-404A,
  whose clean tones came out at 1999 of 2000 (the stand-in's gain gives about 1985).
- **Busy flags** read 0 at once. The rate register reads back what was written.
- **Determinism.** The WSP's events are on the machine clock like any other device's. Headless runs with audio
  are as reproducible as before, and the trace hash covers them.
- **The rest stays a stand-in**: the uploads, the other registers, the effects (a resample records the mix
  dry), and the input gain that CTRL 3 sets. The report lists the stand-in accesses as before.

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
  coefficient (see above: of the steps with it set, 80% have a non-zero coefficient; of those without, 85% have
  0). Bits 12–10 would then be an operation, eight values, not identified.
- **Third halfword**: a coefficient, written alone at step + 3 (`wsp_write_coef`). Some steps use it otherwise:
  the driver also sets its bits 15–13 alone (`wsp_set_coef_top`) and its bits 9–0 alone (`wsp_set_coef_low`), a
  second address.
- **The resample routing word** changes the coefficient and its scale, not the operation: the recording takes the
  mix through a coefficient of about 1/6 at scale ×1 while resampling, and 0.5 at scale ×2 (1.0) otherwise
  (reading coefficients as Q15).
- **Working RAM holds 24-bit data and external RAM addresses.** One method writes a value shifted left by 8 (24-bit
  data in the top of the word). Another changes only bits 20–0 of a word (`wsp_set_iram_addr`): 2^21 words of 4
  bytes is the WSP's 8 MB SDRAM, so these are delay-line pointers. FX 3's switch moves between two of them.
- **More registers.** +0x34 reads back a 10-bit value and a flag in bit 10, perhaps the moving base of the
  operand addresses. +0x04 takes an index (n − 0x380) and +0x12C a 32-bit value (two 16-bit halves) for it: this
  is what switching FX 1 on writes.
- **The first halfword is never changed by the driver**, so nothing in 1.07 shows its fields.

To emulate an effect, the rest of the instruction would have to be decoded: the eight operations in bits 12–10 of the
second halfword, the first halfword (perhaps external RAM and output control), and how the program reaches the 8 MB
SDRAM. The next step would be to compare the slots of the five effects, then check a decoded program against a
recording of the same effect from an SP-404A.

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

With 1.07 and a release build, on a 2015 desktop CPU (Xeon E3-1245 v5, 3.5 GHz), best of three runs:

| Run | Machine time | Host time | Share of real time |
|---|---|---|---|
| Boot to the Play page | 3.2 s | 1.6 s | 200% |
| Idle on the Play page | 2 s | 1.65 s | 121% |
| One pad playing | 2 s | 1.65 s | 121% |

Once the audio streams run, 1.07's mixer processes 12 voices for every block, playing or not. Most of the host
time goes there: about 38 million interpreted steps per second of machine time. At E9's commit the same runs
took 4.5 s (45% of real time). These changes made the difference, and none of them changes what runs: the trace
hashes of the three runs are the same as before.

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

The two emulator crates are built as one codegen unit each in release builds (`Cargo.toml`). Fat LTO over
the whole binary was no faster and took 4 minutes to link.

**Decoded instructions** (`code.rs`). The bus keeps the decoded form of each instruction fetched from SDRAM in
a direct-mapped table of 64K slots, keyed by address.
- Every write to SDRAM empties the slots it may touch, including a 32-bit instruction starting in the halfword
  before, so rewritten code runs as rewritten (`tests/boot.rs` checks this).
- Code elsewhere (on-chip RAM, flash) is decoded at each fetch, as before.
- A copy of the machine starts with an empty table.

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
