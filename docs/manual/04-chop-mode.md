# 4. Chop mode

[Contents](README.md)

Cut one sample into 2 to 12 equal slices, played on pads 1 to 12 of its bank. Nothing is copied or changed on the
card. The other samples of the bank are hidden while the bank is chopped, and come back when you turn chop mode off.

## Chopping a sample

1. Press the pad with the sample.
2. Press **[SHIFT] + [MARK]**. The [MARK] button blinks.
3. Turn **[CTRL 2]** to the right. The display changes from `OFF` to `EqL` (equal slices).

   ![CTRL 2 set to EqL](images/chop-menu.png)

4. Turn **[CTRL 3]** to choose the number of slices, `C 2` to `C12`. [REC] blinks.

   ![Eight slices](images/chop-count.png)

5. Press **[REC]**. After about a second, the pads play the slices.

   ![The bank is chopped](images/chop-done.png)

The sample is cut **between its start and end points**.

![Playing a slice: the display shows X.ON](images/chop-slice.png)

The display shows `X.ON` on a chopped bank (`C.ON` if the bank is also chromatic).

**NOTE:** Each slice must be long enough (about 1/20 of a second, 1/10 in mono). [CTRL 3] stops at the largest number
that fits. A sample too short for two slices shows `C--`.

## Playing slices

Each slice is a normal pad. Slices can play together, be used in patterns, played over MIDI and resampled. Each slice
starts with loop off, and with the gate, speed, mute group and pan of the original sample. You can change them for each
slice. Start, end and level are edited as on any pad.

The pads above the last slice are silent while the bank is chopped. Patterns still play every pad.

**New in 3.10:** patterns record slices as slices. The pattern plays the slices the bank has at that moment, also after
you chop again. With chop mode off, they are silent. [Step entry](09-step-entry.md#slices) enters slices too.
**New in 3.21:** while you record a pattern, press [DEL] (`ErS`) and hold a slice's pad to erase that slice only.

**MEMO:** To start again with equal slices, open the menu on one of the slices, touch [CTRL 3] and press [REC].

## Turning chop mode off

1. Press one of the slices, then [SHIFT] + [MARK].
2. Turn [CTRL 2] fully left (`OFF`). [REC] blinks.

   ![CTRL 2 set to OFF](images/chop-off.png)

3. Press **[REC]**.

You can also hold [SHIFT] + [MARK] and press [CANCEL].

## Keeping a slice as its own sample

Use COPY as usual, from a slice to an empty pad. The new pad holds a copy of the whole sample with the slice's start
and end points. It stays when chop mode is turned off.

## Limits

- One sample per bank, and up to three chopped banks at once.
- You cannot delete or exchange a slice or the chopped sample, or copy onto them. Turn chop mode off first.
- You cannot sample onto a slice's pad.
- **NOTE:** Turn chop mode off on every bank before you install an older version or Roland's software.
