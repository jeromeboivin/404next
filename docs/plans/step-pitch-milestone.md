# Step pitch

Each step of one of the sampler's own patterns at its own pitch, so that one sample on one pad plays a melody or a bass line.

**State, 2026-12-29:** stage 1 of 4, the sound, is built and tested on the computer and in the emulator. **Not tried on a sampler.** Nothing
on the panel sets a pitch yet: the tests' patterns are written by hand.

## Decided by the owner

| | |
|---|---|
| Gesture | A pitch view in step entry: TIME/BPM, then hold a step and turn CTRL 3 |
| Range | -24 to +24 semitones |
| A new step | In the pitch view, the last pitch; in the others, the pad's own |
| Release | Together with the bass |

## In the pattern

Byte 3 of the hit's record. Stock 1.07 ignores it: it plays the hit on time, at the pad's own pitch, and keeps the byte when the
pattern is recorded over.

| Byte 3 | Pitch |
|---|---|
| 104 to 128 | -12 to +12: the value less 116 |
| 230 to 241 | -24 to -13: the value less 254 |
| 242 to 253 | +13 to +24: the value less 229 |
| Anything else | The pad's own: 0 is a plain hit, the rest is step entry's probabilities |

A step at pitch 0 will be written as today, with 0. 116 will mark step entry's record of chances (stage 2).

**Byte 5 must stay under 128.** From 128 on the pattern's first tick, 1.07 stops playing, or strikes the pad over and over.

## Rules

- One pitch at a time on a pad: a hit cuts the pad's last one, as in 1.07.
- The pitch is a change of speed: higher is shorter. It multiplies with varispeed, up to just under 8 times.
- Time Modify stretches first, so a loop it keeps in time goes out of time on a pitched step.
- The source of a chromatic bank counts from its sample's own pitch, not from the bank's octave, as one voice.
- A pad played by hand, or by MIDI, is at its own pitch.

How it is built: [DEV_NOTES](../../firmware/docs/DEV_NOTES.md), "Step pitch".

## Checked

On the computer (`test_poly.c`, `test_chop.c`): all 256 values of the byte; a plain hit and a pad played by hand after a pitched one; a
start that is refused; loops; varispeed; chromatic sources in `MON` and `POL`, and a bank turned on or off while its pad sounds.

In the emulator (`crates/four0four-next-machine/tests/step_pitch.rs`), from the sound alone:

- WAV and AIFF, mono and stereo, forward and reverse, short and read from the card, at -24, -12, 0, +7 and +24, from the first tick on:
  within 3 cents, and no cycle of the tone shorter or longer than the others.
- With varispeed, fixed and `PTN`, Time Modify, pan and loops; on a slice; on a chromatic bank's source.
- With step entry loaded, recorded over by 1.07, and rendered.
- Patterns without pitches, and chromatic ones, are the same to the sample as on the build before (`a_pattern_without_pitches_plays_as_before`).

## The card's limit

Long samples are read from the card while they play, and faster the higher they are. How many long pads play together with each still
whole, in the emulator (`how_many_long_pads_play_high_at_once`), by how long the card takes to find each piece:

| | At once | 1.5 ms | 4 ms | 8 ms |
|---|---|---|---|---|
| Stereo, own pitch (of 6) | 6 | 6 | 6 | 6 |
| Stereo, +12 | 6 | 6 | 6 | 4 |
| Stereo, +24 | 6 | 6 | 4 | 2 |
| Mono, own pitch (of 12) | 12 | 12 | 12 | 12 |
| Mono, +12 | 12 | 12 | 8 | 6 |
| Mono, +24 | 12 | 12 | 8 | 4 |

Mono was measured by twos. Past the limit most of the pads break up, not only the last one. The emulator sends the data itself in no time, so a real card is
slower than its delay alone: only the SP-404A can say where it stands. Short samples, up to about 0.4 s stereo or 0.7 s mono, never need the card.

## Stages

1. **The sound.** Built. Left: the SP-404A.
2. **The pattern.** Step entry reads, keeps and writes pitches, next to probabilities and ratchets; tests on the computer.
3. **The page.** The pitch view. `STEPS.PLG` needs 4 KB more of the sampler's memory.
4. **The rest.** The manual, the change log, a render compared with what plays, backups, the robot's test, the release.

Until stage 2, saving a pitched pattern in step entry loses its pitches and keeps its hits.
