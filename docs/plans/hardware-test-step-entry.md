# Hardware test: step entry on the SP-404A

What step entry needs from a real SP-404A before it is released. The emulator passes all of this already (the
`step-entry-*` sessions in `firmware/tests/scripts/`). What it can't tell, the hardware must: the card's speed when
saving, how the page feels, the playhead against the sound, and 1.07's patterns on a real card.

Not run yet. Tick each box, and for anything that goes wrong, note the step number, what the display showed and what
you heard.

## What you need

- The SP-404A on its AC adaptor, with 404Next installed, and an SD card it formatted, **backed up first**
  (step entry writes pattern files: `ROLAND/SP-404SX/PTN/`).
- Samples on pads A1 to A4 (a kick, a snare, a hat, anything short) and on F1.
- `BROWSER.BIN` from a build of the `step-entry` branch (`firmware/src/tools/build.py` writes it next to the update
  file), copied to the card as `/404NEXT/BROWSER.BIN`. The update file itself is the same as 404Next's release:
  step entry changes only `BROWSER.BIN`.
- A pattern pad that already holds a pattern you recorded, say pattern A12 (keep a copy of the card).

## 1. Opening

- [ ] Power on. In pattern mode (SELECT lit), SHIFT + SUB PAD does nothing yet (`Ptn` stays).
- [ ] Go to sample mode, open the browser (SHIFT + SUB PAD), press PATTERN SELECT: `StP`, the pattern pads of the
  current bank, lit where there is a pattern, blinking where empty.
- [ ] CANCEL: back in pattern mode (`Ptn`).
- [ ] SHIFT + SUB PAD now opens step entry straight from pattern mode: `StP`.
- [ ] The bank buttons change the pattern bank; pressed again, F to J (the bank LED blinks).

## 2. A first pattern

- [ ] Press an empty pattern pad, say A1: ` 1.1`, nothing lit on pads 1–8, pads 9 and 10 lit.
- [ ] Press pads 1, 3, 5, 7: they light. Press 3 again: it goes dark. Press 3 again.
- [ ] Hold SUB PAD, press pad 2: A2 plays, the display shows `A 2`. Release SUB PAD. Press pads 5 and 6: lit; the
  steps of A1 are no longer shown. Hold HOLD: 1, 3, 5, 6, 7 lit.
- [ ] Press REC: the pattern plays at the pattern tempo, REC lit, the lit step under the playhead blinks. Does what
  you see follow what you hear?
- [ ] While it plays, press pad 8: about half a second later the pattern starts again from the top with pad 8 in it.
- [ ] REC: it stops.
- [ ] CANCEL: the dots blink briefly (how long?), then `StP`; pad 1 is lit.
- [ ] CANCEL: `Ptn`. Press pattern pad 1: the pattern plays as entered. Press it again to stop.
- [ ] Power off and on: pattern pad A1 still plays it.

## 3. Pages, grids, length

- [ ] Open pattern A1 again. Press pad 11: ` 1.3`, pads 11 and 12 lit. Turn CTRL 1: the display stays at ` 1.1` or
  ` 1.3` (one bar).
- [ ] LENGTH (lit): `  1`. Turn CTRL 3 slowly: `  2`, `  3` … up to ` 99` at the end. Set `  2`, press LENGTH.
- [ ] Turn CTRL 1 to the end: ` 2.3`. Enter a few steps there. Press pad 9: ` 2.1`.
- [ ] QUANTIZE: ` 32` (lit), then ` 8.3` (all 12 pads are steps), `16.3`, ` 16` (dark). In ` 8.3`, enter steps on
  pads 1, 4, 7, 10: a triplet feel when played.
- [ ] Hold QUANTIZE, turn CTRL 2: `S50` … `S75`. At about `S66`, play it: the sixteenths swing.

## 4. Holding a step

- [ ] Choose a sample with GATE on. Hold pad 1, press pad 4, let go: the sample is held through step 4 when played.
- [ ] Hold pad 5, turn CTRL 2: `r 1` … `r 4`. At `r 4`, play it: four quick hits on that step.
- [ ] Hold pad 5, press DEL: step 5 is cleared for every sample (check with HOLD).

## 5. Clearing and leaving

- [ ] DEL + BANK A/F: the shown bar is cleared for the chosen sample only.
- [ ] DEL + HOLD: the shown bar is cleared for every sample.
- [ ] SHIFT + CANCEL: back to `StP` without saving. Open the pattern again: the bar is as before the clears.
- [ ] Open pattern A12 (recorded in real time): its steps show where its hits fall; hits between steps are kept.
  Add a step, save, play it from pattern mode: the recording is intact, with the new step.
- [ ] Open a pattern, take off every step, CANCEL: its pad blinks (empty). In pattern mode the pad is empty.
- [ ] Hold SUB PAD, press BANK A/F (bank F), pad 1, enter a step, save: the pattern plays F1.

## 6. Nothing else changed

- [ ] Real-time recording in pattern mode over a step-entered pattern works as stock.
- [ ] The browser still browses, previews and loads (SHIFT + SUB PAD in sample mode).
- [ ] MIDI notes play pads while step entry is open.
