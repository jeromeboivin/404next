# WSP probe, session 42 on the SP-404A

The forty-second run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the
nineteenth for the [WSP run milestone](wsp-run-milestone.md) (step 19), and the third for core 0. Core 0's program
(the mixer) has five forms of format 01 with a register write that the probe hasn't measured: 0x4073, 0x4079,
0x407B, 0x417B and 0x4600, in 10 steps. Each multiplies B, the second or the third register by V (C's top half) and
writes the second register, while its two operands load X, B or C, one of them from the 16-bit area. This session
runs each in our own programs on core 1, the way core 0 does. It takes about five seconds. **No effect on, nothing
playing.** Core 0 isn't touched. Nothing is flashed: the probe is the same file as in sessions 1 to 41, run by the
404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-42/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-42/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-42/card/404NEXT
  python3 scripts/wsp-probe.py session42 -o out/wsp-probe-42/session42.txt \
      --asm out/wsp-probe-42/card/404NEXT/PROBE.IN
  cp out/wsp-probe-42/build/probe/BROWSER.BIN out/wsp-probe-42/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off, every effect off, and don't
   play a pad.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. It counts to ` 8`, then shows `End`.
   Don't touch anything meanwhile. `E` and a number instead: note it; the results up to there are still written.
   The same number for more than thirty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press one effect button to switch it on, then off ([the
   picture](wsp-probe-effect-buttons.png)). Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-42/`, put the browser
   back and delete the probe's files. Tell me the display at step 4.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 8), so it stays out of git.

## What each part asks

Each part sets X = 0x30000000, the result X × 0.5 (0x18000000), the third register 0x08000000, the second
0x10000000, C = 0x20000000 (V = 0.25), R and B = 0x01234567, runs the step under test, and stores the result, the
second and the third register at 0x260–0x262; then X at 0x263 and X × V at 0x264, which show what the step's own
loads left in X and C. The area holds 0x4000 at 0x380 (C = 0x40000000, V = 0.5) and 0x0800 at 0x381.

| MARK | The step | The model's answer (result, second, third, X, X × V) |
|---|---|---|
| 1 | The words set and read back | as written |
| 2 | 0x4073 (B × V; the second = the result), ×2; X from 0x2F6 (0x04000000), C from 0x380 | 0x0091A2B3, 0x18000000, 0x08000000, 0x04000000, 0x02000000 |
| 3 | 0x4079 (the second × V; the second = the result), ×2; the same loads | 0x08000000, 0x18000000, 0x08000000, 0x04000000, 0x02000000 |
| 4 | 0x407B (the third × V; the second = the result), ×2; the same loads | 0x04000000, 0x18000000, 0x08000000, 0x04000000, 0x02000000 |
| 5 | 0x417B (the third × V; the second = the result + X), ×1; B from 0x2F7, C from 0x380 | 0x02000000, 0x48000000, 0x08000000, 0x30000000, 0x18000000 |
| 6 | 0x4600 (the second = itself); C from 0x2F4 (0x60000000), X from 0x381 | 0x18000000, 0x10000000, 0x08000000, 0x08000000, 0x06000000 |
| 7 | 0x4073, ×2; the result stored at 0x266, C from 0x380 | as 2 but X 0x30000000 and X × V 0x18000000; 0x266: 0x18000000 |
| 8 | Core 1 put back | 1.07's program, as before MARK 1 |

The model's answers are also in `out/wsp-probe-42/model-prediction.txt`. The model takes the product with C as it
stood before the step's own load into C (V = 0.25), and the register write with the result as it stood before the
step's own product.

- If a product reads twice the model's (marks 2–5), it took V from the C the step loads itself (0.5), not the
  one before.
- If the second register reads the step's own product, not 0x18000000 (marks 2–4), the write takes the new result.
- If mark 5's second register isn't 0x48000000, X there isn't the X before the step, or the addend means something
  else in format 01.
- Mark 6's X × V shows whether the C loaded by its first operand landed (V = 0.75).
