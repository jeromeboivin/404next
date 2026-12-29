# The bass

A bass synthesizer in the drums plugin: a line of 16 steps for each of the drums' 16 patterns. What it does for the player is in
[the manual](../manual/15-bass.md). This is how it is built, what was checked, and what was not.

**State, 2026-12-29:** built, and run three times on an SP-404A by [a test robot](hardware-test-bass.md): what the first two runs found is
corrected, and all 30 checks are good in the third. **Not judged by ear yet.**

## Where it is

| File in `firmware/src/firmware/drums/` | What |
|---|---|
| `bass.h` | The voice: oscillators, sub, drive, filter, envelopes, glide |
| `bass_kit.h` | The 16 sounds |
| `bline.h` | The line: steps, chance, lengths, slides, accents, the keys |
| `bpage.h` | The bass side of the page: keys, knobs, lights, display |
| `capture.h` | A render through the sampler's effect |

`bass.h` and `bline.h` know nothing of the sampler: the same code runs in the tests on the computer.

The bass is not a plugin of its own. It runs on the drums' sequencer, in their share of the audio interrupt, and uses their page and
their render. The drums' place in memory grew by 12 KB for it ([ADR 0009](../adr/0009-plugins-on-the-card.md)). About 230 bytes of it are left.

## The voice

- Two oscillators (saw, square, triangle, sine), or a supersaw of seven saws in their place, and a sine an octave below. The edges are
  rounded so that high notes don't whistle.
- All of it runs at twice the sampling rate, through the drive and a low-pass filter of four poles, then back down.
- Two kinds of filter: a transistor ladder, and a diode ladder for the acid sounds.
- A note starts the oscillators from the same point each time, so every hit is alike. A note slid into starts nothing again: only the
  pitch moves.
- Accents: louder, a shorter filter envelope, a push on the filter that grows with the resonance and adds up when accents follow each
  other. After Robin Whittle's notes on the [slide](http://www.firstpr.com.au/rwi/dfish/303-slide.html) and the
  [accent](http://www.firstpr.com.au/rwi/dfish/303-unique.html). The acid sound was set beside
  [Open303](https://sourceforge.net/projects/open303/), of which no code is used.

## The line

- **Chance** is drawn from the step's place and the round's number, not one after the other. So a render knows from the start what its last
  round draws, and plays that round once, unheard, before the first: the loop's end meets its beginning.
- A note ends at the next step that has one, even when chance leaves that one out.
- `/404NEXT/BASS.BIN` is 1,288 bytes: 16 lines of 68 bytes, and the settings of the 16 sounds. A backup holds it.

## Through an effect

The sampler's effects are its second processor's, and only exist while something plays. So a render through one plays the pattern to the
effect, and records what comes back, as 1.07's own resampling does.

- It starts at least 4 seconds early, by whole bars of the pattern's end, so that a delay or a reverb is already full at the first frame.
- What comes back is late. How late is measured each time, by a very quiet click sent around the effect, so no number from the emulator is
  relied on. The sample is cut to the frame.
- If one block is lost, or the click is not found, it stops with `Err` and leaves no sample, rather than one that clicks.
- One sound alone, from the drums' side, stays dry.

Known limits:

- With EXT SOURCE on, the input is recorded too.
- A pattern of the sampler's own that plays at that time is recorded too. Pads are stopped before it starts.
- 1.07 doesn't turn an effect off while the current pad is empty. That is its own behaviour, on its own page as well.

## The processor's time

A block is lost above about 92 % (measured for [the drums](drums-performance.md)). The longest block, and the mean, over four seconds on the
SP-404A (2026-12-29), 1.07's mixer included, beside what the model gave for the longest:

| Drums' pattern 6, the heaviest, and | No pad | Estimated | 12 pads read from the card | Estimated |
|---|---|---|---|---|
| no bass | 70 %, 52 | | 84 %, 62 | |
| two waves | 87 %, 66 | 87 % | **106 %**, 76 | 94 % |
| acid | 84 %, 64 | 85 % | **107 %**, 74 | 91 % |
| a supersaw | 89 %, 68 | 88 % | **108 %**, 78 | 96 % |

- **Without pads the model holds**, and nothing is lost.
- **With 12 pads the buttons died.** No sound was lost, but 1.07's sample task, which reads the pads from the card, took nearly all the time that
  was left: four seconds of the panel's took three to eight minutes. The drums now watch whether the panel's task gets its turn (`dr_guard`,
  `drums.c`): after a second and more with hardly any, the bass goes silent until the next start. If that isn't enough, the drums stop. The
  display says `CPU`. **The first guard didn't act on the SP-404A**: the panel was still scanned about once a second, and the guard took the
  timer's task for a sign of life too. The second one looks at the panel's own flag, and
  acts there: four seconds take 4.5 to 4.7. **So with 12 pads and the heaviest drums there is no bass.** How many pads leave room for one
  isn't known.
- **A dry render** takes the time it needs, but held the audio interrupt off for 32 frames at a time: 119 blocks lost, and holes in a pad that
  played. It now does 4 at a time: 0.79 ms at most from one block to the next in the emulator, 1.08 before.
- **A render through an effect** played the bass and drums as they were made, and failed (`Err`) with the heaviest: one lost block ends it. They
  are now made half a second ahead, outside the interrupt. The longest block goes from 82 % to 21 % in the emulator. It takes 192 KB of
  1.07's heap while it lasts, 128 before.

## Checked

- **On the computer** (`firmware/src/tests/test_bass.c`): the tuning of every note, chance, lengths, swing, slides across bars, that a render's last
  round is the one played before its first, that no mix of settings runs away, and that what is not a harmonic stays 45 dB down at the
  highest note.
- **In the emulator** (`crates/four0four-next-machine/tests/bass.rs`): the page, the file, the renders, the effect. The sampler's code makes the same sound as the
  computer's, 70 dB down or better.
- **The drums without a bass line** give the same bytes as before.

- **By the test robot, in the emulator:** the whole hardware test. It found that a pad that plays could have a hole of up to a block as a render
  ended (`firmware/docs/DEV_NOTES.md`, "The generator's test, and what it found").
- **On the SP-404A, first run:** the acid, two waves and supersaw on a pad are the emulator's to the bit, and what is heard live is the same.
  The chances, a line written on the page, the mute, the backup, and the renders through the delay and the filter are right.
- **With a slower processor in the emulator** (`Machine::slowness`), the machine's faults appear there too, and tests hold their corrections.

- **On the SP-404A, second run:** no block lost in any render, dry or through an effect, the latest 0.28 ms late; a pad that plays stays pure
  through a render; the heaviest pattern through the delay; an acid line live, the same as on the pad.
- **On the SP-404A, third run:** all 30 checks, the guard and the generator beside the bass among them.

## Not checked

- With how many pads the bass has to go silent: only none and 12 were tried.
- The sounds, by a musician's ear.

## Left for later

A cutoff for each step, a pitch for each step of the sampler's own patterns, chance on drum steps.
