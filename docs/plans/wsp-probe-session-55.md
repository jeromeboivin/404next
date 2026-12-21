# WSP probe, session 55 on the SP-404A

The fifty-fifth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the
thirty-fifth for the [WSP run milestone](wsp-run-milestone.md) (step 35). Session 54 found the two rules PHASER and
FLANGER missed, and both now match the chip. VINYL SIM is still 1.5 dB louder on the model than on the chip, at
every level and frequency. Session 53 watched its signal path, but its observer made the pass longer than a sample
holds, so those readings don't count.

This session watches VINYL SIM again with observers short enough. A word takes three steps (a load, X × 1.0, a
store), where session 53's took six: session 54 showed that a store takes the product of the step just before. Up
to ten words fit in the length session 54's observer had, a pass ending at step 1105.

| Mark | What runs | Words watched |
|---|---|---|
| 1 | MFX 22 C.CANCELER chosen | — (only so that VINYL SIM takes the second place, as in sessions 52 and 53) |
| 2 | MFX 16 VINYL SIM chosen, the knobs turned fully right | — |
| 3 | observer, pad A1 plays | the input, 8 words of its filters, the input |
| 4 | observer, pad A1 plays | the input, 8 words of its noise and mixing, the input |
| 5 | observer, pad A1 plays | the input, the output, one more, the input |
| 6 | session 53's six-step observer, pad A1 plays | the input, the output, the input: a check of the short one |

Each list starts and ends with the input word, which the tone changes every sample: a read where the two agree
was made within one sample. The words compare with the model's as ratios to the input.

## Result

Run 2026-12-21, all 6 marks with no error; the display showed `End`. The first word that parts from the model's is
the effect's blend. Its cause: format 10 makes the product bits 1–0 ask for, X × V, whether or not its condition
holds, and the model made none. With the product the model's word is the chip's, exact in the 13 rows of 26 read
within one sample. In the emulator, VINYL SIM's +1.5 dB is gone. Findings in
[wsp.md](../hardware/wsp.md) (On the chip: probe session 55).

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-55/` (not in git). To make it again:
  ```
  mkdir -p out/wsp-probe-55/card/404NEXT
  python3 scripts/wsp-probe.py session55 -o out/wsp-probe-55/session55.txt \
      --asm out/wsp-probe-55/card/404NEXT/PROBE.IN
  python3 scripts/wsp-probe.py sound53 -o out/wsp-probe-55/sound53.wav
  cp out/wsp-probe-54/build/probe/BROWSER.BIN out/wsp-probe-55/card/404NEXT/BROWSER.BIN
  ```
  The probe is the same as sessions 53 and 54's. The sample browser's file is backed up in
  `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## The card (I do this, with the card plugged in)

1. Your own samples are backed up in `out/wsp-probe-51/card-backup/SMPL`. I check that A1 there is the same as on
   the card.
2. Put the tone on A1, in place of your own A1 (the rest of the pads stay):
   ```
   four0four-next-emu pads /run/media/jerome/SP-404SX delete A1
   four0four-next-emu pads /run/media/jerome/SP-404SX import A1 out/wsp-probe-55/sound53.wav
   ```
3. Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` to the card's `/404NEXT/`, replacing the browser's
   file.

## Steps

1. [ ] Turn the volume down: the tone plays through VINYL SIM four times.
2. [ ] Put the card in, switch on, and wait for the Play page: the display shows `---` (no pad chosen yet). Leave
   EXT SOURCE off. Make sure **bank A** is chosen (its button lit) and no effect button is lit.
3. [ ] Turn **CTRL 1, CTRL 2 and CTRL 3 fully right**.
4. [ ] Hold FUNC, press SUB PAD, and let go of both. After three seconds the unit runs by itself: the MFX button
   lights twice, then pad A1 plays four times, six seconds each. Don't touch anything, the knobs included. After
   about 40 seconds the display shows `End`. If it shows `E` and a number instead, note it. If the unit stops
   responding, note the display and switch off.
5. [ ] Press CANCEL, then switch off.
6. [ ] Plug the card into the computer and tell me what the display showed at step 4. I copy `PROBE.OUT` into
   `out/wsp-probe-55/`, put your A1 and the browser back and delete the probe's files.

## The emulator's side

The same session runs in the emulator (`session_55_vinyl_sim_under_short_observers`), to check that it runs
through. Its reads come from the emulator's memories, not the core model's. The model's side comes from the same
observers run offline on session 52's program for VINYL SIM.

```
WSP_PROBE_OUT=out/wsp-probe-55/PROBE-emu.OUT cargo test --release -p four0four-next-machine --test wsp_probe \
    -- --ignored session_55
```

## Why the sequence is as it is

- 1.07's program runs as 1.07 leaves it: only the pass end's step is replaced, and the observer's steps after it
  are our own. They are written after the pass end first and the pass end's step last.
- Every observer ends the pass by step 1105, the length session 54 showed fits in a sample. Mark 6 repeats
  session 53's six-step form at a length that fits, so the two forms can be compared on the output.
- The tone plays anew for each observer and the reads are made while it plays; each mark then waits for it to
  end.
- 291 records and at most 4.3 KB of results, within the probe's 1023 records and 256 KB. `PROBE.OUT` holds 1.07's
  working values, so it stays in `out/`.
