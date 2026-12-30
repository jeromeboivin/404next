# Status

What has been confirmed on hardware, and what hasn't yet. Releases v3.10 and v3.00 are the builds the owner tested on the SP-404A,
byte for byte. EXTRAfirmware's releases, tested by its authors: v2.42 = v2.42 test build C, byte for byte (DEL +
a held pad erases chromatic notes and slices; the octave on the pattern record page). v2.41 = v2.41 test build A plus the `2.41` version
screen (one byte; a pattern's chromatic notes stop with the pattern). Release v2.40 = v2.40 test build H, byte for byte (which
includes polyphonic chromatic mode, Backups, chromatic notes / slices in patterns, patterns while resampling and the
fixes of test builds C .. H). Release v2.30 = chop test build B (which includes the
pan glide and the chromatic CTRL 2 `OFF`) plus the `2.30` version screen (one byte). Release v2.20 = test build pan C1 (which includes the
mute groups) plus the `2.20` version screen (two bytes). Release v2.12 = test build v2.11-issue1b plus the `2.12`
version screen (one byte). Release v2.11 = the last fix test build plus the `2.11` version screen. Release v2.10 =
test build v2.10c (byte-identical).
Release v2.00 = internal build 13 plus the `2.00` version screen. The SP-404SX and SP-404A run the same firmware, so this applies to both.

## 404Next v3.21, a pre-release

**This build (update file `548b8adc…`) was installed on the owner's SP-404A on 2026-12-30 and used by hand for a short time.** No problem was
reported, but there is no list of what was tried, so nothing below counts as confirmed by it. In the emulator: every test, the flash gate with all its sessions, and the loop
trim's robot on a build whose card files are the same to the byte.

Confirmed by robot on the owner's SP-404A, 2026-12-29, on earlier builds, before MIDI and EXTRAfirmware v2.42 were added:

- the bass ([`docs/plans/hardware-test-bass.md`](../../docs/plans/hardware-test-bass.md));
- the pitch of steps, and long samples' high notes on time: 15 checks
  ([`docs/plans/hardware-test-step-pitch.md`](../../docs/plans/hardware-test-step-pitch.md));
- the loop trim: 24 checks ([`docs/plans/hardware-test-loop-trim.md`](../../docs/plans/hardware-test-loop-trim.md)). `TRIM.PLG` is the same file.

Not confirmed on hardware: the drums and the bass by MIDI, and what comes from EXTRAfirmware v2.42 (below). No detailed listening test on the
machine yet: the bass, the pitches and the loop trim. Not tried: an SP-404SX.

### The move to EXTRAfirmware v2.42

**In the emulator only.** Not on hardware: what the section of v2.42 below confirms was seen by upstream, on their build; here their
functions are cut up and sit at other addresses. Checked by `crates/four0four-next-machine/tests/new_base.rs`: a chromatic key and a slice
erase their own notes only; the octave set at `REC` and `ErS`, kept while a key is held; a plain pad erases its steps, one with
a pitch of its own too, and has no octave.

The `DIAG=1` build doesn't fit any more. That was so before this move.

## 404Next v3.20 (the generator)

**The release build itself (update file `6ce3e74a…`) is installed on the owner's SP-404A**, 2026-12-28, after the release: the update went
fine. The tests below were not run again on it. They were made on a test build whose update file differs by four bytes: a digit of the version text, the number of the interface with the
card's files, and where Roland's heap starts (4 KB further). The card's files were built again from the same source for it: the same number, and
the conversion's place in memory. Confirmed on the same SP-404A, on the test builds:

- the generator and the conversion: all 20 checks of the robot's test
  ([`docs/plans/hardware-test-generator.md`](../../docs/plans/hardware-test-generator.md)), 2026-12-28;
- MARK and the three knobs, by hand, by the owner, 2026-12-28: good at first glance;
- step entry's ratchets, probabilities and volumes: the robot's 14 checks
  ([`docs/plans/hardware-test-steps.md`](../../docs/plans/hardware-test-steps.md)), 2026-12-26. The pads' lights in its new views
  are still to be looked at.

## 404Next v3.10 (the move to EXTRAfirmware v2.41)

