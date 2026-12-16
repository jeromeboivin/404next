# WSP probe, session 8 on the SP-404A

The eighth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 7's results (`docs/hardware/wsp.md`, "On the chip: probe session 7"). It tries all sixteen values of the
first halfword's bits 3–0, finds what the values of bits 2 and 3 depend on, searches all of data memory for where
a store goes after format 11, and finds what format 10 reads. It takes a few seconds. Nothing is flashed: the probe
is the same file as in sessions 1 to 7, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-8/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-8/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-8/card/404NEXT
  python3 scripts/wsp-probe.py session8 -o out/wsp-probe-8/session8.txt \
      --asm out/wsp-probe-8/card/404NEXT/PROBE.IN
  cp out/wsp-probe-8/build/probe/BROWSER.BIN out/wsp-probe-8/card/404NEXT/BROWSER.BIN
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
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-8/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 54), so it stays out of git.

## What each part asks

Core 1's program is cleared for all of it. Words written twelve times, so each lands in both banks: 0x2F0 =
0x40000000, 0x2F1 = 0x10000000, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000. "The base" loads 0x2F5 and, bit 15 set,
writes the word held from the sample before × 0.5: 0x30000000. "The held-value step" writes what is held × 0.5.
The store is bits 12–10 = 1, at 0x100 in the ring unless the table says otherwise.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back | Did they land as planned? |
| 3–34 | The base, then a step reading 0x2F0 without loading, × 0.125, with first-halfword bits 3–0 = 0 to 15; bit 15 set (3–18), then clear (19–34) | The whole table of bits 3–0 (session 7 tried 0, 1, 2, 4 and 8) |
| 35–42 | Bits 3–0 = 4, then 8, with bit 15 set, one thing changed each: the held word, the coefficient, the address, a load | What do their values (0xFFFFFC80 and 0x0245AD40) follow? |
| 43–48 | Format 11 with steps after it in six arrangements, all of data memory (but 0x2F0–0x2FF) filled with a marker in both banks, then searched | Where does the store write after format 11, and does format 11 change only the next step? |
| 49 | The ring filled with 32 blocks of 16 words, block b holding (b + 1) << 24 | Did it land? |
| 50–52 | Format 10 loading (at 0x2F0 or 0x000; third halfword 0x1000 or 0x4000), the held-value step, the store at 0x300; 0x300 read 30 times | Which ring word does format 10 read, which way does it move, and how is it scaled? |
| 53 | The ring read back | Did anything write into it? |
| 54 | Core 1 put back, and read back | Did the restore work? |
