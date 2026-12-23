# Live metal and partials for the drums

An investigation, 2026-12-22, on the branch `claude/drums-live-metal-partials`. pythonic's voice has two sections that the
PO-32's 21 numbers can't hold, and that [the drums](drums-milestone.md) left out: **metal** (six square oscillators) and
**partials** (up to 96 decaying sines over 32 bands of noise). Can the SP-404 play them live?

## Verdict

**Yes, both.** The prototype plays five of the first bank's sounds that way. The sound is checked against pythonic, and the
owner's SP-404A ran [the test](hardware-test-drums.md) on 2026-12-23: **no pattern lost a block**, with 12 pads ringing
either. The limit is about 92 % of a block. The costs of a single voice below are still estimates.

- **Metal** is pythonic's own sum, sample for sample. It costs about 6 % of the processor for each voice, on top of the
  classic voice it adds to.
- **Partials** are also pythonic's own, all of them. A cymbal of 96 costs about 9 %.
- **The noise under the partials can't be played as pythonic does it:** 256 filters a sample would take about 40 % of the
  processor for one voice. Instead, the 32 bands are mixed beforehand into four loops, and only the loops' levels move while they play.
  That costs about 4 %, and stays within half a dB of pythonic's for half of its sounds.
- **The first bank's patterns fit,** with twelve pads ringing too: 82 % of a block at most, measured.
- **Four of the largest cymbals at once don't fit**, hit eight times a step. The bank can't do that: its sounds with partials
  share two lanes.

## Which sounds

| Sound | Side A | Side B |
|---|---|---|
| 3 shaker | 808 Shaker 02: noise | 808 Shaker 05: noise |
| 7 hats | 606 Closed Hat 01: metal | 606 Open Hat 01: metal |
| 8 clave, cowbell | 808 Clave 01: 4 partials, noise | 808 Cowbell 01: metal |
| 11 tambourine, crash | 707 Tambourine 01: 31 partials, noise | 707 Crash 01: 96 partials, noise |
| 15 ride, cymbal | 808 Ride 03: 96 partials, noise | 808 Cymbal 02: 96 partials, noise |

They are drums of pythonic's factory kits, by those names. The bank's own 21 numbers are untouched: they are what a
transfer to a PO-32 sends, and what plays when the bit in the bank (`extra`) is off. A bank saved before has them all off
and sounds as it did: **to hear the new sounds, `/404NEXT/DRUMS.BIN` must not be on the card.** A sound received by
transfer turns its bit off, unless it is the same sound.

What the knobs and effects do to them, for now:

- Pitch, level, hits and repeats work as for the other sounds. A big cymbal takes 3 ms to reach a new pitch.
- **Morph** picks the nearer side instead of blending the two.
- **The effects on the envelope, the filter and the shaper** act on the classic voice under the metal, not on the metal. A
  sound with partials ignores them.

## How close to pythonic

`src/tests/test_drums_extra.py`, over all 196 of pythonic's factory drums that use these sections (110 have partials,
128 noise bands, 68 metal):

| | Median | Worst |
|---|---|---|
| Metal: the error against the sound | −67 dB | −36 dB |
| Partials: the same | −50 dB | −38 dB |
| Noise: rms difference of its power, by band and stretch of time | 0.5 dB | 10.9 dB |

The partials' figure leaves out the rounding of the tables (a tenth of a cent): given pythonic's exact numbers, phases drift
apart over a second. The worst noise is a conga's (808 Low Conga 02). None of the ten sounds chosen is like that: through the whole engine they
are all within 0.2 dB of pythonic's in all, 0.5 dB rms by band and time.

**What differs in kind:** a loop of noise lasts 46 to 186 ms, then comes round again. The four have the same length, but each hit starts each of them
at another place. On a long cymbal the repeat might be heard as a faint pulse. **Listen for it**; longer loops only cost
memory.

## What it costs

As a share of a block. "In all" counts 1.07's mixer; the longest block is what matters.

| Scenario | Drums, average | Drums, longest | In all, longest | Measured: in all, longest |
|---|---|---|---|---|
| Pattern 2 (metal hats) | 23 % | 38 % | 61 % | 65 % |
| Pattern 6 (ride) | 25 % | 38 % | 61 % | 73 % |
| Pattern 2, 12 pads ringing | 27 % | 42 % | 82 % | 77 % |
| Pattern 6, 12 pads ringing | 32 % | 51 % | **83 %** | **82 %** |
| Heaviest classic sounds | 46 % | 49 % | 73 % | 74 % |
| The same with metal on all four lanes | 70 % | 75 % | 98 % | – |
| The largest cymbal on all four lanes, 8 hits a step | 52 % | 79 % | 102 % | – |
| The same two with the LFO effect | 77–79 % | 109–111 % | 135 % | – |

The first three columns are estimates; [all that was measured](drums-performance.md#the-second-run-on-chip-ram-and-live-metal-and-partials)
is with the rest. The crash and the cymbal are in no pattern, so the machine's test played only the ride of the big ones.

Twelve pads stopping at the same moment still go past a block (148 % with pattern 2, 24 blocks lost), as they did before: that
is 1.07's own fade.

**What made it fit:**

- **One loop in assembly.** The compiler wrote ten instructions for each partial and sample; by hand it is about four cycles
  (`ps_eight`). Each partial runs as two independent halves, its even and its odd samples, so that no sum waits for the
  one before. Partials went from about 25 % of a block to 9 %. It is the only place where assembly was worth it.
- **Passes over 32 samples** for the metal and the noise, and a table for the metal's drive: 10 % to 6 %, and 6 % to 4 %.
- **Pitch changes spread** over 128 samples, a quarter of the partials a block.

## Memory

| Where | Now | Room |
|---|---|---|
| The plugin, in the extension's memory | 88 KB | 94 KB |
| On-chip RAM: code | 26 KB | 32 KB |
| On-chip RAM: data | 16 KB | 16 KB |
| The interrupt's stack, at the worst seen | 1.1 KB | 3 KB |
| 1.07's heap: loops and partials of seven sounds | 288 KB | about 1.3 MB free |

- **The on-chip part is one page larger** than on the branch before (`drums.ld`: from 0xFFF84000, 48 KB). 1.07 never touched
  it in the 47 sessions replayed, nor on the SP-404A during the test. USB has not been checked.
- The loops are made in the background after the page first opens, in about 2 s. Until then, or if the heap is full, a
  sound plays its classic version.

## Where it is

| What | File |
|---|---|
| Metal, partials, loops | `firmware/src/firmware/drums/extra.h` |
| Their place in the sequencer | `seq.h` (`de_extra`, `de_prepare`, `de_hit`) |
| Making the loops | `drums.c` (`make_loops`) |
| The bank's tables, and the tool that fits them | `extra_kit.h`, `firmware/src/tools/make_extra.py` |
| Against pythonic | `firmware/src/tests/test_drums_extra.py` |

`build.py` changed in two lines: its check of the instructions took a `;` inside a table for a separator.

## Before this could be merged

1. **Listen**, on the SP-404 or in the WAV files: is it worth it, are the loops heard?
2. ~~Run the machine's test~~: done, 2026-12-23. No pattern lost a block.
3. Decide what morph and the effects should do to these sounds.
4. Decide how an existing bank gets them.
