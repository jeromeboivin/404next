# Hardware test: what the drums cost a real SP-404A

It answers the question [drums-performance.md](drums-performance.md) leaves open: how much of each audio block 1.07 and
the drums really take, and how late a block can be before the sound breaks. About 20 minutes. Not run yet.

The drums in it are a test build with a stopwatch, never released. The emulator passes its test
(`tests/drums_measure.rs`) and the flash gate; no real machine has run it. It writes its figures to the card: nothing
to copy from the display, but note what you **hear**.

## What you need

- The SP-404A on its AC adaptor, and an SD card it formatted, **backed up first**.
- 12 long samples on one bank, GATE off, so that they ring on when tapped one after another: on the owner's card, bank C,
  twelve mono notes of 30 seconds. Say so if you use stereo ones: they cost more.
- Pads B4 and B5 empty.
- The test folder, `out/hardware-test-drums/` (not in git): `sp404sx_up.bin` (SHA-256 `30dec789…`) and `404NEXT/`, with
  `BROWSER.BIN` (`cd3346e9…`), the test build `DRUMS.PLG` (`2a850f2c…`) and the two other plugins. To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin -o ../out/hardware-test-drums/sp404sx_up.bin
  python3 src/firmware/drums/measure.py ../out/hardware-test-drums/404NEXT
  ```
  then move `BROWSER.BIN`, `SIDECHN.PLG` and `STEPS.PLG` into `404NEXT/`, and leave the other `DRUMS.PLG` out.

To go back afterwards: flash 3.00 again and put its `BROWSER.BIN` back. This update file and 3.00's `BROWSER.BIN` don't
work together.

## The buttons of the test, on the drums' page

| Button | What it does |
|---|---|
| **QUANTIZE** | Writes a line of figures to `/404NEXT/DRTEST.TXT` and starts them afresh. The display shows its number: `S 1`, `S 2`… |
| **MARK** | Shows the next figure: A, B the mixer (mean, longest); C, D the drums; E, F both; G blocks lost; H restarts; L the limit; U a bounce. From 100 on, without the letter |
| **LENGTH** | Starts the search for the limit, or stops it. During it, MARK goes on to the next length |

## 1. Install

- [ ] Copy `sp404sx_up.bin` to the card's root. Power on with the card in: `UPd`, then `Fin`.
- [ ] Power off. On the computer, delete `sp404sx_up.bin` from the card and copy the folder `404NEXT` to its root.
- [ ] Card back in, power on. **SHIFT + SUB PAD** twice, keeping SHIFT held: `P 1`, the drums.

If the drums don't open or the machine stops, take the card out and power on: without the card none of this is loaded.

## 2. The measurements

Turn the volume to a moderate level. Wait at least 3 seconds before each QUANTIZE.

| | Do | Then | Expected (estimated) |
|---|---|---|---|
| - [ ] 1 | Nothing: silence | QUANTIZE: `S 1` | mixer 24, longest 26; drums 0 |
| - [ ] 2 | CANCEL (back to 1.07's page), BANK C. Tap the 12 pads one after another: all ring on. SHIFT + SUB PAD once: the drums | QUANTIZE: `S 2` | mixer 34, longest 43 |
| - [ ] 3 | CANCEL. **Hold DEL, then press CANCEL**: all the pads stop at once. SHIFT + SUB PAD. **A click as they stopped?** | QUANTIZE: `S 3` | mixer's longest 90 |
| - [ ] 4 | LENGTH: a steady tone, `L40` rising by 2 every two seconds. **Press LENGTH at the first click or change in the tone**, and note the number. It stops by itself when a block is lost | QUANTIZE: `S 4` | unknown: this is the limit |
| - [ ] 5 | Step 4 again, to check | QUANTIZE: `S 5` | the same, within 2 |
| - [ ] 6 | PATTERN SELECT + pad 2, then SUB PAD: pattern 2 plays, 10 seconds | QUANTIZE: `S 6` | drums 30, longest 53; both, longest 79 |
| - [ ] 7 | PATTERN SELECT + pad 6, 10 seconds | QUANTIZE: `S 7` | drums 28, longest 48 |
| - [ ] 8 | PATTERN SELECT + pad 4; hold HOLD, then pad 5 too, 10 seconds | QUANTIZE: `S 8` | drums 22, longest 45 |
| - [ ] 9 | PATTERN SELECT + pad 2. CANCEL; tap the 12 pads; listen 5 seconds. **Any click?** SHIFT + SUB PAD | QUANTIZE: `S 9` | drums 36, longest 59; both, longest 93 |
| - [ ] 10 | CANCEL. Hold DEL, then press CANCEL. **A click as they stopped?** SHIFT + SUB PAD | QUANTIZE: `S10` | both, longest 130: over a block |
| - [ ] 11 | CANCEL. RESAMPLE, REC, BANK B, pad 4, REC (`rEC`), BANK C, 11 pads one after another, 5 seconds, REC. Play B4: **is it clean?** SHIFT + SUB PAD | QUANTIZE: `S11` | drums 28; the longest again at the stop |
| - [ ] 12 | SUB PAD: stop. RESAMPLE, BANK B, pad 5, REC: a bounce. Wait until `bnC` is gone | QUANTIZE: `S12` | bounce 18 to 50. The emulator counts one restart here |

**DEL before CANCEL, never the other way round:** CANCEL held, then DEL, opens 1.07's page to delete everything (`dAL`). If
you see it, press CANCEL.

In the search the panel may answer late, or not at all, near the end: the machine has no time left for it. Wait: it ends
by itself, at 100 at the latest. Don't take the card out or switch off meanwhile. If nothing answers for a minute after the
tone stopped, switch off.

- [ ] Wait 5 seconds after the last QUANTIZE, power off, and copy `404NEXT/DRTEST.TXT` from the card.

## 3. What to send back

- `DRTEST.TXT`.
- The number where you heard the tone break (steps 4 and 5), and clicks in the other steps.

## Reading it

- **The limit L against "both longest".** Step 9 under L: the drums and 12 ringing pads fit. Over it: they don't, and the
  optimisations of drums-performance.md are needed. Step 10 is expected over it; whether it is heard is the question.
- **"lost"** counts whole blocks that never came. **"block to block"** is normally 100 and a little.
- **Drums, measured against estimated:** the ratio corrects every other figure for the drums.
- **The second line** gives the clock (FRQCR: x104 is 200 MHz, x003 133 MHz), the caches (CCR1) and the SDRAM's settings,
  which the bootloader chooses. **The third** times 1,024 reads from the SDRAM and from the cache: a line takes
  (SDRAM − cache) × 48 ÷ 1,024 cycles, 36 in the estimates.
