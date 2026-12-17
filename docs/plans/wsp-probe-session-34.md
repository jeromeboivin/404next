# WSP probe, session 34 on the SP-404A

The thirty-fourth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the eleventh
for the [WSP run milestone](wsp-run-milestone.md) (step 11). On the model, Voice Trans's formant doesn't move: a
counter in its program saturates within 43 samples, the length built from it stops growing, and the read phases
stay at 0. Session 33 showed the steps involved work on the chip as on the model. This session lets 1.07's own
Voice Trans run on the chip and copies those words out each sample, to see whether they saturate there too. It
takes about four seconds. **This time VOICE TRANS is on.** Nothing is flashed: the probe is the same file as in
sessions 1 to 33, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-34/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-34/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-34/card/404NEXT
  python3 scripts/wsp-probe.py session34 -o out/wsp-probe-34/session34.txt \
      --asm out/wsp-probe-34/card/404NEXT/PROBE.IN
  cp out/wsp-probe-34/build/probe/BROWSER.BIN out/wsp-probe-34/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off. Press **VOICE TRANS** (the
   second effect button, [the picture](wsp-probe-effect-buttons.png)): it lights. Turn **CTRL 1 (FORMANT) fully
   left**, **CTRL 2 (EFFECT LEVEL) fully right** and **CTRL 3 (DIRECT LEVEL) fully left**.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. It counts to ` 6`, then shows `End`. Don't
   touch anything meanwhile. `E` and a number instead: note it; the results up to there are still written. The same
   number for more than thirty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press VOICE TRANS to switch it off, then on and off again. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-34/`, put the browser
   back and delete the probe's files. Tell me the display at step 4.

`PROBE.OUT` holds 1.07's program and working RAM read back from the chip (MARK 1, 2 and 6), so it stays out of git.

## What each part asks

1.07's program is left as it is but for its last step (1073, the end), which moves to 1105; our own steps fill
1073–1104 and, at the end of each pass, copy eight ring words to 0x2E0–0x2E7: the counter as stored this sample
(0x04F) and last sample (0x050), the length this sample (0x052) and last (0x053), the two read phases (0x056,
0x058), the word step 285 latches (0x073), and what step 262 stores (0x04B). The model's answer
(`out/wsp-probe-34/model-prediction.txt`): 0x7FFFFFFE, 0x7FFFFFFE, 0x7FFFFFFE, 0x7FFFFFFE, 0, 0, 0x1FFFFFFE, 0, the
same at every read (the copy steps take one off a saturated word).

| MARK | Steps | Question |
|---|---|---|
| 1 | Nothing written: working RAM, the ports, 0x2E0–0x2E7, steps 1060–1109 | Voice Trans as 1.07 runs it on the chip: does its program end at step 1073, as in the emulator? |
| 2 | Our copy steps written, last to first, then the end at 1105; steps 1060–1109 read back | Did they land? |
| 3–5 | 0x2E0–0x2E7 and the ports 0x308–0x30F read every 50 ms for 3 s | Does the counter saturate, as on the model, or move? Do the length and the phases move? |
| 6 | Core 1 put back, and read back | Did the restore work? |
