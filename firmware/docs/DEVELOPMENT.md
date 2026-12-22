# Development

## How it works

The SP-404SX runs a Renesas SH-2A (big-endian). Roland's update file `sp404sx_up.bin` is an LZSS-compressed
program image (757,748 bytes, loaded at `0x0C080000`) with a 16-bit checksum and a version tag; the
SP-404SX's own updater copies it to flash. EXTRAfirmware adds code to that image and hooks a few places:

| Area | What |
|---|---|
| `0x0C080400`–`0x0C0807FF` | Free 1 KB above vector 255: entry stubs, TIME/BPM page UI, RAM (per-pad speeds, per-voice resampler state) |
| `0x0C089EF4`–`0x0C08A35F` | Roland's hidden PAD_INFO debug dump (reclaimed): resampler and fill wrapper |
| `0x0C0EB5A0`, `0x0C0A9558` | Two unreferenced Roland routines: persistence code; ratio table and file path |
| Factory test pages | Test mode disabled at boot; methods of CPageTestDevice / Midi / LED reused for varispeed, methods of most other test pages (and the helper block after the CPageTestSw constructor) for chromatic mode, mute groups and pan (runs of a page's methods, and helper functions called only by them); each slot pointed at its page's `return 0` method |
| CPageSmplEdit (TIME/BPM page) | Event and display hooks; light and refresh mode ranges include the CTRL 3 view |
| 10 CSmplCharge vtables | `fill()` wrapped: asks Roland's fill for `ratio ×` the frames and resamples them (linear interpolation) |
| Version text (`0x0C0F1142`, `0x0C0F115A`, `0x0C0F116C`) | Version screen shows `2.30` |
| PAD_INFO load / 100 ms auto-save | Load and save `VARISPD.BIN` and `CHROMA.BIN` (and, through the tick below, `MUTEGRP.BIN` and `PAN.BIN`) alongside Roland's pad settings |
| Pad copy / exchange worker literals | Varispeed moves with the sample when Roland's copy / exchange succeeds |
| Play request literal, pad start / release pointers | Chromatic mode: keys (and empty pads) play the source pad at the key's pitch |
| CPagePlay event / enter / refresh slots | Chromatic mode: SHIFT + TIME/BPM gesture, `C.ON` on the play page |
| Note handler literal, MIDI gate literals | Chromatic MIDI channels; MIDI notes play and start resampling at `RDY` / `REC` |
| HOLD's GATE lookup literal | HOLD latches every key of a chromatic bank |
| TIME/BPM LED (`0x0C0CBF12`) | TIME/BPM blinks in the chromatic menu |
| CPagePlay event / refresh stubs (retargeted) | Mute groups: SHIFT + MARK menu on the play page, MARK blinking |
| Pad start pointer (chromatic hook) | Mute groups: a pad starting stops the other pads of its group |
| CPageSmplEdit event stub (retargeted) | Pan: SHIFT + START/END/LEVEL menu (TIME/BPM page mode 10) |
| CPageSmplEdit enter / refresh slots (`0x0C12F404`, `0x0C12F42C`) | Pan: START/END/LEVEL blinks, TIME/BPM off in the pan menu |
| `fill()` wrapper stubs (retargeted) | Pan: the far channel turned down after varispeed (`pan_fill`) |
| Voice start literals (`0x0C0942A4`, `0x0C0945C0`, `0x0C09468C`) | Pan: a panned mono pad starts as a two-channel voice |
| 100 ms tick, copy / exchange stubs (retargeted) | `MUTEGRP.BIN` and `PAN.BIN` saved and following the sample |
| Factory test pages' vtable block (`0x0C12F6B0`–`0x0C1303BB`), CPageTestVer methods 2–3, CPageTestMidi methods 0–1 (`0x0C0CDD88`), dead helpers `0x0C0C01CC`, `0x0C0BDAA8`, `0x0C0BDC4C` | Chop mode: code, the slices' PAD_INFO entries |
| Roland's heap start word (`0x0C138F50`, raised by 4 KB) | Chop mode and pan glide: RAM for the three chop slots and the per-voice pan state |
| Head buffer close's reset literal, delete's erase literals, MARK command literal, the PAD_INFO save's call to its table check | Chop mode: Roland kept off the hidden pads; our work run in Roland's sample task |
| FAT open's open-file lookup literal (`0x0C0D6D68`) | Chop mode: a slice may open its source's file while it is already open |
| Copy worker's file name literal (`0x0C087D68`) | Chop mode: COPY of a slice copies its source's file |
| Record start's reservation counts, the arm's sequencer stop, the note handler's standby drop, the resample page's final REC call and its "may this event sound?" method (`LIVE_RESAMPLE`) | Live resample (3.01): 12 voices, the pattern plays on and is heard, recording at the final REC; 16 halfwords in place, no code |

`src/tools/build.py` documents every patch site; `docs/DEV_NOTES.md` has the reverse-engineering log.

## Layout

```
Dockerfile                    Linux build environment (SH cross compiler, Python, Node)
patch.py                      user patcher (Python, no packages)
docs/index.html               web patcher (GitHub Pages)
docs/patcher-core.js          patch logic shared by the page and the Node check
docs/patch-data.js            release patch data (generated), with the hash of BROWSER.BIN
src/firmware/                 vari.c and chop.c (C), stubs.S (entry stubs), link.ld, gen_ratio.py (knob table)
src/tools/build.py            builds sp404sx_up.bin from the official file and src/firmware, with safety checks
src/tools/sp404fw.py          update container: unpack, pack, minimal-change repack (splice)
src/tools/make_patch_data.py  writes docs/patch-data.js from a build
src/tools/check_web_patch.js  runs the web patcher's code in Node and compares results
src/tools/check_web_page.js   optional browser test of the page (Playwright)
src/tools/sh.py, deadcode.py  research tools (disassembly, unreferenced-code finder; need capstone)
src/tests/                    host tests for the C code (run_tests.sh)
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

The default build is the release (chop mode stage B, the full feature). `CHOP_STAGE=A python3 src/tools/build.py ...`
builds stage A (the chop menu only, none of its hooks); it is for development only, never for a release. See
"Chop mode" in `docs/DEV_NOTES.md`.

The code is compiled for SH-4 without FPU (`-m4-nofpu -mb -Os`), and every generated instruction is checked
against an SH-2A allow-list. Release v2.00 was built with GCC 13.3.0 (Ubuntu 13.3.0-6ubuntu2~24.04), v2.10, v2.11, v2.12, v2.20 and v2.30 with GCC 13.3.0 /
binutils 2.42 built from source on macOS, 404Next v3.00 with GCC 13.3.0 /
binutils 2.42 built from source on macOS (it rebuilds v2.00 byte-identical); another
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

The host tests compile `vari.c` for the PC with Roland's functions replaced by mocks:
`test_resampler` (bit-exact against a reference), `test_stress` (randomized, sanitizers), `test_chroma` (chromatic mode), `test_persist`
(`VARISPD.BIN` cases), `test_ui` (TIME/BPM page logic), `test_stream` (card streaming at high speeds),
`test_mute` (mute group menu, choke, `MUTEGRP.BIN`; also built as stage A), `test_pan` (pan menu, LEDs, `PAN.BIN`,
stereo and mono pan sound, glide) and `test_chop` (chop menu, REC confirmation, slices, `CHOP.BIN`, the FAT and
copy hooks).

## Releasing

1. Build: `python3 src/tools/build.py official/sp404sx_up.bin -o out/sp404sx_up.bin`. It also writes the
   card's files, `out/BROWSER.BIN` and the plugins `out/*.PLG`.
2. Run the flash gate (`sh ../scripts/flash-gate.sh`), then test the file on hardware.
3. Set `RELEASE` in `src/tools/make_patch_data.py`, then
   `python3 src/tools/make_patch_data.py official/sp404sx_up.bin out/sp404sx_up.bin` (it records
   the card's files' hashes); `../scripts/reproduce-release.sh` checks all the files against the data. With Node
   installed it also runs `check_web_patch.js` against the build, and with Playwright `check_web_page.js`.
4. Run the host tests above (`reproduce-release.sh` already compares `patch.py` and, with Node, the web patcher
   with the build).
5. Update `CHANGELOG.md`, the version and SHA-256 in `README.md` and `docs/INSTALL.md`, `docs/STATUS.md`, and
   the version shown in `docs/USER_GUIDE.md`, `docs/TROUBLESHOOTING.md`, `docs/index.html`, the version-text
   row above and `.github/ISSUE_TEMPLATE/bug_report.md` (`git grep` the previous version).
6. Commit and tag (`git tag -a vX.YZ`), then make a GitHub release for the tag with `BROWSER.BIN` and the `.PLG` files attached (they are
   only this project's code; never attach `sp404sx_up.bin`).

Never commit `sp404sx_up.bin` files (stock or built): they are Roland's code. `.gitignore` excludes them.

## GitHub Pages

Planned at <https://jeromeboivin.github.io/404next/> (upstream's page, which makes upstream's releases, is
<https://good-scoop-labs.github.io/sp-404sx-extrafirmware/>).

Settings → Pages → Source: *GitHub Actions*; then run the *Web patcher* workflow
(`.github/workflows/pages.yml`) from the Actions tab: it publishes `firmware/docs`. The page links back to
the repository automatically when served from `<user>.github.io/<repo>/`.
