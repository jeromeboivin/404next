# WSP probe, session 11 on the SP-404A

The eleventh run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
how 1.07's own programs use the fields (`docs/hardware/wsp.md`, "How 1.07's programs use the fields"). It tests
the shapes 1.07 writes: first-halfword bits 6–4 = 7 after a known result (does it add?), format 10 and format 11
as 1.07 writes them, and the boot programs' last step placed early. It takes a few seconds. Nothing is flashed:
the probe is the same file as in sessions 1 to 10, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-11/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-11/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-11/card/404NEXT
  python3 scripts/wsp-probe.py session11 -o out/wsp-probe-11/session11.txt \
      --asm out/wsp-probe-11/card/404NEXT/PROBE.IN
  cp out/wsp-probe-11/build/probe/BROWSER.BIN out/wsp-probe-11/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `33`) for a few seconds, then
   `End`. `E` and a number instead: note it; the results up to there are still written. Nothing after ten
   seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-11/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 33), so it stays out of git.

## What each part asks

Core 1's program is cleared for all of it, and before every fill. Words written twelve times, so each lands in both
banks: 0x2F0 = 0x40000000, 0x2F1 = 0x10000000, 0x2F3 = 0xC0000000, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000. "The
base" loads 0x2F5 and, bit 15 set, writes 0x30000000. "A product" is a step reading 0x2F0 without loading, bit 15
set: the held 0x60000000 × its coefficient. "The K step" writes 0x1000 × K. Stores at 0x300 and above are at fixed
addresses, filled with a marker in both banks first. The shapes from 1.07's programs were approved for the repo on
2026-12-15.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back | Did they land as planned? |
| 3 | The K step as the session starts | K this session (−1.75 in sessions 9 and 10) |
| 4–17 | The base, then products with first-halfword bits 6–4 = 7: alone (0x3C000000 if it adds), in chains of two and three (0x42000000, 0x45000000), with bit 15 clear, with bits 10, 12 and 8, with coefficients −1 and 0x7FFF, bits 6–4 = 6, with bits 3–0 = 4 (0x0474 too) and 8; and a load with bits 6–4 = 7 alone | Does bits 6–4 = 7 add the product to the result, and does the sum carry from one sample to the next? |
| 18–24 | The base, format 10 as 1.07 writes it (0x8060 at 0x006, 0x008 or 0x009 with 0x7FFF or 0; 0x80E0 at 0x009), the held-value step, the store at 0x300; the ring searched | What does format 10 load, and does it write anywhere? |
| 25 | The K step again | Did format 10 change K? |
| 26–28 | The base, a store, then an empty step, the boot programs' last step, or that and an empty step, then stores after it, far after (750–755) and at the end | Does the last step end the pass? |
| 29–32 | The base, then an empty step or format 11 as 1.07 writes it (0xC000 at 0x028, 0xC160 at 0x188, 0xE960 at 0x028), then four stores | What does format 11 do in 1.07's shapes? |
| 33 | Core 1 put back, and read back | Did the restore work? |
