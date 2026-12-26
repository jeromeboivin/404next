#!/bin/sh
# Makes the folder of the steps' test on the machine (docs/plans/hardware-test-steps.md): the test card's content with the
# robot in it, what the robot gives in the emulator, and the script that prepares the card and reads it back. About two
# minutes. The folder holds firmware files: never in the repository.
#
# sh scripts/steps-test-kit.sh <the build's folder, made with build.py --robot> <folder to make>
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
FIRMWARE_BUILD=$(cd "$1" && pwd); export FIRMWARE_BUILD
[ -f "$FIRMWARE_BUILD/robot/BROWSER.BIN" ] || { echo "no robot/ in $1: build.py --robot" >&2; exit 1; }
[ ! -e "$2" ] || { echo "$2 exists already" >&2; exit 1; }
mkdir -p "$2"; out=$(cd "$2" && pwd)
(cd "$root" && cargo build --release -q -p four0four-next-machine --example hardware_kit)
kit=$root/target/release/examples/hardware_kit
"$kit" steps "$out/test" > /dev/null
sha256sum "$FIRMWARE_BUILD/BROWSER.BIN" | cut -d' ' -f1 > "$out/BROWSER.SHA256"
cp "$FIRMWARE_BUILD/robot/BROWSER.BIN" "$out/test/404NEXT/"
cp "$FIRMWARE_BUILD/STEPS.PLG" "$out/"
python3 "$root/scripts/robot-script.py" "$root/scripts/steps-test-robot.txt" "$out/test/404NEXT/ROBOT.IN"
mkdir -p "$out/test/BKUP"
"$kit" robot "$out/test" "$out/attendu" 0 > "$out/emulateur.log" 2>&1 || { cat "$out/emulateur.log" >&2; exit 1; }
cp "$root/scripts/steps-test-card.py" "$out/carte.py"
cp "$root/scripts/hardware-test-3.10.py" "$out/commun.py"
cp "$root/docs/plans/hardware-test-steps.md" "$out/CHECKLIST.md"
python3 "$out/carte.py" verifie --carte "$out/attendu"
echo "made: $out"
