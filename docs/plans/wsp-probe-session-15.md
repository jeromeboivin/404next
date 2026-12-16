# WSP probe, session 15 on the SP-404A

The fifteenth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 14's results (`docs/hardware/wsp.md`, "On the chip: probe session 14"), in the shapes 1.07's programs use.
It looks for the bit of 0xE960 that turns format 11's condition the other way, for whether the condition changes
within a session, and for the word a step with bits 6–4 = 6 puts into the second register. It takes about a
minute. Nothing is flashed: the probe is the same file as in sessions 1 to 14, run by the 404Next 3.00 on the
unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-15/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-15/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-15/card/404NEXT
  python3 scripts/wsp-probe.py session15 -o out/wsp-probe-15/session15.txt \
      --asm out/wsp-probe-15/card/404NEXT/PROBE.IN
  cp out/wsp-probe-15/build/probe/BROWSER.BIN out/wsp-probe-15/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `34`) for about a minute, then
   `End`. `E` and a number instead: note it; the results up to there are still written. Nothing after ten
   seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-15/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 34), so it stays out of git.

## What each part asks

Core 1's program is cleared for all of it, and before every fill. A distinct word is written twelve times at each
of 0x2EC–0x2F7, so each lands in both banks: 0x2F0 = 0x40000000, 0x2F1 = 0x10000000, 0x2F3 = 0xC0000000, 0x2F5 =
0x60000000, 0x2F6 = 0x08000000, and (address − 0x2E0) << 20 at the others. "The base" loads 0x2F5 and, bit 15 set,
writes 0x30000000. Format 11 at 0x028 or 0x029 (distance 2) jumps over one step when its condition holds (session
14). Stores at 0x300 and above are at fixed addresses, filled with a marker in both banks first. Field values from
1.07 as approved on 2026-12-15.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back | Did they land as planned? |
| 3–4, 19–20, 29–30, 32–33 | The base, format 11 0xC000 at 0x028 and at 0x029, five stores after; at the start, after the sense tests, after the bits 6–4 tests, and after ten seconds with core 1 cleared (31) | Does the condition change within a session? |
| 5–18 | The same with 0xC000, 0xE000, 0xC800, 0xC100, 0xC040, 0xC020 and 0xE960, each at 0x028 and 0x029 | Which bit turns the condition the other way? |
| 21–28 | The base, a step with 0x2000 (clears the second register), a step with bits 6–4 = 6 and bit 15 clear at 0x2F0 (coefficient 0x1000 and 0x4000), 0x2F1, 0x2F3, 0x2F5, 0x2F6, 0x2EF or in the ring; stores with bits 12–10 = 2 and 1 at 0x300 and 0x301 | Which word goes into the second register? |
| 34 | Core 1 put back, and read back | Did the restore work? |
