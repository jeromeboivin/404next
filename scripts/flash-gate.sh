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
cargo build --release -p four0four-next-emu
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
python3 -I firmware/patch.py "$stock" -o "$out/sp404sx_up.bin"
echo "== Roland's 1.07"
./target/release/four0four-next-emu gate "$stock"
echo "== the fork's release (patch.py)"
./target/release/four0four-next-emu gate "$out/sp404sx_up.bin"
# The fork's own sessions (firmware/tests/scripts) need the sample browser's BROWSER.BIN, which only a build
# makes: build.py writes it next to the update file (reproduce-release.sh checks the build is the release).
if command -v sh4-linux-gnu-gcc >/dev/null; then
    (cd firmware && python3 -I src/tools/build.py "../$stock" -o "$out/build/sp404sx_up.bin" > /dev/null)
    echo "== the fork's build, with its own sessions"
    ./target/release/four0four-next-emu gate "$out/build/sp404sx_up.bin" --scripts tests/scripts --scripts firmware/tests/scripts
else
    echo "the fork's own sessions skipped: no SH cross compiler (sh4-linux-gnu-gcc) on PATH"
fi
