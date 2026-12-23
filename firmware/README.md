# SP-404SX/A EXTRAfirmware

**SP-404SX/A EXTRAfirmware** is custom system firmware for the **Roland SP-404SX and SP-404A**. The two are
the same instrument in a different case and run the same firmware, so it works on both in exactly the same
way. It adds tape-style **varispeed** to every pad (pitch and tempo change together, like speeding up or
slowing down a tape or a turntable), a **chromatic mode** that turns a bank into a keyboard for one of its
samples, playable from the pads and over MIDI, one note at a time or in chords, a **chop mode** that cuts a sample
into equal slices across its bank's pads, per-pad **mute groups** (choke) and per-pad **pan**. Patterns record
chromatic notes and slices, patterns can be resampled, and Roland's backups keep these settings.

> **Current release: v2.41** (the version screen shows `2.41`), based on Roland's system 1.07.
> Output file: `sp404sx_up.bin`, SHA-256 `cda27cfce5a5618bf2249c8e3dcb73a1442b263eb6b5994bec50c23620020fd5`.

## What it adds

### Varispeed

On the **TIME/BPM** page, the previously unused **CTRL 3** knob sets each pad's speed:

| CTRL 3 position | Speed |
|---|---|
| Fully left | **OFF**: plays exactly as stock |
| Left half | −12 semitones (half speed) up to normal |
| Centre | Normal |
| Right half | Normal up to +7 semitones |
| Fully right | **PTN**: follows the pattern tempo (0.25× to 4×) |

- The display shows the **BPM you hear**. CTRL 1 (Time Modify) and CTRL 2 (original BPM) also show their
  value × the pad's speed, so all three agree.
- Works together with **Time Modify**. Moving CTRL 2 resets varispeed, the same way Roland's CTRL 2 resets
  Time Modify.
- Speeds are **saved on the card** (`/ROLAND/SP-404SX/SMPL/VARISPD.BIN`) and **follow the sample**: copy and
  exchange take the speed along; delete, a new recording or an import on a pad resets it to normal.
- Pads at normal speed or OFF play bit-for-bit as with the stock firmware.

### Chromatic mode

Play a pad, then press **SHIFT + TIME/BPM**: that pad's bank becomes a keyboard for it. Pad 1 plays the
sample at its own pitch, each next pad one semitone higher. A menu opens (TIME/BPM blinks):

| Control | Sets |
|---|---|
| CTRL 1 | MIDI channel for the bank (only free channels) |
| CTRL 2 | Left third `OFF` turns chromatic mode off at once (or hold SHIFT + TIME/BPM and press CANCEL); `MON` = on, one note at a time; `POL` = on, chords (up to 12 notes of a mono sample, 6 of a stereo one) |
| CTRL 3 | Octave of the pads, −2 to +2 |

- Several banks can be chromatic at once, each with its own sample and MIDI channel. The main screen shows
  `C.ON` when you select a chromatic bank.
- **MIDI:** on the bank's channel, middle C (note 60) plays the sample at its own pitch; every note is a
  semitone, up to B6.
- Works on the main screen, the TIME/BPM page and while **resampling**: play a melody into a new sample.
  While resampling, any MIDI note plays and the first one starts the recording (EXT SOURCE's note excepted).
- HOLD works on every key, MARK keeps the note's pitch, and varispeed still applies on top. Each key lights its
  own pad.
- `POL`: pads and MIDI play chords. The bank's other 11 pads hold a cache of the source (they are silent while the
  bank is `POL`), so chords of long samples start together even two octaves up.
- Patterns record the notes you play, as pitches, and play them on the bank (silent while chromatic mode is off).
- Settings are saved on the card (`/ROLAND/SP-404SX/SMPL/CHROMA.BIN`).

### Mute groups

Each pad can be in one of ten **mute groups**: when a pad of a group starts, the other playing pads of that
group stop (a "choke", e.g. open and closed hi-hat), in any bank, from pads, MIDI or patterns. Play a pad, then
press **SHIFT + MARK** on the main screen (MARK blinks): CTRL 1 sets its group, `OFF` or `M 1` … `M10`; MARK
closes the menu. Saved on the card (`/ROLAND/SP-404SX/SMPL/MUTEGRP.BIN`), following the sample like the speeds.

### Chop mode

Cuts one sample into **2 to 12 equal slices** on pads 1 to 12 of its bank, without copying or changing anything
on the card. Play a pad, press **SHIFT + MARK**, turn **CTRL 2** to `EqL` and **CTRL 3** to the number of slices
(`C 2` … `C12`), then press **REC** (it blinks when there is a change to confirm; MARK closes the menu without
changing anything).

