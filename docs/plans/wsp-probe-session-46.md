# WSP probe, session 46 on the SP-404A

The forty-sixth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the
twenty-fourth for the [WSP run milestone](wsp-run-milestone.md) (step 24). Six of 1.07's MFX still make the core model
guess (`wsp.md`, "1.07's 29 effects on the core model"). This session measures three of those guesses, which MFX 2,
16 and 19 meet:

1. **C's low half with other inputs.** Bits 1–0 = 1 with bit 15 multiply by C's low half, but session 27 saw it only
   with the X input. MFX 2 TAPE ECHO uses it with the second register's (0x0079).
2. **Bits 1–0 = 2, the second register's input, no bit 15.** Session 27 found it gave 0x01000000 whatever C held,
   which nothing explained. MFX 16 VINYL SIM uses it (0x006A). Here the third register, B, C and the coefficient
   each change.
3. **A condition two steps after a write to the third register.** Format 10 tests the last register write (session
   35, one case); MFX 16 and 19 test a condition right after writing the third register, with the second register
   of the other sign (0x8100 with codes 9 and 10; 0x9060 with code 8 and 0x90E0 with code 9).

It takes a few seconds. **No effect on, nothing playing, outputs unplugged.** Core 0 is only read. Nothing is flashed:
the probe is the same file as in sessions 44 and 45, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-46/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-46/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-46/card/404NEXT
  python3 scripts/wsp-probe.py session46 -o out/wsp-probe-46/session46.txt \
      --asm out/wsp-probe-46/card/404NEXT/PROBE.IN
  cp out/wsp-probe-46/build/probe/BROWSER.BIN out/wsp-probe-46/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off, every effect off, and don't
   play a pad.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. It counts to `16`, then shows `End`.
   Don't touch anything meanwhile. `E` and a number instead: note it; the results up to there are still written.
   The same number for more than thirty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press one effect button to switch it on, then off ([the
   picture](wsp-probe-effect-buttons.png)). Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-46/`, put the browser
   back and delete the probe's files. Tell me the display at step 4.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 16), so it stays out of git.

## What each part asks

Each part sets X = 0x60000000, the result X × 0.5 (0x30000000), the third register and the second register (each
the coefficient << 16, by 0x1060 and 0x0060), C, R = 0x40000000 and B, then runs the steps under test and stores
what they leave from 0x260 up. Unless a part says otherwise: the third 0x08000000, the second 0x10000000, C =
0x1000C000 (top half 0.125, low half 0.75) and B = 0x04000000.

| MARK | The steps | The model's answer |
|---|---|---|
| 1 | The words set and read back | as written |
| 2 | Bits 1–0 = 1 with bit 15: the result, R, second-register and X inputs (0x000D, 0x0005, 0x0009, 0x0001), then 0x0079; the results, then the second and the third | 0x24000000, 0x30000000, 0x0C000000, 0x48000000, 0x0C000000; 0x00009000, 0x08000000 |
| 3 | The same with C = 0x60002000 (low half 0.125) | 0x06000000, 0x08000000, 0x02000000, 0x0C000000, 0x02000000; 0x00001800, 0x08000000 |
| 4 | 0x000A, no bit 15, coefficient 0, then 0x2000; then 0x006A with 0x2000; the results, then the second and the third | 0xF9000000, 0xF9000000, 0xF9000000; 0x20000000, 0x08000000 |
| 5 | The same with the third 0x20000000 | 0xE4000000 three times; 0x20000000, 0x20000000 |
| 6 | The same with B = 0x10000000 | as 4 |
| 7 | The same with C = 0x20000000 (V 0.25, low half 0) | 0xFA000000 three times; 0x20000000, 0x08000000 |
| 8 | Format 10 0x8100 (the second = X), code 9 (negative); the second +, the third written − (0x90000000); the second, the third | 0x60000000, 0x90000000 |
| 9 | The same, the second − (0xA0000000), the third written + (0x08000000) | 0xA0000000, 0x08000000 |
| 10 | 0x8100, code 10 (positive); the second +, the third − | 0x10000000, 0x90000000 |
| 11 | The same, the second −, the third + | 0x60000000, 0x08000000 |
| 12 | 0x9060 (the third = 0x12340000), code 8 (not negative); the second +, the third − | 0x10000000, 0x90000000 |
| 13 | The same, the second −, the third + | 0xA0000000, 0x12340000 |
| 14 | 0x90E0 (the third = −0x12340000), code 9; the second +, the third − | 0x10000000, 0xEDCC0000 |
| 15 | The same, the second −, the third + | 0xA0000000, 0x08000000 |
| 16 | Core 1 put back | 1.07's program, as before MARK 1 |

The model's answers are also in `out/wsp-probe-46/model-prediction.txt`. Every part meets a guess on the model.

- Marks 2 and 3: the model multiplies every input by C's low half, as session 27 found for X. If the result, R or
  second-register input reads × V instead (0.125 and 0.75: 0x06000000, 0x08000000, 0x02000000 in mark 2), only X
  takes the low half.
- Marks 4–7: the model takes the third register × (V − 1.0), as B is taken with the X input. Session 27's answer,
  0x01000000, is expected in mark 4's first word; which of the third register, B, C and the coefficient moves it
  tells what this product takes.
- Marks 8–15: the model tests the last write, the third register. If the second register's sign decides instead,
  every one of these reads the other way.
