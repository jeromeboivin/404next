# WSP probe, session 16 on the SP-404A

The sixteenth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 15's results (`docs/hardware/wsp.md`, "On the chip: probe session 15"). It records format 11's condition
over time, six shapes in one program so they are compared on the same samples, with core 1 idle and again after
1.07's boot program has run for ten seconds; and it tries bits 6–4 = 1 to 5. It takes about a minute and a half.
Nothing is flashed: the probe is the same file as in sessions 1 to 15, run by the 404Next 3.00 on the unit. No
line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-16/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-16/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-16/card/404NEXT
  python3 scripts/wsp-probe.py session16 -o out/wsp-probe-16/session16.txt \
      --asm out/wsp-probe-16/card/404NEXT/PROBE.IN
  cp out/wsp-probe-16/build/probe/BROWSER.BIN out/wsp-probe-16/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `24`) for about a minute and a
   half, then `End`. `E` and a number instead: note it; the results up to there are still written. Mark ` 7` stays
   about ten seconds by design. The same number for more than twenty seconds, or the unit stops responding: note the
   display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-16/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 24), so it stays out of git.

## What each part asks

Core 1's program is cleared for all of it, and before every fill. 0x2F5 holds 0x60000000 in both banks; "the base"
loads it and, bit 15 set, writes 0x30000000. Format 11 at 0x028 or 0x029 (distance 2) jumps over one step when its
condition holds, and the condition drifts during a session (session 15). Stores at 0x300 and above are at fixed
addresses, filled with a marker in both banks before each read. Field values from 1.07 as approved on 2026-12-15.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared, 0x2F5 written | |
| 2–6 | One program: the base, then six blocks (format 11 0xC000, 0xE960 and 0xC020, each at 0x028 and 0x029; a store; a store its jump skips); forty points 0.6 s apart, four marks of ten | How does the condition move, and do the six shapes agree on the same samples? |
| 7–11 | 1.07's boot program put back for ten seconds, then the same timeline | Does 1.07's program move the condition? |
| 12–23 | The base, a step with 0x2000 (clears the second register), a step with bits 6–4 = 0 to 6 (1 to 5 with bit 15 clear and set), then stores with bits 12–10 = 3, 2 and 1 | Which values write the second or third register? |
| 24 | Core 1 put back, and read back | Did the restore work? |
