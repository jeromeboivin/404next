# Hardware test: 404Next 3.00 on the SP-404A

What 3.00 needs from a real SP-404A before it is released: the sample browser (milestone 2, steps B4 and B5) and
a quick check that v2.30's features still work. The emulator passes all of this already. What it can't tell, the
hardware must: the card's speed, effects on a preview, the dot while loading, the real sound.

**Result (2026-12-11):** the owner ran this test on the SP-404A with the release files (`sp404sx_up.bin`
SHA-256 `49642c1c…`, `BROWSER.BIN` `e2db8683…`) and reported that everything works. 3.00 was then released.

Tick each box, and for anything that goes wrong, note the step number, what the display showed and what you heard.

## What you need

- The SP-404A on its AC adaptor, and an SD card it formatted, **backed up first**. About 40 MB free.
- The test folder, `out/hardware-test-3.00/` (not in git). To make it again:
  ```
  python3 firmware/patch.py official/sp404sx_sys_v107/sp404sx_up.bin
  python3 scripts/make-test-library.py out/hardware-test-3.00/card
  ```
  then copy `out/sp404sx_up.bin` into `out/hardware-test-3.00/`, and the release's `BROWSER.BIN` into
  `out/hardware-test-3.00/card/404NEXT/`.
- In it: `sp404sx_up.bin` (SHA-256 `49642c1c…`), and `card/`, with `404NEXT/BROWSER.BIN` (SHA-256 `e2db8683…`)
  and the test library, `LIBRARY/`:

  | Folder | Files | For |
  |---|---|---|
  | `1 FORMATS` | 7 files of 1–4 s, each its own pitch: 16-bit mono, 24-bit stereo 48 kHz, 8-bit 22 kHz, two AIFFs, a long name, a 1 kHz tone | every format, the name scrolling, the level |
  | `2 LONG` | a slow scale, 40 s and 120 s | the card keeping up, a long load |
  | `3 MANY` | 130 short blips | more than 120 files |
  | `4 ODD` | `OK.WAV`, `UNSUPPORTED.AIF` (text, not sound), `README.TXT`, `.HIDDEN.WAV` | what is listed and what is refused |
  | `5 EMPTY` | nothing | `ENP` |

## 1. Install

- [ ] Copy `sp404sx_up.bin` to the card's root. Power on with the card in: `UPd` with the dot blinking, then
  `Fin` after about ten seconds.
- [ ] Power off, delete `sp404sx_up.bin` from the card on the computer.
- [ ] Copy the folders `404NEXT` and `LIBRARY` from `card/` to the card's root. Put the card back.
- [ ] Hold **MARK** while powering on: `3.00`.

## 2. v2.30 still works

- [ ] A pad, then **TIME/BPM**, then CTRL 3: the display shows a BPM that changes as you turn.
- [ ] **SHIFT + START/END/LEVEL** after playing a pad: the pan menu (`C 0`); CTRL 3 moves it.
- [ ] **SHIFT + MARK**: the chop menu opens; MARK closes it.
- [ ] Your own banks and patterns play as before.

## 3. Browsing

- [ ] On the main screen, **SHIFT + SUB PAD**: `F 1`, pads 1–5 lit (the five folders).
- [ ] Pad 1: it blinks and `1 FORMATS` scrolls across the display. Pad 1 again: `P 1`, pads 1–7 lit.
- [ ] **CANCEL**: back to `F 1`. **CANCEL** again: the browser closes, the main screen is as before.
- [ ] `3 MANY`: `P 1` with 12 pads lit. **BANK B/G**: `P 2`. **BANK A/F** pressed twice: page 6, its LED blinking.
  Turn **CTRL 1** fully right: `G 2` for a second, then 10 pads lit (`HIT 121` to `HIT 130`). Turn it back: `G 1`.
- [ ] `4 ODD`: only pads 1 and 2 lit (`OK`, `UNSUPPORTED`). Pad 2: `UnS`.
- [ ] `5 EMPTY`: `ENP`.
- [ ] With **SELECT** lit (pattern mode), SHIFT + SUB PAD does nothing. SELECT dark again: it opens.

## 4. Listening (preview)

In `1 FORMATS`:

- [ ] Pads 1 to 7 one after the other: each plays its whole file once (2 s each, pad 6 for 1 s, pad 7 for 4 s),
  clean, at its own pitch: pad 2 is stereo (lower note left, higher right), pad 4 is a chord.
- [ ] Pad 1 again while it plays: it stops. Pad 1, then pad 2 while 1 plays: 1 stops and 2 plays.
- [ ] Pad 7 (4 s), then **CANCEL** while it plays: it stops and the browser goes back to the folders.
- [ ] Pad 7, then **REC** while it plays: it keeps playing while the display shows `A--`. CANCEL twice.
- [ ] **Effects:** turn on an effect (DELAY, say) on the main screen, open the browser, play pad 1: no delay on it
  (the preview is dry). Turn the effect off afterwards.
- [ ] **VOLUME** changes the preview's level.

In `2 LONG`:

- [ ] Pad 1 (40 s): the scale plays to the end with no gap or stutter. Note anything you hear.
- [ ] Pad 2 (120 s): the same, for at least a minute; then stop it with its pad.
- [ ] *(With a MIDI keyboard on MIDI IN, channel 1:)* notes while the 40 s file plays: the pads play over it and
  the scale doesn't stutter.

## 5. Loading

- [ ] `1 FORMATS`, pad 7 (`G LEVEL 1K`), **REC**: `A--` (or the main screen's bank). The free pads blink, pads
  with a sample are dark, REC is lit.
- [ ] Press a free pad: it lights, the other pads go dark, REC blinks, the display shows it (`A 1`, say).
- [ ] **REC**: the file loads (the dot blinks, if it shows), then `P 1`. Note how long it took (about 2 s).
- [ ] **CANCEL** twice, play that pad: the 1 kHz tone, 4 s.
- [ ] **Level:** play the pad, then preview `G LEVEL 1K` in the browser: about as loud as each other.
- [ ] `2 LONG`, pad 2 (120 s) onto another free pad: note how long the load takes (about a minute, as Roland's
  import would). Close the browser and play the pad: the whole scale, clean.
- [ ] **Replace:** load `1 FORMATS` pad 1 onto the pad that holds the 1 kHz tone: REC shows `rEP` with REC
  blinking; CANCEL steps back to the pad; REC, REC: loaded. The pad now plays the 440 Hz tone.
- [ ] Before replacing, give that pad a pan (SHIFT + START/END/LEVEL, CTRL 3) and a speed (TIME/BPM, CTRL 3):
  after the replacement, the pan is `C 0` and the speed normal again.
- [ ] **Protected bank:** on the main screen, BANK B/G, SHIFT + REMAIN, REC (`P.on`: bank B is protected). In the
  browser, a file, REC, BANK B/G: `b--`, and no pad blinks. A pad: `Prt` for a second. Then take the protection
  off (on the main screen: BANK B/G, SHIFT + REMAIN, REC).
- [ ] Power off and on: the loaded pads still play their files.

## 6. Afterwards

- [ ] Hold MARK while powering on: still `3.00`.
- [ ] Delete the test pads if you like; the `LIBRARY` and `404NEXT` folders can stay on the card.

Send back the ticked list and the notes. Then 3.00 can be tagged and released (Pages on, tag `v3.00`, the GitHub
release with `BROWSER.BIN`).
