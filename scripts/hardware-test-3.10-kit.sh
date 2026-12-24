#!/bin/sh
# Makes the folder of 3.10's hardware test (docs/plans/hardware-test-3.10.md): the build, the way back to 3.00, the test
# card's content, what the emulator makes of the same session, and the script that prepares the card and reads it back.
# About five minutes. The folder holds firmware files: never in the repository.
#
# sh scripts/hardware-test-3.10-kit.sh <the build's folder> <a folder with 3.00's sp404sx_up.bin and 404NEXT/> <folder to make>
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
FIRMWARE_BUILD=$(cd "$1" && pwd); export FIRMWARE_BUILD
old=$(cd "$2" && pwd)
[ ! -e "$3" ] || { echo "$3 exists already" >&2; exit 1; }
mkdir -p "$3"; out=$(cd "$3" && pwd)
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
(cd "$root" && cargo build --release -q -p four0four-next-machine --example hardware_kit)
kit=$root/target/release/examples/hardware_kit

"$kit" card "$out/test"
"$kit" play "$out/test" "$work/1" 1 0
pids=
for part in 2 3 4 5 6; do "$kit" play "$work/1" "$work/$part" $part 0 > "$work/$part.log" 2>&1 & pids="$pids $!"; done
for pid in $pids; do wait "$pid" || { cat "$work"/*.log; exit 1; }; done

mkdir -p "$out/attendu/pads" "$out/3.10/404NEXT" "$out/3.00"
cp -R "$work/1/ROLAND" "$out/attendu/"
mkdir -p "$out/attendu/404NEXT"; cp "$work/1/404NEXT/DRUMS.BIN" "$out/attendu/404NEXT/"
cp "$work/6/ROLAND/SP-404SX/PTN/PTN00004.BIN" "$out/attendu/ROLAND/SP-404SX/PTN/"
pad() { # the part, the pad of bank E: its sample, and its record in hexadecimal
    n=$(printf %07d "$2"); smpl=$work/$1/ROLAND/SP-404SX/SMPL
    cp "$smpl/E$n.WAV" "$out/attendu/pads/E$2.WAV"
    od -An -v -tx1 -j $(((47 + $2) * 32)) -N 32 "$smpl/PAD_INFO.BIN" | tr -d ' \n' > "$out/attendu/pads/E$2.TXT"
}
for n in 1 2 3 4; do pad 2 $n; done
pad 3 6; pad 3 7; pad 4 8; pad 5 9; pad 6 11
cp "$FIRMWARE_BUILD/sp404sx_up.bin" "$out/3.10/"
for f in BROWSER.BIN STEPS.PLG SIDECHN.PLG DRUMS.PLG RENDER.PLG; do cp "$FIRMWARE_BUILD/$f" "$out/3.10/404NEXT/"; done
cp -R "$old/." "$out/3.00/"
cp "$root/scripts/hardware-test-3.10.py" "$out/carte.py"
cp "$root/docs/plans/hardware-test-3.10.md" "$out/CHECKLIST.md"
(cd "$out" && find 3.10 3.00 -type f -exec sha256sum {} + > SHA256SUMS)
echo "made: $out"
