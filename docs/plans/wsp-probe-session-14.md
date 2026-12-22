# WSP probe, session 14 on the SP-404A

The fourteenth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 13's results (`docs/hardware/wsp.md`, "On the chip: probe session 13"), in the shapes 1.07's programs use.
It looks for when format 11 jumps (its address's low four bits, and the result before it), and for which steps
write the registers that stores with bits 12–10 = 2 and 3 write, from a known start. It takes a few seconds.
Nothing is flashed: the probe is the same file as in sessions 1 to 13, run by the 404Next 3.00 on the unit. No
line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-14/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-14/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-14/card/404NEXT
  python3 scripts/wsp-probe.py session14 -o out/wsp-probe-14/session14.txt \
      --asm out/wsp-probe-14/card/404NEXT/PROBE.IN
  cp out/wsp-probe-14/build/probe/BROWSER.BIN out/wsp-probe-14/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `41`) for a few seconds, then
   `End`. `E` and a number instead: note it; the results up to there are still written. Nothing after ten
   seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-14/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 41), so it stays out of git.

## What each part asks

Core 1's program is cleared for all of it, and before every fill. Words written twelve times, so each lands in both
banks: 0x2F0 = 0x40000000, 0x2F1 = 0x10000000, 0x2F3 = 0xC0000000, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000. "The
base" loads 0x2F5 and, bit 15 set, writes 0x30000000. "A copy" moves the result into the second register (session
12). Format 11 at an address with bits 9–4 = 2 jumps over one step (session 13). Stores at 0x300 and above are at
fixed addresses, filled with a marker in both banks first. Field values from 1.07 as approved on 2026-12-15.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back | Did they land as planned? |
| 3–18 | The ring all 0; the base, format 11 0xC000 at 0x020 to 0x02F, eight stores after | Which low nibbles jump? |
| 19–26 | The ring all 0; a result that is positive, zero or negative, or none, then format 11 at 0x028 (19–22) or 0x029 (23–26), eight stores after | Does the jump depend on the result? |
| 27–40 | A known start (the base, a step with 0x1000, a copy, a product), then one candidate step (bits 6–4 = 6, first-halfword bits 13, 12, 11 and 10, formats 01, 10 and 11), then a store with bits 12–10 = 3 at 0x300 and one with 2 into the ring | Which step writes which register? |
| 41 | Core 1 put back, and read back | Did the restore work? |
