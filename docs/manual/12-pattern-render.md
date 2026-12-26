# 12. Pattern render

[Contents](README.md)

> **New in 3.10.** Once in 20 tries on an SP-404A, with an earlier build, the pad began a little late and clicked where it loops.
> If you hear that, delete the pad and do it again.

Puts a pattern onto an empty pad, as a sample that loops. You hear nothing while it works, and it takes less time than
playing the pattern.

The card needs `BROWSER.BIN` and `RENDER.PLG` in `/404NEXT`.

## Rendering a pattern

1. Press **[SHIFT] + [SUB PAD]**, turn [CTRL 1] to `rnd` and press [REC].

   ![Choose rnd](images/render-menu.png)

2. The pads that hold a pattern blink. Press one. Choose other banks with the bank buttons.

   ![A1 holds a pattern](images/render-patterns.png)

3. Turn **[CTRL 1]** to choose how many times the pattern goes round: 1, 2, 4 or 8.

   ![Twice](images/render-passes.png)

4. If you want another tempo, turn **[CTRL 2]**. It starts at the pattern's tempo, and changes the render only.

   ![130 BPM](images/render-tempo.png)

5. Press **[STEREO]** if you want a mono sample: its light goes off.
6. Press **[REC]**. The empty pads blink. Press one, in any bank.

   ![Pad 5 is chosen](images/render-destination.png)

7. Press **[REC]** again. The display counts from 0 to 99, then shows `don`.

   ![Rendering](images/render-running.png)

You are back at the patterns, ready for the next one.

**[CANCEL]** goes back one screen. While it renders, it stops the render, and the pad stays empty.

## The new pad

- It is exactly as long as the pattern, times the number you chose. GATE and LOOP are on.
- What still rings at the end is added to the start, so the loop has no gap.
- Its BPM is the render's tempo.
- It is as loud as the pattern was. A very dense pattern can distort, as it does when you play it.

## Good to know

- The render is **dry**: no effects, no sidechain, no drums. To record those, use
  [live resample](06-live-resample.md) instead.
- Everything set on the pads is in it: start and end, reverse, loop, gate, Time Modify, varispeed, pan, mute groups,
  chromatic notes and slices.
- A pattern that is playing stops when the render starts, and does not start again. The drums fall silent, then go on. Pads and MIDI notes do
  nothing meanwhile.
- A pad that has a sample can't be chosen. Delete it first.

| Display | Means |
|---|---|
| `noP` | There is no pattern on the card |
| `Prt` | The bank is protected: choose another |
| `FUL` | There isn't enough room on the card |
| `EJC` | The card is missing |
| `Err` | Something else went wrong: the pad is still empty |
