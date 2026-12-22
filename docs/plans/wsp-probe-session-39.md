# WSP probe, session 39 on the SP-404A

The thirty-ninth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the sixteenth
for the [WSP run milestone](wsp-run-milestone.md) (step 16). Core 1 runs Filter+Drive whenever no effect is on. On
the core model, its output words hold a steady offset with silence in: 0x0044A360 at 0x214 and 0x0044A358 at 0x216,
about 0.2% of full scale. The emulator takes it out with a 5 Hz high-pass, as the unit's coupled outputs would. This
session reads those words on the chip, to see whether the offset is the chip's or the model's. It takes about five
seconds. **No effect on, nothing playing.** Nothing is written to the chip. Nothing is flashed: the probe is the same
file as in sessions 1 to 38, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-39/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-39/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-39/card/404NEXT
  python3 scripts/wsp-probe.py session39 -o out/wsp-probe-39/session39.txt \
      --asm out/wsp-probe-39/card/404NEXT/PROBE.IN
  cp out/wsp-probe-39/build/probe/BROWSER.BIN out/wsp-probe-39/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off, every effect off, and don't
   play a pad.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. It counts to ` 4`, then shows `End`.
   Don't touch anything meanwhile. `E` and a number instead: note it; the results up to there are still written.
   The same number for more than thirty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press one effect button to switch it on, then off ([the
   picture](wsp-probe-effect-buttons.png)). Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-39/`, put the browser
   back and delete the probe's files. Tell me the display at step 4.

`PROBE.OUT` holds 1.07's program and working RAM read back from the chip (MARK 1), so it stays out of git.

## What each part asks

| MARK | Read | The model's answer |
|---|---|---|
| 1 | Core 1's program and working RAM; words 0x200–0x21F | Filter+Drive at its stored settings, as the emulator holds it |
| 2–4 | Words 0x200–0x21F every 50 ms, 3 s in all | 0x214: 0x0044A360 and 0x216: 0x0044A358 at every read; the input words 0x205 and 0x207: 0 |

The model's words are in `out/wsp-probe-39/model-prediction.txt`. It holds only what Filter+Drive stores, so the
other words read 0 there. On the chip, something outside core 1's program writes 0x200–0x243 (session 1, most likely
core 0), so they may hold other values.

- If 0x214 and 0x216 read the model's values, the offset is the chip's own. Then the high-pass stays, standing in
  for the outputs' coupling or for core 0.
- If they read 0, or something else steady, the model misreads a step that Filter+Drive runs with silence in.
  Mark 1's program, set beside the emulator's, shows whether it is the same program and settings.
- If the input words aren't 0, the offset may come in with the input, and the model should be fed that too.
