# The bass

A bass synthesizer in the drums plugin: a line of 16 steps for each of the drums' 16 patterns. What it does for the player is in
[the manual](../manual/15-bass.md). This is how it is built, what was checked, and what was not.

**State, 2026-12-29:** built, tested on the computer and in the emulator. **Not heard on a sampler, and not judged by ear yet.** The
[test on the machine](hardware-test-bass.md), with a robot, is ready.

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
their render. The drums' place in memory grew by 12 KB for it ([ADR 0009](../adr/0009-plugins-on-the-card.md)). About 740 bytes of it are left.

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

From the emulator's model of the processor, not from a sampler. A block is lost above about 92 % (measured for
[the drums](drums-performance.md)). The longest output interrupt:

| Drums' pattern | Bass | No pad | 12 pads ringing |
|---|---|---|---|
| 4 | Two waves | 72 % | 82 % |
| 6, the heaviest | Two waves | 87 % | **94 %** |
| 6 | Acid | 85 % | 91 % |
| 6 | Supersaw | 88 % | **96 %** |

So the heaviest drum pattern with 12 pads ringing is expected to lose a block now and then while it plays live. A dry render is not
concerned: it takes the time it needs. A render through an effect has the bass and drums alone, at up to 88 %, and about 2 % more, estimated, for
the recording.

## Checked

- **On the computer** (`firmware/src/tests/test_bass.c`): the tuning of every note, chance, lengths, swing, slides across bars, that a render's last
  round is the one played before its first, that no mix of settings runs away, and that what is not a harmonic stays 45 dB down at the
  highest note.
- **In the emulator** (`crates/four0four-next-machine/tests/bass.rs`): the page, the file, the renders, the effect. The sampler's code makes the same sound as the
  computer's, 70 dB down or better.
- **The drums without a bass line** give the same bytes as before.

- **By the test robot, in the emulator:** the whole hardware test. It found that a pad that plays could have a hole of up to a block as a render
  ended, with the drums alone too, but more often with a bass. Corrected in the host's import (`firmware/docs/DEV_NOTES.md`, "The generator's
  test, and what it found").

## Not checked

- Anything on a sampler: the time, the effect's delay, the card's speed during a render.
- The sounds, by a musician's ear.

## Left for later

A cutoff for each step, a pitch for each step of the sampler's own patterns, chance on drum steps.
