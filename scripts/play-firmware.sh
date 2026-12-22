#!/bin/sh
# Builds the firmware and opens it in the emulator's window (four0four-next-emu play), with the extension and its
# plugins on the card: the sample browser, the sidechain, step entry and the drums. FUNC + SUB PAD opens the menu:
# CTRL 1 chooses, REC enters, CANCEL comes back.
#
# usage: scripts/play-firmware.sh [folder] [options of `play`]
#   folder: what else goes on the card, as a computer would copy it (a LIBRARY folder of samples, say)
# The card is kept in out/play.img between runs; delete it to start afresh. Needs Roland's file in official/, the SH
# cross compiler (sh4-linux-gnu-gcc) on PATH, python3 and cargo.
set -eu
cd "$(dirname "$0")/.."
stock=$PWD/official/sp404sx_sys_v107/sp404sx_up.bin
[ -f "$stock" ] || { echo "Roland's sp404sx_up.bin not found at $stock (see README)" >&2; exit 2; }
command -v sh4-linux-gnu-gcc > /dev/null || { echo "sh4-linux-gnu-gcc not on PATH (firmware/docs/DEVELOPMENT.md)" >&2; exit 2; }
extra=
if [ $# -gt 0 ] && [ -d "$1" ]; then extra=$1; shift; fi
out=$PWD/out/play
mkdir -p "$out"
(cd firmware && python3 -I src/tools/build.py "$stock" -o "$out/sp404sx_up.bin" | grep wrote)
cargo build --release -p four0four-next-emu
files=$out/files
rm -rf "$files"
mkdir -p "$files/404NEXT"
[ -z "$extra" ] || cp -R "$extra/." "$files/"
cp "$out/BROWSER.BIN" "$out"/*.PLG "$files/404NEXT/"
card=$PWD/out/play.img
# Without a card yet, the build formats one: Roland's firmware works only with a card it formatted.
[ ! -f "$card" ] || set -- --card "$card" "$@"
exec ./target/release/four0four-next-emu play "$out/sp404sx_up.bin" --put "$files" --card-out "$card" "$@"
