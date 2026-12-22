# WSP probe, session 17 on the SP-404A

The seventeenth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 16's results (`docs/hardware/wsp.md`, "On the chip: probe session 16"). It looks for which of format 11's
bits pick which test, whether it tests the result or the held word, what each of the address's low four bits
tests, and which kind of step writes the third register. It takes about half a minute. Nothing is flashed: the
probe is the same file as in sessions 1 to 16, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-17/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-17/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-17/card/404NEXT
  python3 scripts/wsp-probe.py session17 -o out/wsp-probe-17/session17.txt \
      --asm out/wsp-probe-17/card/404NEXT/PROBE.IN
  cp out/wsp-probe-17/build/probe/BROWSER.BIN out/wsp-probe-17/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `23`) for about half a minute,
   then `End`. `E` and a number instead: note it; the results up to there are still written. The same number for
   more than twenty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-17/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 23), so it stays out of git.

## What each part asks

Core 1's program is cleared for all of it, and before every fill (all 64 steps the longest program uses). Words
written twelve times each, so each lands in both banks: 0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F4 = 0, 0x2F5 =
0x60000000. A block is format 11 (distance 2), a store, and a store its jump skips; the blocks of one program are
tested on the same samples. Stores at 0x300 and above are at fixed addresses, filled with a marker in both banks
first. Field values from 1.07 as approved on 2026-12-15.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back | Did they land as planned? |
| 3–7 | Fourteen blocks (0xC000, 0xE000, 0xC800, 0xC100, 0xC040, 0xC020, 0xE960, each at 0x028 and 0x029) after a held word and result that are both positive, both 0, both negative, positive and 0, negative and positive | Which bit picks which test, and is it the result or the held word? |
| 8–13 | Sixteen blocks of 0xC020 (8–10) or 0xE960 (11–13) at 0x020–0x02F, after a positive, zero and negative result | What does each of the address's low four bits test? |
| 14–22 | The base, nothing or a step of kind 0, 5, 6 or 7 at 0x2F0 (bit 15 clear and set), then stores with bits 12–10 = 3, 2 and 1 | Which kind writes the third register? |
| 23 | Core 1 put back, and read back | Did the restore work? |
