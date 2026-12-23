# Hardware test: what the drums cost a real SP-404A

It answers the question [drums-performance.md](drums-performance.md) leaves open: how much of each audio block 1.07 and
the drums really take, and how late a block can be before the sound breaks. It runs by itself, in about three minutes, on
404Next 3.00 as it is installed: nothing to flash.

**Result (2026-12-22):** the owner ran it on the SP-404A, to its end. The figures are in
[drums-performance.md](drums-performance.md#measured-on-the-sp-404a). **Again on 2026-12-23**, with the drums in on-chip RAM
and with [live metal and partials](drums-live-metal-partials.md): to its end, 0 words changed. The expected figures below are
from before the first run.

## What to do

- [ ] Card in, power on.
- [ ] Hold **SHIFT**, press **SUB PAD**. The test starts: `t 1`, `t 2`… up to `t23`. Leave it alone.
- [ ] When the display shows `End`, power off, and put the card back in the computer: the results are in
  `404NEXT/DRTEST.TXT`.

It plays notes, drums, and a steady tone while it looks for the limit (`L40` and up). The tone breaking, and clicks, are
what it is looking for; turn the volume down a little. Near the limit the panel may not answer: that is expected. If the
display hasn't changed for a minute, power off: the lines done so far are on the card. **CANCEL** stops the test.

| Display | Meaning |
|---|---|
| Nothing happens | The firmware isn't 3.00 (hold MARK at power-on to see), or `BROWSER.BIN` isn't on the card |
| `E 1` | No room in memory |
| `E 2` | `DRTEST.PLG` is missing or damaged |
| `Err` | The results couldn't be written: is the card locked? |

## What is on the card

In `/404NEXT`: `BROWSER.BIN`, in place of 3.00's, and `DRTEST.PLG`. On bank C: twelve mono notes of 30 seconds, GATE off.
Nothing else is touched: the test neither reads nor writes the drums' own file. To make the two files again:

```
python3 firmware/src/firmware/drumtest/make.py out/hardware-test-drums
```

Afterwards, put 3.00's `BROWSER.BIN` back (SHA-256 `e2db8683…`), and empty bank C.

The emulator runs the whole test on 3.00's release too (`tests/drums_measure.rs`).

## Reading the results

Per cent of a block; a mean is the busiest 0.74 seconds'.

| Line | Expected (estimated) |
|---|---|
| silence | mixer 24, longest 26 |
| 12 pads | mixer 34, longest 43 |
| 12 pads stop | mixer's longest about 90 |
| the limit; the limit, finer | unknown: this is what decides. The first goes up by 4 a second, the second by 1 from a little below |
| pattern 1 to 8 | drums 18 to 30, longest 35 to 53 |
| pattern 4, LFO | drums 22, longest 45 |
| pattern 2 or 6, 12 pads | drums 36 to 37, longest 59 to 61; both, longest 93 to 96 |
| pattern 4, LFO, 12 pads | drums 29, longest 59 |
| pattern 2, 12 pads stop (three times) | both, longest 130 |
| bounce | 18 to 50 |
| heaviest; heaviest, LFO | drums 49 and 61, longest 56 and 101 |
| on-chip RAM | 0 words changed (since the drums' code moved there; any other number: 1.07 uses it after all) |

- **The limit against "both longest".** Under it: that case fits. Over it: it doesn't, and the optimisations of
  drums-performance.md are needed.
- **"lost"** counts whole blocks that never came, **"restarts"** the times 1.07 started the audio again. **"block to
  block"** is normally 100 and a little.
- **"cut short"**: the machine was too busy to go on, and the drums were stopped for it.
- **Drums, measured against estimated:** the ratio corrects every other figure for the drums.
- **The second line** gives the clock (FRQCR: x104 is 200 MHz, x003 133 MHz), the caches (CCR1) and the SDRAM's settings,
  which the bootloader chooses. **The third** times 1,024 reads from the SDRAM and from the cache: a line takes
  (SDRAM − cache) × 48 ÷ 1,024 cycles, 36 in the estimates.

The limit is where blocks are lost. If the sound broke before, only an ear can tell: the number on the display then.
