# WSP probe, session 28 on the SP-404A

The twenty-eighth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the sixth
for the [WSP run milestone](wsp-run-milestone.md). On the core model, 1.07's Isolator removes each band as its knob
says, but sits 13.8 dB (left) and 3.9 dB (right) above its input at 12 o'clock. It leans on three step forms no
session has measured: bits 6–4 = 1 with an addend, bits 1–0 = 3 with bit 15, and bits 1–0 = 1 with bit 15 at scale
×4 with a register write (step 7 of the milestone). It takes about ten seconds. Nothing is flashed: the probe is the
same file as in sessions 1 to 27, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-28/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-28/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-28/card/404NEXT
  python3 scripts/wsp-probe.py session28 -o out/wsp-probe-28/session28.txt \
      --asm out/wsp-probe-28/card/404NEXT/PROBE.IN
  cp out/wsp-probe-28/build/probe/BROWSER.BIN out/wsp-probe-28/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to ` 7`) for about ten seconds,
   then `End`. `E` and a number instead: note it; the results up to there are still written. The same number for
   more than twenty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-28/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 7), so it stays out of git.

## What each part asks

Words written eight times each: C sources 0x2F3 = 0x10001000, 0x2F4 = 0x20000800, 0x2F6 = 0x1000C000 (top halves
0.125, 0.25, 0.125; low halves 1/16, 1/32, 0.75); R 0x2F1 = 0x40000000, B 0x2F2 = 0x04000000, X 0x2F5 = 0x60000000.
Each part sets X = 0x60000000, the result 0x30000000, the second register 0x10000000, the third 0x08000000, then C
from its word, R and B, and stores each result in its own word from 0x300 (the text file names them). Read twice.

| MARK | Steps | Question |
|---|---|---|
| 1, 2 | Core 1 cleared; the words written and read back | Did they land as planned? |
| 3–5 | Bits 1–0 = 1 with X at scale ×4, with and without bit 15; 3 with bit 15 (coefficients 0.5, 0.25, 0 at ×4; X and second-register inputs) and without; two steps shaped like Isolator's (1 with bit 15, ×4, writing the result to the second register, with a kind 5; 3 with bit 15, ×4, writing the third, with a kind 2 store) | What does bit 15 do to 3? Does 1 with bit 15 keep taking C's low half at ×4 and with a register write? Which result does the write take? |
| 6 | Bits 6–4 = 1 with an addend (X, B, R, the second register; X subtracted; none), and with bit 12 (X, the third register), each from the second register 0x10000000 | Is A the register being written, or 0? |
| 7 | Core 1 put back, and read back | Did the restore work? |
