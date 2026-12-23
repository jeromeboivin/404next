# Can the SP-404 play the drums in real time?

An investigation of the processor time of [the drums](drums-milestone.md), 2026-12-22. The owner's SP-404A ran the
[test](hardware-test-drums.md) the same evening and again the next morning, on 3.00.
Each figure below is marked **measured** (on an SP-404), **estimated** (from the model described here) or **unknown**.

## Verdict

**It fits.** Measured on the SP-404A, 2026-12-23, with the drums in the processor's own RAM and with
[live metal and partials](drums-live-metal-partials.md): no pattern of the first bank loses a block, alone, with the LFO or
with 12 pads ringing; 82 % of a block at most, for a limit of about 92 %. The figures are in
[the second run](#the-second-run-on-chip-ram-and-live-metal-and-partials). Two cases still don't fit: 12 pads stopping at the same instant, and
the heaviest sounds we could make with the LFO.

What the first run said, before those changes. **The limit is about 92 % of a block**: at 93 % a block is lost.

- **The drums alone: yes.** The first bank's patterns take 22 to 34 % of the processor. With 1.07's mixer the longest block
  takes 70 to 84 %, 89 % with the LFO effect: no block lost, but little to spare.
- **The drums with 12 pads ringing: at the limit.** In about five seconds, pattern 2 lost 2 blocks, pattern 6 none, pattern
  4 with the LFO 24. The processor was so full that the page itself fell behind.
- **Pads stopping: the worst moment, drums or not.** 1.07 fades a pad out as it stops, and that is its dearest work. 12
  stopped at the same instant lost 13 blocks **without the drums**, up to 24 with them.
- **The heaviest sounds we could make:** clean without an effect (82 %), broken with the LFO (129 %, a quarter of the
  blocks lost).
- **A late block costs one whole block**, 0.7 ms, and the sound goes on: 1.07 never had to start its streams again. What
  that sounds like nobody noted.

`drums-milestone.md` said 20 million instructions a second with the LFO effect. That test pressed HOLD and 5 at the
same moment, which muted a lane and played no effect. With the effect on it is **31.6 million**.

## The budget

| What | Value | How we know |
|---|---|---|
| Processor | SH7263: an **SH-2A** with FPU, not an SH-4 | [soc.md](../hardware/soc.md) |
| CPU clock | **200 MHz** | Measured; see below |
| Bus clock | 66.67 MHz | Follows from the clock table |
| A block | 32 frames: 725.6 µs, 145,125 cycles | 44.1 kHz |
| Caches | 8 KB code, 8 KB data, 4 ways, lines of 16 bytes | Hardware manual, section 8 |

**The clock.** The crystal is 16.665 MHz and the peripheral clock 33.33 MHz. In the manual's table of settings only
two fit: 133 or 200 MHz. The WSP probe's busy loop settles it. It took 26.6 ns a pass on the chip (352 − 35 samples for
270,000 more passes, sessions 2 and 3). The loop is `bra; dt; bt`: at least 4 cycles, 30 ns at 133 MHz. So it is 200. The test read
the register itself: 0x1104, 200 MHz.

## What happens in a block

1. DMA channel 1 finishes sending a block to the WSP and interrupts (`dma1_end`).
2. 1.07 calls its mixer, and our hook then adds the drums, with all interrupts masked.
3. **Only then** does 1.07 start the DMA again, for the block made the time before.

So a long mix delays the next transfer. The emulator hides this: it assumes one request a frame and keeps the requests
that come meanwhile. On the chip, edges missed while the channel is off would be lost, and 1.07 alone is already off
for about 7 frames a block. So the WSP must ask for its blocks another way, probably in a quick run with a block in
hand. In that case the limit is a little under 100 % of a block. **Measured:** the owner resampled 11 voices without dropouts
(2026-12-12), a load the model puts at around 40 % while they ring; how they stopped isn't recorded.
The test then found the limit: clean at 92 %, a block lost at 93.

**When a block is late** (measured): the next one comes a whole block later, so one is lost, and the streams go on. The drums also delay every
other interrupt: MIDI, the 1 ms tick, the input's blocks.

## Method

`crates/four0four-next-machine/tests/drums_cycles.rs` follows every instruction the emulator executes, 1.07's and ours,
through a model of:

- **the pipeline**: two instructions a cycle where the manual allows it, one of each kind, waits for results;
- **the FPU**: 3 cycles for add, multiply, multiply-add and conversions, one started each cycle; 12 for a division, 11
  for a square root; 2 for a comparison;
- **both caches**, with 1.07 and the drums competing for them;
- **the SDRAM**: 36 cycles a line (12 bus clocks), with 27 and 48 as the best and worst cases. Measured since: **40**.

