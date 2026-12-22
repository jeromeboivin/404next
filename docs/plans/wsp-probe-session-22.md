# WSP probe, session 22 on the SP-404A

The twenty-second run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 21's results (`docs/hardware/wsp.md`, "On the chip: probe session 21") to close its open ends: what format
10 at 0x008 writes, read directly; whether format 10 at other addresses writes the same register; whether 1.07's
format 10 pair at 0x006 and 0x009 writes the ring (session 21 saw data there once); the third register read alone
around the format 11 writers that disagreed in session 21; and bits 3–0 = 12 and 8 against the second register. It
takes about half a minute. Nothing is flashed: the probe is the same file as in sessions 1 to 21, run by the 404Next
3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-22/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-22/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-22/card/404NEXT
  python3 scripts/wsp-probe.py session22 -o out/wsp-probe-22/session22.txt \
      --asm out/wsp-probe-22/card/404NEXT/PROBE.IN
  cp out/wsp-probe-22/build/probe/BROWSER.BIN out/wsp-probe-22/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `15`) for about half a minute,
   then `End`. `E` and a number instead: note it; the results up to there are still written. The same number for
   more than twenty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-22/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 15), so it stays out of git.

## What each part asks

Core 1's program is cleared (128 steps) before every fill. Words written twelve times each, so each lands in both
banks: 0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F4 = 0, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000. Result words are
filled with a marker twice first. "Store 1, 2, 3": a store with bits 12–10 = 1 (the result), 2 (the second
register), 3 (the third). Field values from 1.07 as approved on 2026-12-15; the other combinations of bits are our
own.

Format 10 blocks (marks 3, 4, 13): X loaded (0x60000000), the second register preset to 0x10000000 (a step with bits
6–4 = 6 and coefficient 0x1000), a plain step, format 10, a plain step, store 2. So "left alone" reads 0x10000000
and "0" reads 0. The result is 0x30000000.

Format 11 blocks (marks 5, 14): X loaded (0x40000000, then 0), a plain step, the writer (format 11 at 0x000: code
0, distance 0, coefficient 0x1000), a plain step, store 2, store 3. The result is 0x30000000.

Ring tests (marks 7–12): the ring (0x000–0x1FF) filled with its own marker, 0x00C3C300; X, the result and the second
register set; the format 10 steps; stores 3, 2, 1; then ring words 0x000–0x00B (from the moving base) loaded and
stored, after 0x2F5 and 0x2F3 for the alignment. Read at 10 ms, again, and 100 ms later, with the ring words that
differ from the marker.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back | Did they land as planned? |
| 3 | Store 3 and 1, then format 10 at 0x008: none; 0x8060 = 0x4000, 0x7FFF, 0; 0x8000, 0x8010, 0x8020, 0x8030, 0x8040, 0x8050, 0x8070, 0x80E0 = 0x4000 | Is it the second register? Which value does each of bits 6–4 = 0 to 7 write, and bit 7? |
| 4 | The same with 0x8100, 0x8900, 0x8800 = 0, 0x8160, 0x8960 = 0x1000, 0x8200 = 0, 0xA060 = 0x4000; then 0x8060 = 0x4000 with store 2 at once and a step later | Do bits 8 and 11 add and subtract X, as in format 11? Bits 9 and 13? How late does a store see it? |
| 5 | Store 3, then 0xC020, 0xC120, 0xC920, 0xC820, 0xC070, 0xC170, 0xC970 with X 0x40000000, then 0; store 2 and 3 after each | What is the third register, and does it change? Why did 0xC120 and 0xC920 disagree? |
| 6 | Bits 3–0 = 12 and 8 (coefficient 0x1000), with the second register 0, 0x40000000, 0xC0000000, and X 0x60000000, then 0x08000000; store 2 after each, store 3 at the end | Is 8 the coefficient × the second register? What does 12 multiply? |
| 7 | The ring test, no format 10 | The baseline |
| 8 | 0x8060 at 0x006 = 0x7FFF, then at 0x009 = 0 (session 21's mark 4) | Does the pair write the ring? Where, and when? |
| 9–10 | 0x8060 at 0x006 = 0x7FFF alone; 0x8060 at 0x009 = 0 alone | Which of the two does it? |
| 11 | The pair the other way round | Does the order matter? |
| 12 | 0x8060 at 0x008 = 0x7FFF, then at 0x009 = 0 (session 21's mark 5) | Does 0x008 in place of 0x006 write the ring? |
| 13 | 0x8060 = 0x4000 at 0x000, 0x004, 0x007, 0x00A, 0x00F, 0x018 and 0x108; store 2 and 3 after each | Do other addresses write the second register, or the third? Which address bits count? |
| 14 | Mark 5 again | Did the third register change during the session? |
| 15 | Core 1 put back, and read back | Did the restore work? |
