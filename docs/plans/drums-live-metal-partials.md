# Live metal and partials for the drums

An investigation, 2026-12-22. pythonic's voice has two sections that the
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

What the knobs and effects do to them (the owner's choice, 2026-12-23):

- Pitch, level, hits and repeats work as for the other sounds. A big cymbal takes 3 ms to reach a new pitch.
- **Morph is pythonic's.** Two metals blend, frequencies by their ratio and the rest in a straight line: the hats go from
  closed to open. Partials don't blend: the other four sounds are each side's up to the middle of the knob, and a note
  keeps its side until the next hit. Effect 7, which sweeps morph, changes side at half a bar.
- **Distortion (2) and the EQ's sweep (6)** act on all of them. Partials go through their lane's voice, its shaper and its
  EQ, while one of these is held; the shaper's and EQ's settings of the sound itself are left out, as they are in its partials.
- **The effects that change the decays** (3, 4 and 9) change the metal's, the partials' and the noise's too, by as much as
  a classic sound's: 5.6 times as long for effect 3. The noise's first milliseconds, while it rises, keep their own time.
- Not on partials: the slower attacks of 4, 13 and 15, the vibrato of 13, and 9's louder noise.
- **DEL + EXT SOURCE + a key** brings the bank's sound back with its metal or partials.

## How close to pythonic

`src/tests/test_drums_extra.py`, over all 196 of pythonic's factory drums that use these sections (110 have partials,
128 noise bands, 68 metal):

| | Median | Worst |
|---|---|---|
| Metal: the error against the sound | −67 dB | −36 dB |
| Partials: the same | −50 dB | −38 dB |
| Noise: rms difference of its power, by band and stretch of time | 0.5 dB | 10.9 dB |
| Metal, morphed part of the way to another drum's | −68 dB | −43 dB |
| Partials 5.6 times as long: their power against pythonic's | 0.0 dB | 0.5 dB |
| Noise 5.6 times as long: as the noise above | 1.6 dB | 15.5 dB |

The longer noise's worst are the shortest drums, rims of a few milliseconds, which come out too soft; none is in the bank.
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

**With an effect held**, estimated, in all, longest: the ride's pattern 6 takes 65 % with the distortion, 78 % with the longer decays,
66 % with the sweep; with 12 pads ringing 90, 93 and 95 %. That is **at the limit of 92 %**: a block may be lost there.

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
| The plugin, in the extension's memory | 92 KB (all but 148 bytes) | 92 KB |
| On-chip RAM: code | 30 KB | 32 KB |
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

## Two bugs found on the way

- **The ride, hit once and left alone, grew into a burst of noise** after 1.6 seconds: past the last of its levels the noise went on as
  over the last stretch, which rose. It is in the build measured on 2026-12-23, whose patterns hit the ride again in time.
  Now the noise goes on as over the last three stretches, and never up. `test_drums.c` lets every sound ring to its end.
- **Letting go of the distortion** made any sound ringing at the time jump, a kick by 20 times: its drive took some
  milliseconds to go, its shaper none. Classic sounds had it too, since the first version. The drive now goes at once.

## Decided, and left

1. The owner keeps the sounds (2026-12-23), with pythonic's morph and the effects above.
2. The machine's test ran before the morph and the effects were made. This version was then installed on the SP-404A and played
   by ear, without a list of what was tried; the processor time of the morph and the effects is not measured there.
3. A bank saved before keeps its sounds as they were. No release had the drums, so nothing converts it: DEL brings each sound back.
4. **The plugin's memory is full.** The next thing added needs room: the bounce's engine (12 KB) could come from 1.07's heap.
5. By ear: is the noise's loop heard on a long ride?
