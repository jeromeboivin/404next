# Status

What has been confirmed on hardware, and what hasn't yet. Release v3.00 is the build the owner tested on the SP-404A,
byte for byte. Release v2.30 = chop test build B (which includes the
pan glide and the chromatic CTRL 2 `OFF`) plus the `2.30` version screen (one byte). Release v2.20 = test build pan C1 (which includes the
mute groups) plus the `2.20` version screen (two bytes). Release v2.12 = test build v2.11-issue1b plus the `2.12`
version screen (one byte). Release v2.11 = the last fix test build plus the `2.11` version screen. Release v2.10 =
test build v2.10c (byte-identical).
Release v2.00 = internal build 13 plus the `2.00` version screen. The SP-404SX and SP-404A run the same firmware, so this applies to both.

## 404Next v3.00 (sample browser, with preview)

Confirmed on hardware (the owner's SP-404A, 2026-12-11, following the step-by-step test with its test library,
[`docs/plans/hardware-test-3.00.md`](../../docs/plans/hardware-test-3.00.md)); everything worked:
- installing, and the version screen `3.00`;
- everything from v2.30 still working;
- opening and leaving the browser, listing and paging, a long list (more than 120 files), `ENP`, what is listed
  and what is refused (`UnS`);
- preview: every format of the test library, stopped by its pad, by another file's pad and by CANCEL, kept
  playing while REC's destination is chosen; dry with an effect on; a long file playing without gaps while pads
  play; its level matching a pad's;
- loading a file onto an empty pad, a large file (tens of seconds), replacing a pad's sample (`rEP`, with its pan
  and speed reset), a protected bank (`Prt`), and the loaded pads still playing after a power cycle.

