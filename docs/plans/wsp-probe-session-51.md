# WSP probe, session 51 on the SP-404A

The fifty-first run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the thirtieth
for the [WSP run milestone](wsp-run-milestone.md) (step 30). Session 50's recordings showed that bits 10–8 = 6 and 7
add a register's magnitude (`wsp.md`, A register's magnitude). The model now relies on that rule several times a
sample, but no single step with a negative register has been measured. COMP is still 2 dB louder than on the chip.
This session measures both, in three parts:

1. **COMP's curve.** The probe chooses MFX 12 COMP, turns the knobs fully right as in session 50, and resamples pad
   A1 onto A2. A1 holds a staircase, a 440 Hz tone at −60 to 0 dBFS in 6 dB steps (0.4 s each, 0.2 s of silence
   between), then 0, −12 and −24 dBFS with no gap. That gives COMP's static curve, its attack after each gap and its
   release after each step down, to set against the model's. In the emulator the knee is near −52 dBFS.
2. **The magnitude.** Core 1's program is cleared. The probe then runs single steps in an observer, as in session 42,
   with the second register at 0xD0000000 and the third at 0xF4000000: bits 10–8 = 4 to 7 alone, after the result,
   taken from it (bit 11), into the third register (bit 12), after the negated result (bit 7), with 0x80000000, in
   format 01, and with a product written.
3. **The forms COMP's detector and gain use**, each run with the signs of its inputs changed: 0x0009, 0x0079,
   0x1470, 0x000A (× −1.0, 0x80000000 too), 0x007A, 0x007B, 0x000C at ×4, 0x00F2, 0x00F1 and 0x0100. Also a store
   into the ring loaded into C and used by the very next step, with and without a plain step between, and format
   11's jump (0xC002, condition 9) on a sign written one to three steps before.

Parts 2 and 3 use our own steps and words. The probe puts core 1 back at the end. Your part is to open the probe and
wait about a minute. The unit plays the staircase through its outputs while it resamples.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-51/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-51/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-51/card/404NEXT
  python3 scripts/wsp-probe.py session51 -o out/wsp-probe-51/session51.txt \
      --asm out/wsp-probe-51/card/404NEXT/PROBE.IN
  python3 scripts/wsp-probe.py sound51 -o out/wsp-probe-51/sound51.wav
  cp out/wsp-probe-51/build/probe/BROWSER.BIN out/wsp-probe-51/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## The card (I do this, with the card plugged in)

1. Session 50's resamples are already copied to `out/wsp-probe-50/chip`, and your own samples to
   `out/wsp-probe-48/card-backup/SMPL`.
2. Empty bank A and put the staircase on A1:
   ```
   four0four-next-emu pads /run/media/jerome/SP-404SX clear A
   four0four-next-emu pads /run/media/jerome/SP-404SX import A1 out/wsp-probe-51/sound51.wav
   ```
3. Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` to the card's `/404NEXT/`, replacing the browser's
   file.

## Steps

1. [ ] Turn the volume down, or unplug the outputs: COMP with the knobs fully right is loud.
2. [ ] Put the card in, switch on, and wait for the Play page: the display shows `---` (no pad chosen yet).
   Pressing A1 shows `120`, its tempo; with the volume down it sounds silent for its first 3 s (−60 dBFS).
   Leave EXT SOURCE off. Make sure **bank A** is
   chosen (its button lit) and no effect button is lit.
3. [ ] Turn **CTRL 1, CTRL 2 and CTRL 3 fully right**.
4. [ ] Hold FUNC, press SUB PAD, and let go of both. After three seconds the unit runs by itself: the MFX button
   lights, the pad plays and is resampled. After that, nothing visible happens for about half a minute while the
   single steps run. Don't touch anything, the knobs included. When the display shows `End`, the session is done. If it
   shows `E` and a number instead, note it. If the unit stops responding, note the display and switch off.
5. [ ] Wait ten seconds (1.07 saves the pads' settings), press CANCEL, then switch off.
6. [ ] Plug the card into the computer and tell me what the display showed at step 4. I copy `PROBE.OUT` and pad
   A2 into `out/wsp-probe-51/`, put the browser back and delete the probe's files.

## The emulator's side

The same session runs in the emulator (`session_51_comp_s_staircase_and_single_steps`). It resamples the staircase
through COMP on the core model; the single steps read the emulator's memories, not the model's, so the model's
answers for them come from its unit tests (`wsp_core`). It writes the pad for comparison:

```
WSP_PROBE_PADS=out/wsp-probe-51/emu cargo test --release -p four0four-next-machine --test wsp_probe \
    -- --ignored session_51
four0four-next-emu pads /run/media/jerome/SP-404SX export A2 out/wsp-probe-51/chip/A2.WAV
python3 scripts/compare-resamples.py out/wsp-probe-51/chip out/wsp-probe-51/emu
```

## Why the sequence is as it is

- COMP comes first, while core 1 still holds 1.07's programs. 1.07 switches the effect off after a resample, and
  plays the pad once more as in session 50, so core 1 holds 1.07's start-up program when the probe saves it before
  part 2. In a session with KEYs, the probe puts core 1 back from its background task at the end (session 49).
- The staircase starts 8 dB under the emulator's knee and climbs to 0 dBFS. A gap that stays the same at every
  level points to the output's scale. One that grows with the level points to the ratio or the attack. A knee in
  another place points to the detector.
- Every part uses one program layout: the setup at steps 0–8, the steps under test from 9, the observer from 20.
  The probe writes only the steps that change from one part to the next, so the session fits in 472 records.
- The registers come from words at 0x2F0–0x2FB, written eight times so that both banks hold them. The second and
  third registers come from register writes of a coefficient (bits 6–4 = 6).
- The format 11 parts set the second register to 0x33330000 two steps after the jump. A jump skips that step, so
  the second register stored at the end says whether the jump was taken.
