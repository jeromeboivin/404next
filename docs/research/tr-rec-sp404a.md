# Step entry on the SP-404A: what the MkII's TR-REC does, and how 404Next could offer it

A side study (2026-12-19): could the SP-404MKII's TR-REC, step-by-step entry of pad hits into a pattern, be
offered on the SP-404A running 1.07 with the 404Next extensions? The MkII part summarises Roland's *SP-404MKII
Reference Manual* (Version 5.50, English, issue 04), kept in `out/research/sp404mk2/` for local reading only and
never committed. The SP-404A part rests on the SP-404A Reference Manual (local, `official/manuals/`), the pattern
render plan ([`pattern-render-milestone.md`](../plans/pattern-render-milestone.md)), `firmware/docs/DEV_NOTES.md`,
the extension interface (`firmware/src/firmware/ext.h`) and the four pattern files on the owner's card backup
(`out/sd-backup-2026-12-11/`, not committed).

"TR-REC" is Roland's name. If we build this, our feature needs a name of its own; this doc says **step entry**.

## Verdict

- **Feasible, and best done as a 404Next extension that writes 1.07's own pattern files**, so that 1.07 plays
  them and everything already built on patterns keeps working: live resample, pattern render, pattern chaining
  by pad, MIDI sync, and the MkII app's import of SP-404SX/A patterns.
- **The file format is mostly readable already.** A pattern is a list of 8-byte records on a 96-ticks-per-quarter
  clock: a delta time, the pad as a MIDI-like note number, a hold length in ticks. Three things are still
  unknown: one flag byte (probably the bank group F–J), where the pattern's tempo is kept, and the meaning of
  two constant bytes.
- **The unknowns that matter are inside 1.07, and almost all of them are already on pattern render's R1 list:**
  where a loaded pattern sits in RAM, how 1.07 knows which pattern pads are recorded, and whether it rereads a
  pattern from the card when its pad is pressed. Step entry should be scheduled after R1 and R2 of milestone 3,
  and it then costs little research of its own.
- **Layout on 12 pads:** two beats of sixteenths per page on pads 1–8 (rows are beats, columns the four
  sixteenths, which matches the 4 × 3 pad grid), pads 9–12 as the bar's four beats (where you are, where the
  playhead is, and a jump). Triplet resolutions use all 12 pads. SUB PAD + pad chooses the sample, as on the MkII.
- **Effort**, after R1 and R2: about 1–2 weeks of sessions for a first version (edit with the pattern stopped,
  save, 1.07 plays it), and another 1–2 weeks for auditioning while editing, ratchets, ties and swing. The main
  risks are 1.07 caching patterns in ways we must keep in step, and the extension's 16 KB shared with the browser
  and pattern render.

## The MkII's TR-REC, in short

Page numbers are the manual's (they match the PDF's pages).

- **Entering it** (p. 66–68). PATTERN SELECT, then REC: the empty pattern pads blink. Choosing one opens the
  RECORD SETTING screen, where REMAIN switches the method between Real-Time and TR-REC (REMAIN blinks for TR-REC,
  p. 67). There you set BPM, LENGTH (1–64 measures), SHUFFLE and the time signature (1/4–7/4), then press REC.
  A shortcut: SHIFT + REC while a pattern plays switches to TR-REC (p. 64, p. 70). Roland pitches it at
  rhythm parts: "This method of recording is suitable for creating drum patterns." (p. 66)
