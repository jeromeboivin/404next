# WSP probe, session 41 on the SP-404A

The forty-first run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the
eighteenth for the [WSP run milestone](wsp-run-milestone.md) (step 18), and the second for core 0. Core 0's
program (the mixer) has three forms of format 10, a register write made when a condition holds, that the probe
hasn't measured: 0x8200 (the second register = B) and 0x9060 (the third = the coefficient << 16) under condition 8
(not negative), and 0x8400 (the second = itself) under condition 1 (always). They are 10 of its steps. This session
runs each in our own programs on core 1, with its condition holding and not. It takes about five seconds. **No
effect on, nothing playing.** Core 0 isn't touched. Nothing is flashed: the probe is the same file as in sessions 1
to 40, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-41/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-41/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-41/card/404NEXT
  python3 scripts/wsp-probe.py session41 -o out/wsp-probe-41/session41.txt \
      --asm out/wsp-probe-41/card/404NEXT/PROBE.IN
  cp out/wsp-probe-41/build/probe/BROWSER.BIN out/wsp-probe-41/card/404NEXT/BROWSER.BIN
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
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-41/`, put the browser
   back and delete the probe's files. Tell me the display at step 4.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 8), so it stays out of git.

## What each part asks

Each part sets X = 0x30000000, the result X × 0.5 (0x18000000), the third register 0x08000000, then the second
register (the last register write, which the condition tests), C, R and B = 0x01234567, runs the step under test,
and stores the result, the second and the third register at 0x260–0x262.

| MARK | Asks | The model's answer (result, second, third) |
|---|---|---|
| 1 | The words set and read back | 0x2F0–0x2F5 as written, 0x264–0x265 0x5A5A5A5A |
| 2 | 0x8200, condition 8, the second register 0x10000000 | 0x18000000, 0x01234567 (B), 0x08000000 |
| 3 | 0x8200, condition 8, the second register 0xA0000000 | 0x18000000, 0xA0000000, 0x08000000 |
| 4 | 0x8400, condition 1 | 0x18000000, 0x10000000, 0x08000000 |
| 5 | 0x8400, condition 1, address bits 9–4 = 3; the second stored at 0x264 and 0x265 two and three steps after | as 4; 0x264–0x265: 0x10000000 |
| 6 | 0x9060 coefficient 0x1234, condition 8, the second register 0x10000000 | 0x18000000, 0x10000000, 0x12340000 |
| 7 | 0x9060, condition 8, the second register 0xA0000000 | 0x18000000, 0xA0000000, 0x08000000 |
| 8 | Core 1 put back | 1.07's program, as before MARK 1 |

The model's answers are also in `out/wsp-probe-41/model-prediction.txt`.

- Marks 2, 4 and 6 test what each form writes; 3 and 7 that the condition stops it.
- If mark 4's second register isn't 0x10000000, 0x8400 isn't "the second plus nothing" in format 10: the addend 4
  or select 0 means something else there.
- If 0x264–0x265 still read 0x5A5A5A5A in mark 5, format 10 jumps as format 11 does. Core 0's steps only carry a 1
  there, which wouldn't skip a step either way.
