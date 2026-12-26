# Hardware test: the features menu, step entry and the sidechain on the SP-404A

What they need from a real SP-404A before they are released. The emulator passes their sessions
(`menu-*`, `step-entry-*` and `sidechain-*` in `firmware/tests/scripts/`). What it can't tell, the hardware must: the card's
speed when saving, how the pages feel, how the ducking sounds, and whether the CPU keeps up.

**Replaced by [3.10's hardware test](hardware-test-3.10.md)**, which takes in what the emulator can't prove. Kept for its detail. Not run. Tick each box, and for anything that goes wrong, note the step, what the display showed and what you
heard. Part 0 is the menu, 1 to 5 step entry, 6 and 7 the sidechain, 8 the two together; each part can be done on its own day.

## What you need

- The SP-404A on its AC adaptor, and an SD card it formatted, **backed up first** (step
  entry writes pattern files, `ROLAND/SP-404SX/PTN/`; the sidechain writes `ROLAND/SP-404SX/SMPL/SIDECHN.BIN`).
- From one build of this branch: the update file, flashed, and `BROWSER.BIN`, `STEPS.PLG` and `SIDECHN.PLG` in the
  card's `/404NEXT` folder. The two features are plugins now ([ADR 0009](../adr/0009-plugins-on-the-card.md)), which
  need the memory this update file sets aside: 3.00's update file refuses this `BROWSER.BIN`, and the other way
  round. To go back, flash 3.00 and put its `BROWSER.BIN` back.
- Bank A: a held sound or loop on pad 1, a short loud kick on pad 2, anything short on pads 3 and 4. Another sample
  on F1.
- A pattern pad that already holds a pattern you recorded, say pattern A12.

## 0. The features menu

- [ ] Power on. In pattern mode (SELECT lit), SHIFT + SUB PAD does nothing yet (`Ptn` stays).
- [ ] In sample mode, SHIFT + SUB PAD: `Lib`, REC blinking, the pads and bank buttons dark. How long did the first
  opening take?
- [ ] Turn CTRL 1 slowly over its whole travel and back: `Lib`, `StP`, `SdC` (and `drU` with `DRUMS.PLG` on the card),
  each on an equal share. Leave the knob on the border between two: does the display flicker?
- [ ] On each one: REC enters it, CANCEL comes back to the menu on the same name. CTRL 1 chooses another right after.
- [ ] Entering the sidechain with REC doesn't turn it on or off, and no value changes until you turn a knob.
- [ ] CANCEL in the menu: the main screen as before, its bank lit, REC dark, the pads play.
- [ ] SHIFT + SUB PAD again: the menu is on the feature used last.
- [ ] In the browser, play a long file, then SHIFT + SUB PAD: the menu, and the file stops.
- [ ] In pattern mode, SHIFT + SUB PAD: the menu on `StP`. CANCEL: pattern mode (`Ptn`), and its pads play patterns.
- [ ] Take `STEPS.PLG` off the card, power off and on: the menu has no `StP`. Put it back.

## 1. Step entry: opening

- [ ] In pattern mode, SHIFT + SUB PAD, REC: `A--`, the pattern pads of the current bank, lit where there is a
  pattern, blinking where empty.
- [ ] CANCEL: the menu (`StP`). CANCEL: pattern mode (`Ptn`). Go in again.
- [ ] The bank buttons change the pattern bank; pressed again, F to J (the bank LED blinks).

## 2. Step entry: a first pattern

- [ ] Press an empty pattern pad, say A1: ` 1.1`, no pad lit.
- [ ] Press pads 1, 3, 5, 7: they light. Press 3 again: it goes dark. Press 3 again.
- [ ] Hold SUB PAD, press pad 2: A2 plays, the display shows `A 2`. Release SUB PAD. Press pads 5 and 6: lit; the
  steps of A1 are no longer shown. Hold HOLD: 1, 3, 5, 6, 7 lit.
- [ ] Press REC: the pattern plays at the pattern tempo, REC lit, the lit step under the playhead blinks. Does what
  you see follow what you hear?
- [ ] While it plays, press pad 8: the pattern goes on, and pad 8 is heard from the next pass.
- [ ] REC: it stops.
- [ ] CANCEL: the dots blink briefly (how long?), then `A--`; pad 1 is lit.
- [ ] CANCEL twice: `Ptn`. Press pattern pad 1: the pattern plays as entered. Press it again to stop.
- [ ] Power off and on: pattern pad A1 still plays it.

## 3. Step entry: pages, grids, length

- [ ] Open pattern A1 again. Pads 9 to 12: dark, and nothing happens. Turn CTRL 1: the display is ` 1.1` or
  ` 1.3` (one bar).
- [ ] LENGTH (lit): `  1`. Turn CTRL 3 slowly: `  2`, `  3` … up to ` 99` at the end. Set `  2`, press LENGTH.
- [ ] Turn CTRL 1 to the end: ` 2.3`. Enter a few steps there. Hold SHIFT, turn CTRL 1 back: ` 2.1`.
- [ ] QUANTIZE: ` 32` (lit), then ` 8.3` (all 12 pads are steps), `16.3`, ` 16` (dark). In ` 8.3`, enter steps on
  pads 1, 4, 7, 10: a triplet feel when played.
- [ ] Hold QUANTIZE, turn CTRL 2: `S50` … `S75`. At about `S66`, play it: the sixteenths swing.

## 4. Step entry: holding a step

- [ ] Choose a sample with GATE on. Hold pad 1, press pad 4, let go: the sample is held through step 4 when played.
- [ ] Hold pad 5, turn CTRL 2 slowly: 22 drawings of circles and dashes, readable. On the fourth (an `8` and two upper
  circles), play it: four quick hits on that step.
- [ ] Hold pad 5, turn CTRL 3 to `r 0`, and play: one plain hit. At `r50`: now the one, now the other, never both.
- [ ] Hold pad 5, turn CTRL 1 to `P50`, stop: the pad blinks. Play: about half of the passes are silent.
- [ ] Save, power off and on, play the pattern from pattern mode: every hit plays. Open and close the menu, play it again:
  as chosen. Do the same with the pattern synced to MIDI clock, if you use it.
- [ ] Record a pad over that pattern in real time, then open it in step entry: the step still blinks.
- [ ] While the pattern plays, enter and remove steps quickly for a minute, on a full pattern too: the beat never moves, no
  note hangs, no click.
- [ ] START/END/LEVEL (lit): steps 1 to 4 as columns. Set them to 100, 66, 33 % and none, and play: do the three sound like
  even stages? Hold a pad, turn CTRL 3: ` 1` to `127`, heard on the next pass. Press the highest lit pad: the step goes.
- [ ] In that view, tap several pads at once, and one after the other quickly: each does its own.
- [ ] Hold pad 5, press DEL: step 5 is cleared for every sample (check with HOLD).

## 5. Step entry: clearing and leaving

- [ ] DEL + BANK A/F: the shown bar is cleared for the chosen sample only.
- [ ] DEL + HOLD: the shown bar is cleared for every sample.
- [ ] SHIFT + CANCEL: back to `A--` without saving. Open the pattern again: the bar is as before the clears.
- [ ] Change a step, then SHIFT + SUB PAD: the dots blink, then the menu. REC, open the pattern: the change is saved.
- [ ] Open pattern A12 (recorded in real time): its steps show where its hits fall; hits between steps are kept.
  Add a step, save, play it from pattern mode: the recording is intact, with the new step.
- [ ] Open a pattern, take off every step, CANCEL: its pad blinks (empty). In pattern mode the pad is empty.
- [ ] Hold SUB PAD, press BANK A/F (bank F), pad 1, enter a step, save: the pattern plays F1.

## 6. The sidechain: the page

- [ ] In sample mode, SHIFT + SUB PAD, CTRL 1 to `SdC`, REC: `S.oF`. The bank LEDs show the current bank, REC is dark.
- [ ] Pad 2: lit (a key). Again: blinking (left alone). Again: dark (a target). The pads play nothing. Leave pad 2
  lit.
- [ ] CTRL 1, CTRL 2 and CTRL 3 show 0 to 255 for a second, SHIFT + CTRL 3 0.0 to 6.0, over the whole travel.
- [ ] REC: `S.on`, REC lit. CANCEL twice. SHIFT + SUB PAD, REC: this page again.
- [ ] Wait a second, power off and on, open the page again: the settings and LEDs are as you left them.
- [ ] After power-on, before the menu has been opened: no ducking yet. After opening and closing it: ducking.

## 7. The sidechain: the sound

- [ ] Hold A1 and hit A2: A1 dips and comes back. No clicks at the dip or the return, no dropouts.
- [ ] Hit A2 and, while the dip lasts, press A1: A1 is heard, turned down, and comes back.
- [ ] SHIFT + CTRL 3 at 6.0: A1 is louder, with and without A2; at 0.0, as before.
- [ ] With REC dark, or no key: A1 sounds as before.
- [ ] Note how the ranges feel: the threshold where a kick starts to duck, the ratio where it gets extreme, a release
  in time with the tempo.
- [ ] With FX 1, FX 3 and MFX 12 on in turn: the ducking is heard, and the delay's repeats are not ducked. The key and
  the targets are as loud as without the sidechain.
- [ ] Resample A1 and A2 played together: the new pad holds the dips.
- [ ] Twelve voices, several keys and a fast pattern: no dropouts, and the panel answers as quickly as without.
- [ ] Preview a file in the browser with the sidechain on and a key sounding: it plays. Is it ducked? (The emulator
  doesn't check this.)

## 8. The two together

- [ ] Use the sidechain page last. In pattern mode, SHIFT + SUB PAD still opens the menu on `StP`.
- [ ] In step entry, hold SUB PAD and press a pad: it chooses the sample, and the page stays step entry.
- [ ] Enter A1 on step 1 and A2 on steps 1, 3, 5, 7, sidechain on, and press REC: the pumping, in time.
- [ ] While it plays, change a step: it plays on, ducked as before, and the change is heard on the next pass.
- [ ] CANCEL three times, then play the pattern from its pad: it sounds the same.
- [ ] With the pattern playing, go to sample mode and open the sidechain page: it shows `-NN` on each kick.

## 9. Nothing else changed

- [ ] Real-time recording in pattern mode over a step-entered pattern works as stock.
- [ ] The browser still browses, previews and loads.
- [ ] MIDI notes play pads while step entry or the sidechain page is open.
