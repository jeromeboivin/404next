#!/bin/sh
# Host tests for the firmware C code (no SP-404 or cross toolchain needed, just a C compiler).
# usage: sh src/tests/run_tests.sh
set -e
cd "$(dirname "$0")"
FW=../firmware
OUT=${TMPDIR:-/tmp}/sp404sx-extrafirmware-tests
mkdir -p "$OUT"
B=../../build                     # build products (ratio.c, generated)
mkdir -p "$B"
python3 "$FW/gen_ratio.py" "$B"
CC=${CC:-gcc}
SAN="-fsanitize=address,undefined -fno-sanitize-recover=all"
for t in test_ui test_resampler test_persist test_chroma test_stream test_mute test_pan test_chop test_boot test_poly test_backup test_resmp \
         test_sidechain test_steps test_drums test_bass test_midi test_generator test_convert test_trim; do
  $CC -O1 -w $SAN -I"$FW" -I"$B" -o "$OUT/$t" $t.c -lm
  printf '%-16s ' "$t"
  "$OUT/$t" > "$OUT/$t.log" || { cat "$OUT/$t.log"; echo "FAILED: $t"; exit 1; }
  tail -1 "$OUT/$t.log"
done
# the settings files, byte for byte and tick for tick, as N1 wrote them (store_expected.txt)
$CC -O1 -w $SAN -I"$FW" -I"$B" -o "$OUT/test_store" test_store.c -lm
printf '%-16s ' test_store
"$OUT/test_store" "$OUT/store.log" > "$OUT/test_store.log" || { cat "$OUT/test_store.log"; echo "FAILED: test_store"; exit 1; }
diff store_expected.txt "$OUT/store.log" > "$OUT/store.diff" || { cat "$OUT/store.diff"; echo "FAILED: test_store (the files written differ from N1's)"; exit 1; }
echo "$(tail -1 "$OUT/test_store.log"); files as N1 wrote them"
# the diagnostics recorder (DIAG=1 builds): its test, its file image decoded by src/tools/diag.py as expected, a file
# of another format refused; and without DIAG not one byte of it (no diag symbol in an object built without it)
$CC -O1 -w $SAN -DDIAG=1 -I"$FW" -I"$B" -o "$OUT/test_diag" test_diag.c -lm
printf '%-16s ' test_diag
"$OUT/test_diag" "$OUT/DIAG.BIN" > "$OUT/test_diag.log" || { cat "$OUT/test_diag.log"; echo "FAILED: test_diag"; exit 1; }
tail -1 "$OUT/test_diag.log"
python3 ../tools/diag.py "$OUT/DIAG.BIN" | diff diag_expected.txt - > "$OUT/diag.diff" || { cat "$OUT/diag.diff"; echo "FAILED: diag.py report"; exit 1; }
python3 ../tools/diag.py "$OUT/DIAG.BIN" --csv > /dev/null
$CC -O1 -w $SAN -DDIAG=1 -DDIAG_SETTINGS=1 -I"$FW" -I"$B" -o "$OUT/test_diag_s" test_diag.c -lm   # (the settings counters)
"$OUT/test_diag_s" > "$OUT/test_diag_s.log" || { cat "$OUT/test_diag_s.log"; echo "FAILED: test_diag (DIAG_SETTINGS)"; exit 1; }
python3 -c 'import sys; d = bytearray(open(sys.argv[1], "rb").read()); d[6] = 9; open(sys.argv[2], "wb").write(d)' "$OUT/DIAG.BIN" "$OUT/DIAG2.BIN"
if python3 ../tools/diag.py "$OUT/DIAG2.BIN" > /dev/null 2>&1; then echo "FAILED: diag.py read format 9"; exit 1; fi
python3 test_diag_py.py > "$OUT/diag_py.log" || { cat "$OUT/diag_py.log"; echo "FAILED: diag.py formats 1 and 2"; exit 1; }
$CC -O1 -w -I"$FW" -I"$B" -c -o "$OUT/nodiag.o" test_ui.c
if nm "$OUT/nodiag.o" | grep -q -i diag; then echo "FAILED: recorder code built without DIAG"; exit 1; fi
printf '%-16s %s\n' diag.py "report as expected, formats 1 and 2 read, format 9 refused, nothing built without DIAG"
printf '%-16s ' release; python3 test_release_py.py || { echo "FAILED: release tooling"; exit 1; }
$CC -O1 -g -w $SAN -I"$FW" -I"$B" -o "$OUT/test_stress" test_stress.c
printf '%-16s ' test_stress; "$OUT/test_stress"
echo "all host tests passed"
