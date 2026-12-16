# WSP probe, session 23 on the SP-404A

The twenty-third run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the first for
the [WSP run milestone](wsp-run-milestone.md). 1.07's Filter+Drive (core 1, 260 steps) uses fields sessions 1–22
never measured in 155 of its steps. This session measures them, in the combinations Filter+Drive gives them
(counted by `scripts/wsp-fields.py`, not copied): kinds 5, 6 and 7; bits 1–0 of the first halfword; format 00's bits
7, 8, 9 and 12; the K input; and whether format 10's code 6 is an overflow. It takes about half a minute. Nothing is
flashed: the probe is the same file as in sessions 1 to 22, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-23/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-23/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-23/card/404NEXT
  python3 scripts/wsp-probe.py session23 -o out/wsp-probe-23/session23.txt \
      --asm out/wsp-probe-23/card/404NEXT/PROBE.IN
  cp out/wsp-probe-23/build/probe/BROWSER.BIN out/wsp-probe-23/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `32`) for about half a minute,
   then `End`. `E` and a number instead: note it; the results up to there are still written. The same number for
   more than twenty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-23/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 32), so it stays out of git.

## What each part asks

Core 1's program is cleared (64 steps) before every fill. Words written twelve times each, so each lands in both
banks: 0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F4 = 0, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000, 0x2F7 =
0x20000000 (the operand of the steps under test).

The full observer (marks 3–31), one step under test per mark: the ring and 0x200–0x2EF filled with 0x00C3C300,
0x2F7 put back, the result words filled with 0x005A5A00. Then X loaded (0x60000000), the result 0x30000000 (marks
29 and 31: 0x7FFFFFFF, a product that saturates), the second register 0x10000000, a plain step, **the step under
test**, a plain step, stores 1, 2, 3 (the result, the second and third registers) at 0x300–0x302, and X × 1 at 0x303.
Read: 0x2F0–0x303 three times, then every word of 0x000–0x2EF that changed.

| MARK | Step under test | Question |
|---|---|---|
| 1, 2 | Core 1 cleared; the words written and read back | Did they land as planned? |
| 3 | A plain step | The baseline |
| 4–7 | Kind 4, 5, 6, 7 at 0x2F7, bits 6–4 = 7, bit 15 clear, coefficient 0 | Do kinds 5–7 load X, store, or write a register? |
| 8–10 | Kinds 5, 6, 7 at 0x2F7, bit 15 set, coefficient 0x4000 | The same, with a product |
| 11–13 | Kinds 5, 6, 7 at ring 0x010, bit 15 clear | Do they write the ring (or reach the delay memory)? |
| 14–19 | Bits 1–0 = 1, 2, 3 with the second register, K or X as input, bit 15 clear, coefficient 0 | What do bits 1–0 do? |
| 20–23 | Bits 8, 9, 12 and 7 alone, with bits 6–4 = 7, bit 15 clear | Do they change the second-register write, or the result? |
| 24–27 | Bits 8, 9 and 8, 9 with the result as input, bit 15 set; bit 12 with the second register as input | Do they add the product to something: the sums? |
| 28 | K as input, bits 6–4 = 7, bit 15 set, kind 2 at 0x2F7 | K this session, and the store of the second register |
| 29–31 | Format 10 0x8060 = 0x4000 at 0x006 after a saturating product, after one that doesn't; at 0x00E after one that does | Is code 6 an overflow (and E its opposite)? |
| 32 | Core 1 put back, and read back | Did the restore work? |