**Confirmed on hardware** (the owner's SP-404A, 2026-12-26, update file `0d782a37…`): all 24 checks of the robot's test
([`docs/plans/hardware-test-3.10.md`](../../docs/plans/hardware-test-3.10.md)), where a robot on the test
card works the panel, and a program reads the card back and compares it with what the same robot gives in the emulator. It doesn't press the real buttons or hear the
outputs: for those the owner played 3.10 with their own sounds afterwards, and found everything good. Not covered by these tests: an SP-404SX,
MIDI, and the exchange with a real PO-32. What the sections of v2.41 and v2.40 below confirm was
seen by upstream, on their builds: the code around it is now ours, and resampling differs (12 voices, the pattern plays
on, the final REC records at once).

In the emulator, the flash gate passes with every session (`tests/scripts/`, `firmware/tests/scripts/`), among them new ones
for chords, 12 voices and 12 notes while resampling, another pattern chosen while resampling, EXT SOURCE, and the settings
through a Backup Save and Load, the sidechain's and the drums' too (`backups.rs` has the cases around it: older backups,
missing files, a full card). Rust tests (`crates/four0four-next-machine/tests/new_base.rs`) cover chromatic notes and
slices in patterns, the sound of EXT SOURCE in a resample, and a backup made by 1.07, which loads with every setting at its
default; `render.rs` and `render_edges.rs` the render, sample for sample against 1.07; `pol_load.rs` notes left after their key.

**Notes that kept sounding.** Two causes found and fixed in the emulator (a key let go after the page changed; MARK on a held `POL`
key). The stuck `POL` note upstream reports was not reproduced as they describe it, so it stays a possible issue.

**An overload that didn't end, fixed and confirmed on hardware.** Many quick `POL` chords two octaves up on a long stereo source with GATE
and LOOP: on the owner's SP-404A notes played on after the last key, and a resample stayed at `rEC` with no button answering. With the fix, on the same machine
and card, there is silence one second after the last key and the resample goes on to its end. In the emulator with a slow card the last notes can go on for a few seconds.

**Open: a pattern render that started late, once.** With an earlier 3.10 build, one render of the 20 made on the SP-404A began 14.5 ms into the pattern: its
first hit was cut and the loop clicked. Not seen again, not reproduced in the emulator, cause unknown. Rendering again gives a good pad.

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

## v2.42 (erasing chromatic notes and slices from a pattern, the octave while recording)

Confirmed on hardware (the owner's reports, not item by item):
- Erasing with DEL + a held pad (test builds A and B); the octave on the record page (test build C, which is the release
  file byte for byte). On B the display flickered between the octave and the pattern's step; fixed in C.
- On v2.41, before the fix: HOLD in `ErS` erases chromatic notes and slices too; a held pad lights in every kind of bank.

Checked in an emulator only (404Next's, on the release file): the octave steady at `REC` and `ErS`; erasing one of two
octaves, `MON` and `POL`; keys held or latched while CTRL 3 turns or DEL is pressed; the octave kept over a power cycle.

Not checked: the `DIAG=1` build of this version (it has the erase fix, not the octave), `ptndump.py` on a real pattern
file.


## v2.41 (a pattern's chromatic notes stop with it)

Confirmed on hardware:
- Test build A: a pattern's chromatic notes stop when the pattern stops, also one-shot (GATE off), `MON` and `POL`;
  on a `POL` bank, keys and MIDI notes played over the pattern play on; the user report reproduced on v2.40 first.
- The release file (test build A plus the version screen `2.41`): version screen and a pattern stop checked.

## v2.40 (polyphonic chromatic mode, patterns, Backups)

Confirmed on hardware:
- Polyphonic chromatic mode (test builds A0 … F, E3b): CTRL 2 `OFF` / `MON` / `POL`; chords from pads and MIDI with
  note ownership and releases, HOLD, MIDI over latched keys, 12 notes then a 13th; SUB PAD
  replaying the last pad pitch; the 11-pad cache (pads silent while `POL`, back after `MON` / `OFF`, power cycles,
  delete / copy / exchange on them, sampling into an empty one); chords of long mono and stereo samples at octave +2
  forwards and in reverse with no flam; releases on time under load; chop and `POL` excluding each other.
- Backups (test build A): Backup Save / Load / Delete with the settings files; settings back after a Load without a
  power cycle.
- Chromatic notes in patterns (test builds A, C): recording and playing keys, chords and MIDI notes; each key lighting
  its own pad live, from MIDI and from patterns. Chop slices in patterns (test build D): playback, silent with chop
  mode off, a re-chop playing the new slices, older patterns as before, quantize / chains, and erase
  with HOLD (a held key or slice didn't erase its notes until v2.42).
- Patterns while resampling (test build B): PATTERN SELECT at `RDY`, the recording starting with the pattern and in
  time, starting / stopping / queuing patterns and playing pads while recording, the ignored buttons, chromatic /
  chop / destination-pad / empty patterns, the time limit, a MIDI stop, the regression, the diagnostics load run.
- `POL` chords while resampling, by hand and from a pattern (test build C).
- The pattern page while resampling (test builds D, E): bank buttons, effect buttons (effects on the pattern, also
  back on the resampling page), MFX held and released with the pattern playing and the recording running.
- EXT SOURCE while resampling (test builds F, G): heard and recorded, its light, not starting the recording; the pan
  menu's CANCEL doing nothing.
- Each `POL` note its own velocity (test build H): "velocity is good now".
- The release file itself is test build H byte for byte (version screen `2.40`). Stock, read in the image and heard:
  4 voice channels play while resampling (8 of the 12 slots are reserved for the recording).

Not yet seen on hardware:
- Patterns with chromatic notes or slices on stock / v2.30 (from the code: those notes are silent).
- Known issue, not solved: a `POL` note that kept sounding once under heavy load (octave +2, reverse, long stereo
  source; DEV_NOTES "Stuck POL note"); not reproduced since. CTRL 2 `OFF` ends it.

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
