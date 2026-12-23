#!/usr/bin/env python3
"""The drums' test for a real SP-404 with 404Next 3.00 installed: a debug build, never released.

usage: python3 firmware/src/firmware/drumtest/make.py <folder>
Writes <folder>/BROWSER.BIN (drumtest.c, in place of the browser) and <folder>/DRTEST.PLG (the drums with their
stopwatch, ../drums/measure.h), for the card's /404NEXT. Needs the SH cross compiler on PATH."""
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', 'tools'))
sys.dont_write_bytecode = True
import build

BASE, ROOM = 0x0CF40000, 0x18000     # in the middle of what 3.00's heap has free
os.makedirs(sys.argv[1], exist_ok=True)

def write(name, f, what):
    path = os.path.join(sys.argv[1], name)
    open(path, 'wb').write(f)
    print(f'wrote {path} ({what})')

f, _ = build.link_card_file('drumtest', 'DRTEST.BIN', [*build.CF_CARD, f'-DDT_BASE={BASE:#x}u', f'-DDT_ROOM={ROOM:#x}u'],
                            ['-T', '../probe/probe.ld'], build.EXTRAM, build.ALLOW_CARD)
assert len(f) <= build.EXT_MAX
write('BROWSER.BIN', build.fill_header(f, 4, 8), f'{len(f)} B: a test build, never released')
build.CF_FPU = [*build.CF_FPU, '-DDRUMS_MEASURE']
f, mem = build.build_plugin('drums', 'MEASURE.PLG', BASE, ROOM)
write('DRTEST.PLG', f, f'{len(f)} B, {mem} of {ROOM} B in memory: a test build, never released')
