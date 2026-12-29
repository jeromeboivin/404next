# Step pitch

Each step of one of the sampler's own patterns at its own pitch, so that one sample on one pad plays a melody or a bass line.

**State, 2026-12-29:** all is built, manual included, and tested on an SP-404A by [a robot](hardware-test-step-pitch.md): the pitches, the view and
the files are right. A long sample has two limits there: [how many play high at once](#the-cards-limit), and
[a late start two octaves up](#a-late-start). **Not judged by ear yet.**

## Decided by the owner

| | |
|---|---|
| Gesture | A pitch view in step entry: TIME/BPM, then hold a step and turn CTRL 3 |
| Range | -24 to +24 semitones |
| A new step | In the pitch view, the last pitch; in the others, the pad's own |
| Release | Together with the bass |

## The pitch view

1. In step entry, press **TIME/BPM**. It lights. The steps look and work as in the normal view.
2. Hold a step: the display shows its pitch, `  0`, `  7`, ` -5`, `-12`. An empty step gets a hit first.
3. Turn **CTRL 3**, -24 to +24. The middle of the knob is 0.
4. Press TIME/BPM again to go back. START/END/LEVEL goes to the volume view: the two are never on together.

- A new step has the pitch last set or looked at in this view since the pattern was opened. In the other views it has the pad's own.
- A step held for more than half a second stays when it is let go. A short press removes it, as in the normal view.
- While the pattern is stopped, each new pitch is heard until the step is let go. A pad with GATE off plays on to its end, and a loop stops.
- While it plays, the change is heard the next time round.
- CTRL 1, CTRL 2, a tie and DEL work as in the normal view.

## In the pattern

Byte 3 of the hit's record. Stock 1.07 ignores it: it plays the hit on time, at the pad's own pitch, and keeps the byte when the
pattern is recorded over.

| Byte 3 | Pitch |
|---|---|
| 104 to 128 | -12 to +12: the value less 116 |
| 230 to 241 | -24 to -13: the value less 254 |
| 242 to 253 | +13 to +24: the value less 229 |
| Anything else | The pad's own: 0 is a plain hit, the rest is step entry's probabilities |

A step at pitch 0 is written as before, to the byte. With a pitch, what step entry had in byte 3 goes to byte 5:

| Byte 5 of a pitched hit | Meaning |
|---|---|
| 0 to 100 | The step's first hit, and the probability that the step plays |
| 101 | A later hit of the same step |
| 103 | The plain hit of a ratchet that has a probability of its own. It comes first in the step, and the record of chances is next |

**The record of chances** is on the plain hit's pad and tick: byte 3 is 116, byte 4 is 1 + the step's probability, byte 5 the ratchet's. It never sounds.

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

On the computer (`test_steps.c`): each kind of ratchet with each kind of probability at eight pitches, written, read back and written again; the draws from the
list and from the file, hit for hit; the pitch kept by ratchet, volume, probability, swing, tie and a finer grid; a full list; damaged files.

In the emulator (`crates/four0four-next-machine/tests/step_pitch.rs`), from the sound alone:

- WAV and AIFF, mono and stereo, forward and reverse, short and read from the card, at -24, -12, 0, +7 and +24, from the first tick on:
  within 3 cents, and no cycle of the tone shorter or longer than the others.
- With varispeed, fixed and `PTN`, Time Modify, pan and loops; on a slice; on a chromatic bank's source.
- With step entry loaded, and recorded over by 1.07.
- Rendered: mono, stereo, reverse, with varispeed and pan, and a slice, the same to the bit as what plays.
- A Backup Save, a pitch changed, a Backup Load: the file is back to the byte, and its pitches play.
- A pitched ratchet with a probability, and a step that never plays: every hit before the features menu has opened, then as drawn, in pattern
  mode and in the editor, from the first tick on. Edited and saved, the other steps are the same to the byte. Recorded over, all is kept.
- The pitch view, by its buttons, knobs, lights and display, and the file it saves; every pitch reached by the knob; each new pitch heard while stopped,
  on a pad with GATE and on a loop without, and silence after.
- The same file on stock 1.07: on time, at the pad's own pitch. Recording over it there keeps the pitches and loses the ratchet's chances.
- Patterns without pitches, and chromatic ones, are the same to the sample as on the build before (`a_pattern_without_pitches_plays_as_before`).

## The card's limit

Long samples are read from the card while they play, and faster the higher they are. How many long pads play together with each still
whole, in the emulator (`how_many_long_pads_play_high_at_once`), by how long the card takes to find each piece:

| | At once | 1.5 ms | 4 ms | 8 ms | SP-404A, 16 GB card |
|---|---|---|---|---|---|
| Stereo, own pitch (of 6) | 6 | 6 | 6 | 6 | |
| Stereo, +12 | 6 | 6 | 6 | 4 | **4** |
| Stereo, +24 | 6 | 6 | 4 | 2 | **2** |
| Mono, own pitch (of 12) | 12 | 12 | 12 | 12 | |
| Mono, +12 | 12 | 12 | 8 | 6 | **4** |
| Mono, +24 | 12 | 12 | 8 | 4 | **4** |

Mono was measured by twos in the emulator. On the SP-404A (2026-12-29) by twos in stereo, 2, 4 and 6 pads, and by fours in mono, so 5 to 7 were not
tried; no block of sound was lost. Past the limit most of the pads break up, not only the last one. The emulator sends the data itself in no time, so a real card is
slower than its delay alone. Short samples, up to about 0.4 s stereo or 0.7 s mono, never need the card.

### A late start

A note's start makes its first four blocks before it sounds, and the higher it is, the more of the sample they take: for a long one that means
reading the card first. How late a note comes on the SP-404A, after its place in the pattern, for a sample of two seconds:

| | -24 | -12 | 0 | +7 | +12 | +24 |
|---|---|---|---|---|---|---|
| Mono | 0 ms | -2 | -5 | 0 | 0 | 9 |
| Stereo | -2 | -2 | -4 | 7 | 9 | **25** |

The first note is the reference. The emulator gives the same with a card that takes 4 ms for each piece (8 and 27 ms at +24), and 1 and 3 ms with one
that answers at once. A sample short enough never to need the card is on time at every pitch. It is what makes the chords of a
chromatic bank flam at octave +2 on long samples (DEV_NOTES, "Chromatic poly", B2). A chromatic `POL` key makes only two blocks before it sounds, and
the rest after: the same could be done here, and is not.

## Stages

1. **The sound.** Built, right on the SP-404A.
2. **The pattern.** Built. Step entry reads, keeps, plays and writes pitches, next to probabilities and ratchets.
3. **The page.** Built. The pitch view. `STEPS.PLG` has 4 KB more, from the sidechain's place: 1.07's heap is as it was.
4. **The rest.** Built: the manual, the change log, a render compared with what plays, backups, the robot's test, done on the
   SP-404A. Left: to listen, and the release, with the bass.

Step entry of 3.20 and before still loses the pitches of a pattern it saves, and keeps its hits.
