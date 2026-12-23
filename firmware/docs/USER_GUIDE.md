# SP-404SX/A EXTRAfirmware user guide

Everything here applies to the SP-404SX and SP-404A alike. EXTRAfirmware adds these features, each with its own
controls; everything else works as with Roland's firmware:

| Feature | How to open it | Control |
|---|---|---|
| [Varispeed](#varispeed-ctrl-3) | Select a pad, press **TIME/BPM** | CTRL 3 |
| [Chromatic mode](#chromatic-mode) | Play a pad, press **SHIFT + TIME/BPM** | CTRL 1 (MIDI channel), CTRL 2 (`OFF` / `MON` / `POL`), CTRL 3 (octave) |
| [Mute groups](#mute-groups) | Play a pad, press **SHIFT + MARK** on the main screen | CTRL 1 |
| [Chop mode](#chop-mode) | Play a pad, press **SHIFT + MARK** on the main screen | CTRL 2 (on / off), CTRL 3 (slices), REC to confirm |
| [Pan](#pan) | Play a pad, press **SHIFT + START/END/LEVEL** | CTRL 3 |
| [Patterns while resampling](#patterns-while-resampling) | At `RDY` / `REC`, press **PATTERN SELECT** | Pads choose patterns |

Also: chromatic notes and chop slices [in patterns](#chromatic-notes-and-slices-in-patterns), the external input
[while resampling](#ext-source-while-resampling), and the settings files [in Roland's backups](#backups).

Pads at their default settings (varispeed OFF or normal, no mute group, pan `C`) play bit-for-bit as stock.

## Varispeed (CTRL 3)

Varispeed plays a pad faster or slower, with pitch and tempo changing together, like a tape or turntable.
Each pad has its own setting.

| CTRL 3 position | Display | Speed |
|---|---|---|
| Fully left (last few positions) | `OFF` | Normal; the pad plays exactly as stock |
| From just right of OFF to the centre | BPM | −12 semitones (half speed) up to normal |
| Centre | BPM | Normal |
| From the centre to just left of fully right | BPM | Normal up to +7 semitones (about 1.5×) |
| Fully right (last few positions) | `PTN` | Follows the pattern tempo |

The steps are smooth rather than whole semitones, so every BPM step on the display is a small change in
pitch. The display shows the **BPM you hear**: the pad's tempo (with Time Modify) × its speed.

After you turn CTRL 3, the display keeps showing the varispeed BPM until you turn CTRL 1 or CTRL 2 or press
TIME/BPM. The TIME/BPM button stays lit.

### PTN: follow the pattern tempo

With CTRL 3 fully right, the pad's speed is set so that its tempo matches the pattern tempo, tape style
(the pitch moves with it). It follows the pattern tempo live: change the pattern BPM and the pad follows.
The speed can go from 0.25× to 4× (two octaves down to two octaves up).

- The pad's tempo is the one CTRL 2 shows (the original BPM), or the Time Modify BPM if CTRL 1 is set to a BPM.
- If Time Modify is set to `PTN` (CTRL 1 fully right), Roland's Time Modify already follows the pattern, so
  varispeed PTN leaves the speed at normal.
- Moving the start or end mark makes the SP-404SX/A recalculate the sample's BPM from the new marked length
  (Roland's behaviour), so PTN re-fits the marked region to the pattern and the speed can change.

### With Time Modify (CTRL 1)

Time Modify and varispeed work together: Time Modify stretches the sample to its BPM without changing
pitch, then varispeed speeds the result up or down like tape.

- **CTRL 1** shows the Time Modify BPM × the pad's speed (`OFF`, `PTN` and `---` show as before).
- **CTRL 2** shows the original BPM × the pad's speed.
- **Moving CTRL 2 resets varispeed** to normal, just as Roland's CTRL 2 resets Time Modify.

## Chromatic mode

Chromatic mode turns a bank into a keyboard for one of its samples. Pitch and speed change together, like
varispeed, so higher notes are also shorter. Any number of banks can be chromatic at once, each with its own
sample, MIDI channel and octave.

### Turning it on: the chromatic menu

Play the pad you want, then press **SHIFT + TIME/BPM**. The chromatic menu opens and the TIME/BPM button
blinks. That pad's bank is now chromatic with it as the source: pad 1 plays it at its own pitch, pad 2 one
semitone higher, up to pad 12 (+11). Empty pads in the bank play too.

| Control | Display | Sets |
|---|---|---|
| CTRL 1 | `C 1` … `C16` | MIDI channel for this bank. Only channels that are free are offered (not the SP-404SX/A's own two MIDI channels: its channel for banks A–E and the next one for banks F–J; not another chromatic bank's). Picking a channel never turns the bank on or off. |
| CTRL 2 | `OFF`, `MON`, `POL` | Left third = `OFF`: the bank goes back to normal pads at once. Middle third = `MON`: on, one note at a time. Right third = `POL`: on, polyphonic (see below). Turning the bank back on uses CTRL 1's channel, or the first free one if another bank has taken it meanwhile. |
| CTRL 3 | `o-2` … `o 2` | Octave of the 12 pads: two octaves down to two octaves up |

Press **TIME/BPM** to leave the menu (SHIFT + TIME/BPM in the menu keeps it open and turns the bank back on if it
is `OFF`). With CTRL 2 at `OFF`, pressing another pad also leaves it, as on the TIME/BPM page; while the bank is
chromatic, pads in the menu just play. To change the settings later, play a pad of that bank and press
SHIFT + TIME/BPM again; opening the menu on a different pad of the bank makes that pad the source.

### Turning it off

Hold **SHIFT + TIME/BPM** (the menu opens) and, while still holding both, press **CANCEL**. The bank goes back to
normal pads and you're back on the main screen. You can also turn CTRL 2 fully left in the menu (`OFF`) and then
press TIME/BPM to leave. The setting is saved. To turn it on again, play one of the bank's pads and press
SHIFT + TIME/BPM (or, with the menu still open at `OFF`, press SHIFT + TIME/BPM there).

### Playing

- **Pads:** the bank's 12 pads, as above, on the main screen, the TIME/BPM page and while resampling (`RDY` /
  `REC`). The main screen shows `C.ON` when you select a chromatic bank and after each key you play.
- **MIDI:** on the bank's channel, note 60 (middle C) plays the sample at its own pitch; every note up or down
  is a semitone. The highest note that can play is B6 (note 95, about 7.5× speed); notes above it are silent.
  Low notes go all the way down to note 0 (very slow and dark). The octave setting applies to the pads only.
- **Gate, loop, reverse, Time Modify, level and effects** come from the source pad. With gate on, releasing
  the key (or the MIDI note) stops the note.
- **TIME/BPM and START/END/LEVEL pages:** pressing a pad of a chromatic bank plays it and keeps the page open.
- **HOLD** works on every pad of a chromatic bank (it follows the source pad's GATE setting): each key latches
  like a normal pad, and pressing the sounding key again releases it.
- **`MON`: one note at a time per bank**: a new note cuts the previous one. With a loop pad, another key
  switches to its note; the key that is sounding stops the loop when pressed again.
- **`POL`: chords.** See [Polyphonic banks](#polyphonic-banks-pol) below.
- **SUB PAD** replays the pitch last played from the bank's pads (not the source's own pitch).
- **Varispeed** (CTRL 3 on the TIME/BPM page) of the source still applies and moves the whole keyboard.
- **MARK** while a key sounds keeps that note's pitch.
- **Recording a melody:** use RESAMPLE. Choose the destination as usual (pads behave as stock while you
  choose); once the display shows `RDY` or `REC`, the pads are keys again and MIDI notes on chromatic banks'
  channels play too. In fact every MIDI note plays there, like a pad press (the SP-404SX/A's own channel plays its
  pads), and at `RDY` the first pad or MIDI note starts the recording (EXT SOURCE's MIDI note excepted: see
  [EXT SOURCE while resampling](#ext-source-while-resampling)). While choosing the destination, and while
  sampling an external input, MIDI notes are ignored as on the stock SP-404SX/A. A pattern can be recorded too: see
  [Patterns while resampling](#patterns-while-resampling).
- **Patterns** record the notes you play: see [Chromatic notes and slices in patterns](#chromatic-notes-and-slices-in-patterns).

### Polyphonic banks (`POL`)

With CTRL 2 in its right third (`POL`), the bank plays chords: from the pads, from MIDI on the bank's channel, or
both, up to the SP-404SX/A's 12 voice channels: 12 notes of a mono sample, 6 of a stereo one (or of a mono one that
is panned, which plays as two channels). While resampling fewer play: see
[Patterns while resampling](#patterns-while-resampling).

- Each note is its pitch: a key and a MIDI note at the same pitch are the same note, and the latest one to start it
  owns it, so only its release stops it (with GATE on). The same MIDI note twice restarts it.
- Each note keeps its own velocity: a soft note stays soft when a louder one joins it.
- **HOLD** latches pad keys as usual. MIDI notes ignore HOLD; a MIDI note at a latched key's pitch takes that note
  over and the latch goes.
- Changing the octave and pressing the same key again starts a new note at the new pitch alongside the old one.
- **The bank's other 11 pads become a sample cache.** About a second after you choose `POL`, those pads go silent
  (in patterns too): their memory holds the next ~9 seconds of the source (~4.5 s for a stereo sample), so chords of
  long samples start together even at high octaves. About a second after you go back to `MON` or `OFF`, the 11 pads
  play their own samples again, with their own settings. Delete, copy and exchange on them work as usual.
- `POL` and chop mode exclude each other: the chop menu offers nothing on a `POL` bank (REC doesn't blink), and
  `POL` on a chopped bank gives `MON`.

### Saving

The chromatic banks and their settings are saved on the card in `/ROLAND/SP-404SX/SMPL/CHROMA.BIN` and come
back at power-on. If a bank's source sample is deleted, replaced or recorded over, that bank stops being
chromatic.

## Saving and copying speeds

- Speeds are saved on the card in `/ROLAND/SP-404SX/SMPL/VARISPD.BIN`, about a second after the last
  change, and restored at power-on.
- The setting follows the **sample**, not the pad position:
  - **Copy:** the new pad gets the same speed.
  - **Exchange:** each speed moves with its sample.
  - **Delete, new recording, resampling or import onto a pad:** that pad goes back to normal speed.
  - **Editing marks, level, loop or Time Modify:** the speed is kept.
- Each SD card has its own `VARISPD.BIN`, so speeds go with the card. Mute groups (`MUTEGRP.BIN`) and pans
  (`PAN.BIN`) are saved and follow the sample the same way.
- The file is written at the same times Roland saves its own pad settings, and never while sampling or
  during card operations.

## Mute groups

Each pad can be in one of ten **mute groups**, or in none. When a pad of a group starts, every other pad of the
same group that is playing stops (a "choke"), in any bank A–J, however it is started: pads, MIDI or pattern
playback. Classic use: closed and open hi-hat in the same group.

### The mute group menu (SHIFT + MARK)

Play a pad, then press **SHIFT + MARK** on the main screen: the menu opens for that pad and **MARK blinks**.

| Control | Sets |
|---|---|
| CTRL 1 | The pad's group: fully left `OFF` (no group), then `M 1` … `M10` turning right |
| CTRL 2, CTRL 3 | Chop mode (below); the effects don't move while the menu is open |

- **MARK** closes the menu. A chop mode change is confirmed with **REC** instead (see below).
- **The pad you're editing** plays as usual and the menu stays open.
- **Any other pad or button** closes the menu and then does what it normally does.
- MARK on its own still sets start / end points as on the stock SP-404SX/A.

### Saving

Groups are saved on the card in `/ROLAND/SP-404SX/SMPL/MUTEGRP.BIN`, about a second after a change, and come
back at power-on. Like the speeds, a group follows the **sample**: **copy** gives the new pad the same group,
**exchange** swaps the groups with the samples, and **deleting, recording over or importing** onto a pad clears
its group. With another card, or samples changed on a computer, a pad whose sample isn't the one its group was
set with comes up with no group.

## Chop mode

Chop mode cuts one sample into **2 to 12 equal slices** and puts them on pads 1 to 12 of the sample's bank, in
order. Nothing is copied and nothing is changed: the sample, its start / end points and the other samples of the
bank stay as they are on the card. While a bank is chopped, the samples on the slices' pads are hidden; they come
back, with their settings, when chop mode is turned off. Up to three banks can be chopped at once.

### Chopping a sample

1. Play the pad, then press **SHIFT + MARK**: the menu opens (the same menu as the mute groups) and MARK blinks.
2. Turn **CTRL 2** to the right: the display changes from `OFF` to `EqL` (equal slices).
3. Turn **CTRL 3** to the number of slices: `C 2` … `C12`. **REC blinks**: there is a change to confirm.
4. Press **REC**. About a tenth of a second per slice later, pads 1 to n of the bank play the slices.

The sample is cut **between its start and end points** (the whole sample if you never set them). The pads above
the last slice keep their own samples but don't play while the bank is chopped (see below).

Each slice must be at least about a twentieth of a second long (a tenth for a mono sample), so a short sample can't
be cut into as many slices: **CTRL 3 stops at the most the sample has room for** (for example `C10`; turning further
right stays there). A sample too short for even 2 slices shows `C--`, and REC doesn't blink.

REC blinks only while pressing it would change something; turning the knobs back to the current setting stops
it. Closing the menu any other way (MARK, another pad, another button) changes nothing. While REC isn't blinking,
REC closes the menu and opens sampling as usual.

### Playing and editing slices

Each slice is a pad like any other: slices can sound together (up to the usual 12 voices), play from patterns
and MIDI, and can be resampled. A slice starts with **LOOP off** and with the GATE setting, speed (varispeed), mute
group and pan of the sample it was cut from; each of these can then be changed per slice. Chopping again resets
them the same way.

As in a chromatic bank, **only the slices play** from the pads and from MIDI on the SP-404SX/A's own channel: the
pads above the last slice are silent, even those with a sample of their own, until chop mode is turned off.
A pattern recorded from slices plays the bank's slices (see
[Chromatic notes and slices in patterns](#chromatic-notes-and-slices-in-patterns)); other pads in a pattern play as
recorded.

The main screen shows `X.ON` when you come to it on a chopped bank, when you select the bank with its bank button,
and after each pad you press there (`C.ON` if the bank is also chromatic).

**In the menu** (SHIFT + MARK on a pad of a chopped bank), the bank's pads play and the menu stays open, as the
keys of a chromatic bank do in its menu. A slice you press becomes the pad the menu edits, so CTRL 1 sets that
slice's mute group; a slice count you have dialled with CTRL 3 stays, and REC keeps blinking. Any other button, or a
pad of a bank that isn't chopped, closes the menu.

A slice's **start and end points and level** are edited with START/END/LEVEL and MARK exactly as on a normal pad.
Edits stay until you chop again: open the menu on one of the slices, turn CTRL 3 (REC blinks) and press REC. This
works with the same number of slices too: touch CTRL 3, leave it on the number shown, and press REC to put every slice
back to an even split (points, level, GATE, LOOP, speed, mute group and pan all as freshly chopped). If you only turn
CTRL 2 away and back, REC doesn't blink; MARK closes the menu without changing anything.

### Turning it off

- Open the menu on one of the slices, turn **CTRL 2** fully left (`OFF`) and press **REC** (it blinks), or
- on any pad of the chopped bank, hold **SHIFT + MARK** (the menu opens) and press **CANCEL**.

The bank's pads play their own samples again, with their own points, speed, mute group and pan.

One sample can be chopped per bank: to chop another sample of a chopped bank, turn chop mode off first. Up to
three banks can be chopped at once, each with its own slices; with three chopped, REC doesn't blink for a fourth
until one of them is turned off. Turning one bank off leaves the others chopped.

### Copying a slice to another pad

Use COPY as usual with a slice as the pad to copy from and an empty pad to copy to. The new pad is an ordinary
sample that plays the slice: it holds a copy of the whole sample with the slice's start and end points, level,
GATE and LOOP, and the slice's speed, mute group and pan. It stays when chop mode is turned off, and its points
can be moved with START/END like any pad's. Each copy takes as much room on the card as the whole sample.

The chopped bank is silent for about a second after the copy, while its slices are loaded again. Copying the
chopped sample's own pad works the same way and gives a copy of the whole sample.

### What you can't do with slices

- **Delete** and **exchange** do nothing on a slice's pad or on the pad of the sample that is chopped, and you
  can't **copy onto** either of them (copying onto the chopped sample's pad would overwrite what the slices play).
  Turn chop mode off first.
- You can't sample or resample onto a slice's pad (like any pad that isn't empty). Free pads above the last slice
  can be sampled into as usual (they play once chop mode is off).

### Saving

The chopped bank, its slices and their edits are saved on the card in `/ROLAND/SP-404SX/SMPL/CHOP.BIN` and come
back at power-on. If the chopped sample is replaced while the card is away, chop mode is off at the next power-on.
Roland's own `PAD_INFO.BIN` is never changed by chop mode. While a bank is chopped, the files for speed, mute
groups and pan hold the slices' values for the slices' pads; the pads' own values are kept in `CHOP.BIN` and
restored when chop mode is turned off, so turn it off before using the card with other firmware.

## Pan

Each pad has its own **pan**. Play a pad, then press **SHIFT + START/END/LEVEL**: a pan menu opens for that pad and
**START/END/LEVEL blinks** (TIME/BPM is off). It opens from the main screen and from anywhere on the TIME/BPM page,
including the chromatic menu. In FWD mode, SHIFT + START/END/LEVEL stays Roland's BWD.

| Control | Sets |
|---|---|
| CTRL 3 | The pad's pan: fully left `L50`, centre `C` (with a small dead zone), fully right `R50` |
| CTRL 1, CTRL 2 | Nothing |

The display shows `L50` … `L 1`, `C`, `R 1` … `R50`. Opening the menu shows the stored value; it only changes when
you turn CTRL 3.

- **START/END/LEVEL** closes the menu for the main screen.
- **The pad you're editing** plays and the menu stays open; so does a key of a chromatic bank.
- **CANCEL** does nothing: the menu stays open with the pan as you set it.
- **Any other pad or button** closes the menu and does what it normally does.
- **SHIFT + TIME/BPM** switches to the chromatic menu, and SHIFT + START/END/LEVEL there comes back.

How it sounds:

- **Balance:** panned left, the right side goes down (silent at `L50`) and the left side stays as it is; panned right,
  the mirror. Nothing gets louder, so panning never clips.
- **`C` is untouched:** a pad at `C` plays bit-for-bit as on the stock SP-404SX/A.
- **Turning CTRL 3 while a pad plays:** the pan glides to the new position over about a tenth of a second, so it moves
  smoothly with no clicks. A new note starts straight at its pad's pan.
- **Stereo and mono pads:** a mono pad that is panned when it starts plays as a two-channel voice. If you change a
  mono pad's pan while it plays, the change applies from its next start.
- **Everywhere the pad plays:** pads, MIDI, pattern playback and resampling (the recording is panned), together with
  varispeed, Time Modify, reverse and loop. The keys of a chromatic bank use the source pad's pan.

Pans are saved on the card in `/ROLAND/SP-404SX/SMPL/PAN.BIN`, about a second after a change, and come back at
power-on. Like the speeds, a pan follows the **sample**: **copy** gives the new pad the same pan, **exchange** swaps
them with the samples, and **deleting, recording over or importing** onto a pad sets it back to `C`.

## Chromatic notes and slices in patterns

Patterns record what you play on chromatic and chopped banks, including on the pattern record page:

- **Chromatic notes** are recorded as pitches: the keys you play (with their octave), chords on `POL` banks, and MIDI
  notes at any pitch on a chromatic bank's channel. When the pattern plays, each note plays the bank's source at
  that pitch, and the pad of its key lights. If you change the bank's source, speed or start point, the pattern
  follows. When the pattern stops, its notes stop with it, as its pads do (also one-shot ones); on a `POL` bank,
  notes you play yourself on the keys or by MIDI keep playing.
- **Chop slices** are recorded as slices: the pattern plays the bank's slices as they are when it plays, so after a
  re-chop it plays the new slices, and notes for pads above the last slice are silent.
- With chromatic mode or chop mode **turned off** on that bank, those notes are silent; turn it back on and the
  pattern plays them again. Other pads in the same pattern play as usual.
- Patterns recorded before v2.40 hold plain pad notes and play as before.
- On Roland's firmware or an EXTRAfirmware before v2.40, these chromatic and slice notes are silent.

## Patterns while resampling

You can resample a pattern, and play pads over it while it records:

1. Start resampling as usual and choose the destination pad; the display shows `RDY`.
2. Press **PATTERN SELECT**: the pattern screen opens. Choose a pattern with its pad (bank buttons work as usual):
   the pattern starts and **the recording starts with it**.
3. While it records, the pattern screen works as usual for choosing patterns: start another, queue the next, stop
   it. The bank buttons, the effect buttons and MFX (hold it to choose the effect) work there too; other buttons do
   nothing while resampling.
4. Press **PATTERN SELECT** again to go back to the resampling screen, where you can play pads over the pattern.
5. Press **REC** to end the recording: the pattern stops with it.

- At `REC` (a recording started by a pad), PATTERN SELECT works the same and the pattern joins the recording.
- **Effects** act on the pattern from when you open the pattern screen, on both screens, until you play a pad; then
  they act on that pad, as on the stock SP-404SX/A.
- Arming resampling stops a pattern that was playing, as on the stock SP-404SX/A.
- If the recording reaches the time limit or the card is full while the pattern screen is shown, it ends as usual.
- A pattern note for the destination pad is silent (the pad is empty until the recording ends).
- Sampling from the inputs is unchanged: patterns don't play there.
- **Voices while resampling:** as on the stock SP-404SX/A, only 4 of the 12 voice channels play while a resample is
  armed or recording (the rest are reserved for the recording): 4 mono voices or 2 stereo ones. A further note takes
  the place of an older one, so a dense pattern that plays in full on its own can lose notes when resampled. Use
  mono samples, or resample it in layers.

### EXT SOURCE while resampling

As on the SP-303, the external input can be part of a resample. At `RDY` or `REC`, hold **EXT SOURCE** (or latch it
with HOLD, or send MIDI note 46 on the SP-404SX/A's channel): the input is heard and recorded together with the pads
and patterns, and the EXT SOURCE button lights while the input is on.

- EXT SOURCE doesn't start the recording: a pad, a MIDI note or a pattern does.
- Starting resampling switches the input off (Roland's set-up); if you want it, turn EXT SOURCE on again at `RDY`.
- On the pattern screen EXT SOURCE presses are ignored, as in stock pattern mode; an input already on stays on.

## Backups

Roland's **Backup Save** now includes the settings files (`VARISPD.BIN`, `CHROMA.BIN`, `CHOP.BIN`, `MUTEGRP.BIN`,
`PAN.BIN`), and **Backup Load** restores them along with the samples, straight away (no power cycle needed). A
change made just before Backup Save is written first, so it is in the backup.

A backup made before v2.40 has no settings files: loading it brings back its samples with every setting at its
default (normal speed, no chromatic or chopped banks, no mute groups, pan `C`).

## What else changes

- Roland's **factory hardware-test mode** (the technician test screens started from a test file on the card
  or a key combination at power-on) is removed to make room for the new code. Nothing a player uses
  depends on it. Installing Roland's original update brings it back.
- The **power-on version display** (hold MARK) shows `2.41` instead of `1.07`.

## Limits and notes

- Varispeed applies to the first 12 voices, which is the SP-404SX/A's polyphony; anything beyond plays at
  normal speed.
- At very high PTN speeds a pad reads its sample up to 4× faster. If you hear dropouts with many fast PTN
  pads playing at once, please report it.
- Copy and exchange on the SP-404SX/A move the speeds directly. Otherwise (e.g. a card from another unit),
  each pad's saved speed is matched to its sample by a short fingerprint. Very rarely (about 1 in 255) a
  newly recorded sample can match another pad's fingerprint and take that pad's speed instead of normal;
  turning CTRL 3 again fixes it.
- CTRL 3 also sets the current pad's speed on the TIME/BPM page in pattern mode.
- Known issue, rare: under heavy `POL` load (many notes at octave +2 on a long sample, reverse on) a note has once
  kept sounding, with other pads not responding. Turning CTRL 2 to `OFF` in the chromatic menu ends it. If it happens
  to you, please report what was playing.
