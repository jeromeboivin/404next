# 404Next

**404Next** is custom system firmware for the **Roland SP-404SX and SP-404A**, built on
[EXTRAfirmware](https://github.com/good-scoop-labs/sp-404sx-extrafirmware) v2.42. The two machines are
the same instrument in a different case and run the same firmware, so it works on both in exactly the same
way. It adds tape-style **varispeed** to every pad (pitch and tempo change together, like speeding up or
slowing down a tape or a turntable), a **chromatic mode** that turns a bank into a keyboard for one of its
samples, playable from the pads and over MIDI, one note at a time or in chords, a **chop mode** that cuts a sample
into equal slices across its bank's pads, per-pad **mute groups** (choke), per-pad **pan**, and a **sample browser**
that plays WAV and AIFF files from a library on the card and loads them onto any pad, without a computer. Patterns
record chromatic notes and slices, and Roland's backups keep these settings.

> **Current release: v3.20** (the version screen shows `3.20`), based on Roland's system 1.07.
> Output file: `sp404sx_up.bin`, SHA-256 `6ce3e74ac1ad48d5af763b0a140c5d15467e67a1ed73645cff4558535ea4cb16`.
> The files for the card, `BROWSER.BIN`, the six `.PLG` and the two `.MDL`, are on the release page, with their SHA-256.
>
> **Pre-release: v3.21** (`3.21`), what this source makes. Output file SHA-256 `548b8adc2b482517bdcbdaf9ccbb8fa6776d5e194099f91fa28ad4d42df941e8`;
> the card's files, seven `.PLG` now, are in [INSTALL](docs/INSTALL.md#4-add-the-files-on-the-card). What was tested: [STATUS](docs/STATUS.md).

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
  While resampling, any MIDI note plays.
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

### Live resample

RESAMPLE with a pattern playing: it plays on, and is heard, while you choose the destination, through the recording and
after it. The final REC records at once. All 12 voices play while recording (Roland's firmware: 4 mono or 2 stereo),
chords of a `POL` bank among them. Once the destination is chosen, **PATTERN SELECT** opens the patterns: the one pressed
starts from its top together with the recording, or takes over if it already records (PATTERN SELECT again goes back).
**EXT SOURCE** adds the input, as on the SP-303.

### Backups

Roland's **Backup Save / Load** include the settings files above, so a Backup Load brings back speeds, chromatic and
chopped banks, mute groups and pans together with the samples, and the sidechain's settings and the drums too. An older
backup puts the settings at their defaults and leaves the drums as they are.

### Sample browser

<img src="docs/images/sample-browser.png" width="220" align="right" alt="The sample browser in the emulator: P.1 on the display and seven file pads lit">

Put WAV and AIFF files in folders inside `/LIBRARY` on the card, and the browser's file in `/404NEXT/BROWSER.BIN`.
**SHIFT + SUB PAD** (FUNC + SUB PAD on the SP-404SX) on the main screen opens the features menu, and **REC** enters the browser (`Lib`): the pads show the folders, then
a folder's files, 12 to a page, with each name scrolling on the display. A file's pad plays the file once (again
to stop it), dry, whatever its format. Press a file's pad, REC, the destination
pad, REC: the file is converted onto the pad as Roland's import does it, and stays in the library. A pad that has a
sample asks for one more REC before it is replaced; protected banks are refused with `Prt`.

### Also in the features menu

Each is a file next to `BROWSER.BIN`; CTRL 1 chooses it in the menu, REC enters it.

- **Step entry** (`StP`, `STEPS.PLG`): write a pattern step by step on the pads, with slices, triplets, swing, ties, ratchets and
  probabilities.
- **Sidechain** (`SdC`, `SIDECHN.PLG`): one or more pads turn the others down while they sound.
- **Drums** (`drU`, `DRUMS.PLG`; a prototype): a drum machine inspired by and compatible with the PO-32, with 16 sounds, 16 patterns and 16
  effects, and new synthesis of its own: metal and partials sections. With `CONVERT.PLG`, a pattern of theirs becomes samples on the pads and
  one of the SP-404's own patterns.
- **Generator** (MARK on the drums' page; `GENERATE.PLG`, `GENDRUMS.MDL`, `GENPATS.MDL`): new drum sounds and patterns, made on the SP-404 by
  two small trained models.
- **Pattern render** (`rnd`, `RENDER.PLG`): a pattern onto an empty pad, ready to loop, in silence and faster than it plays. It is dry: no
  effects, sidechain or drums.

Full details: [docs/USER_GUIDE.md](docs/USER_GUIDE.md).
<br clear="right">

## How to install

This repository contains **no Roland code**. You make the firmware file from Roland's own update:

1. Download **SP-404SX System Update Version 1.07** from
   [Roland's support page](https://www.roland.com/us/support/by_product/sp-404sx/updates_drivers/39ba2f11-6740-46d0-9286-0229f3c71bf7/)
   and unzip it to get `sp404sx_up.bin` (the SP-404A uses this same file).
2. Turn it into the 404Next file (either way gives the identical file):
   - **In the browser (easiest):** open the [web patcher](https://jeromeboivin.github.io/404next/)
     and drop the file onto it. Nothing is uploaded; it all runs in the page.
   - **With Python 3.8+** (no packages needed):
     ```
     python3 patch.py path/to/sp404sx_up.bin
     # -> out/sp404sx_up.bin
     ```
3. Install it like a normal Roland update: see [docs/INSTALL.md](docs/INSTALL.md).
4. For the features menu, put `BROWSER.BIN`, every `.PLG` and the two `.MDL` of the same version, from the
   [release page](https://github.com/jeromeboivin/404next/releases), in `/404NEXT/` on the card. (3.00 has `BROWSER.BIN` only.)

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

The code in this repository is MIT licensed (see [LICENSE](LICENSE)). Roland, SP-404SX and SP-404A are
trademarks or registered trademarks of Roland Corporation; they are used here only to say which machines 404Next
runs on. 404Next is based on EXTRAfirmware by good-scoop-labs (MIT).
