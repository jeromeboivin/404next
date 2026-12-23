# 1. Varispeed

[Contents](README.md)

Play a pad faster or slower. Pitch and tempo change together, like a tape or a turntable. Each pad keeps its own
setting.

## Changing the speed

1. Press the pad you want to change.
2. Press [TIME/BPM]. The button lights.

   ![The TIME/BPM page, with TIME/BPM lit](images/varispeed-page.png)

3. Turn **[CTRL 3]** to set the speed.

The display shows the **BPM you hear**.

| [CTRL 3] | Display | What you hear |
|---|---|---|
| Fully left | `OFF` | Normal speed. The pad plays exactly as with Roland's software. |
| Left of center | BPM | Slower, down to 12 semitones lower (half speed) |
| Center | BPM | Normal speed |
| Right of center | BPM | Faster, up to 7 semitones higher (about 1.5 times) |
| Fully right | `PTN` | Follows the pattern tempo |

![Faster: the display shows the new BPM](images/varispeed-faster.png)

![Slower: the display shows the new BPM](images/varispeed-slower.png)

![Fully left: OFF](images/varispeed-off.png)

The steps are smooth, not whole semitones.

## Following the pattern tempo (PTN)

1. Press the pad, then [TIME/BPM].
2. Turn [CTRL 3] fully right. The display shows `PTN`.

   ![Fully right: PTN](images/varispeed-ptn.png)

The pad's speed now follows the pattern tempo, pitch included. Change the tempo and the pad follows. The speed can go
from two octaves down to two octaves up.

**MEMO:** The pad's tempo is the one [CTRL 2] shows. If you move the start or end point, the sampler calculates the
tempo again and the speed may change.

**NOTE:** If [CTRL 1] (Time Modify) is also set to `PTN`, Time Modify already follows the pattern, and the speed
stays normal.

## Using it with Time Modify

Time Modify ([CTRL 1]) stretches the sample without changing its pitch. Varispeed then speeds the result up or down.

- [CTRL 1] shows the Time Modify BPM multiplied by the pad's speed.
- [CTRL 2] shows the original BPM multiplied by the pad's speed.
- **Turning [CTRL 2] sets the speed back to normal.**

## What is saved

The speed is saved on the SD card. It belongs to the **sample**, not to the pad:

- Copy a pad: the new pad has the same speed.
- Exchange pads: each speed goes with its sample.
- Delete, record, resample or import on a pad: the speed goes back to normal.
