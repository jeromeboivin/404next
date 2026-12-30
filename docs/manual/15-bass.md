# 15. Bass

[Contents](README.md)

> **New in 3.21.** A test by robot on an SP-404A was good, on an earlier build. Nobody has judged it by ear on the machine yet.

A bass synthesizer inside the [drums](11-drums.md). Each of the 16 drum patterns gets a bass line of 16 steps, and the two
play together. There are 16 sounds: hip-hop, house, techno, electro and acid.

It is the other side of the drums' screen: the same buttons do the same things, for the bass. The card needs what the
drums need: `BROWSER.BIN` and `DRUMS.PLG` in `/404NEXT`.

## The two sides

1. Open the [drums](11-drums.md#opening-it).
2. Press **[LO-FI]**. It lights, and the display shows the pattern with a `b`: `b 1`.

   ![The bass side](images/bass-page.png)

Press [LO-FI] again, or [CANCEL], to go back to the drums. The bass keeps playing with the pattern.

## Playing

The 16 keys are a keyboard, one semitone each. Pad 1 is a C at first. One note sounds at a time: the last key wins.

| Do this | To |
|---|---|
| Press a key | Play a note |
| Hold BANK [E/J] + a key | Play it accented |
| Hold [LO-FI] + keys | Play the bass from the drums' side, or while writing |
| Hold [LO-FI] + [CTRL 1] | Move the keyboard by octaves: pad 1 is `C-0`, `C-1`, `C-2` or `C-3` |
| [SUB PAD] | Play and stop, drums and bass together |
| Hold [LO-FI] + [SUB PAD] | Mute the bass (`oFF`), or bring it back (`on`) |

## Writing a line

1. On the bass side, press **[REC]**. The 16 keys are now the 16 steps. The display shows the note the next step gets.
2. Press keys to put or remove notes.

   ![A line](images/bass-write.png)

| Do this | To |
|---|---|
| Hold a step + [CTRL 1] | Set its note, by semitones |
| Hold a step + [CTRL 3] | Set its chance: how often it plays, `P 0` never to `100` always |
| Hold a step + a later step | Make the note last until there |
| Hold [LENGTH] + a step | Slide from this note into the next one |
| Hold BANK [E/J] + a step | Accent |
| Hold [LO-FI] + a key | Choose the note the next steps get |
| [DEL] + a step | Remove its note |
| Hold [SHIFT] + a key, while playing | Record a note as you play it |
| Hold [REC] + [SELECT] + a key | Copy the pattern, its bass line too |
| [DEL] + [SELECT] | Clear the bass line. The drums stay |

![A step's note](images/bass-step-note.png)

- Hold [LENGTH] or BANK [E/J] to see which steps slide or are accented.
- While stopped, steps with a chance under 100 blink.
- A step that is left out by chance is silent, and also ends the note before it.
- Notes go from C0 to D#4. `C.-2` is C#2.

## The sound

Hold **[EXT SOURCE]** and press a key to choose the sound of this pattern's line.

![Choosing a sound](images/bass-sound.png)

| Keys | Style | Sounds |
|---|---|---|
| 1 to 4 | Hip-hop | `SUb` clean sub, `808` long, `FAt` two saws, `boo` short |
| 5 to 8 | House | `PLC` pluck, `orG` organ, `rUb` rubber, `dEP` deep |
| 9 to 12 | Techno | `tEC` driven, `rbL` rumble, `dro` drone, `HrD` hard |
| 13 to 16 | Electro and acid | `Sqr` square, `ELC` saw, `ACd` acid, `2AP` zap |

| Do this | To set |
|---|---|
| [CTRL 1], [CTRL 2], [CTRL 3] | Filter cutoff, resonance, level of the bass |
| Hold [SHIFT] + [CTRL 1], [CTRL 2], [CTRL 3] | Decay, how far each note opens the filter, drive |
| Hold [EXT SOURCE] + [CTRL 1] | First wave: `SA1` saw, `Sq1` square, `tr1` triangle, `SI1` sine, `SU1` supersaw |
| Hold [EXT SOURCE] + [CTRL 2] | Second wave, or `oF2` for none. With a supersaw: how wide it is |
| Hold [EXT SOURCE] + [CTRL 3] | Sub, a sine one octave below |
| Hold [LENGTH] + [CTRL 1] | Glide: how long a slide takes |
| Hold BANK [E/J] + [CTRL 1] | How strong accents are |
| [DEL] + [EXT SOURCE] + a key | The original sound of that key |

The settings belong to the sound: every pattern that uses it changes with it.

**For an acid line,** choose `ACd`, write mostly short notes, slide a few, accent a few, and turn [CTRL 1] and [CTRL 2]
while it plays.

## Putting it on a pad

[RESAMPLE], a pad and [REC] work [as for the drums](11-drums.md#putting-it-on-a-pad), with the bass in what you get. The
pad is cut to its bars and loops.

- On the bass side, hold **[EXT SOURCE]** and press **[RESAMPLE]** for the bass line alone.
- **With one of the sampler's effects on, it goes through the effect.** Then it plays as it records, a few seconds before the start included,
  and the pad is in stereo. [CANCEL] stops it. Turn EXT SOURCE off first, or the input is recorded too.
- Steps with a chance are drawn again for each round: choose 2, 4 or 8 rounds with [CTRL 1] to get variations.
- A muted bass is left out.

**NOTE:** If pressing the effect's button again does not turn it off, play a pad that has a sample on the sampler's own
screen, then press the button until it goes off.

## Playing by MIDI

A keyboard plays the bass on MIDI channel 11, with its pitch bend and its modulation: see
[Drums and bass by MIDI](16-midi.md).

## With the rest

- The drums' effects ([HOLD] + a key) do not change the bass.
- [Turning the drums into samples and a pattern](11-drums.md#turning-it-into-samples-and-a-pattern) leaves the bass out.
- The [generator](14-generator.md) never changes the bass, which is silent on its screen.
- The PO-32 gets the drums only.
- **`CPU`:** with many pads playing beside busy drums, the processor may not follow. The bass goes silent, and if that is not enough the
  drums stop, so that the buttons go on answering. Stop some pads and start the drums again.

## Saving

Everything is saved by itself in `/404NEXT/BASS.BIN`. Delete that file to get the first sounds and empty lines back.
[Backup Save](13-other-changes.md#backups) includes it.