**A check against the chip.** At 4 cycles a pass the probe's loop would take 20 ns; it took 26.6. So 1.07 at rest used
**24.8 %** of the processor (measured). The model gives 24.6 % for its interrupts and 27.7 % for all its work. This backs
the model on 1.07's integer code. The next section checks the rest.

**Not modelled:** the fetch unit's waits, DMA on the bus, SDRAM refresh, a real card's delays. All but the last make
the truth worse than the estimate. My allowance for the drums' own figures is ±20 % of their value; it is a judgement.

## Measured on the SP-404A

Percent of a block. A mean is the busiest 0.74 seconds'; "both" is the mixer with the drums. In brackets, the estimate.

| | Drums, mean | Drums, longest | Both, longest | Blocks lost |
|---|---|---|---|---|
| Silent | – | – | 25 (26) | 0 |
| 12 pads | – | – | 40 (43) | 0 |
| 12 pads stopping at once | – | – | 107 (96) | 13 |
| Pattern 1 | 25 (20) | 47 (35) | 71 (59) | 0 |
| Pattern 2 | 32 (30) | 57 (53) | 82 (79) | 0 |
| Pattern 3 | 22 (18) | 46 (36) | 70 (61) | 0 |
| Pattern 4 | 26 (18) | 55 (42) | 80 (67) | 0 |
| Pattern 5 | 27 (25) | 56 (48) | 80 (74) | 0 |
| Pattern 6 | 34 (28) | 56 (48) | 81 (73) | 0 |
| Pattern 7 | 30 (23) | 55 (46) | 79 (71) | 0 |
| Pattern 8 | 28 (27) | 60 (42) | 84 (67) | 0 |
| Pattern 4, LFO | 28 (22) | 65 (45) | 89 (70) | 0 |
| Pattern 2, 12 pads | 36 (36) | 56 (59) | 92 (93) | 2 |
| Pattern 6, 12 pads | 38 (37) | 53 (61) | 87 (96) | 0 |
| Pattern 4, LFO, 12 pads | 31 (29) | 69 (59) | 103 (96) | 24 |
| Pattern 2, 12 pads stopping at once, three times | 27 (33) | 48 (38) | 95, 133, 133 (130) | 3, 24, 24 |
| Heaviest | 49 (49) | 57 (56) | 82 (82) | 0 |
| Heaviest, LFO | 61 (61) | 105 (101) | 129 (127) | 1,507 |

- **The model holds:** 1.07's mixer within 2 points while pads ring, the drums' means within 8. The longest blocks were up
  to 20 points longer than estimated: the estimate followed half a second, the test four and a half.
- **The caches** are both on, in write-back mode, as assumed (CCR1 0x101). A line of the SDRAM takes 40 cycles.
- **A bounce** kept the audio interrupt waiting up to 40 % of a block. Nothing was lost in silence; with the drums or pads
  playing it could be. The test's own figure for it (155 %) also holds other tasks' work, and says nothing.
- **How many pads fit**, worked out from these figures, not tried: one ringing pad adds 1.2 points to the longest block,
  so some 6 beside most patterns; one stopping adds nearly 7 for some 20 ms.
- With patterns 2 and 6 and 12 pads the test's guard stopped the drums early, as the page had fallen behind.

### The second run: on-chip RAM, and live metal and partials

2026-12-23, the same machine and the same test, built from `claude/drums-live-metal-partials`. First run → second run. All
eight patterns use at least one of the new sounds, so the gain is what is left of on-chip RAM's after paying for them.

| | Drums, mean | Drums, longest | Both, longest | Blocks lost |
|---|---|---|---|---|
| Silent | – | – | 25 → 26 | 0 |
| 12 pads | – | – | 40 → 39 | 0 |
| 12 pads stopping at once | – | – | 107 → 107 | 13 → 11 |
| Pattern 1 | 25 → 16 | 47 → 44 | 71 → 67 | 0 |
| Pattern 2 | 32 → 27 | 57 → 42 | 82 → 65 | 0 |
| Pattern 3 | 22 → 16 | 46 → 36 | 70 → 58 | 0 |
| Pattern 4 | 26 → 19 | 55 → 40 | 80 → 62 | 0 |
| Pattern 5 | 27 → 22 | 56 → 43 | 80 → 65 | 0 |
| Pattern 6 | 34 → 32 | 56 → 49 | 81 → 73 | 0 |
| Pattern 7 | 30 → 23 | 55 → 38 | 79 → 62 | 0 |
| Pattern 8 | 28 → 20 | 60 → 48 | 84 → 72 | 0 |
| Pattern 4, LFO | 28 → 20 | 65 → 42 | 89 → 65 | 0 |
| Pattern 2, 12 pads | 36 → 28 | 56 → 42 | 92 → 77 | 2 → 0 |
| Pattern 6, 12 pads | 38 → 32 | 53 → 49 | 87 → 82 | 0 |
| Pattern 4, LFO, 12 pads | 31 → 20 | 69 → 48 | 103 → 80 | 24 → 0 |
| Pattern 2, 12 pads stopping at once, three times | 27 → 20 | 48 → 42 | 133 → 148 | 3, 24, 24 → 24, 24, 24 |
| Heaviest (classic sounds) | 49 → 47 | 57 → 50 | 82 → 74 | 0 |
| Heaviest, LFO | 61 → 54 | 105 → 79 | 129 → 102 | 1,507 → 80 |

