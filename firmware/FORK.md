# About this fork

This directory is a hard fork of **SP-404SX/A EXTRAfirmware** (MIT, see `LICENSE` here):

- Upstream: https://github.com/good-scoop-labs/sp-404sx-extrafirmware
- Base: commit `7da413f00bdcb88ed97c1a53965b065ff4ffc741` (2026-12-21), release v2.41, for 404Next 3.10 and 3.20. Imported
  unchanged in one commit of this repository's history ("Import EXTRAfirmware v2.41, unchanged"), our changes after it
- Before that: commit `b486e781c4c7403ef9c265552bf87dae47cc40f4` (2026-11-16), release v2.30, for 404Next 3.00
- Released under our own name, **404Next**, from v3.00 (the sample browser); we use upstream's name only to credit it
- We do not track upstream: the move to v2.41 was made once (see
  `../docs/adr/0001-fork-extrafirmware-instead-of-rust-replacement.md` and
  `../docs/adr/0010-move-our-base-to-extrafirmware-2.41.md`)

## What is whose

**Upstream's:** varispeed, chromatic mode with its chords, mute groups, chop mode, pan, chromatic notes and slices in
patterns, the settings in backups, EXT SOURCE and changing patterns while resampling, the build and its checks, the
patchers, the host tests, and the reverse-engineering notes behind them.

**Ours:**

- `src/firmware/ext.c`, `ext.h`: the loader for the files on the card
- `src/firmware/browser/`, `sidechain/`, `steps/`, `drums/`, `render/`, `generator/`, `convert/`, `plugin.h`, `plugin.ld`: the menu, the sample browser and the
  plugins; `drumtest/`, `probe/` and `robot/`: test builds
- Live resample: `LIVE_RESAMPLE` in `src/tools/build.py`, and in `src/firmware/feat/chroma.c` the pattern that plays on
  where upstream stops it; in `src/firmware/feat/resmp.c`, a pattern started with the recording without an armed wait,
  EXT SOURCE before the recording, and the effect buttons while resampling
- In `src/firmware/feat/chroma.c`, a key's release that finds its note on any page (`chr_release`), and MARK on a `POL` bank under
  held keys (`chr_owner`): both ended in a note that kept sounding
- The sidechain and the drums in backups (`browser/host.c`)
- The version text, the card files in the build and the patch data, our host tests, `tests/scripts/`, and our parts of
  the documents

This repository's git history has every change.

Roland's `sp404sx_up.bin` is not included. Place it in `official/` (here or at the repository root) and
pass its path to the tools.
