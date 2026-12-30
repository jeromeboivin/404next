# 404Next user guide

> This guide is for 3.21. Older versions have their own:
> [3.20](https://github.com/jeromeboivin/404next/blob/v3.20/firmware/docs/USER_GUIDE.md),
> [3.10](https://github.com/jeromeboivin/404next/blob/v3.10/firmware/docs/USER_GUIDE.md),
> [3.00](https://github.com/jeromeboivin/404next/blob/v3.00/firmware/docs/USER_GUIDE.md).

404Next is custom firmware for the Roland SP-404SX and SP-404A, built on EXTRAfirmware. Everything here applies to
both alike. SHIFT is the button labelled FUNC on the SP-404SX. 404Next adds fifteen things, each with its own controls;
everything else works as with Roland's firmware. The last nine are in one [menu](#the-features-menu):

| Feature | How to open it | Control |
|---|---|---|
| [Varispeed](#varispeed-ctrl-3) | Select a pad, press **TIME/BPM** | CTRL 3 |
| [Chromatic mode](#chromatic-mode) | Play a pad, press **SHIFT + TIME/BPM** | CTRL 1 (MIDI channel), CTRL 2 (`OFF` / `MON` / `POL`), CTRL 3 (octave) |
| [Mute groups](#mute-groups) | Play a pad, press **SHIFT + MARK** on the main screen | CTRL 1 |
| [Chop mode](#chop-mode) | Play a pad, press **SHIFT + MARK** on the main screen | CTRL 2 (on / off), CTRL 3 (slices), REC to confirm |
| [Pan](#pan) | Play a pad, press **SHIFT + START/END/LEVEL** | CTRL 3 |
| [Live resample](#live-resample) | **RESAMPLE** while a pattern plays | PATTERN SELECT (another pattern), EXT SOURCE (the input) |
| [Sample browser](#sample-browser) | **SHIFT + SUB PAD**, CTRL 1 to `Lib`, **REC** | Pads, bank buttons, CTRL 1, REC, CANCEL |
| [Step entry](#step-entry) | **SHIFT + SUB PAD**, CTRL 1 to `StP`, **REC** | Pads (steps), CTRL 1–3, REC, CANCEL |
| [Drums](#drums) | **SHIFT + SUB PAD**, CTRL 1 to `drU`, **REC** | 12 pads and BANK A–D (16 keys), CTRL 1–3 |
| [Bass](#bass) | **LO-FI** on the drums' page | The same 16 keys, CTRL 1–3 |
| [Drums and bass by MIDI](#drums-and-bass-by-midi) | Open the drums' page or the bass's | Notes, Program Change, Control Changes, MIDI clock |
| [Generator](#generator) | **MARK** on the drums' page | Keys, PATTERN SELECT, MARK, CTRL 1–3, REC, DEL |
| [Pattern render](#pattern-render) | **SHIFT + SUB PAD**, CTRL 1 to `rnd`, **REC** | Pads, bank buttons, CTRL 1 (passes), CTRL 2 (tempo), STEREO, REC, CANCEL |
| [Sidechain](#sidechain) | **SHIFT + SUB PAD**, CTRL 1 to `SdC`, **REC** | Pads (roles), REC (on / off), CTRL 1–3, SHIFT + CTRL 3 |
| [Loop trim](#loop-trim) | **SHIFT + SUB PAD**, CTRL 1 to `CUt`, **REC** | The pad, CTRL 1–3, MARK, TAP TEMPO, LOOP, REC, DEL |

Also: chromatic notes and chop slices [in patterns](#chromatic-notes-and-slices-in-patterns), and the settings files [in
Roland's backups](#backups).

Pads at their default settings (varispeed OFF or normal, no mute group, pan `C`, sidechain off) play bit-for-bit as stock.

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

- **Pads:** the bank's 12 pads, as above, on the main screen, the TIME/BPM page and while
  resampling (`rEC`). The main screen shows `C.ON` when you select a chromatic bank and after each key you play.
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
  choose); once it records, the pads are keys again and MIDI notes on chromatic banks' channels play too. In fact
  every MIDI note plays there, like a pad press (the SP-404SX/A's own channel plays its pads). While choosing the
  destination, and while sampling an external input, MIDI notes are ignored as on the stock SP-404SX/A. A pattern can be
  recorded too: see [Live resample](#live-resample).
- **Patterns** record the notes you play: see [Chromatic notes and slices in patterns](#chromatic-notes-and-slices-in-patterns).

### Polyphonic banks (`POL`)

With CTRL 2 in its right third (`POL`), the bank plays chords: from the pads, from MIDI on the bank's channel, or
both, up to the SP-404SX/A's 12 voice channels: 12 notes of a mono sample, 6 of a stereo one (or of a mono one that
is panned, which plays as two channels). As many play while resampling.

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
- **Erasing** works as for normal pads: while recording, press DEL (`ErS`) and hold the pad while its notes come by.
  - A chromatic key erases its own pitch at the octave set now, MIDI notes at that pitch included. For notes at another
    octave, change the octave as below.
  - A slice's pad erases that slice's notes; a pad above the last slice erases plain pad notes.
  - Plain pad notes under a key or slice (from before the bank was chromatic or chopped) stay: turn the mode off to
    erase them with their pad.
  - **HOLD** erases everything, whatever the octave or mode.
- **The octave while recording or erasing:** with a chromatic bank shown, press **SHIFT + TIME/BPM** on the pattern record
  page. The display shows the bank's octave (`o-2` .. `o 2`) and TIME/BPM blinks; **CTRL 3** changes it. It doesn't
  change while a key is held or latched with HOLD. TIME/BPM closes it, as does a bank that isn't chromatic.
- With chromatic mode or chop mode **turned off** on that bank, those notes are silent; turn it back on and the
  pattern plays them again. Other pads in the same pattern play as usual.
- Patterns recorded with 3.00 or Roland's firmware hold plain pad notes and play as before.
- On Roland's firmware, 404Next 3.00 or an EXTRAfirmware before v2.40, these chromatic and slice notes are silent.

## Live resample

You can resample a pattern, with pads and the input over it. The pattern keeps playing, and you keep hearing it, while
you choose the destination, while it records and after it.

1. Start the pattern (PATTERN SELECT, then its pad), and press **PATTERN SELECT** again to go back to sample mode.
2. Press **RESAMPLE**, set the level with CTRL 3 as usual, and press **REC**: the free pads blink.
3. Press the destination pad, then **REC**: **the recording starts at once**, wherever the pattern is, and also when
   nothing is playing. There is no wait at `RDY` for a first sound.
4. Play pads over the pattern if you like.
5. Press **REC** to end the recording. The pattern plays on.

- **All 12 voices play** while recording, chords of a `POL` bank among them (Roland's firmware: 4 mono voices or 2 stereo
  ones). This also applies to sampling from the inputs, which still stops the pattern.
- While you choose the destination, pads that hold a sample stay silent, as on the stock SP-404SX/A.
- A pattern note for the destination pad is silent (the pad is empty until the recording ends).

### Starting a pattern and the recording together

1. Press **RESAMPLE**, then **REC**, then the destination pad, as above.
2. Instead of REC, press **PATTERN SELECT**: the pattern screen opens. A pattern already playing plays on, and is heard.
3. Press a pattern's pad: **the pattern starts from its top, and the recording with it.** A pattern that was playing
   stops there, and is not in the recording.
4. Press **PATTERN SELECT** to go back to the resampling screen, where the pads play and **REC** ends the recording.

- The new pad begins as with Roland's own start, 4 ms before the first note. A pattern that begins with a rest keeps it.
- Over a pattern already playing, the new one starts about 25 ms after the press: the old one's notes fade out first.
  An effect's tail (a delay, a reverb) lasts longer, and its end is recorded.
- Changed your mind: **PATTERN SELECT** again, without choosing, goes back to where the resample was, with its
  destination. REC then records at once, and CANCEL leaves.

### Changing the pattern while resampling

1. While it records, press **PATTERN SELECT**: the pattern screen opens and the recording goes on.
2. Choose a pattern with its pad (bank buttons work as usual). Effects and MFX work there too; other buttons do nothing
   while resampling.
3. Press **PATTERN SELECT** again to go back to the resampling screen, where the pads play and REC ends the recording.

- PATTERN SELECT does nothing until the destination is chosen.
- The features menu (SHIFT + SUB PAD) doesn't open from the pattern screen while resampling.
- If the recording reaches the time limit or the card is full while the pattern screen is shown, it ends as usual.

### Effects while resampling

An effect turned on once the destination is chosen, or while it records, acts on **everything you hear**: the pattern,
the pads and the input. It is recorded, so the new pad itself stays without it. (On Roland's firmware it goes to the
empty destination pad: nothing changes, and the pads that had the effect lose it.)

- The other pads keep the effect after the resample. Turn it off with its button, or give it to one pad as usual.
- Once you play a pad, the effect buttons act on that pad alone, as on the stock SP-404SX/A.

### EXT SOURCE while resampling

As on the SP-303, the external input can be part of a resample. Once the destination is chosen, or while it records, press **EXT SOURCE** (or send MIDI note
46 on the SP-404SX/A's channel): the input is heard and recorded together with the pads and patterns, and the button
lights. Press it again to switch the input off.

- Starting to resample switches the input off (Roland's set-up): turn EXT SOURCE on again once the
  destination is chosen. It starts nothing by itself.
- On the pattern screen EXT SOURCE presses are ignored, as in stock pattern mode; an input already on stays on.

## Backups

Roland's **Backup Save** includes the settings files (`VARISPD.BIN`, `CHROMA.BIN`, `CHOP.BIN`, `MUTEGRP.BIN`,
`PAN.BIN`), the sidechain's settings (`SIDECHN.BIN`), the drums' sounds and patterns (`DRUMS.BIN`) and the bass's sounds and lines (`BASS.BIN`). **Backup Load**
restores them along with the samples, straight away (no power cycle needed). A change made just before Backup Save is
written first, so it is in the backup. Drums that play stop at the end of a Backup Load.

- **A backup made with 3.00 or Roland's firmware has no settings files:** loading it brings back its samples with every
  setting at its default (normal speed, no chromatic or chopped banks, no mute groups, pan `C`, the sidechain off with
  no key). **The drums and the bass stay as they are.**
- **The sidechain, the drums and the bass need `BROWSER.BIN`** in `/404NEXT`, of the same version as the update file: without it, a Backup Save
  leaves them out.
- **Copy the card to a computer before a Backup Load:** it deletes all the samples and patterns on the card before it brings the backup's back.
- **Loading such a backup with Roland's firmware** brings back the samples and patterns. If the card has no `404NEXT`
  folder, the drums and the bass are left out, and the unit must be switched off and on afterwards.
- **With 3.00, a Backup Load erases the settings on the card**, also when the backup was made with 3.10. On 3.00, copy the
  whole card to a computer before a Backup Load.

## The features menu

The sample browser, step entry, the sidechain, the drums (with the bass and the generator), the pattern render and the loop trim are reached
from one menu:

1. Press **SHIFT + SUB PAD**. The display shows a feature and REC blinks.
2. Turn **CTRL 1** to choose the feature:

   | Display | Feature |
   |---|---|
   | `Lib` | [Sample browser](#sample-browser) (your library) |
   | `StP` | [Step entry](#step-entry) |
   | `SdC` | [Sidechain](#sidechain) |
   | `drU` | [Drums](#drums) |
   | `rnd` | [Pattern render](#pattern-render) |
   | `CUt` | [Loop trim](#loop-trim) |

3. Press **REC** to enter it. From then on REC, CTRL 1 and the pads do what that feature says.
4. Press **CANCEL** to leave it: you are back in the menu, on the same feature. Inside a feature with several screens,
   CANCEL goes back one screen at a time, and to the menu from the first one.
5. Press **CANCEL** in the menu to close it: the SP-404 is back to normal, in the mode you came from.

- **SHIFT + SUB PAD** inside a feature goes straight back to the menu, from any of its screens (step entry saves the
  pattern first, a render stops). It waits while a file loads or a pad is written.
- The menu opens on the feature you used last (the browser after power-on). In pattern mode (SELECT lit) it opens on
  step entry.
- **In pattern mode** the menu opens only once it has been opened in sample mode since power-on. Before that,
  SHIFT + SUB PAD does nothing there.
- The menu lists the features whose files are on the card, in the `404NEXT` folder: `BROWSER.BIN` (the menu itself and
  the browser), `STEPS.PLG`, `SIDECHN.PLG`, `DRUMS.PLG`, `RENDER.PLG`, `TRIM.PLG`. (`GENERATE.PLG` and `CONVERT.PLG` open from the drums.) Without `BROWSER.BIN`, SHIFT + SUB PAD does nothing.
  They must all be of the same version as the update file: see [INSTALL](INSTALL.md#4-add-the-files-on-the-card).
- In the menu the pads play their samples as usual.
- Leaving a feature doesn't stop its sound: the sidechain and the drums work on in the menu and after it closes.
  A pattern that step entry plays stops.

## Sample browser

The sample browser lets you listen to the WAV and AIFF files of a library on the card and load them onto any pad,
without a computer. Loading works like Roland's import (SHIFT + pad 3), but you choose one file and its pad, and the
file stays on the card.

### Setting up the card

- **The browser's file.** Download `BROWSER.BIN` from the release page and put it in a folder named `404NEXT` at the
  root of the card: `/404NEXT/BROWSER.BIN`. Every card you want to browse needs it. Without it, SHIFT + SUB PAD
  does nothing.
- **The library.** Put your files in folders inside a `LIBRARY` folder at the root of the card, for example
  `/LIBRARY/DRUMS/KICK 01.WAV`. Only that one level of folders is listed: files directly in `LIBRARY` and folders
  inside folders are not. Hidden files (names starting with a dot, such as the `._` files a Mac leaves behind) are
  not listed either. A card with no `LIBRARY` folder gets an empty one the first time you open the browser.
- **Files.** Any WAV or AIFF file Roland's import accepts (`.wav`, `.aif`, `.aiff`, in any case). Long names are
  fine.

### Browsing

1. Press **SHIFT + SUB PAD**, turn CTRL 1 to `Lib` and press **REC**. The pads show the library's
   folders, 12 to a page: a lit pad has a folder. The display shows the page, `F 1`.
2. Press a folder's pad: it blinks and its name scrolls once across the display. Press it again to open the folder.
   The pads now show its files and the display shows `P 1`.
3. Press a file's pad: its name scrolls and the file plays once (see Listening below).

- **Pages.** The bank buttons choose the page: BANK A/F gives page 1, BANK B/G page 2, and so on. Pressed again,
  a bank button gives its second page (6 to 10), its LED blinking, as for banks F to J.
- **More than 120 items.** CTRL 1 chooses the group of 120: the display shows `G 1`, `G 2`… for a second.
- **`ENP`** means the library or the folder is empty.
- **CANCEL** goes back from a folder's files to the folders, and from the folders to the menu.
- While the browser is open, the pads choose items and play no pad samples. MIDI notes still play.
- The display shows names as best its three digits can: letters approximated, other characters as spaces.

### Listening to a file

Pressing a file's pad plays the whole file once, as it is on the card: no effects, at the level a pad plays by
default. VOLUME still applies.

- Press the same pad again to stop it.
- Press another file's pad to stop it and play that file instead.
- **CANCEL** stops it. So does loading a file. Pressing REC to choose a destination doesn't: you can keep listening
  while you choose.
- Every file the browser lists can be played: 8, 16 or 24-bit, mono or stereo, at any sample rate. Files that are
  not at 44.1 kHz are converted as they play, which is a little less clean than the converted copy a load makes.
- **`UnS`** means the file can't be played (for example a file named `.aif` that holds something else). It can't
  be loaded either.

### Loading a file onto a pad

1. Press the file's pad. **REC blinks.**
2. Press **REC**. The display shows the destination bank, starting with the main screen's: `A--`. As when
   sampling, the free pads blink. The bank buttons choose another bank (pressed again: F to J).
3. Press the destination pad. It lights, REC blinks, and the display shows it, such as `A 1`. A pad that already
   has a sample (dark) can be chosen too.
4. Press **REC**. The file is loaded and you are back on the folder's page. The file stays in the library.

If the pad already has a sample, step 4 shows **`rEP`** with REC blinking: press **REC** again to replace it.
**CANCEL** steps back one step at a time.

While the file loads, the display shows the destination. Nothing plays, and the pads and buttons wait. **Don't
power off.** Loading takes about as long as Roland's import, roughly half the file's playing time. The pad gets
the import's default settings, and a replaced pad goes back to normal speed, no mute group and pan `C`, as after
an import.

| Display | Meaning |
|---|---|
| `Prt` | The bank is protected: choose another bank, or turn its protection off |
| `UnS` | The file can't be loaded: a format the SP-404SX/A doesn't support, or a folder and file name longer than 117 characters together |
| `FUL` | The card is full |
| `EJC` | The card was taken out |

## Sidechain

The sidechain lets one or more pads, the **keys**, turn the other pads down while they sound, and lets them come
back as the keys fade: the pumping of a kick under pads or a loop. It works like the SP-404MkII's SIDE CHAIN,
with the same four settings, but you choose pads instead of buses. The card needs `/404NEXT/BROWSER.BIN` (see
[Setting up the card](#setting-up-the-card)) and, next to it, `SIDECHN.PLG`.

### Opening it

Press **SHIFT + SUB PAD**, turn CTRL 1 to `SdC` and press **REC**. The display shows `S.oF` (off) or `S.on`.
**CANCEL** goes back to the [menu](#the-features-menu).

### Choosing the keys

Each pad has a role, shown by its LED:

| LED | Role |
|---|---|
| dark | **Target**: turned down by the keys. Every pad starts as a target |
| lit | **Key**: turns the targets down |
| blinking | **Left alone**: neither |

Press a pad to give it the next role: target → key → left alone → target. The bank buttons choose the bank shown
(pressed again: F to J, their LED blinking). On this page the pads set roles and play nothing; patterns and MIDI
still play, so you can set it up while a pattern runs. Several pads can be keys: together they act as one.

### Turning it on, and the settings

**REC** turns the sidechain on and off: REC lit is on. (The REC that entered the page changes nothing.)

| Control | Setting | Range |
|---|---|---|
| CTRL 1 | **Threshold**: how loud the keys must be before the targets go down. Higher acts on quieter keys | 0–255 (0 dB to −64 dB) |
| CTRL 2 | **Ratio**: how far the targets go down for each dB the keys are above the threshold | 0–255 (64: one dB for one dB; 255: down to silence) |
| CTRL 3 | **Release**: how fast the targets come back | 0–255 (10 ms to 2.5 s) |
| SHIFT + CTRL 3 | **Gain**: makeup gain on the targets | 0.0–6.0 dB |

Each value shows for a second as you turn its knob. As on the MkII there is no attack setting: the targets go down
at once. While the targets are turned down by 1 dB or more, the display shows by how much, such as `-12`.

Start with threshold around 150, ratio around 60 and release around 150 for a kick at pad level 127, then adjust
by ear. A release in time with the tempo gives the classic pump.

### Saving

The settings and roles are saved on the card in `/ROLAND/SP-404SX/SMPL/SIDECHN.BIN`, half a second after your last
change, and come back after a power cycle. They are [in backups](#backups). (Test versions of 3.10 kept the file in
`/404NEXT`; it is moved the first time you open the menu.)

### How it differs from the MkII

- **It starts when you first open the menu.** After power-on, nothing is turned down until you open the
  menu once with SHIFT + SUB PAD (a Backup Save or Load starts it too). From then on it works until power-off, the menu closed or not.
- **It acts before the effects.** The MkII turns its target bus down after that bus's effect; here the target pads
  are turned down before the effect, so a delay's or reverb's tail is not ducked, and the keys are heard as the pads
  play, before any effect.
- **Pads, not buses.** The line input can't be a key or a target, and a pad can't be both (the MkII's ordinary
  compressor).
- Resampling records the ducking, including a pattern resampled. Chop mode's slices are targets.
- With the sidechain off, or no pad a key, everything sounds bit for bit as without it.

## Step entry

Step entry lets you write a pattern one step at a time on the pads, as the SP-404MKII's step recording does: choose
a sample, then light the steps it plays on. The result is an ordinary pattern: it plays from its pad in pattern mode,
is kept on the card, and you can still record over it in real time.

The card needs `/404NEXT/BROWSER.BIN` (see Setting up the card above) and, next to it, `STEPS.PLG`.

### Opening it

Press **SHIFT + SUB PAD**, turn CTRL 1 to `StP` and press **REC**. From pattern mode the menu is already on `StP`
(right after power-on it has to be opened once in sample mode first: see [the menu](#the-features-menu)).

The display shows the pattern bank, such as **`A--`**, and the pads its patterns: a lit pad has a pattern, a
blinking one is empty. The bank buttons choose another bank (pressed again: F to J). Press a pad to open its
pattern, or **CANCEL** to go back to the menu.

### Entering steps

The display shows where the page starts, as bar and beat: ` 1.1`, ` 1.3`, `12.3`.

- **The sample.** Hold **SUB PAD** and press a pad: it becomes the sample you enter, and it plays. While SUB PAD is
  held, the bank buttons choose the sample's bank (pressed again: F to J) and the display shows the sample, such as
  `A 1`. A pattern opens with its first sample chosen (a slice, if its pad is one now); a new one with pad 1 of the
  current bank.
- **Steps.** Pads 1 to 8 are two beats of sixteenth notes. Press a pad to put the sample on that step (lit), press
  it again to take it off.
  Pads 9 to 12 stay dark and do nothing, but in the triplet grids.
- **Pages.** **CTRL 1** turns the pages over the whole pattern, and **SHIFT + CTRL 1** those of the shown bar: a long
  pattern has more pages than CTRL 1 can reach.
- **Slices.** When the pad you choose is a slice of a [chopped bank](#chop-mode), its steps are entered as slices: they
  play the bank's slices as they are when the pattern plays, and are silent with chop mode off. The pad shows and
  edits all that plays it, its slices and the plain notes of patterns made before the chop. On a pad that is not a slice,
  steps are plain notes, as always.
- **HOLD** held shows every step that has any sample on it.
- **Length.** Press **LENGTH** (lit): the display shows the length in bars, and **CTRL 3** sets it, 1 to 99. Press
  LENGTH again to go back. A new pattern is one bar long. Steps past the end are dropped when the pattern is saved.

### Grids and swing

- **QUANTIZE** changes the grid, shown for a second: ` 16` (sixteenths, the default), ` 32` (thirty-seconds: a page
  is one beat), ` 8.3` (eighth-note triplets: all 12 pads are steps, a page is a bar) and `16.3` (sixteenth-note
  triplets: all 12 pads, two beats). QUANTIZE is lit when the grid is not ` 16`. Steps entered on one grid stay
  where they are on another; a step lights when a hit of the sample starts in it.
- **Swing:** hold **QUANTIZE** and turn **CTRL 2**: `S50` (straight) to `S75`. It delays the second sixteenth of
  every eighth, those already entered and those you enter next.

### Volume

**START/END/LEVEL** (lit) shows four steps at a time, a column of pads each, lit from the bottom up to the step's volume:
the bottom row (pads 9 to 12) is 33 %, the middle one 66 %, the top one 100 %. No pad lit: the step doesn't play.

- Press a pad to give its step that level (an empty step is entered with it). Press the highest lit pad of a column to take
  the step off.
- **CTRL 1** goes four steps at a time. A dot after the beat (` 1.1.`) says that the page starts between two beats, which
  happens in the ` 32` and `16.3` grids.
- Hold a pad and turn **CTRL 3** for any velocity from 1 to 127; the column shows the nearest level. The display shows the
  velocity of the pad you press. CTRL 1 and CTRL 2 on a held pad do as below.
- While the pattern plays, the column of the step that plays goes dark, or lights its top pad when it is empty.

The volume is the velocity in the pattern's file: it is heard everywhere the pattern plays, menu opened or not. It is the
chosen sample's, for all its hits in the step, a ratchet's too. A velocity recorded in real time stays as it is until you
press its column; hits of one step recorded at different velocities show the loudest, and get the same one when you set it.
START/END/LEVEL again goes back to the steps.

### Pitch

**TIME/BPM** (lit) turns CTRL 3 on a held step into its pitch, -24 to +24 semitones; the display shows it (`  0`, `  7`, `-12`), and the knob's
middle is 0. All else is as in the normal view. TIME/BPM again goes back; START/END/LEVEL goes to the volume view.

- An empty step you hold is entered first. A new step gets the pitch last set or looked at in this view since the pattern was opened;
  in the other views it gets 0, the pad's own pitch.
- A step held for more than half a second stays when you let go: you can look without taking it off.
- While the pattern is stopped, each new pitch is heard until you let go (a pad with GATE off plays on to its end, a loop stops).
  While it plays, it is heard the next time round.
- The sample plays faster or slower, on top of varispeed and Time Modify. A ratchet plays at its step's pitch, and a slice can have one.
- Long samples, over about 0.4 s in stereo or 0.7 s in mono, are read from the card, faster the higher they are: many at once, one or two octaves
  up, can break up. On an SP-404A 4 play whole an octave up, 2 in stereo or 4 in mono two octaves up.

The pitch is in the pattern's file, for the chosen sample. It is heard in pattern mode without opening the menu, kept by a recording over the
pattern and by backups, and rendered. A 1.07 without 404Next plays those hits at the pad's own pitch. Step entry of 3.20 and before loses
the pitches of a pattern it saves, and keeps its hits.

### Holding a step

Hold a step's pad, then:

- press a **later step** on the page: a **tie**, the sample is held until the end of that step (it matters for
  samples with GATE on);
- turn **CTRL 1**: the **probability** that the step plays, `P 0` to `P99`, then `100`;
- turn **CTRL 2**: a **ratchet**, drawn on the display (below);
- turn **CTRL 3**: the probability that the ratchet plays, `r 0` to `r99`, then `100` (`---`: the step has none).
  In the volume view it is the step's volume, in the pitch view its pitch;
- press **DEL**: the step is cleared for **every** sample.

A step you hold and use this way stays on when you let go. All but DEL is for the chosen sample only.

**Ratchets.** The step is cut into four or three equal parts, each a hit or a silence. The upper circles of the three
digits are parts 1 to 3, the lower circle of the first digit part 4: a circle is a hit, a dash in its place a silence. A
ratchet of three parts has nothing in the place of part 4. In CTRL 2's order (`o` a hit, `-` a silence): `o---` (a plain
step), `o-o-`, `ooo`, `oooo`; then `oo--`, `o--o`, `ooo-`, `oo-o`, `o-oo`, `-o--`, `--o-`, `---o`, `-oo-`, `-o-o`, `--oo`,
`-ooo`; then in three parts `o--`, `oo-`, `o-o`, `-o-`, `--o`, `-oo`. Each hit lasts one part, for samples with GATE on.
Swing leaves ratchets where they are.

**Probability.** Every time the pattern comes to the step, it is drawn once whether it plays, and then whether its
ratchet does; when the ratchet doesn't, one plain hit plays at the start of the step. While the pattern is stopped, a step
below 100 blinks. Probabilities are kept in the pattern's own file, and work in pattern mode too, but only **once the menu
has been opened since power-on**: before that, and on a 1.07 without 404Next, every hit plays, the plain one included. Recording
over a pattern keeps them (with the menu opened first: without it, a plain hit that falls with the ratchet's first is lost).

### Clearing

- **DEL + a bank button:** clears the shown bar for the chosen sample.
- **DEL + HOLD:** clears the shown bar for every sample.

### Listening

**REC** plays the pattern from its start, looping, at the pattern tempo; REC is lit, and the step under the playhead
blinks. REC again stops it. You can change the steps, the length and the swing while it plays: the pattern goes on, and a
change is heard when it next reaches that step. It is saved when you leave with CANCEL, or when you start the pattern again.

### Saving and leaving

- **CANCEL** saves the pattern (the dots blink for a moment) and goes back to the pattern pads. CANCEL there goes back
  to the menu, and once more closes it. In pattern mode the pattern plays from its pad as any other.
- **SHIFT + CANCEL** goes back to the pattern pads without saving.
- A pattern saved with no steps left is deleted: its pad shows as empty.
- [Chromatic notes](#chromatic-notes-and-slices-in-patterns) recorded in a pattern belong to no sample here, and nor do the
  slices of a pad that is not a slice now. They are kept as they are when the pattern is saved. HOLD shows their steps; only
  what clears every sample removes them, and swing moves them with the rest.

While step entry is open, the pads choose steps and play nothing, except with SUB PAD held. MIDI notes and the
pattern still play.

| Display | Meaning |
|---|---|
| `FUL` | The pattern holds the most steps step entry can keep (4096), or the card is full |
| `UnS` | The pattern's file could not be read: it opens empty |

## Drums

A drum machine that makes its own sounds, inspired by and compatible with Teenage Engineering's PO-32: 16 sounds, 16 patterns of 16 steps, 16
effects to hold down, and two knobs. It exchanges sounds and patterns with a PO-32 by audio, and puts what it plays
onto pads. It is a **prototype**: it has been
played on one SP-404A, and exchanging with a real PO-32 has not been tried yet.

It adds new synthesis of its own, in five of the first sounds: a **metal** section, six square oscillators (hats, cowbell), and a
**partials** section, up to 96 decaying sines over bands of noise (shaker, clave, tambourine, cymbals).
A PO-32 can't play these sections: it is sent a version of those sounds without them.

It needs `/404NEXT/BROWSER.BIN` and `/404NEXT/DRUMS.PLG` on the card.

### Opening it

Press **SHIFT + SUB PAD**, turn CTRL 1 to `drU` and press **REC**: the display shows `P 1`, the pattern. **CANCEL** goes
back to the [menu](#the-features-menu), and once more closes it; the drums play on under everything else. To stop them,
come back to the page and press SUB PAD.

### The keys

The 12 pads are keys 1 to 12, and **BANK A to D** are keys 13 to 16:

| | | | |
|---|---|---|---|
| pad 1 | pad 2 | pad 3 | pad 4 |
| pad 5 | pad 6 | pad 7 | pad 8 |
| pad 9 | pad 10 | pad 11 | pad 12 |
| BANK A | BANK B | BANK C | BANK D |

The four sounds of a column share one voice: one at a time sounds.

### Playing

| Do | To |
|---|---|
| **SUB PAD** | play, stop |
| A key, stopped | play its sound, and choose it (its LED is lit) |
| A key held, playing | mute its column |
| **EXT SOURCE** held + a key | choose a sound; while playing, hear its column alone |
| **SHIFT** held + a key | play its sound at any time |
| **CTRL 1**, **CTRL 2** | the chosen sound's pitch (`-15` to ` 15` semitones) and morph (`b 0` to `b99`), between its two versions |
| **CTRL 3** | the drums' level |
| **HOLD** held + a key | an effect, for as long as the key is held |
| **PATTERN SELECT** held + a key | the pattern; more keys, one after another, make a chain of up to 64 (`C 2`…) |
| **TIME/BPM** | tempo 80, 120, 140 |
| **TIME/BPM** held + **CTRL 2** | tempo, 60 to 240 |
| **TIME/BPM** held + **CTRL 1** | swing, `S 0` to `S11` |
| **TIME/BPM** held + a key | level, in 16 steps |
| **TAP TEMPO** | tempo, from your taps |
| **FX 1–5**, **MFX** | the SP-404's own effects, as always |
| **LO-FI** | the other side of the page, the [bass](#bass) |

### Writing patterns

Press **REC** (lit; the display shows the sound, `S 1`): the keys are now the 16 steps, and light where the chosen sound
plays. REC again goes back to playing.

| Do | To |
|---|---|
| A key | put the chosen sound on that step, or take it off |
| A key held + **CTRL 1** or **CTRL 2** | give that step a pitch or morph of its own |
| A key held + **TIME/BPM** | hits in the step: `N 1`, `2`, `3`, `4`, `6`, `8` |
| **BANK E** held + a key | an accent on that step |
| **SHIFT** held + a key, playing | record the sound as you play it, on the nearest step; with **BANK E** held too, with an accent |
| **HOLD** held + a key, playing | record the effect into the steps that go by |
| **HOLD** held alone, playing | remove the effects from the steps that go by |
| **REC** held + **CTRL 1** or **CTRL 2**, playing | record the knob into the sound's steps that go by |
| **REC** held + **PATTERN SELECT** + a key | copy the pattern to another |
| **DEL** + **PATTERN SELECT** | clear the pattern |
| **DEL** + **HOLD** | clear the pattern's effects |
| **DEL** + a key | clear the step, for every sound; with REC dark, clear that key's sound from the pattern |
| **DEL** + **EXT SOURCE** + a key | put back the sound that key had at first |

### The effects

| Key | Shows | Effect | Key | Shows | Effect |
|---|---|---|---|---|---|
| 1 | `LO` | an octave down, half speed | 9 | `NOI` | more noise |
| 2 | `DST` | distortion | 10 | `6-8` | 6/8 time |
| 3 | `LNG` | longer | 11 | `TRI` | the step repeated, triplets |
| 4 | `DLY` | delay | 12 | `RPT` | the step repeated, fast |
| 5 | `LFO` | pitch up and down | 13 | `FN` | frequency modulation |
| 6 | `EQ` | an EQ sweep | 14 | `FLA` | flam |
| 7 | `PHR` | pitch and morph sweep | 15 | `SFT` | soft attack |
| 8 | `UP` | pitch rising | 16 | `BAL` | bouncing ball |

The display draws M as N.

### Putting it on a pad

- **RESAMPLE** (`bnC`): choose the bank and pad (free pads blink), then **REC**. The pattern, or the whole chain, lands on the
  pad cut exactly to its bars, ready to loop. **CTRL 1** makes it go round 1, 2, 4 or 8 times. A pad that has a sample asks
  once more (`rEP`); CANCEL goes back.
- **EXT SOURCE** held + **RESAMPLE**: the chosen sound alone, as a single hit recorded until it goes silent, not its part
  of the pattern.
- **The bass** is in what you get, unless it is muted.
- **With one of the SP-404's effects on**, the pattern goes through it: it plays as it records, and the pad is in stereo. CANCEL stops it.
- **As it plays:** press CANCEL twice with the drums playing, and use the SP-404's own resampling. It records them with your
  pads and effect.

### Turning it into samples and a pattern

**SHIFT + RESAMPLE**: a sample for each sound, and one of the SP-404's own patterns that plays them. It needs `/404NEXT/CONVERT.PLG`.

1. The display shows `PAd`, then the bank. Choose a bank (the pads it will use blink), and press **REC**.
2. `Ptn`: press the pad for the pattern, and **REC**. It takes 10 to 15 seconds, then `don`. CANCEL stops it: the samples made stay.

- It asks (`rEP`) before it replaces a pad or a pattern. The pattern, or the whole chain, as a bounce takes it.
- Sounds 1 to 8 always go to pads 1 to 8, so the patterns of a kit can share a bank. 9 to 16 go to the pads left, if they are played.
- Accents become volumes, repeats notes, and the columns mute groups. The 16 effects and the bass are not carried over. A plain hit is the accented
  sample played softer, so it can sound a little different.
- The tempo becomes the one of all the SP-404's patterns, 200 at most.
- `Prt`: the bank is protected. `CHP`: it is chopped. `EnP`: the pattern is empty. `FUL`: more than 12 sounds, or no room.

### With the SP-404's patterns

**BANK E** held + **TIME/BPM** (`SYN`, TIME/BPM lit): the drums start, stop and keep time with the SP-404's own patterns.
The same again: their own tempo (`INT`).

### Exchanging with a PO-32

The PO-32 sends and receives its contents as sound. Everything goes at once: 16 sounds with their knobs, 16 patterns,
the chain, tempo and swing. It takes about 35 seconds.

- **To send:** turn the SP-404's effects off, connect its output to the PO-32's input, start receiving on the PO-32, then
  hold **REC** and press **EXT SOURCE**. The display shows `SND`, then how much is done, and `don`. Turn your speakers down.
- **To receive:** connect the PO-32's output to the SP-404's line input, hold **BANK E** and press **EXT SOURCE** (`rdY`), then
  send on the PO-32. The display counts what arrives (`r12`) and ends with `don`, or `Err`. **Receiving replaces all
  your sounds and patterns**, and only once everything has arrived without a mistake.
- **CANCEL** or SUB PAD stops either.

### Saving

Everything is saved on the card by itself, half a second after your last change, in `/404NEXT/DRUMS.BIN`. Copy that file
to keep a set; delete it to go back to the first sounds and patterns. [Backups](#backups) hold it.

**`CPU`** on the display: with many pads playing beside a busy pattern, the processor can't follow. The bass goes silent, and if that is not
enough the drums stop, so that the buttons go on answering. Stop some pads and start the drums again.

## Bass

> New in 3.21. A test by robot on an SP-404A was good, on an earlier build. It has not been judged by ear on the machine yet.

A bass synthesizer inside the [drums](#drums): each of the 16 patterns gets a bass line of 16 steps, which plays with it. 16 sounds, one
note at a time. It needs what the drums need, `BROWSER.BIN` and `DRUMS.PLG`.

**LO-FI** on the drums' page opens it (lit; the display shows the pattern, `b 1`). LO-FI again, or **CANCEL**, goes back to the drums. The bass
plays on with the pattern.

### Playing the bass

The 16 keys are a keyboard, a semitone each; pad 1 is a C at first. The last key pressed wins. What isn't in this table works as on the
drums' page.

| Do | To |
|---|---|
| A key | play a note |
| **BANK E** held + a key | play it with an accent |
| **LO-FI** held + keys | play the bass from the drums' side, or while writing |
| **LO-FI** held + **CTRL 1** | move the keyboard by octaves: pad 1 is `C-0` to `C-3` |
| **SUB PAD** | play, stop, the drums and the bass together |
| **LO-FI** held + **SUB PAD** | mute the bass (`oFF`), or bring it back (`on`) |

### Writing a line

**REC** on the bass side (lit): the keys are now the 16 steps, and the display shows the note the next step gets. Notes go from C0 to D#4;
`C.-2` is C#2.

| Do | To |
|---|---|
| A key | put a note on that step, or take it off |
| A step held + **CTRL 1** | its note, by semitones |
| A step held + **CTRL 3** | its chance to play, `P 0` to `100` |
| A step held + a later step | make the note last until there |
| **LENGTH** held + a step | slide from this note into the next one |
| **BANK E** held + a step | an accent |
| **LO-FI** held + a key | choose the note the next steps get |
| **SHIFT** held + a key, playing | record a note as you play it |
| **REC** held + **PATTERN SELECT** + a key | copy the pattern to another, its bass line too |
| **DEL** + a step | remove its note |
| **DEL** + **PATTERN SELECT** | clear the bass line; the drums stay |

- LENGTH or BANK E held shows the steps that slide or are accented. While stopped, steps with a chance under 100 blink.
- A step left out by chance is silent, and ends the note before it too.

### The sound

**EXT SOURCE** held + a key chooses the sound of this pattern's line:

| Keys | Style | Sounds |
|---|---|---|
| 1–4 | Hip-hop | `SUb` clean sub, `808` long, `FAt` two saws, `boo` short |
| 5–8 | House | `PLC` pluck, `orG` organ, `rUb` rubber, `dEP` deep |
| 9–12 | Techno | `tEC` driven, `rbL` rumble, `dro` drone, `HrD` hard |
| 13–16 | Electro and acid | `Sqr` square, `ELC` saw, `ACd` acid, `2AP` zap |

| Do | To set |
|---|---|
| **CTRL 1**, **2**, **3** | filter cutoff, resonance, the bass's level |
| **SHIFT** held + **CTRL 1**, **2**, **3** | decay, how far each note opens the filter, drive |
| **EXT SOURCE** held + **CTRL 1** | the first wave: `SA1` saw, `Sq1` square, `tr1` triangle, `SI1` sine, `SU1` supersaw |
| **EXT SOURCE** held + **CTRL 2** | the second wave, or `oF2` for none; with a supersaw, how wide it is |
| **EXT SOURCE** held + **CTRL 3** | the sub, a sine an octave below |
| **LENGTH** held + **CTRL 1** | glide: how long a slide takes |
| **BANK E** held + **CTRL 1** | how strong accents are |
| **DEL** + **EXT SOURCE** + a key | the sound that key had at first |

The settings belong to the sound: every pattern that uses it changes with it.

### The bass on a pad

**RESAMPLE**, a pad and **REC** work [as for the drums](#putting-it-on-a-pad), with the drums and the bass together. On the bass side, **EXT SOURCE** held +
**RESAMPLE** takes the bass line alone. Steps with a chance are drawn again for each round: 2, 4 or 8 rounds give variations.

With an effect on, turn EXT SOURCE off first, or the input is recorded too.

### With the rest

- The drums' 16 effects don't change the bass.
- The [generator](#generator) never changes it, and it is silent on the generator's page.
- A PO-32 gets the drums only.
- Everything is saved on the card by itself in `/404NEXT/BASS.BIN`. Delete that file to go back to the first sounds and empty lines.
  [Backups](#backups) hold it.

## Drums and bass by MIDI

> New in 3.21. It works in the emulator. It has not been tried on a real unit or with a real keyboard.

A keyboard or a sequencer on MIDI IN plays the [drums](#drums) and the [bass](#bass) **while their page is open**, on either side. On the SP-404's
other screens MIDI plays the pads as always; drums that already play stay in time with the MIDI clock there, and stop with it.

| | Channel at first | Notes |
|---|---|---|
| Drums | 10 | 36 to 51 (C2 to D#3): the 16 keys in order |
| Bass | 11 | 12 to 63 (C0 to D#4); others are moved by octaves until they fit |

- **Channels:** open the side to change, hold **QUANTIZE** and turn **CTRL 3** (`C10`). If both have the same one, the side that is open plays.
  Notes on these two channels don't reach the pads while the page is open.
- **Velocity** sets the level of a drum sound. From 100 up, the note is accented, for the bass too.
- **Slides:** hold a bass note and play the next one. Let the second go, and the bass slides back to the first.
- Middle C is C4 here. Some instruments call it C3.
- **Recording:** REC on the side to write, start the pattern, and play. Each note goes on the nearest step with its accent; bass notes keep
  their length and slides.
- **Program Change** 1 to 16, on either channel, chooses the pattern, at the next bar while playing. It replaces the chain. Some instruments
  count from 0.

### Clock

The SP-404's own **MIDI SYNC** setting (SHIFT + pad 10) decides:

| MIDI SYNC | The drums and the bass |
|---|---|
| `AUt` | follow the MIDI clock, and start, stop and continue with the sender |
| `tMP` | follow the clock; SUB PAD starts and stops them |
| `oFF` | keep their own tempo |

- TIME/BPM blinks while the MIDI clock leads. If the clock goes away, the pattern plays on at the same tempo.
- Start plays the pattern's bass line too. To play the bass yourself over the drums, mute the line (LO-FI held + SUB PAD).
- With `SYN` on ([With the SP-404's patterns](#with-the-sp-404s-patterns)), the SP-404's patterns lead, not MIDI.

### Control Changes

| On the drums' channel | Sets |
|---|---|
| 7 | the drums' level |
| 16 to 31 | the pitch of sounds 1 to 16 |
| 102 to 117 | the morph of sounds 1 to 16 |

| On the bass's channel | Sets |
|---|---|
| Pitch bend | the pitch, 2 semitones each way |
| 1 (modulation) | opens the filter, up to 4 octaves |
| 5 | glide |
| 7 | the bass's level |
| 71, 74 | resonance, filter cutoff |
| 75 | decay |
| 76 | how far each note opens the filter |
| 77 | drive |
| 78 | how strong accents are |
| 79 | sub |

They change the same settings as the panel's knobs and are saved like them, but for pitch bend and modulation.

## Generator

Makes new sounds and patterns for the [drums](#drums) on the SP-404 itself, with two small trained models. What you keep becomes the
drums' own. It needs `GENERATE.PLG`, `GENDRUMS.MDL` and `GENPATS.MDL` in `/404NEXT`, with `DRUMS.PLG`.

**MARK** on the drums' page opens it (`Lod`, then the pattern). **CANCEL** goes back to the drums, as they were at the last REC.

| Do | To |
|---|---|
| **PATTERN SELECT**, let go | make 12 new patterns for the sounds there are |
| **SHIFT + PATTERN SELECT** | make 8 new sounds, and 12 patterns for them |
| A key | make a new sound there |
| **MARK** | make the pattern heard again, in the style of the other 11 (`Set`: make patterns first) |
| **PATTERN SELECT** held + a key 1 to 12 | hear another pattern |
| **SUB PAD** | play, stop |
| **CTRL 1** | the type of the last key pressed, 17 of them; press the key again to make one |
| **CTRL 2** | how daring the next draws are, `d 0` to `100`; `d50` is the usual |
| **CTRL 3** | how many hits, `H 0` to `100`, in all 12 patterns at once; `H50` is as they were made |
| **REC** | keep (it blinks while something isn't kept): patterns 1 to 12 and the sounds made. Patterns 13 to 16 never change |
| **DEL** | take back the last REC, also after a power cycle |

The patterns play keys 1 to 8. Some follow each other, as a chain. The knobs' settings stay until power-off. Now and then a sound comes out
very quiet: press its key again.

## Pattern render

> On an SP-404A, one render in 20 (with an earlier build) began a little late and clicked at the loop. If you hear that, delete the pad and render again.

Puts a pattern onto an empty pad, as a sample that loops: in silence, in less time than the pattern lasts, and dry. To
capture effects, the sidechain or the drums, use [live resample](#live-resample).

It needs `/404NEXT/BROWSER.BIN` and `/404NEXT/RENDER.PLG` on the card.

1. **SHIFT + SUB PAD**, CTRL 1 to `rnd`, **REC**. The pads that hold a pattern blink; the bank buttons show other banks (pressed
   again: F to J, the LED blinking).
2. Press the pattern's pad.
3. **CTRL 1**: how many times it goes round, `P 1`, `P 2`, `P 4` or `P 8`. **CTRL 2**: the tempo, 40 to 200, for this render only; if
   you don't turn it, the pattern's own. **STEREO** lit: a stereo sample; dark: mono, the average of both sides.
4. **REC**, then an empty pad in any bank: only those blink, and none in a protected bank.
5. **REC** starts it. The display counts to 99, then shows `don`, and you are back at the patterns.

**CANCEL** goes back one screen, and stops a render: the pad stays empty, as after an error.

- **The pad** is exactly as long as the passes, with GATE and LOOP on and the render's tempo as its BPM. What still rings at the end is
  added to the start, as when the pattern loops.
- **What is in it:** all the pads' settings (start and end, reverse, loop, gate, Time Modify, varispeed, pan, mute groups),
  velocities, chromatic notes and slices, at the level you hear. A pattern so dense that it distorts, distorts there too.
- **Meanwhile** nothing is heard: a pattern that plays stops, the drums fall silent and go on afterwards, pads and MIDI notes
  do nothing. MIDI clock is ignored, whatever MIDI SYNC says.
- **Messages:** `noP` no pattern on the card, `Prt` a protected bank, `FUL` not enough room on the card (it is checked
  before starting), `EJC` no card, `Err` anything else.

## Loop trim

Cuts the sample on a pad to a whole number of bars, so that it loops. It finds the beats and follows them: a band that speeds up or slows down
still gets a right end, even 64 bars on. It needs `/404NEXT/BROWSER.BIN` and `/404NEXT/TRIM.PLG` on the card.

1. Press the pad, then **SHIFT + SUB PAD**, CTRL 1 to `CUt`, **REC**. A percentage while the sample is read, then a number of bars.
2. Press the pad to hear it from its start. Press **MARK** on the first beat you want: the start goes to the beat you hear.
3. **CTRL 3** chooses 1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 64 or 128 bars, up to what fits. `oFF`: only the silence goes, at both ends.
4. Press **LOOP** to hear the seam: the last bar, then the first, round and round.
5. Press **REC** to store the start and the end. The pad also gets the BPM found, and LOOP on. Nothing is stored before.
6. **DEL** then blinks. Press it (`trC`) and once more to delete what is outside the loop. This can't be undone. Any other button leaves it.

- **CTRL 1** moves the start by beats, and **CTRL 2** the end. At `oFF`, CTRL 2 sets how much counts as silence.
- **The tempo is half or double:** SHIFT + CTRL 2, or tap it on **TAP TEMPO** while the pad plays, four times or more.
- **Three beats to a bar:** SHIFT + CTRL 3.
- **CTRL 1 is at the end of its travel**, from the menu: turn it back with SHIFT held, and nothing moves.
- Another pad takes the place of the first one; CANCEL leaves. What wasn't stored stays as it was.
- `---`: no beat was found. Tap one, or choose `oFF`.
- `Prt`: the bank is protected. `CHP`: it is chopped. `EJC`, `Err`: the card. `FUL`: no memory left.
- **Fewer bars than expected:** when the first and the third beat sound alike, the start can be on the wrong one. Move it with CTRL 1 or MARK.
- About one loop in 20 is wrong by a quarter of a second or more, so listen to the seam before you delete.
- The first 10 minutes of a sample at most.

## What else changes

- Roland's **factory hardware-test mode** (the technician test screens started from a test file on the card
  or a key combination at power-on) is removed to make room for the new code. Nothing a player uses
  depends on it. Installing Roland's original update brings it back.
- The **power-on version display** (hold MARK) shows `3.21` instead of `1.07`.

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
- `POL` notes two octaves up on a long stereo sample read the card at many times the usual rate. When many are struck fast, the SP-404 can fall behind: the
  sound breaks up, a very short note may not play, and the last notes can go on for a second or two after the last key (longer after a pattern of such
  chords on a slow card; CTRL 2 to `OFF` in the chromatic menu ends them). Fewer notes at once, a lower
  octave, a shorter sample or a faster card avoid it.
- A `POL` note that keeps sounding with the pads still answering: EXTRAfirmware's authors have seen it once. Two causes are fixed in
  3.10, but it isn't certain that they were that one. CTRL 2 to `OFF` in the chromatic menu ends it; please report what was playing.
- Step entry keeps no swing setting of its own: swing is kept in where the
  steps fall, so a pattern opened again starts at `S50` and a new swing moves only the steps on the straight
  second sixteenth.
- Speeds, mute groups and pans tell a pad's sample has changed by its length and format. A sample replaced by one
  of exactly the same length and format (through the browser or Roland's import) keeps them.
- The sample browser lists up to 11,880 items in a folder (99 groups of 120), fewer if the names are very long.
