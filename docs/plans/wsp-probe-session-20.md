# WSP probe, session 20 on the SP-404A

The twentieth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 19's results (`docs/hardware/wsp.md`, "On the chip: probe session 19"). It looks for whether 0xE960 writes
the second register less X, with a carry, over a grid of both; what format 11's bits 13, 11 and 8 make in each
combination; and whether its arithmetic sees the register one step late. It takes about half a minute. Nothing is
flashed: the probe is the same file as in sessions 1 to 19, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-20/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-20/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-20/card/404NEXT
  python3 scripts/wsp-probe.py session20 -o out/wsp-probe-20/session20.txt \
      --asm out/wsp-probe-20/card/404NEXT/PROBE.IN
  cp out/wsp-probe-20/build/probe/BROWSER.BIN out/wsp-probe-20/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `16`) for about half a minute,
   then `End`. `E` and a number instead: note it; the results up to there are still written. The same number for
   more than twenty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-20/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 16), so it stays out of git.

## What each part asks

Core 1's program is cleared (64 steps) before every fill. Words written twelve times each, so each lands in both
banks: 0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F4 = 0, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000. Each program
holds two or three cases: X loaded (bit 15 clear), the second register set (bits 6–4 = 6: the coefficient << 16),
a plain step, the writer (a format 11 at 0x000: code 0, distance 0), a plain step, then blocks of 0xC000 at codes
2 (= 0), 8 (≥ 0), A (> 0) and 4 (the carry?), each a format 11, a store and a store its jump skips. Stores are
filled with a marker five times first. Field values from 1.07 as approved on 2026-12-15.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back | Did they land as planned? |
| 3–6 | 0xE960 after the register 0x70000000, 0x20000000, 0 or 0xE0000000 (one per mark) and X 0x60000000, 0 and 0xC0000000 | Is it the register less X, and is code 4 its carry? |
| 7–14 | 0xE000, 0xC800, 0xC100, 0xE800, 0xE100, 0xC900, 0xE900 and 0xE960, each after (register, X) = (0x20000000, 0x60000000), (0x70000000, 0xC0000000), (0, 0x60000000) | What does each combination of bits 13, 11 and 8 compute? |
| 15 | 0xE960 with X 0, the register 0x70000000 with a step before the writer, then 0xE0000000 without | Does the arithmetic see the register one step late too? |
| 16 | Core 1 put back, and read back | Did the restore work? |
