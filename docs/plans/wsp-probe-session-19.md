# WSP probe, session 19 on the SP-404A

The nineteenth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 18's results (`docs/hardware/wsp.md`, "On the chip: probe session 18"). It looks for how many steps late
format 11 sees the second register, what format 11's bits 13, 11, 8 and 6–4 write there, and what condition codes
4 and 5 test. It takes about half a minute. Nothing is flashed: the probe is the same file as in sessions 1 to 18,
run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-19/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-19/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-19/card/404NEXT
  python3 scripts/wsp-probe.py session19 -o out/wsp-probe-19/session19.txt \
      --asm out/wsp-probe-19/card/404NEXT/PROBE.IN
  cp out/wsp-probe-19/build/probe/BROWSER.BIN out/wsp-probe-19/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `22`) for about half a minute,
   then `End`. `E` and a number instead: note it; the results up to there are still written. The same number for
   more than twenty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-19/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 22), so it stays out of git.

## What each part asks

Core 1's program is cleared (64 steps) before every fill. Words written twelve times each, so each lands in both
banks: 0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F4 = 0, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000. X, the held
word, is set by a load with bit 15 clear from 0x2F5, 0x2F4 or 0x2F3; the second register by a step with bits 6–4
= 6, bit 15 clear and coefficient 0x2000, 0 or 0xE000. A block is 0xC000 (writes nothing) at a condition code,
distance 2, then a store and a store its jump skips; stores are filled with a marker six times first. Field
values from 1.07 as approved on 2026-12-15.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back | Did they land as planned? |
| 3–8 | The second register set negative then positive (3–5) or the other way (6–8), then 0, 1 or 2 plain steps, then blocks at codes 8 (≥ 0) and 9 (< 0) | How many steps late does format 11 see the register? |
| 9–21 | X positive or negative (and 0 for three), the register set positive, then a format 11 at 0x000 (code 0, distance 0) of 0xE000, 0xC800, 0xC100, 0xC030 or 0xE960, a plain step, then blocks at codes 2, 8, 9, A, 4 and 5 | What does each bit write into the register, and what do codes 4 and 5 test? |
| 22 | Core 1 put back, and read back | Did the restore work? |
