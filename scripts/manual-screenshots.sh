#!/bin/sh
# Takes the user manual's screenshots again: builds the firmware and the emulator, then runs the sessions in
# docs/manual/screens, which also check that each step the manual describes still works. The images are written to
# docs/manual/images.
#
# usage: scripts/manual-screenshots.sh [session.toml]...   (default: every session)
# Needs Roland's file in official/, the SH cross compiler (sh4-linux-gnu-gcc) on PATH, python3 and cargo.
set -eu
cd "$(dirname "$0")/.."
stock=$PWD/official/sp404sx_sys_v107/sp404sx_up.bin
[ -f "$stock" ] || { echo "Roland's sp404sx_up.bin not found at $stock (see README)" >&2; exit 2; }
command -v sh4-linux-gnu-gcc > /dev/null || { echo "sh4-linux-gnu-gcc not on PATH (firmware/docs/DEVELOPMENT.md)" >&2; exit 2; }
out=$PWD/out/manual
mkdir -p "$out"
(cd firmware && python3 -I src/tools/build.py "$stock" -o "$out/sp404sx_up.bin" | grep wrote)
cargo build --release -p four0four-next-emu
[ $# -gt 0 ] || set -- docs/manual/screens/*.toml
# The generator's models are not in the repository: without them its session is left out.
models=${GENERATOR_MODELS:-$PWD/out/small-models/card}
if [ -f "$models/GENDRUMS.MDL" ]; then
    cp "$models/GENDRUMS.MDL" "$models/GENPATS.MDL" "$out/"
else
    echo "no models in $models: the generator's pictures are not taken again" >&2
    for s; do shift; case $s in *generator*) ;; *) set -- "$@" "$s" ;; esac; done
    [ $# -gt 0 ] || exit 0
fi
touch "$out/shots.start"
./target/release/four0four-next-emu script "$out/sp404sx_up.bin" --shots docs/manual/images "$@"
# A palette makes the files about eight times smaller, with no visible difference.
if command -v mogrify > /dev/null; then
    # Only the images just taken: packing one again would rewrite it for nothing.
    find docs/manual/images -name '*.png' -newer "$out/shots.start" \
        -exec mogrify -strip +dither -colors 128 -define png:compression-level=9 {} +
else
    echo "ImageMagick (mogrify) not found: the images are left unpacked, do not commit them like this" >&2
fi
