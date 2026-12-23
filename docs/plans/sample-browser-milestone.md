# Milestone 2: the sample browser

**Goal:** on the SP-404SX/A itself, choose a file in the card's library and load it onto a pad, without a
computer, then preview files before loading them. The terms are defined in `CONTEXT.md` (sample browser, library,
library folder, library file, page, page group, load, preview).

**Inputs:** milestone 1's emulator and flash gate; the fork's C code (`firmware/`), built on EXTRAfirmware v2.30;
Roland's 1.07 update file (local only); the owner's and reference manuals of the SP-404A (local only).

## Decisions (2026-12-11)

How the browser behaves, as settled with the owner:

- **Opening.** FUNC + SUB PAD opens the browser. Neither 1.07 nor EXTRAfirmware v2.30 does anything with that
  combination (checked in the emulator: the display stays `---` and the bank LED is unchanged).
- **The stock import's rules.** The browser works only in sample mode, with SELECT dark. It refuses a protected
  bank with `Prt`, and the dot blinks while it writes. A pad it replaces loses its extension settings (speed,
  mute group, pan, chop), as an import does.
- **The library.** Folders under `/LIBRARY` at the card root, one level deep. When the card has no `/LIBRARY`, the
  browser creates an empty one and shows `ENP`. An empty library folder also shows `ENP`.
