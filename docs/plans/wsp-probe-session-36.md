# WSP probe, session 36 on the SP-404A

The thirty-sixth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the thirteenth
for the [WSP run milestone](wsp-run-milestone.md) (step 13). In session 34, Voice Trans's step 262 stored 0x00300000
on the chip and 0 on the model. What it stores at ring 0x04B comes back the next sample as ring 0x04C, which steps
243, 247 and 253 read, so the word feeds itself. On the model that loop has three outcomes: once the word is 0 it
stays 0, from any positive value it goes to 0x00300000 within a sample, and a negative value stays as it is. The
emulator starts the core's data memory at 0, so it stays at 0, and Voice Trans then sounds different (about 1.5 times
louder on a 220 Hz sine). This session sets that word on the chip, to 0, then a negative value, then a positive one,
and watches what it does after each. It takes about ten seconds. **VOICE TRANS is on, as in session 34.** Nothing
is flashed: the probe is the same file as in sessions 1 to 35, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-36/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-36/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-36/card/404NEXT
  python3 scripts/wsp-probe.py session36 -o out/wsp-probe-36/session36.txt \
      --asm out/wsp-probe-36/card/404NEXT/PROBE.IN
  cp out/wsp-probe-36/build/probe/BROWSER.BIN out/wsp-probe-36/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off. Press **VOICE TRANS** (the
   second effect button, [the picture](wsp-probe-effect-buttons.png)): it lights. Turn **CTRL 1 (FORMANT) fully
   left**, **CTRL 2 (EFFECT LEVEL) fully right** and **CTRL 3 (DIRECT LEVEL) fully left**.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. It counts to `10`, then shows `End`.
   Don't touch anything meanwhile. `E` and a number instead: note it; the results up to there are still written.
   The same number for more than thirty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press VOICE TRANS to switch it off, then on and off again. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-36/`, put the browser
   back and delete the probe's files. Tell me the display at step 4.

`PROBE.OUT` holds 1.07's program, working RAM and data memory read back from the chip (MARK 1, 2 and 10), so it
stays out of git.

## What each part asks

1.07's program is left as it is but for its last step (1073, the end), which moves to 1109. Our own steps fill
1073–1104 and, at the end of each pass, copy eight ring words to 0x2E0–0x2E7:
- what step 262 stores (0x04B) and what steps 243, 247 and 253 read (0x04C, last sample's 0x04B);
- what steps 246 and 230 store (0x04A, 0x04D);
- the counter, the length and the two read phases (0x04F, 0x052, 0x056, 0x058), as in session 34.

Steps 1105–1108 are fillers until a part writes them as a load of 0x2F0, a copy and a store at ring 0x04B. That
store runs after step 262's own, so the next sample's 0x04C is the word at 0x2F0. It is left for 20 ms, then taken
out, and the loop runs on by itself.

The model's answer (`out/wsp-probe-36/model-prediction.txt`, started from the chip's 0x00300000) for the first two
words:

| MARK | Steps | The model's answer |
|---|---|---|
| 1 | Nothing written: working RAM, the ports, 0x2E0–0x2E7, steps 1060–1109, the ring 0x000–0x1FF | Voice Trans as 1.07 runs it, ending at step 1073 |
| 2 | Our copy steps written, last to first, then the end at 1109; steps 1060–1109 read back | They land |
| 3 | Read every 50 ms for 1 s | 0x00300000, 0x00300000 at every read, as in session 34 |
| 4–5 | 0x04B forced to 0, then 1 s | 0, 0 from then on: the loop stays at 0 |
| 6–7 | Forced to 0xF0000000, then 1 s | 0xF0000000 from then on: a negative value stays |
| 8–9 | Forced to 0x01000000, then 1 s | 0x00300000 again, at every read |
| 10 | Core 1 put back, and read back | Its program and working RAM as at boot |

The other words: 0x04A 0x00300000 and 0x04D 0 throughout, the counter 0x7FFFFFFE, the length moving by 0x03FFE000
a sample, the phases within 0–0x00F80000. If the chip's word also stays at 0 after mark 4, the model's rules for
the loop are the chip's, and only the emulator's starting memory differs: then the fix is in what the emulator's
data memory holds when an effect starts. If it comes back to 0x00300000, a rule in steps 243–262 differs.

The last part leaves the word positive, so Voice Trans is left as 1.07 had it. Mark 1's ring read also shows what
the chip's data memory holds while Voice Trans runs, for comparison with the emulator's.
