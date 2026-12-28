#!/bin/sh
# Makes the folder of 3.10's hardware test (docs/plans/hardware-test-3.10.md): the build, the way back to 3.00, the test
# card's content, the robot that works the panel, what it gives in the emulator, and the script that prepares the card and
# reads it back. About five minutes. The folder holds firmware files: never in the repository.
#
# sh scripts/hardware-test-3.10-kit.sh <the build's folder, made with build.py --robot> \
#    <a folder with 3.00's sp404sx_up.bin and 404NEXT/> <folder to make>
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
FIRMWARE_BUILD=$(cd "$1" && pwd); export FIRMWARE_BUILD
old=$(cd "$2" && pwd)
[ -f "$FIRMWARE_BUILD/robot/BROWSER.BIN" ] || { echo "no robot/ in $1: build.py --robot" >&2; exit 1; }
[ ! -e "$3" ] || { echo "$3 exists already" >&2; exit 1; }
mkdir -p "$3"; out=$(cd "$3" && pwd)
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
(cd "$root" && cargo build --release -q -p four0four-next-machine --example hardware_kit)
kit=$root/target/release/examples/hardware_kit
script() { python3 "$root/scripts/robot-script.py" "$root/scripts/hardware-test-3.10-robot.txt" "$@" > /dev/null; }

robot() { # a card's content, the parts, on a card that answers at once: what is on it afterwards, in $work/<parts>
    cp -R "$1" "$work/in-$2"
    cp "$FIRMWARE_BUILD/robot/BROWSER.BIN" "$work/in-$2/404NEXT/"
    script "$work/in-$2/404NEXT/ROBOT.IN" "$2"
    "$kit" robot "$work/in-$2" "$work/$2" 0 > "$work/$2.log" 2>&1 || { cat "$work/$2.log" >&2; return 1; }
    rm -rf "$work/in-$2"
    # its last record: END, by itself, no part failed
    [ "$(tail -c 8 "$work/$2/404NEXT/ROBOT.OUT" | od -An -tx1 | tr -d ' \n' | cut -c1-4,9-)" = 0d0000000000 ] ||
        { echo "the robot failed in parts $2" >&2; cat "$work/$2.log" >&2; return 1; }
}
"$kit" card "$out/test"
robot "$out/test" 1
pids=
for parts in 2 3 4 5,6 7,8 9,10; do robot "$work/1" $parts & pids="$pids $!"; done
for pid in $pids; do wait "$pid"; done

mkdir -p "$out/expected/pads" "$out/expected/404NEXT" "$out/3.10/404NEXT" "$out/robot/404NEXT" "$out/3.00"
cp -R "$work/1/ROLAND" "$out/expected/"
cp "$work/1/404NEXT/DRUMS.BIN" "$work"/7,8/404NEXT/ROBOT[12].WAV "$work"/9,10/404NEXT/ROBOT[345].WAV "$out/expected/404NEXT/"
cp "$work/5,6/ROLAND/SP-404SX/PTN/PTN00004.BIN" "$out/expected/ROLAND/SP-404SX/PTN/"
pad() { # the parts, the pad of bank E: its sample, and its record in hexadecimal
    n=$(printf %07d "$2"); smpl=$work/$1/ROLAND/SP-404SX/SMPL
    cp "$smpl/E$n.WAV" "$out/expected/pads/E$2.WAV"
    od -An -v -tx1 -j $(((47 + $2) * 32)) -N 32 "$smpl/PAD_INFO.BIN" | tr -d ' \n' > "$out/expected/pads/E$2.TXT"
}
for n in 1 2 3 4; do pad 2 $n; done
pad 3 6; pad 3 7; pad 4 8; pad 5,6 9; pad 5,6 11; pad 9,10 12
cp "$FIRMWARE_BUILD/sp404sx_up.bin" "$out/3.10/"
for f in BROWSER.BIN STEPS.PLG SIDECHN.PLG DRUMS.PLG RENDER.PLG; do cp "$FIRMWARE_BUILD/$f" "$out/3.10/404NEXT/"; done
cp "$FIRMWARE_BUILD/robot/BROWSER.BIN" "$out/robot/404NEXT/"
script "$out/robot/404NEXT/ROBOT.IN"
cp -R "$old/." "$out/3.00/"
cp "$root/scripts/hardware-test-3.10.py" "$out/card.py"
cp "$root/docs/plans/hardware-test-3.10.md" "$out/CHECKLIST.md"
(cd "$out" && find 3.10 3.00 robot -type f -exec sha256sum {} + > SHA256SUMS)
echo "made: $out"
