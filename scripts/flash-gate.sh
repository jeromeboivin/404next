#!/bin/sh
# The flash gate (milestone steps E6 and E10) on Roland's 1.07 file and on the fork's build, with
# the scripted sessions in tests/scripts/. Run from the repository's root. Needs Roland's file in
# official/, which is never in the repository: without it, says so and succeeds, as in CI.
set -eu
stock=official/sp404sx_sys_v107/sp404sx_up.bin
if [ ! -f "$stock" ]; then
    echo "flash gate skipped: $stock not found (see README)"
    exit 0
fi
cargo build --release -p sp404-emu
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
python3 -I firmware/patch.py "$stock" -o "$out/sp404sx_up.bin"
echo "== Roland's 1.07"
./target/release/sp404-emu gate "$stock"
echo "== the fork's build"
./target/release/sp404-emu gate "$out/sp404sx_up.bin"
