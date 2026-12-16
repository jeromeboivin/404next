# WSP probe, session 3 on the SP-404A

The third run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 2's results (`docs/hardware/wsp.md`, "On the chip: probe session 2"). It works out what the two value-storing
operations (bits 12–10 = 1 and 3) store, which way the ring turns, the word width and the 16-bit port below 0x200,
and how the CPU's accesses above 0x1FF fail. It takes a few seconds. Nothing is flashed: the probe is the same file
as in sessions 1 and 2, run by the 404Next 3.00 on the unit. No line input this time.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-3/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-3/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-3/card/404NEXT
  python3 scripts/wsp-probe.py session3 -o out/wsp-probe-3/session3.txt \
      --asm out/wsp-probe-3/card/404NEXT/PROBE.IN
  cp out/wsp-probe-3/build/probe/BROWSER.BIN out/wsp-probe-3/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `25`) for a few seconds, then
   `End`. `E` and a number instead: note it; the results up to there are still written. Nothing after ten
   seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-3/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 25), so it stays out of git.

## What each part asks

The test steps run on core 1's cleared program, with the data memory 0x000–0x1FF (where CPU writes hold) filled
with a marker (0x005A5A00) and 0x100 = 0x00400000, 0x101 = 0x00300000 unless said otherwise. What differs from the
marker 100 ms later is kept. In session 2, bits 12–10 = 1 stored 0x00200000 and 3 stored 0x11E3C000, everywhere
in the ring 0x000–0x1FF, whatever the coefficient.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | Six words written at 0x1F0–0x1F5 and read back; the 32-bit port read three times after one index; halfwords through +0x0A, through +0x08 then +0x0A, and through +0x08 alone; halfwords read through +0x08 and +0x0A | How wide is a word? Does the 32-bit port step? How do halfword writes and reads make up a word? |
| 3–5 | 50 different words written at 0x0F0, 0x2F0 and 0x3A0, each read back at once (at 0x2F0 also after a pause) | How often do writes above 0x1FF fail, and do they land late? |
| 6 | One word at 0x2F8 written three times, then read 50 times | Do reads above 0x1FF fail too? |
| 7–13 | Bits 12–10 = 1: as in session 2 but 0x101 = 0x00300000; then 0x100 changed; the coefficient halved; the address 0x080 (with 0x080 and 0x081 set); formats 10 and 11; a read of 0x1F0 before it | Is the value stored the word at 0x101, half the word at 0x100, a neighbour of the address, or something else? |
| 14–20 | The same for bits 12–10 = 3 | The same, for the 0x11E3C000 store |
| 21 | MARK 7 again | Is the value the same from run to run? |
| 22–24 | Bits 12–10 = 1 for a while, then 3 for as long, then stop (30,000, 30,000 and 100,000 busy loops each) | The two runs' order in memory: which way does the ring turn? |
| 25 | Core 1 put back, and read back | Did the restore work? |
