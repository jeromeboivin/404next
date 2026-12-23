# 9. Step entry

[Contents](README.md)

> **Coming in 3.10.** Not in a released version yet. It works in the emulator but **has not been tried on the machine**.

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

Pads 1 to 8 are two beats of 16th notes. The two lit pads in the bottom row show which beats of the bar you see.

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

- Pads 9 to 12 are the four beats of the bar. Press one to show its page.

  ![Page for beat 3](images/step-page.png)

- [CTRL 1] scrolls through the whole pattern.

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

## Holding a step

Hold the pad of a step, then:

- press a later step: the sample is held to the end of that step (for pads with gate on);
- turn **[CTRL 2]**: 1 to 4 quick hits in the step (`r 1` to `r 4`);

  ![Four hits in one step](images/step-ratchet.png)

- press **[DEL]**: the step is cleared for every sample.

## Clearing

| Press | Clears |
|---|---|
| [DEL] + a bank button | The bar on the screen, for the chosen sample |
| [DEL] + [HOLD] | The bar on the screen, for every sample |

![DEL with a bank button or HOLD](images/step-clear.png)

## Listening

Press **[REC]** to play the pattern in a loop. Press it again to stop. A change you make while it plays is heard about
half a second later, from the top.

![Playing](images/step-playing.png)

## Saving and leaving

1. Press **[CANCEL]** to save. You are back on the pattern pads.

   ![The saved pattern is lit](images/step-saved.png)

2. Press [CANCEL] to go to the menu, and once more to close it.

- **[SHIFT] + [CANCEL]** leaves **without saving**.
- A pattern saved with no steps is deleted.
- Steps are entered at full velocity.
- Chromatic notes, and the slices of a pad that is not a slice now, cannot be edited here. They stay in the pattern as they
  are. [HOLD] shows their steps, and clearing for every sample removes them.

| Display | Meaning |
|---|---|
| `FUL` | The pattern is full (4096 steps), or the card is full |
| `UnS` | The pattern file cannot be read; it opens empty |
