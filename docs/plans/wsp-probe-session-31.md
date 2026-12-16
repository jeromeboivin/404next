# WSP probe, session 31 on the SP-404A

The thirty-first run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the ninth for
the [WSP run milestone](wsp-run-milestone.md): session 30's watch again, which ran without DELAY on. With DELAY on, it
reads Delay's table, its delay ports and its first 100 steps ten times a second while you turn TIME, to see how
1.07 moves the delay taps. It writes nothing until it puts core 1 back at the end. It takes about seventeen
seconds. **DELAY must be on (lit) when you open the probe.** Nothing is flashed: the probe is the same file as in
sessions 1 to 30, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-31/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-31/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-31/card/404NEXT
  python3 scripts/wsp-probe.py session31 -o out/wsp-probe-31/session31.txt \
      --asm out/wsp-probe-31/card/404NEXT/PROBE.IN
  cp out/wsp-probe-31/build/probe/BROWSER.BIN out/wsp-probe-31/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Leave EXT SOURCE off. Press **DELAY**: it
   lights. Turn **CTRL 1 (TIME) fully left**, and leave the other knobs where they are. Check that DELAY is still
   lit before the next step.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. **While it shows ` 1` to ` 6`** (about
   twelve seconds), turn TIME slowly from fully left to fully right, reaching fully right around ` 6`. From ` 7`
   on, don't touch any knob. It counts on to ` 9`, then shows `End`. `E` and a number instead: note it; the results
   up to there are still written. The same number for more than thirty seconds, or the unit stops responding: note
   the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY to switch it off, then on and off again
   ([the picture](wsp-probe-effect-buttons.png)). Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-31/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 9) and Delay's steps (marks 1–8), so it stays out of git.

## What each part asks

| MARK | Steps | Question |
|---|---|---|
| 1–6 | Nothing written: every 200 ms, core 1's working RAM to 0x303F (Delay's table at 0x3014–0x301C), the delay ports (0x308–0x30F) and steps 0–99 (the crossfade's direction at 57 and 63), while TIME turns | When TIME changes, which table words does 1.07 move, to what, and when, against the crossfade? |
| 7, 8 | The same, knobs left alone | Where does it settle? |
| 9 | Core 1 put back, and read back | Did the restore work? |
