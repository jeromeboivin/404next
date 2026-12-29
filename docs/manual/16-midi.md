# 16. Drums and bass by MIDI

[Contents](README.md)

> **Not in a release yet.** It works in the emulator. It has not been tried on a real unit or with a real keyboard.

Play the [drums](11-drums.md) and the [bass](15-bass.md) from a keyboard or a sequencer connected to MIDI IN: notes, knobs,
patterns, start, stop and tempo.

**NOTE:** This works while the drums' screen or the bass's is open. On the sampler's other screens, MIDI IN plays the pads, as
Roland's manual says. Drums that already play stay in time with the MIDI clock there, and stop with it.

## Channels

| | Channel at first |
|---|---|
| Drums | 10 |
| Bass | 11 |

To change one, open its side of the screen, hold **[QTZ]** and turn **[CTRL 3]**. The display shows the channel, `C10`. It is saved
with your sounds. If both have the same channel, the side that is open plays.

While this screen is open, notes on these two channels no longer reach the pads. The other channels still do.

## Notes

| | Notes | |
|---|---|---|
| Drums | 36 to 51 (C2 to D#3) | The 16 keys, in order |
| Bass | 12 to 63 (C0 to D#4) | Others are moved by octaves until they fit |

- **How hard you play** sets the level of a drum sound. From velocity 100, the note is accented, for the bass too.
- **Slides:** hold a bass note and play the next one. Let the second go and the bass slides back to the first.
- Note names are those of a keyboard whose middle C is C4. Some instruments call the same key C3.

## Tempo, start and stop

The sampler's own **MIDI SYNC** setting ([SHIFT] + pad 10) decides:

| MIDI SYNC | Drums and bass |
|---|---|
| `AUt` | Follow the MIDI clock, and start, stop and continue with the sender |
| `tMP` | Follow the clock. Start and stop with [SUB PAD] |
| `oFF` | Keep their own tempo |

- [TIME/BPM] blinks while the MIDI clock leads. The tempo you had becomes the clock's.
- With a clock running, [SUB PAD] starts on its next tick.
- If the clock goes away, the pattern plays on at the same tempo.
- Start plays the drums **and** the pattern's bass line. To play the bass yourself over the drums, mute the line: hold [LO-FI] and
  press [SUB PAD].
- With `SYN` on ([Playing with the sampler's patterns](11-drums.md#playing-with-the-samplers-patterns)), the sampler's patterns lead,
  not MIDI.

## Patterns

A **Program Change** from 1 to 16, on either channel, chooses the pattern. While playing, it changes at the next bar. It replaces the
chain. Some instruments count programs from 0: their 0 is pattern 1.

## Recording

1. Press **[REC]** on the drums' side or the bass's.
2. Press [SUB PAD], or start the sender.
3. Play. Each note goes on the nearest step, with its accent. Bass notes keep their length and their slides.

## Knobs

On the drums' channel:

| Control Change | Sets |
|---|---|
| 7 | Level of the drums |
| 16 to 31 | Pitch of sounds 1 to 16 |
| 102 to 117 | Morph of sounds 1 to 16 |

On the bass's channel:

| Control Change | Sets |
|---|---|
| Pitch bend | Pitch, 2 semitones each way |
| 1 (modulation) | Opens the filter, up to 4 octaves. Not saved |
| 5 | Glide |
| 7 | Level of the bass |
| 71 | Resonance |
| 74 | Filter cutoff |
| 75 | Decay |
| 76 | How far each note opens the filter |
| 77 | Drive |
| 78 | How strong accents are |
| 79 | Sub |

These change the same settings as the panel's knobs, and are saved like them, except pitch bend and modulation.

## With an Arturia KeyStep mk2

1. Connect the KeyStep's MIDI OUT to the sampler's MIDI IN.
2. On the KeyStep, set the output channel to **11** for the bass, or 10 for the drums.
3. To start and stop the drums from it, let it send its clock and its transport.
4. For patterns, let it send Program Change.

| Touch strip | On the bass |
|---|---|
| Bend | Bends the pitch |
| Mod | Opens the filter, if the strip sends Control Change 1. It can send another one: see the table above |
| [Shift] + Gate | Shorter or longer notes |
| [Shift] + Spice | Varies the notes |

**NOTE:** Gate and Spice change the notes that the KeyStep's own sequencer and arpeggiator send. The bass hears the result. They do
nothing to notes you play by hand, or to the bass's own line.

**NOTE:** If the KeyStep is set to a fixed velocity of 100, every note is accented. Choose a lower one, or let the keys decide.
