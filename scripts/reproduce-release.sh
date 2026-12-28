#!/bin/sh
# Rebuilds the firmware fork from source and checks it is byte-identical to the release that the
# fork's patcher produces, and that the card's files, BROWSER.BIN and the plugins, match the hashes in the patch data.
# With Node, it also runs the web patcher's code on Roland's file and compares it with the build; with
# Playwright too, it drives the page in a browser.
#
# usage: scripts/reproduce-release.sh [path/to/official/sp404sx_up.bin]
# Needs: python3, and sh4-linux-gnu-gcc/ld/objcopy/nm/objdump on PATH (GCC 13.3.0 + binutils 2.42 for
# a byte-identical result); node and Playwright are optional. Writes only to a temporary directory.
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
python3 - "$ROOT/firmware/docs/patch-data.js" "$OUT" <<'PY'
import glob, hashlib, json, os, sys
s = open(sys.argv[1]).read()
want = {f: h['sha256'] for f, h in json.loads(s[s.index('{'):s.rindex('}') + 1]).get('plugins', {}).items()}
got = {os.path.basename(p): hashlib.sha256(open(p, 'rb').read()).hexdigest() for p in glob.glob(os.path.join(sys.argv[2], '*.PLG'))}
if want != got:
    sys.exit(f'the plugins DIFFER from the patch data: {sorted(got)} built, {sorted(want)} recorded')
print('plugins:', ', '.join(sorted(got)), 'match the patch data')
PY
# The generator's models are trained, not built, and not in the repository: checked where they are at hand.
MODELS=${GENERATOR_MODELS:-$ROOT/out/small-models/card}
if [ -f "$MODELS/GENDRUMS.MDL" ]; then
    python3 - "$ROOT/firmware/docs/patch-data.js" "$MODELS" <<'PY'
import hashlib, json, os, sys
s = open(sys.argv[1]).read()
for f, h in json.loads(s[s.index('{'):s.rindex('}') + 1]).get('models', {}).items():
    if hashlib.sha256(open(os.path.join(sys.argv[2], f), 'rb').read()).hexdigest() != h['sha256']:
        sys.exit(f'{f} DIFFERS from the patch data')
print('models: match the patch data')
PY
else
    echo "models: skipped (none in $MODELS; the release has them)"
fi

# The web patcher (firmware/docs): its code in Node, then the page in a browser if Playwright is installed.
if command -v node > /dev/null; then
    echo "web patcher, in Node:"
    node "$ROOT/firmware/src/tools/check_web_patch.js" "$OFFICIAL" "$OUT/built.bin"
    if (cd "$ROOT/firmware" && node -e 'require.resolve("playwright")') > /dev/null 2>&1; then
        echo "web patcher page, in a browser:"
        node "$ROOT/firmware/src/tools/check_web_page.js" "$OFFICIAL"
    else
        echo "web patcher page: skipped (Playwright not installed)"
    fi
else
    echo "web patcher: skipped (node not found)"
fi
