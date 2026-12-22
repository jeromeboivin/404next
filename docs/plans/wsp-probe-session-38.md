# WSP probe, session 38 on the SP-404A

The thirty-eighth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the
fifteenth for the [WSP run milestone](wsp-run-milestone.md) (step 15). Session 37 found that a product with a Q15
coefficient applies its scale before it drops its low bits. A product with C's low half (first halfword bits 1–0 = 1
or 3, with bit 15: an unsigned 16-bit fraction, a shift of 16) takes another path, which no session has tried at a
scale above ×1. Isolator has six such steps at ×4, the one guess any of 1.07's five effects still meets on the model.
This session tries that path at ×1, ×2, ×4 and ×16. It takes about fifteen seconds. **No effect on.** Nothing is
flashed: the probe is the same file as in sessions 1 to 37, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-38/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-38/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-38/card/404NEXT
  python3 scripts/wsp-probe.py session38 -o out/wsp-probe-38/session38.txt \
      --asm out/wsp-probe-38/card/404NEXT/PROBE.IN
  cp out/wsp-probe-38/build/probe/BROWSER.BIN out/wsp-probe-38/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off and every effect off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. It counts to `11`, then shows `End`.
   Don't touch anything meanwhile. `E` and a number instead: note it; the results up to there are still written.
   The same number for more than thirty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press one effect button to switch it on, then off ([the
   picture](wsp-probe-effect-buttons.png)). Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-38/`, put the browser
   back and delete the probe's files. Tell me the display at step 4.

`PROBE.OUT` holds 1.07's program and working RAM read back from the chip (MARK 11), so it stays out of git.

## What each part asks

Mark 1 clears core 1's program and sets the words at 0x2F0–0x2FF, eight times each with a pause, so both banks of
0x200–0x37F hold them (session 2). Each of marks 2–10 then runs a few steps of our own:
1. C and B are latched and X is loaded.
2. The second and third registers are set to 0.
3. The product goes into the result.
4. The result, the second and the third register are stored at 0x260–0x262.

What each reading gives for the result:

| MARK | First halfword | Product | Scale first, then shift (the model) | Shift first, then scale |
|---|---|---|---|---|
| 2 | 0x0001 | X 3 × C low 0x8000 × 1 (1.5) | 1 | 1 |
| 3 | 0x0001 | 3 × 0x8000 × 2 (3) | 3 | 2 |
| 4 | 0x0001 | 3 × 0x8000 × 4 (6) | 6 | 4 |
| 5 | 0x0001 | 3 × 0x8000 × 16 (24) | 24 (0x18) | 16 |
| 6 | 0x0001 | −3 × 0x8000 × 4 (−6) | −6 | −8 |
| 7 | 0x0071 | as mark 4, the result written to the second register | 6 | 4 |
| 8 | 0x0003 | B 3 × C low 0x8000 × 4 (6) | 6 | 4 |
| 9 | 0x1073 | as mark 8, the result written to the third register | 6 | 4 |
| 10 | 0x0001 | 0x12345679 × C low 0x0001 × 4 (0x48D1.59E4) | 0x48D1 | 0x48D0 |
| 11 | | Core 1 put back, and read back | as at boot | |

Marks 7 and 9 use the forms Isolator uses (it has three of each at ×4). The registers should read 0 everywhere:
a register write takes such a result shifted right by 15 more (session 28), which leaves nothing of these small
values, so only the stored result tells the readings apart. The model's answers are in
`out/wsp-probe-38/model-prediction.txt`. If they hold, Isolator's six steps aren't a guess any more, and none of
1.07's five effects meets one.
