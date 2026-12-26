# Step entry

**Goal:** on the SP-404SX/A, enter a pattern one step at a time on the pads, as the SP-404MKII's step recording
does, with 12 pads and a three-digit display. The result is an ordinary 1.07 pattern: it plays from its pad in
pattern mode, survives a power cycle, and works with real-time overdub, live resample and pattern render.

Step entry is part of the extension file (`/404NEXT/BROWSER.BIN`, see [ADR 0007](../adr/0007-one-extension-file-for-every-card-loaded-feature.md)), in files of its own
(`firmware/src/firmware/browser/step.c` and `steps.h`). Branch `step-entry`. The owner was away while this was
built: every choice below was made for them, the option closest to the MKII that fits the SP-404A, and is open to
change.

## Decisions made for the owner (2026-12-20)

| Question | Choice | Why |
|---|---|---|
| Where it lives | An extension page that writes 1.07's own pattern files and has 1.07 reload them | 1.07 plays the result; render, live resample, MIDI sync and overdub work unchanged ([ADR 0006](../adr/0006-render-patterns-through-rolands-own-engine.md)'s reasoning) |
| Opening it | *Replaced since by the features menu ([ADR 0009](../adr/0009-plugins-on-the-card.md)): FUNC + SUB PAD, `StP`, REC, from either mode; the hook described here is the menu's now, and the pattern pads show `A--`.* FUNC + SUB PAD in pattern mode; also PATTERN SELECT inside the browser (FUNC + SUB PAD on the Play page) | The MKII enters step recording from pattern mode. The update file has no room left for a pattern-mode hook (a 2-byte power-on load was tried: the link fails), so the hook is installed by the extension the first time it opens after power-on; until then the browser route is the way in. |
| Choosing the pattern | The page opens on the pattern pads of the current pattern bank: recorded patterns lit, empty pads blinking; a bank button changes the bank (pressed again: F–J) | As 1.07 shows patterns, and as the browser chooses a destination |
| The grid | Pads 1–8: two beats of sixteenths. Pads 9–12: dark and unused *since 2026-12-26*; they were the bar's four beats, which the owner found confusing: they look like steps | 8 steps fit the MKII's habit of a page per pad row; 12 pads cannot show 16 steps |
| Other grids | QUANTIZE cycles 16 → 32 → 8.3 → 16.3 (shown for a second; QUANTIZE lit when not 16). In the triplet grids all 12 pads are steps | The stock recording page's QUANTIZE; triplets need 12 steps a page |
| Pages | CTRL 1 turns pages over the whole pattern; the display shows the page's start as bar.beat (` 1.1`, `12.3`). *2026-12-26:* FUNC + CTRL 1 turns the bar's pages, as a knob has 128 positions and 99 bars have more pages | Like the stock recording display |
| The sample | SUB PAD + a pad chooses it and plays it; bank buttons while SUB PAD is held choose its bank (again: F–J). Opening a pattern chooses its first hit's pad, or pad 1 of the Play page's bank | SUB PAD + pad is the MKII's gesture |
| Toggling | A step pad toggles the sample on that step: an empty step is set at the press, a set step cleared at the release unless the press was used for a gesture | Lets a held step take gestures without being cleared |
| Ties | Hold a step, press a later step on the page: the hit lasts to the end of that step | The MKII's HOLD STEP, in one gesture |
| Ratchets | Hold a step, turn CTRL 2: *since 2026-12-26* every rhythm of 4 parts (15) and of 3 (7), drawn with the display's circles; it was 1 to 4 even hits | The MKII's SUBSTEP with its rhythm table; the owner's choice of drawing |
| Probability | *2026-12-26.* A step held: CTRL 1 how often it plays (`P 0`..`100`), CTRL 3 how often its ratchet does (`r 0`..`100`), else a plain hit at the step's start. Below 100 a step blinks while stopped. CTRL 1 turns no page meanwhile | The owner's; the MKII has none |
| Swing | QUANTIZE held + CTRL 2: 50 (straight) to 75, shown `S50`..`S75`; the second sixteenth of each eighth moves | As stock shuffle; kept in the hits' times, since the file has no swing |
| Length | LENGTH toggles the length view (LENGTH lit, display `  2`); CTRL 3 then sets 1–99 bars. A new pattern is 1 bar | 1.07's own range; one bar is the usual start of a step pattern (stock recording's default is 2) |
| Clearing | Hold a step + DEL: the step for every sample. DEL + a bank button: the shown bar for the chosen sample. DEL + HOLD: the shown bar for every sample | The MKII's DEL + A/F and DEL + B/G; HOLD means "all pads" when erasing on stock 1.07 too |
| Seeing all | HOLD held: steps holding any sample are lit | The MKII shows all instruments with a modifier |
| Hearing it | REC starts and stops the pattern through 1.07's own sequencer, from its start; the step under the playhead blinks | One clock: what you hear is what 1.07 will play |
| Velocity | *2026-12-26.* START/END/LEVEL: the volume view, 4 steps a page, a column of pads each, lit to the nearest of 42, 84 and 127 (33, 66 and 100 % of the amplitude, measured in the emulator). The highest lit pad takes the step off, when let go: held, CTRL 3 sets 1..127 | The owner's idea, after the Circuit Rhythm's velocity view, which is a horizontal fader for one step |
| Leaving | CANCEL saves (the dots blink) and goes back to the pattern pads; CANCEL there goes back to pattern mode. FUNC + CANCEL leaves the pattern without saving | Not DEL: CANCEL + DEL deletes every pattern in stock pattern mode. A save runs on the card task, so the page cannot close itself when it ends |
| An emptied pattern | Saving a pattern with no hits deletes it, as 1.07's own delete does | An empty pad then shows as empty |

