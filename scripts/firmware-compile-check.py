#!/usr/bin/env python3
"""Compile the firmware fork's C code and the sample browser's file, and run the SH-2A instruction allow-list check.

Needs the sh4-linux-gnu cross toolchain on PATH, but not Roland's update file, so it runs in CI.
The full build (`firmware/src/tools/build.py <official file>`) also places the code in Roland's
image and checks every patch site; that needs official/ and runs locally.
"""
import os
import sys

TOOLS = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'firmware', 'src', 'tools')
sys.path.insert(0, TOOLS)
import build  # noqa: E402  (the fork's build script)

cave, dump, persist, wsp, helper, dev, extra, syms, dis = build.compile_all()
bad, _ = build.check_instructions(dis, syms, len(cave))
if bad:
    sys.exit(f'non-SH-2A or unexpected instructions: {bad}')
browser = build.build_browser()   # the sample browser's file: header, size and SH-2A check
robot = build.build_robot()       # the hardware test's, never released
plugins = ', '.join(f'{n} {len(f)} B' for n, (f, *_) in build.build_plugins().items())
print(f'compiled: cave {len(cave)} B, text {len(dump)} B, {len(extra)} extra areas, browser file {len(browser)} B, '
      f'{plugins}, the test robot {len(robot)} B; '
      'all instructions on the SH-2A allow-list')