In the emulator, the flash gate passes on the release with every stock session and the browser's own
(`firmware/tests/scripts/`): opening and leaving, listing and paging, loading onto an empty pad (which then plays
the file, also after a power cycle), replacing a pad (`rEP`), a protected bank (`Prt`), an unsupported file
(`UnS`), pattern mode refusing it, preview (a file played exactly as a pad plays it; stopped by its pad, by
another file's pad, by CANCEL and by a load; WAV and AIFF, 8 to 24 bits, mono and stereo, 22.05 and 48 kHz), and
the version screen `3.00`.

## v2.30 (chop mode, pan glide, chromatic CTRL 2 OFF)

Confirmed on hardware (chop test builds B, the last one being the merged branch byte for byte):
- Chop mode: SHIFT + MARK menu, CTRL 2 `OFF` / `EqL`, CTRL 3 `C 2` … `C12`, REC blinking and confirming, MARK
  closing without changes; slices playing between the source's start and end points; only the slices playing in a
  chopped bank; three chopped banks at once; `X.ON` (and `C.ON` on a bank that is also chromatic); the menu staying
  open for the bank's pads; COPY of a slice to an empty pad; turning off with CTRL 2 `OFF` + REC; `CHOP.BIN` across
  power cycles; CTRL 3 stopping at the slice limit (`C--` on a sample too short); re-chopping at the same count;
  slices following the source's GATE with LOOP off.
- `C.ON` / `X.ON` right after a bank button.
- Chromatic menu: `OFF` on CTRL 2 (at once), CTRL 1 only picking the channel.
- Pan glide: no clicks when turning CTRL 3 quickly while a pad plays.
- The release file itself (SHA-256 `5c11d139…`): version screen `2.30`, chopping and playing slices.

## v2.20 (mute groups, pan)

Confirmed on hardware:
- Mute groups (test builds mute A, B, C): SHIFT + MARK menu, MARK blinking (MARK = button 36, LED 18), CTRL 1
  `OFF` / `M 1` … `M10`, every way of closing, choke across banks / MIDI / patterns, `MUTEGRP.BIN` saved and
  loaded, groups following copy / exchange and cleared by delete / recording over; MARK not left "held" after
  leaving the main screen with MARK down (build C).
- Pan (test builds pan A, B, C1): SHIFT + START/END/LEVEL menu from the main screen, every TIME/BPM page view and
  the chromatic menu (not in FWD mode), START/END/LEVEL blinking, CTRL 3 `L50` … `C` … `R50`, every way of closing,
  `PAN.BIN` saved and following the sample; the reorganised saving / copy / exchange of varispeed, chromatic mode and
  mute groups; stereo pads panned (B) and mono pads panned as two-channel voices at unity (C1, chosen over the
  −3 dB variant C2).

Not yet seen on hardware: the `2.20` version screen (the only change from the tested build).

## v2.12

Confirmed on hardware (test build v2.11-issue1b):
- Long samples (streamed from the card) with varispeed play to the end, at the fast end of CTRL 3 (issue #1) and
  at slower speeds (the first issue #1 test build had cut them off at every speed).

Not yet seen on hardware: the `2.12` version screen (the only change from the tested build).

## v2.11

Confirmed on hardware (fix test builds):
- SHIFT + TIME/BPM + CANCEL turns the bank off and returns to the main screen; CANCEL alone works as stock.
- SHIFT + TIME/BPM in the menu keeps it open and turns an `OFF` bank back on; TIME/BPM leaves.
- HOLD latches every key of a chromatic bank (both ways: HOLD then key, and key then HOLD), and playing another
  key moves the note.
- Turning a bank off releases a held note.
- Version screen `2.11`.

Still not tested: the v2.10 list below.

## v2.10

Confirmed on hardware (test builds E1 … v2.10c):
- Chromatic mode: SHIFT + TIME/BPM opens the menu (TIME/BPM blinks) and makes the last pad's bank a keyboard;
  all 12 pads play in semitones, including empty ones; loop pads switch notes correctly.
- Menu: CTRL 1 MIDI channel (free ones only, OFF fully left), CTRL 2 `MON`, CTRL 3 octave; leaving with
  TIME/BPM or SHIFT + TIME/BPM (v2.11: SHIFT + TIME/BPM stays), and with another pad when the bank is OFF.
- MIDI on a bank's channel (note 60 = own pitch); `C.ON` on the main screen.
- Resampling: chromatic pads and MIDI play at `RDY` / `REC`, and any MIDI note starts the recording.
- TIME/BPM and START/END/LEVEL pages stay open for pads of a chromatic bank; MARK keeps the chromatic pitch.
  (HOLD was listed here, but on hardware only the source pad latched; fixed in v2.11.)
- Varispeed follows copy and exchange, including between identical samples.
- Version screen `2.10`.

Not tested yet:
- Several chromatic banks at once on different channels, and `CHROMA.BIN` across power cycles with them.
- A chromatic source whose sample is deleted or replaced (the bank should turn off).
- Pattern playback and pattern recording with chromatic banks (should play the source at its own pitch).

## v2.00

### Confirmed on hardware

- Installing through Roland's normal card update, and going back to stock with Roland's original file.
- CTRL 3 varispeed: audible speed change, display BPM, OFF position, normal playback elsewhere.
- PTN locking to the pattern tempo and following tempo changes.
- CTRL 1 / CTRL 2 showing the tempo you hear; CTRL 2 resetting varispeed.
- Saving across power cycles; copy, exchange, delete, recording and resampling with varispeed pads.
- TIME/BPM light staying on, and the CTRL 3 view staying on screen.
- Everyday use of the rest of the sampler (effects, recording, patterns) unchanged.

### Not tested yet

- The `2.00` version screen text (two digit offsets in Roland's version routine; the same kind of change
  as internal test build 1, which was confirmed on hardware).
- **Many fast PTN pads at once** (up to 4× sample reading): possible dropouts.
- The TIME/BPM page's automatic exit in pattern mode while the CTRL 3 view is shown (one-byte fix found
  in a code review; matches Roland's behaviour for the CTRL 1 / CTRL 2 views).

### Checked in software

- Every changed byte maps to a planned patch; Roland code that would branch into, point into or load
  constants from reused areas was ruled out by the build checks.
- Host tests (`src/tests`): resampler bit-exact against a reference in 760 cases; 300 million samples under
  AddressSanitizer / UBSan; 16 persistence cases; 52 TIME/BPM page cases.
- Both patchers give a byte-identical file to the build (`src/tools/check_web_patch.js`).

## Known limits

See "Limits and notes" in the [user guide](USER_GUIDE.md#limits-and-notes).
