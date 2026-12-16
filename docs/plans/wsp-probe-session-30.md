# WSP probe, session 30 on the SP-404A

The thirtieth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the eighth for
the [WSP run milestone](wsp-run-milestone.md). Session 29 found how the delay memory moves words; on the model, 1.07's
Delay then echoes, but always 2 s late: its TIME knob moves a crossfade between two taps, and 1.07 must move the taps
themselves, which it doesn't do in the emulator. This session watches the real unit do it while you turn TIME, then
settles session 29's one contradiction (a latch beside a load) and where the ports 0x309–0x30B come back. It takes
about seventeen seconds. **This time DELAY is on.** Nothing is flashed: the probe is the same file as in sessions 1
to 29, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-30/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-30/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-30/card/404NEXT
  python3 scripts/wsp-probe.py session30 -o out/wsp-probe-30/session30.txt \
      --asm out/wsp-probe-30/card/404NEXT/PROBE.IN
  cp out/wsp-probe-30/build/probe/BROWSER.BIN out/wsp-probe-30/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Leave EXT SOURCE off. Press **DELAY**: it
   lights. Turn **CTRL 1 (TIME) fully left**, and leave the other knobs where they are.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. **While it shows ` 1` to ` 6`** (about
   twelve seconds), turn TIME slowly from fully left to fully right, reaching fully right around ` 6`. From ` 7`
   on, don't touch any knob. It counts on to `17`, then shows `End`. `E` and a number instead: note it; the results
   up to there are still written. The same number for more than thirty seconds, or the unit stops responding: note
   the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY to switch it off, then on and off again
   ([the picture](wsp-probe-effect-buttons.png)). Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-30/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 17), so it stays out of git.

## What each part asks

| MARK | Steps | Question |
|---|---|---|
| 1–6 | Nothing written: every 200 ms, Delay's working-RAM table (0x3014–0x301C), the delay ports (0x308–0x30F) and the third halfword of steps 57 and 63 (the crossfade's direction), while TIME turns | When TIME changes, which table words does 1.07 move, to what, and when, against the crossfade? Do the knob turns reach the effect while the probe runs? |
| 7 | Core 1 cleared; words set eight times; the ring (0x000–0x1FF) filled with 0x0C003000 | Did they land? |
| 8–15 | Format 01 with a read beside a read: a load and a latch (C, B, R), swapped, from the ring, a latch alone at a ring address, a store beside a latch; then the registers, C's top and low halves read as products | Which word does the latch take: its own, the load's, or a ring word? |
| 16 | Delay's table set; each sample a count stored at 0x309, the count + 0x40000000 at 0x30A, minus the count at 0x30B; 0x30C–0x30F loaded; read over 2.5 s | Where, and how much later, does each come back? |
| 17 | Core 1 put back, and read back | Did the restore work? |
