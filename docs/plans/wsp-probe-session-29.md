# WSP probe, session 29 on the SP-404A

The twenty-ninth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the seventh
for the [WSP run milestone](wsp-run-milestone.md). On the core model, Voice Trans, Delay and DJFX Looper don't work:
they run format 01 steps, which the probe has measured only as loads, and Delay's go through 0x308–0x30F, most
likely the ports of the 8 MB delay memory, whose buffers 1.07 sets in core 1's working RAM (step 8 of the milestone).
This session measures format 01's second operand, then stores a counter through those ports and reads what comes
back. It takes about ten seconds. Nothing is flashed: the probe is the same file as in sessions 1 to 28, run by the
404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-29/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-29/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-29/card/404NEXT
  python3 scripts/wsp-probe.py session29 -o out/wsp-probe-29/session29.txt \
      --asm out/wsp-probe-29/card/404NEXT/PROBE.IN
  cp out/wsp-probe-29/build/probe/BROWSER.BIN out/wsp-probe-29/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `21`) for about ten seconds,
   then `End`. `E` and a number instead: note it; the results up to there are still written. The same number for
   more than twenty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-29/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 21), so it stays out of git.

## What each part asks

Words written four times each: 0x2F0 = 0, R 0x2F1 = 0x40000000, B 0x2F2 = 0x04000000, C 0x2F3 = 0x10001000 and
0x2F4 = 0x20000800, X 0x2F5 = 0x60000000, 0x2F6 = 0x0C000000, 0x2F7 = 0x50000000. Results go from 0x260 (not 0x300,
which may be the delay memory's ports); the text file names them.

| MARK | Steps | Question |
|---|---|---|
| 1, 2 | Core 1 cleared; the words written and read back | Did they land as planned? |
| 3–9 | Format 01 with an empty second-halfword operand and a third-halfword operand of kind 1 to 7 | Does the second operand store, load or set a latch, as the first does? |
| 10–15 | Format 01 with no operand; two stores; two loads; a load and a latch; and 0x4001 | Does format 01 write anything itself; do both operands act, and which load wins? |
| 16–19 | Core 1's working RAM at 0x3014–0x301C as Delay leaves it; each sample a counter (+0x4000, from 0, 0x10000000, 0x20000000, 0x30000000) stored at 0x308, 0x30A or 0x30B by format 01, or by ordinary stores; 0x30C–0x30F loaded each sample by format 01 and by format 00. Read after 10 ms, 100 ms and 1 s | Does a stored count come back through 0x30C–0x30F, and how many samples later? Do the working RAM words move? |
| 20 | The same with the working RAM table cleared (from 0x40000000) | Is the table what places the delay? |
| 21 | Core 1 and its working RAM put back, and read back | Did the restore work? |
