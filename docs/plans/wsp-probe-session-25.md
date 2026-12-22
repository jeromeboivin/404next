# WSP probe, session 25 on the SP-404A

The twenty-fifth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the third for
the [WSP run milestone](wsp-run-milestone.md). Session 24 found that R and B are latches which kind 5–7 steps set;
this session asks from which word, and whether at once. It also measures first-halfword bit 10, which 1.07's
Filter+Drive sets in 56 steps and no session had measured (the field count missed it). It takes about twenty
seconds. Nothing is flashed: the probe is the same file as in sessions 1 to 24, run by the 404Next 3.00 on the unit.
No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-25/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-25/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-25/card/404NEXT
  python3 scripts/wsp-probe.py session25 -o out/wsp-probe-25/session25.txt \
      --asm out/wsp-probe-25/card/404NEXT/PROBE.IN
  cp out/wsp-probe-25/build/probe/BROWSER.BIN out/wsp-probe-25/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `17`) for about twenty seconds,
   then `End`. `E` and a number instead: note it; the results up to there are still written. The same number for
   more than twenty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-25/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 17), so it stays out of git.

## What each part asks

Core 1's program is cleared (64 steps) before every fill. Words written twelve times each, so each lands in both
banks: 0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F5 = 0x60000000, 0x2F8 = 0x12340000. Before each part the ring
is filled in sixteen blocks of 32 words by absolute address (block i holds (i + 1) × 0x00110000), 0x244–0x2EF with
0x05000000, the result words with 0x005A5A00. In one pass, each part reads R and B, loads and stores the words its
steps use (so their values are known whatever the ring's position), runs the steps under test from X = 0x60000000,
the result 0x30000000 and the second register 0x10000000, then stores the result, the second and third registers,
X, R and B. Read twice, then the whole ring once, for any word a step writes.

| MARK | Steps under test | Question |
|---|---|---|
| 1, 2 | Core 1 cleared; the words written and read back | Did they land as planned? |
| 3–7 | Kind 5, 6, 7 at 0x0C3; kind 7 at 0x0E3; kind 6 at ring 0x020 | Which latch does each set, from the word at its address, at once? |
| 8 | Kind 7 at 0x2F8 (0x12340000) | The same outside the ring |
| 9 | Kind 6 with bit 10 at 0x0C3 | Session 24's part 9: does it set B too? |
| 10 | Kind 7 at 0x0E3, R read at the very next step | Does the latch take effect at once? |
| 11–14 | With R set from 0x0C3 and B from 0x0E3: bit 10 with bits 6–4 = 7; alone; with bit 8; with bit 11 | What does bit 10 add to the register write? |
| 15 | Bit 10, bits 6–4 = 7, with kind 7 at 0x103 | Does the sum take the old R or the new? |
| 16 | Bits 1–0 = 2 with X, R and B apart | Which latch is R × (V − 1.0)'s R, and V's? |
| 17 | Core 1 put back, and read back | Did the restore work? |
