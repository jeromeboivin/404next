# WSP probe, session 27 on the SP-404A

The twenty-seventh run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the fifth
for the [WSP run milestone](wsp-run-milestone.md). Session 26 found that bits 1–0 = 1 with the X input take C's low
half, where sessions 23 and 25 fit its top half with other inputs and with bits 1–0 = 2. 1.07's Filter+Drive uses
bits 1–0 = 1 only with the R and second-register inputs (20 steps a sample), and bits 1–0 = 2 with bit 15 and a
coefficient in 11, so these are the model's last two guesses on its path. It takes about ten seconds. Nothing is
flashed: the probe is the same file as in sessions 1 to 26, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-27/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-27/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-27/card/404NEXT
  python3 scripts/wsp-probe.py session27 -o out/wsp-probe-27/session27.txt \
      --asm out/wsp-probe-27/card/404NEXT/PROBE.IN
  cp out/wsp-probe-27/build/probe/BROWSER.BIN out/wsp-probe-27/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to ` 8`) for about ten seconds,
   then `End`. `E` and a number instead: note it; the results up to there are still written. The same number for
   more than twenty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-27/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 8), so it stays out of git.

## What each part asks

Words written eight times each: C sources 0x2F0 = 0, 0x2F3 = 0x1000C000, 0x2F4 = 0x60002000, 0x2F6 = 0xC0004000
(top halves 0.125, 0.75, −0.5; low halves 0xC000, 0x2000, 0x4000, so the two halves and their signs give different
products); R 0x2F1 = 0x40000000, B 0x2F2 = 0x04000000, X 0x2F5 = 0x60000000.

Each part sets X = 0x60000000, the result 0x30000000, the second register 0x10000000, the third 0x08000000, then C
from its word, R and B, and runs twelve steps, each product stored in its own word from 0x300 (the text file names
them): bits 1–0 = 1 with the result, X, R and second-register inputs, and with X, bit 15 and coefficient 0.5;
bits 1–0 = 2 with X and the second register, without bit 15 and with it (coefficients 0.5, 0.25); bits 1–0 = 3 with
the second register and X. Then the second and third registers, X, R and B. Read twice.

| MARK | C | Question |
|---|---|---|
| 1, 2 | Core 1 cleared; the words written and read back | Did they land as planned? |
| 3–5 | 0x1000C000, 0x60002000, 0xC0004000 | Which half of C, signed or not, each mode and input takes; what bit 15 does to bits 1–0 = 2 |
| 6 | 0 | The same with C empty: what's left is the part that doesn't come from C |
| 7 | 0x1000C000 from the ring (filled with it) | Does C from the ring act as C from 0x2F3? |
| 8 | Core 1 put back, and read back | Did the restore work? |
