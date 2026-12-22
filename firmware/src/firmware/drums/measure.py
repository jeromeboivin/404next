#!/usr/bin/env python3
"""The drums with their stopwatch (measure.h), for a test on a real SP-404: a debug build, never released.

usage: python3 firmware/src/firmware/drums/measure.py <folder>
Writes <folder>/DRUMS.PLG, to use in place of the usual one with the update file and BROWSER.BIN of the same source.
Needs the SH cross compiler on PATH."""
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', 'tools'))
sys.dont_write_bytecode = True
import build

build.CF_FPU = [*build.CF_FPU, '-DDRUMS_MEASURE']
base, room = next((base, room) for name, _, base, room in build.PLUGINS if name == 'drums')
f, mem = build.build_plugin('drums', 'MEASURE.PLG', base, room)
os.makedirs(sys.argv[1], exist_ok=True)
path = os.path.join(sys.argv[1], 'DRUMS.PLG')
open(path, 'wb').write(f)
print(f'wrote {path} ({len(f)} B, {mem} of {room} B in memory): a test build, never released')