- **Steps and length** (p. 69, p. 166). Pads 1–16 are the sixteen steps of the measure being edited, a sixteenth
  each in 4/4 (the manual never states the grid in words; the time signature setting exists, but how other
  signatures map onto the pads isn't said). The pattern is 1–64 measures; the sequencer runs at 480 ticks per
  quarter note.
- **Pads, steps, pages** (p. 68–69). SUB PAD + a pad chooses the sample to enter (p. 68; pressing VALUE at the
  same time chooses it silently, p. 70). A step pad then places that sample on the step and lights; pressing it
  again removes it. Turning VALUE moves to another measure: there is no separate page within a measure, because
  16 pads hold a whole one.
- **Per-sample settings while entering** (p. 68–69): VELOCITY 0–127, PITCH −12–+12 (fixed per pad, or chromatic
  per step with a scale), START −50–99 % (a nudge of where in the step it starts), and MODE: TRIG (one hit per
  step) or HOLD STEP (the hit lasts 1–32 steps or to the end, like a tie, and turns the sample's gate on).
- **Sub-steps and roll** (p. 68, p. 70). In TRIG mode SUBSTEP splits a step into 2, 3 or 4 parts with a chosen
  on/off pattern for the parts (a table of rhythms per division). Real-time roll recording also exists (p. 80).
- **Shuffle** (p. 67, p. 69): −50 to +50 for the whole pattern, 0 straight, +10 to +16 suggested.
- **Step loop**: none is described for TR-REC. The nearest thing is PATTERN EDIT's LOOP START and LENGTH, which
  play part of a pattern (p. 81).
- **Other entry tools**: DEL + bank A/F clears one measure of the chosen pad, DEL + B/G of all pads (p. 69,
  p. 164); ROLL + CTRL 1–3 records knob motion per step (p. 70); Microscope edits single notes' pitch, velocity
  and timing (p. 71); tap recording places the chosen sample with REC (p. 71); HOLD solos the chosen pad (p. 69).
- **Banks** (p. 74, p. 166). Ten pattern banks A–J of sixteen, per project (16 projects). The bank buttons switch
  pattern banks; samples from any bank can be chosen with SUB PAD after switching banks.
- **Display and lights** (p. 64, p. 68–69). Pattern pads light purple in pattern select; while entering, the
  pads lit are the steps where the chosen sample sounds. The screen (an OLED) shows the three knob values
  (SUBSTEP, PITCH, VELOCITY), the chosen sample and the measure.
- **Real time and storage** (p. 64–66, p. 69, p. 71). TR-REC and real-time recording write the same patterns:
  one is chosen per recording session, either can follow the other, and quantize, microscope and pattern edit
  apply to both. EXIT once ends recording and saves the pattern on its pad automatically; EXIT again stops it.

## What the SP-404A has today

### Stock 1.07 (SP-404A Reference Manual, p. 32–34)

- Real-time loop recording only. SELECT, REC, a bank, an empty pattern pad; tempo on TIME/BPM, length on
  LENGTH (1–20 measures one by one, then by four, up to 99), quantize on QTZ (off, 4, 4.3, 8, 8.3, 16, 16.3,
  32, and shuffle S.8 and S.16 with an amount where 50 is straight). REC starts a one-measure count-in, the
  display shows measure and beat (` 1.1`), recording loops and overdubs, REC toggles rehearsal (`rEH`).
- Erasing: DEL during recording (`ErS`), then hold a pad to erase its hits while held (HOLD: all pads).
- CANCEL ends recording; the display's dot blinks while the pattern is written to the card.
- 120 patterns (12 pads × banks A–J), stored on the card only. The pads aren't velocity sensitive.
- The display is three seven-segment digits with dots. Pads and buttons have single-colour LEDs: off, on or
  blinking (`R_LED` in `browser.c`).

### What the repo knows

| Fact | Source |
|---|---|
| Patterns are `/ROLAND/SP-404SX/PTN/PTN000nn.BIN`, nn = bank × 12 + pad (A1 = 1, E1 = 49) | pattern render plan; the owner's card; the public `MIDI-SP404sx` readme |
| 96 ticks per quarter note, 1–99 measures, about 16,000 notes | pattern render plan |
| The sequencer (0x0C0BBB48) posts note events of kind 2 into the queue pads and MIDI use; the sample task plays them through `play_pad` (0x0C084974) | DEV_NOTES |
| Pattern mode is a page of its own (CPagePtnSel, slot 18); pattern recording is CPagePtnRec (vtable 0x0C12EF24) | DEV_NOTES |
| The pattern tempo ×100 is the u16 at offset 6 of `*0x0C13B230` (default 10200) | DEV_NOTES, build 10 |
| A 1 ms MTU2 tick adds 24 to a counter, probably a sequencer clock (unproven) | `docs/hardware/core.md` |
| Recording and playing a pattern works in the emulator, also after a power cycle | `tests/scripts/pattern-records-and-plays.toml` |
| MIDI notes 47–106 on channel 1 play banks A–E (47 = A1), channel 2 banks F–J | `docs/hardware/midi.md` |
| An extension (16 KB at 0x0CE34C54) gets open, event, refresh and tick (100 ms); it can show text, set LEDs, open and read files, malloc from Roland's heap, and hook the mixer pointer for audio-rate work | `ext.h`, `browser.c` |
| From 3.01 every card-loaded feature lives in `/404NEXT/404NEXT.BIN`; R2 adds an entry from pattern mode | ADR 0007, pattern render plan |

### The pattern file, as read from the owner's four files

My reading of four files (1, 4, 16 and 32 measures) and the public pointers below; to be confirmed in the
emulator. The files themselves stay out of the repo (they look like preload data).

- **Records of 8 bytes.** Byte 0 is the time in ticks from this record to the next one (so a record's own time
  is the sum of the deltas before it). Byte 1 is the pad. Byte 4 is 127 in every note, byte 5 is 64 in every
  note. Bytes 6–7 are a big-endian hold length in ticks: about 30 for a tapped pad, about 1,536 (four
  measures) for long loops held down, so it is how long the pad was held.
- **Fillers.** Gaps longer than 255 ticks are bridged by records whose pad byte is 0x80 (no note) and that only
  carry a delta (mostly 255). One filler carries 0xFF in its last byte; meaning unknown.
- **The pad byte** is the MIDI note number of the pad in banks A–E (47 = A1; the 1-measure file hits B3 on each
  quarter, the others run through C1–C4 and E1–E8). Byte 2 is 0x00 or 0x01 with or without 0x40: bit 0 is
  probably the bank group F–J (as MIDI channel 2), bit 6 is unknown. Byte 3 is 0.
- **The end.** A record with byte 1 = 0x8C, then one whose first two bytes are the length in measures (1, 16,
  32), the rest zero. The deltas add up to exactly measures × 384 ticks.
- **No tempo** is visible in the file or in `STPINFO.BIN`; where a pattern's tempo is kept is unknown.
- Public pointers, not checked by us: `ptn2midi` (reads these files) and the Perl module `MIDI-SP404sx`
  (reads and writes them); Roland's MkII app imports SP-404SX/A pattern files.

At 96 ticks per quarter, every grid a step sequencer needs is a whole number of ticks: a sixteenth is 24, an
eighth triplet 32, a sixteenth triplet 16, a thirty-second 12.

## How step entry could work on the SP-404A

### Where it lives

| Option | For | Against |
|---|---|---|
| **A. An extension that writes 1.07's pattern files** (recommended) | 1.07 plays the result; live resample, pattern render, MIDI sync and the MkII app's import work unchanged; real-time overdub on a step-entered pattern for free | needs 1.07's pattern loading and bookkeeping (R1) to be understood well enough to keep in step |
| B. An extension that edits 1.07's pattern in RAM while 1.07 plays it | exact audition by Roland's own sequencer | inserting a record shifts a list the sequencer is walking; needs the sequencer's state in detail; riskier |
| C. Our own sequencer in the extension | free of 1.07's format and limits (per-step velocity, sub-steps, swing per pattern) | a second sequencer: render and live resample would not know it, patterns would not survive on 1.07 alone, and it goes against [ADR 0006](../adr/0006-render-patterns-through-rolands-own-engine.md)'s reasoning |
| D. A computer tool that writes PTN files | no firmware risk; a quick first check of the format on the real unit | not on the instrument |

Recommended: **A**, with **D** first as a throwaway (a script that turns a text grid into a PTN file) to prove
the format on the SP-404A before any firmware work. While editing, the extension keeps its own grid and
auditions it by posting pad events into 1.07's queue, as the sequencer does (kind 2, through Roland's voices, so
every pad setting applies). On leaving, it turns the grid into 1.07's records and saves them, through 1.07's own
save path if R1 finds one we can call, else by writing the file with Roland's file calls and then refreshing
1.07's view of the pad.

### The gestures

1. **Opening.** With SELECT lit (pattern mode), FUNC + SUB PAD opens step entry, as it opens the browser on the
   Play page; this needs R2's pattern-mode entry. The display shows `StP`; recorded pattern pads light, empty
   ones blink. Pressing a pad opens that pattern (a bank button first for another bank). A protected bank shows
   `Prt`.
2. **A new pattern** gets its length from CTRL 3 (1–99 measures in 1.07's steps, `  2` by default as stock) and
   its tempo from CTRL 2, as the stock recording page sets them.
3. **Choosing the sample.** SUB PAD + a pad (bank buttons while SUB PAD is held change the sample bank). The
   display shows it for a second (`A 1` … `J12`, as the browser does) and the sample plays. The SP-404A has no
   VALUE knob to press, so FUNC + SUB PAD + pad chooses silently.
4. **Steps.** A step pad toggles the chosen sample on that step. Lit = the sample is on the step.
5. **Moving.** Pads 9–12 are the bar's four beats: the two beats on the page are lit, the beat under the
   playhead blinks, and a press shows that beat's page. CTRL 1 turns pages through the whole pattern; the
   display shows the page's start as measure and beat, like the stock recording display (` 1.1`, ` 1.3`, `12.3`).
6. **Resolution.** QTZ, as on the stock recording page, chooses the grid: 16 (default, 8 steps on pads 1–8 =
   two beats), 32 (8 steps = one beat), 8.3 (12 steps on all pads = one bar), 16.3 (12 steps = two beats). In
   the triplet grids pads 9–12 are steps, so only CTRL 1 turns pages. Hits off the current grid stay in the
   pattern untouched; they are just not shown.
7. **Playing.** REC starts and stops auditioning the pattern in a loop from the shown page's bar; the step
   under the playhead flashes (its LED inverted for the step). HOLD held shows every step that holds any
   sample, not just the chosen one.
8. **Per step, holding a step pad:**
   - another step pad on the same page: a tie, the hit lasts to the end of that step (the hold length in the
     file; it matters only for pads with gate on, like the MkII's HOLD STEP);
   - CTRL 2: ratchet 1–4 hits in the step (the MkII's SUBSTEP without its rhythm table at first);
   - DEL: clears the step for every sample.
9. **Swing.** Holding QTZ, CTRL 2 sets 50–75 as stock shuffle does (50 straight). It is applied when the grid
   is written: the second sixteenth of each eighth falls at 48 × swing / 100 ticks after the eighth.
10. **Clearing.** DEL + a bank button clears the shown bar for the chosen sample; DEL + HOLD for all samples
    (as the MkII's DEL + A/F and DEL + B/G; HOLD means "all pads" when erasing on stock 1.07 too).
11. **Leaving.** CANCEL saves (the dot blinks as stock) and goes back to pattern mode; FUNC + CANCEL leaves
    without saving (not DEL: CANCEL + DEL deletes every pattern in stock pattern mode). The pattern then plays from its pad like any other, and real-time overdub works on it.

What the MkII has and step entry can't: velocity per step (the SP-404A's pads have none; byte 4 might still be
honoured, see below), pitch per step (no chromatic pattern notes in 1.07), knob motion per step (1.07 records
no automation), microscope timing edits (possible later on the off-grid hits).

### What has to be learned in 1.07

Most of these are pattern render's R1 questions; step entry adds the save and the bookkeeping.

| Unknown | How we find out |
|---|---|
| Byte 2 of a record (bank group F–J? bit 6?), byte 5, the filler's odd byte | stock recordings in the emulator hitting A1, A12, E12, F1 and J12, then reading the file |
| Whether 1.07 honours byte 4 (velocity) | a pattern recorded from MIDI notes of different velocities; then a PTN file edited by hand |
| Where a pattern's tempo is kept | record two patterns at different tempos and compare the card before and after |
| Whether any measure count 1–99 is accepted from a file, or only the ones the LENGTH knob offers | files of 21 and 23 measures |
| How 1.07 knows which pattern pads are recorded (a scan at boot or at SELECT, or a table in RAM) | the disassembly near CPagePtnSel; a file added while running in the emulator |
| Whether a pattern is read from the card each time its pad is pressed, or kept in RAM | overwrite a PTN file in the emulator's card while running, then press its pad |
| How CPagePtnRec saves at CANCEL, and whether that routine can be called with our records | the disassembly; a trace of the save in the emulator |
| How to play a pattern from a chosen bar at a chosen tempo, and read the playhead | R1's "play from a tick at a tempo" |
| Room for the extension: step entry's code beside the browser and pattern render in 16 KB | the map; the grid itself goes in Roland's heap (a sparse list of 4-byte hits, up to 64 KB for 16,000) |

### Testing in the emulator first

1. **The format, on the host.** A small PTN codec (in the pads crate, which already writes `PAD_INFO.BIN` for
   scripts) with unit tests on synthetic patterns, and a round trip of the owner's four files that is skipped
   when they are absent, as tests skip without `official/`.
2. **The format, against 1.07.** Stock recordings in scripted sessions with known pads and timing settle bytes 2
   and 5 and the tempo. Then a `[patterns]` section (put a PTN file made by the codec on the card before
   power-on) proves that 1.07 plays a file we wrote: `expect_plays` at the right times.
3. **Bookkeeping.** A session that writes a PTN file while running (once the extension can) and checks the pad
   blinks as recorded and plays the new content, also after a power cycle.
4. **The page.** Sessions for each gesture above with `expect_display`, `expect_lit` and `expect_blinking` on
   pads 1–12 and the buttons, and a new `expect_pattern` step that decodes the saved file and compares hits.
5. **Hardware last**, with a checklist like `hardware-test-3.00.md`: the format first through option D's
   script on a card, then the extension.

### Effort and risks

| Piece | Rough effort (sessions of a few hours) |
|---|---|
| D: the PTN codec and script, checked on the SP-404A | 1–2 |
| Format unknowns in the emulator (bytes 2, 4, 5, tempo, lengths) | 2–3 |
| Bookkeeping and the save path (beyond R1) | 2–4 |
| The editing page without audition: open, steps, pages, sample choice, save | 3–5 |
| Audition: a clock in the mixer hook, posting pad events, the playhead lights | 2–4 |
| Ties, ratchets, swing, clears, triplet grids | 2–3 |
| Scripted sessions, gate, owner's guide, hardware checklist | 2–3 |

About 14–24 sessions in all, after R1 and R2; the first useful version (no audition) is roughly the first half.

- **1.07 keeps patterns in more places than the file.** If it caches a pattern or a "recorded" table and we
  miss one, the pad plays stale data or doesn't blink. Mitigation: go through 1.07's own save path, and test
  with the emulator's card changed under it.
- **Room.** 16 KB are shared with the browser and pattern render; the loader's area is full. ADR 0007 already
  foresees growing the reserved RAM or loading features in turn.
- **Two clocks.** The audition clock (ours) and 1.07's sequencer may drift or swing differently, so what you
  hear while editing could differ slightly from playback. Mitigation: audition through 1.07's sequencer once R1
  knows how to start it at a bar (option B's benefit without editing under it), with our clock as the fallback.
- **Card writes aren't atomic.** A power cut while saving behaves as with stock recording.
- **The format's open bits.** Writing a wrong flag could make 1.07 misplay or reject a pattern; step 2 of the
  tests settles this before anything reaches the unit.
- **Roland's licence.** As everywhere: no Roland code or data in the repo; the format is described in our own
  words from user files, and addresses only from the disassembly.
