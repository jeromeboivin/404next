# WSP probe, session 13 on the SP-404A

The thirteenth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 12's results (`docs/hardware/wsp.md`, "On the chip: probe session 12"), in the shapes 1.07's programs use.
It looks for the step that fills the register a store with bits 12–10 = 3 writes, and for how format 11's skip
follows the word in the ring and its own address. It takes a few seconds. Nothing is flashed: the probe is the
same file as in sessions 1 to 12, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-13/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-13/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-13/card/404NEXT
  python3 scripts/wsp-probe.py session13 -o out/wsp-probe-13/session13.txt \
      --asm out/wsp-probe-13/card/404NEXT/PROBE.IN
  cp out/wsp-probe-13/build/probe/BROWSER.BIN out/wsp-probe-13/card/404NEXT/BROWSER.BIN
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
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-13/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 36), so it stays out of git.

## What each part asks

Core 1's program is cleared for all of it, and before every fill. Words written twelve times, so each lands in both
banks: 0x2F0 = 0x40000000, 0x2F1 = 0x10000000, 0x2F3 = 0xC0000000, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000. "The
base" loads 0x2F5 and, bit 15 set, writes 0x30000000. "A copy" is a step with bits 6–4 = 7 and bit 15 clear: it
moves the result into the second register (session 12). Stores at 0x300 and above are at fixed addresses, filled
with a marker in both banks first. Field values from 1.07 as approved on 2026-12-15.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back | Did they land as planned? |
| 3–15 | The base, then nothing, a copy, two copies, bits 6–4 = 6 (with and without bit 15, after a copy), format 01, 10 or 11 in 1.07's shapes, or first halfword 0x0400, 0x1000 or 0x2000; then a store with bits 12–10 = 3 at 0x300 and one with 2 into the ring | Which step fills the third register? |
| 16–27 | The ring filled with 0, 1, −1, 0x40000000, 0xC0000000 or 0x7FFFFFFF; the base, format 11 0xC000 at 0x028 (16–21) or 0x188 (22–27), ten stores after | Which words make format 11 skip, and how far? |
| 28–35 | The ring all 0; the base, format 11 0xC000 at 0x008, 0x018, 0x028, 0x038, 0x048, 0x088, 0x108 or 0x188, twenty stores after | How does the skip follow the address? |
| 36 | Core 1 put back, and read back | Did the restore work? |
