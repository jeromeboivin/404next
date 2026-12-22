# WSP probe, session 18 on the SP-404A

The eighteenth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 17's results (`docs/hardware/wsp.md`, "On the chip: probe session 17"). It looks for what format 11's
condition codes test, the held word or the second register; whether a format 11 tests what its own bits 6–4 write;
and whether the answers follow a value changed within one program. It takes about half a minute. Nothing is
flashed: the probe is the same file as in sessions 1 to 17, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-18/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-18/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-18/card/404NEXT
  python3 scripts/wsp-probe.py session18 -o out/wsp-probe-18/session18.txt \
      --asm out/wsp-probe-18/card/404NEXT/PROBE.IN
  cp out/wsp-probe-18/build/probe/BROWSER.BIN out/wsp-probe-18/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `20`) for about half a minute,
   then `End`. `E` and a number instead: note it; the results up to there are still written. The same number for
   more than twenty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-18/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 20), so it stays out of git.

## What each part asks

Core 1's program is cleared (64 steps) before every fill. Words written twelve times each, so each lands in both
banks: 0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F4 = 0, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000. Each program
starts with a load from 0x2F0 or 0x2F6 in turn, so its stores' value differs from the test before. X, the held
word, is set by a load with bit 15 clear from 0x2F5, 0x2F4 or 0x2F3; the second register by a step with bits 6–4
= 6, bit 15 clear and coefficient 0x2000, 0 or 0xE000. A block is format 11 (distance 2), a store, and a store its
jump skips; stores at 0x300 and above are filled with a marker six times first. Field values from 1.07 as
approved on 2026-12-15.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back | Did they land as planned? |
| 3–11 | X positive, 0 or negative × the second register positive, 0 or negative; then twelve blocks of 0xC000 (bits 6–4 = 0) at 0x020, 0x022–0x026, 0x028–0x02D | Do the condition codes test X or the second register? |
| 12–17 | X positive; 0xE960 (12–14) or 0xC020 (15–17) at 0x022, 0x023, 0x028–0x02B, the second register set positive, 0 or negative before each block | Does a format 11 test what its own bits 6–4 write? |
| 18–19 | 0xC000 at 0x028 four times in one program, the second register (18) or X (19) set positive, 0, negative, positive before each | Do the answers follow a value changed within the program? |
| 20 | Core 1 put back, and read back | Did the restore work? |
