# Changelog

## v3.21 (pre-release)

The version screen shows `3.21`. Output `sp404sx_up.bin` SHA-256 `548b8adc2b482517bdcbdaf9ccbb8fa6776d5e194099f91fa28ad4d42df941e8`; the card's files
are release assets, their SHA-256 in [INSTALL](docs/INSTALL.md#4-add-the-files-on-the-card).

Tested on the computer and in the emulator. The bass, the pitch of steps and the loop trim also by a robot on an SP-404A, on earlier builds; MIDI and
what comes from EXTRAfirmware 2.42 in the emulator only. This build itself was installed on an SP-404A and used by hand for a short time
([STATUS](docs/STATUS.md)).

- **Bass:** LO-FI on the drums' page. A bass synthesizer with a line of 16 steps for each of the drums' patterns: notes, lengths, slides,
  accents, and a chance for each step. 16 sounds for hip-hop, house, techno, electro and acid, with a choice of waves, a supersaw, a
  resonant filter, drive and glide. Saved in `/404NEXT/BASS.BIN`, and in the backups.
- **Drums and bass by MIDI,** while their page is open. Notes (drums on channel 10, notes 36 to 51; bass on channel 11, with slides and
  accents), recorded too in write mode; Program Change for the pattern; Control Changes for the knobs, pitch bend and modulation for the
  bass. They follow the MIDI clock, Start, Stop, Continue and Song Position, as the MIDI SYNC setting says. QUANTIZE + CTRL 3 sets the
  channels. In the emulator only so far, not tried on a real unit.
- **From EXTRAfirmware 2.42** (its entry is below; in the emulator only so far, not tried on a real unit in our build):
  - **Fixed, erasing in a pattern:** while recording, DEL (`ErS`) and a held pad erases a chromatic key's notes or a chop slice's. Before, only HOLD
    did, with everything else.
  - **The octave while recording a pattern:** with a chromatic bank shown, SHIFT + TIME/BPM shows its octave and CTRL 3 changes it.
- **Drums:** a sound recorded with an accent (SHIFT + BANK E/J + a key while playing) keeps the accent in the pattern.
- **Drums and bass on a pad:** with one of the sampler's effects on, the sample is made through it, in stereo.
- **Step entry, pitch:** TIME/BPM, then hold a step and turn CTRL 3, for the pitch of each step, -24 to +24 semitones. Kept in the pattern, and heard in
  pattern mode, in a render and after a backup. An SP-404 without 404Next plays such a pattern at the pads' own pitch.
- **Patterns, long samples made faster** (a step's pitch, varispeed): their hits no longer wait for the card. They came up to 25 ms late, two octaves up.
  Measured on an SP-404A for a step's pitch; for varispeed, in the emulator only.
- **Drums:** a pad that plays while a pattern is put on a pad could have very short holes. It goes on without any.
- **Drums:** with many pads playing, the heaviest patterns could leave no time for the buttons. The bass, then the drums, now give way, and the
  display shows `CPU`.
- **Loop trim:** `CUt` in the features menu. Finds the beats of the sample on a pad and puts its start and end a whole number of bars apart, 1 to 128,
  following the music rather than a tempo; or takes the silence off both ends. MARK, TAP TEMPO and the CTRLs correct it, LOOP plays the seam, REC stores the points
  and DEL then deletes the rest. File: `TRIM.PLG`.
- The files on the card use 204 KB of Roland's free memory, 176 before. The update file, `BROWSER.BIN` and every `.PLG` must be of the same
  release.

## v3.20

The version screen shows `3.20`. Output `sp404sx_up.bin` SHA-256 `6ce3e74ac1ad48d5af763b0a140c5d15467e67a1ed73645cff4558535ea4cb16`; the card's files
are release assets, their SHA-256 in [INSTALL](docs/INSTALL.md#4-add-the-files-on-the-card).

- **Generator:** MARK on the drums' page. New drum sounds, sets of 12 patterns for them, or both, made on the SP-404 by two small trained
  models in under a second, while the drums play on. MARK redoes one pattern; CTRL 1 to 3 set the type of a sound, the daring of the draws
  and the number of hits. Nothing changes until REC, and DEL takes the last REC back. Files: `GENERATE.PLG`, `GENDRUMS.MDL`, `GENPATS.MDL`.
- **Drums turned into samples and a pattern:** SHIFT + RESAMPLE on the drums' page. A sample for each sound on a bank's pads, and one of the
  SP-404's own patterns that plays them. File: `CONVERT.PLG`.
- **Drums:** a sound alone put on a pad is at least 186 ms long, because Roland's import refuses very short ones (a closed hat was refused).
- The files on the card use 176 KB of Roland's free memory, 140 before. The update file, `BROWSER.BIN`, every `.PLG` and the two `.MDL` must be
  of the same release.
- **Step entry, ratchets:** hold a step and turn CTRL 2 for any rhythm of hits and silences in four or three parts, drawn on
  the display. It was 1 to 4 even hits.
- **Step entry, probability:** hold a step and turn CTRL 1 for how often it plays, 0 to 100, and CTRL 3 for how often its
  ratchet does (a plain hit plays instead). Kept in the pattern, and played in pattern mode once the menu has been opened
  since power-on.
- **Step entry, volume:** START/END/LEVEL shows four steps as columns of pads, at 33, 66 or 100 %. Hold a pad and turn CTRL 3
  for 1 to 127.
- **Step entry:** pads 9 to 12 no longer show the beats of the bar, which looked like steps. CTRL 1 turns the pages, SHIFT +
  CTRL 1 those of the bar. Another grid starts where the page was.
- **Step entry:** changing a pattern while it plays no longer starts it again from the top.

## v3.10

The base moves from EXTRAfirmware v2.30 to their **v2.41**. Tested on an SP-404A. The version screen shows `3.10`. Output `sp404sx_up.bin`
SHA-256 `0d782a37092566ca6c4e1f7f8388b6233c2f6c8bed782571619de096e164b627`; the card's files are release assets, their SHA-256 in
[INSTALL](docs/INSTALL.md#4-add-the-files-on-the-card).

- **From EXTRAfirmware 2.40 and 2.41** (their entries are below):
  - **Chords** on a chromatic bank: CTRL 2 `POL` in its menu, up to 12 notes of a mono sample, 6 of a stereo one, each at
    its own velocity.
  - **Patterns record chromatic notes and chop slices** and play them on the bank. The notes stop with the pattern.
  - **Backup Save and Load keep the settings:** speeds, chromatic banks, chopped banks, mute groups and pans.
  - **EXT SOURCE while resampling**, and **PATTERN SELECT while resampling** to change to another pattern.
  - Chromatic keys light their own pad, SUB PAD on a chromatic bank replays the last pitch, CANCEL does nothing in the
    pan menu.
  - **Notes that kept sounding, fixed** (two causes, both also in EXTRAfirmware 2.41; found in the emulator): a chromatic key let go
    after the page had changed, by PATTERN SELECT say, in `MON` as in `POL`; and MARK pressed while a `POL` key was held. Whether the
    stuck `POL` note that EXTRAfirmware reports was one of these isn't certain.
  - **Fast `POL` chords no longer hold the SP-404 for good** (upstream's code too): many notes two octaves up on a long stereo sample could
    play on after their keys, or leave a resample at `rEC` with no button answering. The last ones can still go on for a second or two.
- **What differs from theirs while resampling:** 12 voices play, not 4, chords included; the pattern plays on when the
  recording starts and when it ends; the final REC records at once, so there is no wait at `RDY`.
  PATTERN SELECT works before the recording too, and so does EXT SOURCE (below).
- **Backups hold the sidechain's settings and the drums too**, back at once after a Load. A backup without them (Roland's,
  3.00's) puts the sidechain at its defaults and leaves the drums as they are. The sidechain's file is now
  `/ROLAND/SP-404SX/SMPL/SIDECHN.BIN`; one in `/404NEXT`, from a test version, is moved.
- Fixed: after a Backup Load the sidechain turned nothing down until power-off, though its page said it was on.
- **A menu for the features on the card:** SHIFT + SUB PAD now opens a menu instead of the sample browser. CTRL 1 chooses
  (`Lib` the browser, `StP` step entry, `SdC` the sidechain, `drU` the drums, `rnd` the pattern render), REC enters, CANCEL comes back to the menu,
  and CANCEL there closes it. It opens in pattern mode too, on step entry, once it has been opened since power-on.
- **Step entry enters slices:** SUB PAD + a pad that is a slice chooses it, and its steps play the bank's slices as they are at
  playback, silent with chop mode off. The pad shows and edits its plain notes too. Every note you don't edit is written back
  as it was. Fixed: a pad's light stayed on after choosing it, as if it were a step.
- **Drums** (prototype, played on one SP-404A; the exchange with a real PO-32 is untried): `drU` in the menu. A drum synth and sequencer, inspired by and
  compatible with the PO-32: 16 sounds, 16 patterns, chains, 16 effects, pitch and morph knobs, on the 12 pads and BANK A–D. It adds new
  synthesis of its own: a metal section (hats, cowbell) and a partials section (cymbals, tambourine, clave). Bounces to a
  pad, follows the SP-404's patterns, and exchanges sounds and patterns with a PO-32 by audio, both ways. See the user
  guide.
- **Pattern render:** `rnd` in the menu. A pattern onto an empty pad, 1, 2, 4 or 8 times round, at its tempo or another, mono or stereo:
  silent, faster than it plays, dry (no effects, sidechain or drums), at the level heard. The pad loops without a gap: what
  rings at the end is added to the start. A pattern that plays stops, and doesn't start again. See the user guide.
  - Known issue: once in 20 renders on the SP-404A, with an earlier build, the pad began 14.5 ms into the pattern (first hit cut, a click at the loop). Cause unknown; render it again.
- **Plugins:** the sidechain, step entry, the drums and the render are files of their own next to `BROWSER.BIN` in `/404NEXT`:
  `SIDECHN.PLG`, `STEPS.PLG`, `DRUMS.PLG`, `RENDER.PLG`. One left out takes only its feature away. They run in 140 KB of Roland's free
  memory instead of 16. The update file, `BROWSER.BIN` and every `.PLG` must be of the same release: with 3.00's, or a test version's,
  the menu doesn't open or lacks features ([INSTALL](docs/INSTALL.md#4-add-the-files-on-the-card)).

- **Live resample:** RESAMPLE with a pattern playing. The pattern plays on and is heard while you choose the
  destination (pads holding a sample stay silent there), through the recording and after it. The final REC records
  at once, wherever the pattern is (1.07 stopped the pattern, and waited for the next pad or note). All 12 voices play
  while recording (1.07: 4 mono or 2 stereo); line-in sampling gets the 12 voices too, and still stops the pattern.
  With nothing playing, a resample also records from its final REC, as sampling does.
- **A pattern and the recording together:** once the destination of a resample is chosen, PATTERN SELECT opens the
  patterns, and the one pressed starts from its top with the recording, also when another was playing. The new pad begins
  as with 1.07's own start. PATTERN SELECT again without choosing goes back, the destination kept.
- **EXT SOURCE** can be turned on as soon as the destination is chosen.
- **Effects while resampling** act on all that is heard (pattern, pads, input). On 1.07 one turned on before a pad was
  played went to the empty destination, and the pads that had it lost it. The other pads keep the effect afterwards.
- The features menu no longer opens over the pattern screen of a resample.

## v3.00

The first release as **404Next** (built on EXTRAfirmware v2.30, whose changes are listed below). The version screen
shows `3.00`. Output `sp404sx_up.bin` SHA-256
`49642c1c92e6d146dd0e5b0179ede40a3b93255fc1eff999f7ac48faa124cad4`; the sample browser's file `BROWSER.BIN`
(a release asset) SHA-256 `e2db8683308b52f2b02a1fdf036278aa0ef0ee3fc953275b8aca52fd796131b7`.

- **Sample browser:** **SHIFT + SUB PAD** (FUNC on the SP-404SX) on the main screen, in sample mode, lists the folders
  in `/LIBRARY` on the card, then a folder's WAV and AIFF files, 12 to a page on the pads, in the import's order. The
  bank buttons choose one of ten pages (pressed again: pages 6 to 10, the LED blinking), CTRL 1 the group of 120
  (`G 1` … `G99`). A pad scrolls its item's name once; a folder's pad pressed again opens it. CANCEL goes back, and
  closes the browser from the folders. `ENP` for an empty library or folder; a card without `/LIBRARY` gets one.
  While it is open the pads play no pad samples; MIDI still plays.
- **Preview:** a file's pad also plays the file once, dry, at a pad's default level: any WAV or AIFF the browser lists
  (8, 16 or 24-bit, mono or stereo, any rate, converted to 44.1 kHz as it plays). The same pad again, another file's
  pad (which plays that file instead), CANCEL or a load stops it; it keeps playing while REC's destination is chosen.
  A file it can't read shows `UnS`. No pad is used.
- **Loading:** a file's pad (REC blinks), REC, the destination bank and pad (`A--` … `J12`; as when sampling, free pads blink),
  REC. Roland's own import conversion writes the pad, with the import's default settings, and the file stays in the
  library. A pad that has a sample asks once more (`rEP`, REC blinking); CANCEL steps back. A protected bank shows
  `Prt`; the import's `UnS`, `FUL` and `EJC` show as with the import. A replaced pad's speed, mute group and pan reset,
  as after an import.
- **The browser's code is a file on the card**, `/404NEXT/BROWSER.BIN`, read the first time SHIFT + SUB PAD is
  pressed; without it the combination does nothing. It runs in 16 KB taken from Roland's free memory (heap).

## v2.42

A fix and an addition. The version screen shows `2.42`. Output `sp404sx_up.bin` SHA-256
`7f3eb2654bf3ea71e5e5081152444d942b8ae93dda80b79b33b3cb689a3c7f49`.

- **Fixed:** while recording a pattern, DEL (`ErS`) and a held pad now erases a chromatic key's notes or a chop slice's
  notes (before, only HOLD, which erases everything, removed them). A key erases its pitch at the octave set now.
  Patterns recorded on v2.40 and v2.41 can be erased too.
- **The octave while recording a pattern:** on the pattern record page, with a chromatic bank shown, SHIFT + TIME/BPM
  shows its octave (TIME/BPM blinks) and CTRL 3 changes it, for recording and for erasing. TIME/BPM closes it.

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
