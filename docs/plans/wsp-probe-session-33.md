# WSP probe, session 33 on the SP-404A

The thirty-third run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the tenth for
the [WSP run milestone](wsp-run-milestone.md) (step 11). Voice Trans doesn't change the voice on the model: a
counter in its program (step 267) climbs every sample and never resets, so the read phase that should sweep through
its delay buffer stays at 0. That counter, and five other steps Voice Trans needs, are format 01 steps that also write
a register, which the probe has never measured; two more are format 11 with an addend. This session runs each of
those forms with known registers and reads every register back. It takes about three seconds. No effect on, no knob
to turn, nothing to listen to. Nothing is flashed: the probe is the same file as in sessions 1 to 32, run by the
404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-33/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-33/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-33/card/404NEXT
  python3 scripts/wsp-probe.py session33 -o out/wsp-probe-33/session33.txt \
      --asm out/wsp-probe-33/card/404NEXT/PROBE.IN
  cp out/wsp-probe-33/build/probe/BROWSER.BIN out/wsp-probe-33/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off and every effect off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. It counts to `17`, then shows `End`. `E`
   and a number instead: note it; the results up to there are still written. The same number for more than thirty
   seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press one effect button to switch it on, then off ([the picture](wsp-probe-effect-buttons.png)).
   Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-33/`, put the browser
   back and delete the probe's files. Tell me the display at step 4.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 17), so it stays out of git.

## What each part asks

Every part sets session 30's registers (the result 0x30000000, the second register 0x10000000, the third
0x08000000, X 0x60000000, B 0x04000000, R 0x40000000, C 0x10001000), and ring 0x010 = 0x0C000000 and ring 0x044 =
0x20000800 in the same sample; then the step under test; then the registers, each stored in its own word from 0x260
(as in session 30). The model's answers are in `out/wsp-probe-33/model-prediction.txt`.

| MARK | Step under test | Question |
|---|---|---|
| 1 | Core 1 cleared; words set eight times | Did they land? |
| 2 | Format 01 0x4000: load 0x2F6, latch C from ring 0x044 | The control: no register write (sessions 7, 21, 29) |
| 3, 4 | 0x5170 (bit 12: to the third register; + X; the result), with no operand, then with two stores of the second register in the ring | Which register does it write, with what? Do the stores take the second register before it? |
| 5, 6 | 0x4270 (+ B; the result), no operand, then a load and a latch | As format 00 does: the result + B? |
| 7, 8 | 0x41F0 (+ X; the result negated) | X before the step's own load, or the word it loads? (The model: before, 0x30000000; the load would give 0xDC000000.) Voice Trans's counter is this form |
| 9, 10 | 0x44F0 (+ the second register; the result negated) | The second register minus the result? |
| 11, 12 | 0x6470 (bit 13; + the second register; the result) | Does bit 13 drop the second register, as it drops the base in format 00? |
| 13, 14 | 0x4070 (the result), no operand, then two ring operands | The result alone? |
| 15, 16 | Format 11 0xC400 with condition 9 (false here) and 15 (always), a jump of 9; nine steps after it each add 0x10000 to the third register | Does format 11 write a register with the addend? How many of the nine run? |
| 17 | Core 1 put back, and read back | Did the restore work? |
