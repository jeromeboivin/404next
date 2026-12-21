# WSP probe, session 53 on the SP-404A

The fifty-third run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the
thirty-third for the [WSP run milestone](wsp-run-milestone.md) (step 33). Session 52 found 1.07's programs the same
on the chip and in the emulator, and core 0's send gain explained the level-dependent effects. Three effects
still part from the chip:

- **PHASER and FLANGER:** their LFO turns at 10 Hz on the model as on the chip, but it never reaches the audio.
  PHASER's all-pass coefficient saturates at 0x7FFFFFFF, and FLANGER's delay read address never moves. On the
  chip the tone through them swings by 10–20 dB every 100 ms.
- **VINYL SIM:** +1.5 dB at every level and frequency, so it is linear: some step on its signal path gives more
  on the model.

The forms on those paths are ones the model treats as measured, so testing them alone would only be guessing
which. This session watches 1.07's own programs instead. For each effect the probe chooses it (in session 52's
order, so it takes the same place) and turns the knobs fully right. It then puts an observer of our own where
1.07's pass end was, at step 1073. Each sample, after 1.07's program has run, the observer copies the ring words the
program stored, and the words it is built from, to 0x260 and up. There the host reads them in one piece; the
ring moves under a host read. The words are read 30 times per effect. The same observer runs on the model on
session 52's programs, so each word compares with its own, and the first that parts shows the step.

| Mark | Effect | Input | Words watched |
|---|---|---|---|
| 1 | MFX 5 PHASER | silence (its LFO runs anyway) | 16: the LFO's phase, its increment, the smoothed parameters, the coefficients |
| 2 | MFX 4 FLANGER | silence | 17: the LFO's phase, its two triangles, the words the read address is made from |
| 3 | MFX 22 C.CANCELER | — | only so that VINYL SIM takes the second place, as in session 52 |
| 4 | MFX 16 VINYL SIM | pad A1: a 440 Hz tone at −12 dBFS | 18: the input, its path through the filters, the output |

Each list starts and ends with the same word, which changes every sample. A read where the two agree was made
within one sample.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-53/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-53/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-53/card/404NEXT
  python3 scripts/wsp-probe.py session53 -o out/wsp-probe-53/session53.txt \
      --asm out/wsp-probe-53/card/404NEXT/PROBE.IN
  python3 scripts/wsp-probe.py sound53 -o out/wsp-probe-53/sound53.wav
  cp out/wsp-probe-53/build/probe/BROWSER.BIN out/wsp-probe-53/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## The card (I do this, with the card plugged in)

1. Your own samples are backed up in `out/wsp-probe-51/card-backup/SMPL`. I check that A1 there is the same as on
   the card.
2. Put the tone on A1, in place of your own A1 (the rest of the pads stay):
   ```
   four0four-next-emu pads /run/media/jerome/SP-404SX delete A1
   four0four-next-emu pads /run/media/jerome/SP-404SX import A1 out/wsp-probe-53/sound53.wav
   ```
3. Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` to the card's `/404NEXT/`, replacing the browser's
   file.

## Steps

1. [ ] Turn the volume down: the tone plays through VINYL SIM near the end.
2. [ ] Put the card in, switch on, and wait for the Play page: the display shows `---` (no pad chosen yet). Leave
   EXT SOURCE off. Make sure **bank A** is chosen (its button lit) and no effect button is lit.
3. [ ] Turn **CTRL 1, CTRL 2 and CTRL 3 fully right**.
4. [ ] Hold FUNC, press SUB PAD, and let go of both. After three seconds the unit runs by itself: the MFX button
   lights four times, and pad A1 plays once near the end. Don't touch anything, the knobs included. After about
   half a minute the display shows `End`. If it shows `E` and a number instead, note it. If the unit stops
   responding, note the display and switch off.
5. [ ] Press CANCEL, then switch off.
6. [ ] Plug the card into the computer and tell me what the display showed at step 4. I copy `PROBE.OUT` into
   `out/wsp-probe-53/`, put your A1 and the browser back and delete the probe's files.

## The emulator's side

The same session runs in the emulator (`session_53_an_observer_after_1_07_s_program`), to check that it runs
through. Its reads come from the emulator's memories, not the core model's, so the model's side comes from a run
of session 52's programs on the model, with the same observer.

```
WSP_PROBE_OUT=out/wsp-probe-53/PROBE-emu.OUT cargo test --release -p four0four-next-machine --test wsp_probe \
    -- --ignored session_53
```

## Why the sequence is as it is

- 1.07's programs run as 1.07 leaves them: only the pass end's step is replaced, and the observer's steps after it
  are our own (a load, X × 1.0, three plain steps, a store, for each word). The steps after the pass end are written
  first and the pass end's own step last, so the program never runs half an observer.
- Each effect is chosen in the place session 52 read it in (PHASER first, FLANGER second, VINYL SIM second), so
  the ring addresses watched are those of the programs we have.
- The LFO's words don't depend on the input, so PHASER and FLANGER run with silence. VINYL SIM's noise rides on
  its output, so the words compared are those before it, as ratios to the input word of the same sample.
- 508 records and at most 7.4 KB of results, within the probe's 1023 records and 256 KB. `PROBE.OUT` holds 1.07's
  working values, so it stays in `out/`.
