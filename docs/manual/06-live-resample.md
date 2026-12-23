# 6. Live resample

[Contents](README.md)

> **Coming in 3.01.** Not in a released version yet. The method was tried on an SP-404A in a test build. The finished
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

## What changes compared with Roland's software

- The pattern no longer stops when you resample.
- All **12 voices** play while you record (Roland's software: 4 in mono or 2 in stereo). This also applies to sampling
  from the line input. Line sampling still stops the pattern.
- The final [REC] starts recording at once, also when nothing is playing.

**NOTE:** Pads that already hold a sample stay silent while you choose the destination.
