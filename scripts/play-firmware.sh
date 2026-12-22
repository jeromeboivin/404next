#!/bin/sh
# Builds the firmware and opens it in the emulator's window (four0four-next-emu play), with the extension and its
# plugins on the card: the sample browser, the sidechain, step entry and the drums. FUNC + SUB PAD opens them.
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
card=$PWD/out/play.img
if [ ! -f "$card" ] || [ -n "$extra" ]; then
    card=$out/card
    rm -rf "$card"
    mkdir -p "$card/404NEXT"
    [ -z "$extra" ] || cp -R "$extra/." "$card/"
    mkdir -p "$card/404NEXT"
    cp "$out/BROWSER.BIN" "$out"/*.PLG "$card/404NEXT/"
else
    echo "the card is out/play.img from the last run, with the files it had: delete it after changing a plugin"
fi
exec ./target/release/four0four-next-emu play "$out/sp404sx_up.bin" --card "$card" --card-out "$PWD/out/play.img" "$@"
