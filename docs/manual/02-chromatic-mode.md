# 2. Chromatic mode

[Contents](README.md)

Turn a whole bank into a keyboard for one sample. Pad 1 plays it at its own pitch, each next pad one semitone higher.
Higher notes are also shorter.

## Turning it on

1. Press the pad with the sample you want to play.
2. Press **[SHIFT] + [TIME/BPM]**. The [TIME/BPM] button blinks and the chromatic menu is open.

   ![The chromatic menu](images/chromatic-menu.png)

3. Set what you need with the knobs (see below).
4. Press **[TIME/BPM]** to close the menu.

Now the 12 pads of the bank play the sample. Empty pads play too.

![Playing a key: the display shows C.ON](images/chromatic-playing.png)

The display shows `C.ON` when you select a chromatic bank and after each key you play.

## The chromatic menu

| Knob | Display | Sets |
|---|---|---|
| [CTRL 1] | `C 1` to `C16` | The MIDI channel of this bank. Only free channels are shown. |
| [CTRL 2] | `OFF` / `MON` / `POL` | `OFF` (left third): the bank has normal pads again. `MON`: chromatic, one note at a time. `POL`: [chords](#playing-chords) (3.10). |
| [CTRL 3] | `o-2` to `o 2` | The octave of the pads, two down to two up |

![CTRL 1 chooses the MIDI channel](images/chromatic-channel.png)

![CTRL 2 turns chromatic mode on and off](images/chromatic-mono.png)

![CTRL 3 chooses the octave](images/chromatic-octave.png)

To change the settings later, press a pad of the bank and press [SHIFT] + [TIME/BPM]. The pad you pressed becomes the
sample the keyboard plays.

## Playing chords

> **New in 3.10.**

Turn [CTRL 2] to its right third: the display shows `POL`. The bank now plays chords, from the pads and over MIDI: up to 12
notes of a mono sample, 6 of a stereo one. Each note keeps its own velocity.

- **NOTE:** About a second after you choose `POL`, the samples on the bank's other 11 pads go silent, also in patterns.
  Their memory is used for the chords. They come back about a second after you choose `MON` or `OFF`.
- A bank cannot be `POL` and chopped at the same time.
- **NOTE:** With a slow SD card, very many fast notes two octaves up on a long stereo sample can be too much: the notes play on and
  no button answers. Turn the power off and on. Play fewer notes, or a lower octave.
- If one note keeps sounding and the buttons still answer, set [CTRL 2] to `OFF` to stop it.

## Turning it off

1. Hold **[SHIFT] + [TIME/BPM]**.
2. While you hold both, press **[CANCEL]**.

![SHIFT, TIME/BPM and CANCEL turn chromatic mode off](images/chromatic-off.png)

The pads of the bank are normal pads again. You can also set [CTRL 2] to `OFF` in the menu.

## Playing over MIDI

On the bank's MIDI channel, note 60 (middle C) plays the sample at its own pitch. The highest note is B6 (note 95).
The octave setting applies to the pads only.

## Good to know

- Gate, loop, reverse, Time Modify, level and effects come from the sample's pad.
- [HOLD] works on every pad of the bank.
- With `MON`, one note at a time: a new note cuts the previous one.
- [CTRL 3] varispeed on the source pad moves the whole keyboard.
- Several banks can be chromatic at the same time, each with its own sample, channel and octave.
- **Recording a melody:** use [RESAMPLE]. Choose the destination as usual. Once the display shows `RDY` or `REC`, the
  pads play notes again, and MIDI notes play too. (From 3.10 the recording starts at once, without `RDY`.)
- In version 3.00, patterns record pads, not notes.
- **New in 3.10:** patterns record the notes you play on the pads and over MIDI, chords too. They are silent while the
  bank is not chromatic, and stop with the pattern. Each key lights its own pad, and [SUB PAD] plays the last note again.
- **New in 3.21:** while you record a pattern, press [DEL] (`ErS`) and hold a key to erase its notes only, at the octave set. [SHIFT] + [TIME/BPM] shows the
  octave there, and [CTRL 3] changes it.

The settings are saved on the card. If the sample is deleted, replaced or recorded over, the bank stops being
chromatic.
