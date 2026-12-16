# WSP probe, session 7 on the SP-404A

The seventh run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 6's results (`docs/hardware/wsp.md`, "On the chip: probe session 6"): a step writes its product only with
bit 15 set. Every test opens with such a step, so the result starts from a known value. It finds what the first
halfword's bits do, what formats 01, 10 and 11 compute and load, what fills the registers the stores with bits
12–10 = 2 and 3 write, and how the CPU's side of the banks follows the chip's. It takes a few seconds. Nothing is
flashed: the probe is the same file as in sessions 1 to 6, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-7/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-7/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-7/card/404NEXT
  python3 scripts/wsp-probe.py session7 -o out/wsp-probe-7/session7.txt \
      --asm out/wsp-probe-7/card/404NEXT/PROBE.IN
  cp out/wsp-probe-7/build/probe/BROWSER.BIN out/wsp-probe-7/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `54`) for a few seconds, then
   `End`. `E` and a number instead: note it; the results up to there are still written. Nothing after ten
   seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-7/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 54), so it stays out of git.

## What each part asks

Core 1's program is cleared for all of it. Words written twelve times, so each lands in both banks: 0x2F0 =
0x40000000, 0x2F1 = 0x10000000, 0x2F5 = 0x60000000; 0x2F8 = 0x7F000000 in both banks, then 0x13572468 once, in
one. "The base" loads 0x2F5 and, with bit 15 set, writes the word held from the sample before × 0.5: 0x30000000.
"The held-value step" writes what is held × 0.5, which shows the last load: 0x2F0 gives 0x20000000, 0x2F1
0x08000000, none 0x30000000. The store is bits 12–10 = 1 at 0x100, in the ring, filled with a marker before each
test.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back twelve times | Did they land as planned? |
| 3 | The base, then the store | Is it 0x30000000, as session 6's rule says? |
| 4–33 | The base, then a step reading 0x2F0 without loading, × 0.125 (its product 0x0C000000), with none or one of first-halfword bits 0 to 13; bit 15 set (4–18), then clear (19–33) | Which bits add (0x3C000000), subtract (0x24000000 or 0xDC000000), negate, clear, or keep the base? |
| 34–44 | The base, then format 11 (not loading, loading), format 10 (loading) or format 01 (kinds 4/4, 0/0), bit 15 set, each alone and with the held-value step after; format 01 with bit 15 clear, with it | What does each format write, and what does it load? |
| 45–52 | The base, then a step with first-halfword 0, bit 0, 1 or 2 (bit 15 clear), then the store with bits 12–10 = 2 or 3 | Which operation fills those stores' registers? |
| 53 | 200 CPU reads of 0x2F8 while a bit 15 load of it fills the ring | The CPU's swaps against the chip's, which alternate every ring word |
| 54 | Core 1 put back, and read back | Did the restore work? |
