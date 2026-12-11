# About this fork

This directory is a hard fork of **SP-404SX/A EXTRAfirmware** (MIT, see `LICENSE` here):

- Upstream: https://github.com/good-scoop-labs/sp-404sx-extrafirmware
- Imported from commit `b486e781c4c7403ef9c265552bf87dae47cc40f4` (2026-11-16), release v2.30, unchanged
- Released under our own name, **404Next**, from v3.00 (the sample browser); we use upstream's name only to credit it
- We do not track upstream after this point (see `../docs/adr/0001-fork-extrafirmware-instead-of-rust-replacement.md`)

Everything in this directory except this file is upstream's work as of that commit. Our own changes are
recorded in this repository's git history.

Roland's `sp404sx_up.bin` is not included. Place it in `official/` (here or at the repository root) and
pass its path to the tools.
