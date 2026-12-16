# WSP probe, session 9 on the SP-404A

The ninth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 8's results (`docs/hardware/wsp.md`, "On the chip: probe session 8"). It finds where format 11 jumps and on
what condition, what format 10 writes into the ring and where, and how the values of first-halfword bits 3–0 = 4
and 12 scale. It takes a few seconds. Nothing is flashed: the probe is the same file as in sessions 1 to 8, run by
the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-9/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-9/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-9/card/404NEXT
  python3 scripts/wsp-probe.py session9 -o out/wsp-probe-9/session9.txt \
      --asm out/wsp-probe-9/card/404NEXT/PROBE.IN
  cp out/wsp-probe-9/build/probe/BROWSER.BIN out/wsp-probe-9/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `50`) for a few seconds, then
   `End`. `E` and a number instead: note it; the results up to there are still written. Nothing after ten
   seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-9/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 50), so it stays out of git.

## What each part asks

Core 1's program is cleared for all of it, and before every fill. Words written twelve times, so each lands in both
banks: 0x2F0 = 0x40000000, 0x2F1 = 0x10000000, 0x2F3 = 0xC0000000, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000, 0x2F7
= 0. "The base" loads 0x2F5 and, bit 15 set, writes 0x30000000. Stores at 0x300 and above are at fixed addresses,
filled with a marker in both banks first.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back | Did they land as planned? |
| 3–10 | The base, format 11 with its address field at 3, 4, 5, 6, 7, 0x2F0 or 0 (or an empty step, for comparison), an empty step, then stores at 0x300, 0x310, 0x320, 0x330 (steps 3 to 6) | Which steps run after format 11: is its address field the target? |
| 11–34 | A positive, zero or negative result, then format 11 with bits 12–10 = 0 to 7 to step 4, an empty step, stores at 0x300 (step 3) and 0x310 (step 4) | Is the jump conditional, and on what? |
| 35–39 | The ring filled with 32 numbered blocks, then format 10 alone (bit 15 clear or set, at 0x000 or 0x080, loading or not) or after the base; the ring read twice while it runs | What does format 10 write into the ring, and where, against what it reads? |
| 40–49 | The base, then a step with bits 3–0 = 4 or 12, bit 15 set, with other coefficients and scales (and 12 after another held word); the store | How do −7168 and the halving scale? |
| 50 | Core 1 put back, and read back | Did the restore work? |
