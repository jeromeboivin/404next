# WSP probe, session 37 on the SP-404A

The thirty-seventh run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the
fourteenth for the [WSP run milestone](wsp-run-milestone.md) (step 14). In sessions 34 and 36, a copy of 0x7FFFFFFF
(X × 0.5 × 2) read 0x7FFFFFFF on the chip and 0x7FFFFFFE on the model. The model shifts X × the coefficient right
by 15 (rounding down), then applies the scale. This session asks how a product really drops its low bits, with
products that fall between two integers. It touches the lowest bits of every effect. It takes about fifteen
seconds. **No effect on.** Nothing is flashed: the probe is the same file as in sessions 1 to 36, run by the
404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-37/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-37/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-37/card/404NEXT
  python3 scripts/wsp-probe.py session37 -o out/wsp-probe-37/session37.txt \
      --asm out/wsp-probe-37/card/404NEXT/PROBE.IN
  cp out/wsp-probe-37/build/probe/BROWSER.BIN out/wsp-probe-37/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off and every effect off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. It counts to `12`, then shows `End`.
   Don't touch anything meanwhile. `E` and a number instead: note it; the results up to there are still written.
   The same number for more than thirty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press one effect button to switch it on, then off ([the
   picture](wsp-probe-effect-buttons.png)). Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-37/`, put the browser
   back and delete the probe's files. Tell me the display at step 4.

`PROBE.OUT` holds 1.07's program and working RAM read back from the chip (MARK 12), so it stays out of git.

## What each part asks

Mark 1 clears core 1's program and sets the X words at 0x2F9–0x2FF, eight times each with a pause, so both banks
of 0x200–0x37F hold them (session 2). Each of marks 2–11 then runs a few steps of our own:
1. X is loaded.
2. The product X × the coefficient × the scale goes into the result (format 00, bit 15).
3. The result is written to the second register (0x0070).
4. The result and the second register are stored at 0x260 and 0x261.

What each reading gives for the result (the second register should be the same):

| MARK | Product | A: round down, then scale (the model) | B: scale, then round down | C: round, then scale | D: scale, then round | E: toward 0, then scale |
|---|---|---|---|---|---|---|
| 2 | 3 × 0.5 × 1 (1.5) | 1 | 1 | 2 | 2 | 1 |
| 3 | 5 × 0.5 × 1 (2.5) | 2 | 2 | 3 | 3 | 2 |
| 4 | −3 × 0.5 × 1 (−1.5) | −2 | −2 | −1 | −1 | −1 |
| 5 | 3 × −0.5 × 1 (−1.5) | −2 | −2 | −1 | −1 | −1 |
| 6 | 3 × 0.5 × 2 (3) | 2 | 3 | 4 | 3 | 2 |
| 7 | 3 × 0.5 × 16 (24) | 16 | 24 | 32 | 24 | 16 |
| 8 | 0x7FFFFFFF × 0.5 × 2 | 0x7FFFFFFE | 0x7FFFFFFF | 0x7FFFFFFF | 0x7FFFFFFF | 0x7FFFFFFE |
| 9 | 0x4000 × 2⁻¹⁵ × 2 (1) | 0 | 1 | 2 | 1 | 0 |
| 10 | −1 × 2⁻¹⁵ × 1 | −1 | −1 | 0 | 0 | 0 |
| 11 | 0x12345679 × 0.5 × 1 | 0x091A2B3C | 0x091A2B3C | 0x091A2B3D | 0x091A2B3D | 0x091A2B3C |
| 12 | Core 1 put back, and read back | as at boot | | | | |

Session 36's 0x7FFFFFFF already rules out A and E. Rounding a half to even would give 2 at both marks 2 and 3. The
model's answers (`out/wsp-probe-37/model-prediction.txt`) are column A. Mark 1 also reads the words back: they
should hold all 32 bits, low byte included.
