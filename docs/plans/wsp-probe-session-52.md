# WSP probe, session 52 on the SP-404A

The fifty-second run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the
thirty-first for the [WSP run milestone](wsp-run-milestone.md) (step 31). Session 51 found that the chip computes
COMP the way the model does, but runs its detector 2.4 dB hotter. That points to a parameter 1.07 writes into the
program, not to the arithmetic. Other effects that are still off may differ the same way: RADIO TUNING (+2.4 dB),
the drive effects (1–2.5 dB), FLANGER, PHASER, VINYL SIM and NOISE GEN.

This session reads what 1.07 leaves on core 1 for each of them. The probe chooses the effect, turns the knobs as in
session 50 (each to 0, then fully right) and waits a second for the parameters to settle. It then reads core 1's
whole program, its data memory and its working RAM. C.CANCELER, which already matches, comes first as a control.
The same session in the emulator gives the programs to compare, read for read.

| Mark | Effect | Mark | Effect |
|---|---|---|---|
| 1 | MFX 22 C.CANCELER (control) | 7 | FX 1 FILTER+DRIVE |
| 2 | MFX 12 COMP | 8 | MFX 4 FLANGER |
| 3 | MFX 17 RADIO TUNING | 9 | MFX 5 PHASER |
| 4 | MFX 8 OVERDRIVE | 10 | MFX 16 VINYL SIM |
| 5 | MFX 9 FUZZ | 11 | MFX 15 NOISE GEN |
| 6 | MFX 7 DISTORTION | | |

Nothing is resampled and no pad is touched, so the card keeps your own samples. Nothing is written to the cores.
Your part is to turn the knobs, open the probe and wait about half a minute. `PROBE.OUT` holds 1.07's programs, so it
stays in `out/` (not in git).

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-52/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-52/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-52/card/404NEXT
  python3 scripts/wsp-probe.py session52 -o out/wsp-probe-52/session52.txt \
      --asm out/wsp-probe-52/card/404NEXT/PROBE.IN
  cp out/wsp-probe-52/build/probe/BROWSER.BIN out/wsp-probe-52/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## The card (I do this, with the card plugged in)

Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` to the card's `/404NEXT/`, replacing the browser's
file. The pads stay as they are.

## Steps

1. [ ] Put the card in, switch on, and wait for the Play page (the display shows `---`). Leave EXT SOURCE off. Make
   sure no effect button is lit.
2. [ ] Turn **CTRL 1, CTRL 2 and CTRL 3 fully right**.
3. [ ] Hold FUNC, press SUB PAD, and let go of both. After three seconds the unit runs by itself: effect buttons
   light one after another, and nothing plays. Don't touch anything, the knobs included. After about half a minute
   the display shows `End`. If it shows `E` and a number instead, note it. If the unit stops responding, note the
   display and switch off.
4. [ ] Press CANCEL, then switch off.
5. [ ] Plug the card into the computer and tell me what the display showed at step 3. I copy `PROBE.OUT` into
   `out/wsp-probe-52/`, put the browser back and delete the probe's files.

## The emulator's side

```
WSP_PROBE_OUT=out/wsp-probe-52/PROBE-emu.OUT cargo test --release -p four0four-next-machine --test wsp_probe \
    -- --ignored session_52
```

The comparison is read for read: each mark's program, data memory and working RAM on the chip against the
emulator's. 1.07 loads effects alternately into its two places (session 49), the same way on both sides.

## Why the sequence is as it is

- The knobs are turned after each choice, as in session 50, so both sides use the knobs' settings. The second's
  wait lets the parameters reach their targets: the programs smooth them over a few hundred samples.
- The control comes first: if its program differs, the method is at fault, not the effects.
- Each mark reads 12 KB of program, 4 KB of data and 768 bytes of working RAM: about 189 KB for the session, within
  the probe's 256 KB.
