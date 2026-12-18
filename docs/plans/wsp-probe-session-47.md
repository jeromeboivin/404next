# WSP probe, session 47 on the SP-404A

The forty-seventh run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the
twenty-fifth for the [WSP run milestone](wsp-run-milestone.md) (step 25). Four of 1.07's MFX still make the core model
guess, each on one thing (`wsp.md`, "1.07's 29 effects on the core model"). This session measures all four:

1. **Read requests at ten ports** (MFX 20 CHROMATIC PS and 21 PITCH). A kind-0 step at 0x20A–0x21F asks the delay
   memory for the word at the second register's address; sessions 32 and 35 measured 0x20A, 0x20D, 0x210 and 0x213.
   MFX 21 uses 0x20C, 0x20F, 0x212, 0x215, 0x218 and 0x21B, and MFX 20 0x216, 0x219, 0x21C and 0x21F. Each is read
   here as session 35 read the others.
2. **Format 11 0xC200** (MFX 11 OCTAVE): a jump on a condition that also writes the second register (= B).
3. **The third register × 0.125 with a negative third register** (MFX 16 VINYL SIM). Session 46 measured it
   positive.

It takes about fifteen seconds. **DJFX LOOPER on**, so core 1 holds the table 1.07 gives it (the requests read the
delay memory through it); no knob to turn, nothing to listen to. Core 0 is only read. Nothing is flashed: the probe is
the same file as in sessions 44 to 46, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-47/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-47/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-47/card/404NEXT
  python3 scripts/wsp-probe.py session47 -o out/wsp-probe-47/session47.txt \
      --asm out/wsp-probe-47/card/404NEXT/PROBE.IN
  cp out/wsp-probe-47/build/probe/BROWSER.BIN out/wsp-probe-47/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off. Press **DJFX LOOPER** (the
   fifth effect button, [the picture](wsp-probe-effect-buttons.png)): it lights. Don't touch the knobs.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. It counts to `17`, then shows `End`. `E`
   and a number instead: note it; the results up to there are still written. The same number for more than thirty
   seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DJFX LOOPER to switch it off, then on and off again. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-47/`, put the browser
   back and delete the probe's files. Tell me the display at step 4.

`PROBE.OUT` holds 1.07's working RAM (MARK 1) and program (MARK 17) read back from the chip, so it stays out of git.

## What each part asks

**Marks 2–11, the ports.** As in session 35: each sample a count goes up 0x2000 and is stored at the write port 0x308
(and at 0x27F); the second register is set to 0x20002800 (0x308's word + 2, half a word), then the kind-0 step at the
port; the three words from the port's 0x3xx up are copied to 0x260–0x262. Read 10, 100 and 500 ms in.

| MARK | Port | The model's answer at 0x260–0x262 |
|---|---|---|
| 1 | The words set and the Looper's table read | as written; the table as session 35 read it |
| 2, 3, 4 | 0x20C, 0x20F, 0x212 | the count from 7 samples before, then 0 and 0 |
| 5–11 | 0x215, 0x216, 0x218, 0x219, 0x21B, 0x21C, 0x21F | the count from 7 samples before, the count from 8, 0x40000000 |

Session 35's ports gave the count from 7 samples before, the next 8, the third 0x40000000 (the fraction, half a
word). For 0x20C, 0x20F and 0x212, the model's second and third words are 0 because it keeps the Looper's own
requests at 0x20D, 0x210 and 0x213 standing after its program is cleared, and those overwrite them. If the chip
gives 8 samples and 0x40000000 there, a request reads only in the sample it is made.

**Marks 12–16.** Each part sets X = 0x60000000, the result 0x30000000, the third and the second register (each the
coefficient << 16), C = 0x10001000, R = 0x40000000 and B = 0x04000000, then runs the steps and stores what they leave.

| MARK | The steps | The model's answer |
|---|---|---|
| 12 | 0xC200, code 8 (not negative), distance 4, the second register + 0x10000000: the second, the third, then 0x264 and 0x265 (stored in the steps a jump skips; 0x5A5A5A5A before) | 0x04000000, 0x08000000; 0x5A5A5A5A, 0x5A5A5A5A (it jumped) |
| 13 | The same, the second register − 0xA0000000 | 0x04000000, 0x08000000; 0x30000000, 0x30000000 (no jump) |
| 14 | 0x000A, no bit 15, coefficient 0, then 0x2000; then 0x006A with 0x2000; the third 0x80000000: the three results, the second, the third | 0xF0000000 three times; 0x20000000, 0x80000000 |
| 15 | The same, the third 0xC0000000 | 0xF8000000 three times; 0x20000000, 0xC0000000 |
| 16 | The same, the third 0xF8000000 | 0xFF000000 three times; 0x20000000, 0xF8000000 |
| 17 | Core 1 put back | 1.07's program, as before MARK 1 |

The model's answers are also in `out/wsp-probe-47/model-prediction.txt` (replayed on the core as the emulator leaves
it with DJFX LOOPER on).

- Marks 12 and 13: the model writes B to the second register whether the jump is taken or not, as format 00 would.
- Marks 14–16: the model takes the negative third register × 0.125 as it took a positive one. If the chip gives the
  magnitude, or 0, the product isn't signed.
