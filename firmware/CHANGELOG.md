# Changelog

## v2.41

A fix. The version screen shows `2.41`. Output `sp404sx_up.bin` SHA-256
`cda27cfce5a5618bf2249c8e3dcb73a1442b263eb6b5994bec50c23620020fd5`.

- **Fixed:** a chromatic note played by a pattern now stops when the pattern stops, also with GATE off (it played on
  at its pitch). On a `POL` bank only the pattern's notes stop; notes you play on the keys or by MIDI play on, as a
  pad played by hand does.

## v2.40

New features. The version screen shows `2.40`. Output `sp404sx_up.bin` SHA-256
`961e76b0c24f47208c082e7f853b4a5aa3d08e98c3c21e349a75e361bc44a757`.

- **Polyphonic chromatic banks:** CTRL 2 in the chromatic menu now has three zones: `OFF`, `MON` (one note at a time)
  and `POL` (chords, from the pads and MIDI: up to 12 notes of a mono sample, 6 of a stereo one). A key and a MIDI
  note at the same pitch are the same note, owned by whichever started it last; MIDI ignores HOLD. Each note keeps its
  own velocity. A `POL` bank uses its other 11 pads' memory as a cache for its source (they are silent while it is
  `POL`), so chords of long samples start together even two octaves up, forwards and in reverse. `POL` and chop mode
  exclude each other. An older version plays a `POL` bank as `MON`.
- **SUB PAD** on a chromatic bank replays the pitch last played from its pads.
- **Chromatic keys light their own pad** (live, from MIDI and from patterns), not the source's.
- **Chromatic notes and chop slices in patterns:** patterns record chromatic notes as pitches (pads, chords, and MIDI
  notes at any pitch on the bank's channel) and slices as slices, and play them on the bank as it is at playback.
  With chromatic or chop mode off on that bank, those notes are silent. Older patterns play as before; patterns with
  such notes play them silent on older versions and stock.
- **Patterns while resampling:** at `RDY` / `REC`, PATTERN SELECT opens the pattern screen; a chosen pattern starts the
  recording with it, patterns can be changed while it records (pads, bank buttons, effect buttons and MFX all work
  there), PATTERN SELECT goes back, and REC ends the recording and stops the pattern. Effects act on the pattern until
  a pad is played.
- **`POL` chords while resampling:** chords play and are recorded (before, only one note at a time), within the 4
  voice channels the SP-404SX/A plays while resampling, as with Roland's firmware (4 mono or 2 stereo voices); a
  further note takes the place of an older one.
- **EXT SOURCE while resampling,** as on the SP-303: at `RDY` and `REC`, EXT SOURCE (held, latched with HOLD, or as
  MIDI note 46 on the unit's channel) turns the input on, heard and recorded with the pads and patterns, and its
  light shows it. It doesn't start the recording; a pad, a MIDI note or a pattern does. If EXT SOURCE was on before
  resampling, turn it on again at `RDY`.
- **Pan menu:** CANCEL does nothing (it used to open the START/END/LEVEL view).
- **Backups:** Roland's Backup Save / Load now include the settings files (`VARISPD.BIN`, `CHROMA.BIN`, `CHOP.BIN`,
  `MUTEGRP.BIN`, `PAN.BIN`); a Backup Load restores them at once. A backup made before v2.40 loads with every setting
  at its default.
- Known issue: rarely, under heavy `POL` load, a note can keep sounding; CTRL 2 `OFF` in the chromatic menu ends it.

## v2.30

New features. The version screen shows `2.30`. Output `sp404sx_up.bin` SHA-256
`5c11d13967b6c10949b2efb73e32793800fd883026b3dc6b677dc1cb34d5cdc9`.

- **Chop mode:** cuts one sample, between its start and end points, into 2–12 equal slices on pads 1–12 of its
  bank, without copying or changing anything on the card. In the SHIFT + MARK menu, CTRL 2 `EqL` and CTRL 3 the
  slice count (`C 2` … `C12`); **REC** confirms (it blinks when there is a change), MARK closes without changing
  anything. CTRL 3 stops at the most slices the sample has room for, `C--` if it is too short for two. Each slice
  is a normal pad (polyphony, patterns, MIDI, START/END/LEVEL, varispeed, mute group, pan) and starts with the
  source's GATE, speed, mute group and pan, LOOP off; chopping again (also at the same count, once CTRL 3 is
  touched) resets every slice. Only the slices play in a chopped bank; its other samples come back when chop mode
  is turned off (CTRL 2 `OFF` + REC, or SHIFT + MARK + CANCEL). Up to three chopped banks, one sample each. The
  menu stays open for the bank's pads. `X.ON` on the main screen. COPY turns a slice into a sample of its own;
  delete, exchange and copying onto a slice or the chopped sample are refused. Saved on the card (`CHOP.BIN`).
  Turn chop mode off on every bank before installing an older version or stock.
- **Chromatic mode:** `OFF` moved from CTRL 1 to CTRL 2 (left third, at once; `MON` turns the bank back on).
  CTRL 1 only picks the MIDI channel and never turns the bank on or off.
- **`C.ON` / `X.ON`** also show right after selecting a chromatic or chopped bank with its bank button.
- **Pan:** turning CTRL 3 while a pad plays glides to the new pan over about a tenth of a second instead of
  jumping, so fast pan moves no longer click.

## v2.20

New features. The version screen shows `2.20`. Output `sp404sx_up.bin` SHA-256
`8cb970c8697bad3cd1c3292dac20393c515025184ff62e6017631360fb1c6964`.