- **Library files.** Any WAV or AIFF file the stock import accepts. A load converts it with Roland's own import
  conversion, so it takes about as long as the stock import (about half the file's playing time); that is
  acceptable. A load gives the pad the stock import's default settings: library files carry no pad settings yet.
  Other files are not listed. (First decided as "pad-format files only, copied"; changed in B1 once we found the
  import's conversion can be called on any file.)
- **Pages.** Folders, then a folder's files, are laid out 12 to a page, in the stock import's order. The manual
  calls it ASCII order, but 1.07 sorts with its own table: digits, then letters (each capital just before its
  lowercase), then punctuation.
  The bank buttons choose one of ten pages: a bank button gives its first page (BANK B/G: page 2), and pressed
  again its second (page 7), its LED blinking, as for banks F to J. CTRL 1 chooses the page group (items 1–120,
  121–240, and so on). The display briefly shows the group, `G 1` to `G99` (first decided as the group's first
  item number, such as `121`, which stops fitting the three digits after 1,080 items). Hidden files, whose names
  start with a dot, are not listed.
- **The display.** While browsing, it shows the page, such as `F 1` for folders or `P 3` for files. Pressing a
  pad scrolls that folder's or file's name once across the display, letters approximated, and blinks the pad.
  Pressing a folder's pad again opens the folder. While the browser is open, the pads choose items and play
  nothing; MIDI notes still play. Long file names are
  shown as written: if Roland's card code reads only 8.3 names, our code reads the long-name entries itself.
- **Loading.** It works like the stock import:
  1. Press a file's pad: it is selected and REC blinks.
  2. Press REC, then pick the destination bank and pad: the free pads blink, as when sampling.
  3. Press REC again. A pad that already has a sample makes REC blink once more, to confirm the replacement.

  CANCEL steps back one level, and out of the browser from the folder list. After a load, the browser stays on
  the folder's page.
- **Preview** (second slice). Pressing a file's pad plays the whole file once. Pressing the same pad again,
  CANCEL or a load stops it; another file's pad stops it and plays that file instead (decided in B5). Preview must
  start fast, so it cannot go through Roland's conversion.
- **Order of work.** Loading first, preview after: a useful browser can go on the SP-404A before the riskiest
  part. Each slice ends with a build that passes the flash gate.
- **The converter.** SP404SXWaveConverter (a separate repository) gets an "Export to library" feature, as
  separate work. It is optional now: WAV and AIFF files can be copied into a library folder by hand.

## What we already know

| Fact | Source |
|---|---|
| A pad's sample is `ROLAND/SP-404SX/SMPL/<bank><7-digit number>.WAV` (for example `A0000001.WAV`), with a 512-byte header holding an `RLND` chunk that includes the pad's index, and the audio from byte 512 | SP404SXWaveConverter's writer, which follows public format notes |
| Pad settings are 32-byte big-endian records in `SMPL/PAD_INFO.BIN`, 120 of them: start and end at 8 and 12, level 16, loop 18, gate 19, reverse 20, channels 22, tempo at 24 and 28 | The same |
| The stock import takes `/ROLAND/IMPORT`'s WAV/AIFF files in ASCII order, overwrites pads, skips protected banks, deletes what it imported, and shows `iNP`, `ENP`, `UnS` and `Prt` | Reference manual, p. 36 |
| FUNC is used with every pad, CANCEL, REMAIN and TAP TEMPO (stock), and with TIME/BPM, MARK and START/END/LEVEL (EXTRAfirmware) | Both manuals; EXTRAfirmware's user guide |
| EXTRAfirmware already reads and writes its own files on the card through Roland's file code (`firmware/src/firmware/vari.c`) | The fork's code |
| The emulator runs 1.07 and patched builds with the panel, the card and dry audio; scripted sessions can press buttons, wait for the display and check a pad's sample | Milestone 1 |

## Unknowns, and where each gets resolved

| Unknown | Needed by | How we find out |
|---|---|---|
| ~~Roland's file calls: opening a folder, listing it, reading, writing, creating a folder, and what each returns~~ | B1 | The disassembly (scratchpad only) and `vari.c`'s use of them, then calls from a test build in the emulator |
| ~~Whether Roland's FAT code returns long file names~~ | B1 | The same; a card made in the emulator with long names |
| ~~How the stock import writes a pad, and whether its routine can load one file onto one pad~~ | B1 | The disassembly, and comparing the card before and after an import in the emulator |
| ~~How to add a page to the panel's state machine (keys, LEDs, the display) the way EXTRAfirmware's menus do~~ (the browser draws over the Play page through its hooks) | B2 | The fork's chromatic and chop menus |
| ~~Free code and data space in the image after v2.30~~ (none: ADR 0004) | B2 | The fork's linker map and cave layout |
| ~~How a voice can play a file that is not on a pad, for preview~~ (it doesn't: preview joins the mixer) | B5 | The disassembly of the voice start and the sample streaming at 0x0C08EE9C; tests in the emulator |

## Steps

Each step ends with something runnable and a check that proves it.

**B1: Research the card and import code.** Name Roland's file calls and the import's pad-writing routine in
1.07, with arguments and results. Record what we learn in `docs/firmware/` (our own words and addresses, no
Roland code bytes).
*Done when* a throwaway test build, run in the emulator, lists `/LIBRARY` and writes a test file through Roland's
calls, and the doc says how a load must write a pad.
*Status: done.* [`docs/firmware/card.md`](../firmware/card.md); the names are in `symbols/1.07.sym`.
- **The probe.** Instead of a test build, a throwaway probe (scratchpad only) called Roland's functions in the
  emulator from the 100 ms background tick, where EXTRAfirmware does its card work. It listed `/LIBRARY` and a
  folder, checked a long-named file and created a folder. The machine ran on normally afterwards.
- **Long names.** Folder reads return long names exactly as written, so the browser needs no long-name code.
  Entries come unsorted, with `.` and `..`.
- **The import.** One job converts one file onto one pad, with a rollback on failure. Only its source path and
  the final deletion of the source tie it to `/ROLAND/IMPORT`. That's why the browser now loads any WAV or
  AIFF (decision above).
- **Order.** The import sorts with its own table, not ASCII.
- ~~**Still open** (B3): what the conversion needs besides the two file handles, and whether the browser can
  queue Roland's job or must run its steps itself.~~ It queues the job (B3 below).

**B2 design (2026-12-11).** [ADR 0004](../adr/0004-load-the-sample-browser-from-the-card.md): the code lives in a
file on the card, `/404NEXT/BROWSER.BIN`, loaded on first use. `firmware/src/firmware/ext.h` is the interface.
- **The loader** (`ext.c`, in the update file, in the free area above the vector table). It sits in front of three
  existing hooks by retargeting their stubs' literals:
  - the Play page event: while the browser is open, every event goes to the browser; FUNC + SUB PAD asks for it
    (SUB PAD's event id is 0, pads are 1 to 12; FUNC is button 20, held); anything else goes on to
    EXTRAfirmware's chain as before;
  - the Play page refresh: while open, the browser's refresh replaces Roland's and EXTRAfirmware's, so the browser
    owns the display;
  - the 100 ms background tick: card work happens here, under lock 14, never in the button handler. The loader
    reads the file into reserved RAM, checks its magic (which carries the interface version) and its size, writes
    the operand cache back over it, then opens the browser. A missing or bad file does nothing: there was no room
    left for a message.
- **Room for the loader.** The free area had no room for it. EXTRAfirmware's own variables (`.vbss`, 444 bytes)
  moved out of it into the 4 KB EXTRAfirmware already takes from the heap, after the pan glide state. That RAM
  is not cleared at power-on, as the free area was, so the loader's first tick clears it. Nothing reads it
  earlier: it is the resampler's state and the speed table, used once pads play, and the table is loaded by a tick.
- **Reserved RAM.** 16 KB more from the bottom of Roland's heap, after EXTRAfirmware's 4 KB (Roland's heap is
  about 1.4 MB, and 1,434 KB of it is free after boot in the emulator). While open, the browser borrows its name
  buffer from Roland's `malloc`, as the stock import does, and frees it when it closes.
- **The browser file.** Our code only, linked for the reserved RAM (`browser/browser.ld`). It starts with a
  header: magic, size, checksum (for tools; the loader has no room to check it), and entry points (open, event,
  refresh, tick). Open always opens: the browser shows its own errors. It calls Roland's functions by address,
  as the fork's code does.
- **Building and installing.** `build.py` also writes `BROWSER.BIN` next to the update file, and checks its
  instructions against the SH-2A list. The release ships the browser file in B4 (as a release asset, decided then).
- **Testing.** Scripts that need the fork live in `firmware/tests/scripts/` (the gate also runs `tests/scripts/`
  on Roland's 1.07, which has no browser). A script's `[build_files]` puts a file from next to the update file on
  the card. The gate takes `--scripts` more than once:
  `four0four-next-emu gate <build>/sp404sx_up.bin --scripts tests/scripts --scripts firmware/tests/scripts`.
- **First increment.** *Status: done.* FUNC + SUB PAD loads the file and shows `F 1`; CANCEL closes it; a second
  press opens it again without reading the card; without the file, the Play page stays as it is and the pads
  play. Both builds (A and B) and Roland's 1.07 pass the gate. Works on the SP-404A (the 3.00 hardware test). (`F 1` rather than
  `LIb`: 1.07 draws a capital I as one segment, which the emulator can't read back as a letter.)

**B2: The browser page, read-only.** FUNC + SUB PAD opens a page that lists `/LIBRARY`'s folders and a folder's
files on the pads, with pages, page groups, scrolling names and CANCEL. It creates `/LIBRARY` when it is missing.
*Done when* scripted sessions in `firmware/tests/scripts/` pass for: opening and leaving, `ENP` and the created folder,
pages, a page group past 120 items, long names, and every stock script still passes.
*Status: done.* `firmware/src/firmware/browser/browser.c` (3 KB of the 16 KB). Sessions in
`firmware/tests/scripts/`: `browser-creates-the-library`, `browser-lists-the-library` (order, hidden and other
files, long names, an empty folder), `browser-pages-and-groups` (130 files), `browser-pads-dont-play`, and
`browser-without-its-file`. The gate passes on builds A and B with them, and on Roland's 1.07. Works on
the SP-404A (the 3.00 hardware test).
- **Lists.** The tick reads the folder through Roland's file calls under lock 14, keeps folders (or `.wav`,
  `.aif` and `.aiff` files, any case), and sorts them with the stock import's order (1.07's table at
  0x0C1312E8: space, digits, `A a B b … Z z`, then punctuation in ASCII order). Names go in one block from
  Roland's `malloc` (256 KB, halved until it is given), taken on opening and freed on closing; a folder lists up
  to 99 groups, or as many names as the block holds.
- **Panel facts found on the way** (event ids as the Play page's handler gets them): SUB PAD is 0, pads 1 to 12,
  bank buttons 15 to 19, FUNC 20, CANCEL 34; CTRL 1 to 3 are knob events (type 1) 0 to 2, 0 to 127. 1.07's
  button-to-LED table (0x0C138B74) gives the banks LEDs 0 to 4 and the pads 49 to 60. Roland's malloc and free
  take their own lock, so either task may call them. The Play page refresh runs every 100 ms.
- **Pads.** They play through the note handler's play request, not the page's events, so swallowing their
  events doesn't silence them. The browser points the handler's request word (0x0C08948C, which the fork aims at
  its `req_stub`) at its own filter while open, and puts it back on closing. The script step `expect_silence`
  checks it.
- **Display.** 1.07's font has no glyph the emulator knows for a capital I (it draws segment c alone), and draws
  K like T, V and W like U, X like H, Z like 2; scripts use names whose letters read back.

**B3: Loading.** The full load flow, with the stock import's rules.
*Done when* scripted sessions show: a load onto an empty pad that then plays the file's audio; a replacement after
the extra confirmation; `Prt` on a protected bank; the extension settings reset on a replaced pad; and pattern
mode refusing to open the browser. A power cycle keeps every loaded pad.
*Status: done.* In `browser.c` (4.4 KB of the 16 KB). Sessions in `firmware/tests/scripts/`:
`browser-loads-onto-an-empty-pad` (the pad plays the file, also after a power cycle; the library keeps the file),
`browser-replaces-a-pad` (`rEP`, CANCEL back, then the replacement; pan and speed back to their defaults),
`browser-protected-bank`, `menu-in-pattern-mode` (once `browser-not-in-pattern-mode`) and `browser-unsupported-file` (`UnS`, the pad stays
empty). The gate passes on builds A and B with them, and on Roland's 1.07. Works on the SP-404A (the 3.00 hardware test).
- **The load is Roland's own import job.** The browser queues it to the file task as the import page does
  (parameter 46: the name, 61: the pad 0..119; message 34 for a WAV, 35 for an AIFF), so the conversion, the pad's
  settings, the rollback and EXTRAfirmware's own resets are the stock import's. For the length of one load it
  changes two things in the job: its source folder prefix is blanked, so the name given is the whole path
  (`/LIBRARY/<folder>/<file>`, 127 characters at most, else `UnS`), and its delete call skips the source file.
  Both go back when the job's reply arrives. The reply comes to the Play page's message slot (vtable word
  0x0C12E068), which the browser takes while it is open. Details in
  [`docs/firmware/card.md`](../firmware/card.md).
- **The display while loading.** The destination (`A 1`), as the stock import shows `IMP`. The browser turns on
  the import's blinking dot with Roland's own call; the emulator shows no dot for the stock import either.
- **Choosing the destination.** REC with a file selected starts on the Play page's bank: `A--` until a pad is
  chosen, then `A 1`. As the stock sampling screen shows it, the free pads blink (none in a protected bank) and
  REC is lit; the chosen pad is lit, the others dark, and REC blinks. Bank buttons change the bank (pressed
  again: F to J). A pad of a protected bank shows `Prt` for a second, as the import refuses it. REC on a pad with
  a sample shows `rEP` with REC blinking; REC again replaces it. Errors show the import's texts for a second
  (`UnS`, `FUL`, `EJC`, `Prt`), then the folder's page. Nothing plays while a pad is written, MIDI included.
- **Sample mode only** comes free: with SELECT lit, the pattern page is shown, and the browser hooks only the Play
  page.
- **Extension settings.** EXTRAfirmware tells a pad's sample changed by its length and format; a replacement of
  the same length and format keeps the pad's speed, mute group and pan, with the stock import as with the
  browser. The script replaces with a sound of another length.

**B4: First release.** The flash gate on the build; the owner's guide in `firmware/docs/`; the changelog.
*Done when* the gate passes and the owner has loaded a file on the SP-404A.
*Status: done.* The gate passes, and the owner ran [the hardware test](hardware-test-3.00.md) on the SP-404A
(2026-12-11): everything worked.
- **Our own name** (decided with the owner, [ADR 0005](../adr/0005-release-under-our-own-name.md)): the project
  and firmware are **404Next**, v3.00; the repository becomes `404next`, the crates `four0four-next-*`, the card
  folder `/404NEXT`. Roland's names stay only to say which machines it runs on, and where the firmware needs them.
- **BROWSER.BIN is a release asset** (decided with the owner): the patchers make only `sp404sx_up.bin`; the patch
  data (`firmware/docs/patch-data.js`) records `BROWSER.BIN`'s hash, which `scripts/reproduce-release.sh` checks.
- **The web patcher** moves to this repository's GitHub Pages, published by a manual workflow
  (`.github/workflows/pages.yml`) once the owner turns Pages on.
- **The flash gate** (`scripts/flash-gate.sh`) now also builds the fork, when the SH cross compiler is there, and
  runs it with the fork's own sessions; `version-screen` checks `3.00`.
- **Docs:** the sample browser in `firmware/docs/USER_GUIDE.md`, `INSTALL.md` (step 4, the browser's file),
  `TROUBLESHOOTING.md`, `STATUS.md`, the web page, both READMEs and `firmware/CHANGELOG.md` (v3.00). Output
  SHA-256 `49642c1c…`, `BROWSER.BIN` `e2db8683…`.
- **Hardware (2026-12-11):** the owner loaded files on the SP-404A following [the hardware test](hardware-test-3.00.md)
  and reported that everything works. Then v3.00 was tagged and released on GitHub with `BROWSER.BIN`.

**B5: Preview.** Playing a library file from the browser, as decided above.
*Done when* scripted sessions hear the file's audio from a preview (`expect_plays`), stop it each of the three
ways, and the gate passes. Then a second release, as in B4.
*Status: done.* In `browser.c` (`BROWSER.BIN` 6,972 of 16 KB); the update file is unchanged.
Sessions in `firmware/tests/scripts/`: `browser-previews-a-file` (exactly as a pad plays it; no pad changes),
`browser-preview-stops` (its pad, another file's pad, CANCEL, a load; REC keeps it) and `browser-preview-formats`.
The gate passes on builds A and B with them, and on Roland's 1.07. Works on the SP-404A (the 3.00 hardware test).
- **Decisions with the owner (2026-12-11):** preview plays every file the browser lists, converted as it plays by
  our own code (linear interpolation to 44.1 kHz, the top 16 bits); another file's pad plays that file instead;
  REC keeps it playing while the destination is chosen, and the load stops it; it is dry, without effects. It
  ships in 3.00, which wasn't released yet: only `BROWSER.BIN` changes.
- **How it plays.** Not through a voice: the audio interrupt's mixer pointer runs the browser's hook while a
  preview plays, which calls Roland's mixer and adds the file's frames to the first bus. The tick reads the file
  into a 370 ms ring. Details in [`docs/firmware/preview.md`](../firmware/preview.md).
- **Scripts.** Sounds now take `rate`, `bits` and `aiff`, and `expect_sound` checks how long something played,
  for files `expect_plays` can't compare exactly. `browser-lists-the-library`'s `bd 2.aif` became a real AIFF:
  preview showed `UnS` for the WAV it held.
- **On the SP-404A (2026-12-11):** the owner's hardware test passed: the preview is dry with an effect on, and
  the card keeps up with a large file while pads play.

## Exit criteria

- [x] A file in `/LIBRARY/<folder>/` can be loaded onto any pad from the panel alone, in the emulator and on the
  SP-404A.
- [x] Preview plays a library file without changing any pad, in the emulator and on the SP-404A.
- [x] Every browser behaviour above has a scripted session, and the flash gate runs them all.
- [x] The owner's guide describes the browser.

## Risks

- **Preview may need deep changes.** The voice engine may only stream from pads. Then preview needs a hidden pad
  or a new streaming path. This is why it comes last.
- **Code space.** v2.30 already fills caves in the image. If the browser does not fit, we need a new place for
  code, which is a bigger change to the patcher.
- **Card writes are not atomic.** A power cut during a load can leave the pad half-written, as with the stock
  import. We match the stock behaviour (the blinking dot) and do not try to do better in this milestone.
- **Roland's licence.** As in milestone 1: never commit Roland's code or anything derived from it. Research
  notes give addresses and behaviour in our own words.
