# WSP probe, session 4 on the SP-404A

The fourth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 3's results (`docs/hardware/wsp.md`, "On the chip: probe session 3"). It looks for what sets the value a
store writes, which way the ring turns, how often the two banks of 0x200–0x37F swap, and which bank the chip
itself writes. It takes a few seconds. Nothing is flashed: the probe is the same file as in sessions 1 to 3, run by
the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-4/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-4/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-4/card/404NEXT
  python3 scripts/wsp-probe.py session4 -o out/wsp-probe-4/session4.txt \
      --asm out/wsp-probe-4/card/404NEXT/PROBE.IN
  cp out/wsp-probe-4/build/probe/BROWSER.BIN out/wsp-probe-4/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `29`) for a few seconds, then
   `End`. `E` and a number instead: note it; the results up to there are still written. Nothing after ten
   seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-4/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 29), so it stays out of git.

## What each part asks

Core 1's program is cleared for all of it. The read steps take words above 0x1FF, which the ring doesn't write and
whose address doesn't move: 0x2F0 = 0x40000000, 0x2F1 = 0x20000000, 0x2F2 = 0x10000000, 0x2F3 = 0xC0000000 and
0x300 = 0x77777777, each written twelve times with pauses so that it lands in both banks; 0x2F8 = 0x13572468,
written once, in one bank. The store is bits 12–10 = 1 at address 0x100 (in the ring). The ring 0x000–0x1FF is
filled with a marker (0x005A5A00) before each test, and what differs from it 100 ms later is kept.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back twelve times | Did they land in both banks (and 0x2F8 in one)? |
| 3, 22 | The store alone, first and last | What does it write now, with nothing before it? |
| 4–17 | A read of one of the words, then the store: bits 12–10 = 0, 4, 5, 6, 7; without bit 15; coefficients 0x2000 and 0x7FFF; the other words; scales 1 and 3; formats 11 and 10 | Does the store write what the read computed (the word × the coefficient, at the scale)? Which kinds of read load it? |
| 18 | Two reads, then the store | Do reads add up (an accumulator)? |
| 19, 20 | A read, then the stores with bits 12–10 = 2 and 3 | What do the other two kinds of store write, from a known value? |
| 21 | A read of 0x2F8 (one bank), then the store | Does the chip see the banks in turn: do the stored words alternate? |
| 23–25 | The store, the ring read while it grows, then read again | Which end of the run grew: which way does the ring turn? |
| 26, 27 | 100 reads of 0x2F8 while the store runs, then the ring read | How many bank swaps per ring word, that is per sample? |
| 28 | The store at the fixed address 0x300, read 20 times | Does the chip write one bank or both? |
| 29 | Core 1 put back, and read back | Did the restore work? |