- The sample is cut between its start and end points. CTRL 3 stops at the most slices the sample has room for;
  a sample too short for 2 shows `C--`.
- Each slice is a normal pad (polyphony, patterns, MIDI, START/END/LEVEL, varispeed, mute group, pan). Slices
  start with the source's GATE, speed, mute group and pan, with LOOP off. Chopping again, even at the same
  count, resets every slice.
- As in a chromatic bank, only the slices play; the bank's other samples are hidden until chop mode is turned
  off. The main screen shows `X.ON` on a chopped bank.
- Patterns record slices as slices and play the bank's current slices (silent while chop mode is off).
- Up to three banks at once, one chopped sample per bank. **COPY** turns a slice into a sample of its own on an
  empty pad. Delete and exchange are refused on slices and on the chopped sample.
- Turn it off with CTRL 2 at `OFF` and REC, or SHIFT + MARK and CANCEL. Saved on the card
  (`/ROLAND/SP-404SX/SMPL/CHOP.BIN`); turn chop mode off before going back to an older version or stock.

### Pan

Each pad has its own **pan**. Play a pad, then press **SHIFT + START/END/LEVEL** (START/END/LEVEL blinks):
CTRL 3 sets it from `L50` through `C` to `R50`. Panning turns the far side down (balance law, no boost), on
stereo and mono pads, wherever the pad plays: pads, MIDI, patterns, resampling, together with varispeed and
chromatic mode. Pads at `C` play bit-for-bit as stock. Saved on the card (`/ROLAND/SP-404SX/SMPL/PAN.BIN`),
following the sample like the speeds. Turning CTRL 3 while a pad plays glides the pan smoothly, with no clicks.

### Patterns while resampling

At `RDY` (or `REC`) on the resampling screen, press **PATTERN SELECT** and choose a pattern: the recording starts
with it. Change patterns (and banks, effects, MFX) while it records, press PATTERN SELECT to go back and play pads
over it, and REC to end the recording (the pattern stops with it). `POL` chords play while resampling, and
**EXT SOURCE** works there too (as on the SP-303): the input is heard and recorded with everything else. As with
Roland's firmware, 4 voice channels play while resampling (4 mono or 2 stereo voices).

### Backups

Roland's **Backup Save / Load** include the settings files above, so a Backup Load brings back speeds, chromatic and
chopped banks, mute groups and pans together with the samples.

Full details: [docs/USER_GUIDE.md](docs/USER_GUIDE.md).

## How to install

This repository contains **no Roland code**. You make the firmware file from Roland's own update:

1. Download **SP-404SX System Update Version 1.07** from
   [Roland's support page](https://www.roland.com/us/support/by_product/sp-404sx/updates_drivers/39ba2f11-6740-46d0-9286-0229f3c71bf7/)
   and unzip it to get `sp404sx_up.bin` (the SP-404A uses this same file).
2. Turn it into the EXTRAfirmware file (either way gives the identical file):
   - **In the browser (easiest):** open the [web patcher](https://good-scoop-labs.github.io/sp-404sx-extrafirmware/)
     and drop the file onto it. Nothing is uploaded; it all runs in the page.
   - **With Python 3.8+** (no packages needed):
     ```
     python3 patch.py path/to/sp404sx_up.bin
     # -> out/sp404sx_up.bin
     ```
3. Install it like a normal Roland update: see [docs/INSTALL.md](docs/INSTALL.md).

Both patchers refuse any file that is not the official 1.07 update and check the result against the
release hash before giving it to you. To go back to stock, turn chop mode off on every chopped bank, then
install Roland's original file the same way.

## Status

Works on the SP-404SX and the SP-404A alike (same hardware, same firmware, same update file).
See [docs/STATUS.md](docs/STATUS.md) for what has been confirmed on hardware.

## Documentation

- [docs/INSTALL.md](docs/INSTALL.md): making the file, installing, checking, going back to stock
- [docs/USER_GUIDE.md](docs/USER_GUIDE.md): everything the firmware adds and changes
- [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md): problems and questions
- [CHANGELOG.md](CHANGELOG.md)
- [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md): how it works, building, tests, releasing
- [docs/DEV_NOTES.md](docs/DEV_NOTES.md): the full engineering log

## Disclaimer

Unofficial and not affiliated with or endorsed by Roland. Installing custom firmware is at your own risk.
The update process is Roland's own, and installing Roland's original update file the same way puts the stock
firmware back. Never power off while the display shows `UPd`: an interrupted update may not be recoverable from
the card. Please don't post `sp404sx_up.bin` files (stock or
modified); they are Roland's code. Share the patcher instead.

The code in this repository is MIT licensed (see [LICENSE](LICENSE)). SP-404SX and SP-404A are trademarks
of Roland Corporation.
