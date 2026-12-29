# 9. Step entry

[Contents](README.md)

> **New in 3.10.** The volume view, the ratchet patterns and the probabilities are new in 3.20. The [pitch view](#pitch) is not in a
> release yet.

Write a pattern one step at a time: choose a sample, then light the steps where it plays. The result is a normal
pattern that you can play, keep and record over in real time.

The card needs `BROWSER.BIN` and `STEPS.PLG` in `/404NEXT`.

## Opening a pattern

1. Press **[SHIFT] + [SUB PAD]**, turn [CTRL 1] to `StP` and press [REC].

   ![Choose StP](images/step-menu.png)

2. The display shows the pattern bank, `A--`. A lit pad holds a pattern, a blinking pad is empty. Choose a bank with
   the bank buttons.

   ![The pattern pads](images/step-patterns.png)

3. Press a pad to open its pattern.

   ![An empty pattern](images/step-empty-pattern.png)

The display shows where you are, as bar and beat: `1.1`, `1.3`...

## Entering steps

Pads 1 to 8 are two beats of 16th notes. Pads 9 to 12 stay dark and do nothing, except in the triplet [grids](#grid-and-swing).

1. Press pads 1 to 8 to put the sample on those steps. Press again to remove it.

   ![Kick on steps 1 and 5](images/step-kick.png)

2. To choose another sample, hold **[SUB PAD]** and press its pad. Use the bank buttons while you hold [SUB PAD] to
   choose another bank.

   ![Choosing the sample on A2](images/step-choose-sample.png)

3. Enter its steps.

   ![Eight hi-hat steps](images/step-hats.png)

4. Hold **[HOLD]** to see every step that has any sample.

   ![All samples](images/step-all-sounds.png)

## Slices

Choose a pad that is a slice of a [chopped bank](04-chop-mode.md): the steps you enter are slices.

- They play the slices the bank has at that moment, also after you chop again. With chop mode off they are silent.
- The pad's lit steps are its slices and its normal notes. You can remove both.
- On a pad that is not a slice, steps are normal notes.

## Moving through the pattern

- **[CTRL 1]** scrolls through the whole pattern. The display shows the bar and the beat where the page starts.

  ![The page from beat 3](images/step-page.png)

- **[SHIFT] + [CTRL 1]** scrolls inside the bar on the screen. Use it in a long pattern, where [CTRL 1] skips pages.

## Pattern length

1. Press **[LENGTH]**. The button lights and the display shows the number of bars.
2. Turn **[CTRL 3]**, 1 to 99.

   ![Two bars](images/step-length.png)

3. Press [LENGTH] again. A new pattern is one bar long.

## Grid and swing

Press **[QTZ]** to change the grid. It shows for one second.

| Display | Grid | A page is |
|---|---|---|
| `16` | 16th notes (default) | 2 beats |
| `32` | 32nd notes | 1 beat |
| `8.3` | 8th-note triplets (all 12 pads) | 1 bar |
| `16.3` | 16th-note triplets (all 12 pads) | 2 beats |

![A 32nd-note grid](images/step-grid.png)

**Swing:** hold [QTZ] and turn [CTRL 2], from `S50` (straight) to `S75`.

![Swing](images/step-swing.png)

**NOTE:** Swing is stored in the position of the notes. When you open the pattern again, the display starts at `S50`.

## Volume

Each step has its own volume. Set it for four steps at a time:

1. Press **[START/END/LEVEL]**. The button lights. Each column of pads is now one step.

   ![Four steps at 100 %, 66 %, 33 % and not played](images/step-volume.png)

2. Press a pad to set the level of its step:

   | Row | Volume |
   |---|---|
   | Top (pads 1 to 4) | 100 % |
   | Middle (pads 5 to 8) | 66 % |
   | Bottom (pads 9 to 12) | 33 % |
   | No pad lit | The step does not play |

3. To remove a step, press the highest lit pad of its column.
4. Turn **[CTRL 1]** for the next or the previous four steps. A dot at the end of the display (`1.1.`) means that they
   start between two beats.
5. Press [START/END/LEVEL] again to go back to the normal view.

**Fine setting:** hold a pad and turn **[CTRL 3]**, from 1 to 127. The column shows the nearest level. When you hold the
highest lit pad, the volume does not change until you turn the knob.

- The volume is for the chosen sample, and for its whole step: a [ratchet](#ratchets) plays at that volume.
- Notes that you recorded in real time keep their exact volume until you change it here.
- [CTRL 1] and [CTRL 2] on a held pad work as in the normal view (see below).

## Pitch

Each step can play its sample higher or lower, from 24 semitones down to 24 up. One sample is enough for a bass line or a melody.

1. Press **[TIME/BPM]**. The button lights. The steps look and work as in the normal view.
2. Hold the pad of a step. The display shows its pitch: `0` is the pad's own. An empty step gets a hit.

   ![A step seven semitones up](images/step-pitch.png)

3. Keep holding it and turn **[CTRL 3]**, from `-24` to `24`. The middle of the knob is `0`.
4. Let go. The step stays lit.
5. Press [TIME/BPM] again to go back to the normal view.

- While the pattern is stopped, you hear each new pitch as you turn. While it plays, you hear the change the next time round.
- A new step gets the pitch that you last set or looked at in this view. In the other views, a new step is at `0`.
- To look at a pitch, hold the step for more than half a second: it stays when you let go. A short press removes it.
- The sample is played faster or slower, as with [varispeed](01-varispeed.md): an octave up is half as long. Varispeed, the
  pattern's tempo and the pitch add up.
- A [ratchet](#ratchets) plays at the pitch of its step. A [slice](#slices) can have a pitch too.
- The pitch is for the chosen sample only.

**NOTE:** Long samples are read from the card while they play. Many of them at once, one or two octaves up, can break up: on an SP-404A, more than 4 an octave
up, or more than 2 in stereo two octaves up. In stereo, two octaves up, they also start a little late, about 25 ms. Samples up to about 0.4
seconds in stereo, or 0.7 in mono, have neither limit.

**NOTE:** Pitches are kept in the pattern, in backups and when you record over it. On an SP-404 without 404Next, the pattern plays without
them. In step entry of version 3.20 and older, saving the pattern removes them.

## Holding a step

Hold the pad of a step, then:

- press a later step: the sample is held to the end of that step (for pads with gate on);
- turn **[CTRL 1]**: the [probability](#probability) that the step plays;
- turn **[CTRL 2]**: the step's [ratchet](#ratchets);
- turn **[CTRL 3]**: the probability that the ratchet plays (in the volume view: the [volume](#volume); in the pitch view: the
  [pitch](#pitch));
- press **[DEL]**: the step is cleared for every sample.

All of this is for the chosen sample only, except [DEL].

## Ratchets

A ratchet plays the sample several times within one step. The step is cut into 4 or 3 equal parts, and each part is a hit or
a silence.

1. Hold the pad of the step. An empty step gets a hit.
2. Keep holding it and turn **[CTRL 2]**. The display draws the ratchet.
3. Let go. The step stays lit.

![A ratchet: hit, silence, hit, hit](images/step-ratchet.png)

- The three upper circles of the display are parts 1, 2 and 3. The lower circle of the first digit is part 4.
- A circle is a hit. A dash in its place is a silence.
- In a ratchet of 3 parts, there is nothing in the place of part 4.

With `o` for a hit and `-` for a silence, [CTRL 2] goes through:

| | |
|---|---|
| The usual ones | `o---` (a normal step), `o-o-`, `ooo` (triplet), `oooo` |
| 4 parts | `oo--` `o--o` `ooo-` `oo-o` `o-oo` `-o--` `--o-` `---o` `-oo-` `-o-o` `--oo` `-ooo` |
| 3 parts | `o--` `oo-` `o-o` `-o-` `--o` `-oo` |

To go back to a normal step, turn [CTRL 2] all the way left.

**NOTE:** Swing does not move a ratchet.

## Probability

Each time the pattern comes round, a step can play or stay silent by chance.

1. Hold the pad of the step.
2. Turn **[CTRL 1]**, from `P 0` (never) to `P99`, then `100` (always).

   ![A step that plays 67 times out of 100](images/step-probability.png)

While the pattern is stopped, a step below 100 **blinks**.

If the step has a ratchet, turn **[CTRL 3]** in the normal view to choose how often the ratchet plays, from `r 0` to `r99`, then `100`. The
other times you hear one normal hit, at the start of the step. The display shows `---` if the step has no ratchet.

Example: with `P50` and `r25`, the step is silent half of the time. When it plays, it is a ratchet one time out of four.

**NOTE:** Probabilities work in pattern mode too, but only once the [features menu](07-features-menu.md) has been opened
since power-on. Until then, and on an SP-404 without 404Next, every hit of the step plays. If you record over the pattern
in real time, open the menu first.

## Clearing

| Press | Clears |
|---|---|
| [DEL] + a bank button | The bar on the screen, for the chosen sample |
| [DEL] + [HOLD] | The bar on the screen, for every sample |

![DEL with a bank button or HOLD](images/step-clear.png)

## Listening

Press **[REC]** to play the pattern in a loop. Press it again to stop.

You can change anything while it plays. The pattern goes on, and you hear the change the next time it reaches that step.
Changes are saved when you leave with [CANCEL].

![Playing](images/step-playing.png)

## Saving and leaving

1. Press **[CANCEL]** to save. You are back on the pattern pads.

   ![The saved pattern is lit](images/step-saved.png)

2. Press [CANCEL] to go to the menu, and once more to close it.

- **[SHIFT] + [CANCEL]** leaves **without saving**.
- A pattern saved with no steps is deleted.
- New steps are at full volume. The [volume view](#volume) changes it.
- Chromatic notes, and the slices of a pad that is not a slice now, cannot be edited here. They stay in the pattern as they
  are. [HOLD] shows their steps, and clearing for every sample removes them.

| Display | Meaning |
|---|---|
| `FUL` | The pattern is full (4096 steps), or the card is full |
| `UnS` | The pattern file cannot be read; it opens empty |
