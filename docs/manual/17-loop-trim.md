# 17. Loop trim

[Contents](README.md)

> **New in 3.21.** A test by robot on an SP-404A was good, on a build made shortly before this version.

Trims the sample on a pad to a whole number of bars, so that it loops. It finds the beats by itself and follows them, so the end is right
even if the band speeds up or slows down. It can also take the silence off both ends of a sound.

The card needs `BROWSER.BIN` and `TRIM.PLG` in `/404NEXT`.

## Making a loop

1. Press the pad that holds the sample.
2. Press **[SHIFT] + [SUB PAD]**, turn [CTRL 1] to `CUt` and press [REC].

   ![Choose CUt](images/trim-menu.png)

3. The display counts up while the sample is read, then shows a number of bars. You can go on before the count ends.

   ![Eight bars](images/trim-bars.png)

4. Press the pad to hear the sample from its new start. If it starts in the wrong place, press **[MARK]** on the first beat you want, while it
   plays.
5. Turn **[CTRL 3]** to choose the number of bars: 1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 64 or 128, up to what fits.

   ![Four bars](images/trim-choose.png)

6. Press **[LOOP]** to hear the seam: the last bar, then the first, round and round. Press it again to stop.

   ![The seam plays](images/trim-seam.png)

7. Press **[REC]** to keep it. The display shows `don`. The pad now plays the loop: [LOOP] is on, and its BPM is the one found.

   ![The loop is kept, DEL blinks](images/trim-stored.png)

Until you press [REC], nothing changes on the pad. [CANCEL] leaves.

## Deleting the rest

After [REC], [DEL] blinks. The audio outside the loop is still on the card. To delete it and get the room back:

1. Press **[DEL]**. The display shows `trC`.

   ![Delete the rest?](images/trim-delete.png)

2. Press **[DEL]** again. Any other button leaves the sample whole.

**NOTE:** This can't be undone. Listen to the seam first.

**MEMO:** It takes a few seconds, or about 20 for a loop of 128 bars.

## Putting it right by hand

| Control | What it does |
|---|---|
| [MARK], while it plays | The start goes to the beat you hear |
| [CTRL 1] | Moves the start, a beat at a time |
| [CTRL 2] | Moves the end, a beat at a time |
| [SHIFT] + [CTRL 2] | Halves or doubles the tempo |
| [TAP TEMPO], while it plays | Tap four times or more: the tempo is yours |
| [SHIFT] + [CTRL 3] | Three or four beats to a bar |

- **Fewer bars than you expect?** The start may be on the wrong beat of the bar. That happens when the first and the third beat sound alike. Move it
  with [CTRL 1] or [MARK].
- [CTRL 1] is at the end of its travel when you come from the menu. Hold [SHIFT] to turn it back without moving the start.

## Taking the silence off

Turn [CTRL 3] all the way left: `oFF`. The start goes to the first sound and the end to the last. [CTRL 2] sets how quiet a sound must be to count
as silence. Then [REC], and [DEL] twice if you want the room back.

## Good to know

- On recordings, about one loop in 20 is wrong by a quarter of a second or more. Drums make it easier; music without a clear beat makes it
  harder.
- Only the first 10 minutes of a sample are used.
- Press another pad to go on with that one. The bank buttons work as usual.
- The pad keeps its level, speed, mute group and pan.

| Display | Means |
|---|---|
| `---` | No beat was found: tap one, or choose `oFF` |
| `Prt` | The bank is protected |
| `CHP` | The bank is chopped: turn chop mode off first |
| `FUL` | There isn't enough memory left |
| `EJC` | The card is missing |
| `Err` | Something else went wrong |
