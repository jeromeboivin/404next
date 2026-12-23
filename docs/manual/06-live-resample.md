# 6. Live resample

[Contents](README.md)

> **Coming in 3.10.** Not in a released version yet. The method was tried on an SP-404A in a test build. The finished
> version has not been fully tried on the machine.

Resample while a pattern plays. The pattern keeps playing and you keep hearing it while you choose the pad, while you
record and after you stop.

## Recording

1. Start a pattern: press [SELECT], then a pattern pad.

   ![A pattern is playing](images/resample-pattern-playing.png)

2. Press [SELECT] again to go back to sample mode. The pattern keeps playing.
3. Press **[RESAMPLE]**. The display shows `LEV`: set the level with [CTRL 3] as usual.

   ![Resample level](images/resample-start.png)

4. Press **[REC]**. The free pads blink.

   ![Choose a destination](images/resample-destination.png)

5. Press an empty pad.

   ![The destination pad](images/resample-pad.png)

6. Press **[REC]**. Recording starts at once, wherever the pattern is.

   ![Recording](images/resample-recording.png)

7. Play what you want on the pads.
8. Press **[REC]** to stop. The pattern keeps playing.

   ![Recording finished](images/resample-done.png)

## Starting a pattern with the recording

1. Press **[RESAMPLE]**, **[REC]**, then an empty pad, as in steps 3 to 5 above.
2. Press **[SELECT]** instead of [REC]. The pads show the patterns. If a pattern plays, you keep hearing it.
3. Press a pattern's pad. The pattern starts from the beginning and the recording starts with it.
4. Press **[SELECT]** to go back. The pads play samples, and [REC] stops the recording.

**NOTE:** To go back without starting, press [SELECT] again without choosing a pattern. The pad you chose is kept.

## Changing the pattern while you record

1. While it records, press **[SELECT]**. The pads show the patterns and the recording goes on.
2. Press the pad of another pattern. It takes over.
3. Press **[SELECT]** again to go back. The pads play samples, and [REC] stops the recording.

**NOTE:** [SELECT] does nothing until you have chosen the destination pad.

## Adding an effect

Once the destination pad is chosen, or while it records, press an effect button. The effect acts on everything you hear
and is recorded. After you play a pad, the effect buttons act on that pad only.

**NOTE:** The other pads keep the effect after the recording. Press the button again to turn it off.

## Adding the external input

Once the destination pad is chosen, or while it records, press **[EXT SOURCE]**. The button lights, and the input is heard and recorded with the pads and the
pattern. Press it again to switch the input off.

**NOTE:** Starting to resample switches the input off. Press [EXT SOURCE] again once the destination pad is
chosen.

## What changes compared with Roland's software

- The pattern no longer stops when you resample.
- All **12 voices** play while you record (Roland's software: 4 in mono or 2 in stereo). This also applies to sampling
  from the line input. Line sampling still stops the pattern.
- The final [REC] starts recording at once, also when nothing is playing.
- A pattern and the recording can start together.
- An effect turned on while you resample acts on what you hear, not on the empty pad.

**NOTE:** Pads that already hold a sample stay silent while you choose the destination.
