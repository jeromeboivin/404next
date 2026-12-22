# WSP probe, session 10 on the SP-404A

The tenth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 9's results (`docs/hardware/wsp.md`, "On the chip: probe session 9"). It finds what in the word at format
11's address makes it skip and how far the skip goes, what zeroed session 8's ring around format 10 at 0x2F0, and
what sets the value K that first-halfword bits 3–0 = 4 multiply the coefficient by. It takes a few seconds.
Nothing is flashed: the probe is the same file as in sessions 1 to 9, run by the 404Next 3.00 on the unit. No line
input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-10/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-10/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-10/card/404NEXT
  python3 scripts/wsp-probe.py session10 -o out/wsp-probe-10/session10.txt \
      --asm out/wsp-probe-10/card/404NEXT/PROBE.IN
  cp out/wsp-probe-10/build/probe/BROWSER.BIN out/wsp-probe-10/card/404NEXT/BROWSER.BIN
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
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-10/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 33), so it stays out of git.

## What each part asks

Core 1's program is cleared for all of it, and before every fill. Words written twelve times, so each lands in both
banks: 0x2F0 = 0x40000000, 0x2F1 = 0x10000000, 0x2F3 = 0xC0000000, 0x2F5 = 0x60000000, 0x2F7 = 0, 0x2F9 = 1,
0x2FA = −1, 0x2FB = 0x80000000. "The base" loads 0x2F5 and, bit 15 set, writes 0x30000000. "The K step" has
first-halfword bits 3–0 = 4 and coefficient 0x1000: it writes 0x1000 × K. Stores at 0x300 and above are at fixed
addresses, filled with a marker in both banks first; "a numbered ring" is 32 blocks of 16 words, block b holding
(b + 1) << 24.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back | Did they land as planned? |
| 3–13 | The K step: as the session starts, again, without the base, with another coefficient, after format 10 (at 0x2F0, at 0x000) and format 11 ran, after a store at 0x300 ran, with format 10 in its own program, and at the end | What sets K, and does it carry over from one program to the next? |
| 14–25 | The base, format 11 at a word holding 0x40000000, 0x10000000, 0x60000000, 1, 0, −1, 0xC0000000, 0x80000000, or in the ring, the input area, the 16-bit area, the zero area; an empty step; stores at 0x300, 0x310, 0x320, 0x330 | What about the word makes format 11 skip the stores? |
| 26–28 | Format 11 at 0x2F7 (0), at 0x2F0, and at 0x2F0 with no empty step; stores before it, at steps 4–15, around step 0x2F0 (750–755) and at the end of the program (1530–1535) | Does it skip to the end of the pass, or jump somewhere? |
| 29–32 | Over a numbered ring: format 10 at 0x2F0 alone, with the held-value step, with that and the store at 0x300 (session 8's program); the base and the store at 0x300 alone; the ring read twice while each runs | Which part zeroed session 8's ring? |
| 33 | Core 1 put back, and read back | Did the restore work? |