- **Mute groups:** each pad can be in mute group 1–10. A pad starting stops the other playing pads of its group,
  in any bank, from pads, MIDI or patterns (choke). **SHIFT + MARK** on the main screen opens a menu for the last
  pad played (MARK blinks): CTRL 1 sets the group (`OFF`, `M 1` … `M10`); MARK closes it, the edited pad plays,
  any other pad or button closes it. Saved on the card (`MUTEGRP.BIN`), following the sample on copy / exchange;
  delete, recording over or import clears it.
- **Pan:** each pad has its own pan. **SHIFT + START/END/LEVEL** (main screen, TIME/BPM page, chromatic menu; not in
  FWD mode) opens a menu for the last pad played (START/END/LEVEL blinks): CTRL 3 from `L50` through `C` to `R50`.
  Balance law: the far side goes down, nothing gets louder. Stereo and mono pads (a panned mono pad plays as a
  two-channel voice), from pads, MIDI, patterns and resampling, with varispeed and chromatic mode. Pads at `C` play
  as stock. Saved on the card (`PAN.BIN`), following the sample on copy / exchange; delete, recording over or import
  resets it.

## v2.12

Fixes only. The version screen shows `2.12`. Output `sp404sx_up.bin` SHA-256
`a717922dc42cadd133f5f23719e112817bd3239bc18460e5407f6a049a6aeeb1`.

- **Varispeed on long samples:** a sample long enough to stream from the card (more than about a second) no longer
  stops after its first second when its pad is started at a high speed: the last ~10 CTRL 3 positions before PTN,
  chromatic notes from about +7 up, or PTN at a fast pattern tempo (issue #1). Roland loads the card data a voice
  needs only after the voice's first blocks are made; faster than about 1.4x they ran out of it. The data is now
  loaded when it's needed. Normal speed, OFF and slower speeds are unchanged.

## v2.11

Fixes only. The version screen shows `2.11`. Output `sp404sx_up.bin` SHA-256
`a66d915701e90430fad1263ec63f8f1f7e5e0e441c9a5465d3139e5f877a52f4`.

- **Turning chromatic mode off:** hold SHIFT + TIME/BPM (the chromatic menu opens) and press CANCEL while both
  are still held: the bank goes back to normal pads (same as CTRL 1 fully left) and the menu closes for the main
  screen. Any other CANCEL works as stock (issue #2).
- SHIFT + TIME/BPM in the chromatic menu no longer leaves it: it works as from the main screen, turning the bank
  back on for the current pad if it's `OFF`, and the menu stays open. TIME/BPM alone leaves.
- **HOLD on every key** of a chromatic bank, as v2.10 intended: only the source pad latched, because Roland
  releases latched pads that have no voice of their own playing, and a key's note plays on the source's voice.
  A new note also drops the latch of a key held earlier, so that key plays on its next press. Turning a bank off
  (CANCEL gesture or CTRL 1 fully left) releases the note it's playing, so a held note doesn't keep sounding.

## v2.10

The version screen shows `2.10`. Output `sp404sx_up.bin` SHA-256
`733885e5935d0c2c4c887f0446afa8e2546d2520223cec7ccbe9297c08066b54`.

- **Chromatic mode per bank:** SHIFT + TIME/BPM opens a chromatic menu for the last pad played (TIME/BPM
  blinks) and makes its bank a keyboard for it: pad 1 = own pitch, + 1 semitone per pad. CTRL 1 MIDI channel
  (free ones only) or OFF, CTRL 2 mono (poly later), CTRL 3 octave −2 … +2. Several banks at once.
  MIDI on a bank's channel: note 60 = own pitch, silent above B6. Saved in `CHROMA.BIN`. SHIFT + TIME/BPM or
  TIME/BPM leaves the menu. Pads of a chromatic bank don't close the TIME/BPM or START/END/LEVEL page, and HOLD
  works on every pad of the bank.
- While resampling (`RDY` / `REC`) every MIDI note plays like a pad press, and the first one starts the
  recording (stock ignores MIDI notes while sampling).
- Varispeed now follows the sample on copy and exchange even between identical samples (it is moved when
  Roland's copy / exchange finishes, instead of only by matching sample fingerprints).
- The resampler handles speeds up to just under 8× (chromatic notes); PTN keeps its 4× limit.

## v2.00

First public release, a full new version over Roland's system 1.07, for the SP-404SX and SP-404A.
The version screen shows `2.00`. Output `sp404sx_up.bin`
SHA-256 `3093b7e677e285e4dd1f612d9f9ccc0df6e364998bc79f1ec52df0b9c11a7ffd`.

- **Varispeed on CTRL 3** (TIME/BPM page): per-pad tape-style speed. Fully left OFF, −12 to +7 semitones,
  fully right PTN.
- **PTN** follows the pattern tempo live, 0.25× to 4×, the same tempo Roland's Time Modify PTN uses.
- The display shows the BPM you hear on CTRL 3, CTRL 1 and CTRL 2; the CTRL 3 view stays on screen and the
  TIME/BPM button stays lit.
- Works with Time Modify; CTRL 2 resets varispeed as it resets Time Modify.
- Speeds saved on the card (`VARISPD.BIN`) and following the sample on copy and exchange.
- Version screen (hold MARK at power-on) shows `2.00`.
- Roland's factory hardware-test mode removed to make room.
- [Web patcher](https://good-scoop-labs.github.io/sp-404sx-extrafirmware/) (GitHub Pages, `docs/index.html`) and Python patcher (`patch.py`) with identical results.

Development history (internal test builds 1 to 13) is in [docs/DEV_NOTES.md](docs/DEV_NOTES.md).
