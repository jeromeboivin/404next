# WSP probe, session 50 on the SP-404A

The fiftieth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the twenty-eighth
for the [WSP run milestone](wsp-run-milestone.md) (step 28). Session 48 compared 14 effects with the core model; 15
MFX were never compared, and COMP, PITCH, VOICE TRANS and DISTORTION came out a few dB off. In session 48 the knobs
weren't moved after each effect was chosen, so the unit used the settings it had stored for each effect and the
emulator its own: they differ. This session resamples the 15 MFX and five of session 48's again, and turns the knobs
after each choice, so both sides use the knobs' settings.

The probe presses the keys and turns the knobs itself (its new KNOB command: each knob to 0, then fully right, as
the knob scan reports a move). Your part is to turn the knobs, open the probe and wait about five and a half
minutes. The unit plays the sounds through its outputs as it resamples.

| Pad | Effect | Pad | Effect |
|---|---|---|---|
| A2 | none (dry) | B2 | MFX 18 SLICER+FLG |
| A3 | MFX 3 CHORUS | B3 | MFX 19 RING MOD |
| A4 | MFX 4 FLANGER | B4 | MFX 20 CHROMATIC PS |
| A5 | MFX 5 PHASER | B5 | MFX 22 C.CANCELER |
| A6 | MFX 6 TREMOLO/PAN | B6 | MFX 24 BPM LOOPER |
| A7 | MFX 8 OVERDRIVE | B7 | MFX 12 COMP |
| A8 | MFX 9 FUZZ | B8 | MFX 21 PITCH |
| A9 | MFX 10 WAH | B9 | FX 2 VOICE TRANS |
| A10 | MFX 15 NOISE GEN | B10 | MFX 7 DISTORTION |
| A11 | MFX 16 VINYL SIM | B11 | FX 1 FILTER+DRIVE |
| A12 | MFX 17 RADIO TUNING | | |

The test sound is session 48's (`python3 scripts/wsp-probe.py sound48`, 3 s, mono: a click, a sweep from 50 Hz to
15 kHz, a 440 Hz tone and a noise burst). Each resample lasts 6 s from the pad on. Nothing is flashed: the probe file
is run by the 404Next 3.00 on the unit. No line input. Nothing is written to the WSP's cores.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-50/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-50/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-50/card/404NEXT
  python3 scripts/wsp-probe.py session50 -o out/wsp-probe-50/session50.txt \
      --asm out/wsp-probe-50/card/404NEXT/PROBE.IN
  python3 scripts/wsp-probe.py sound48 -o out/wsp-probe-50/sound48.wav
  cp out/wsp-probe-50/build/probe/BROWSER.BIN out/wsp-probe-50/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## The card (I do this, with the card plugged in)

1. Session 48's resamples on the card are already copied to `out/wsp-probe-48/card-after/SMPL`, and your own
   samples to `out/wsp-probe-48/card-backup/SMPL`.
2. Empty A2–A12 and B2–B11, and make sure A1 and B1 hold the test sound:
   ```
   four0four-next-emu pads /run/media/jerome/SP-404SX clear A
   four0four-next-emu pads /run/media/jerome/SP-404SX clear B
   four0four-next-emu pads /run/media/jerome/SP-404SX import A1 out/wsp-probe-50/sound48.wav \
       B1 out/wsp-probe-50/sound48.wav
   ```
3. Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` to the card's `/404NEXT/`, replacing the browser's
   file.

## Steps

1. [ ] Turn the volume down, or unplug the outputs: some effects get loud with the knobs fully right.
2. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off. Make sure **bank A** is
   chosen (its button lit) and no effect button is lit.
3. [ ] Turn **CTRL 1, CTRL 2 and CTRL 3 fully right**.
4. [ ] Hold FUNC, press SUB PAD, and let go of both. After three seconds the unit runs by itself: effect buttons
   light, the display shows 1.07's own texts, the pads play. Don't touch anything, the knobs included. After about
   five and a half minutes the display shows `End`. `E` and a number instead: note it. The unit stops responding:
   note the display and switch off.
5. [ ] Wait ten seconds (1.07 saves the pads' settings), press CANCEL, then switch off.
6. [ ] Plug the card into the computer and tell me the display at step 4. I copy `PROBE.OUT` and the resampled pads
   into `out/wsp-probe-50/`, put the browser back and delete the probe's files.

`PROBE.OUT` holds core 1's working RAM after each effect is chosen and the knobs turned (1.07's parameters for it),
so it stays out of git, as do the pads.

## The emulator's side

```
WSP_PROBE_PADS=out/wsp-probe-50/emu cargo test --release -p four0four-next-machine --test wsp_probe \
    -- --ignored session_50
for p in A2 A3 A4 A5 A6 A7 A8 A9 A10 A11 A12 B2 B3 B4 B5 B6 B7 B8 B9 B10 B11; do
    four0four-next-emu pads /run/media/jerome/SP-404SX export $p out/wsp-probe-50/chip/$p.WAV
done
python3 scripts/compare-resamples.py out/wsp-probe-50/chip out/wsp-probe-50/emu
```

## Why the sequence is as it is

- As session 48 (its checklist's last section), with one addition: after each effect is chosen, the probe's KNOB
  calls 1.07's knob-scan report (the function the knob scan calls with a knob and its position, 0–127, when one
  moves) for each knob, at 0 and then at 127. 1.07 takes the move as a real one: the effect leaves its stored
  settings for the knobs'. The knobs stay fully right throughout, so the scan reports nothing more.
- The dry resample comes first, as a check of the plain sound (session 48 measured it; it should match again).
- Bank B is chosen once, before its first effect, and bank A again at the end.
