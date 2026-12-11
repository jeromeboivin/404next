#!/bin/sh
# Rebuilds the firmware fork from source and checks it is byte-identical to the release that the
# fork's patcher produces, and that the sample browser's BROWSER.BIN matches the hash in the patch data.
#
# usage: scripts/reproduce-release.sh [path/to/official/sp404sx_up.bin]
# Needs: python3, and sh4-linux-gnu-gcc/ld/objcopy/nm/objdump on PATH (GCC 13.3.0 + binutils 2.42 for
# a byte-identical result). Writes only to a temporary directory.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OFFICIAL=${1:-$ROOT/official/sp404sx_sys_v107/sp404sx_up.bin}
[ -f "$OFFICIAL" ] || { echo "Roland's sp404sx_up.bin not found at $OFFICIAL" >&2; exit 2; }
OUT=$(mktemp -d)
trap 'rm -rf "$OUT"' EXIT

sh4-linux-gnu-gcc --version | head -1
python3 "$ROOT/firmware/patch.py" "$OFFICIAL" -o "$OUT/patched.bin" > /dev/null
(cd "$ROOT/firmware" && python3 src/tools/build.py "$OFFICIAL" -o "$OUT/built.bin")

a=$(sha256sum "$OUT/patched.bin" | cut -d' ' -f1)
b=$(sha256sum "$OUT/built.bin" | cut -d' ' -f1)
echo "patcher: $a"
echo "build:   $b"
if [ "$a" = "$b" ]; then echo "byte-identical"; else echo "DIFFERENT" >&2; exit 1; fi
c=$(sha256sum "$OUT/BROWSER.BIN" | cut -d' ' -f1)
d=$(python3 -c 'import json,sys; s=open(sys.argv[1]).read(); print(json.loads(s[s.index("{"):s.rindex("}")+1])["browser"]["sha256"])' "$ROOT/firmware/docs/patch-data.js")
echo "BROWSER.BIN: $c"
if [ "$c" = "$d" ]; then echo "matches the patch data"; else echo "BROWSER.BIN DIFFERENT from the patch data ($d)" >&2; exit 1; fi
