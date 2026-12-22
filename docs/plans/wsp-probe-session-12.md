# WSP probe, session 12 on the SP-404A

The twelfth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 11's results (`docs/hardware/wsp.md`, "On the chip: probe session 11"), in the shapes 1.07's programs use.
It looks for the sum of a chain of products in the stores with bits 12–10 = 2 and 3, for what sets how many steps
format 11 skips, and for whether K is what format 10 reads. It takes a few seconds. Nothing is flashed: the probe
is the same file as in sessions 1 to 11, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-12/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-12/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-12/card/404NEXT
  python3 scripts/wsp-probe.py session12 -o out/wsp-probe-12/session12.txt \
      --asm out/wsp-probe-12/card/404NEXT/PROBE.IN
  cp out/wsp-probe-12/build/probe/BROWSER.BIN out/wsp-probe-12/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `36`) for a few seconds, then
   `End`. `E` and a number instead: note it; the results up to there are still written. Nothing after ten
   seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-12/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 36), so it stays out of git.

## What each part asks

Core 1's program is cleared for all of it, and before every fill. Words written twelve times, so each lands in both
banks: 0x2F0 = 0x40000000, 0x2F1 = 0x10000000, 0x2F3 = 0xC0000000, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000. "The
base" loads 0x2F5 and, bit 15 set, writes 0x30000000. "A product" is a step reading 0x2F0 without loading, bit 15
set: the held 0x60000000 × its coefficient. "The K step" writes 0x1000 × K. Stores at 0x300 and above are at fixed
addresses, filled with a marker in both banks first. Field values from 1.07 as approved on 2026-12-15.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back | Did they land as planned? |
| 3–14 | The base, then none, one or two products with bits 6–4 = 7 (also with bit 15 clear, and with the base's bits 6–4 = 7), then a store with bits 12–10 = 2 (3–8) or 3 (9–14), into the ring or at 0x300 | Is the sum (0x30000000, 0x3C000000, 0x42000000) what these stores write? |
| 15–25 | The base, format 11 in 1.07's shapes and between them one field at a time (first halfword, address, coefficient, bit 15), then ten stores at 0x300–0x309; the ring holding 0 (or 0x40000000 in 24 and 25) | What sets how many steps format 11 skips, and does the ring word matter? |
| 26–35 | The K step before and after; between them, the base, format 10 as 1.07 writes it (alone, or two in a row), the K step, the store | Is K what format 10 reads from the delay memory? |
| 36 | Core 1 put back, and read back | Did the restore work? |
