# WSP probe, session 5 on the SP-404A

The fifth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 4's results (`docs/hardware/wsp.md`, "On the chip: probe session 4"). It finds which kinds of read load
the value the multiplier holds and what bit 15 does, what formats 01, 10 and 11 compute, what the stores with bits
12–10 = 2 and 3 write, and how often the two banks swap, in ring words. It takes a few seconds. Nothing is flashed:
the probe is the same file as in sessions 1 to 4, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-5/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-5/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-5/card/404NEXT
  python3 scripts/wsp-probe.py session5 -o out/wsp-probe-5/session5.txt \
      --asm out/wsp-probe-5/card/404NEXT/PROBE.IN
  cp out/wsp-probe-5/build/probe/BROWSER.BIN out/wsp-probe-5/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `30`) for a few seconds, then
   `End`. `E` and a number instead: note it; the results up to there are still written. Nothing after ten
   seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-5/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 30), so it stays out of git.

## What each part asks

Core 1's program is cleared for all of it. The reads take words above 0x1FF (fixed addresses, which the ring
doesn't write): 0x2F0 = 0x40000000, 0x2F1 = 0x20000000, 0x2F2 = 0x10000000, 0x2F3 = 0xC0000000, 0x2F4 =
0x08000000, each written twelve times so it lands in both banks; 0x2F8 = 0x7F000000 in both banks, then
0x13572468 once, in one. The store is bits 12–10 = 1 at 0x100, in the ring 0x000–0x1FF, filled with a marker
before each test. "The reset" is a read of 0x2F2 with bits 12–10 = 4, bit 15 and coefficient 0x4000: after it the
multiplier holds 0x10000000 and its product is 0x08000000. Session 4 found that a store writes the held value ×
the coefficient × the scale, saturated.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back twelve times | Did they land as planned? |
| 3, 4 | The store alone; the reset, then the store | The leftover, and the reset's 0x08000000 |
| 5–14 | The reset, then a read of 0x2F0 with bits 12–10 = 0, 4, 5, 6 and 7, each with bit 15 set and clear, then the store | Which kinds load the word? With bit 15 clear, is the word stored as it is (no multiply)? |
| 15–19 | The reset, then format 01 with two operands (0x2F0 and 0x2F1, or 0x2F2 and 0x2F3) of kinds 4/4, 4/0, 0/4, bit 15 set and clear, then the store | A sum, a product of the two words, or one ignored? |
| 20, 21 | The reset, then format 11 reading 0x2F0, coefficients 0x4000 and 0x2000 | Is format 11 format 00 by another name? |
| 22, 23 | The reset, then format 10 reading 0x2F0, third halfword 0x7FFF and 0 | What does format 10 do with its word? |
| 24–27 | The reset (and a read of 0x2F0), then the stores with bits 12–10 = 2 and 3 | Is one of them the previous product? |
| 28, 29 | A read of 0x2F8 (a different word in each bank), then the store | The stored words alternate with the banks: every how many samples? |
| 30 | Core 1 put back, and read back | Did the restore work? |