- **The limit is the same**: clean at 92 %, a block lost at 93.
- **The on-chip RAM is ours**: 0 words changed by the end. USB was not tried.
- With 12 pads and patterns 2 and 6 the page no longer falls behind: the guard didn't stop the drums.
- **Pads stopping are not helped**: that is 1.07's own fade. With the drums the worst block was even longer than before (148 %),
  and as many were lost.
- The timing of 1,024 reads gave 27 cycles a line of the SDRAM this time, 40 the first, with the same settings. We don't know why. 1.07's
  mixer, silent and with 12 pads, cost the same in both runs, so the comparison holds.

## Results of the model

Before the move to on-chip RAM (below), as were the measurements above.

Percent of a block, estimated, SDRAM at 36 cycles. "Interrupt" is the mixer with the drums: it is what must be on time.

| | Drums, mean | Drums, longest | Interrupt, mean | Interrupt, longest | All work |
|---|---|---|---|---|---|
| 1.07, silent | – | – | 23 | 26 | 28 |
| 1.07, 12 pads | – | – | 32 | 42 | 51 |
| 1.07, 12 pads stopping at once | – | – | – | 96 | – |
| Patterns 1–8 | 18–30 | 35–53 | 43–55 | 59–79 | 50–63 |
| Pattern 4, LFO | 22 | 45 | 47 | 70 | 56 |
| Patterns 1–8, 12 pads | 24–37 | 44–61 | 59–73 | 82–96 | 86–100 |
| Pattern 2, 12 pads stopping at once | 33 | 38 | – | 130 | – |
| Pattern 4, LFO, 12 pads | 29 | 59 | 65 | 96 | 93 |
| Pattern 2, resampled with 11 pads | 28 | 46 | 63 | 83 | 86 |
| Heaviest, no effect | 49 | 56 | 74 | 82 | 82 |
| Heaviest, each of the 16 effects | 49–64 | 76–101 | 74–90 | 101–127 | 82–98 |
| Heaviest, 12 pads, no effect | 52 | 62 | 88 | 102 | 115 |
| Heaviest, 12 pads, each effect | 52–68 | 80–105 | 88–104 | 119–145 | 115–132 |
| Transfer out | 2 | 4 | 26 | 30 | 31 |
| Transfer in | 6 | 8 | 30 | 34 | 36 |

- **The SDRAM's time moves the longest blocks most.** Pattern 2 with 12 pads: 85 % at 27 cycles, 93 at 36, 105 at 48.
- **The heaviest sound** is a saw with fast pitch modulation, noise, distortion and EQ, eight hits a step at 240 BPM. It
  is ours, made to be bad; a sound received from a PO-32 may come near it.
- **SP-404 effects** (FX 1–5, MFX) run on the WSP and cost the processor nothing for each sample.

**Where the drums' time goes** (pattern 2, 30 %):

- `dv_render`, the voices: 26 %. About 6 to 7 % for each voice sounding, and 11 to 12 % for a heaviest one.
- `de_render`, `dr_mix` and the rest: about 4 %, whatever plays.
- `de_prepare`, working out a sound at each hit: nothing on average, but **about 5 % for each lane in the block of a
  hit**. Four hits together make the longest blocks. The LFO, EQ, phrase and up effects do it for all lanes every fourth
  block.
- Saving the FPU's registers: 0.2 %.

**The cache.** `dv_render` is 5.3 KB and `de_prepare` 7.3 KB, for 8 KB of cache: they push each other and the mixer
out. The drums miss about 220 lines a block, some 8,000 cycles or 5 % of the block, and 340 with 12 pads.

**The bounce** renders 32 frames at a time with interrupts masked, so it can hold back 1.07's audio interrupt by as much as
the drums take in a block (18 to 50 %, more on a hit). With pads playing this could click. From the shares above it
should run at two to four times real time. Estimated by reasoning, not run through the model.

