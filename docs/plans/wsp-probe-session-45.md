# WSP probe, session 45 on the SP-404A

The forty-fifth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the
twenty-third for the [WSP run milestone](wsp-run-milestone.md) (step 23). Of 1.07's 29 effects, 11 MFX still make
the core model guess (`wsp.md`, "1.07's 29 effects on the core model"), and the most common guess is a format 01 step
with a register write in a form the probe hasn't measured: ten forms, in 29 steps of MFX 1, 11, 14, 15, 16, 18, 19
and 22. This session measures each as session 42 measured core 0's five, with bit 15 clear and scale ×1 as those
steps have them, and operands of the kinds they use. It takes a few seconds. **No effect on, nothing playing,
outputs unplugged.** Core 0 is only read. Nothing is flashed: the probe is the same file as in session 44, run by
the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-45/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-45/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-45/card/404NEXT
  python3 scripts/wsp-probe.py session45 -o out/wsp-probe-45/session45.txt \
      --asm out/wsp-probe-45/card/404NEXT/PROBE.IN
  cp out/wsp-probe-45/build/probe/BROWSER.BIN out/wsp-probe-45/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off, every effect off, and don't
   play a pad.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. It counts to `13`, then shows `End`.
   Don't touch anything meanwhile. `E` and a number instead: note it; the results up to there are still written.
   The same number for more than thirty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press one effect button to switch it on, then off ([the
   picture](wsp-probe-effect-buttons.png)). Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-45/`, put the browser
   back and delete the probe's files. Tell me the display at step 4.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 13), so it stays out of git.

## What each part asks

As in session 42, each part sets X = 0x30000000, the result X × 0.5 (0x18000000), the third register 0x08000000, the
second 0x10000000, C = 0x20000000 (V = 0.25), R = 0x40000000 and B = 0x01234567, runs the step under test (bit 15
clear, scale ×1), and stores the result, the second and the third register at 0x260–0x262; then X at 0x263 and X × V
at 0x264. The area holds 0x4000 at 0x380 (C = 0x40000000) and 0x0800 at 0x381 (B = 0x08000000); 0x2F6 holds
0x04000000, 0x2F4 0x60000000, 0x2F1 0x40000000 and 0x2F7 0x00ABCDEF. Where the step stores the second register in
the ring, the ring is first filled with 0x5A5A5A5A, and its first eight words are read: the store fills every word.

| MARK | The step | The model's answer (result, second, third, X, X × V; the ring) |
|---|---|---|
| 1 | The words set and read back | as written |
| 2 | 0x4071; X from 0x2F6, C from 0x380 | 0x0C000000, 0x18000000, 0x08000000, 0x04000000, 0x02000000 |
| 3 | 0x4100; X from 0x2F6, C from 0x380 | 0x18000000, 0x30000000, 0x08000000, 0x04000000, 0x02000000 |
| 4 | 0x4170; C from 0x2F4, B from 0x381 | 0x18000000, 0x48000000, 0x08000000, 0x30000000, 0x24000000 |
| 5 | 0x4290; X from 0x2F6, the second to the ring | 0x18000000, 0xF1234567, 0x08000000, 0x04000000, 0x01000000; ring 0x10000000 |
| 6 | 0x4470; X from 0x2F6, C from 0x380 | 0x18000000, 0x28000000, 0x08000000, 0x04000000, 0x02000000 |
| 7 | 0x4470; R from 0x2F1, B from 0x381 | 0x18000000, 0x28000000, 0x08000000, 0x30000000, 0x0C000000 |
| 8 | 0x4471; X from 0x2F6, C from 0x380 | 0x0C000000, 0x28000000, 0x08000000, 0x04000000, 0x02000000 |
| 9 | 0x44B0; X from 0x2F6, the second to the ring | 0x18000000, 0xE0000000, 0x08000000, 0x04000000, 0x01000000; ring 0x10000000 |
| 10 | 0x5070; the second to 0x266 and to the ring | 0x18000000, 0x10000000, 0x18000000, 0x30000000, 0x0C000000; 0x266 and the ring 0x10000000 |
| 11 | 0x5570; X from 0x2F6, C from 0x380 | 0x18000000, 0x10000000, 0x20000000, 0x04000000, 0x02000000 |
| 12 | 0x6170; B from 0x2F7, the second to the ring | 0x18000000, 0x48000000, 0x08000000, 0x30000000, 0x0C000000; ring 0x10000000 |
| 13 | Core 1 put back | 1.07's program, as before MARK 1 |

The model's answers are also in `out/wsp-probe-45/model-prediction.txt`. It reads these forms as format 00 reads
their bits, with the registers as they stood before the step (sessions 33 and 42), and counts each as a guess.

- A second register other than the model's shows what bits 13–7 write in format 01 when they differ from the forms
  measured: X, the result, the coefficient's place (format 01 has none: its third halfword is an operand), a sum or a
  difference.
- A third register other than 0x08000000 (marks 2–9, 12) or than the model's in marks 10 and 11 shows bits 12 and 13
  writing it.
- The ring shows what a store of the second register beside the step takes: the second before the step, as session
  42 found for the result, or after.
