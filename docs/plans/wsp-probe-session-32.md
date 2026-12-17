# WSP probe, session 32 on the SP-404A

The thirty-second run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the ninth for
the [WSP run milestone](wsp-run-milestone.md) (step 10). DJFX Looper plays on the model only through a guess: its
program puts an address in the second register, then a kind-0 step at 0x200 plus a port, then reads that port and the
next two, and the model gives those three ports two neighbouring words of the delay memory and the fraction between
them. This session checks that on the chip, and Delay's last guess: a format 01 step with both operands in the ring.
The probe part takes about five seconds. **This time DJFX LOOPER is on.** Then, after the probe, a short listen with
headphones. Nothing is flashed: the probe is the same file as in sessions 1 to 31, run by the 404Next 3.00 on the
unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card (pad A1 holds a sample).
- Headphones, for steps 6 and 7 only.
- The session folder, `out/wsp-probe-32/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-32/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-32/card/404NEXT
  python3 scripts/wsp-probe.py session32 -o out/wsp-probe-32/session32.txt \
      --asm out/wsp-probe-32/card/404NEXT/PROBE.IN
  cp out/wsp-probe-32/build/probe/BROWSER.BIN out/wsp-probe-32/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off. Press **DJFX LOOPER** (the
   fifth effect button, [the picture](wsp-probe-effect-buttons.png)): it lights. Don't touch the knobs.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. It counts to `15`, then shows `End`. `E`
   and a number instead: note it; the results up to there are still written. The same number for more than thirty
   seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] **The listen.** Plug in the headphones with the volume low. DJFX LOOPER still lit (if not, press it). Turn
   CTRL 3 fully left (`oFF`) and CTRL 2 (SPEED) to 12 o'clock (the display shows `0.0` or close). Play pad A1: do you
   hear the sample, or silence? Then turn SPEED fully right (`1.0`) and play A1 again: sample or silence?
7. [ ] With SPEED fully right, hold pad A1 and, while it plays, turn CTRL 3 fully right (`on`), then let go of the
   pad: does the sound keep repeating? Turn SPEED to 12 o'clock while it repeats: does it stop, freeze on a buzz,
   or slow down? Then fully left (`-1.0`): backward? Turn CTRL 3 back to `oFF`.
8. [ ] The effect check: press DJFX LOOPER to switch it off, then on and off again. Then switch off.
9. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-32/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and what you heard at steps 6 and 7.

`PROBE.OUT` holds 1.07's program and working RAM read back from the chip (MARK 1 and MARK 15), so it stays out of
git.

## What each part asks

The model's answers for marks 3 to 14 are in `out/wsp-probe-32/model-prediction.txt`.

| MARK | Steps | Question |
|---|---|---|
| 1 | Nothing written: twice, core 1's working RAM to 0x303F, the ports 0x300–0x31F and steps 0–127 | Is the Looper's table on the chip the emulator's (two write words, no read word)? |
| 2 | Core 1 cleared; words set eight times | Did they land? |
| 3–9 | The Looper's table as 1.07 left it; each sample a count stored at 0x308, an address put in the second register, a kind-0 step at 0x20A, and 0x30A–0x30C loaded; read at 10, 100 and 500 ms. Variants: the fraction 0, ¾ (4, 5); 1000 words further (6); the step at 0x210, ports 0x310–0x312 (7); no kind-0 step (8); the step right after the address (9) | Does the kind-0 step ask for a read? The model: the first port gets the count from 6 samples before, the second from 7, the third the fraction at the top of the word (0x40000000 for half); 1006 and 1007 samples at mark 6; with no step (8) the ports keep reading at mark 6's address |
| 10 | Delay's table written (its control word ends in C), then as mark 7 | Does the request work under Delay's table too? |
| 11–14 | Format 01 with both operands in the ring: 0x50000000 stored at ring 0x010 and 0x20000800 at ring 0x044 in the same sample, then a load from one and a latch (C, or B) from the other, both orders; the registers read back | Does each operand take its own ring word (the model's guess: X 0x50000000 and X × V 0x14000000 at mark 11), or do they share one? |
| 15 | Core 1 put back, and read back | Did the restore work? |