## Done: the interrupt's code and data in on-chip RAM

The SH7263 has 64 KB of RAM of its own, which takes one cycle where a line of the SDRAM takes 40. Since 2026-12-22
the drums' code for the interrupt (20 KB) and what it changes (5 KB: the engine, the buffer, the stack) are there, at
0xFFF88000 (`drums.ld`, `fast_load`). [Live metal and partials](drums-live-metal-partials.md) take a page more, from 0xFFF84000. The sound is the same to the last bit, and so is the number of instructions.

Percent of a block, estimated, SDRAM at 36 cycles, before → after:

| | Drums, mean | Drums, longest | Interrupt, longest | All work |
|---|---|---|---|---|
| Pattern 2 | 30 → 24 | 53 → 31 | 79 → 54 | 63 → 52 |
| Pattern 6 | 28 → 22 | 48 → 26 | 73 → 51 | 61 → 50 |
| Pattern 2, 12 pads | 36 → 27 | 59 → 34 | 93 → 74 | 99 → 85 |
| Pattern 6, 12 pads | 37 → 28 | 61 → 35 | 96 → 77 | 101 → 86 |
| Pattern 4, LFO, 12 pads | 29 → 19 | 59 → 33 | 96 → 71 | 93 → 76 |
| Pattern 2, 12 pads stopping at once | 33 → 26 | 38 → 27 | 130 → 118 | – |
| Heaviest | 49 → 42 | 56 → 45 | 82 → 69 | 82 → 70 |
| Heaviest, LFO | 61 → 51 | 101 → 76 | 127 → 99 | 95 → 78 |

More than the simulation had said, because all the interrupt's code went there, `de_prepare` too: a hit no longer empties
the cache. The mixer gains some 2 points as well, as the drums no longer push it out. **Measured since** with the new sounds, in
[the second run](#the-second-run-on-chip-ram-and-live-metal-and-partials). 12
pads stopping at once stays over the limit: that is 1.07's own work.

**Is that RAM free?** 1.07's highest address there is a buffer of 2,048 bytes at 0xFFF8213C, so it ends at 0xFFF8293B. No
literal points higher (the few words that look like it are data), and a copy of the emulator that logs every access saw
none, by the processor or the DMA, in all 47 sessions, before the move and after it. The emulator can't run USB. So the machine's test fills
what is left of the RAM, and says at its end how many words changed.

## Ways to make it cheaper

None of these is done. The first two were tried on a copy outside the repository, before the move to on-chip RAM; figures
are the drums' share of a block, before → after.

| Change | Pattern 4, LFO, 12 pads: mean, longest | Heaviest, LFO: mean, longest | Notes |
|---|---|---|---|
| `dm_exp2` once instead of copied everywhere | 29 → 29, 59 → 57 | 61 → 60, 101 → 98 | 2 KB less code; trivial |
| Lanes worked out in different blocks | 29 → 32, 59 → 60 | 61 → 67, 101 → 95 | **Not worth it**: the cache is emptied four times |
| A few blocks made ahead, in a ring | unknown | unknown | Would bring the longest towards the mean, for 1 to 3 ms of delay |
| A guard: with the clock above, simpler sound when a block is running late | unknown | unknown | Protects 1.07's audio whatever plays |
| `dv_render` in assembly | unknown | unknown | GCC schedules it for an SH-4, not for this SH-2A. Harder to maintain, and no longer the C the tests on a computer run: after the others |
| The bounce in chunks of 4 or 8 frames | – | – | Shorter masking, slightly slower bounce |

**What next:** nothing is needed for the first bank. For heavier sounds: a few blocks made ahead, which takes the hits out of
the longest block. The bounce in smaller chunks whatever else is done. None of it helps 1.07's own fades.

## Running the estimate again

```sh
cargo test --release -p four0four-next-machine --test drums_cycles -- --ignored --nocapture
```

It takes about a minute, and needs `DRUMS_NM`, a file holding `nm`'s output for the build's `drums.elf`; the test's
header has the details. `CYCLES=effect` runs every effect (four minutes); `ON_CHIP` simulates moving things to on-chip RAM.

## Sources

- Renesas, *SH-2A, SH2A-FPU Software Manual*, REJ09B0051 Rev. 3.00: section 8 and table 8.1.
- Renesas, *SH7263 Group Hardware Manual*, R01UH0459EJ0400 Rev. 4.00: sections 4 (clocks), 8 (caches), 9 (SDRAM), 10
  (DMA), 31 (on-chip RAM).
- [wsp.md](../hardware/wsp.md), probe sessions 2 and 3. It says 19 ns a loop; 1.17 samples per 1,000 loops is 26.6 ns.
