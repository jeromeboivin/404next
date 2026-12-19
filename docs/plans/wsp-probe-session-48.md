# WSP probe, session 48 on the SP-404A

The forty-eighth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the
twenty-sixth for the [WSP run milestone](wsp-run-milestone.md) (step 26). After session 47 all 29 of 1.07's effects
run on the core model with no guess (`wsp.md`, "1.07's 29 effects on the core model"). This session checks what
they sound like: the unit resamples a test sound through 15 effects, the emulator does the same on the core model,
and `scripts/compare-resamples.py` compares the two sets of pads.

The probe presses the keys itself (its new KEY command): it chooses each effect, then resamples pad A1 (B1 in
bank B) onto that effect's pad, the three CTRL knobs fully right. Your part is to turn the knobs, open the probe and
wait about three and a half minutes. The unit plays the sounds through its outputs as it resamples.

| Pad | Effect | Pad | Effect |
|---|---|---|---|
| A2 | none (dry) | A10 | FX 1 FILTER+DRIVE |
| A3 | MFX 7 DISTORTION | A11 | FX 2 VOICE TRANS |
| A4 | MFX 13 EQUALIZER | A12 | FX 3 DELAY |
| A5 | MFX 14 BIT CRASH | B2 | FX 4 ISOLATOR |
| A6 | MFX 1 REVERB | B3 | FX 5 DJFX LOOPER |
| A7 | MFX 11 OCTAVE | B4 | MFX 2 TAPE ECHO |
| A8 | MFX 21 PITCH | B5 | MFX 23 SUBSONIC |
| A9 | MFX 12 COMP | | |

The test sound (`python3 scripts/wsp-probe.py sound48`, 3 s, mono): a click, a sweep from 50 Hz to 15 kHz, a 440 Hz
tone and a noise burst. Each resample lasts 6 s from the pad on, for the effects' tails. Nothing is flashed: the
probe file is run by the 404Next 3.00 on the unit. No line input. Nothing is written to the WSP's cores: 1.07
loads its effects itself.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-48/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-48/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-48/card/404NEXT
  python3 scripts/wsp-probe.py session48 -o out/wsp-probe-48/session48.txt \
      --asm out/wsp-probe-48/card/404NEXT/PROBE.IN
  python3 scripts/wsp-probe.py sound48 -o out/wsp-probe-48/sound48.wav
  cp out/wsp-probe-48/build/probe/BROWSER.BIN out/wsp-probe-48/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## The card (I do this, with the card plugged in)

1. Back up the card's sample folder `/ROLAND/SP-404SX/SMPL` to `out/wsp-probe-48/card-backup/SMPL`.
2. Empty banks A and B, and put the test sound on A1 and B1:
   ```
   four0four-next-emu pads /run/media/jerome/SP-404SX clear A
   four0four-next-emu pads /run/media/jerome/SP-404SX clear B
   four0four-next-emu pads /run/media/jerome/SP-404SX import A1 out/wsp-probe-48/sound48.wav \
       B1 out/wsp-probe-48/sound48.wav
   ```
3. Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` to the card's `/404NEXT/`, replacing the browser's
   file.

## Steps

1. [ ] Turn the volume down to a comfortable level, or unplug the outputs: some effects get loud with the knobs
   fully right.
2. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off. Make sure **bank A** is
   chosen (its button lit) and no effect button is lit.
3. [ ] Turn **CTRL 1, CTRL 2 and CTRL 3 fully right**.
4. [ ] Hold FUNC, press SUB PAD, and let go of both. After three seconds the unit runs by itself: effect buttons
   light, the display shows 1.07's own resample texts (`LEU`, `---`, `rEC`) and the BPM, the pads play. Don't touch
   anything. After about three and a half minutes the display shows `End`. `E` and a number instead: note it. The
   unit stops responding: note the display and switch off.
5. [ ] Wait ten seconds (1.07 saves the pads' settings), press CANCEL, then switch off.
6. [ ] Plug the card into the computer and tell me the display at step 4. I copy `PROBE.OUT` and the resampled pads
   into `out/wsp-probe-48/`, put the browser back, delete the probe's files, and put your samples back from the
   backup if you want them.

`PROBE.OUT` holds core 1's working RAM after each effect is chosen (1.07's parameters for it), so it stays out of
git, as do the pads.

## The emulator's side

The same session, with the same build and the same card, on the core model:

```
WSP_PROBE_PADS=out/wsp-probe-48/emu cargo test --release -p four0four-next-machine --test wsp_probe \
    -- --ignored session_48
```

It writes the resampled pads as `out/wsp-probe-48/emu/A2.WAV` and so on. The unit's pads, exported the same way:

```
for p in A2 A3 A4 A5 A6 A7 A8 A9 A10 A11 A12 B2 B3 B4 B5; do
    four0four-next-emu pads /run/media/jerome/SP-404SX export $p out/wsp-probe-48/chip/$p.WAV
done
python3 scripts/compare-resamples.py out/wsp-probe-48/chip out/wsp-probe-48/emu
```

## Why the sequence is as it is

- The probe's KEY calls 1.07's key-scan report (the function the 1 ms key scan calls with a button and whether it
  is down), so 1.07 queues the press as a real one, held-button state included. In a session with KEYs the probe
  gives the Play page back to 1.07 (its events and its display) and runs its records from the UI task's knob scan,
  every 10 ms: 1.07 pauses the 100 ms tick that runs other sessions while it resamples.
- 1.07 ignores the effect buttons while no pad holds a sample: the test sound goes on A1 and B1 before power-on.
- After a resample 1.07 switches the effect off. In the emulator, the next effect chosen right after was switched off
  again when its resample's recording started; playing the source pad once after each resample avoids that, and
  every effect stays on through its own resample (its LED lit while it records).
- Bank B's four effects resample B1, as the pads play the bank shown.
- Resampling: RESAMPLE, REC, the destination pad, REC, then the source pad starts the recording, and REC 6 s later
  stops it, as in `tests/scripts/resample-records-a-pad.toml`.
- MFX 13 to 24 are chosen with FX 5 held as well as MFX, as for the coverage of the 29 effects.
