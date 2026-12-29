#!/bin/sh
# Makes the folder of the bass's test on the machine (docs/plans/hardware-test-bass.md): the build tested, the way back to 3.20,
# the test card's content with the robot in it, what the robot gives in the emulator, on a card that answers at once and on a
# slow one, and the script that prepares the card and reads it back. About ten minutes. The folder holds firmware files: never
# in the repository.
#
# sh scripts/bass-test-kit.sh <the build's folder, made with build.py --robot> <the models' folder> \
#    <a folder with 3.20's sp404sx_up.bin and BROWSER.BIN> <folder to make>
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
FIRMWARE_BUILD=$(cd "$1" && pwd); export FIRMWARE_BUILD
models=$(cd "$2" && pwd)
old=$(cd "$3" && pwd)
[ -f "$FIRMWARE_BUILD/robot/BROWSER.BIN" ] || { echo "no robot/ in $1: build.py --robot" >&2; exit 1; }
[ ! -e "$4" ] || { echo "$4 exists already" >&2; exit 1; }
mkdir -p "$4"; out=$(cd "$4" && pwd)
(cd "$root" && cargo build --release -q -p four0four-next-machine --example hardware_kit)
kit=$root/target/release/examples/hardware_kit
mkdir -p "$out/new/404NEXT" "$out/back"
cp "$FIRMWARE_BUILD/sp404sx_up.bin" "$out/new/"
for f in BROWSER.BIN STEPS.PLG SIDECHN.PLG DRUMS.PLG RENDER.PLG GENERATE.PLG CONVERT.PLG; do cp "$FIRMWARE_BUILD/$f" "$out/new/404NEXT/"; done
cp "$models/GENDRUMS.MDL" "$models/GENPATS.MDL" "$out/new/404NEXT/"
cp "$old/sp404sx_up.bin" "$out/back/"
sha256sum "$old/BROWSER.BIN" | cut -d' ' -f1 > "$out/back/BROWSER.SHA256"
"$kit" bass "$out/test" > /dev/null
cp "$out"/new/404NEXT/* "$out/test/404NEXT/"
cp "$FIRMWARE_BUILD/robot/BROWSER.BIN" "$out/test/404NEXT/"
python3 "$root/scripts/robot-script.py" "$root/scripts/bass-test-robot.txt" "$out/test/404NEXT/ROBOT.IN"
mkdir -p "$out/test/BKUP"
cp "$root/scripts/bass-test-card.py" "$out/card.py"
cp "$root/scripts/generator-test-card.py" "$out/generator.py"
cp "$root/scripts/hardware-test-3.10.py" "$out/common.py"
cp "$root/docs/plans/hardware-test-bass.md" "$out/CHECKLIST.md"
"$kit" robot "$out/test" "$out/expected" 0 > "$out/emulator.log" 2>&1 &
fast=$!
"$kit" robot "$out/test" "$out/slow" 1500 > "$out/emulator-slow.log" 2>&1 || { tail "$out/emulator-slow.log" >&2; exit 1; }
wait $fast || { tail "$out/emulator.log" >&2; exit 1; }
for d in expected slow; do echo "== $d"; python3 "$out/card.py" check --card "$out/$d"; done
echo "made: $out"
