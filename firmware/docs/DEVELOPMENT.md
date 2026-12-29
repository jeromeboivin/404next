# Development

## How it works

The SP-404SX runs a Renesas SH-2A (big-endian). Roland's update file `sp404sx_up.bin` is an LZSS-compressed
program image (757,748 bytes, loaded at `0x0C080000`) with a 16-bit checksum and a version tag; the
SP-404SX's own updater copies it to flash. 404Next (EXTRAfirmware v2.42 and our changes) adds code to that image and hooks a few places:

| Area | What |
|---|---|
| `0x0C080400`–`0x0C0807FF` | Free 1 KB above vector 255: entry stubs, TIME/BPM page UI |
| `0x0C089EF4`–`0x0C08A35F` | Roland's hidden PAD_INFO debug dump (reclaimed): resampler and fill wrapper |
| `0x0C0EB5A0`, `0x0C0A9558` | Two unreferenced Roland routines: persistence code; ratio table and file path |
| Factory test pages | Test mode disabled at boot; methods of CPageTestDevice / Midi / LED reused for varispeed, methods of most other test pages (and the helper block after the CPageTestSw constructor) for chromatic mode, mute groups and pan (runs of a page's methods, and helper functions called only by them); each slot pointed at its page's `return 0` method |
| CPageSmplEdit (TIME/BPM page) | Event and display hooks; light and refresh mode ranges include the CTRL 3 view |
| 10 CSmplCharge vtables | `fill()` wrapped: asks Roland's fill for `ratio ×` the frames and resamples them (linear interpolation) |
| Version text (`0x0C0F1142`, `0x0C0F115A`, `0x0C0F116C`) | Version screen shows `3.20` |
| PAD_INFO load / 100 ms auto-save | Load and save `VARISPD.BIN` and `CHROMA.BIN` (and, through the tick below, `MUTEGRP.BIN` and `PAN.BIN`) alongside Roland's pad settings |
| Pad copy / exchange worker literals | Varispeed moves with the sample when Roland's copy / exchange succeeds |
| Play request literal, pad start / release pointers | Chromatic mode: keys (and empty pads) play the source pad at the key's pitch |
| CPagePlay event / enter / refresh slots | Chromatic mode: SHIFT + TIME/BPM gesture, `C.ON` on the play page |
| Note handler literal, MIDI gate literals | Chromatic MIDI channels; MIDI notes play and start resampling at `RDY` / `REC` |
| Pattern note event (`0x0C0BBC54`, one instruction) | Step pitch: byte 3 of a pattern's record goes with its note, and the hit's voice starts at that pitch |
| HOLD's GATE lookup literal | HOLD latches every key of a chromatic bank |
| TIME/BPM LED (`0x0C0CBF12`) | TIME/BPM blinks in the chromatic menu |
| CPagePlay event / refresh stubs (retargeted) | Mute groups: SHIFT + MARK menu on the play page, MARK blinking |
| Pad start pointer (chromatic hook) | Mute groups: a pad starting stops the other pads of its group |
| CPageSmplEdit event stub (retargeted) | Pan: SHIFT + START/END/LEVEL menu (TIME/BPM page mode 10) |
| CPageSmplEdit enter / refresh slots (`0x0C12F404`, `0x0C12F42C`) | Pan: START/END/LEVEL blinks, TIME/BPM off in the pan menu |
| `fill()` wrapper stubs (retargeted) | Pan: the far channel turned down after varispeed (`pan_fill`); chromatic poly: then a `POL` note's own velocity (`pol_fill`: Roland keeps one velocity per pad, so `POL` notes start at 127) |
| Voice start literals (`0x0C0942A4`, `0x0C0945C0`, `0x0C09468C`) | Pan: a panned mono pad starts as a two-channel voice; chromatic poly: a fresh start of a `POL` source takes its note's pitch and key |
| 100 ms tick, copy / exchange stubs (retargeted) | `MUTEGRP.BIN` and `PAN.BIN` saved and following the sample |
| Factory test pages' vtable block (`0x0C12F6B0`–`0x0C1303BB`), CPageTestVer methods 2–3, CPageTestMidi methods 0–1 (`0x0C0CDD88`), dead helpers `0x0C0C01CC`, `0x0C0BDAA8`, `0x0C0BDC4C` | Chop mode: code, the slices' PAD_INFO entries |
| Forward feeders' card read literal (`0x0C091498`) | Chromatic poly: a `POL` source's voice seeks to its own next chunk before each read (its notes share the pad's file handle), or gets it from its bank's RAM cache |
| Block-fill drain's block maker literal (`0x0C09511C`) | Chromatic poly: after a `POL` note's block, the sample task's main loop leaves the drain (its epilogue `0x0C094E5E`, event 2048 raised again) so notes and releases get their turn |
| `play_pad` at `0x0C084974` / `0x0C0849E2` (called and jumped into, not patched) | Chromatic poly: a `POL` key starts its voice without stopping the source's other voices |
| CPageTestMidi methods 3–4, CPageTestExtract methods 1 and 3–4, dead helpers `0x0C0BDA98`, `0x0C0BD794`, `0x0C0BF7EC` | Chromatic poly: code space |
| Dead block `0x0C0BD85C`–`0x0C0BDA97` around 12 pool words live code still loads (kept byte for byte; `POOL_HOLES` in build.py) | Chromatic poly: code space |
| Factory test mode's flash tests `0x0C0EFA3C`–`0x0C0EFF3F` around 3 pool words the function before them loads (kept byte for byte; `POOL_HOLES`) | Chromatic poly: code space (the POL cache) |
| Factory test pages' helpers after chopw `0x0C0C02A8`–`0x0C0C042B` (with their pool; `POOL_HOLES`) | Chromatic poly: code space (reverse reads) |
| Reverse feeders' reverse read and seek literals (`0x0C092184`, `0x0C092440`, `0x0C09279C`; `0x0C092188`, `0x0C092794`) | Chromatic poly: a `POL` source's reverse note keeps its own file position and reads cached pieces from RAM |
| Roland's block-fill queue `0x0C094B3C` (called, not patched) | Chromatic poly: a `POL` key's voice start makes 2 blocks, the rest is queued |
| Roland's heap start word (`0x0C138F50`, raised by 4 KB) | RAM for the three chop slots, the speed and pan tables, the per-voice resampler and pan state (cleared on the first tick after the first page is shown; no pad starts before it) |
| Head buffer close's reset literal, delete's erase literals, MARK command literal, the PAD_INFO save's call to its table check | Chop mode: Roland kept off the hidden pads; our work run in Roland's sample task |
| FAT open's open-file lookup literal (`0x0C0D6D68`) | Chop mode: a slice may open its source's file while it is already open |
| Copy worker's file name literal (`0x0C087D68`) | Chop mode: COPY of a slice copies its source's file |
| Backup name filter's strcmp literal (`0x0C081138`), Backup Save / Load literals (`0x0C0C182C`, `0x0C0C121C`) | Backups: the settings files are part of Roland's backups; unsaved changes are written before a Save / Load. `BROWSER.BIN`, loaded for it, adds the sidechain and the drums (`browser/host.c`; it also points the literal `0x0C081410`, Save's call for the free space, at its own, in RAM only) |
| Pattern recorder's input and note-to-pad literals (`0x0C0B9D44`, `0x0C0B8E80`) | Patterns record chromatic notes as pitches and chop slices as slices |
| Pad light literals (`0x0C08452C`, `0x0C084D2C`), the pages' playing-pads literal (`0x0C090570`) | Chromatic mode: each key lights its own pad, not the source's |
| CPageReSmpling event slot (`0x0C12F28C`), CPagePtnSel event / MIDI / message slots (`0x0C12EFFC`, `0x0C12F004`, `0x0C12F00C`), "sampler idle" literals (`0x0C0B9D28`, `0x0C0B2948`) | Another pattern while resampling: PATTERN SELECT opens the pattern page; a pattern starts while the sampler runs. Unlike upstream's, the pattern plays on when the play page is entered (`chr_page_enter`) |
| `play_pad`'s sampler mode literal (`0x0C084A44`) | Chromatic poly while resampling: Roland's refusal of a pad that already has a voice is not applied to a `POL` note |
| EXT SOURCE handler's "source is resampling" literal (`0x0C0F1ABC`), CPageReSmpling refresh slot (`0x0C12F2A4`) | EXT SOURCE while resampling: its press is taken; its light drawn on the resampling page |
| Record start's reservation counts, the arm's sequencer stop, the note handler's standby drop, the resample page's final REC call and its "may this event sound?" method (`LIVE_RESAMPLE`) | Live resample (3.10): 12 voices, the pattern plays on and is heard, recording at the final REC; 16 halfwords in place, no code |

`src/tools/build.py` documents every patch site; `docs/DEV_NOTES.md` has the reverse-engineering log.

## Patch sites

One row per patch site, generated from `HOOKS` in `src/tools/build.py` (`python3 src/tools/build.py --sites`; don't edit by hand).
The areas our code takes are `AREAS` there.

<!-- patch sites: begin (build.py --sites) -->
| Site | Kind | Address | Stock | Becomes | Feature | Before the card update check |
|---|---|---|---|---|---|---|
| PAD_INFO load | literal | `0x0c093d78` | `0x0c08a68c` | `load_stub` | core | task not traced; load_stub stores one byte (vari_need_load = 2), then Roland's load |
| 100 ms tick | literal | `0x0c0ef4e8` | `0x0c08a700` | `tick_stub` | core | tick task, not gated: chop_tick returns at once until the first page is shown (a compare and a byte store before) |
| debug dump callers | literal | `0x0c0cfe48`, `0x0c0c26fc` | `0x0c089ef4` | `dump_ok` | core | UI task (page methods): started by the start task only after the update check (event 0x8000); `return 1` |
| TIME/BPM page event | slot | `0x0c12f414` | `0x0c0cc078` | `ev_stub` | vari | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| TIME/BPM page display | code | `0x0c0cb5d4` | `4f22 2fa6 2f96 6a43 2f86 e407` | `disp_stub` | vari | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| fill (forward) | slot | `0x0c0f5f44`, `0x0c0f5fd0`, `0x0c0f60b0`, `0x0c0f6190`, `0x0c0f6270` | `0x0c0914b8` | `fill_fwd` | vari | sample task: waits for the start task's event 0x8000, after the update check |
| fill (reverse) | slot | `0x0c0f6040`, `0x0c0f6120`, `0x0c0f6200`, `0x0c0f62e0`, `0x0c0f64c0` | `0x0c0921fc` | `fill_rev` | vari | sample task: waits for the start task's event 0x8000, after the update check |
| PAD_INFO save literal 1 | move | `0x0c089e80` | `0xd3ae` | `0xd306` | core | not a hook: Roland's own constant, moved out of the reclaimed dump |
| PAD_INFO save literal 2 | move | `0x0c089e82` | `0xd4af` | `0xd407` | core | not a hook: Roland's own constant, moved out of the reclaimed dump |
| test mode gate | insn | `0x0c0d1852` | `6483 6303 2338 890a` | `0xe300` | core | the UI start's gate, after its wait for event 0x8000: a constant instead of a register |
| version text (ones) | insn | `0x0c0f1142` | `0x7030` | `0x7029` | core | digits of a text: no code of ours runs |
| version text (tens) | insn | `0x0c0f115a` | `0x7030` | `0x7032` | core | digits of a text: no code of ours runs |
| version text (hundreds) | insn | `0x0c0f116c` | `0x7030` | `0x7032` | core | digits of a text: no code of ours runs |
| heap start | word | `0x0c138f50` | `0x0ce33c54` | `0x0ce63c54` | core | read by the allocator's first call; the 4 KB below it are ours and cleared only by the tick past the UI guard |
| TIME/BPM LED range | insn | `0x0c0cbf0c` | `e406 3346 8b09` | `0xe407` | vari | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| TIME/BPM refresh range | insn | `0x0c0cc0e6` | `5381 e402 73fb 3346 890e` | `0xe403` | vari | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| pad copy worker | literal | `0x0c088bf8` | `0x0c087a64` | `xcopy_stub` | vari | file task, on a copy the UI starts |
| pad exchange worker | literal | `0x0c088cb4` | `0x0c087dec` | `xexch_stub` | vari | file task, on an exchange the UI starts |
| play request | literal | `0x0c08948c` | `0x0c093d28` | `req_stub` | chroma | task not traced; note handler; chromatic tables are 0 until loaded (no bank on) |
| pad start | literal | `0x0c093f44` | `0x0c084974` | `play_stub` | chroma | chr_play starts no voice before chr_st.ram (set by the first tick past the UI guard) |
| pad release | literal | `0x0c093f38` | `0x0c084b48` | `rel_stub` | chroma | task not traced; a release finds no key sounding before the first note |
| play page event | slot | `0x0c12e060` | `0x0c0c5384` | `pev_stub` | chroma | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| note handler | literal | `0x0c08f778` | `0x0c089330` | `note_stub` | chroma | task not traced; event loop's note handler; chromatic tables are 0 until loaded |
| MIDI gate (receiver) | literal | `0x0c0f2784` | `0x0c08fd70` | `gate_stub` | chroma | task not traced; reads tables, then Roland's gate |
| MIDI gate (note handlers) | literal | `0x0c089480` | `0x0c08fd70` | `gate2_stub` | chroma | task not traced; reads tables, then Roland's gate |
| HOLD GATE lookup | literal | `0x0c0f1dd4` | `0x0c082b34` | `hold_stub` | chroma | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| HOLD release-all GATE lookup | literal | `0x0c0f1fec` | `0x0c082b34` | `hold_stub` | chroma | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| HOLD release-all playing pads | literal | `0x0c0f1fe0` | `0x0c085074` | `chr_playmask` | chroma | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| TIME/BPM LED blink | insn | `0x0c0cbf12` | `e500 480b e415` | `0xe502` | chroma | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| pattern note event (1) | insn | `0x0c0bbc54` | `3f31 0003 0300 00ff a006 0009 0300 00ff` | `0x3381` | chroma | an instruction for one of the same kind: no code of ours runs |
| pattern note event (2) | insn | `0x0c0bbc56` | `3f31 0003 0300 00ff a006 0009 0300 00ff` | `0x8003` | chroma | an instruction for one of the same kind: no code of ours runs |
| play page enter | slot | `0x0c12e050` | `0x0c0c5250` | `pen_stub` | chroma | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| play page refresh | slot | `0x0c12e078` | `0x0c0c53f4` | `pref_stub` | chroma | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| TIME/BPM page enter | slot | `0x0c12f404` | `0x0c0cbf58` | `pan_enter_stub` | pan | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| TIME/BPM page refresh | slot | `0x0c12f42c` | `0x0c0cc0d8` | `pan_refresh_stub` | pan | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| voice start | literal | `0x0c0942a4`, `0x0c0945c0`, `0x0c09468c` | `0x0c0963ac` | `vstart_stub` | pan | sample task: waits for the start task's event 0x8000, after the update check |
| forward card read | literal | `0x0c091498` | `0x0c0d2a80` | `rd_stub` | poly | sample task: waits for the start task's event 0x8000, after the update check |
| block maker | literal | `0x0c09511c` | `0x0c096f2c` | `fill_stub` | poly | sample task: waits for the start task's event 0x8000, after the update check |
| reverse read | literal | `0x0c092184`, `0x0c092440`, `0x0c09279c` | `0x0c0d2ad8` | `rvio_stub` | poly | sample task: waits for the start task's event 0x8000, after the update check |
| reverse seek | literal | `0x0c092188`, `0x0c092794` | `0x0c0d2dd4` | `rvio_stub` | poly | sample task: waits for the start task's event 0x8000, after the update check |
| head buffer close: entry reset | literal | `0x0c08aae0` | `0x0c089bfc` | `reset_stub` | chop | sample task: waits for the start task's event 0x8000, after the update check |
| delete: erase | literal | `0x0c088c58`, `0x0c08917c` | `0x0c0954a0` | `erase_stub` | chop | sample task: waits for the start task's event 0x8000, after the update check |
| MARK command handler | literal | `0x0c08f78c` | `0x0c088d78` | `cmd_stub` | chop | sample task: waits for the start task's event 0x8000, after the update check |
| PAD_INFO save: table check | bsr | `0x0c089e1a` | `bf13 0009` | `reval_stub` | chop | task not traced; PAD_INFO save; chop_repoint does nothing while no slot is ready (chop_st: 0 in the image) |
| FAT open: open-file lookup | literal | `0x0c0d6d68` | `0x0c0db59c` | `isopen_stub` | chop | may run before it (any file open; the updater's not ruled out): Roland's answer unless chop_st.guard, which is 0 in the image and set only in the sample task |
| copy worker: file name | literal | `0x0c087d68` | `0x0c0953fc` | `path_stub` | chop | file task, on a copy the UI starts |
| backup name filter: strcmp | literal | `0x0c081138` | `0x0c0f2f4c` | `bk_stub` | backup | UI task (page methods): started by the start task only after the update check (event 0x8000); the backup page (Save's file list, Load's space check) |
| Backup Save | literal | `0x0c0c182c` | `0x0c08135c` | `bks_stub` | backup | UI task (page methods): started by the start task only after the update check (event 0x8000); the backup page, with the tick loop off |
| Backup Load | literal | `0x0c0c121c` | `0x0c0821dc` | `bkl_stub` | backup | UI task (page methods): started by the start task only after the update check (event 0x8000); the backup page, with the tick loop off |
| pattern recorder: input | literal | `0x0c0b9d44` | `0x0c0b9248` | `ptnrec_stub` | chroma | task not traced; only while a pattern is recorded; chromatic tables are 0 until loaded (the event untouched) |
| pad light | literal | `0x0c08452c`, `0x0c084d2c` | `0x0c095348` | `padled_stub` | chroma | task not traced; a pad starting or stopped; chromatic tables are 0 until loaded (Roland's call as it is) |
| pad lights: playing pads of the bank shown | literal | `0x0c090570` | `0x0c085220` | `ledmask_stub` | chroma | UI task (page methods): started by the start task only after the update check (event 0x8000); chromatic tables are 0 until loaded (Roland's mask as it is) |
| pattern recorder: note to pad | literal | `0x0c0b8e80` | `0x0c0f1610` | `ptnmap_stub` | chroma | task not traced; only while a pattern is recorded; chromatic tables are 0 until loaded (Roland's answer) |
| resampling page event | slot | `0x0c12f28c` | `0x0c0caf40` | `rsmev_stub` | resmp | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| pattern page event | slot | `0x0c12effc` | `0x0c0c9c9c` | `ptnev_stub` | resmp | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| pattern page MIDI start / stop | slot | `0x0c12f004` | `0x0c0c9cd0` | `ptnmidi_stub` | resmp | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| pattern page message | slot | `0x0c12f00c` | `0x0c0c9d18` | `ptnmsg_stub` | resmp | UI task (page methods): started by the start task only after the update check (event 0x8000) |
| pattern start: sampler idle | literal | `0x0c0b9d28` | `0x0c08fd50` | `idleui_stub` | resmp | UI task (page methods): started by the start task only after the update check (event 0x8000); Roland's answer while chr_st.rsp is 0 |
| MIDI sync start / continue: sampler idle | literal | `0x0c0b2948` | `0x0c08fd50` | `idleseq_stub` | resmp | task not traced; reads one byte (0 in the image), then Roland's answer |
| play_pad: sampler mode (busy-pad refusal) | literal | `0x0c084a44` | `0x0c08f4f4` | `smpmode_stub` | chroma | sample task: waits for the start task's event 0x8000, after the update check; Roland's answer unless chr_play is starting a POL note (chr_st.polst, 0 in the image) |
| resampling page refresh (EXT SOURCE light) | slot | `0x0c12f2a4` | `0x0c0cb158` | `rsmref_stub` | resmp | UI task (page methods): started by the start task only after the update check (event 0x8000); Roland's refresh, then LED 61 from the input state (0x0C0F1A58), as the play page draws it |
| EXT SOURCE: refused while resampling | literal | `0x0c0f1abc` | `0x0c08fd60` | `extok_stub` | resmp | task not traced; a constant answer (0): no RAM read, nothing of ours called |
| EXT SOURCE: may the page shown play it | literal | `0x0c0f1ac0` | `0x0c0bdd28` | `rsp_extok` | resmp | task not traced; reads the page shown (no write), then Roland's answer |
| stop the pads of one kind (a pattern's stop) | literal | `0x0c088d70` | `0x0c083f3c` | `kstop_stub` | chroma | sample task: waits for the start task's event 0x8000, after the update check; chromatic tables are 0 until loaded (no POL source: Roland's stop as it is) |
| pattern erase: held pad to note | literal | `0x0c0b9d24` | `0x0c0f1658` | `ptnera_stub` | chroma | UI task (page methods): started by the start task only after the update check (event 0x8000); the pattern record page while erasing; chromatic tables are 0 until loaded (Roland's note) |
| pattern record page event (octave) | slot | `0x0c12ef40` | `0x0c0c9064` | `rec_stub` | chroma | UI task (page methods): started by the start task only after the update check (event 0x8000); Roland's method unless the bank shown is chromatic |
| pattern record page refresh (octave) | slot | `0x0c12ef58` | `0x0c0c91c4` | `recref_stub` | chroma | UI task (page methods): started by the start task only after the update check (event 0x8000); Roland's refresh, then the octave while it is open |
| pattern record page message (octave) | slot | `0x0c12ef50` | `0x0c0c90e0` | `recmsg_stub` | chroma | UI task (page methods): started by the start task only after the update check (event 0x8000); Roland's method, but not its redraw at a step while the octave is open |
<!-- patch sites: end -->

## Layout

```
Dockerfile                    Linux build environment (SH cross compiler, Python, Node)
patch.py                      user patcher (Python, no packages)
docs/index.html               web patcher (GitHub Pages)
docs/patcher-core.js          patch logic shared by the page and the Node check
docs/patch-data.js            release patch data (generated), with the hash of BROWSER.BIN
src/firmware/                 extra.c (the one C file compiled: includes the rest in order), roland.h (Roland's
                              addresses and ids), stubs.S (entry stubs), gen_ratio.py (knob table)
src/firmware/core/            tick.c, store.c (the settings table: files, load, save, copy / exchange), voice.c, audio.c (fills, resampler, pan gain),
                              pages.c (hooked page entries), ui.c
src/firmware/feat/            vari, chroma, poly, mute, pan, chop, backup, resmp, diag (.c; their state in .h)
src/firmware/ext.c, ext.h     our loader: SHIFT + SUB PAD loads /404NEXT/BROWSER.BIN from the card
src/firmware/browser/         the menu, the plugins' host and the sample browser (BROWSER.BIN)
src/firmware/sidechain/, steps/, drums/, render/, generator/, convert/   the plugins (.PLG), with plugin.h and plugin.ld
src/firmware/probe/           the pattern render's measuring build (`build.py --probe`), never a release
src/firmware/robot/           the test robot, which works the panel by itself (`build.py --robot`), never a release
build/                        build products: link.ld (from build.py's AREAS / PLACEMENT), objects, extra.elf, ratio.c, ...
src/tools/build.py            builds sp404sx_up.bin from the official file and src/firmware, with safety checks
src/tools/sp404fw.py          update container: unpack, pack, minimal-change repack (splice)
src/tools/make_patch_data.py  writes docs/patch-data.js from a build
src/tools/check_web_patch.js  runs the web patcher's code in Node and compares results
src/tools/check_web_page.js   optional browser test of the page (Playwright)
src/tools/sh.py, deadcode.py  research tools (disassembly, unreferenced-code finder; need capstone)
src/tools/deadclosure.py      research: Roland code left with no reference by our areas, transitively (on a built file)
src/tools/deaddata.py         research: read-only data that only reclaimed code pointed to (on the official file)
src/tools/diag.py             decodes DIAG.BIN, the diagnostics build's recorder file
src/tools/ptndump.py          lists the notes of a pattern file (PTNnnnnn.BIN), chromatic notes and slices included
src/tools/baseline.json       the last build confirmed on hardware: fixed items' addresses, patch sites, audio bytes
src/tools/same.sh             restructure check: rebuilds and compares with the recorded hashes ("same" or a list;
                              "unconfirmed" while a build has no confirmed baseline)
src/tests/                    host tests for the C code and the release tools (run_tests.sh)
official/                     put Roland's sp404sx_up.bin here (gitignored)
```

## Setup (PyCharm or any editor)

- Python 3.8+ interpreter, no packages needed except `capstone` for the research tools (`pip install capstone`).
- Mark `src/tools` as a Sources Root (the scripts import `sp404fw` from there).
- Put Roland's official `sp404sx_up.bin` in `official/` (gitignored).
- The host tests need a C compiler (gcc/clang); the build needs an SH cross compiler. The packaged one is
  Linux-only: use Linux, WSL on Windows, or the `Dockerfile` on macOS/Windows. On macOS you can also build
  GCC and binutils for `sh4-linux-gnu` from source and put their `bin` directory on `PATH` (recent releases
  were built that way).

## Building

Needs Python 3.8+ and an SH cross toolchain. On Ubuntu 24.04 (or inside the `Dockerfile` image):

```
sudo apt install gcc-sh4-linux-gnu binutils-sh4-linux-gnu
python3 src/tools/build.py official/sp404sx_up.bin -o out/sp404sx_up.bin
```

The code is compiled for SH-4 without FPU (`-m4-nofpu -mb -Os`, plus the size flags `SIZE_FLAGS` in build.py for
everything but the audio path), and every generated instruction is checked
against an SH-2A allow-list. Release v2.00 was built with GCC 13.3.0 (Ubuntu 13.3.0-6ubuntu2~24.04), v2.10, v2.11, v2.12, v2.20, v2.30, v2.40, v2.41 and v2.42 with GCC 13.3.0 /
binutils 2.42 built from source on macOS, 404Next v3.00, v3.10 and v3.20 with the same versions
(they rebuild v2.00 byte-identical); another
compiler version can produce a different (but equally valid) file, so the release is defined by the patch
data and its SHA-256, not by rebuilding.

`build.py` refuses anything but the official 1.07 file (MD5 `96a4e2622738acd48cbbbfc667ebcfe5`) and checks,
before writing:
- each patch site holds the expected stock bytes;
- nothing in Roland's code branches into, points into or loads constants from the reused areas;
- every changed byte lies inside a planned patch area;
- the file re-decodes to the new image and its checksum and tag are valid.

The packer keeps Roland's compressed stream and rewrites only the tokens that touch changed bytes, so the
file differs from Roland's as little as possible.

Placement: `PLACEMENT` in build.py is the committed layout (per output section: its piece, and the functions and
sections in it, in order). The build compiles first; then the placement packer (`pack()`) fits the layout to the
objects: it makes the moves listed in `REQUESTS` (function: piece), places what `PLACEMENT` doesn't name (the recorder
in `DIAG=1` builds), lets a piece that overflows give up its smallest movable function, and puts what has no home
into the fullest piece that takes it; then it links. Never moved: the stub and data sections, the audio path, the
function Roland calls through a patched literal and the functions that can run before the card update check
(`PIN_AUDIO`, `chr_playmask`, `EARLY`). In the default build they and every stub section keep their addresses in the
last build confirmed on hardware (`src/tools/baseline.json`, written from N1): an anchor (`. = offset;`) before each puts
it there, so what precedes it may shrink (a gap, which the build reports) or must give up a function. A read-only data
piece only takes `UI_CODE`, and only by `REQUESTS`; data may go into a code section (the instruction check skips it).
The build prints every move, the free space and the gaps, checks that the packer's layout is the linker's, and checks
the default build's pinned functions, patch sites and audio functions' bytes against the baseline. A function
`PLACEMENT` names but no object has stops the build.

Settings (core/store.c): one row per file in `st_rows` (path, table, unsaved-change timer, magic, size, per-pad
stride, range). `st_file` reads and checks or writes a row's file, `st_tick` loads every row after Roland's PAD_INFO
load and writes each row 1 s after its table changed, `st_xop` moves the per-pad rows' values on copy / exchange.
`src/tests/test_store.c` checks the files written, byte for byte and tick for tick, against `store_expected.txt`.

Diagnostics build (test builds only, never a release): `DIAG=1 python3 src/tools/build.py official/sp404sx_up.bin -o
out/diag/sp404sx_up.bin` adds a recorder that writes `/ROLAND/SP-404SX/DIAG.BIN` (queue depth, voices, rare paths, in
intervals between silences); `python3 src/tools/diag.py DIAG.BIN [--csv]` decodes it. See "Diagnostics" in
`docs/DEV_NOTES.md`. **It doesn't fit in 3.10:** the packer finds no place for it, 624 bytes short at least (DEV_NOTES, "3.10's release").

## Plugins

The features loaded from the card are plugins behind one host (`../../docs/adr/0009-plugins-on-the-card.md`). To add one: write
`src/firmware/<name>/<name>.c` with `PLUGIN(...)` from `plugin.h`, give it a place in `PLUGINS` in `src/tools/build.py`
and the same in `slots` in `browser/host.c`, a `PG_` page, and its place and name in the menu (`m_order` and
`m_name` in `browser/host.c`). The build checks the two lists of places agree. Only the drums
use floating point, through `dr_fp` in `drums/drums.c`: read the comment there first.

`../scripts/play-firmware.sh` builds everything and opens it in the emulator's window.

## Tests

```
sh src/tests/run_tests.sh                                            # host tests (gcc; ASan/UBSan)
node src/tools/check_web_patch.js official/sp404sx_up.bin out/sp404sx_up.bin  # web patcher vs build
python3 patch.py official/sp404sx_up.bin -o /tmp/p/sp404sx_up.bin && cmp /tmp/p/sp404sx_up.bin out/sp404sx_up.bin
```

The host tests compile `extra.c` for the PC with Roland's functions replaced by mocks:
`test_resampler` (bit-exact against a reference), `test_stress` (randomized, sanitizers), `test_chroma` (chromatic mode), `test_persist`
(`VARISPD.BIN` cases), `test_ui` (TIME/BPM page logic), `test_stream` (card streaming at high speeds),
`test_mute` (mute group menu, choke, `MUTEGRP.BIN`), `test_pan` (pan menu, LEDs, `PAN.BIN`,
stereo and mono pan sound, glide), `test_chop` (chop menu, REC confirmation, slices, `CHOP.BIN`, the FAT and
copy hooks, the `POL` cache), `test_poly` (`POL` banks against a model of Roland's voice slots: chords, ownership,
velocity, resampling), `test_boot` (power-on: nothing reads the uncleared heap RAM before the first tick past the UI guard), `test_backup`, `test_resmp` (patterns
and EXT SOURCE while resampling), `test_sidechain`, `test_steps` (step entry), `test_drums` and the `test_drums_*.py` (the drums:
sequencer, voices, the exchange with a PO-32), `test_store` (the settings files, byte for byte), `test_diag` (the diagnostics
recorder, with `diag.py`'s report) and `test_release_py.py` (the release tools).

## Releasing

1. Build: `python3 src/tools/build.py official/sp404sx_up.bin -o out/sp404sx_up.bin`. It also writes the
   card's files, `out/BROWSER.BIN` and the plugins `out/*.PLG`. Copy the generator's two models, `GENDRUMS.MDL` and `GENPATS.MDL`, next to them:
   they are trained, not built (`src/tools/make_models.py`), and only the releases have them.
2. Run the flash gate (`sh ../scripts/flash-gate.sh`), then test the file on hardware (3.10's kit:
   [`docs/plans/hardware-test-3.10.md`](../../docs/plans/hardware-test-3.10.md); the generator's:
   [`docs/plans/hardware-test-generator.md`](../../docs/plans/hardware-test-generator.md)).
3. Set `RELEASE` in `src/tools/make_patch_data.py`, then
   `python3 src/tools/make_patch_data.py official/sp404sx_up.bin out/sp404sx_up.bin` (it records
   the card's files' hashes; set the new version in build.py's `VERSION_TEXT` and the version site in
   `baseline.json` before the build); `../scripts/reproduce-release.sh` checks all the files against the data. With Node
   installed it also runs `check_web_patch.js` against the build, and with Playwright `check_web_page.js`.
4. Run the host tests above (`reproduce-release.sh` already compares `patch.py` and, with Node, the web patcher
   with the build).
5. Update `CHANGELOG.md`, the version and SHA-256 in `README.md` and `docs/INSTALL.md`, `docs/STATUS.md`, the
   manual's pictures (`../scripts/manual-screenshots.sh`), and the version shown in `docs/USER_GUIDE.md`, `docs/TROUBLESHOOTING.md`, `docs/index.html`, the version-text
   row above and `.github/ISSUE_TEMPLATE/bug_report.md` (`git grep` the previous version).
6. Commit and tag (`git tag -a vX.YZ`), then make a GitHub release for the tag with `BROWSER.BIN`, the `.PLG` and the `.MDL` files attached (they are
   only this project's code and models; never attach `sp404sx_up.bin`).

Never commit `sp404sx_up.bin` files (stock or built): they are Roland's code. `.gitignore` excludes them.

## GitHub Pages

Planned at <https://jeromeboivin.github.io/404next/> (upstream's page, which makes upstream's releases, is
<https://good-scoop-labs.github.io/sp-404sx-extrafirmware/>).

Settings → Pages → Source: *GitHub Actions*; then run the *Web patcher* workflow
(`.github/workflows/pages.yml`) from the Actions tab: it publishes `firmware/docs`. The page links back to
the repository automatically when served from `<user>.github.io/<repo>/`.
