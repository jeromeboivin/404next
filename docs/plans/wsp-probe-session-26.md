# WSP probe, session 26 on the SP-404A

The twenty-sixth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the fourth for
the [WSP run milestone](wsp-run-milestone.md). With session 25's findings in the model, Filter+Drive passes signal
in the runner but 45–55 dB too quietly, as a band-pass, and with an offset in silence. Two things left open sit on
that path: values 3, 6 and 7 of bits 10–8, the register write's addend; and kind 7's change to R. It takes about
thirty seconds. Nothing is flashed: the probe is the same file as in sessions 1 to 25, run by the 404Next 3.00 on
the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-26/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-26/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-26/card/404NEXT
  python3 scripts/wsp-probe.py session26 -o out/wsp-probe-26/session26.txt \
      --asm out/wsp-probe-26/card/404NEXT/PROBE.IN
  cp out/wsp-probe-26/build/probe/BROWSER.BIN out/wsp-probe-26/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `26`) for about thirty seconds,
   then `End`. `E` and a number instead: note it; the results up to there are still written. The same number for
   more than thirty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-26/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 26), so it stays out of git.

## What each part asks

Words written eight times each: R, B and C sources 0x2F1 = 0x02000000, 0x2F2 = 0x04000000, 0x2F6 = 0x08000000;
kind 7 sources 0x2F3 = 0x00330000, 0x2F4 = 0x00880000, 0x2F8 = 0x12340000; X 0x2F5 = 0x60000000; test words 0x2F9 =
0x00ABC000, 0x2FA = 0x00DEF000. Then steps 0–2 stay for the whole session: the third register goes up by 0x100 a
sample and is stored in ring word 0. The ring's base moves by one a sample, so the ring fills with a ramp: every
word differs, and a word's value says how many samples ago it was written, which is its relative address.

From step 3, each part stores what it reads in its own word from 0x300 (the text file names them): the count, R
and B at the start of the pass; any ring words it loads; then, from X = 0x60000000, the result 0x30000000 and the
second register 0x10000000, the steps under test; then the result, the second and third registers, X, R, X × V
and B. Read twice.

| MARK | Steps under test | Question |
|---|---|---|
| 1–3 | Core 1 cleared; the words written and read back; the ramp started and the ring read | Did they land as planned, and is the ring a ramp? |
| 4, 5 | Kind 7 at ring 0x0C3, at 0x0E3, as in session 25 | Which ring word does R take? |
| 6 | R set to 0x02000000 by kind 6, then kind 7 at ring 0x0C3 | Does kind 7 change a known R in the same pass? |
| 7–9 | The same, kind 7 at 0x2F3, 0x2F4, 0x2F8 (C = 0x00330000, 0x00880000, 0x12340000) | Does where R comes from follow C? |
| 10 | Kind 7, then kind 5, as session 25's parts 11–16 | Does a kind 5 after it undo the change? |
| 11 | Kind 7 twice | Which one counts? |
| 12 | Kind 7, R read at the next step and two steps on | When does the change land? |
| 13–15 | Bits 10–8 = 3, 6, 7, alone, with C 0x08000000, R 0x02000000, B 0x04000000 | What does each add? |
| 16–18 | The same with the result (bits 6–4 = 7) | Added, as values 1, 2, 4, 5 are? |
| 19 | 3 with bit 11 | Subtracted? |
| 20–22 | 3 with a kind 4 load, with a kind 5; 6 with a kind 4 (from 0x2FA = 0x00DEF000) | The old word or the one the step reads, as 1.07 pairs them? |
| 23, 24 | 7 with an unwritten product; with bits 1–0 = 2 and the product written | Is 7 this step's product? |
| 25 | 3 with the result × 0.5 written | Does the product change what 3 adds? |
| 26 | Core 1 put back, and read back | Did the restore work? |
