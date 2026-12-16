# WSP probe, session 6 on the SP-404A

The sixth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 5's results (`docs/hardware/wsp.md`, "On the chip: probe session 5"). It finds what the first halfword's
bits 13–0 do to a product, what format 01 computes with bit 15 clear, what sets the registers the stores with bits
12–10 = 2 and 3 write, and how the CPU's side of the two banks follows the chip's. It takes a few seconds. Nothing
is flashed: the probe is the same file as in sessions 1 to 5, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-6/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-6/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-6/card/404NEXT
  python3 scripts/wsp-probe.py session6 -o out/wsp-probe-6/session6.txt \
      --asm out/wsp-probe-6/card/404NEXT/PROBE.IN
  cp out/wsp-probe-6/build/probe/BROWSER.BIN out/wsp-probe-6/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `34`) for a few seconds, then
   `End`. `E` and a number instead: note it; the results up to there are still written. Nothing after ten
   seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-6/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 34), so it stays out of git.

## What each part asks

Core 1's program is cleared for all of it. The reads take words above 0x1FF, written twelve times so each lands in
both banks: 0x2F0 = 0x40000000, 0x2F1 = 0x10000000, 0x2F3 = 0x20000000, 0x2F4 = 0xC0000000, 0x2F5 = 0x60000000;
0x2F8 = 0x7F000000 in both banks, then 0x13572468 once, in one. "A load" is a step with bits 12–10 = 4 and bit 15
clear, which multiplies the word it loads at once (session 5). "The reset" is a load of 0x2F5 × 0.5: after it the
product is 0x30000000. The store is bits 12–10 = 1 at 0x100, in the ring, filled with a marker before each test.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back twelve times | Did they land as planned? |
| 3, 4 | The reset, then the store; the reset, a load of 0x2F0 × 0.5, then the store | The two products alone: 0x30000000 and 0x20000000 |
| 5–18 | The same, with one of the load's first-halfword bits 0 to 13 set | Which bits add the product to the last (0x50000000), subtract it (0x10000000), negate it, or keep the old one? |
| 19–25 | The reset, then format 01 with bit 15 clear: 0x2F0 and 0x2F1 of kinds 4/4, swapped, 4/0, 0/4, 0/0; 0x2F3 and 0x2F4; scale 1 | Which word is stored: the second as it is (0x10000000), the first × 0.5 (0x20000000), a sum, or a product of the two? |
| 26–31 | The reset, then format 01 (bit 15 clear, then set) or format 10, then the store with bits 12–10 = 2 or 3 | Do these steps set the registers those stores write? |
| 32 | 200 CPU reads of 0x2F8 with core 1 idle | How often the CPU's side changes bank on its own |
| 33 | 200 CPU reads of 0x2F8 while the chip loads it and stores it each sample | The CPU's side against the chip's, which alternates every ring word |
| 34 | Core 1 put back, and read back | Did the restore work? |