## The pattern file, as 1.07 reads it

Settled in the emulator against 1.07 (the pads crate's `pattern` module and `tests/scripts/pattern-files-play.toml`):

- Records of 8 bytes. Byte 0: ticks from this record to the next (96 to a quarter note). Byte 1: the pad as its MIDI
  note (47 = pad 1 of banks A and F … 106 = pad 12 of banks E and J), 0x80 for a record that only takes up time, 0x8C
  for the end. Byte 2: the low four bits are the MIDI channel less one, 0 for banks A–E and 1 for F–J (checked: a
  record with 1 plays the pad of bank F); 1.07 sets bit 6 on what it records, and either way plays. Byte 3: 0.
  Byte 4: velocity (honoured: 40 plays quieter than 127). Byte 5: 64. Bytes 6–7: how long the pad is held, in ticks.
- A record whose note and channel name no pad is a note 1.07 leaves silent. EXTRAfirmware 2.40 and later record
  chromatic notes on channel values 2 to 11 and chop slices on 12 and 13. Step entry keeps such records as they are;
  until 2026-12-23 it dropped them when it saved. Since 3.10's stage 6 it enters and edits the slices of a pad that is a
  slice (`steps.h`).
- After the end record, one whose first big-endian word is the length in bars (1–99); the rest is 0. No tempo.
- Files are `/ROLAND/SP-404SX/PTN/PTN000nn.BIN`, nn = 1 for pad A1 … 120 for J12.

## How 1.07 keeps patterns

Found in the emulator and the local disassembly (addresses only; nothing of 1.07 is in the repo):

- At power-on 1.07 reads every pattern file into RAM (0x0C0BB6CC, `load_pattern(n)`, n = 0..119). Playing never
  reads the card. The length in bars is copied to a table at 0x0CDAE36C + 8n: 0 means no pattern (the pad shows
  empty).
- `load_pattern(n)` clears pattern n in RAM and reads its file again; 1.07's copy job calls it, then 0x0C0B5484 when
  n is the current or next pattern (the halfwords at +2 and +4 of the block *0x0C13B230). Delete: 0x0C0BBCE0(n).
- The sequencer: 0x0C0B9A8C(what, i) reads its state (what 0: playing; what 2: the pattern); 0x0C0B9BD4(2, n, q)
  chooses pattern n (q 1: next); 0x0C0B9AC0 starts and 0x0C0B9AA4 stops it. The word at 0x0C13B234 counts the
  ticks played. These are what the pattern page calls when a pattern pad is pressed.
- Roland's file calls: open 0x0C0D2940, create 0x0C0D2A04, read 0x0C0D2A80, write 0x0C0D2B30, close 0x0C0D2B8C,
  delete 0x0C0D2C50, mkdir 0x0C0D28A8, under the card lock 14.
- The pattern page (slot 18) has its vtable at 0x0C12EFE0, its event at +0x1C (0x0C12EFFC), in RAM. The page registry
  is at 0x0CDAF84C (a page object a slot; its first word the vtable).
- Button ids on the pages: SUB PAD 0, pads 1–12, EXT SOURCE 13, HOLD 14, banks 15–19, FUNC 20, PATTERN SELECT 22,
  LENGTH 23, QUANTIZE 24, DEL 31, REC 32, CANCEL 34. LEDs (1.07's table at 0x0C138B74): pads 49–60, HOLD 48, banks
  0–4, PATTERN SELECT 16, LENGTH 14, QUANTIZE 15, DEL 63, REC 64, SUB PAD 62.

## Stages

1. **The format on the host** — done: the pads crate's `pattern` module (encode, decode, the text form of hits) with
   unit tests; `[patterns]` and `expect_pattern` in scripted sessions.
2. **The format against 1.07** — done: patterns written by the codec play their pads, F–J included; velocity is
   honoured (`tests/scripts/pattern-files-play.toml`).
3. **Load, save, know** — done, as above: the page writes the file with Roland's file calls and has 1.07 reload it;
   the pattern pad then shows as recorded and plays the new steps, also after a power cycle.
4. **The page** — done: opening from pattern mode and from the browser, the pattern pads, the sample, steps, pages,
   saving (`step-entry-basic`, `step-entry-edit`).
5. **Audition, ties, ratchets, swing, clears, triplet grids** — done (`step-entry-plays`, `-ties-ratchets`,
   `-grids-swing`, `-length-clears`, `-bank-f-delete`). The logic is in `steps.h`, with host tests
   (`src/tests/test_steps.c`).
6. **Sessions, guide, hardware checklist** — done: the user guide's Step entry section,
   [hardware-test-step-entry-and-sidechain.md](hardware-test-step-entry-and-sidechain.md). Not yet run on the SP-404A.

## Limits found

- **An edit while playing restarted the pattern** until 2026-12-26: reloading the pattern 1.07 is playing silences its
  sequencer. Now the editor plays its own list on 1.07's clock and leaves 1.07's notes out (`steps.c`, "playing"; how
  1.07 plays is in `firmware/docs/DEV_NOTES.md`). An edit is saved when the editor is left, or the pattern started again.
- **Probabilities need the extension loaded once since power-on**, as opening from pattern mode does. Before, every hit
  plays, the plain one that stands in for a ratchet included.
- **Opening from pattern mode needs the extension loaded once since power-on.** The update file's free space is used
  up; a hook installed at power-on would need room there, and would also break the rule that nothing of the
  extension runs before Roland's card updater.
- **Room.** `BROWSER.BIN` is 12.9 of 16 KB with step entry (the browser alone: 7.5; step entry borrows the browser's
  buffers, which are idle while it is open). With the sidechain in the
  same file it came to 15,736 of 16,384 bytes. Since then each is a plugin with a file and memory of its own
  ([ADR 0009](../adr/0009-plugins-on-the-card.md)).
- **Swing** is not kept as a setting: it lives in the steps' times only.
- **The playhead** is drawn every 100 ms (the extension's refresh), so at fast tempos a sixteenth can be skipped on
  the LEDs; the sound is 1.07's and unaffected.
- **Bank LEDs blinking** for F–J cannot be checked in the emulator (it reads a bank LED at one instant), only on the
  hardware.

## Merging with the sidechain

*As planned before the merge. Both are plugins of the browser's host now (`browser/host.c`): step entry is a page of its
own, which keeps SUB PAD and leaves the page used last as it was.*

Both features are included by `browser.c`. Step entry hooks the browser's own `b_open`, `b_event`, `b_refresh` and
`b_tick` with one line each (`st_open`, `st_event`, `st_refresh`, `st_tick`), plus PATTERN SELECT in the browser, and
`#include "step.c"` before `b_open`. The sidechain renames the header's entries to its `x_*` wrappers, which call the
browser's: the two should merge with a small conflict at most. Step entry doesn't touch the mixer pointer, `ext.c`,
`ext.h` or `patch.py`; it adds `test_steps` to `run_tests.sh`'s list (the sidechain adds its own to the same line).
