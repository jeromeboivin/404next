# Hardware test: what the drums cost a real SP-404A

It answers the question [drums-performance.md](drums-performance.md) leaves open: how much of each audio block 1.07 and
the drums really take, and how late a block can be before the sound breaks. About 20 minutes. Not run yet.

The drums in it are a test build with a stopwatch, never released. The emulator passes its test
(`tests/drums_measure.rs`) and the flash gate; no real machine has run it. It writes its figures to the card: nothing
to copy from the display, but note what you **hear**.

## What you need

- The SP-404A on its AC adaptor, and an SD card it formatted, **backed up first**.
- Bank A with a sample on each of its 12 pads, each at least 4 seconds long. Note whether they are mono or stereo.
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
| - [ ] 2 | CANCEL. Play all 12 pads together, hold 3 seconds, let go. SHIFT + SUB PAD, back to the drums | QUANTIZE: `S 2` | mixer 34, longest 43 |
| - [ ] 3 | LENGTH: a steady tone, `L40` rising by 2 every two seconds. **Press LENGTH at the first click or change in the tone**, and note the number. It stops by itself when a block is lost | QUANTIZE: `S 3` | unknown: this is the limit |
| - [ ] 4 | Step 3 again, to check | QUANTIZE: `S 4` | the same, within 2 |
| - [ ] 5 | PATTERN SELECT + pad 2, then SUB PAD: pattern 2 plays, 10 seconds | QUANTIZE: `S 5` | drums 30, longest 53; both, longest 79 |
| - [ ] 6 | The same with pattern 6 | QUANTIZE: `S 6` | drums 28, longest 48 |
| - [ ] 7 | Pattern 4; hold HOLD, then pad 5 too, 10 seconds | QUANTIZE: `S 7` | drums 22, longest 45 |
| - [ ] 8 | Pattern 2 playing: CANCEL, the 12 pads together for 3 seconds, three times. Back to the drums. **Any click?** | QUANTIZE: `S 8` | drums 36, longest 59; both, longest 93 |
| - [ ] 9 | Pattern 2 playing: CANCEL, resample onto an empty pad with 11 pads playing. Back to the drums. **Is the recording clean?** | QUANTIZE: `S 9` | drums 28, longest 46; both, longest 83 |
| - [ ] 10 | SUB PAD: stop. RESAMPLE, an empty pad, REC: a bounce. Wait until `bnC` is gone | QUANTIZE: `S10` | bounce 18 to 50. The emulator counts one restart here |

In the search the panel may answer late, or not at all, near the end: the machine has no time left for it. Wait: it ends
by itself, at 100 at the latest. Don't take the card out or switch off meanwhile. If nothing answers for a minute after the
tone stopped, switch off.

- [ ] Wait 5 seconds after the last QUANTIZE, power off, and copy `404NEXT/DRTEST.TXT` from the card.

## 3. What to send back

- `DRTEST.TXT`.
- The number where you heard the tone break (steps 3 and 4), and clicks in steps 5 to 10.
- Mono or stereo samples.

## Reading it

- **The limit L against "both longest".** Under L in step 8: the drums and 12 pads fit. Over it: they don't, and the
  optimisations of drums-performance.md are needed.
- **"lost"** counts whole blocks that never came. **"block to block"** is normally 100 and a little.
- **Drums, measured against estimated:** the ratio corrects every other figure for the drums.
- **The second line** gives the clock (FRQCR: x104 is 200 MHz, x003 133 MHz), the caches (CCR1) and the SDRAM's settings,
  which the bootloader chooses. **The third** times 1,024 reads from the SDRAM and from the cache: a line takes
  (SDRAM − cache) × 48 ÷ 1,024 cycles, 36 in the estimates.
