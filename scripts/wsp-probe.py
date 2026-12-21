#!/usr/bin/env python3
"""The WSP probe's PC side (docs/plans/wsp-probe-milestone.md): writes experiment files and reads results.

    python3 scripts/wsp-probe.py session1 -o session1.txt     the first hardware session's experiments, as text
    python3 scripts/wsp-probe.py session2 -o session2.txt     the second's (session3 to session31: the next)
    python3 scripts/wsp-probe.py asm session1.txt -o PROBE.IN  text to the probe's experiment file
    python3 scripts/wsp-probe.py show PROBE.OUT                the probe's results, readable

The probe and the binary forms of both files are in firmware/src/firmware/probe/probe.c. Python 3.8 or newer, no
packages.

The text form has one record a line, `#` starting a comment; numbers are decimal or 0x hexadecimal:

    MARK n                      WAIT ms                     SPIN loops                  CAPTURE blocks
    MEM core index value        READMEM core index count    FILL core index count value
    READDIFF core index count value                         REG core offset size value
    READREG core offset size count                          STEP core n hw0 hw1 hw2
    COEF core n value           CLEAR core first count      READSTEP core first count   RESTORE core
    SEND pattern                KEY button down             KNOB knob position

Data rules: results of READSTEP on 1.07's programs, and of READMEM on its tables, hold Roland's data. Keep those
result files local, as the rest of 1.07; results of our own programs can be committed.
"""

import argparse
import struct
import sys
from collections import Counter

# name: (code, has a core, number of arguments after the core)
COMMANDS = {
    'MARK': (1, False, 1), 'MEM': (2, True, 2), 'READMEM': (3, True, 2), 'REG': (4, True, 3),
    'READREG': (5, True, 3), 'WAIT': (6, False, 1), 'SPIN': (7, False, 1), 'STEP': (8, True, 4),
    'COEF': (9, True, 2), 'CLEAR': (10, True, 2), 'READSTEP': (11, True, 2), 'RESTORE': (12, True, 0),
    'FILL': (13, True, 3), 'READDIFF': (14, True, 3), 'CAPTURE': (15, False, 1), 'SEND': (16, False, 1),
    'KEY': (17, False, 2), 'KNOB': (18, False, 2),
}
NAMES = {code: name for name, (code, _, _) in COMMANDS.items()}
ERRORS = {1: 'no PROBE.IN, or not one', 2: 'unknown command', 3: 'bad core, size or count', 4: 'results full',
          5: "PROBE.OUT can't be written", 6: 'no memory', 7: "the blocks didn't come",
          8: "the audio interrupt's mixer isn't 1.07's"}
IN_MAGIC, OUT_MAGIC = b'WPI1', b'WPO1'
MAX_RECORDS = (0x4000 - 4) // 16


def assemble(text):
    """The experiment file for `text`."""
    out = bytearray(IN_MAGIC)
    for number, line in enumerate(text.splitlines(), 1):
        words = line.split('#')[0].split()
        if not words:
            continue
        name = words[0].upper()
        if name not in COMMANDS:
            raise SystemExit(f'line {number}: unknown command {words[0]}')
        code, has_core, nargs = COMMANDS[name]
        try:
            values = [int(w, 0) for w in words[1:]]
        except ValueError:
            raise SystemExit(f'line {number}: not a number in {line.strip()!r}')
        if len(values) != nargs + has_core:
            raise SystemExit(f'line {number}: {name} takes {nargs + has_core} numbers')
        core = values.pop(0) if has_core else 0
        if name == 'STEP':                                       # n hw0 hw1 hw2 -> n, hw0 << 16 | hw1, hw2
            if any(v > 0xFFFF for v in values[1:]):
                raise SystemExit(f'line {number}: a halfword is above 0xFFFF')
            values = [values[0], values[1] << 16 | values[2], values[3]]
        values += [0] * (3 - len(values))
        if core > 1 or any(not 0 <= v <= 0xFFFFFFFF for v in values):
            raise SystemExit(f'line {number}: a number is out of range')
        out += struct.pack('>BBHIII', code, core, 0, *values)
    if (len(out) - 4) // 16 > MAX_RECORDS:
        raise SystemExit(f'{(len(out) - 4) // 16} records: the probe reads at most {MAX_RECORDS}')
    return bytes(out)


OUT_MAX = 0x40000


def bound(text):
    """The most bytes of results `text` can give: every READDIFF word different, every capture complete."""
    total = 4
    for line in text.splitlines():
        words = line.split('#')[0].split()
        if not words:
            continue
        name, v = words[0].upper(), [int(w, 0) for w in words[1:]]
        per = {'READMEM': 4, 'READDIFF': 8, 'READSTEP': 8}
        if name == 'MARK':
            total += 8
        elif name in per:
            total += 8 + per[name] * v[2]
        elif name == 'READREG':
            total += 8 + 4 * v[3]
        elif name == 'CAPTURE':
            total += 8 + 512 * v[0]
    return total


def results(data):
    """The records of a results file: (command name, core, a, words), the error as ('ERROR', code, record, [])."""
    if data[:4] != OUT_MAGIC or len(data) % 4:
        raise SystemExit('not a PROBE.OUT')
    w = struct.unpack(f'>{len(data) // 4}I', data)
    i, out = 1, []
    while i < len(w):
        head = w[i]
        if head == 0xEE000000:
            out.append(('ERROR', w[i + 1] >> 16, w[i + 1] & 0xFFFF, []))
            i += 2
            continue
        cmd, core, n = head >> 24, head >> 16 & 0xFF, head & 0xFFFF
        out.append((NAMES.get(cmd, f'?{cmd}'), core, w[i + 1], list(w[i + 2:i + 2 + n])))
        i += 2 + n
    return out


def s16(v):
    return v - 0x10000 if v & 0x8000 else v


def show(data, file=sys.stdout):
    for name, core, a, words in results(data):
        if name == 'ERROR':
            print(f'ERROR E{core:02d} at record {a}: {ERRORS.get(core, "?")}', file=file)
        elif name == 'MARK':
            print(f'\n== MARK {a}', file=file)
        elif name == 'READMEM':
            print(f'READMEM core {core} from {a:#06x}, {len(words)} words:', file=file)
            for j in range(0, len(words), 8):
                print(f'  {a + j:04x}: ' + ' '.join(f'{v:08x}' for v in words[j:j + 8]), file=file)
        elif name == 'READDIFF':
            pairs = list(zip(words[::2], words[1::2]))
            print(f'READDIFF core {core} from {a:#06x}: {len(pairs)} words differ', file=file)
            for j in range(0, len(pairs), 6):
                print('  ' + '  '.join(f'{ix:04x}={v:08x}' for ix, v in pairs[j:j + 6]), file=file)
        elif name == 'READREG':
            seen = Counter(words)
            changes = sum(1 for x, y in zip(words, words[1:]) if x != y)
            print(f'READREG core {core} +{a:#05x}, {len(words)} reads, {changes} changes, '
                  f'{len(seen)} values: ' + ' '.join(f'{v:04x}x{c}' for v, c in sorted(seen.items())[:16]), file=file)
            print('  first: ' + ' '.join(f'{v:04x}' for v in words[:24]), file=file)
        elif name == 'READSTEP':
            print(f'READSTEP core {core} from step {a}, {len(words) // 2} steps:', file=file)
            for j in range(0, len(words), 2):
                hw0, hw1, hw2 = words[j] >> 16, words[j] & 0xFFFF, words[j + 1] & 0xFFFF
                print(f'  {a + j // 2:4d}: {hw0:04x} {hw1:04x} {hw2:04x}', file=file)
        elif name == 'CAPTURE':
            print(f'CAPTURE {len(words) // 128} blocks (channel: first 8 of 32 samples):', file=file)
            for b in range(len(words) // 128):
                block = words[128 * b:128 * (b + 1)]
                flat = [s for v in block for s in (s16(v >> 16), s16(v & 0xFFFF))]
                for ch in range(8):
                    chan = flat[32 * ch:32 * (ch + 1)]
                    if any(chan) or b == 0:
                        print(f'  block {b} ch {ch}: ' + ' '.join(f'{s:6d}' for s in chan[:8]), file=file)
        else:
            print(f'{name} core {core} {a:#x}: {len(words)} words', file=file)


def session1():
    """The first session (A in the plan, and a pilot of B): what the WSP shows of itself, then what a cleared
    program and single test steps of our own do to core 1's data memory."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 1 (docs/plans/wsp-probe-milestone.md). Made by scripts/wsp-probe.py session1.',
             '# Outputs unplugged. Core 1 is written to; its program and working RAM are put back at the end.', '']
    add = lines.append
    add('MARK 1   # +0x34 (perhaps the moving base), +0x04 and +0x1E: do they change from read to read?')
    for core in (0, 1):
        for off, n in ((0x34, 2000), (0x04, 200), (0x1E, 200)):
            add(f'READREG {core} {off:#04x} 2 {n}')
    add('WAIT 100')
    for core in (0, 1):
        add(f'READREG {core} 0x34 2 2000')
    add('')
    add('MARK 2   # both programs read back (1.07\'s: keep these results local): how many steps the memory has')
    add('READSTEP 0 0 1536')
    add('READSTEP 1 0 1536')
    add('')
    add('MARK 3   # data memory and working RAM, twice, 100 ms apart')
    for _ in range(2):
        for core in (0, 1):
            add(f'READMEM {core} 0 1024')
            add(f'READMEM {core} 0x3000 192')
        add('WAIT 100')
    add('')
    add('MARK 4   # how wide a data word is: write, read back at once')
    for ix, v in ((0x3F8, 0xFFFFFFFF), (0x3F9, 0x12345678), (0x3FA, 0x00800000), (0x3FB, 0x80000000),
                  (0x3FC, 0x000000FF), (0x3FD, 0x7FFFFF00)):
        add(f'MEM 1 {ix:#05x} {v:#010x}')
        add(f'READMEM 1 {ix:#05x} 1')
    add('')
    add('MARK 5   # which words of core 1\'s data memory its running program writes, in a few us and in 100 ms')
    add(f'FILL 1 0 1024 {marker:#010x}')
    add(f'READDIFF 1 0 1024 {marker:#010x}')
    add('WAIT 100')
    add(f'READDIFF 1 0 1024 {marker:#010x}')
    add('CAPTURE 4')
    add('')
    add('MARK 6   # the program cleared as 1.07 clears it: does anything still write data memory?')
    add('CLEAR 1 0 1536')
    add('SPIN 100000')
    add(f'FILL 1 0 1024 {marker:#010x}')
    add('WAIT 100')
    add(f'READDIFF 1 0 1024 {marker:#010x}')
    add('READREG 1 0x34 2 2000')
    add('CAPTURE 4')
    add('')
    # A pilot of single steps: our own steps, one at a time as step 0 of an otherwise cleared program. Each format
    # (hw0 bits 15-14), with the operand's bits 12-10 at 0, 2 and 4 (the two most used values, and none), reading
    # the word at 0x100 that holds 0x00400000; the coefficient 0x4000 (0.5), scale x1.
    mark = 7
    for fmt in range(4):
        for f in (0, 2, 4):
            hw0, hw1, hw2 = fmt << 14, f << 10 | 0x100, 0x4000
            if fmt == 1:                                      # a second operand, laid out like hw1: 0x101
                hw2 = f << 10 | 0x101
            add(f'MARK {mark}   # step 0 = {hw0:04x} {hw1:04x} {hw2:04x}')
            add('CLEAR 1 0 4')
            add(f'FILL 1 0 1024 {marker:#010x}')
            add('MEM 1 0x100 0x00400000')
            add('MEM 1 0x101 0x00200000')
            add(f'STEP 1 0 {hw0:#06x} {hw1:#06x} {hw2:#06x}')
            add('WAIT 100')
            add(f'READDIFF 1 0 1024 {marker:#010x}')
            add('READSTEP 1 0 1')
            mark += 1
    add('')
    add(f'MARK {mark}   # put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session2():
    """The second session, designed from the first (docs/hardware/wsp.md, "On the chip: probe session 1"): the line
    input as the WSP sends it, the word width again, what the storing step stores, the other values of bits 12-10,
    and the ring the storing step writes: its speed, its direction and its halves."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 2 (docs/plans/wsp-probe-session-2.md). Made by scripts/wsp-probe.py session2.',
             '# Outputs unplugged; music into LINE IN, EXT SOURCE on. Core 1 is written to, and put back at the end.',
             '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def test(comment, steps, readdiff=0x380, wait=True, between=(), after=()):
        """Steps of our own at 0, 1, ... of the cleared program, on a marked data memory with known values to read
        at 0x100/0x101 (in the ring session 1 found) and 0x2F0/0x2F1 (outside it)."""
        new_mark(comment)
        add(f'CLEAR 1 0 {max(4, len(steps))}')
        add(f'FILL 1 0 0x380 {marker:#010x}')
        for ix, v in ((0x100, 0x00400000), (0x101, 0x00200000), (0x2F0, 0x00400000), (0x2F1, 0x00200000)):
            add(f'MEM 1 {ix:#05x} {v:#010x}')
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')
        lines.extend(between)
        if wait:
            add('WAIT 100')
        add(f'READDIFF 1 0 {readdiff:#05x} {marker:#010x}')
        add(f'READSTEP 1 0 {len(steps)}')
        lines.extend(after)

    store = (0x0000, 0x0900, 0x4000)          # session 1's storing step: format 00, bits 12-10 = 2, address 0x100

    new_mark("the line input, with 1.07's programs running: what the WSP sends, and where the input lands")
    add('CAPTURE 8')
    add('READMEM 0 0 1024')
    add('READMEM 1 0 1024')
    add('CAPTURE 8')

    new_mark("the effects core's program cleared: does the line input still come back, and through 0x200-0x243?")
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    add('CAPTURE 8')
    add('READMEM 1 0x200 0x44')

    new_mark('how wide a data word is, in the area nothing else writes once core 1 is cleared; then 0x380-0x3BF')
    for ix, v in ((0x370, 0xFFFFFFFF), (0x371, 0x12345678), (0x372, 0x80000000), (0x373, 0x000000FF),
                  (0x374, 0x7FFFFF00), (0x375, 0xA5C3E1F0), (0x380, 0x12345678), (0x381, 0xABCD0000)):
        add(f'MEM 1 {ix:#05x} {v:#010x}')
    add('READMEM 1 0x370 6')
    add('READMEM 1 0x380 2')
    add('# the 16-bit data port on data memory: two halfwords after setting the index, then read back both ways')
    for ix in (0x376, 0x382):
        add(f'REG 1 0x0c 2 {ix:#05x}')
        add('REG 1 0x0a 2 0xbeef')
        add('REG 1 0x0a 2 0x1234')
        add(f'READMEM 1 {ix:#05x} 2')
        add(f'REG 1 0x0c 2 {ix:#05x}')
        add('READREG 1 0x0a 2 4')
    add('# the 32-bit port: does it step the index on its own?')
    add('REG 1 0x0c 2 0x370')
    add('READREG 1 0x08 4 3')

    # What the storing step stores: one change at a time from session 1's step (it stored 0x00005400 everywhere).
    for comment, step in (
            ('store, coefficient 0', (0x0000, 0x0900, 0x0000)),
            ('store, coefficient 0x2000', (0x0000, 0x0900, 0x2000)),
            ('store, coefficient 0x7FFF', (0x0000, 0x0900, 0x7FFF)),
            ('store, coefficient 0xC000', (0x0000, 0x0900, 0xC000)),
            ('store, scale 1 (bits 14-13)', (0x0000, 0x2900, 0x4000)),
            ('store, scale 3', (0x0000, 0x6900, 0x4000)),
            ('store, bit 15 of the second halfword', (0x0000, 0x8900, 0x4000)),
            ('store, first halfword bit 0', (0x0001, 0x0900, 0x4000)),
            ('store, first halfword bits 3-2', (0x000C, 0x0900, 0x4000)),
            ('store, address 0x080', (0x0000, 0x0880, 0x4000))):
        test(comment, [step])
    for comment, read in (('a read first: bits 12-10 = 4 and bit 15, from 0x2F0 (0x00400000)', 0x92F0),
                          ('a read first: bits 12-10 = 0 and bit 15, from 0x2F0', 0x82F0),
                          ('a read first: bits 12-10 = 4 without bit 15, from 0x2F0', 0x12F0)):
        test(comment + '; then the store', [(0x0000, read, 0x4000), store])

    # Bits 12-10 at the values session 1 didn't try.
    for f in (1, 3, 5, 6, 7):
        test(f'format 00, bits 12-10 = {f}, address 0x100', [(0x0000, f << 10 | 0x100, 0x4000)])
    for f in (1, 3, 5, 6, 7):
        test(f'format 01, bits 12-10 = {f}, addresses 0x100 and 0x101', [(0x4000, f << 10 | 0x100, f << 10 | 0x101)])

    # The ring: the store runs for a while, then step 0 is cleared, which stops it. The words written are those
    # the ring passed; how many grows with the time it ran (busy loops, against the CPU's clock), and where they
    # are says which way it goes from 0x100.
    for loops in (0, 3000, 30000, 300000):
        test(f'the ring: store, {loops} busy loops, then stop', [store], readdiff=0x200, wait=False,
             between=[f'SPIN {loops}', 'CLEAR 1 0 1'])
    test('the ring above 0x200: the store at address 0x300', [(0x0000, 0x0B00, 0x4000)], readdiff=0x380,
         after=['CAPTURE 16'])
    test('the ring at 0x3C0 (reads as 0): does what is stored there come out? 16 blocks, one turn of the ring',
         [(0x0000, 0x0BC0, 0x4000)], readdiff=0x380, after=['CAPTURE 16'])

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session3():
    """The third session, designed from the second (docs/hardware/wsp.md, "On the chip: probe session 2"): what
    the stores with bits 12-10 = 1 and 3 write, which way the ring turns, the word width and the 16-bit port below
    0x200, and how CPU accesses above 0x1FF fail. All on core 1 with its program cleared."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 3 (docs/plans/wsp-probe-session-3.md). Made by scripts/wsp-probe.py session3.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def test(comment, steps, values, between=('WAIT 100',)):
        """Steps of our own at 0, 1, ... of the cleared program, on 0x000-0x1FF (where CPU writes hold) marked,
        with `values` written over the marker; then what differs from the marker there."""
        new_mark(comment)
        add(f'CLEAR 1 0 {max(4, len(steps))}')
        add(f'FILL 1 0 0x200 {marker:#010x}')
        for ix, v in values:
            add(f'MEM 1 {ix:#05x} {v:#010x}')
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')
        lines.extend(between)
        add(f'READDIFF 1 0 0x200 {marker:#010x}')
        add(f'READSTEP 1 0 {len(steps)}')

    new_mark("core 1's program cleared: nothing of ours runs until the stores below")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    new_mark('the word width and the ports, below 0x200')
    for ix, v in ((0x1F0, 0xFFFFFFFF), (0x1F1, 0x12345678), (0x1F2, 0x80000000), (0x1F3, 0x000000FF),
                  (0x1F4, 0x7FFFFF00), (0x1F5, 0xA5C3E1F0)):
        add(f'MEM 1 {ix:#05x} {v:#010x}')
    add('READMEM 1 0x1f0 6')
    add('# the 32-bit port read three times after one index: does it step?')
    add('REG 1 0x0c 2 0x1f0')
    add('READREG 1 0x08 4 3')
    add('# two halfwords at +0x0A after one index: one word or two, and what goes in the high half?')
    add('REG 1 0x0c 2 0x1f8')
    add('REG 1 0x0a 2 0xbeef')
    add('REG 1 0x0a 2 0x1234')
    add('READMEM 1 0x1f8 2')
    add('# +0x08 as a halfword, then +0x0A: the high half from +0x08?')
    add('REG 1 0x0c 2 0x1fa')
    add('REG 1 0x08 2 0xaaaa')
    add('REG 1 0x0a 2 0xbbbb')
    add('READMEM 1 0x1fa 1')
    add('# +0x08 alone as a halfword: does it write?')
    add('MEM 1 0x1fb 0x55555555')
    add('REG 1 0x0c 2 0x1fb')
    add('REG 1 0x08 2 0xcccc')
    add('READMEM 1 0x1fb 1')
    add('# reading halfwords: +0x08 then +0x0A, +0x0A alone')
    add('MEM 1 0x1fc 0x11223344')
    add('REG 1 0x0c 2 0x1fc')
    add('READREG 1 0x08 2 1')
    add('READREG 1 0x0a 2 1')
    add('REG 1 0x0c 2 0x1fc')
    add('READREG 1 0x0a 2 2')

    # How CPU accesses fail: 50 writes each read back at once, at 0x0F0 (they hold), 0x2F0 (they don't always) and
    # 0x3A0 (the 16-bit area); at 0x2F0 also again after a pause, for writes that land late.
    for ix, label, again in ((0x0F0, 'below 0x200', False), (0x2F0, 'above 0x1FF', True),
                             (0x3A0, 'in the 16-bit area', False)):
        new_mark(f'50 writes at {ix:#05x} ({label}), each read back at once' + (', then after a pause' if again else ''))
        for i in range(1, 51):
            add(f'MEM 1 {ix:#05x} {i << 24 | i << 16 | i << 8 | i:#010x}')
            add(f'READMEM 1 {ix:#05x} 1')
            if again:
                add('SPIN 10000')
                add(f'READMEM 1 {ix:#05x} 1')
    new_mark('one word above 0x1FF written three times, then read 50 times')
    for _ in range(3):
        add('MEM 1 0x2f8 0x13572468')
    for _ in range(50):
        add('READMEM 1 0x2f8 1')

    # What the stores with bits 12-10 = 1 and 3 write, from session 2: 0x00200000 and 0x11E3C000. One change at a
    # time from distinct words at 0x100 and 0x101.
    base = [(0x100, 0x00400000), (0x101, 0x00300000)]
    for f in (1, 3):
        st = f << 10
        for comment, step, values in (
                ('0x100 = 0x00400000, 0x101 = 0x00300000', (0x0000, st | 0x100, 0x4000), base),
                ('0x100 = 0x00100000 instead', (0x0000, st | 0x100, 0x4000), [(0x100, 0x00100000), (0x101, 0x00300000)]),
                ('coefficient 0x2000 instead of 0x4000', (0x0000, st | 0x100, 0x2000), base),
                ('address 0x080, with 0x080 = 0x00600000 and 0x081 = 0x00500000',
                 (0x0000, st | 0x080, 0x4000), base + [(0x080, 0x00600000), (0x081, 0x00500000)]),
                ('format 10', (0x8000, st | 0x100, 0x4000), base),
                ('format 11', (0xC000, st | 0x100, 0x4000), base)):
            test(f'store, bits 12-10 = {f}: {comment}', [step], values)
        test(f'store, bits 12-10 = {f}, after a read of 0x1F0 (0x00700000) with bit 15 and coefficient 0x4000',
             [(0x0000, 0x81F0, 0x4000), (0x0000, st | 0x100, 0x4000)], base + [(0x1F0, 0x00700000)])
    test('store, bits 12-10 = 1, as in the first run: the same value again?', [(0x0000, 0x0500, 0x4000)], base)

    # Which way the ring turns: one store, then the other, then stop. The runs of their two values, in order.
    for loops in (30000, 30000, 100000):
        test(f'the ring: bits 12-10 = 1 for {loops} loops, then 3 for {loops}, then stop',
             [(0x0000, 0x0500, 0x4000)], base,
             between=[f'SPIN {loops}', 'STEP 1 0 0x0000 0x0d00 0x4000', f'SPIN {loops}', 'CLEAR 1 0 1'])

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session4():
    """The fourth session, designed from the third (docs/hardware/wsp.md, "On the chip: probe session 3"): what sets
    the value a store writes (a read step of each kind before it, from words set in both banks), which way the ring
    turns (read while it grows), how often the two banks of 0x200-0x37F swap, and which bank the DSP sees."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 4 (docs/plans/wsp-probe-session-4.md). Made by scripts/wsp-probe.py session4.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    store = (0x0000, 0x0500, 0x4000)            # bits 12-10 = 1, format 00, address 0x100 (in the ring)

    def test(comment, steps, between=('WAIT 100',), readdiff=True):
        new_mark(comment)
        add(f'CLEAR 1 0 {max(4, len(steps))}')
        add(f'FILL 1 0 0x200 {marker:#010x}')
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')
        lines.extend(between)
        if readdiff:
            add(f'READDIFF 1 0 0x200 {marker:#010x}')
        add(f'READSTEP 1 0 {len(steps)}')

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    # Words the read steps take, above 0x1FF so the ring doesn't write them and their address doesn't move. The
    # area is two banks that swap: written twelve times, a pause between, each lands in both.
    sources = ((0x2F0, 0x40000000), (0x2F1, 0x20000000), (0x2F2, 0x10000000), (0x2F3, 0xC0000000),
               (0x300, 0x77777777))
    new_mark('known words in both banks at 0x2F0-0x2F3 and 0x300, one in one bank at 0x2F8, then read back')
    for _ in range(12):
        for ix, v in sources:
            add(f'MEM 1 {ix:#05x} {v:#010x}')
        add('SPIN 2000')
    add('MEM 1 0x2f8 0x13572468')
    for _ in range(12):
        add('READMEM 1 0x2f0 4')
        add('READMEM 1 0x2f8 1')
        add('READMEM 1 0x300 1')

    # What sets the stored value: a read step of each kind as step 0, the store as step 1.
    def rd(f=0, bit15=True, addr=0x2F0, coef=0x4000, scale=0, fmt=0):
        return (fmt << 14, (0x8000 if bit15 else 0) | scale << 13 | f << 10 | addr, coef)
    test('the store alone, for the value it writes now', [store])
    for comment, read in (
            ('read 0x2F0 (0x40000000), bits 12-10 = 0, bit 15, coefficient 0x4000', rd()),
            ('the same with bits 12-10 = 4', rd(f=4)),
            ('bits 12-10 = 5', rd(f=5)),
            ('bits 12-10 = 6', rd(f=6)),
            ('bits 12-10 = 7', rd(f=7)),
            ('bits 12-10 = 0 without bit 15', rd(bit15=False)),
            ('coefficient 0x2000', rd(coef=0x2000)),
            ('coefficient 0x7FFF', rd(coef=0x7FFF)),
            ('from 0x2F1 (0x20000000)', rd(addr=0x2F1)),
            ('from 0x2F3 (0xC0000000)', rd(addr=0x2F3)),
            ('scale 1', rd(scale=1)),
            ('scale 3', rd(scale=3)),
            ('format 11', rd(fmt=3)),
            ('format 10, without bit 15, coefficient 0x7FFF', rd(fmt=2, bit15=False, coef=0x7FFF))):
        test(f'{comment}; then the store', [read, store])
    test('two reads, 0x2F0 then 0x2F1, then the store: do they add up?', [rd(), rd(addr=0x2F1), store])
    test('read 0x2F0, then the store with bits 12-10 = 2', [rd(), (0x0000, 0x0900, 0x4000)])
    test('read 0x2F0, then the store with bits 12-10 = 3', [rd(), (0x0000, 0x0D00, 0x4000)])
    test('read 0x2F8, written in one bank only: does the value stored alternate?', [rd(addr=0x2F8), store])
    test('the store alone again', [store])

    # Which way the ring turns: read it twice while the store runs; the end of the run that grew.
    for loops in (30000, 30000, 100000):
        test(f'the ring, read while it grows: {loops} loops, read, {loops} more, read', [store], readdiff=False,
             between=[f'SPIN {loops}', f'READDIFF 1 0 0x200 {marker:#010x}', f'SPIN {loops}',
                      f'READDIFF 1 0 0x200 {marker:#010x}', 'CLEAR 1 0 1'])

    # How often the banks swap: 0x2F8 holds its word in one bank; read it 100 times while the store runs, then
    # count the words the ring wrote meanwhile (one a sample).
    for _ in range(2):
        test('100 reads of 0x2F8 while the ring runs: swaps against ring words', [store],
             between=['READMEM 1 0x2f8 1'] * 100 + ['CLEAR 1 0 1'])

    # Which bank the DSP writes: the store at the fixed address 0x300 (0x77777777 in both banks), read 20 times.
    new_mark('the store at 0x300 (a fixed address): read 20 times, one bank or both?')
    add('CLEAR 1 0 4')
    add('STEP 1 0 0x0000 0x0700 0x4000')
    add('WAIT 100')
    for _ in range(20):
        add('READMEM 1 0x300 1')
    add('CLEAR 1 0 1')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session5():
    """The fifth session, designed from the fourth (docs/hardware/wsp.md, "On the chip: probe session 4"): which read
    kinds load the held value and what bit 15 does, what formats 01, 10 and 11 compute, what the stores with bits
    12-10 = 2 and 3 write, and the bank swaps timed in ring words."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 5 (docs/plans/wsp-probe-session-5.md). Made by scripts/wsp-probe.py session5.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def test(comment, steps):
        new_mark(comment)
        add(f'CLEAR 1 0 {max(4, len(steps))}')
        add(f'FILL 1 0 0x200 {marker:#010x}')
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')
        add('WAIT 100')
        add(f'READDIFF 1 0 0x200 {marker:#010x}')
        add(f'READSTEP 1 0 {len(steps)}')

    def rd(f=4, bit15=True, addr=0x2F0, coef=0x4000, scale=0, fmt=0):
        return (fmt << 14, (0x8000 if bit15 else 0) | scale << 13 | f << 10 | addr, coef)

    def store(f=1):
        return (0x0000, f << 10 | 0x100, 0x4000)

    reset = rd(addr=0x2F2)          # loads 0x10000000; its product, x 0.5, is 0x08000000

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    # Words the reads take, above 0x1FF (fixed addresses, not in the ring), written twelve times so each lands in
    # both banks; 0x2F8 then once more with another word, which lands in one bank only.
    sources = ((0x2F0, 0x40000000), (0x2F1, 0x20000000), (0x2F2, 0x10000000), (0x2F3, 0xC0000000),
               (0x2F4, 0x08000000), (0x2F8, 0x7F000000))
    new_mark('known words in both banks at 0x2F0-0x2F4 and 0x2F8; then 0x2F8 once more, in one bank; read back')
    for _ in range(12):
        for ix, v in sources:
            add(f'MEM 1 {ix:#05x} {v:#010x}')
        add('SPIN 2000')
    add('MEM 1 0x2f8 0x13572468')
    for _ in range(12):
        add('READMEM 1 0x2f0 5')
        add('READMEM 1 0x2f8 1')

    test('the store alone, for the value left over', [store()])
    test('the reset alone, then the store: 0x10000000 x 0.5', [reset, store()])

    # Which kinds load, and what bit 15 does: the reset, then a read of 0x2F0 (0x40000000), then the store. A kind
    # that loads gives 0x40000000 times something; one that doesn't, the reset's 0x10000000.
    for f in (0, 4, 5, 6, 7):
        for bit15 in (True, False):
            test(f'the reset, then a read of 0x2F0 with bits 12-10 = {f}, bit 15 {"set" if bit15 else "clear"}; '
                 'the store', [reset, rd(f=f, bit15=bit15), store()])

    # Format 01: a second operand in the third halfword (bits 12-10 and an address), no coefficient.
    for comment, hw1, hw2 in (
            ('0x2F0 and 0x2F1, both bits 12-10 = 4, bit 15', 0x8000 | 4 << 10 | 0x2F0, 4 << 10 | 0x2F1),
            ('the same, bit 15 clear', 4 << 10 | 0x2F0, 4 << 10 | 0x2F1),
            ('0x2F0 with 4, 0x2F1 with 0, bit 15', 0x8000 | 4 << 10 | 0x2F0, 0x2F1),
            ('0x2F0 with 0, 0x2F1 with 4, bit 15', 0x8000 | 0x2F0, 4 << 10 | 0x2F1),
            ('0x2F2 and 0x2F3 (0x10000000 and 0xC0000000), both 4, bit 15', 0x8000 | 4 << 10 | 0x2F2,
             4 << 10 | 0x2F3)):
        test(f'the reset, then format 01: {comment}; the store', [reset, (0x4000, hw1, hw2), store()])
    test('the reset, then format 11, bits 12-10 = 4, bit 15, 0x2F0, coefficient 0x4000; the store',
         [reset, rd(fmt=3), store()])
    test('the reset, then format 11 with coefficient 0x2000; the store', [reset, rd(fmt=3, coef=0x2000), store()])
    test('the reset, then format 10, bits 12-10 = 4, 0x2F0, third halfword 0x7FFF; the store',
         [reset, rd(fmt=2, bit15=False, coef=0x7FFF), store()])
    test('the reset, then format 10 with third halfword 0; the store', [reset, rd(fmt=2, bit15=False, coef=0), store()])

    # The other two stores: after one product, and after two (0x10000000 x 0.5, then 0x40000000 x 0.5).
    for f in (2, 3):
        test(f'the reset, then the store with bits 12-10 = {f}', [reset, store(f)])
        test(f'the reset, a read of 0x2F0, then the store with bits 12-10 = {f}: the previous product?',
             [reset, rd(), store(f)])

    # The banks, timed in ring words: a loading read of 0x2F8 (one bank 0x13572468, the other 0x7F000000), then the
    # store. Each ring word holds what was read that sample.
    for _ in range(2):
        test('a read of 0x2F8 (a different word in each bank), then the store: the words alternate with the banks',
             [rd(addr=0x2F8), store()])

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session6():
    """The sixth session, designed from the fifth (docs/hardware/wsp.md, "On the chip: probe session 5"): what the
    first halfword's bits 13-0 do to a product, what format 01 computes with bit 15 clear, what sets the registers
    the stores with bits 12-10 = 2 and 3 write, and how the CPU's side of the two banks follows the chip's."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 6 (docs/plans/wsp-probe-session-6.md). Made by scripts/wsp-probe.py session6.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def test(comment, steps, between=('WAIT 100',)):
        new_mark(comment)
        add(f'CLEAR 1 0 {max(4, len(steps))}')
        add(f'FILL 1 0 0x200 {marker:#010x}')
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')
        lines.extend(between)
        add(f'READDIFF 1 0 0x200 {marker:#010x}')
        add(f'READSTEP 1 0 {len(steps)}')

    def load(addr, coef=0x4000, hw0=0x0000):
        """A load (bits 12-10 = 4) with bit 15 clear: it multiplies the word it loads, at once."""
        return (hw0, 4 << 10 | addr, coef)

    def store(f=1):
        return (0x0000, f << 10 | 0x100, 0x4000)

    reset = load(0x2F5)             # 0x60000000 x 0.5: the product 0x30000000

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    sources = ((0x2F0, 0x40000000), (0x2F1, 0x10000000), (0x2F3, 0x20000000), (0x2F4, 0xC0000000),
               (0x2F5, 0x60000000), (0x2F8, 0x7F000000))
    new_mark('known words in both banks at 0x2F0-0x2F5 and 0x2F8; then 0x2F8 once more, in one bank; read back')
    for _ in range(12):
        for ix, v in sources:
            add(f'MEM 1 {ix:#05x} {v:#010x}')
        add('SPIN 2000')
    add('MEM 1 0x2f8 0x13572468')
    for _ in range(12):
        add('READMEM 1 0x2f0 6')
        add('READMEM 1 0x2f8 1')

    # The first halfword's bits 13-0, one at a time, on a load after the reset: 0x40000000 x 0.5 = 0x20000000 with
    # none, after the reset's product 0x30000000 (a sum would give 0x50000000, a difference 0x10000000 or the
    # reverse).
    test('the reset, then the store: 0x60000000 x 0.5', [reset, store()])
    test('the reset, then a load of 0x2F0 (0x40000000 x 0.5), first halfword 0; the store',
         [reset, load(0x2F0), store()])
    for bit in range(14):
        test(f'the reset, then the load with first-halfword bit {bit} set; the store',
             [reset, load(0x2F0, hw0=1 << bit), store()])

    # Format 01 with bit 15 clear: 0x2F0 = 0x40000000 and 0x2F1 = 0x10000000. The second word as it is gives
    # 0x10000000, the first x 0.5 0x20000000, the first as it is 0x40000000, the sum 0x50000000, the product of the
    # two 0x08000000, and nothing new the reset's 0x30000000.
    for comment, hw1, hw2 in (
            ('0x2F0 and 0x2F1, both kind 4', 4 << 10 | 0x2F0, 4 << 10 | 0x2F1),
            ('swapped: 0x2F1 and 0x2F0', 4 << 10 | 0x2F1, 4 << 10 | 0x2F0),
            ('0x2F0 kind 4, 0x2F1 kind 0', 4 << 10 | 0x2F0, 0x2F1),
            ('0x2F0 kind 0, 0x2F1 kind 4', 0x2F0, 4 << 10 | 0x2F1),
            ('both kind 0', 0x2F0, 0x2F1),
            ('0x2F3 and 0x2F4 (0x20000000 and 0xC0000000), both kind 4', 4 << 10 | 0x2F3, 4 << 10 | 0x2F4),
            ('0x2F0 and 0x2F1, both kind 4, scale 1', 1 << 13 | 4 << 10 | 0x2F0, 4 << 10 | 0x2F1)):
        test(f'the reset, then format 01 with bit 15 clear: {comment}; the store',
             [reset, (0x4000, hw1, hw2), store()])

    # What sets the registers the stores with bits 12-10 = 2 and 3 write: format 01 and format 10 before them.
    for comment, step in (
            ('format 01, 0x2F0 and 0x2F1, both kind 4, bit 15 clear', (0x4000, 4 << 10 | 0x2F0, 4 << 10 | 0x2F1)),
            ('format 01, the same with bit 15 set', (0x4000, 0x8000 | 4 << 10 | 0x2F0, 4 << 10 | 0x2F1)),
            ('format 10, kind 4, 0x2F0, third halfword 0x7FFF', (0x8000, 4 << 10 | 0x2F0, 0x7FFF))):
        for f in (2, 3):
            test(f'the reset, then {comment}; the store with bits 12-10 = {f}', [reset, step, store(f)])

    # The CPU's side of the banks: 0x2F8 holds 0x13572468 in one bank and 0x7F000000 in the other. 200 reads with
    # the chip idle; then 200 while a step loads 0x2F8 each sample and the store puts it in the ring, which shows
    # the chip's side of the same moments.
    new_mark("200 reads of 0x2F8 with core 1's program idle")
    add('CLEAR 1 0 4')
    for _ in range(200):
        add('READMEM 1 0x2f8 1')
    test('200 reads of 0x2F8 while the chip loads it each sample and stores it in the ring',
         [load(0x2F8), store()], between=['READMEM 1 0x2f8 1'] * 200 + ['CLEAR 1 0 2'])

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session7():
    """The seventh session, designed from the sixth (docs/hardware/wsp.md, "On the chip: probe session 6"): a step
    writes its product only with bit 15 set, from the word held before its own load. Each test opens with such a
    step giving a known product. It asks what the first halfword's bits do, what formats 01, 10 and 11 compute and
    load, what fills the registers the stores with bits 12-10 = 2 and 3 write, and the CPU's side of the banks
    against the chip's."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 7 (docs/plans/wsp-probe-session-7.md). Made by scripts/wsp-probe.py session7.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def test(comment, steps, between=('WAIT 100',)):
        new_mark(comment)
        add(f'CLEAR 1 0 {max(4, len(steps))}')
        add(f'FILL 1 0 0x200 {marker:#010x}')
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')
        lines.extend(between)
        add(f'READDIFF 1 0 0x200 {marker:#010x}')
        add(f'READSTEP 1 0 {len(steps)}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, fmt=0, scale=0):
        return (fmt << 14 | hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(f=1):
        return (0x0000, f << 10 | 0x100, 0x4000)

    # The base: loads 0x2F5 (0x60000000) and, bit 15 set, writes the word held from the sample before x 0.5. As the
    # only load of the program, it holds 0x60000000 and writes 0x30000000.
    base = step(kind=4, addr=0x2F5)
    # A step that only multiplies what is held, x 0.5: after a load of 0x2F0 it writes 0x20000000, of 0x2F1
    # 0x08000000, and with no new load 0x30000000.
    held = step(kind=0, addr=0x2F0)

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    sources = ((0x2F0, 0x40000000), (0x2F1, 0x10000000), (0x2F5, 0x60000000), (0x2F8, 0x7F000000))
    new_mark('known words in both banks at 0x2F0, 0x2F1, 0x2F5 and 0x2F8; then 0x2F8 once more, in one bank')
    for _ in range(12):
        for ix, v in sources:
            add(f'MEM 1 {ix:#05x} {v:#010x}')
        add('SPIN 2000')
    add('MEM 1 0x2f8 0x13572468')
    for _ in range(12):
        add('READMEM 1 0x2f0 2')
        add('READMEM 1 0x2f5 1')
        add('READMEM 1 0x2f8 1')

    test('the base, then the store: 0x60000000 x 0.5 = 0x30000000', [base, store()])

    # The first halfword's bits on a step that reads 0x2F0 (0x40000000) without loading it, coefficient 0x1000
    # (x 0.125): its product is 0x0C000000. The result tells the operation apart: the product alone 0x0C000000,
    # added to the base's 0x3C000000, the base less it 0x24000000, it less the base 0xDC000000, negated
    # 0xF4000000, the base kept 0x30000000, negated 0xD0000000, cleared 0.
    for bit15 in (True, False):
        b = 'set' if bit15 else 'clear'
        test(f'the base, then a step with bit 15 {b}, x 0.125, first halfword 0; the store',
             [base, step(bit15=bit15, coef=0x1000), store()])
        for bit in range(14):
            test(f'the base, then the step with bit 15 {b} and first-halfword bit {bit}; the store',
                 [base, step(bit15=bit15, coef=0x1000, hw0=1 << bit), store()])

    # Formats with bit 15 set, after the base (0x60000000 held, 0x30000000 written). Each also with the held-value
    # step after it, which shows what it loaded: 0x2F0 gives 0x20000000, 0x2F1 0x08000000, none 0x30000000.
    for comment, st in (
            ('format 11, reading 0x2F0 without loading, x 0.125', step(fmt=3, coef=0x1000)),
            ('format 11, loading 0x2F0, x 0.125', step(fmt=3, kind=4, coef=0x1000)),
            ('format 10, loading 0x2F0, third halfword 0x1000', step(fmt=2, kind=4, coef=0x1000)),
            ('format 01, 0x2F0 and 0x2F1, both kind 4', (0x4000, 0x8000 | 4 << 10 | 0x2F0, 4 << 10 | 0x2F1)),
            ('format 01, 0x2F0 and 0x2F1, both kind 0', (0x4000, 0x8000 | 0x2F0, 0x2F1))):
        test(f'the base, then {comment}; the store', [base, st, store()])
        test(f'the base, then {comment}; the held-value step; the store', [base, st, held, store()])
    test('the base, then format 01, 0x2F0 and 0x2F1, both kind 4, bit 15 clear; the held-value step; the store',
         [base, (0x4000, 4 << 10 | 0x2F0, 4 << 10 | 0x2F1), held, store()])

    # The stores with bits 12-10 = 2 and 3, after the base and a step with first-halfword bit 0, 1 or 2 (or none),
    # bit 15 clear.
    for f in (2, 3):
        for hw0 in (0, 1, 2, 4):
            test(f'the base, then a step with first-halfword {hw0:#x}, bit 15 clear; the store with bits 12-10 = {f}',
                 [base, step(bit15=False, coef=0x1000, hw0=hw0), store(f)])

    # The banks: a load of 0x2F8 with bit 15 set writes the word held from the sample before x 0.5, so the ring
    # alternates with the chip's banks (session 5). 200 CPU reads of 0x2F8 at the same time.
    test('200 reads of 0x2F8 while a bit 15 load of it fills the ring',
         [step(kind=4, addr=0x2F8), store()], between=['READMEM 1 0x2f8 1'] * 200 + ['CLEAR 1 0 2'])

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session8():
    """The eighth session, designed from the seventh (docs/hardware/wsp.md, "On the chip: probe session 7"): all
    sixteen values of the first halfword's bits 3-0, what the values of bits 2 and 3 depend on, where a store goes
    after format 11, and what format 10 reads."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 8 (docs/plans/wsp-probe-session-8.md). Made by scripts/wsp-probe.py session8.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def put(steps):
        add(f'CLEAR 1 0 {max(4, len(steps))}')
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    def test(comment, steps):
        new_mark(comment)
        add(f'FILL 1 0 0x200 {marker:#010x}')
        put(steps)
        add('WAIT 100')
        add(f'READDIFF 1 0 0x200 {marker:#010x}')
        add(f'READSTEP 1 0 {len(steps)}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, fmt=0):
        return (fmt << 14 | hw0, (0x8000 if bit15 else 0) | kind << 10 | addr, coef)

    def store(addr=0x100):
        return (0x0000, 1 << 10 | addr, 0x4000)

    base = step(kind=4, addr=0x2F5)     # writes 0x60000000 x 0.5 = 0x30000000, and holds 0x60000000
    held = step()                       # writes what is held x 0.5

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    sources = ((0x2F0, 0x40000000), (0x2F1, 0x10000000), (0x2F5, 0x60000000), (0x2F6, 0x08000000))
    new_mark('known words in both banks at 0x2F0, 0x2F1, 0x2F5 and 0x2F6; read back')
    for _ in range(12):
        for ix, v in sources:
            add(f'MEM 1 {ix:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(4):
        add('READMEM 1 0x2f0 7')

    # Bits 3-0, every value, on a step after the base that reads 0x2F0 without loading, x 0.125: as in session 7,
    # its product is 0x0C000000, and the base's 0x30000000 stays when nothing writes.
    for bit15 in (True, False):
        for v in range(16):
            test(f'the base, then a step with bit 15 {"set" if bit15 else "clear"} and first-halfword bits 3-0 = '
                 f'{v}; the store', [base, step(bit15=bit15, coef=0x1000, hw0=v), store()])

    # Bits 2 and 3 (0xFFFFFC80 and 0x0245AD40 in session 7) with one thing changed at a time: the held word
    # (0x08000000 for 0x60000000), the coefficient (0x4000 for 0x1000), the address (0x2F1 for 0x2F0), or a load.
    for v in (4, 8):
        test(f'bits 3-0 = {v}, bit 15 set, after a base holding 0x08000000 instead',
             [step(kind=4, addr=0x2F6), step(coef=0x1000, hw0=v), store()])
        test(f'bits 3-0 = {v}, bit 15 set, coefficient 0x4000 instead', [base, step(coef=0x4000, hw0=v), store()])
        test(f'bits 3-0 = {v}, bit 15 set, address 0x2F1 instead',
             [base, step(addr=0x2F1, coef=0x1000, hw0=v), store()])
        test(f'bits 3-0 = {v}, bit 15 set, loading 0x2F0', [base, step(kind=4, coef=0x1000, hw0=v), store()])

    # Format 11, with data memory filled with the marker around the words the steps read (0x2F0-0x2FF), four
    # times so it lands in both banks, and read back twice: where does the store write?
    f11 = step(fmt=3, coef=0x1000)
    for comment, steps in (
            ('the base, format 11, the store (as session 7: the ring written)', [base, f11, store()]),
            ('the base, format 11, the held-value step, the store (session 7: nothing in the ring)',
             [base, f11, held, store()]),
            ('the base, format 11, the held-value step with bit 15 clear, the store',
             [base, f11, step(bit15=False), store()]),
            ('the base, format 11, two held-value steps, the store', [base, f11, held, held, store()]),
            ('the base, format 11, the store, the held-value step', [base, f11, store(), held]),
            ('the base, format 11 loading 0x2F0, the store (session 7: 0 in the ring)',
             [base, step(fmt=3, kind=4, coef=0x1000), store()])):
        new_mark(f'{comment}; all of data memory but 0x2F0-0x2FF searched')
        for _ in range(4):
            add(f'FILL 1 0 0x2f0 {marker:#010x}')
            add(f'FILL 1 0x300 0x80 {marker:#010x}')
            add('SPIN 2000')
        put(steps)
        add('WAIT 100')
        add(f'READDIFF 1 0 0x2f0 {marker:#010x}')
        add(f'READDIFF 1 0x300 0x80 {marker:#010x}')
        add('SPIN 2000')                # the two banks of 0x200-0x37F, again
        add(f'READDIFF 1 0x200 0xf0 {marker:#010x}')
        add(f'READDIFF 1 0x300 0x80 {marker:#010x}')
        add('READMEM 1 0x2f0 16')
        add(f'READSTEP 1 0 {len(steps)}')

    # Format 10: the ring filled with 32 blocks of 16 words, block b holding (b + 1) << 24, and no store into the
    # ring. Format 10 loads, the held-value step multiplies what it loaded x 0.5, and the store writes that at
    # 0x300 (fixed). 0x300 read 30 times, about 7 samples apart: which block, which way, how scaled.
    new_mark('the ring filled with 32 blocks of 16 words, block b holding (b + 1) << 24; read back')
    for b in range(32):
        add(f'FILL 1 {16 * b:#05x} 16 {(b + 1) << 24:#010x}')
    add('READMEM 1 0 0x200')
    for comment, st in (('format 10 at 0x2F0, third halfword 0x1000', step(fmt=2, kind=4, coef=0x1000)),
                        ('format 10 at 0x000, third halfword 0x1000', step(fmt=2, kind=4, addr=0x000, coef=0x1000)),
                        ('format 10 at 0x2F0, third halfword 0x4000', step(fmt=2, kind=4, coef=0x4000))):
        new_mark(f'{comment}, the held-value step, the store at 0x300; 0x300 read 30 times')
        put([st, held, store(0x300)])
        add('WAIT 10')
        for _ in range(30):
            add('READMEM 1 0x300 1')
            add('SPIN 7000')
        add('READSTEP 1 0 3')
    new_mark('the ring read back after the format 10 tests')
    add('CLEAR 1 0 4')
    add('READMEM 1 0 0x200')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session9():
    """The ninth session, designed from the eighth (docs/hardware/wsp.md, "On the chip: probe session 8"): where
    format 11 jumps and on what condition, what format 10 writes into the ring and where, and how the values of
    first-halfword bits 3-0 = 4 and 12 scale. Every test clears the program before it fills memory."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 9 (docs/plans/wsp-probe-session-9.md). Made by scripts/wsp-probe.py session9.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def put(steps):
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, fmt=0, scale=0):
        return (fmt << 14 | hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr=0x100):
        return (0x0000, 1 << 10 | addr, 0x4000)

    def fixed_marker(start, count):
        """The marker at fixed addresses (above 0x1FF), three times so it lands in both banks."""
        for _ in range(3):
            add(f'FILL 1 {start:#05x} {count:#x} {marker:#010x}')
            add('SPIN 2000')

    nop = (0x0000, 0x0000, 0x0000)
    base = step(kind=4, addr=0x2F5)     # writes 0x30000000 and holds 0x60000000

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    sources = ((0x2F0, 0x40000000), (0x2F1, 0x10000000), (0x2F3, 0xC0000000), (0x2F5, 0x60000000),
               (0x2F6, 0x08000000), (0x2F7, 0x00000000))
    new_mark('known words in both banks at 0x2F0-0x2F7; read back')
    for _ in range(12):
        for ix, v in sources:
            add(f'MEM 1 {ix:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(4):
        add('READMEM 1 0x2f0 8')

    # Format 11's target: the base, format 11 (bit 15 set, x 0.5: it writes 0x30000000 too) with its address field
    # set to T, an empty step (its delay slot, as session 8 suggests), then stores at 0x300, 0x310, 0x320 and
    # 0x330 (steps 3 to 6). Which of the four are written shows where the pass went on.
    for comment, f11 in (('no format 11: an empty step instead', nop),) + tuple(
            (f'format 11 with address field {t:#x}', step(fmt=3, addr=t)) for t in (3, 4, 5, 6, 7, 0x2F0, 0)):
        new_mark(f'the base, {comment}, an empty step, stores at 0x300, 0x310, 0x320, 0x330 (steps 3-6)')
        add('CLEAR 1 0 8')
        fixed_marker(0x300, 0x40)
        put([base, f11, nop] + [store(0x300 + 0x10 * n) for n in range(4)])
        add('WAIT 10')
        add('READMEM 1 0x300 0x40')
        add('SPIN 2000')
        add('READMEM 1 0x300 0x40')
        add('READSTEP 1 0 7')

    # Format 11's condition: bits 12-10 = 0 to 7, after a step that leaves a positive, zero or negative result
    # (a load of 0x2F5, 0x2F7 or 0x2F3, x 0.5); format 11 (x 0.5 of the same word) jumps to step 4. 0x300 (step 3)
    # written means no jump; 0x310 (step 4) is written either way.
    for sign, addr in (('positive', 0x2F5), ('zero', 0x2F7), ('negative', 0x2F3)):
        for k in range(8):
            new_mark(f'a {sign} result, format 11 with bits 12-10 = {k} to step 4; stores at 0x300 and 0x310')
            add('CLEAR 1 0 8')
            fixed_marker(0x300, 0x11)
            put([step(kind=4, addr=addr), (0xC000, 0x8000 | k << 10 | 4, 0x4000), nop, store(0x300), store(0x310)])
            add('WAIT 10')
            add('READMEM 1 0x300 0x11')
            add('SPIN 2000')
            add('READMEM 1 0x300 0x11')

    # What format 10 writes: the ring filled with 32 blocks of 16 words, block b holding (b + 1) << 24, then format
    # 10 run alone (or after the base), and the ring read twice while it runs, about 85 samples apart.
    for comment, steps in (
            ('format 10 alone: loading, at 0x000, bit 15 clear, third halfword 0', [step(fmt=2, kind=4, bit15=False,
                                                                                    addr=0x000, coef=0)]),
            ('format 10 alone, bit 15 set, third halfword 0x4000', [step(fmt=2, kind=4, addr=0x000)]),
            ('the base, then format 10 as the first', [base, step(fmt=2, kind=4, bit15=False, addr=0x000, coef=0)]),
            ('format 10 alone at 0x080', [step(fmt=2, kind=4, bit15=False, addr=0x080, coef=0)]),
            ('format 10 alone, not loading (bits 12-10 = 0)', [step(fmt=2, bit15=False, addr=0x000, coef=0)])):
        new_mark(f'{comment}; the ring of 32 blocks read twice while it runs')
        add('CLEAR 1 0 4')
        for b in range(32):
            add(f'FILL 1 {16 * b:#05x} 16 {(b + 1) << 24:#010x}')
        put(steps)
        add('SPIN 100000')
        add('READMEM 1 0 0x200')
        add('SPIN 100000')
        add('READMEM 1 0 0x200')
        add('CLEAR 1 0 4')

    # Bits 3-0 = 4 (session 8: the coefficient x -7168) and 12 (the product x 0.5), after the base, on a step
    # reading 0x2F0 without loading, with other coefficients and scales; the store into the ring.
    for v, comment, st in (
            (4, 'coefficient 0x1000, as session 8 (-896)', step(coef=0x1000, hw0=4)),
            (4, 'coefficient 0x2000', step(coef=0x2000, hw0=4)),
            (4, 'coefficient 0x7FFF', step(coef=0x7FFF, hw0=4)),
            (4, 'coefficient 0x8000', step(coef=0x8000, hw0=4)),
            (4, 'coefficient 0x1000, scale 1', step(coef=0x1000, hw0=4, scale=1)),
            (4, 'coefficient 0x1000, scale 3', step(coef=0x1000, hw0=4, scale=3)),
            (12, 'coefficient 0x2000', step(coef=0x2000, hw0=12)),
            (12, 'coefficient 0x8000', step(coef=0x8000, hw0=12)),
            (12, 'coefficient 0x1000, scale 1', step(coef=0x1000, hw0=12, scale=1))):
        new_mark(f'the base, then bits 3-0 = {v}, bit 15 set, {comment}; the store')
        add('CLEAR 1 0 4')
        add(f'FILL 1 0 0x200 {marker:#010x}')
        put([base, st, store()])
        add('WAIT 100')
        add(f'READDIFF 1 0 0x200 {marker:#010x}')
    new_mark('bits 3-0 = 12 after a base holding 0x08000000, coefficient 0x1000; the store')
    add('CLEAR 1 0 4')
    add(f'FILL 1 0 0x200 {marker:#010x}')
    put([step(kind=4, addr=0x2F6), step(coef=0x1000, hw0=12), store()])
    add('WAIT 100')
    add(f'READDIFF 1 0 0x200 {marker:#010x}')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session10():
    """The tenth session, designed from the ninth (docs/hardware/wsp.md, "On the chip: probe session 9"): what in
    the word at format 11's address makes it skip, how far the skip goes, what zeroed session 8's ring around
    format 10 at 0x2F0, and what sets the value K that first-halfword bits 3-0 = 4 multiply the coefficient by.
    Every test clears the program before it fills memory."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 10 (docs/plans/wsp-probe-session-10.md). Made by scripts/wsp-probe.py session10.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def put(steps, at=0):
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {at + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, fmt=0, scale=0):
        return (fmt << 14 | hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr=0x100):
        return (0x0000, 1 << 10 | addr, 0x4000)

    def fixed_marker(start, count):
        for _ in range(3):
            add(f'FILL 1 {start:#05x} {count:#x} {marker:#010x}')
            add('SPIN 2000')

    def numbered_ring():
        for b in range(32):
            add(f'FILL 1 {16 * b:#05x} 16 {(b + 1) << 24:#010x}')

    nop = (0x0000, 0x0000, 0x0000)
    base = step(kind=4, addr=0x2F5)     # writes 0x30000000 and holds 0x60000000
    kstep = step(coef=0x1000, hw0=4)    # the coefficient 0x1000 x K

    def k_test(comment, before=(), program=None):
        """The base, the K step and the store into the ring, after `before` (records run first, the program
        cleared after them)."""
        new_mark(comment)
        add('CLEAR 1 0 8')
        lines.extend(before)
        add('CLEAR 1 0 8')
        add(f'FILL 1 0 0x200 {marker:#010x}')
        put(program or [base, kstep, store()])
        add('WAIT 100')
        add(f'READDIFF 1 0 0x200 {marker:#010x}')

    def run_first(steps, ring=False):
        out = []
        if ring:
            out += [f'FILL 1 {16 * b:#05x} 16 {(b + 1) << 24:#010x}' for b in range(32)]
        out += [f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}' for n, (hw0, hw1, hw2) in enumerate(steps)]
        return out + ['WAIT 10']

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    sources = ((0x2F0, 0x40000000), (0x2F1, 0x10000000), (0x2F3, 0xC0000000), (0x2F5, 0x60000000),
               (0x2F7, 0x00000000), (0x2F9, 0x00000001), (0x2FA, 0xFFFFFFFF), (0x2FB, 0x80000000))
    new_mark('known words in both banks at 0x2F0-0x2FB; read back')
    for _ in range(12):
        for ix, v in sources:
            add(f'MEM 1 {ix:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(4):
        add('READMEM 1 0x2f0 12')

    # K first, before any format 10 or 11 step of this session, then again, then in other programs.
    k_test('K as the session starts: the base, the K step (coefficient 0x1000, bits 3-0 = 4), the store')
    k_test('the same again, at once')
    k_test('the K step and the store, no base', program=[kstep, store()])
    k_test('the same with coefficient 0x2000 in the K step, the base first',
           program=[base, step(coef=0x2000, hw0=4), store()])
    k_test('the K step again, after that')
    k_test('after format 10 loading at 0x2F0 ran over a numbered ring',
           run_first([step(fmt=2, kind=4, coef=0x1000)], ring=True))
    k_test('after format 10 loading at 0x000 ran over a numbered ring',
           run_first([step(fmt=2, kind=4, addr=0x000, coef=0x1000)], ring=True))
    k_test('after format 11 at 0x2F0 ran (with the base before it)', run_first([base, step(fmt=3)]))
    k_test('after the base and a store at 0x300 ran', run_first([base, store(0x300)]))
    new_mark('format 10 loading at 0x2F0, the K step, the store at 0x300, over a numbered ring; 0x300 read 20 times')
    add('CLEAR 1 0 8')
    numbered_ring()
    put([step(fmt=2, kind=4, coef=0x1000), kstep, store(0x300)])
    add('WAIT 10')
    for _ in range(20):
        add('READMEM 1 0x300 1')
        add('SPIN 7000')
    add('CLEAR 1 0 8')
    k_test('the K step at the end, as at the start')

    # Format 11 pointing at different words, with stores at 0x300, 0x310, 0x320 and 0x330 after an empty step.
    for comment, a in (('0x2F0 (0x40000000), as before', 0x2F0), ('0x2F1 (0x10000000)', 0x2F1),
                       ('0x2F5 (0x60000000)', 0x2F5), ('0x2F9 (1)', 0x2F9), ('0x2F7 (0)', 0x2F7),
                       ('0x2FA (-1)', 0x2FA), ('0x2F3 (0xC0000000)', 0x2F3), ('0x2FB (0x80000000)', 0x2FB),
                       ('0x080 (the ring)', 0x080), ('0x200 (where the input arrives)', 0x200),
                       ('0x380 (the 16-bit area)', 0x380), ('0x3C0 (the zero area)', 0x3C0)):
        new_mark(f'the base, format 11 at {comment}, an empty step, stores at 0x300, 0x310, 0x320, 0x330')
        add('CLEAR 1 0 8')
        fixed_marker(0x300, 0x40)
        put([base, step(fmt=3, addr=a), nop] + [store(0x300 + 0x10 * n) for n in range(4)])
        add('WAIT 10')
        add('READMEM 1 0x300 0x40')
        add('SPIN 2000')
        add('READMEM 1 0x300 0x40')

    # How far format 11 at 0x2F0 skips: a store before it (0x350), stores after it at steps 4-15 (0x300-0x30B),
    # 750-755 (0x360-0x365, around step 0x2F0) and 1530-1535 (0x340-0x345, the end of the program).
    for comment, a, slot in (('at 0x2F7 (0)', 0x2F7, True), ('at 0x2F0', 0x2F0, True),
                             ('at 0x2F0, with no empty step after it', 0x2F0, False)):
        new_mark(f'format 11 {comment}: stores before it, after it, around step 0x2F0 and at the end')
        add('CLEAR 1 0 1536')
        fixed_marker(0x300, 0x70)
        first = [base, store(0x350), step(fmt=3, addr=a)] + ([nop] if slot else [])
        put(first + [store(0x300 + n) for n in range(12)])
        put([store(0x360 + n) for n in range(6)], at=750)
        put([store(0x340 + n) for n in range(6)], at=1530)
        add('WAIT 10')
        add('READMEM 1 0x300 0x70')
        add('SPIN 2000')
        add('READMEM 1 0x300 0x70')
        add('CLEAR 1 0 1536')

    # Format 10 at 0x2F0 over a numbered ring: alone, with the held-value step, with that and the store at 0x300
    # (session 8's program), and the base with the store at 0x300 alone. The ring read twice while it runs.
    held = step()
    f10 = step(fmt=2, kind=4, coef=0x1000)
    for comment, steps in (('format 10 at 0x2F0 alone', [f10]),
                           ('format 10 at 0x2F0, the held-value step', [f10, held]),
                           ("format 10 at 0x2F0, the held-value step, the store at 0x300 (session 8's)",
                            [f10, held, store(0x300)]),
                           ('the base and the store at 0x300 alone', [base, store(0x300)])):
        new_mark(f'{comment}; the numbered ring read twice while it runs')
        add('CLEAR 1 0 8')
        numbered_ring()
        put(steps)
        add('SPIN 100000')
        add('READMEM 1 0 0x200')
        add('SPIN 100000')
        add('READMEM 1 0 0x200')
        add('READMEM 1 0x300 1')
        add('CLEAR 1 0 8')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session11():
    """The eleventh session, designed from how 1.07's programs use the fields (docs/hardware/wsp.md, "How 1.07's
    programs use the fields"): first-halfword bits 6-4 = 7 after a known result (does it add?), format 10 and 11
    in the shapes 1.07 writes, and the boot programs' last step placed early. The field values from 1.07 used here
    were approved for the repo on 2026-12-15. Every test clears the program before it fills memory."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 11 (docs/plans/wsp-probe-session-11.md). Made by scripts/wsp-probe.py session11.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def put(steps, at=0):
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {at + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, fmt=0, scale=0):
        return (fmt << 14 | hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr=0x100):
        return (0x0000, 1 << 10 | addr, 0x4000)

    def fixed_marker(start, count):
        for _ in range(3):
            add(f'FILL 1 {start:#05x} {count:#x} {marker:#010x}')
            add('SPIN 2000')

    def ring_test(comment, steps):
        new_mark(comment)
        add('CLEAR 1 0 8')
        add(f'FILL 1 0 0x200 {marker:#010x}')
        put(steps)
        add('WAIT 100')
        add(f'READDIFF 1 0 0x200 {marker:#010x}')

    nop = (0x0000, 0x0000, 0x0000)
    base = step(kind=4, addr=0x2F5)     # writes 0x30000000 and holds 0x60000000

    def prod(coef, hw0=0x0000, bit15=True):
        """Reads 0x2F0 without loading: its product is the held 0x60000000 x the coefficient."""
        return step(coef=coef, hw0=hw0, bit15=bit15)

    kstep = prod(0x1000, hw0=4)         # 0x1000 x K (sessions 8 to 10)
    end = (0xC000, 3 << 10 | 0x3F1, 0x0000)     # the last step of both boot programs

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    sources = ((0x2F0, 0x40000000), (0x2F1, 0x10000000), (0x2F3, 0xC0000000), (0x2F5, 0x60000000),
               (0x2F6, 0x08000000))
    new_mark('known words in both banks at 0x2F0-0x2F6; read back')
    for _ in range(12):
        for ix, v in sources:
            add(f'MEM 1 {ix:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(4):
        add('READMEM 1 0x2f0 7')

    ring_test('K as the session starts: the base, the K step, the store', [base, kstep, store()])

    # Bits 6-4 = 7 after the base (0x30000000). The products: 0x60000000 x 0.125 = 0x0C000000, x 0.0625 =
    # 0x06000000, x 0.03125 = 0x03000000. If 7 adds, the sums are 0x3C000000, 0x42000000, 0x45000000.
    for comment, steps in (
            ('the base, a product x 0.125 with bits 6-4 = 7; the store', [base, prod(0x1000, 0x70), store()]),
            ('the base, then x 0.125 and x 0.0625, both with bits 6-4 = 7; the store',
             [base, prod(0x1000, 0x70), prod(0x0800, 0x70), store()]),
            ('the base, then x 0.125, x 0.0625 and x 0.03125, all with bits 6-4 = 7; the store',
             [base, prod(0x1000, 0x70), prod(0x0800, 0x70), prod(0x0400, 0x70), store()]),
            ('the base, a step with bits 6-4 = 7 and bit 15 clear; the store',
             [base, prod(0x1000, 0x70, bit15=False), store()]),
            ('the base, bits 6-4 = 7 with bit 10 (as 1.07 often has it); the store',
             [base, prod(0x1000, 0x470), store()]),
            ('the base, bits 6-4 = 7 with bits 12, 10 and 8; the store', [base, prod(0x1000, 0x1570), store()]),
            ('the base, bits 6-4 = 7 with coefficient 0x8000 (-1); the store', [base, prod(0x8000, 0x70), store()]),
            ('the base, bits 6-4 = 7 with coefficient 0x7FFF (saturates?); the store',
             [base, prod(0x7FFF, 0x70), store()]),
            ('the base, bits 6-4 = 6; the store', [base, prod(0x1000, 0x60), store()]),
            ('the base, bits 6-4 = 7 and bits 3-0 = 4; the store', [base, prod(0x1000, 0x74), store()]),
            ('the base, first halfword 0x0474 (1.07\'s most common with bits 3-0 = 4); the store',
             [base, prod(0x1000, 0x474), store()]),
            ('the base, bits 6-4 = 7 and bits 3-0 = 8; the store', [base, prod(0x1000, 0x78), store()]),
            ('the base, bits 3-0 = 8 alone (session 8: 0); the store', [base, prod(0x1000, 0x08), store()]),
            ('a load of 0x2F5 x 0.125 with bits 6-4 = 7 alone, then the store: does the sum grow sample to sample?',
             [step(kind=4, addr=0x2F5, coef=0x1000, hw0=0x70), store()])):
        ring_test(comment, steps)

    # Format 10 as 1.07 writes it, between the base and the held-value step (x 0.5 of what is held), the store at
    # 0x300 (fixed), the ring filled with the marker and searched for what format 10 writes.
    held = step()
    for hw0, addr, hw2 in ((0x8060, 0x006, 0x7FFF), (0x8060, 0x006, 0x0000), (0x8060, 0x008, 0x7FFF),
                           (0x8060, 0x008, 0x0000), (0x8060, 0x009, 0x7FFF), (0x8060, 0x009, 0x0000),
                           (0x80E0, 0x009, 0x7FFF)):
        new_mark(f'the base, format 10 {hw0:#06x} at {addr:#05x} with {hw2:#06x}, the held-value step, the store at '
                 '0x300; the ring searched')
        add('CLEAR 1 0 8')
        add(f'FILL 1 0 0x200 {marker:#010x}')
        put([base, (hw0, addr, hw2), held, store(0x300)])
        add('WAIT 100')
        add(f'READDIFF 1 0 0x200 {marker:#010x}')
        for _ in range(3):
            add('READMEM 1 0x300 1')
            add('SPIN 2000')
    ring_test('K after the format 10 tests: the base, the K step, the store', [base, kstep, store()])

    # The boot programs' last step, placed early: a store before it (0x350), stores after it at steps 3-14
    # (0x300-0x30B), at 750-755 (0x360-0x365) and at 1530-1535 (0x340-0x345).
    for comment, mid in (('an empty step in its place (for comparison)', [nop]), ('the last step', [end]),
                         ('the last step, then an empty step', [end, nop])):
        new_mark(f'the base, a store, {comment}, then stores after it, far after, and at the end')
        add('CLEAR 1 0 1536')
        fixed_marker(0x300, 0x70)
        put([base, store(0x350)] + mid + [store(0x300 + n) for n in range(12)])
        put([store(0x360 + n) for n in range(6)], at=750)
        put([store(0x340 + n) for n in range(6)], at=1530)
        add('WAIT 10')
        add('READMEM 1 0x300 0x70')
        add('SPIN 2000')
        add('READMEM 1 0x300 0x70')
        add('CLEAR 1 0 1536')

    # Format 11 in 1.07's shapes, between the base and stores at 0x300, 0x310, 0x320, 0x330.
    for comment, f11 in (('an empty step (for comparison)', nop), ('format 11 0xC000 at 0x028, coefficient 0',
                                                                    (0xC000, 0x028, 0x0000)),
                         ('format 11 0xC160 at 0x188, coefficient 0x2000', (0xC160, 0x188, 0x2000)),
                         ('format 11 0xE960 at 0x028, coefficient 0', (0xE960, 0x028, 0x0000))):
        new_mark(f'the base, {comment}, stores at 0x300, 0x310, 0x320, 0x330')
        add('CLEAR 1 0 8')
        fixed_marker(0x300, 0x40)
        put([base, f11] + [store(0x300 + 0x10 * n) for n in range(4)])
        add('WAIT 10')
        add('READMEM 1 0x300 0x40')
        add('SPIN 2000')
        add('READMEM 1 0x300 0x40')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session12():
    """The twelfth session, designed from the eleventh (docs/hardware/wsp.md, "On the chip: probe session 11"):
    chains of products ending in stores with bits 12-10 = 2 and 3, as 1.07 writes them (is the sum there?), what
    sets how many steps format 11 skips, and whether K is what format 10 reads. Field values from 1.07 as approved
    on 2026-12-15. Every test clears the program before it fills memory."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 12 (docs/plans/wsp-probe-session-12.md). Made by scripts/wsp-probe.py session12.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def put(steps, at=0):
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {at + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, fmt=0, scale=0):
        return (fmt << 14 | hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr=0x100, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def fixed_marker(start, count):
        for _ in range(3):
            add(f'FILL 1 {start:#05x} {count:#x} {marker:#010x}')
            add('SPIN 2000')

    def ring_test(comment, steps):
        new_mark(comment)
        add('CLEAR 1 0 8')
        add(f'FILL 1 0 0x200 {marker:#010x}')
        put(steps)
        add('WAIT 100')
        add(f'READDIFF 1 0 0x200 {marker:#010x}')

    nop = (0x0000, 0x0000, 0x0000)
    base = step(kind=4, addr=0x2F5)     # writes 0x30000000 and holds 0x60000000

    def prod(coef, hw0=0x0000, bit15=True):
        return step(coef=coef, hw0=hw0, bit15=bit15)

    kstep = prod(0x1000, hw0=4)

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    sources = ((0x2F0, 0x40000000), (0x2F1, 0x10000000), (0x2F3, 0xC0000000), (0x2F5, 0x60000000),
               (0x2F6, 0x08000000))
    new_mark('known words in both banks at 0x2F0-0x2F6; read back')
    for _ in range(12):
        for ix, v in sources:
            add(f'MEM 1 {ix:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(4):
        add('READMEM 1 0x2f0 7')

    # Sums: the base (bits 6-4 = 0: 0x30000000), then products with bits 6-4 = 7 (x 0.125: 0x0C000000, x 0.0625:
    # 0x06000000), then a store with bits 12-10 = 2 or 3. Summed: 0x30000000, 0x3C000000, 0x42000000.
    for f in (2, 3):
        for comment, chain in (
                ('the base alone', [base]),
                ('the base, x 0.125 with bits 6-4 = 7', [base, prod(0x1000, 0x70)]),
                ('the base, x 0.125 and x 0.0625 with bits 6-4 = 7', [base, prod(0x1000, 0x70), prod(0x0800, 0x70)]),
                ('the base, x 0.125 with bits 6-4 = 7 and bit 15 clear', [base, prod(0x1000, 0x70, bit15=False)]),
                ('the base with bits 6-4 = 7 too, x 0.125 with 7', [step(kind=4, addr=0x2F5, hw0=0x70),
                                                                     prod(0x1000, 0x70)])):
            ring_test(f'{comment}; a store with bits 12-10 = {f} into the ring', chain + [store(f=f)])
        new_mark(f'the base, x 0.125 with bits 6-4 = 7; a store with bits 12-10 = {f} at 0x300')
        add('CLEAR 1 0 8')
        fixed_marker(0x300, 1)
        put([base, prod(0x1000, 0x70), store(0x300, f)])
        add('WAIT 10')
        for _ in range(3):
            add('READMEM 1 0x300 1')
            add('SPIN 2000')

    # Format 11's skip: the base, format 11 at step 1, then stores at steps 2-11 (0x300-0x309), each read three
    # times. The ring is filled with 0 first (with 0x40000000 in two runs), as 1.07's format 11 addresses are in it.
    a_shape = (0xC000, 0x028, 0x0000)    # session 11: skipped one step after one more
    b_shape = (0xC160, 0x188, 0x2000)    # session 11: skipped three or more after one more
    for comment, f11, ring in (
            ('0xC000 at 0x028, coefficient 0 (session 11: skips 1)', a_shape, 0),
            ('0xC160 at 0x188, coefficient 0x2000 (session 11: skips 3 or more)', b_shape, 0),
            ('0xC160 at 0x028, coefficient 0: the first halfword alone changed', (0xC160, 0x028, 0x0000), 0),
            ('0xC000 at 0x188, coefficient 0: the address alone changed', (0xC000, 0x188, 0x0000), 0),
            ('0xC000 at 0x028, coefficient 0x2000: the coefficient alone changed', (0xC000, 0x028, 0x2000), 0),
            ('0xC000 at 0x028 with bit 15 set', (0xC000, 0x8028, 0x0000), 0),
            ('0xE960 at 0x028, coefficient 0 (session 11: skips none)', (0xE960, 0x028, 0x0000), 0),
            ('0xC000 at 0x029, coefficient 0', (0xC000, 0x029, 0x0000), 0),
            ('0xC000 at 0x048, coefficient 0', (0xC000, 0x048, 0x0000), 0),
            ('0xC000 at 0x028, coefficient 0, the ring holding 0x40000000', a_shape, 0x40000000),
            ('0xC160 at 0x188, coefficient 0x2000, the ring holding 0x40000000', b_shape, 0x40000000)):
        new_mark(f'the base, format 11 {comment}, then stores at steps 2-11 (0x300-0x309)')
        add('CLEAR 1 0 16')
        add(f'FILL 1 0 0x200 {ring:#010x}')
        fixed_marker(0x300, 10)
        put([base, f11] + [store(0x300 + n) for n in range(10)])
        add('WAIT 10')
        for _ in range(3):
            add('READMEM 1 0x300 10')
            add('SPIN 2000')

    # K against format 10: the base, format 10 as 1.07 writes it (one, or two in a row), the K step, the store into
    # the ring. If K is what format 10 reads, the K step's value changes, perhaps sample by sample.
    ring_test('K before: the base, the K step, the store', [base, kstep, store()])
    for f10 in ((0x8060, 0x006, 0x7FFF), (0x8060, 0x006, 0x0000), (0x8060, 0x008, 0x7FFF), (0x8060, 0x008, 0x0000),
                (0x8060, 0x009, 0x7FFF), (0x8060, 0x009, 0x0000)):
        ring_test(f'the base, format 10 {f10[0]:#06x} at {f10[1]:#05x} with {f10[2]:#06x}, the K step, the store',
                  [base, f10, kstep, store()])
    ring_test('the base, format 10 at 0x006 with 0, then at 0x009 with 0x7FFF, the K step, the store',
              [base, (0x8060, 0x006, 0x0000), (0x8060, 0x009, 0x7FFF), kstep, store()])
    ring_test('the base, format 10 at 0x009 with 0x7FFF, then at 0x006 with 0, the K step, the store',
              [base, (0x8060, 0x009, 0x7FFF), (0x8060, 0x006, 0x0000), kstep, store()])
    ring_test('K after: the base, the K step, the store', [base, kstep, store()])

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session13():
    """The thirteenth session, designed from the twelfth (docs/hardware/wsp.md, "On the chip: probe session 12"):
    which step fills the register a store with bits 12-10 = 3 writes, and how format 11's skip follows the word in
    the ring and its address. Field values from 1.07 as approved on 2026-12-15. Every test clears the program
    before it fills memory."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 13 (docs/plans/wsp-probe-session-13.md). Made by scripts/wsp-probe.py session13.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def put(steps, at=0):
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {at + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, fmt=0, scale=0):
        return (fmt << 14 | hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr=0x100, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def fixed_marker(start, count):
        for _ in range(3):
            add(f'FILL 1 {start:#05x} {count:#x} {marker:#010x}')
            add('SPIN 2000')

    base = step(kind=4, addr=0x2F5)     # writes 0x30000000 and holds 0x60000000

    def prod(coef, hw0=0x0000, bit15=True):
        return step(coef=coef, hw0=hw0, bit15=bit15)

    copy = prod(0x1000, 0x70, bit15=False)      # session 12: moves the result to the second register, no product

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    sources = ((0x2F0, 0x40000000), (0x2F1, 0x10000000), (0x2F3, 0xC0000000), (0x2F5, 0x60000000),
               (0x2F6, 0x08000000))
    new_mark('known words in both banks at 0x2F0-0x2F6; read back')
    for _ in range(12):
        for ix, v in sources:
            add(f'MEM 1 {ix:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(4):
        add('READMEM 1 0x2f0 7')

    # Store 3's register: candidate steps after the base, then a store with bits 12-10 = 3 at 0x300 (fixed) and
    # one with 2 into the ring (the second register, as a check).
    for comment, mid in (
            ('nothing', []),
            ('a copy (bits 6-4 = 7, bit 15 clear)', [copy]),
            ('two copies in a row', [copy, copy]),
            ('a product with bits 6-4 = 6', [prod(0x1000, 0x60)]),
            ('a step with bits 6-4 = 6, bit 15 clear', [prod(0x1000, 0x60, bit15=False)]),
            ('a copy, then a step with bits 6-4 = 6, bit 15 clear', [copy, prod(0x1000, 0x60, bit15=False)]),
            ('format 01 0x4000, 0x2F0 and 0x2F1 not loading, bit 15', [(0x4000, 0x8000 | 0x2F0, 0x2F1)]),
            ('format 01 0x6000, the same', [(0x6000, 0x8000 | 0x2F0, 0x2F1)]),
            ('format 10 0x8060 at 0x009 with 0x7FFF', [(0x8060, 0x009, 0x7FFF)]),
            ('format 11 0xE960 at 0x028 (session 12: skips none)', [(0xE960, 0x028, 0x0000)]),
            ('a product with first halfword 0x0400', [prod(0x1000, 0x0400)]),
            ('a product with first halfword 0x1000', [prod(0x1000, 0x1000)]),
            ('a product with first halfword 0x2000', [prod(0x1000, 0x2000)])):
        new_mark(f'the base, {comment}; a store with bits 12-10 = 3 at 0x300, one with 2 into the ring')
        add('CLEAR 1 0 8')
        add(f'FILL 1 0 0x200 {marker:#010x}')
        fixed_marker(0x300, 1)
        put([base] + mid + [store(0x300, 3), store(0x100, 2)])
        add('WAIT 100')
        add(f'READDIFF 1 0 0x200 {marker:#010x}')
        add('READMEM 1 0x300 1')

    # Format 11 against the word in the ring: the ring filled with one value, the base, format 11 0xC000 at 0x028
    # or at 0x188 (coefficient 0), then stores at steps 2-11 (0x300-0x309), read three times.
    for a in (0x028, 0x188):
        for v in (0, 1, 0xFFFFFFFF, 0x40000000, 0xC0000000, 0x7FFFFFFF):
            new_mark(f'the ring all {v:#010x}; the base, format 11 0xC000 at {a:#05x}, stores at steps 2-11')
            add('CLEAR 1 0 16')
            add(f'FILL 1 0 0x200 {v:#010x}')
            fixed_marker(0x300, 10)
            put([base, (0xC000, a, 0x0000)] + [store(0x300 + n) for n in range(10)])
            add('WAIT 10')
            for _ in range(3):
                add('READMEM 1 0x300 10')
                add('SPIN 2000')

    # Format 11 against its address: the ring all 0, format 11 0xC000 at each address, then stores at steps 2-21
    # (0x300-0x313), read three times.
    for a in (0x008, 0x018, 0x028, 0x038, 0x048, 0x088, 0x108, 0x188):
        new_mark(f'the ring all 0; the base, format 11 0xC000 at {a:#05x}, stores at steps 2-21')
        add('CLEAR 1 0 24')
        add('FILL 1 0 0x200 0')
        fixed_marker(0x300, 20)
        put([base, (0xC000, a, 0x0000)] + [store(0x300 + n) for n in range(20)])
        add('WAIT 10')
        for _ in range(3):
            add('READMEM 1 0x300 20')
            add('SPIN 2000')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session14():
    """The fourteenth session, designed from the thirteenth (docs/hardware/wsp.md, "On the chip: probe session 13"):
    when format 11 jumps (its address's low four bits, and the result before it), and which steps write the
    registers that stores with bits 12-10 = 2 and 3 write, each test starting them from a known value. Field
    values from 1.07 as approved on 2026-12-15. Every test clears the program before it fills memory."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 14 (docs/plans/wsp-probe-session-14.md). Made by scripts/wsp-probe.py session14.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def put(steps, at=0):
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {at + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, fmt=0, scale=0):
        return (fmt << 14 | hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr=0x100, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def fixed_marker(start, count):
        for _ in range(3):
            add(f'FILL 1 {start:#05x} {count:#x} {marker:#010x}')
            add('SPIN 2000')

    base = step(kind=4, addr=0x2F5)     # writes 0x30000000 and holds 0x60000000

    def prod(coef, hw0=0x0000, bit15=True):
        return step(coef=coef, hw0=hw0, bit15=bit15)

    copy = prod(0x1000, 0x70, bit15=False)      # session 12: moves the result to the second register, no product

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    sources = ((0x2F0, 0x40000000), (0x2F1, 0x10000000), (0x2F3, 0xC0000000), (0x2F5, 0x60000000),
               (0x2F6, 0x08000000))
    new_mark('known words in both banks at 0x2F0-0x2F6; read back')
    for _ in range(12):
        for ix, v in sources:
            add(f'MEM 1 {ix:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(4):
        add('READMEM 1 0x2f0 7')

    def jump_test(comment, before, f11):
        # Format 11 after the steps before it; eight stores after (0x300-0x307), read three times. Distance 2:
        # if it jumps, the store right after the one after it doesn't run.
        new_mark(comment)
        add('CLEAR 1 0 16')
        add('FILL 1 0 0x200 0')
        fixed_marker(0x300, 8)
        put(before + [f11] + [store(0x300 + n) for n in range(8)])
        add('WAIT 10')
        for _ in range(3):
            add('READMEM 1 0x300 8')
            add('SPIN 2000')

    # The jump's low nibble: format 11 0xC000 at 0x020 to 0x02F, after the base.
    for n in range(16):
        jump_test(f'the ring all 0; the base, format 11 0xC000 at {0x020 | n:#05x}, eight stores', [base],
                  (0xC000, 0x020 | n, 0x0000))

    # The jump against the result before it: positive, zero, negative, and a load that writes nothing.
    for a in (0x028, 0x029):
        for comment, before in (('the base (0x30000000)', [base]),
                                ('the base, a product x 0 (0)', [base, prod(0x0000)]),
                                ('the base, a product x -0.5 (0xD0000000)', [base, prod(0xC000)]),
                                ('a load with bit 15 clear (nothing written)',
                                 [step(kind=4, addr=0x2F5, bit15=False)])):
            jump_test(f'the ring all 0; {comment}, format 11 0xC000 at {a:#05x}, eight stores', before,
                      (0xC000, a, 0x0000))

    # The registers from a known start: the base, a step with first halfword 0x1000 (session 13: perhaps clears
    # the third register), a copy (the second register takes the result as it is), a product x 0.0625 (the result
    # 0x06000000), the candidate step, then a store with bits 12-10 = 3 at 0x300 and one with 2 into the ring.
    start = [base, prod(0x1000, 0x1000), copy, prod(0x0800)]
    for comment, mid, pre in (
            ('nothing', [], start),
            ('nothing, and no step with 0x1000 before', [], [base, copy, prod(0x0800)]),
            ('a copy', [copy], start),
            ('a product with bits 6-4 = 6', [prod(0x1000, 0x60)], start),
            ('a step with bits 6-4 = 6, bit 15 clear', [prod(0x1000, 0x60, bit15=False)], start),
            ('a product with first halfword 0x2000', [prod(0x1000, 0x2000)], start),
            ('a step with first halfword 0x2000, bit 15 clear', [prod(0x1000, 0x2000, bit15=False)], start),
            ('a product with first halfword 0x1000', [prod(0x1000, 0x1000)], start),
            ('a product with first halfword 0x0800', [prod(0x1000, 0x0800)], start),
            ('a product with first halfword 0x0400', [prod(0x1000, 0x0400)], start),
            ('format 01 0x6000, 0x2F0 and 0x2F1 not loading, bit 15', [(0x6000, 0x8000 | 0x2F0, 0x2F1)], start),
            ('format 10 0x8060 at 0x009 with 0x7FFF', [(0x8060, 0x009, 0x7FFF)], start),
            ('format 11 0xE960 at 0x028', [(0xE960, 0x028, 0x0000)], start),
            ('nothing, again', [], start)):
        new_mark(f'a known start, then {comment}; a store with bits 12-10 = 3 at 0x300, one with 2 into the ring')
        add('CLEAR 1 0 10')
        add(f'FILL 1 0 0x200 {marker:#010x}')
        fixed_marker(0x300, 1)
        put(pre + mid + [store(0x300, 3), store(0x100, 2)])
        add('WAIT 100')
        add(f'READDIFF 1 0 0x200 {marker:#010x}')
        add('READMEM 1 0x300 1')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session15():
    """The fifteenth session, designed from the fourteenth (docs/hardware/wsp.md, "On the chip: probe session 14"):
    which of 0xE960's bits turns format 11's condition the other way, whether the condition changes within a
    session, and which word a step with bits 6-4 = 6 puts into the second register. Field values from 1.07 as
    approved on 2026-12-15. Every test clears the program before it fills memory."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 15 (docs/plans/wsp-probe-session-15.md). Made by scripts/wsp-probe.py session15.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def put(steps, at=0):
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {at + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, fmt=0, scale=0):
        return (fmt << 14 | hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr=0x100, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def fixed_marker(start, count):
        for _ in range(3):
            add(f'FILL 1 {start:#05x} {count:#x} {marker:#010x}')
            add('SPIN 2000')

    base = step(kind=4, addr=0x2F5)     # writes 0x30000000 and holds 0x60000000

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    # A distinct word at each of 0x2EC-0x2F7: the five known ones, and (address - 0x2E0) << 20 elsewhere.
    known = {0x2F0: 0x40000000, 0x2F1: 0x10000000, 0x2F3: 0xC0000000, 0x2F5: 0x60000000, 0x2F6: 0x08000000}
    words = {a: known.get(a, (a - 0x2E0) << 20) for a in range(0x2EC, 0x2F8)}
    new_mark('a distinct word in both banks at each of 0x2EC-0x2F7; read back')
    for _ in range(12):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(4):
        add('READMEM 1 0x2ec 12')

    def jump_test(comment, f11):
        # The base, format 11 at step 1, five stores after (0x300-0x304), read three times. Distance 2: if it
        # jumps, the store at step 3 (0x301) doesn't run.
        new_mark(f'the ring all 0; the base, {comment}, five stores')
        add('CLEAR 1 0 8')
        add('FILL 1 0 0x200 0')
        fixed_marker(0x300, 5)
        put([base, f11] + [store(0x300 + n) for n in range(5)])
        add('WAIT 10')
        for _ in range(3):
            add('READMEM 1 0x300 5')
            add('SPIN 2000')

    def over_time(when):
        for a in (0x028, 0x029):
            jump_test(f'format 11 0xC000 at {a:#05x} ({when})', (0xC000, a, 0x0000))

    over_time('at the start')

    # The sense: 0xC000, then each bit 0xE960 adds to it alone, then 0xE960, at 0x028 and at 0x029.
    for hw0 in (0xC000, 0xE000, 0xC800, 0xC100, 0xC040, 0xC020, 0xE960):
        for a in (0x028, 0x029):
            jump_test(f'format 11 {hw0:#06x} at {a:#05x}', (hw0, a, 0x0000))

    over_time('after the sense tests')

    # Bits 6-4 = 6: the base, a step with first halfword 0x2000 (session 14: clears the second register), then a
    # step with bits 6-4 = 6 and bit 15 clear at an address, then a store with bits 12-10 = 2 at 0x300 and one with
    # 1 at 0x301. The ring holds 0x00300000 everywhere.
    for comment, addr, coef in (('0x2F0, coefficient 0x1000 (session 14: 0x10000000)', 0x2F0, 0x1000),
                                ('0x2F0, coefficient 0x4000', 0x2F0, 0x4000),
                                ('0x2F1', 0x2F1, 0x1000), ('0x2F3', 0x2F3, 0x1000), ('0x2F5', 0x2F5, 0x1000),
                                ('0x2F6', 0x2F6, 0x1000), ('0x2EF', 0x2EF, 0x1000),
                                ('0x080, in the ring', 0x080, 0x1000)):
        new_mark(f'the base, a step with 0x2000, a step with bits 6-4 = 6 at {comment}; stores with 2 and 1')
        add('CLEAR 1 0 8')
        add('FILL 1 0 0x200 0x00300000')
        fixed_marker(0x300, 2)
        put([base, step(coef=0x1000, hw0=0x2000), step(addr=addr, coef=coef, hw0=0x60, bit15=False),
             store(0x300, 2), store(0x301, 1)])
        add('WAIT 10')
        for _ in range(3):
            add('READMEM 1 0x300 2')
            add('SPIN 2000')

    over_time('after the bits 6-4 tests')
    new_mark('ten seconds with core 1 cleared')
    add('CLEAR 1 0 8')
    add('WAIT 100')
    over_time('after ten seconds')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session16():
    """The sixteenth session, designed from the fifteenth (docs/hardware/wsp.md, "On the chip: probe session 15"):
    format 11's condition as a timeline, six shapes compared on the same samples, with core 1 idle and after 1.07's
    boot program has run; and what bits 6-4 = 1 to 5 write. Field values from 1.07 as approved on 2026-12-15."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 16 (docs/plans/wsp-probe-session-16.md). Made by scripts/wsp-probe.py session16.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def put(steps, at=0):
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {at + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, fmt=0, scale=0):
        return (fmt << 14 | hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr=0x100, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def fixed_fill(start, count, value):
        for _ in range(3):
            add(f'FILL 1 {start:#05x} {count:#x} {value:#010x}')
            add('SPIN 2000')

    base = step(kind=4, addr=0x2F5)     # writes 0x30000000 and holds 0x60000000

    new_mark("core 1's program cleared; 0x2F5 = 0x60000000 in both banks")
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    fixed_fill(0x2F5, 1, 0x60000000)
    add('READMEM 1 0x2f5 1')

    # The timeline: the base, then six blocks of three steps (format 11, distance 2; a store that always runs; a
    # store that its jump skips), so all six are tested on the same samples. Every point marks the twelve stores
    # in both banks, then reads them: the second store of a block reads the marker if its format 11 jumped.
    shapes = [(0xC000, 0x028), (0xC000, 0x029), (0xE960, 0x028), (0xE960, 0x029), (0xC020, 0x028), (0xC020, 0x029)]
    program = [base]
    for n, (hw0, a) in enumerate(shapes):
        program += [(hw0, a, 0x0000), store(0x300 + 2 * n), store(0x301 + 2 * n)]

    def timeline(when):
        add('CLEAR 1 0 24')
        put(program)
        add('WAIT 10')
        for part in range(4):
            new_mark(f'the timeline {when}, part {part + 1} of 4: ten points 0.6 s apart')
            for _ in range(10):
                fixed_fill(0x300, 12, marker)
                add('READMEM 1 0x300 12')
                add('WAIT 6')

    new_mark('six shapes of format 11 in one program: ' + ', '.join(f'{h:#06x} at {a:#05x}' for h, a in shapes))
    timeline('with core 1 otherwise idle')

    new_mark("1.07's boot program put back for ten seconds, then cleared; 0x2F5 written again")
    add('RESTORE 1')
    add('WAIT 100')
    add('CLEAR 1 0 1536')
    add('WAIT 10')
    fixed_fill(0x2F5, 1, 0x60000000)
    add('READMEM 1 0x2f5 1')
    timeline("after 1.07's boot program ran")

    # Bits 6-4 = 1 to 5 (and 6, 0 as checks), from a known start: the base, a step with 0x2000 (clears the second
    # register), the candidate with coefficient 0x1000 at 0x2F0, then stores with bits 12-10 = 3, 2 and 1 at
    # 0x300-0x302.
    for v, bit15 in [(0, False)] + [(v, b) for v in range(1, 6) for b in (False, True)] + [(6, False)]:
        new_mark(f'the base, a step with 0x2000, a step with bits 6-4 = {v}, bit 15 {"set" if bit15 else "clear"}; '
                 'stores with 3, 2 and 1')
        add('CLEAR 1 0 8')
        fixed_fill(0x300, 3, marker)
        put([base, step(coef=0x1000, hw0=0x2000), step(coef=0x1000, hw0=v << 4, bit15=bit15),
             store(0x300, 3), store(0x301, 2), store(0x302, 1)])
        add('WAIT 10')
        add('READMEM 1 0x300 3')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session17():
    """The seventeenth session, designed from the sixteenth (docs/hardware/wsp.md, "On the chip: probe session 16"):
    which of format 11's bits pick which test, whether it tests the result or the held word, what each of the
    address's low four bits tests, and which kind of step writes the third register. Field values from 1.07 as
    approved on 2026-12-15. Every test clears the program (all 64 steps the longest uses) before it fills memory."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 17 (docs/plans/wsp-probe-session-17.md). Made by scripts/wsp-probe.py session17.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def put(steps, at=0):
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {at + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, fmt=0, scale=0):
        return (fmt << 14 | hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr=0x100, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def fixed_marker(start, count):
        for _ in range(3):
            add(f'FILL 1 {start:#05x} {count:#x} {marker:#010x}')
            add('SPIN 2000')

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    words = {0x2F0: 0x40000000, 0x2F3: 0xC0000000, 0x2F4: 0x00000000, 0x2F5: 0x60000000}
    new_mark('0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F4 = 0, 0x2F5 = 0x60000000, twelve times each; read back')
    for _ in range(12):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(4):
        add('READMEM 1 0x2f0 6')

    # The held word X and the result before the blocks. A load with bit 15 set writes X x 0.5; a step reading
    # 0x2F0 without loading writes X x its coefficient.
    conditions = {
        'X and the result positive (0x60000000, 0x30000000)': [step(kind=4, addr=0x2F5)],
        'X and the result 0': [step(kind=4, addr=0x2F4)],
        'X and the result negative (0xC0000000, 0xE0000000)': [step(kind=4, addr=0x2F3)],
        'X positive, the result 0': [step(kind=4, addr=0x2F5), step(coef=0x0000)],
        'X negative, the result positive (0x20000000)': [step(kind=4, addr=0x2F3), step(coef=0xC000)],
    }
    three = [k for k in conditions if not k.startswith('X positive,') and not k.startswith('X negative,')]

    def blocks_test(comment, before, shapes):
        # Before, then per shape: format 11 (distance 2), a store, a store its jump skips. Read three times.
        n = len(shapes)
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('FILL 1 0 0x200 0')
        fixed_marker(0x300, 2 * n)
        program = list(before)
        for k, (hw0, a) in enumerate(shapes):
            program += [(hw0, a, 0x0000), store(0x300 + 2 * k), store(0x301 + 2 * k)]
        put(program)
        add('WAIT 10')
        for _ in range(3):
            add(f'READMEM 1 0x300 {2 * n}')
            add('SPIN 2000')

    bits = [(h, a) for h in (0xC000, 0xE000, 0xC800, 0xC100, 0xC040, 0xC020, 0xE960) for a in (0x028, 0x029)]
    for cond, before in conditions.items():
        blocks_test(f'{cond}; 0xC000, 0xE000, 0xC800, 0xC100, 0xC040, 0xC020, 0xE960 at 0x028 and 0x029', before,
                    bits)
    for h in (0xC020, 0xE960):
        for cond in three:
            blocks_test(f'{cond}; {h:#06x} at 0x020-0x02F', conditions[cond],
                        [(h, 0x020 | n) for n in range(16)])

    # Which kind writes the third register: the base, a step of kind 0, 5, 6 or 7 at 0x2F0 (bit 15 clear, set),
    # then stores with bits 12-10 = 3, 2 and 1 at 0x300-0x302.
    for kind, bit15 in [(None, None)] + [(k, b) for k in (0, 5, 6, 7) for b in (False, True)]:
        what = 'nothing' if kind is None else f'a step of kind {kind}, bit 15 {"set" if bit15 else "clear"}'
        new_mark(f'the base, {what} at 0x2F0; stores with 3, 2 and 1')
        add('CLEAR 1 0 64')
        fixed_marker(0x300, 3)
        mid = [] if kind is None else [step(kind=kind, bit15=bit15, coef=0x1000)]
        put([step(kind=4, addr=0x2F5)] + mid + [store(0x300, 3), store(0x301, 2), store(0x302, 1)])
        add('WAIT 10')
        add('READMEM 1 0x300 3')
        add('READMEM 1 0x2f0 6')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session18():
    """The eighteenth session, designed from the seventeenth (docs/hardware/wsp.md, "On the chip: probe session
    17"): whether format 11's condition codes test the held word or the second register, whether a format 11 tests
    what its own bits 6-4 write, and whether the answers follow a value changed within one program. Field values
    from 1.07 as approved on 2026-12-15. Every test clears the program (64 steps) before it fills memory."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 18 (docs/plans/wsp-probe-session-18.md). Made by scripts/wsp-probe.py session18.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def put(steps, at=0):
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {at + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, fmt=0, scale=0):
        return (fmt << 14 | hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr=0x100, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def fixed_marker(start, count):
        for _ in range(6):
            add(f'FILL 1 {start:#05x} {count:#x} {marker:#010x}')
            add('SPIN 2000')

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    words = {0x2F0: 0x40000000, 0x2F3: 0xC0000000, 0x2F4: 0x00000000, 0x2F5: 0x60000000, 0x2F6: 0x08000000}
    new_mark('0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F4 = 0, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000; read back')
    for _ in range(12):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(4):
        add('READMEM 1 0x2f0 7')

    xs = {'X +': 0x2F5, 'X 0': 0x2F4, 'X -': 0x2F3}          # loaded with bit 15 clear: X changes, the result not
    seconds = {'second +': 0x2000, 'second 0': 0x0000, 'second -': 0xE000}

    def load_x(name):
        return step(kind=4, addr=xs[name], bit15=False)

    def set_second(name):
        # Bits 6-4 = 6, bit 15 clear: the second register takes the coefficient << 16 (session 15).
        return step(coef=seconds[name], hw0=0x60, bit15=False)

    test_no = [0]

    def blocks_test(comment, setup, blocks):
        # The result first: a load with bit 15 set from 0x2F0 or 0x2F6 in turn (0x20000000 or 0x04000000), so a
        # store's value differs from the test before. Then the setup, then the blocks: each is its steps before
        # format 11, format 11 (distance 2 from its own step), a store, and a store its jump skips.
        test_no[0] += 1
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('FILL 1 0 0x200 0')
        n = len(blocks)
        fixed_marker(0x300, 2 * n)
        program = [step(kind=4, addr=0x2F0 if test_no[0] % 2 else 0x2F6)] + setup
        for k, (pre, f11) in enumerate(blocks):
            program += pre + [f11, store(0x300 + 2 * k), store(0x301 + 2 * k)]
        put(program)
        add('WAIT 10')
        for _ in range(3):
            add(f'READMEM 1 0x300 {2 * n}')
            add('SPIN 2000')

    # The grid: X and the second register each positive, 0 or negative, then 0xC000 (bits 6-4 = 0) at twelve
    # condition codes.
    codes = (0x0, 0x2, 0x3, 0x4, 0x5, 0x6, 0x8, 0x9, 0xA, 0xB, 0xC, 0xD)
    for xn in xs:
        for sn in seconds:
            blocks_test(f'{xn}, {sn}; 0xC000 at 0x02' + ', '.join(f'{c:X}' for c in codes),
                        [load_x(xn), set_second(sn)], [([], (0xC000, 0x020 | c, 0x0000)) for c in codes])

    # Format 11's own bits 6-4: 0xE960 (6, coefficient 0) and 0xC020 (2) at six codes, the second register set
    # again before each block (X positive).
    for shape in (0xE960, 0xC020):
        for sn in seconds:
            blocks_test(f'X +, {sn} before each block; {shape:#06x} at 0x022, 3, 8, 9, A, B',
                        [load_x('X +')], [([set_second(sn)], (shape, 0x020 | c, 0x0000))
                                          for c in (0x2, 0x3, 0x8, 0x9, 0xA, 0xB)])

    # Within one program: 0xC000 at 0x028 (8: <= 0) four times, the second register or X set before each.
    order = ('+', '0', '-', '+')
    blocks_test('X +; 0xC000 at 0x028 four times, the second register set +, 0, -, + before each',
                [load_x('X +')], [([set_second('second ' + v)], (0xC000, 0x028, 0x0000)) for v in order])
    blocks_test('the second register 0; 0xC000 at 0x028 four times, X set +, 0, -, + before each',
                [set_second('second 0')], [([load_x('X ' + v)], (0xC000, 0x028, 0x0000)) for v in order])

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session19():
    """The nineteenth session, designed from the eighteenth (docs/hardware/wsp.md, "On the chip: probe session
    18"): how many steps late format 11 sees the second register, what format 11's bits 13, 11, 8 and 6-4 write
    there, and what condition codes 4 and 5 test. Field values from 1.07 as approved on 2026-12-15. Every test
    clears the program (64 steps) before it fills memory."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 19 (docs/plans/wsp-probe-session-19.md). Made by scripts/wsp-probe.py session19.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def put(steps, at=0):
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {at + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, fmt=0, scale=0):
        return (fmt << 14 | hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr=0x100, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def fixed_marker(start, count):
        for _ in range(6):
            add(f'FILL 1 {start:#05x} {count:#x} {marker:#010x}')
            add('SPIN 2000')

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    words = {0x2F0: 0x40000000, 0x2F3: 0xC0000000, 0x2F4: 0x00000000, 0x2F5: 0x60000000, 0x2F6: 0x08000000}
    new_mark('0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F4 = 0, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000; read back')
    for _ in range(12):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(4):
        add('READMEM 1 0x2f0 7')

    xs = {'+': 0x2F5, '0': 0x2F4, '-': 0x2F3}       # loaded with bit 15 clear
    seconds = {'+': 0x2000, '0': 0x0000, '-': 0xE000}
    plain = step(bit15=False)                       # reads 0x2F0 without loading, writes nothing

    def load_x(v):
        return step(kind=4, addr=xs[v], bit15=False)

    def set_second(v):
        return step(coef=seconds[v], hw0=0x60, bit15=False)   # bits 6-4 = 6: the coefficient << 16

    test_no = [0]

    def blocks_test(comment, setup, codes):
        # A first load from 0x2F0 or 0x2F6 in turn, the setup, then blocks of 0xC000 (writes nothing) at the
        # codes: format 11 (distance 2), a store, a store its jump skips. Read three times.
        test_no[0] += 1
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('FILL 1 0 0x200 0')
        n = len(codes)
        fixed_marker(0x300, 2 * n)
        program = [step(kind=4, addr=0x2F0 if test_no[0] % 2 else 0x2F6)] + setup
        for k, c in enumerate(codes):
            program += [(0xC000, 0x020 | c, 0x0000), store(0x300 + 2 * k), store(0x301 + 2 * k)]
        put(program)
        add('WAIT 10')
        for _ in range(3):
            add(f'READMEM 1 0x300 {2 * n}')
            add('SPIN 2000')

    # The lag: the second register set one way, then the other, then 0, 1 or 2 plain steps, then 0xC000 at codes
    # 8 (>= 0) and 9 (< 0).
    for old, new in (('-', '+'), ('+', '-')):
        for k in range(3):
            blocks_test(f'X +; the second register set {old}, then {new}, then {k} plain steps; codes 8, 9',
                        [load_x('+'), set_second(old), set_second(new)] + [plain] * k, [0x8, 0x9])

    # What a format 11 writes: X set, the second register set +, then a format 11 at 0x000 (code 0, distance 0:
    # goes on to the next step either way) with coefficient 0x1000, a plain step, then 0xC000 at codes 2, 8, 9, A,
    # 4 and 5.
    codes = [0x2, 0x8, 0x9, 0xA, 0x4, 0x5]
    runs = [(h, x) for h in (0xE000, 0xC800, 0xC100, 0xC030, 0xE960) for x in ('+', '-')]
    runs += [(0xE960, '0'), (0xC100, '0'), (0xC030, '0')]
    for h, x in runs:
        blocks_test(f'X {x}, the second register +; format 11 {h:#06x} at 0x000, a plain step; '
                    'codes 2, 8, 9, A, 4, 5', [load_x(x), set_second('+'), (h, 0x000, 0x1000), plain], codes)

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session20():
    """The twentieth session, designed from the nineteenth (docs/hardware/wsp.md, "On the chip: probe session
    19"): whether 0xE960 writes the second register less X, with the carry, over a grid of both; what format 11's
    bits 13, 11 and 8 make in each combination; and whether its arithmetic sees the register one step late. Field
    values from 1.07 as approved on 2026-12-15. Every test clears the program (64 steps) before it fills memory."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 20 (docs/plans/wsp-probe-session-20.md). Made by scripts/wsp-probe.py session20.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def put(steps, at=0):
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {at + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, fmt=0, scale=0):
        return (fmt << 14 | hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr=0x100, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def fixed_marker(start, count):
        for _ in range(5):
            add(f'FILL 1 {start:#05x} {count:#x} {marker:#010x}')
            add('SPIN 2000')

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    words = {0x2F0: 0x40000000, 0x2F3: 0xC0000000, 0x2F4: 0x00000000, 0x2F5: 0x60000000, 0x2F6: 0x08000000}
    new_mark('0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F4 = 0, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000; read back')
    for _ in range(12):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(4):
        add('READMEM 1 0x2f0 7')

    x_at = {0x60000000: 0x2F5, 0: 0x2F4, 0xC0000000: 0x2F3}
    plain = step(bit15=False)                       # reads 0x2F0 without loading, writes nothing
    codes = (0x2, 0x8, 0xA, 0x4)                    # = 0, >= 0, > 0, the carry
    test_no = [0]

    def cases_test(comment, cases):
        # A first load from 0x2F0 or 0x2F6 in turn; then per case: X loaded (bit 15 clear), the second register
        # set (bits 6-4 = 6, bit 15 clear: the coefficient << 16), a plain step unless the case says not (so the
        # writer sees the value set, session 19's lag), the writer (format 11 at 0x000: code 0, distance 0), a
        # plain step, then blocks of 0xC000 at codes 2, 8, A and 4 (format 11, a store, a store its jump skips).
        # Read three times.
        test_no[0] += 1
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('FILL 1 0 0x200 0')
        n = len(cases) * len(codes)
        fixed_marker(0x300, 2 * n)
        program = [step(kind=4, addr=0x2F0 if test_no[0] % 2 else 0x2F6)]
        k = 0
        for x, s_coef, writer, *gap in cases:
            program += [step(kind=4, addr=x_at[x], bit15=False), step(coef=s_coef, hw0=0x60, bit15=False)]
            program += [plain] if (gap[0] if gap else True) else []
            program += [(writer, 0x000, 0x1000), plain]
            for c in codes:
                program += [(0xC000, 0x020 | c, 0x0000), store(0x300 + 2 * k), store(0x301 + 2 * k)]
                k += 1
        assert len(program) <= 64
        put(program)
        add('WAIT 10')
        for _ in range(3):
            add(f'READMEM 1 0x300 {2 * n}')
            add('SPIN 2000')

    # The grid: the second register 0x70000000, 0x20000000, 0 or 0xE0000000, X 0x60000000, 0 or 0xC0000000,
    # then 0xE960.
    for s_coef in (0x7000, 0x2000, 0x0000, 0xE000):
        cases_test(f'0xE960 after the second register {s_coef << 16:#010x} and X 0x60000000, 0, 0xC0000000',
                   [(x, s_coef, 0xE960) for x in (0x60000000, 0, 0xC0000000)])

    # The combinations of bits 13, 11 and 8, each after three pairs (second register, X): (0x20000000,
    # 0x60000000), (0x70000000, 0xC0000000), (0, 0x60000000).
    pairs = [(0x60000000, 0x2000), (0xC0000000, 0x7000), (0x60000000, 0x0000)]
    for h in (0xE000, 0xC800, 0xC100, 0xE800, 0xE100, 0xC900, 0xE900, 0xE960):
        cases_test(f'{h:#06x} after the second register and X 0x20000000, 0x60000000; 0x70000000, 0xC0000000; '
                   '0, 0x60000000', [(x, s_coef, h) for x, s_coef in pairs])

    # Does the writer's arithmetic see the register one step late too? X 0 both times: first the register
    # 0x70000000 with the plain step, then 0xE0000000 without it. On time, the second writes 0xE0000000 (< 0);
    # one step late, it sees the first case's 0x70000000 (> 0).
    cases_test('0xE960, X 0: the second register 0x70000000 with a step before the writer, then 0xE0000000 without',
               [(0, 0x7000, 0xE960, True), (0, 0xE000, 0xE960, False)])

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session21():
    """The twenty-first session, designed from the twentieth (docs/hardware/wsp.md, "On the chip: probe session
    20") and from Roland's older CSP effects chip, whose stores to special addresses set hidden registers (delay
    latches, variable coefficients): whether format 10, in 1.07's shapes, sets a register that later steps use (the
    low-nibble steps that wrote 0 or K, format 01, kinds 5 and 7); what a program loads from 0x3C0-0x3FF, which the
    host reads as 0; which value format 10 writes (bits 9, 8, 7 and 6-4); and whether format 11's bit 8 adds X to
    the result and to the third register. Field values from 1.07 as approved on 2026-12-15. Every test clears the
    program before it fills memory."""
    marker = 0x005A5A00
    lines = ['# WSP probe, session 21 (docs/plans/wsp-probe-session-21.md). Made by scripts/wsp-probe.py session21.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def put(steps, at=0):
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {at + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, fmt=0, scale=0):
        return (fmt << 14 | hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr=0x100, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def fixed_marker(start, count, fills=2):
        for _ in range(fills):
            add(f'FILL 1 {start:#05x} {count:#x} {marker:#010x}')
            add('SPIN 2000')

    def run(comment, program, count, clear=64):
        # Clear the program, mark the results' words, run, read three times.
        assert len(program) <= clear
        new_mark(comment)
        add(f'CLEAR 1 0 {clear}')
        fixed_marker(0x300, count)
        put(program)
        add('WAIT 10')
        for _ in range(3):
            add(f'READMEM 1 0x300 {count}')
            add('SPIN 2000')

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    words = {0x2F0: 0x40000000, 0x2F3: 0xC0000000, 0x2F4: 0x00000000, 0x2F5: 0x60000000, 0x2F6: 0x08000000}
    new_mark('0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F4 = 0, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000; read back')
    for _ in range(12):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(4):
        add('READMEM 1 0x2f0 7')

    def load_x(a):
        return step(kind=4, addr=a, bit15=False)

    # Parts 1 and 3: the observer. X = 0x60000000, the result 0x30000000, then format 10 (bit 15 clear, as in
    # 1.07), then steps that each multiply by 0.125 (0x1000) and a store of each: bits 3-0 of the first halfword at
    # 0 (the product, 0x0C000000), 1, 2, 4 (the coefficient x K), 8, 9, 10, 12 (the values 1.07 uses most); kind 7;
    # format 01; and bits 3-0 = 0 again, to check X held.
    nibbles = (0, 1, 2, 4, 8, 9, 10, 12)
    observers = [step(coef=0x1000, hw0=n) for n in nibbles]
    observers += [step(kind=7, coef=0x1000), step(fmt=1, coef=0x1000), step(coef=0x1000)]

    def observe(comment, f10):
        program = [load_x(0x2F5), step(coef=0x4000)] + f10
        for k, o in enumerate(observers):
            program += [o, store(0x300 + k)]
        run(comment, program, len(observers))

    def f10(hw0, addr, coef):
        return (hw0, addr, coef)

    # Part 1: format 10 as 1.07 writes it, then the observer. First with none, so that a register set by a later
    # test (and kept) shows as a change from this one.
    observe('observer, no format 10', [])
    observe('observer after 0x8060 at 0x006 = 0x7FFF, 0x8060 at 0x009 = 0',
            [f10(0x8060, 0x006, 0x7FFF), f10(0x8060, 0x009, 0x0000)])
    observe('observer after 0x8060 at 0x008 = 0x7FFF, 0x8060 at 0x009 = 0',
            [f10(0x8060, 0x008, 0x7FFF), f10(0x8060, 0x009, 0x0000)])
    for a in (0x006, 0x008, 0x009):
        observe(f'observer after 0x8060 at {a:#05x} = 0x4000 alone', [f10(0x8060, a, 0x4000)])

    # Part 2: what a program loads from 0x3C0-0x3FF. Each word loaded (kind 4) by a step that writes the product of
    # the word loaded before it, x 0.5 x 2 (scale 1): the word itself. 0x2F5 and 0x2F3 first, to see the alignment.
    def area(lo, n):
        return [0x2F5, 0x2F3] + list(range(lo, lo + n)) + [0x2F6]

    def loads(addrs):
        program = [load_x(addrs[0])]
        for k, a in enumerate(addrs[1:]):
            program += [step(kind=4, addr=a, coef=0x4000, scale=1), store(0x300 + k)]
        return program

    for lo in (0x3C0, 0x3E0):
        addrs = area(lo, 32)
        run(f'{lo:#05x}-{lo + 31:#05x} loaded by a program, after 0x60000000 and 0xC0000000', loads(addrs),
            len(addrs) - 1, clear=128)
    addrs = area(0x3D0, 16)
    run('0x3D0-0x3DF loaded after 0x8060 at 0x006 = 0x7FFF, 0x8060 at 0x009 = 0',
        [f10(0x8060, 0x006, 0x7FFF), f10(0x8060, 0x009, 0x0000)] + loads(addrs), len(addrs) - 1)

    # Part 3: which value format 10 writes. The observer after format 10 with bits 6-4 = 6 and bit 7 (0x80E0),
    # 7 (the result), 3 (X); and with bit 8 (0x8100) and bit 9 (0x8200), as 1.07 pairs them.
    observe('observer after 0x80E0 at 0x009 = 0x4000', [f10(0x80E0, 0x009, 0x4000)])
    observe('observer after 0x8070 at 0x006 = 0x4000 (bits 6-4 = 7)', [f10(0x8070, 0x006, 0x4000)])
    observe('observer after 0x8030 at 0x008 = 0x4000 (bits 6-4 = 3)', [f10(0x8030, 0x008, 0x4000)])
    observe('observer after 0x8100 at 0x008 = 0, 0x8200 at 0x009 = 0',
            [f10(0x8100, 0x008, 0x0000), f10(0x8200, 0x009, 0x0000)])

    # Part 4: format 11's bit 8 with bits 6-4 = 7 (the result) and 2 (the third register). Per case: a word loaded
    # and multiplied into the result, X loaded, a plain step, the writer (format 11 at 0x000: code 0, distance 0),
    # a plain step, then blocks of 0xC000 at codes 2 (= 0), 8 (>= 0) and A (> 0): format 11, a store, a store its
    # jump skips.
    plain = step(bit15=False)
    codes = (0x2, 0x8, 0xA)
    test_no = [0]

    def cases_test(comment, cases):
        test_no[0] += 1
        n = len(cases) * len(codes)
        program = [step(kind=4, addr=0x2F0 if test_no[0] % 2 else 0x2F6)]
        k = 0
        for r_at, r_coef, r_scale, x_at, writer in cases:
            program += [load_x(r_at), step(coef=r_coef, scale=r_scale), load_x(x_at), plain, (writer, 0x000, 0x1000),
                        plain]
            for c in codes:
                program += [(0xC000, 0x020 | c, 0x0000), store(0x300 + 2 * k), store(0x301 + 2 * k)]
                k += 1
        run(comment, program, 2 * n, clear=128)

    # The result -0x08000000 (0x08000000 x -1) or +0x08000000 (x 0.5 x 2), with X 0x08000000, 0x40000000 or 0.
    neg, pos = (0x2F6, 0x8000, 0), (0x2F6, 0x4000, 1)
    for writer in (0xC170, 0xC970):
        cases_test(f'{writer:#06x}: the result -0x08000000 with X 0x08000000, 0x40000000, 0; +0x08000000 with X '
                   '0x08000000', [(*neg, 0x2F6, writer), (*neg, 0x2F0, writer), (*neg, 0x2F4, writer),
                                  (*pos, 0x2F6, writer)])
    # The third register (0 in our tests so far) with X 0x40000000, 0xC0000000, 0.
    for writer in (0xC120, 0xC920):
        cases_test(f'{writer:#06x}: the third register with X 0x40000000, 0xC0000000, 0',
                   [(*pos, x, writer) for x in (0x2F0, 0x2F3, 0x2F4)])

    observe('observer again, at the end, no format 10', [])

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session22():
    """The twenty-second session, designed from the twenty-first (docs/hardware/wsp.md, "On the chip: probe
    session 21"): its open ends. What format 10 at 0x008 writes, read directly by a store with bits 12-10 = 2, for
    each value of bits 6-4 and with bits 7, 8, 9, 11 and 13, and how late a store sees it; whether format 10 at
    other addresses writes the register; whether format 10 at 0x006 and 0x009 (1.07's pair) writes the ring, which
    session 21 saw once; the third register read alone around format 11 writers with bits 6-4 = 2 and 7, which
    disagreed in session 21; and bits 3-0 = 12 and 8 against the second register. Field values from 1.07 as
    approved on 2026-12-15; the other combinations of bits are our own. Every test clears the program before it
    fills memory."""
    marker = 0x005A5A00
    ring_marker = 0x00C3C300                 # not 0x005A5A00, which a load-and-store of the ring would copy as is
    lines = ['# WSP probe, session 22 (docs/plans/wsp-probe-session-22.md). Made by scripts/wsp-probe.py session22.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def put(steps, at=0):
        for n, (hw0, hw1, hw2) in enumerate(steps):
            add(f'STEP 1 {at + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, fmt=0, scale=0):
        return (fmt << 14 | hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        # Bits 12-10 = 1: the result; 2: the second register; 3: the third.
        return (0x0000, f << 10 | addr, 0x4000)

    def fill(start, count, value, fills):
        for _ in range(fills):
            add(f'FILL 1 {start:#05x} {count:#x} {value:#010x}')
            add('SPIN 2000')

    def run(comment, program, count, ring=False):
        # Clear the program, mark the results' words (and the ring), run, read three times: for the ring, the
        # third read 100 ms after the second, long enough for the moving base to go round it.
        assert len(program) <= 128
        new_mark(comment)
        add('CLEAR 1 0 128')
        if ring:
            fill(0x000, 0x200, ring_marker, 3)
        fill(0x300, count, marker, 2)
        put(program)
        add('WAIT 10')
        for k in range(3):
            add(f'READMEM 1 0x300 {count}')
            if ring:
                add(f'READDIFF 1 0 0x200 {ring_marker:#010x}')
            if k < 2:
                add('WAIT 100' if ring and k == 1 else 'SPIN 2000')

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    words = {0x2F0: 0x40000000, 0x2F3: 0xC0000000, 0x2F4: 0x00000000, 0x2F5: 0x60000000, 0x2F6: 0x08000000}
    new_mark('0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F4 = 0, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000; read back')
    for _ in range(12):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(4):
        add('READMEM 1 0x2f0 7')

    def load_x(a):
        return step(kind=4, addr=a, bit15=False)

    plain = step(bit15=False)                # writes nothing, leaves the registers alone
    base = step(coef=0x4000)                 # X x 0.5: the result 0x30000000 after X = 0x60000000

    def preset(coef):                        # bits 6-4 = 6: the second register takes the coefficient << 16
        return step(hw0=0x0060, coef=coef, bit15=False)

    clear2 = step(hw0=0x2000, bit15=False)   # bit 13: the second register takes 0

    # Part 1: what format 10 at 0x008 writes, read by a store with 2. Per block: X reloaded (0x60000000), the
    # second register preset to 0x10000000 (so "left alone" and "0" differ), a plain step, format 10, a plain step,
    # the store. First the third register (store 3) and the result (store 1) as they stand.
    def f10_blocks(comment, shapes, lag=False):
        program = [load_x(0x2F5), base, store(0x300, 3), store(0x301, 1)]
        k = 2
        for shape in shapes:
            program += [load_x(0x2F5), preset(0x1000), plain, shape or plain, plain, store(0x300 + k, 2)]
            k += 1
        if lag:                              # the store right after format 10, then one step later
            program += [load_x(0x2F5), preset(0x1000), plain, (0x8060, 0x008, 0x4000), store(0x300 + k, 2),
                        store(0x301 + k, 2)]
            k += 2
        run(comment, program, k)

    f10_blocks('format 10 at 0x008, bits 6-4 = 0 to 7 and bit 7: none, 0x8060 = 0x4000, 0x7FFF, 0, then 0x8000, '
               '0x8010, 0x8020, 0x8030, 0x8040, 0x8050, 0x8070, 0x80E0 = 0x4000; store 2 after each',
               [None, (0x8060, 0x008, 0x4000), (0x8060, 0x008, 0x7FFF), (0x8060, 0x008, 0x0000)]
               + [(hw0, 0x008, 0x4000) for hw0 in (0x8000, 0x8010, 0x8020, 0x8030, 0x8040, 0x8050, 0x8070, 0x80E0)])
    f10_blocks('format 10 at 0x008, bits 8, 11, 9, 13: 0x8100 = 0, 0x8900 = 0, 0x8800 = 0, 0x8160 = 0x1000, '
               '0x8960 = 0x1000, 0x8200 = 0, 0xA060 = 0x4000; then 0x8060 = 0x4000 with store 2 at once and a step '
               'later',
               [(0x8100, 0x008, 0x0000), (0x8900, 0x008, 0x0000), (0x8800, 0x008, 0x0000), (0x8160, 0x008, 0x1000),
                (0x8960, 0x008, 0x1000), (0x8200, 0x008, 0x0000), (0xA060, 0x008, 0x4000)], lag=True)

    # Part 2: the third register alone (store 3) before and after format 11 writers with bits 6-4 = 2 and 7, with
    # and without bits 8 and 11, X 0x40000000 then 0. The result is 0x30000000 throughout. Per block: X loaded, a
    # plain step, the writer (format 11 at 0x000: code 0, distance 0), a plain step, store 2, store 3.
    writers = (0xC020, 0xC120, 0xC920, 0xC820, 0xC070, 0xC170, 0xC970)

    def third_register(comment):
        program = [load_x(0x2F5), base, store(0x300, 3)]
        k = 1
        for x in (0x2F0, 0x2F4):
            for w in writers:
                program += [load_x(x), plain, (w, 0x000, 0x1000), plain, store(0x300 + k, 2), store(0x301 + k, 3)]
                k += 2
        run(comment, program, k)

    third_register('the third register: store 3, then 0xC020, 0xC120, 0xC920, 0xC820, 0xC070, 0xC170, 0xC970 with '
                   'X 0x40000000, then with X 0; store 2 and store 3 after each')

    # Part 3: bits 3-0 = 12 and 8 against the second register (0, 0x40000000, 0xC0000000), with X 0x60000000, then
    # 0x08000000. Per block: X loaded, the register set, a plain step, the step with 12 and its store, the step
    # with 8 and its store, store 2. Store 3 at the end.
    program = []
    k = 0
    for x in (0x2F5, 0x2F6):
        for setter in (clear2, preset(0x4000), preset(0xC000)):
            program += [load_x(x), setter, plain, step(coef=0x1000, hw0=12), store(0x300 + k),
                        step(coef=0x1000, hw0=8), store(0x301 + k), store(0x302 + k, 2)]
            k += 3
    program.append(store(0x300 + k, 3))
    run('bits 3-0 = 12 and 8 (coefficient 0x1000) with the second register 0, 0x40000000, 0xC0000000; X 0x60000000, '
        'then 0x08000000', program, k + 1)

    # Part 4: format 10 at 0x006 and 0x009 with the ring watched. The ring filled with its own marker; X, the
    # result and the second register set; the format 10 steps; stores 3, 2 and 1; then ring words 0x000-0x00B
    # (from the moving base) loaded and stored, after 0x2F5 and 0x2F3 for the alignment. READDIFF shows any ring
    # word written, at 10 ms and 100 ms.
    ring_words = [0x2F5, 0x2F3] + list(range(0x000, 0x00C)) + [0x2F6]

    def ring_test(comment, f10s):
        program = [load_x(0x2F5), base, preset(0x1000), plain] + f10s
        program += [plain, store(0x300, 3), store(0x301, 2), store(0x302, 1), load_x(ring_words[0])]
        for k, a in enumerate(ring_words[1:]):
            program += [step(kind=4, addr=a, coef=0x4000, scale=1), store(0x303 + k)]
        run(comment, program, 3 + len(ring_words) - 1, ring=True)

    pair6, pair8 = (0x8060, 0x006, 0x7FFF), (0x8060, 0x008, 0x7FFF)
    zero9 = (0x8060, 0x009, 0x0000)
    ring_test('the ring: no format 10', [])
    ring_test('the ring: 0x8060 at 0x006 = 0x7FFF, then 0x8060 at 0x009 = 0 (session 21, mark 4)', [pair6, zero9])
    ring_test('the ring: 0x8060 at 0x006 = 0x7FFF alone', [pair6])
    ring_test('the ring: 0x8060 at 0x009 = 0 alone', [zero9])
    ring_test('the ring: 0x8060 at 0x009 = 0, then 0x8060 at 0x006 = 0x7FFF', [zero9, pair6])
    ring_test('the ring: 0x8060 at 0x008 = 0x7FFF, then 0x8060 at 0x009 = 0 (session 21, mark 5)', [pair8, zero9])

    # Part 5: format 10 0x8060 = 0x4000 at other addresses, stores 2 and 3 after each (the second register preset to
    # 0x10000000 before each). Last, as these may set state 1.07 never sets.
    program = [load_x(0x2F5), base]
    k = 0
    for a in (0x000, 0x004, 0x007, 0x00A, 0x00F, 0x018, 0x108):
        program += [load_x(0x2F5), preset(0x1000), plain, (0x8060, a, 0x4000), plain, store(0x300 + k, 2),
                    store(0x301 + k, 3)]
        k += 2
    run('format 10 0x8060 = 0x4000 at 0x000, 0x004, 0x007, 0x00A, 0x00F, 0x018, 0x108; store 2 and store 3 after each',
        program, k)

    third_register('the third register again, at the end')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session23():
    """The twenty-third session, for the WSP run milestone (docs/plans/wsp-run-milestone.md): the fields 1.07's
    Filter+Drive uses that sessions 1-22 never measured, each in the combinations Filter+Drive gives it (counted by
    scripts/wsp-fields.py, not copied): kinds 5, 6 and 7; bits 1-0 of the first halfword; format 00's bits 7, 8, 9
    and 12; the K input; and whether format 10's code 6 is an overflow. One full observer per variant: X, the
    result and the second register set, the step under test once, then the result, the second and third registers,
    X, the operand word and every data-memory word that changed. The combinations of bits are our own; no new field
    value is copied from 1.07."""
    marker = 0x005A5A00
    ring_marker = 0x00C3C300
    operand = 0x20000000                     # at 0x2F7, the step under test's operand in the banks
    lines = ['# WSP probe, session 23 (docs/plans/wsp-probe-session-23.md). Made by scripts/wsp-probe.py session23.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    words = {0x2F0: 0x40000000, 0x2F3: 0xC0000000, 0x2F4: 0x00000000, 0x2F5: 0x60000000, 0x2F6: 0x08000000,
             0x2F7: operand}
    new_mark('0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F4 = 0, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000, '
             '0x2F7 = 0x20000000; read back')
    for _ in range(12):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(3):
        add('READMEM 1 0x2f0 8')

    load_x = step(kind=4, addr=0x2F5, bit15=False)            # X = 0x60000000
    plain = step(bit15=False)

    def observe(comment, under_test, start=None):
        # Clear; the ring and 0x200-0x2EF marked; 0x2F7 put back (a step under test may store there); the results
        # marked. Then X, the result 0x30000000 (or `start`'s), the second register 0x10000000, the step under
        # test, and stores 1, 2, 3, then X x 1 stored. Read 0x2F0-0x303 and every marked word that changed.
        new_mark(comment)
        add('CLEAR 1 0 64')
        for _ in range(2):
            add(f'FILL 1 0 0x2f0 {ring_marker:#010x}')
            add('SPIN 2000')
        for _ in range(2):
            add(f'FILL 1 0x2f7 1 {operand:#010x}')
            add(f'FILL 1 0x300 4 {marker:#010x}')
            add('SPIN 2000')
        program = [load_x, start or step(coef=0x4000), step(hw0=0x0060, coef=0x1000, bit15=False), plain,
                   under_test, plain, store(0x300, 1), store(0x301, 2), store(0x302, 3),
                   step(coef=0x4000, scale=1), store(0x303, 1)]
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')
        add('WAIT 10')
        for _ in range(3):
            add('READMEM 1 0x2f0 20')
            add('SPIN 2000')
        add(f'READDIFF 1 0 0x2f0 {ring_marker:#010x}')   # once: every word may differ, and the results must fit

    # Part 1: kinds 5, 6 and 7, against kind 4 (a load), in Filter+Drive's commonest shapes: bits 6-4 = 7 with
    # bit 15 clear and coefficient 0; bit 15 set with a coefficient; and at a ring address.
    observe('control: a plain step', plain)
    for k in (4, 5, 6, 7):
        observe(f'kind {k} at 0x2F7, bits 6-4 = 7, bit 15 clear, coefficient 0',
                step(kind=k, addr=0x2F7, hw0=0x0070, bit15=False, coef=0))
    for k in (5, 6, 7):
        observe(f'kind {k} at 0x2F7, bit 15 set, coefficient 0x4000',
                step(kind=k, addr=0x2F7, coef=0x4000))
    for k in (5, 6, 7):
        observe(f'kind {k} at ring 0x010, bit 15 clear, coefficient 0',
                step(kind=k, addr=0x010, bit15=False, coef=0))

    # Part 2: bits 1-0 of the first halfword, with the inputs Filter+Drive gives them (bits 3-2 = 2: the second
    # register, 1: K, 0: X), bit 15 clear and coefficient 0, kind 0 unless said.
    for hw0, kind, what in ((0x0009, 0, 'bits 1-0 = 1, the second register'),
                            (0x0009, 2, 'bits 1-0 = 1, the second register, kind 2 at 0x2F7'),
                            (0x000B, 3, 'bits 1-0 = 3, the second register, kind 3 at 0x2F7'),
                            (0x0005, 0, 'bits 1-0 = 1, K'),
                            (0x0072, 0, 'bits 1-0 = 2, X, bits 6-4 = 7'),
                            (0x0002, 0, 'bits 1-0 = 2, X')):
        observe(f'{what} ({hw0:#06x}), bit 15 clear, coefficient 0',
                step(kind=kind, addr=0x2F7, hw0=hw0, bit15=False, coef=0))

    # Part 3: format 00's bits 8, 9, 12 and 7, alone with bits 6-4 = 7 (bit 15 clear, coefficient 0), and bits 8
    # and 9 with the result as the input (bits 3-2 = 3), bit 15 set, as Filter+Drive pairs them.
    for hw0, what in ((0x0170, 'bit 8'), (0x0270, 'bit 9'), (0x1070, 'bit 12'), (0x00F0, 'bit 7')):
        observe(f'{what} with bits 6-4 = 7 ({hw0:#06x}), bit 15 clear, coefficient 0',
                step(hw0=hw0, bit15=False, coef=0))
    for hw0, what in ((0x010C, 'bit 8'), (0x030C, 'bits 9 and 8'), (0x020C, 'bit 9')):
        observe(f'{what}, the result as input ({hw0:#06x}), bit 15 set, coefficient 0x4000',
                step(hw0=hw0, coef=0x4000))
    observe('bit 12, the second register as input, bits 6-4 = 7 (0x1078), bit 15 set, coefficient 0x4000',
            step(hw0=0x1078, coef=0x4000))

    # Part 4: the K input with bits 6-4 = 7 and bit 15 set, and the store of the second register (kind 2), as
    # Filter+Drive writes it.
    observe('K as input, bits 6-4 = 7 (0x0074), bit 15 set, coefficient 0x4000, kind 2 at 0x2F7',
            step(kind=2, addr=0x2F7, hw0=0x0074, coef=0x4000))

    # Part 5: is code 6 an overflow? The result made by a product that saturates (0x60000000 x 0.5 x 16), or one
    # that doesn't, then format 10 0x8060 at 0x006 = 0x4000: does the second register take 0x40000000?
    saturating = step(coef=0x4000, scale=3)
    observe('format 10 0x8060 at 0x006 = 0x4000, after a product that saturates', (0x8060, 0x006, 0x4000),
            start=saturating)
    observe('format 10 0x8060 at 0x006 = 0x4000, after one that does not', (0x8060, 0x006, 0x4000))
    observe('format 10 0x8060 at 0x00E = 0x4000 (code E), after a product that saturates', (0x8060, 0x00E, 0x4000),
            start=saturating)

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session24():
    """The twenty-fourth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md): the three readings
    the core model (crates/four0four-next-machine/src/wsp_core.rs) still guesses for 1.07's Filter+Drive. Which data
    word R is (the word the R input, the coefficient V of bits 1-0 and bit 9 read; session 23's ring held one value
    throughout), against loads of the ring at the step's address and 128, 256 and 384 words on, in the same pass;
    what kinds 5-7 do: most of Filter+Drive's point at 0x0C0-0x0FF, which suggests the working RAM (0x3000-0x30BF,
    three blocks of 64), so each is run with the working RAM marked and read back; and whether code 6 holds after
    the second register's arithmetic saturates. Our own combinations of bits."""
    marker = 0x005A5A00
    quarters = (0x01000000, 0x02000000, 0x03000000, 0x04000000)   # ring 0x000-0x07F, 0x080-0x0FF, ... (absolute)
    banks = 0x05000000                                             # 0x244-0x2EF
    lines = ['# WSP probe, session 24 (docs/plans/wsp-probe-session-24.md). Made by scripts/wsp-probe.py session24.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    words = {0x2F0: 0x40000000, 0x2F3: 0xC0000000, 0x2F4: 0x00000000, 0x2F5: 0x60000000, 0x2F6: 0x08000000,
             0x2F7: 0x20000000, 0x2F8: 0x12340000}
    new_mark('0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F4 = 0, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000, '
             '0x2F7 = 0x20000000, 0x2F8 = 0x12340000; read back')
    for _ in range(12):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(3):
        add('READMEM 1 0x2f0 9')

    load = lambda a: step(kind=4, addr=a, bit15=False)
    plain = step(bit15=False)
    copy = step(scale=1)                      # X x 0.5 x 2: X itself, as the result

    def run(comment, program, count, iram=False):
        # Clear; the ring in four quarters and 0x244-0x2EF filled; the results marked (and, with iram, the working
        # RAM: each block of 64 filled, and the words at 0x03 and 0x23 of each marked); run; read three times (and
        # the working RAM once).
        assert len(program) <= 64
        new_mark(comment)
        add('CLEAR 1 0 64')
        for _ in range(2):
            for q, v in enumerate(quarters):
                add(f'FILL 1 {0x80 * q:#05x} 0x80 {v:#010x}')
            add(f'FILL 1 0x244 0xac {banks:#010x}')
            add(f'FILL 1 0x300 {count:#x} {marker:#010x}')
            add('SPIN 2000')
        if iram:   # once: 1.07's driver writes the working RAM once
            for b in range(3):
                add(f'FILL 1 {0x3000 + 0x40 * b:#06x} 0x40 {0x0A000000 + b * 0x01000000:#010x}')
                for o in (0x03, 0x23):
                    add(f'MEM 1 {0x3000 + 0x40 * b + o:#06x} {0x0A000000 + b * 0x01000000 + o * 0x10000:#010x}')
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')
        add('WAIT 10')
        for _ in range(3):
            add(f'READMEM 1 0x300 {count}')
            add('SPIN 2000')
        if iram:
            add('READMEM 1 0x3000 192')

    # Part 1: which word R is. In one pass: the ring words at 0x010, 0x090, 0x110 and 0x190 loaded and stored (one
    # in each quarter, whatever the base); then R x 1 at 0x010, at 0x010 with coefficient 0x4080 (low bits 0x080,
    # in case the coefficient addresses it), at 0x2F7 (0x20000000, or the ring's 0x0F7) and at 0x2F8; the second
    # register (0x40000000) x V at 0x010; and bit 9's write (0 + R) at 0x010, stored with 2.
    def r_test(comment):
        program = [load(0x2F0), step(hw0=0x0060, coef=0x4000, bit15=False), plain]
        k = 0
        for a in (0x010, 0x090, 0x110, 0x190):
            program += [load(a), plain, copy, store(0x300 + k)]
            k += 1
        for addr, coef in ((0x010, 0x4000), (0x010, 0x4080), (0x2F7, 0x4000), (0x2F8, 0x4000)):
            program += [step(hw0=0x0004, addr=addr, coef=coef, scale=1), store(0x300 + k)]
            k += 1
        program += [step(hw0=0x0009, addr=0x010, coef=0, bit15=False), store(0x300 + k),
                    step(hw0=0x0200, addr=0x010, coef=0, bit15=False), plain, store(0x301 + k, 2)]
        run(comment, program, k + 2)

    r_test('R: ring words 0x010, 0x090, 0x110, 0x190 loaded; R x 1 at 0x010, at 0x010 with coefficient 0x4080, '
           'at 0x2F7, at 0x2F8; the second register x V at 0x010; bit 9 at 0x010')

    # Part 2: kinds 5-7, with the working RAM marked (blocks 0x0A000000, 0x0B000000, 0x0C000000; words 0x03 and
    # 0x23 of each 0x0Abb0000 + offset << 16). X 0x60000000, the result 0x30000000, the second register 0x10000000;
    # the step under test; then the result, the second and third registers, X, R x 1 at the step's address and
    # bit 9's write there, stored; and the working RAM read. A store into it shows which register and which word;
    # a load shows in X, R or the registers.
    def kind(comment, *under_test):
        program = [load(0x2F5), step(coef=0x4000), step(hw0=0x0060, coef=0x1000, bit15=False), plain,
                   *under_test, plain, plain, store(0x300), store(0x301, 2), store(0x302, 3), copy, store(0x303)]
        a = under_test[-1][1] & 0x3FF
        program += [step(hw0=0x0004, addr=a, coef=0x4000, scale=1), store(0x304),
                    step(hw0=0x0200, addr=a, coef=0, bit15=False), plain, store(0x305, 2)]
        run(comment, program, 6, iram=True)

    k = lambda kind_, addr=0x0C3, hw0=0, bit15=False, coef=0: step(kind=kind_, addr=addr, hw0=hw0, bit15=bit15,
                                                                    coef=coef)
    kind('control: a plain step, the working RAM marked', plain)
    for n in (5, 6, 7):
        kind(f'kind {n} at 0x0C3', k(n))
    for n in (5, 6, 7):
        kind(f'kind {n} at 0x0C3 with first-halfword bit 10', k(n, hw0=0x0400))
    kind('kind 7 at 0x0C3, bit 15 set, coefficient 0x4000 (X x 0.5)', k(7, bit15=True, coef=0x4000))
    kind('kind 4 (load X) at 0x0C3: the ring or the working RAM?', k(4))
    kind('kind 7 at 0x0E3', k(7, addr=0x0E3))
    kind('kind 6 at 0x0E3 with bit 10', k(6, addr=0x0E3, hw0=0x0400))
    kind('kind 7, then kind 5 three steps on, both at 0x0C3 with bit 10', k(7, hw0=0x0400), plain, plain,
         k(5, hw0=0x0400))
    kind('kind 7 at ring 0x020', k(7, addr=0x020))

    # Part 3: code 6 after the second register's arithmetic saturates (0x30000000 + 0x60000000, bit 8), or doesn't
    # (+ 0x08000000); and code E after it saturates. Format 10 0x8060 = 0x4000: does the register take 0x40000000?
    def code(comment, x_at, f10_addr):
        program = [load(0x2F5), step(coef=0x4000), load(x_at), plain, step(hw0=0x0170, coef=0, bit15=False),
                   plain, (0x8060, f10_addr, 0x4000), plain, store(0x300, 2)]
        run(comment, program, 1)

    code('code 6 (0x8060 at 0x006) after 0x30000000 + 0x60000000, saturated', 0x2F5, 0x006)
    code('code 6 after 0x30000000 + 0x08000000, not saturated', 0x2F6, 0x006)
    code('code E (0x8060 at 0x00E) after 0x30000000 + 0x60000000, saturated', 0x2F5, 0x00E)

    r_test('R again, at the end')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session25():
    """The twenty-fifth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md). Session 24 found R and
    B to be latches that kind 5-7 steps set; this asks from which word, and whether at once, with the ring filled in
    sixteen blocks of distinct values and each address the step uses loaded in the same pass. And first-halfword bit
    10, which 1.07's Filter+Drive sets in 56 steps and no session had measured: with R and B set to known values, its
    part in the register write. Each part also reads the whole ring, for any word a step writes. Our own
    combinations of bits."""
    lines = ['# WSP probe, session 25 (docs/plans/wsp-probe-session-25.md). Made by scripts/wsp-probe.py session25.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    words = {0x2F0: 0x40000000, 0x2F3: 0xC0000000, 0x2F5: 0x60000000, 0x2F8: 0x12340000}
    new_mark('0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F5 = 0x60000000, 0x2F8 = 0x12340000; read back')
    for _ in range(12):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(3):
        add('READMEM 1 0x2f0 9')

    load = lambda a: step(kind=4, addr=a, bit15=False)
    plain = step(bit15=False)
    copy = step(scale=1)                                   # X x 0.5 x 2: X itself, as the result
    r_read = step(hw0=0x0004, scale=1)                     # R x 0.5 x 2: R, as the result
    b_read = step(hw0=0x0200, coef=0, bit15=False)         # the second register = 0 + B
    block = lambda i: (i + 1) * 0x00110000                 # the ring's absolute block i of 32 words

    def part(comment, under_test, loads=(), latches=False):
        # The ring in sixteen blocks, 0x244-0x2EF and the results marked. In one pass: R and B read (0x300, 0x301);
        # the words at `loads` loaded and stored (0x302-); with `latches`, R set from 0x0C3 (kind 7) and B from
        # 0x0E3 (kind 5); X 0x60000000, the result 0x30000000, the second register 0x10000000; the steps under test;
        # then the result, the second and third registers, X, R and B stored. Read twice, and the ring once.
        new_mark(comment)
        add('CLEAR 1 0 64')
        for i in range(16):
            add(f'FILL 1 {0x20 * i:#05x} 0x20 {block(i):#010x}')
        add('FILL 1 0x244 0xac 0x05000000')
        add('FILL 1 0x300 0x10 0x005a5a00')
        add('SPIN 2000')
        program = [load(0x2F5), step(coef=0x4000), plain, r_read, store(0x300), b_read, plain, store(0x301, 2)]
        k = 2
        for a in loads:
            program += [load(a), plain, copy, store(0x300 + k)]
            k += 1
        if latches:
            program += [step(kind=7, addr=0x0C3, bit15=False, coef=0), step(kind=5, addr=0x0E3, bit15=False, coef=0)]
        program += [load(0x2F5), step(coef=0x4000), step(hw0=0x0060, coef=0x1000, bit15=False), plain,
                    *under_test,
                    store(0x300 + k), store(0x301 + k, 2), store(0x302 + k, 3), copy, store(0x303 + k),
                    r_read, store(0x304 + k), b_read, plain, store(0x305 + k, 2)]
        assert len(program) <= 64, len(program)
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')
        add('WAIT 10')
        for _ in range(2):
            add(f'READMEM 1 0x300 {k + 6}')
            add('SPIN 2000')
        add('READMEM 1 0 0x200')

    k = lambda kind, addr, hw0=0: step(kind=kind, addr=addr, hw0=hw0, bit15=False, coef=0)
    # The latches: which word, and when.
    part('kind 5 at 0x0C3', [k(5, 0x0C3)], loads=[0x0C3])
    part('kind 6 at 0x0C3', [k(6, 0x0C3)], loads=[0x0C3])
    part('kind 7 at 0x0C3', [k(7, 0x0C3)], loads=[0x0C3])
    part('kind 7 at 0x0E3', [k(7, 0x0E3)], loads=[0x0E3])
    part('kind 6 at ring 0x020', [k(6, 0x020)], loads=[0x020])
    part('kind 7 at 0x2F8 (0x12340000)', [k(7, 0x2F8)], loads=[0x2F8])
    part('kind 6 with bit 10 at 0x0C3', [k(6, 0x0C3, 0x0400)], loads=[0x0C3])
    part('kind 7 at 0x0E3, R read at the very next step', [k(7, 0x0E3), r_read], loads=[0x0E3])
    # Bit 10, with R from 0x0C3 and B from 0x0E3 (both loaded too): the result 0x30000000, X 0x60000000.
    lat = dict(loads=[0x0C3, 0x0E3], latches=True)
    part('bit 10 with bits 6-4 = 7 (0x0470)', [step(hw0=0x0470, coef=0, bit15=False)], **lat)
    part('bit 10 alone (0x0400)', [step(hw0=0x0400, coef=0, bit15=False)], **lat)
    part('bits 10 and 8 (0x0570)', [step(hw0=0x0570, coef=0, bit15=False)], **lat)
    part('bits 10 and 11 (0x0C70)', [step(hw0=0x0C70, coef=0, bit15=False)], **lat)
    part('bit 10, bits 6-4 = 7, kind 7 at 0x0103: the old R or the new?', [k(7, 0x103, 0x0470)],
         loads=[0x0C3, 0x0E3, 0x103], latches=True)
    part('bits 1-0 = 2 with X (0x0002), R and B apart', [step(hw0=0x0002, coef=0, bit15=False)], **lat)

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session26():
    """The twenty-sixth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md). Session 25 left two
    things open on Filter+Drive's path. Values 3, 6 and 7 of bits 10-8, the register write's addend: measured here with
    R, B and C each set to a different known word, alone, added to the result, and with the kinds and bits 1.07 pairs
    them with. And kind 7's change to R: three steps keep the third register counting up by 0x100 a sample and store
    it in ring word 0, so the ring holds a ramp whose every word differs, and a ring word R takes tells its relative
    address. Our own combinations of bits."""
    lines = ['# WSP probe, session 26 (docs/plans/wsp-probe-session-26.md). Made by scripts/wsp-probe.py session26.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def put(program, at):
        for n, (hw0, hw1, hw2) in enumerate(program, at):
            add(f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    words = {0x2F1: 0x02000000, 0x2F2: 0x04000000, 0x2F3: 0x00330000, 0x2F4: 0x00880000, 0x2F5: 0x60000000,
             0x2F6: 0x08000000, 0x2F8: 0x12340000, 0x2F9: 0x00ABC000, 0x2FA: 0x00DEF000}
    new_mark('0x2F1-0x2FA set (R, B, C sources, X, test words); read back')
    for _ in range(8):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(3):
        add('READMEM 1 0x2f0 11')

    plain = step(bit15=False)
    # The ramp: the third register = 0x100 x coefficient + itself (bits 6-4 = 4, bits 10-8 = 5, bit 12), then stored
    # in ring word 0. The ring base goes down by one a sample, so relative word a holds the count of a samples ago.
    new_mark('the third register set to 0; then steps 0-2 count it up 0x100 a sample into ring word 0; the ring read')
    put([(0x1000, 0x0000, 0x0000)], 0)
    add('WAIT 10')
    put([step(hw0=0x1540, coef=0x0001, bit15=False), plain, store(0x000, 3)], 0)
    add('WAIT 50')
    for _ in range(2):
        add('READMEM 1 0 0x200')
        add('SPIN 2000')

    load = lambda a: step(kind=4, addr=a, bit15=False)
    copy = step(scale=1)                                   # X x 0.5 x 2: X itself, as the result
    r_read = step(hw0=0x0004, scale=1)                     # R x 0.5 x 2: R, as the result
    b_read = step(hw0=0x0200, coef=0, bit15=False)         # the second register = 0 + B
    v_read = step(hw0=0x0001, coef=0)                      # X x V, as the result
    k = lambda kind, addr, hw0=0, coef=0: step(kind=kind, addr=addr, hw0=hw0, bit15=False, coef=coef)

    def part(comment, under_test, loads=(), latches=(), ring=False):
        # Steps 0-2 (the ramp) stay. From step 3, each result stored in its own word from 0x300, named in the
        # comment line: the count, R and B at the start of the pass; the ring words at `loads`; X 0x60000000, the
        # result 0x30000000, the second register 0x10000000; `latches`; the steps under test, where 'R' reads R
        # there; then the result, the second and third registers, X, R, X x V and B. Read twice.
        new_mark(comment)
        add('CLEAR 1 3 61')
        add('FILL 1 0x300 0x20 0x005a5a00')
        add('SPIN 2000')
        names, program = [], []

        def keep(name, *steps, f=1):
            program.extend(steps)
            program.append(store(0x300 + len(names), f))
            names.append(name)

        keep('count', f=3)
        keep('R before', r_read)
        keep('B before', b_read, plain, f=2)
        for a in loads:
            keep(f'ring {a:#05x}', load(a), plain, copy)
        program.extend([load(0x2F5), step(coef=0x4000), step(hw0=0x0060, coef=0x1000, bit15=False), plain])
        program.extend(latches)
        for s in under_test:
            if s == 'R':
                keep('R here', r_read)
            else:
                program.append(s)
        keep('result')
        keep('second', f=2)
        keep('third', f=3)
        keep('X', copy)
        keep('R', r_read)
        keep('X x V', v_read)
        keep('B', b_read, plain, f=2)
        assert len(program) <= 61 and len(names) <= 0x20, (len(program), len(names))
        add(f'# 0x300-: {", ".join(names)}')
        put(program, 3)
        add('WAIT 10')
        for _ in range(2):
            add(f'READMEM 1 0x300 {len(names)}')
            add('SPIN 2000')
        if ring:
            add('READMEM 1 0 0x200')

    # Kind 7 and R. The ring is a ramp, so any ring word R takes names its relative address.
    r_known = k(6, 0x2F1)                                  # R = 0x02000000 first
    part('kind 7 at ring 0x0C3, as session 25', [k(7, 0x0C3)], loads=[0x0C3, 0x080], ring=True)
    part('kind 7 at ring 0x0E3, as session 25', [k(7, 0x0E3)], loads=[0x0E3, 0x080])
    part('R = 0x02000000, then kind 7 at ring 0x0C3', [r_known, k(7, 0x0C3)], loads=[0x0C3, 0x080])
    part('R = 0x02000000, then kind 7 at 0x2F3 (0x00330000)', [r_known, k(7, 0x2F3)], loads=[0x080])
    part('R = 0x02000000, then kind 7 at 0x2F4 (0x00880000)', [r_known, k(7, 0x2F4)], loads=[0x080])
    part('R = 0x02000000, then kind 7 at 0x2F8 (0x12340000)', [r_known, k(7, 0x2F8)], loads=[0x080])
    part('R = 0x02000000, kind 7 at 0x2F3, kind 5 at 0x2F2', [r_known, k(7, 0x2F3), k(5, 0x2F2)], loads=[0x080])
    part('R = 0x02000000, kind 7 at 0x2F3, kind 7 at 0x2F4', [r_known, k(7, 0x2F3), k(7, 0x2F4)], loads=[0x080])
    part('R = 0x02000000, kind 7 at 0x2F3, R read at once and two steps on', [r_known, k(7, 0x2F3), 'R', plain, 'R'],
         loads=[0x080])

    # Bits 10-8 = 3, 6 and 7, with C 0x08000000, R 0x02000000 and B 0x04000000 set in that order each pass, X
    # 0x60000000, the result 0x30000000, the second register 0x10000000, the third the count, and the word at the
    # step's address 0x00ABC000. Each result is one of these, or a sum, and says which.
    lat = dict(latches=[k(7, 0x2F6), k(6, 0x2F1), k(5, 0x2F2)])
    t = lambda hw0, kind=0, addr=0x2F9, coef=0, bit15=False: [step(kind, bit15, addr, coef, hw0)]
    part('bits 10-8 = 3 alone (0x0300)', t(0x0300), **lat)
    part('bits 10-8 = 6 alone (0x0600)', t(0x0600), **lat)
    part('bits 10-8 = 7 alone (0x0700)', t(0x0700), **lat)
    part('3 with the result (0x0370)', t(0x0370), **lat)
    part('6 with the result (0x0670)', t(0x0670), **lat)
    part('7 with the result (0x0770)', t(0x0770), **lat)
    part('3 taken from the result (0x0B70)', t(0x0B70), **lat)
    part('3 with a kind 4 load at 0x2FA (0x00DEF000)', t(0x0300, kind=4, addr=0x2FA), **lat)
    part('3 with the result and a kind 5 at 0x2FA', t(0x0370, kind=5, addr=0x2FA), **lat)
    part('6 with a kind 4 load at 0x2FA', t(0x0600, kind=4, addr=0x2FA), **lat)
    part('7 with an unwritten product, coefficient 0x2000', t(0x0700, coef=0x2000), **lat)
    part('7 with bits 1-0 = 2, product written (0x0702)', t(0x0702, bit15=True), **lat)
    part('3 with the result times 0.5 written (0x030C)', t(0x030C, coef=0x4000, bit15=True), **lat)

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session27():
    """The twenty-seventh session, for the WSP run milestone (docs/plans/wsp-run-milestone.md). Session 26 found
    that bits 1-0 = 1 with the X input take C's low half, where sessions 23 and 25 fit its top half with other inputs
    and with bits 1-0 = 2. This sets C to words whose halves differ (and differ in sign), and runs every bits 1-0
    mode with every input 1.07's Filter+Drive uses, and bits 1-0 = 2 with bit 15 and a coefficient, each product
    stored. Our own combinations of bits."""
    lines = ['# WSP probe, session 27 (docs/plans/wsp-probe-session-27.md). Made by scripts/wsp-probe.py session27.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    # C sources: top half 0.125, low half 0xC000; top 0.75, low 0x2000; top -0.5, low 0x4000; and 0.
    words = {0x2F0: 0x00000000, 0x2F1: 0x40000000, 0x2F2: 0x04000000, 0x2F3: 0x1000C000, 0x2F4: 0x60002000,
             0x2F5: 0x60000000, 0x2F6: 0xC0004000}
    new_mark('0x2F0-0x2F6 set (C sources, R 0x40000000, B 0x04000000, X); read back')
    for _ in range(8):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(3):
        add('READMEM 1 0x2f0 7')

    plain = step(bit15=False)
    copy = step(scale=1)                                   # X x 0.5 x 2: X itself, as the result
    r_read = step(hw0=0x0004, scale=1)                     # R x 0.5 x 2: R, as the result
    b_read = step(hw0=0x0200, coef=0, bit15=False)         # the second register = 0 + B
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    # (name, hw0, bit 15, coefficient): the result-input one first, while the result is 0x30000000.
    tests = [('1 result in', 0x000D, False, 0), ('1 X in', 0x0001, False, 0), ('1 R in', 0x0005, False, 0),
             ('1 second in', 0x0009, False, 0), ('1 X in b15 0.5', 0x0001, True, 0x4000),
             ('2 X in', 0x0002, False, 0), ('2 second in', 0x000A, False, 0),
             ('2 X in b15 0.5', 0x0002, True, 0x4000), ('2 X in b15 0.25', 0x0002, True, 0x2000),
             ('2 second in b15 0.5', 0x000A, True, 0x4000), ('3 second in', 0x000B, False, 0),
             ('3 X in', 0x0003, False, 0)]

    def part(comment, c_from, ring_fill=None):
        # X 0x60000000, the result 0x30000000, the second register 0x10000000, the third 0x08000000; C from
        # `c_from`, R 0x40000000, B 0x04000000; then each test, its result stored in its own word from 0x300;
        # then the second and third registers, X, R and B. Read twice.
        new_mark(comment)
        add('CLEAR 1 0 64')
        if ring_fill is not None:
            for i in range(16):
                add(f'FILL 1 {0x20 * i:#05x} 0x20 {ring_fill:#010x}')
        add('FILL 1 0x300 0x20 0x005a5a00')
        add('SPIN 2000')
        names, program = [], []

        def keep(name, *steps, f=1):
            program.extend(steps)
            program.append(store(0x300 + len(names), f))
            names.append(name)

        program.extend([step(kind=4, addr=0x2F5, bit15=False), step(coef=0x4000),
                        step(hw0=0x0060, coef=0x1000, bit15=False), step(hw0=0x1060, coef=0x0800, bit15=False),
                        k(7, c_from), k(6, 0x2F1), k(5, 0x2F2), plain, plain])
        for name, hw0, bit15, coef in tests:
            keep(name, step(hw0=hw0, bit15=bit15, coef=coef))
        keep('second', plain, f=2)
        keep('third', f=3)
        keep('X', copy)
        keep('R', r_read)
        keep('B', b_read, plain, f=2)
        assert len(program) <= 64 and len(names) <= 0x20, (len(program), len(names))
        add(f'# 0x300-: {", ".join(names)}')
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')
        add('WAIT 10')
        for _ in range(2):
            add(f'READMEM 1 0x300 {len(names)}')
            add('SPIN 2000')

    part('C = 0x1000C000 (top 0.125, low 0xC000) from 0x2F3', 0x2F3)
    part('C = 0x60002000 (top 0.75, low 0x2000) from 0x2F4', 0x2F4)
    part('C = 0xC0004000 (top -0.5, low 0x4000) from 0x2F6', 0x2F6)
    part('C = 0 from 0x2F0', 0x2F0)
    part('C = 0x1000C000 from ring 0x0C3, the ring filled with it', 0x0C3, ring_fill=0x1000C000)

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session28():
    """The twenty-eighth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 7). 1.07's Isolator
    leans on three step forms no session has measured: bits 6-4 = 1 with an addend (taken as the register itself,
    so the bands add), bits 1-0 = 3 with bit 15 (bit 15 changes what 2 does), and bits 1-0 = 1 with bit 15 at scale
    x4 with a register write. This runs each, with C set to words whose halves differ, and steps shaped like
    Isolator's (in kinds of step, not copied). Our own combinations of bits."""
    lines = ['# WSP probe, session 28 (docs/plans/wsp-probe-session-28.md). Made by scripts/wsp-probe.py session28.',
             '# Outputs unplugged. Core 1 is written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    # C sources: top 0.125, low 1/16; top 0.25, low 1/32; top 0.125, low 0.75 (as session 27).
    words = {0x2F0: 0x00000000, 0x2F1: 0x40000000, 0x2F2: 0x04000000, 0x2F3: 0x10001000, 0x2F4: 0x20000800,
             0x2F5: 0x60000000, 0x2F6: 0x1000C000}
    new_mark('0x2F0-0x2F6 set (C sources, R 0x40000000, B 0x04000000, X); read back')
    for _ in range(8):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(3):
        add('READMEM 1 0x2f0 7')

    plain = step(bit15=False)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    second_preset = step(hw0=0x0060, coef=0x1000, bit15=False)          # the second register = 0x10000000
    third_preset = step(hw0=0x1060, coef=0x0800, bit15=False)           # the third register = 0x08000000

    def part(comment, c_from, body):
        # X 0x60000000, the result 0x30000000, the second register 0x10000000, the third 0x08000000; C from
        # `c_from`, R 0x40000000, B 0x04000000; then `body(keep, slot)`, each result in its own word from 0x300.
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('FILL 1 0x300 0x20 0x005a5a00')
        add('SPIN 2000')
        names, program = [], []

        def keep(name, *steps, f=1):
            program.extend(steps)
            program.append(store(0x300 + len(names), f))
            names.append(name)

        def slot(name):
            names.append(name)
            return 0x300 + len(names) - 1

        program.extend([step(kind=4, addr=0x2F5, bit15=False), step(coef=0x4000), second_preset, third_preset,
                        k(7, c_from), k(6, 0x2F1), k(5, 0x2F2), plain, plain])
        body(keep, slot, program)
        assert len(program) <= 64 and len(names) <= 0x20, (len(program), len(names))
        add(f'# 0x300-: {", ".join(names)}')
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')
        add('WAIT 10')
        for _ in range(2):
            add(f'READMEM 1 0x300 {len(names)}')
            add('SPIN 2000')

    def products(keep, slot, program):
        for name, hw0, bit15, coef, scale in [
                ('1 X b15 x4', 0x0001, True, 0, 2), ('1 X x4', 0x0001, False, 0, 2),
                ('3 X b15 0.5', 0x0003, True, 0x4000, 0), ('3 X b15 0.25', 0x0003, True, 0x2000, 0),
                ('3 X b15 x4', 0x0003, True, 0, 2), ('3 second b15 0.5', 0x000B, True, 0x4000, 0),
                ('3 X x4', 0x0003, False, 0, 2)]:
            keep(name, step(hw0=hw0, bit15=bit15, coef=coef, scale=scale))
        # Isolator-shaped: bits 1-0 = 1, bit 15, x4, the second register = the result, a kind 5 in the step; then
        # bits 1-0 = 3, bit 15, x4, the third register = the result, a kind 2 store of the second register.
        keep('I1 result', step(hw0=0x0071, kind=5, addr=0x2F2, coef=0, scale=2))
        keep('I1 second', plain, f=2)
        program.append(step(hw0=0x1073, kind=2, addr=slot('I2 its store'), coef=0, scale=2))
        keep('I2 result')
        keep('I2 third', plain, f=3)
        keep('B', step(hw0=0x0200, coef=0, bit15=False), plain, f=2)

    part('C = 0x10001000 (top 0.125, low 1/16) from 0x2F3', 0x2F3, products)
    part('C = 0x20000800 (top 0.25, low 1/32) from 0x2F4', 0x2F4, products)
    part('C = 0x1000C000 (top 0.125, low 0.75) from 0x2F6', 0x2F6, products)

    def accumulate(keep, slot, program):
        # Bits 6-4 = 1 with an addend, from the second register 0x10000000 (the third 0x08000000) each time.
        for name, hw0 in [('0x0110 +X', 0x0110), ('0x0210 +B', 0x0210), ('0x0310 +R', 0x0310),
                          ('0x0410 +second', 0x0410), ('0x0910 -X', 0x0910), ('0x0010 alone', 0x0010)]:
            program.extend([second_preset, plain, step(hw0=hw0, coef=0, bit15=False), plain])
            keep(f'{name}: second', f=2)
        for name, hw0 in [('0x1110 third +X', 0x1110), ('0x1510 third +third', 0x1510)]:
            program.extend([second_preset, third_preset, plain, step(hw0=hw0, coef=0, bit15=False), plain])
            keep(f'{name}: third', f=3)
            keep(f'{name}: second', f=2)

    part('bits 6-4 = 1 with an addend', 0x2F3, accumulate)

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session29():
    """The twenty-ninth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 8). Voice Trans,
    Delay and DJFX Looper run format 01 steps, which pair a memory operand in the second halfword with one in the
    third; Delay's go through 0x308-0x30F, most likely the ports of the 8 MB delay memory, whose buffers 1.07 sets in
    core 1's working RAM at 0x3014-0x301C. Part 1: format 01's third-halfword operand for each kind, on data words.
    Part 2: with the working RAM as Delay leaves it, a counter stored each sample at 0x308, 0x30A or 0x30B (format 01
    and 00), and 0x30C-0x30F loaded each sample: what comes back, and how many samples later. Part 3: the same with
    that table cleared. Our own combinations of bits; the table's nine words are 1.07's (approved 2026-12-16)."""
    lines = ['# WSP probe, session 29 (docs/plans/wsp-probe-session-29.md). Made by scripts/wsp-probe.py session29.',
             '# Outputs unplugged. Core 1 and its working RAM are written to, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def f01(kind1, addr1, kind2, addr2, hw0=0x4000):
        # Format 01: an operand in each of the second and third halfwords (bits 12-10 the kind, 9-0 the address).
        return (hw0, kind1 << 10 | addr1, kind2 << 10 | addr2)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def put(program, first):
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {first + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    new_mark("core 1's program cleared")
    add('CLEAR 1 0 1536')
    add('WAIT 100')

    words = {0x2F0: 0x00000000, 0x2F1: 0x40000000, 0x2F2: 0x04000000, 0x2F3: 0x10001000, 0x2F4: 0x20000800,
             0x2F5: 0x60000000, 0x2F6: 0x0C000000, 0x2F7: 0x50000000}
    new_mark('0x2F0-0x2F7 set (0; R, B and C sources; X 0x60000000; 0x0C000000; 0x50000000); read back')
    for _ in range(4):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(3):
        add('READMEM 1 0x2f0 8')

    plain = step(bit15=False)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    copy = step(scale=1)                                   # X x 0.5 x 2: X itself, as the result
    r_read = step(hw0=0x0004, scale=1)                     # R x 0.5 x 2: R, as the result
    b_read = step(hw0=0x0200, coef=0, bit15=False)         # the second register = 0 + B
    v_read = step(hw0=0x0001, coef=0)                      # X x V, as the result
    out = 0x260                                            # results from here (0x300- may be the delay ports)

    def part(comment, under_test):
        # X 0x60000000, the result 0x30000000, the second register 0x10000000, the third 0x08000000, C 0x10001000,
        # R 0x40000000, B 0x04000000; the step under test; then the result, the second and third registers, X, R,
        # X x V and B, each in its own word from 0x260, and the targets 0x2E0-0x2E3 (filled first). Read twice.
        new_mark(comment)
        add('CLEAR 1 0 64')
        add(f'FILL 1 {out:#05x} 0x10 0x005a5a00')
        add('FILL 1 0x2e0 4 0x005a5a00')
        add('SPIN 2000')
        names, program = [], []

        def keep(name, *steps, f=1):
            program.extend(steps)
            program.append(store(out + len(names), f))
            names.append(name)

        program.extend([step(kind=4, addr=0x2F5, bit15=False), step(coef=0x4000),
                        step(hw0=0x0060, coef=0x1000, bit15=False), step(hw0=0x1060, coef=0x0800, bit15=False),
                        k(7, 0x2F3), k(6, 0x2F1), k(5, 0x2F2), plain, plain])
        program.extend(under_test)
        keep('result')
        keep('second', f=2)
        keep('third', f=3)
        keep('X', copy)
        keep('R', r_read)
        keep('X x V', v_read)
        keep('B', b_read, plain, f=2)
        assert len(program) <= 64 and len(names) <= 0x10, (len(program), len(names))
        add(f'# {out:#05x}-: {", ".join(names)}; then 0x2E0-0x2E3')
        put(program, 0)
        add('WAIT 10')
        for _ in range(2):
            add(f'READMEM 1 {out:#05x} {len(names)}')
            add('READMEM 1 0x2e0 4')
            add('SPIN 2000')

    # Part 1: the third halfword's kind, the second halfword an empty operand (kind 0 at 0x2F0).
    part('format 01, third halfword kind 1 (store the result?) at 0x2E0', [f01(0, 0x2F0, 1, 0x2E0)])
    part('format 01, third halfword kind 2 (store the second register?) at 0x2E1', [f01(0, 0x2F0, 2, 0x2E1)])
    part('format 01, third halfword kind 3 (store the third register?) at 0x2E2', [f01(0, 0x2F0, 3, 0x2E2)])
    part('format 01, third halfword kind 4 at 0x2F7 (loads X 0x50000000, session 7)', [f01(0, 0x2F0, 4, 0x2F7)])
    part('format 01, third halfword kind 5 at 0x2F6 (B = 0x0C000000?)', [f01(0, 0x2F0, 5, 0x2F6)])
    part('format 01, third halfword kind 6 at 0x2F6 (R = 0x0C000000?)', [f01(0, 0x2F0, 6, 0x2F6)])
    part('format 01, third halfword kind 7 at 0x2F4 (C = 0x20000800?)', [f01(0, 0x2F0, 7, 0x2F4)])
    part('format 01, kind 0 in both (does format 01 itself write anything?)', [f01(0, 0x2F0, 0, 0x2F0)])
    part('format 01, kind 3 at 0x2E2 and kind 3 at 0x2E3: both stored?', [f01(3, 0x2E2, 3, 0x2E3)])
    part('format 01, kind 2 at 0x2E1 and kind 2 at 0x2E3: both stored?', [f01(2, 0x2E1, 2, 0x2E3)])
    part('format 01, kind 4 at 0x2F5 and kind 4 at 0x2F7: which X?', [k(4, 0x2F0), f01(4, 0x2F5, 4, 0x2F7)])
    part('format 01, kind 4 at 0x2F7 and kind 7 at 0x2F4: X and C', [f01(4, 0x2F7, 7, 0x2F4)])
    part('format 01 with bits 1-0 = 1 (0x4001), kind 4 at 0x2F7 and kind 7 at 0x2F4: a product?',
         [f01(4, 0x2F7, 7, 0x2F4, hw0=0x4001)])

    # Part 2: the delay memory. Each sample: the third register counts up 0x4000 from `start` (bits 6-4 = 5, so
    # 4 << 12, + itself, bit 12) and is stored in data word 0x27F; the step under test stores it (or the second
    # register, set to it); then 0x30C-0x30F are loaded by format 01 and by format 00, each copied to its own word.
    table = [0x001F880C, 0x00220000, 0x00236000, 0x0024C000, 0x0024E000, 0x00035886, 0x00035886, 0x0004B886,
             0x0004B886]

    def delay(comment, start, under_test, table_words):
        new_mark(comment)
        for i, v in enumerate(table_words):
            add(f'MEM 1 {0x3014 + i:#06x} {v:#010x}')
        add('READMEM 1 0x3014 9')
        add('CLEAR 1 0 64')
        add('FILL 1 0x260 0x20 0x005a5a00')
        add('FILL 1 0x2e0 4 0x005a5a00')
        add('FILL 1 0x300 0x20 0x005a5a00')
        add('SPIN 2000')
        # The counter: the third register = start, then counting.
        put([step(hw0=0x1060, coef=start >> 16, bit15=False)], 0)
        add('WAIT 10')
        program = [step(hw0=0x1550, coef=0x0004, bit15=False), plain, store(0x27F, 3),
                   step(hw0=0x0020, coef=0, bit15=False), plain]  # the second register = the third
        program.extend(under_test)
        names = []
        for a in range(0x30C, 0x310):
            program.extend([f01(4, a, 0, 0x2F0), plain, copy, store(0x260 + len(names))])
            names.append(f'{a:#05x} by format 01')
        for a in range(0x30C, 0x310):
            program.extend([k(4, a), plain, copy, store(0x260 + len(names))])
            names.append(f'{a:#05x} by format 00')
        assert len(program) <= 64, len(program)
        add(f'# 0x260-: {", ".join(names)}; 0x27F: the count; then 0x2E0-0x2E3, 0x300-0x31F, 0x3014-0x301C')
        put(program, 1)
        put([(0, 0, 0)], 0)          # the start step off: the count runs from here
        for wait in (10, 90, 900):
            add(f'WAIT {wait}')
            add('READMEM 1 0x260 0x20')
            add('READMEM 1 0x2e0 4')
            add('READMEM 1 0x300 0x20')
            add('READMEM 1 0x3014 9')
        add('CLEAR 1 0 64')          # stop writing before the next part
        add('WAIT 10')

    delay("Delay's table; the count stored by format 01 at 0x2E0 and 0x308 (from 0x00000000)", 0x00000000,
          [f01(3, 0x2E0, 3, 0x308)], table)
    delay("Delay's table; the second register stored by format 01 at 0x30A and 0x2E1 (from 0x10000000)", 0x10000000,
          [f01(2, 0x30A, 2, 0x2E1)], table)
    delay("Delay's table; the second register stored by format 01 at 0x30B and 0x2E1 (from 0x20000000)", 0x20000000,
          [f01(2, 0x30B, 2, 0x2E1)], table)
    delay("Delay's table; the count stored by format 00 at 0x30A and 0x308 (from 0x30000000)", 0x30000000,
          [store(0x30A, 3), store(0x308, 3)], table)
    delay("the table cleared; format 01 at 0x308 and 0x30A as in the first two (from 0x40000000)", 0x40000000,
          [f01(3, 0x2E0, 3, 0x308), f01(2, 0x30A, 2, 0x2E1)], [0] * 9)

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session30():
    """The thirtieth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 8). Run with DELAY on
    (TIME fully left at the start). Part A writes nothing: while TIME is turned, it reads Delay's working-RAM table,
    the delay ports 0x308-0x30F and the two crossfade steps 1.07's Delay keeps at 57 and 63, to see how 1.07 moves
    the taps. Part B: format 01 with a read beside a read (session 29's mark 14 left a latch with another word),
    with the ring filled with a marker. Part C: with Delay's table, different values stored at 0x309, 0x30A and
    0x30B, read back at 0x30C-0x30F over 2.5 s. Our own combinations of bits; the table's nine words are 1.07's
    (approved 2026-12-16)."""
    lines = ['# WSP probe, session 30 (docs/plans/wsp-probe-session-30.md). Made by scripts/wsp-probe.py session30.',
             '# Outputs unplugged; DELAY on. Core 1 is written to from MARK 7, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def f01(kind1, addr1, kind2, addr2, hw0=0x4000):
        return (hw0, kind1 << 10 | addr1, kind2 << 10 | addr2)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def put(program, first):
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {first + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    # Part A: watch only. Ten reads a mark, 200 ms apart.
    for m in range(1, 7):
        new_mark(f'watching Delay ({m} of 6): the table, the ports, steps 57 and 63; TIME turned meanwhile')
        for _ in range(10):
            add('WAIT 200')
            add('READMEM 1 0x3014 9')
            add('READMEM 1 0x308 8')
            add('READSTEP 1 57 1')
            add('READSTEP 1 63 1')

    new_mark("core 1's program cleared; the words set (8 times); the ring filled with 0x0C003000")
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    words = {0x2F0: 0x00000000, 0x2F1: 0x40000000, 0x2F2: 0x04000000, 0x2F3: 0x10001000, 0x2F4: 0x20000800,
             0x2F5: 0x60000000, 0x2F6: 0x0C000000, 0x2F7: 0x50000000}
    for _ in range(8):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    add('FILL 1 0 0x200 0x0c003000')
    for _ in range(2):
        add('READMEM 1 0x2f0 8')
    add('READMEM 1 0 0x200')

    plain = step(bit15=False)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    copy = step(scale=1)                                   # X x 0.5 x 2: X itself, as the result
    r_read = step(hw0=0x0004, scale=1)                     # R x 0.5 x 2: R, as the result
    b_read = step(hw0=0x0200, coef=0, bit15=False)         # the second register = 0 + B
    v_top = step(hw0=0x0001, coef=0, bit15=False)          # X x V (C's top half)
    v_low = step(hw0=0x0001, coef=0)                       # X x C's low half (bit 15)

    def part(comment, test):
        # X 0x60000000, the result 0x30000000, the second register 0x10000000, the third 0x08000000, C 0x10001000,
        # R 0x40000000, B 0x04000000; the step under test; then the registers, each in its own word from 0x260.
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('SPIN 2000')
        names, program = [], []

        def keep(name, *steps, f=1):
            program.extend(steps)
            program.append(store(0x260 + len(names), f))
            names.append(name)

        program.extend([step(kind=4, addr=0x2F5, bit15=False), step(coef=0x4000),
                        step(hw0=0x0060, coef=0x1000, bit15=False), step(hw0=0x1060, coef=0x0800, bit15=False),
                        k(7, 0x2F3), k(6, 0x2F1), k(5, 0x2F2), plain, plain, test, plain])
        keep('result')
        keep('second', f=2)
        keep('third', f=3)
        keep('X', copy)
        keep('R', r_read)
        keep('X x V', v_top)
        keep('X x C low', v_low)
        keep('B', b_read, plain, f=2)
        assert len(program) <= 64
        add(f'# 0x260-: {", ".join(names)}; then 0x2E0')
        put(program, 0)
        add('WAIT 10')
        for _ in range(2):
            add(f'READMEM 1 0x260 {len(names)}')
            add('READMEM 1 0x2e0 1')
            add('SPIN 2000')

    part('format 01: load 0x2F7, then kind 7 at 0x2F4 (session 29, mark 14 again)', f01(4, 0x2F7, 7, 0x2F4))
    part('format 01: kind 7 at 0x2F4, then load 0x2F7 (swapped)', f01(7, 0x2F4, 4, 0x2F7))
    part('format 01: load 0x2F7, then kind 5 at 0x2F6 (B)', f01(4, 0x2F7, 5, 0x2F6))
    part('format 01: load 0x2F7, then kind 6 at 0x2F6 (R)', f01(4, 0x2F7, 6, 0x2F6))
    part('format 01: load ring 0x010 (the marker), then kind 7 at 0x2F4', f01(4, 0x010, 7, 0x2F4))
    part('format 01: kind 7 at ring 0x0F4 alone', f01(0, 0x2F0, 7, 0x0F4))
    part('format 01: load 0x2F7, then kind 7 at ring 0x044', f01(4, 0x2F7, 7, 0x044))
    part('format 01: store the result at 0x2E0, then kind 7 at 0x2F4', f01(1, 0x2E0, 7, 0x2F4))

    # Part C: the ports. Each sample the third register counts up 0x2000 (2 << 12, + itself); 0x309 takes it,
    # 0x30A it + 0x40000000 (B), 0x30B minus it; 0x30C-0x30F are loaded and copied to 0x260-0x263, the count to 0x27F.
    table = [0x001F880C, 0x00220000, 0x00236000, 0x0024C000, 0x0024E000, 0x00035886, 0x00035886, 0x0004B886,
             0x0004B886]
    new_mark("Delay's table; the count at 0x309, + 0x40000000 at 0x30A, negated at 0x30B; read over 2.5 s")
    for i, v in enumerate(table):
        add(f'MEM 1 {0x3014 + i:#06x} {v:#010x}')
    add('CLEAR 1 0 64')
    add('SPIN 2000')
    put([step(hw0=0x1060, coef=0, bit15=False)], 0)        # the third register = 0
    add('WAIT 10')
    program = [step(hw0=0x1550, coef=0x0002, bit15=False), k(5, 0x2F1), plain,
               step(hw0=0x0220, coef=0, bit15=False), plain, store(0x30A, 2),
               step(hw0=0x00A0, coef=0, bit15=False), plain, store(0x30B, 2),
               store(0x309, 3), store(0x27F, 3)]
    for i, a in enumerate(range(0x30C, 0x310)):
        program.extend([k(4, a), plain, copy, store(0x260 + i)])
    assert len(program) <= 63
    add('# 0x260-: 0x30C, 0x30D, 0x30E, 0x30F loaded; 0x27F: the count (2 x 0x1000 a sample)')
    put(program, 1)
    put([(0, 0, 0)], 0)
    for wait in (10, 90, 900, 1100, 400):
        add(f'WAIT {wait}')
        add('READMEM 1 0x260 0x20')
        add('READMEM 1 0x308 8')
        add('READMEM 1 0x3014 9')
    add('CLEAR 1 0 64')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session31():
    """The thirty-first session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 8): session 30's
    watch again, which ran without DELAY on. Run with DELAY on, TIME fully left at the start. Nothing is written:
    every 200 ms it reads core 1's working RAM to 0x303F (Delay's table at 0x3014-0x301C), the delay ports 0x308-0x30F and
    the first 100 program steps (the crossfade's direction at 57 and 63), while TIME is turned (marks 1-6) and
    after (7, 8)."""
    lines = ['# WSP probe, session 31 (docs/plans/wsp-probe-session-31.md). Made by scripts/wsp-probe.py session31.',
             '# Outputs unplugged; DELAY on. Nothing is written but the restore at the end.', '']
    add = lines.append
    for m in range(1, 9):
        add('')
        turning = 'TIME turned meanwhile' if m <= 6 else 'knobs left alone'
        add(f'MARK {m}   # watching Delay ({m} of 8, {turning}): working RAM, the ports, steps 0-99')
        for _ in range(10):
            add('WAIT 200')
            add('READMEM 1 0x3000 0x40')
            add('READMEM 1 0x308 8')
            add('READSTEP 1 0 100')
    add('')
    add('MARK 9   # put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'



def session32():
    """The thirty-second session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 10). Run with
    DJFX LOOPER on, so core 1's working RAM holds the table 1.07 gives it (two write words, no read word); nothing of
    it is written here. Mark 1 reads it. Parts L: each sample a count stored at 0x308, an address put in the second
    register, a kind-0 step at 0x20A (or 0x210), and the three ports from there loaded: does the step ask for a read,
    and do the ports get two neighbouring words and the fraction? Part D: the same with Delay's table (1.07's nine
    words, approved 2026-12-16). Parts R: format 01 with both operands in the ring, each ring word stored first with
    its own value. Our own combinations of bits."""
    lines = ['# WSP probe, session 32 (docs/plans/wsp-probe-session-32.md). Made by scripts/wsp-probe.py session32.',
             '# Outputs unplugged; DJFX LOOPER on. Core 1 is written to from MARK 2, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def f01(kind1, addr1, kind2, addr2, hw0=0x4000):
        return (hw0, kind1 << 10 | addr1, kind2 << 10 | addr2)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def put(program, first):
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {first + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    new_mark('watching DJFX Looper: working RAM, the ports 0x300-0x31F, steps 0-127')
    for _ in range(2):
        add('WAIT 100')
        add('READMEM 1 0x3000 0x40')
        add('READMEM 1 0x300 0x20')
        add('READSTEP 1 0 128')

    new_mark("core 1's program cleared; the words set (8 times)")
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    words = {0x2F0: 0x00000000, 0x2F1: 0x40000000, 0x2F2: 0x04000000, 0x2F3: 0x10001000, 0x2F4: 0x20000800,
             0x2F5: 0x60000000, 0x2F6: 0x0C000000, 0x2F7: 0x50000000}
    for _ in range(8):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(2):
        add('READMEM 1 0x2f0 8')

    plain = step(bit15=False)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    copy = step(scale=1)                                   # X x 0.5 x 2: X itself, as the result

    def looper(comment, address, port=0x20A, request=True, settle=2, table=None):
        # Each sample the third register counts up 0x2000 and is stored at 0x308 and 0x27F; the second register is
        # set to the address (0x0060: bits 31-16; 0x0440: + bits 15-8), then the kind-0 step at the port's 0x2xx;
        # the port and the next two are loaded and copied to 0x260-0x262.
        new_mark(comment)
        if table:
            for i, v in enumerate(table):
                add(f'MEM 1 {0x3014 + i:#06x} {v:#010x}')
        add('CLEAR 1 0 64')
        add('SPIN 2000')
        put([step(hw0=0x1060, coef=0, bit15=False)], 0)    # the third register = 0
        add('WAIT 10')
        program = [step(hw0=0x1550, coef=0x0002, bit15=False), plain, store(0x308, 3), store(0x27F, 3),
                   step(hw0=0x0060, coef=address >> 16, bit15=False),
                   step(hw0=0x0440, coef=(address & 0xFFFF) >> 8, bit15=False)]
        program += [plain] * settle
        program.append((0x0000, port, 0x0000) if request else plain)
        for i in range(3):
            program.extend([k(4, 0x100 + port + i), plain, copy, store(0x260 + i)])
        assert len(program) <= 63
        add(f'# 0x260-0x262: {0x100 + port:#05x}-{0x102 + port:#05x} loaded; 0x27F: the count (0x2000 a sample);'
            f' the address {address:#010x}')
        put(program, 1)
        put([(0, 0, 0)], 0)
        for wait in (10, 90, 400):
            add(f'WAIT {wait}')
            add('READMEM 1 0x260 0x20')
            add('READMEM 1 0x300 0x20')
            add('READMEM 1 0x3014 9')
        add('CLEAR 1 0 64')

    looper("the Looper's table: address 0x20002800 (0x308's word + 2, half a word), the step at 0x20A", 0x20002800)
    looper('address 0x20002000 (no fraction)', 0x20002000)
    looper('address 0x20002C00 (three quarters)', 0x20002C00)
    looper('address 0x203E8000 (1000 words further)', 0x203E8000)
    looper('address 0x20002800, the step at 0x210 (ports 0x310-0x312)', 0x20002800, port=0x210)
    looper('address 0x20002800, no kind-0 step', 0x20002800, request=False)
    looper('address 0x20002800, the step right after the address is set', 0x20002800, settle=0)
    delay_table = [0x001F880C, 0x00220000, 0x00236000, 0x0024C000, 0x0024E000, 0x00035886, 0x00035886,
                   0x0004B886, 0x0004B886]
    looper("Delay's table: address 0x20002800, the step at 0x210", 0x20002800, port=0x210, table=delay_table)

    # Parts R: format 01 with both operands in the ring. 0x2F7 (0x50000000) is stored at ring 0x010 and 0x2F4
    # (0x20000800) at ring 0x044 first, in the same sample; then session 30's registers, the step, and the registers.
    r_read = step(hw0=0x0004, scale=1)
    b_read = step(hw0=0x0200, coef=0, bit15=False)
    v_top = step(hw0=0x0001, coef=0, bit15=False)
    v_low = step(hw0=0x0001, coef=0)

    def ring(comment, test):
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('SPIN 2000')
        names, program = [], [k(4, 0x2F7), plain, copy, store(0x010), k(4, 0x2F4), plain, copy, store(0x044)]

        def keep(name, *steps, f=1):
            program.extend(steps)
            program.append(store(0x260 + len(names), f))
            names.append(name)

        program.extend([step(kind=4, addr=0x2F5, bit15=False), step(coef=0x4000),
                        step(hw0=0x0060, coef=0x1000, bit15=False), step(hw0=0x1060, coef=0x0800, bit15=False),
                        k(7, 0x2F3), k(6, 0x2F1), k(5, 0x2F2), plain, plain, test, plain])
        keep('result')
        keep('X', copy)
        keep('R', r_read)
        keep('X x V', v_top)
        keep('X x C low', v_low)
        keep('B', b_read, plain, f=2)
        assert len(program) <= 64
        add(f'# 0x260-: {", ".join(names)}')
        put(program, 0)
        add('WAIT 10')
        for _ in range(2):
            add(f'READMEM 1 0x260 {len(names)}')
            add('SPIN 2000')

    ring('format 01: load ring 0x010 (0x50000000), then kind 7 at ring 0x044 (0x20000800)', f01(4, 0x010, 7, 0x044))
    ring('format 01: kind 7 at ring 0x044, then load ring 0x010 (swapped)', f01(7, 0x044, 4, 0x010))
    ring('format 01: load ring 0x010, then kind 5 at ring 0x044 (B)', f01(4, 0x010, 5, 0x044))
    ring('format 01: load ring 0x044 (0x20000800), then kind 7 at ring 0x010 (0x50000000)', f01(4, 0x044, 7, 0x010))
    add('CLEAR 1 0 64')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'



def session33():
    """The thirty-third session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 11). Voice Trans
    runs format 01 steps that also write a register (first halfwords 0x5170, 0x4270, 0x41F0, 0x44F0, 0x6470 and 0x4070:
    bits 13, 12, 10-8, 7 and 6-4 as format 00 uses them), and format 11 with an addend (0xC400); the probe has measured
    neither. Each form runs with session 30's registers (the result 0x30000000, the second register 0x10000000, the
    third 0x08000000, X 0x60000000, B 0x04000000, R 0x40000000, C 0x10001000), first with no memory operand, then with
    the operand kinds 1.07 gives it, on our own words: 0x0C000000 loaded from 0x2F6 or ring 0x010, 0x20000800 latched
    from ring 0x044. The registers are read back after. Our own combinations of bits."""
    lines = ['# WSP probe, session 33 (docs/plans/wsp-probe-session-33.md). Made by scripts/wsp-probe.py session33.',
             '# Outputs unplugged; no effect on. Core 1 is written to from MARK 1, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def f01(kind1, addr1, kind2, addr2, hw0=0x4000):
        return (hw0, kind1 << 10 | addr1, kind2 << 10 | addr2)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def put(program, first):
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {first + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    new_mark("core 1's program cleared; the words set (8 times)")
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    words = {0x2F0: 0x00000000, 0x2F1: 0x40000000, 0x2F2: 0x04000000, 0x2F3: 0x10001000, 0x2F4: 0x20000800,
             0x2F5: 0x60000000, 0x2F6: 0x0C000000, 0x2F7: 0x50000000}
    for _ in range(8):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(2):
        add('READMEM 1 0x2f0 8')

    plain = step(bit15=False)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    copy = step(scale=1)                                   # X x 0.5 x 2: X itself, as the result
    r_read = step(hw0=0x0004, scale=1)                     # R x 0.5 x 2: R, as the result
    b_read = step(hw0=0x0200, coef=0, bit15=False)         # the second register = 0 + B
    v_top = step(hw0=0x0001, coef=0, bit15=False)          # X x V (C's top half)
    v_low = step(hw0=0x0001, coef=0)                       # X x C's low half (bit 15)

    def part(comment, test, after=(), ring_back=False):
        # Ring 0x010 = 0x0C000000 and ring 0x044 = 0x20000800 (stored in the same sample); session 30's registers;
        # the step under test (and what follows it); then the registers, each in its own word from 0x260.
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('SPIN 2000')
        names = []
        program = [k(4, 0x2F6), plain, copy, store(0x010), k(4, 0x2F4), plain, copy, store(0x044),
                   step(kind=4, addr=0x2F5, bit15=False), step(coef=0x4000),
                   step(hw0=0x0060, coef=0x1000, bit15=False), step(hw0=0x1060, coef=0x0800, bit15=False),
                   k(7, 0x2F3), k(6, 0x2F1), k(5, 0x2F2), plain, plain, test, *after, plain]

        def keep(name, *steps, f=1):
            program.extend(steps)
            program.append(store(0x260 + len(names), f))
            names.append(name)

        keep('result')
        keep('second', f=2)
        keep('third', f=3)
        keep('X', copy)
        keep('R', r_read)
        keep('X x V', v_top)
        keep('X x C low', v_low)
        keep('B', b_read, plain, f=2)
        if ring_back:
            keep('ring 0x010', k(4, 0x010), plain, copy)
            keep('ring 0x044', k(4, 0x044), plain, copy)
        assert len(program) <= 64, len(program)
        add(f'# 0x260-: {", ".join(names)}')
        put(program, 0)
        add('WAIT 10')
        for _ in range(2):
            add(f'READMEM 1 0x260 {len(names)}')
            add('SPIN 2000')

    part('control: format 01 0x4000, load 0x2F6 (0x0C000000), kind 7 at ring 0x044 (0x20000800)',
         f01(4, 0x2F6, 7, 0x044))
    forms = [(0x5170, 'bit 12, + X, the result', (2, 0x010, 2, 0x044), 'stores of the second register at ring 0x010 and 0x044'),
             (0x4270, '+ B, the result', (4, 0x2F6, 7, 0x044), 'load 0x2F6, kind 7 at ring 0x044'),
             (0x41F0, '+ X, the result negated', (4, 0x2F6, 7, 0x044), 'load 0x2F6, kind 7 at ring 0x044'),
             (0x44F0, '+ the second register, the result negated', (4, 0x2F6, 7, 0x044),
              'load 0x2F6, kind 7 at ring 0x044'),
             (0x6470, 'bit 13, + the second register, the result', (4, 0x2F6, 7, 0x044),
              'load 0x2F6, kind 7 at ring 0x044'),
             (0x4070, 'the result', (4, 0x010, 7, 0x044), 'load ring 0x010, kind 7 at ring 0x044')]
    for hw0, what, ops, ops_text in forms:
        part(f'format 01 {hw0:#06x} ({what}), no memory operand', f01(0, 0x2F0, 0, 0x2F0, hw0=hw0))
        part(f'format 01 {hw0:#06x} ({what}), {ops_text}', f01(*ops, hw0=hw0), ring_back=ops[0] == 2)

    # Format 11 with the addend 4 (the second register) and condition 9 (negative, false here) or 15 (always), a
    # jump of 9: nine steps follow it, each adding 0x10000 to the third register, so the third tells how many ran.
    count = [step(hw0=0x1550, coef=0x0010, bit15=False)] * 9  # the third register + 0x10 << 12
    part('format 11 0xC400, condition 9 (negative: the second register is 0x10000000), distance 9',
         (0xC400, 0x0099, 0x0000), after=count)
    part('format 11 0xC400, condition 15 (always), distance 9', (0xC400, 0x009F, 0x0000), after=count)
    add('CLEAR 1 0 64')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'



def session34():
    """The thirty-fourth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 11). Run with VOICE
    TRANS on (FORMANT fully left, EFFECT LEVEL fully right, DIRECT LEVEL fully left). On the model, a counter in its
    program (stored each sample at ring 0x04F) saturates, a length built from it (ring 0x052) stops growing, and the
    read phases (ring 0x056 and 0x058) stay at 0. 1.07's program is left as it is, except that its last step (1073,
    the end) moves to 1105 and our own steps fill 1073-1104: they copy those ring words, and the counter's other
    words, to 0x2E0-0x2E7 at the end of each pass. Read every 50 ms for 3 s, with no input (1.07 plays no pad while
    the probe runs; the counter's steps don't use the input). Our own steps and words; 1.07's program comes back with
    RESTORE."""
    lines = ['# WSP probe, session 34 (docs/plans/wsp-probe-session-34.md). Made by scripts/wsp-probe.py session34.',
             '# Outputs unplugged; VOICE TRANS on. Steps 1073-1105 of core 1 are written, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    plain = step(bit15=False)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    copy = step(scale=1)                                   # X x 0.5 x 2: X itself, as the result
    end = (0xC000, 3 << 10 | 0x3F1, 0x0000)                # as the boot programs end

    new_mark('Voice Trans as 1.07 runs it: working RAM, the ports, 0x2E0-0x2E7, steps 1060-1110')
    add('WAIT 100')
    add('READMEM 1 0x3000 0x40')
    add('READMEM 1 0x300 0x20')
    add('READMEM 1 0x2e0 8')
    add('READSTEP 1 1060 50')

    watched = [(0x04F, 'the counter, as stored this sample'), (0x050, 'the counter, last sample'),
               (0x052, 'the length, this sample'), (0x053, 'the length, last sample'),
               (0x056, 'phase 1, this sample'), (0x058, 'phase 2, this sample'),
               (0x073, 'the word step 285 latches'), (0x04B, 'what step 262 stores')]
    new_mark('our copy steps written at 1073-1104, the end moved to 1105 (written last to first)')
    program = []
    for i, (a, _) in enumerate(watched):
        program += [k(4, a), plain, copy, store(0x2E0 + i)]
    program.append(end)
    assert len(program) == 33
    add('# 0x2E0-: ' + '; '.join(f'ring {a:#05x}, {what}' for a, what in watched))
    for n in reversed(range(len(program))):
        hw0, hw1, hw2 = program[n]
        add(f'STEP 1 {1073 + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')
    add('WAIT 20')
    add('READSTEP 1 1060 50')

    def watch(comment, seconds):
        new_mark(comment)
        for _ in range(20 * seconds):
            add('WAIT 50')
            add('READMEM 1 0x2e0 8')
            add('READMEM 1 0x308 8')

    for n in range(3):
        watch(f'watching ({n + 1} of 3, 1 s each)', 1)

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session35():
    """The thirty-fifth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 12): the guesses the
    model still makes for 1.07's five effects, each measured with our own words. Run with DJFX LOOPER on, so core 1's
    working RAM holds the table 1.07 gives it (two write words, no read word); nothing of it is written here. Parts Q:
    read requests at the ports 1.07 uses (0x20A, 0x20D, 0x210, 0x213) and other addresses, each right after the step
    that sets the address, as 1.07 has them; and with one step between: a filler, a load, or one that writes the
    second register with itself. Parts D: with
    Delay's table (1.07's nine words, approved 2026-12-16), a count stored at the write ports 0x30A and 0x30B, read
    back by a request. Parts B: register writes with bit 13 whose sum overflows. Parts F: format 10 0x9100 (the third
    register = X when the condition holds). Parts L: a product with C's low half, then a register write of the result
    to the second register. Parts S: 0x0472 (bits 1-0 = 2, bit 15) writing the result + the second register, and a
    format 11 condition right after the second register was negative. Our own combinations of bits."""
    lines = ['# WSP probe, session 35 (docs/plans/wsp-probe-session-35.md). Made by scripts/wsp-probe.py session35.',
             '# Outputs unplugged; DJFX LOOPER on. Core 1 is written to from MARK 1, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def f01(kind1, addr1, kind2, addr2, hw0=0x4000):
        return (hw0, kind1 << 10 | addr1, kind2 << 10 | addr2)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def put(program, first):
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {first + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    new_mark("core 1's program cleared; the words set (8 times); the Looper's table read")
    add('READMEM 1 0x3000 0x40')
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    words = {0x2F0: 0x00000000, 0x2F1: 0x40000000, 0x2F2: 0x04000000, 0x2F3: 0x10001000, 0x2F4: 0x20000800,
             0x2F5: 0x60000000, 0x2F6: 0x0C000000, 0x2F7: 0x50000000, 0x2F8: 0x7C000000}
    for _ in range(8):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(2):
        add('READMEM 1 0x2f0 9')
        add('READMEM 1 0x3014 9')

    plain = step(bit15=False)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    copy = step(scale=1)                                   # X x 0.5 x 2: X itself, as the result

    def request(comment, address, port=0x20A, between=(), to=0x308, table=None):
        # Each sample the third register counts up 0x2000 and is stored at the write port `to` and at 0x27F; the
        # second register is set to the address (0x0060: bits 31-16; 0x0440: + bits 15-8), then `between`, then the
        # kind-0 step at the port's 0x2xx; the port and the next two are loaded and copied to 0x260-0x262.
        new_mark(comment)
        if table:
            for i, v in enumerate(table):
                add(f'MEM 1 {0x3014 + i:#06x} {v:#010x}')
        add('CLEAR 1 0 64')
        add('SPIN 2000')
        put([step(hw0=0x1060, coef=0, bit15=False)], 0)    # the third register = 0
        add('WAIT 10')
        program = [step(hw0=0x1550, coef=0x0002, bit15=False), plain, store(to, 3), store(0x27F, 3),
                   step(hw0=0x0060, coef=address >> 16, bit15=False),
                   step(hw0=0x0440, coef=(address & 0xFFFF) >> 8, bit15=False), *between, (0x0000, port, 0x0000)]
        for i in range(3):
            program.extend([k(4, 0x100 + port + i), plain, copy, store(0x260 + i)])
        assert len(program) <= 63
        add(f'# 0x260-0x262: {0x100 + port:#05x}-{0x102 + port:#05x} loaded; 0x27F: the count (0x2000 a sample,'
            f' stored at {to:#05x}); the address {address:#010x}')
        put(program, 1)
        put([(0, 0, 0)], 0)
        for wait in (10, 90, 400):
            add(f'WAIT {wait}')
            add('READMEM 1 0x260 0x20')
            add('READMEM 1 0x300 0x20')
            add('READMEM 1 0x3014 9')
        add('CLEAR 1 0 64')

    request("the Looper's table: address 0x20002800 (0x308's word + 2, half a word), the step at 0x20D", 0x20002800,
            port=0x20D)
    request('the same, the step at 0x210', 0x20002800, port=0x210)
    request('the same, the step at 0x213', 0x20002800, port=0x213)
    request('address 0x20002000 (no fraction), the step at 0x20A', 0x20002000)
    request('address 0x203E8000 (1000 words further, no fraction), the step at 0x20A', 0x203E8000)
    request('address 0x20002800, the step at 0x20A, one probe filler step between (kind 0 at 0x2F0)', 0x20002800,
            between=[plain])
    request('address 0x20002800, the step at 0x20A, a load of 0x2F0 between', 0x20002800, between=[k(4, 0x2F0)])
    request('address 0x20002800, the step at 0x20A, 0x0400 between (the second register written with itself)',
            0x20002800, between=[step(hw0=0x0400, coef=0, bit15=False)])
    delay_table = [0x001F880C, 0x00220000, 0x00236000, 0x0024C000, 0x0024E000, 0x00035886, 0x00035886,
                   0x0004B886, 0x0004B886]
    request("Delay's table: the count at 0x30A, address 0x4C002800 (its word + 2, half), the step at 0x210",
            0x4C002800, port=0x210, to=0x30A, table=delay_table)
    request("Delay's table: the count at 0x30B, address 0x4E002800, the step at 0x213", 0x4E002800, port=0x213,
            to=0x30B)

    r_read = step(hw0=0x0004, scale=1)                     # R x 0.5 x 2: R, as the result
    v_low = step(hw0=0x0001, coef=0)                       # X x C's low half (bit 15)

    def part(comment, test, after=(), x=0x2F5, result=0x4000, second=0x1000, b=0x2F2):
        # X loaded from `x`, the result X x `result`, the second register `second` << 16, the third 0x08000000,
        # C 0x10001000, R 0x40000000, B loaded from `b`; the step under test (and what follows it); then the result,
        # the second and the third register stored at 0x260-0x262, and X at 0x263.
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('SPIN 2000')
        program = [step(kind=4, addr=x, bit15=False), step(coef=result),
                   step(hw0=0x0060, coef=second, bit15=False), step(hw0=0x1060, coef=0x0800, bit15=False),
                   k(7, 0x2F3), k(6, 0x2F1), k(5, b), plain, plain, test, *after, plain,
                   store(0x260), store(0x261, 2), store(0x262, 3), copy, store(0x263)]
        assert len(program) <= 64, len(program)
        add('# 0x260-: result, second, third, X')
        put(program, 0)
        add('WAIT 10')
        for _ in range(2):
            add('READMEM 1 0x260 4')
            add('SPIN 2000')

    # Bit 13 with a sum that overflows: saturated (0x7FFFFFFF or 0x80000000) or wrapped?
    part('0x2470 (bit 13, the result + the second register): 0x30000000 + 0x60000000', step(hw0=0x2470, bit15=False,
         coef=0), second=0x6000)
    part('0x2470: 0xD0000000 + 0xA0000000 (negative)', step(hw0=0x2470, bit15=False, coef=0), result=0xC000,
         second=0xA000)
    part('0x2270 (bit 13, the result + B): 0x30000000 + 0x60000000', step(hw0=0x2270, bit15=False, coef=0), b=0x2F5)
    part('0x2150 (bit 13, the coefficient << 12 + X): 0x07000000 + 0x7C000000', step(hw0=0x2150, bit15=False,
         coef=0x7000), x=0x2F8)
    part('format 01 0x6470 (bit 13, the result + the second register): 0x30000000 + 0x60000000',
         f01(0, 0x2F0, 0, 0x2F0, hw0=0x6470), second=0x6000)
    part('format 10 0xA460 (bit 13, the coefficient << 16 + the second register), condition 15: 0x60000000 + '
         '0x30000000', (0xA460, 0x000F, 0x6000), second=0x3000)
    part('0x2C70 (bit 13, the result - the second register): 0x30000000 - 0xA0000000',
         step(hw0=0x2C70, bit15=False, coef=0), second=0xA000)
    # Format 10 0x9100: the third register = 0 + X, when the condition holds.
    part('format 10 0x9100, condition 15 (always)', (0x9100, 0x000F, 0x0000))
    part('format 10 0x9100, condition 9 (negative), the second register 0x10000000', (0x9100, 0x0009, 0x0000))
    part('format 10 0x9100, condition 9, the second register 0xA0000000', (0x9100, 0x0009, 0x0000), second=0xA000)
    # A product with C's low half, then the result into a register.
    part("X x C's low half, then 0x0470 (the result + the second register)", v_low, after=[(0x0470, 0x0000, 0x0000)])
    part("X x C's low half, then 0x0473 with a scale of 4 (bits 1-0 = 3)", v_low, after=[(0x0473, 0x4000, 0x0000)])
    part("X x C's low half, then 0x1470 (the same into the third register: session 28's >> 15)", v_low,
         after=[(0x1470, 0x0000, 0x0000)])
    # 0x0472 with bit 15: B x 0.5 x 2 as its product; the result + the second register as its write. The old result
    # (0x30000000 + 0x10000000) or its own product (0x04000000 + 0x10000000)?
    part('0x0472 (bits 1-0 = 2, the result + the second register), bit 15, a scale of 2', (0x0472, 0xA2F0, 0x4000))
    # Format 11 condition 8 (not negative), a jump of 3, when the second register was 0xA0000000 five steps before
    # and 0 from four steps before; four steps after it each add 0x10000 to the third register.
    count = [step(hw0=0x1550, coef=0x0010, bit15=False)] * 4
    part('format 11 condition 8, distance 3, the second register 0xA0000000 then 0 four steps before',
         step(hw0=0x0060, coef=0xA000, bit15=False),
         after=[step(hw0=0x0060, coef=0, bit15=False), step(hw0=0x0060, coef=0, bit15=False), plain, k(6, 0x2F1),
                (0xC000, 0x0038, 0x0000), *count])
    add('CLEAR 1 0 64')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session36():
    """The thirty-sixth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 13). Run with VOICE
    TRANS on (FORMANT fully left, EFFECT LEVEL fully right, DIRECT LEVEL fully left), as session 34. What Voice
    Trans's step 262 stores at ring 0x04B comes back the next sample as ring 0x04C, which steps 243, 247 and 253
    read: a loop. On the model, that word stays 0 once it is 0, goes to 0x00300000 from any positive value and keeps
    a negative one; the emulator starts it at 0, the chip had 0x00300000 (session 34). As in session 34, 1.07's last
    step (1073, the end) moves, here to 1109; our steps at 1073-1104 copy eight ring words to 0x2E0-0x2E7 at the end of
    each pass, and 1105-1108 can store the word at 0x2F0 to ring 0x04B after step 262 has, for a moment: 0, then a
    negative value, then a positive one, each watched for 1 s after. Our own steps and words; 1.07's program comes
    back with RESTORE (its data words are left as the last part leaves them)."""
    lines = ['# WSP probe, session 36 (docs/plans/wsp-probe-session-36.md). Made by scripts/wsp-probe.py session36.',
             '# Outputs unplugged; VOICE TRANS on. Steps 1073-1109 of core 1 are written, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def put(n, s):
        add(f'STEP 1 {n} {s[0]:#06x} {s[1]:#06x} {s[2]:#06x}')

    plain = step(bit15=False)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    copy = step(scale=1)                                   # X x 0.5 x 2: X itself, as the result
    end = (0xC000, 3 << 10 | 0x3F1, 0x0000)                # as the boot programs end

    new_mark('Voice Trans as 1.07 runs it: working RAM, the ports, 0x2E0-0x2E7, steps 1060-1110, the ring')
    add('WAIT 100')
    add('READMEM 1 0x3000 0x40')
    add('READMEM 1 0x300 0x20')
    add('READMEM 1 0x2e0 8')
    add('READSTEP 1 1060 50')
    add('READMEM 1 0 0x200')

    watched = [(0x04B, 'what step 262 stores'), (0x04C, 'what steps 243, 247 and 253 read (last sample\'s 0x04B)'),
               (0x04A, 'what step 246 stores'), (0x04D, 'what step 230 stores'),
               (0x04F, 'the counter, this sample'), (0x052, 'the length, this sample'),
               (0x056, 'phase 1, this sample'), (0x058, 'phase 2, this sample')]
    new_mark('our copy steps written at 1073-1104, fillers at 1105-1108, the end moved to 1109 (last to first)')
    program = []
    for i, (a, _) in enumerate(watched):
        program += [k(4, a), plain, copy, store(0x2E0 + i)]
    program += [plain] * 4 + [end]
    assert len(program) == 37
    add('# 0x2E0-: ' + '; '.join(f'ring {a:#05x}, {what}' for a, what in watched))
    add('MEM 1 0x2f0 0')
    for n in reversed(range(len(program))):
        put(1073 + n, program[n])
    add('WAIT 20')
    add('READSTEP 1 1060 50')

    def watch(comment):
        new_mark(comment)
        for _ in range(20):
            add('WAIT 50')
            add('READMEM 1 0x2e0 8')

    watch('watching 1 s, nothing forced')

    # Load 0x2F0, X into the result, store it at ring 0x04B: after step 262's own store, so the next sample's
    # 0x04C is that word. Written last to first, left for 20 ms, then the store taken out again.
    force = [k(4, 0x2F0), plain, copy, store(0x04B)]
    for value, what in [(0x00000000, '0'), (0xF0000000, 'a negative value'), (0x01000000, 'a positive value')]:
        new_mark(f'ring 0x04B forced to {what} ({value:#010x}) for 20 ms, then the store taken out')
        add(f'MEM 1 0x2f0 {value:#010x}')
        for n in reversed(range(4)):
            put(1105 + n, force[n])
        add('WAIT 20')
        add('READMEM 1 0x2e0 8')
        put(1108, plain)
        add('WAIT 5')
        add('READSTEP 1 1100 10')
        watch(f'watching 1 s after {what}')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


# Session 37's products: (comment, X's word, X, coefficient, scale field). X x the coefficient (Q15) x the scale,
# where X x the coefficient falls between two integers, so the way the low bits go shows.
SESSION37_PRODUCTS = [
    ('3 x 0.5 x 1 (1.5)', 0x2F9, 0x00000003, 0x4000, 0),
    ('5 x 0.5 x 1 (2.5)', 0x2FA, 0x00000005, 0x4000, 0),
    ('-3 x 0.5 x 1 (-1.5)', 0x2FB, 0xFFFFFFFD, 0x4000, 0),
    ('3 x -0.5 x 1 (-1.5, the sign in the coefficient)', 0x2F9, 0x00000003, 0xC000, 0),
    ('3 x 0.5 x 2 (3)', 0x2F9, 0x00000003, 0x4000, 1),
    ('3 x 0.5 x 16 (24)', 0x2F9, 0x00000003, 0x4000, 3),
    ('0x7FFFFFFF x 0.5 x 2 (as session 36 copied it)', 0x2FC, 0x7FFFFFFF, 0x4000, 1),
    ('0x4000 x 2^-15 x 2 (1)', 0x2FD, 0x00004000, 0x0001, 1),
    ('-1 x 2^-15 x 1 (-2^-15)', 0x2FE, 0xFFFFFFFF, 0x0001, 0),
    ('0x12345679 x 0.5 x 1 (0x091A2B3C.8)', 0x2FF, 0x12345679, 0x4000, 0),
]


def session37():
    """The thirty-seventh session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 14): how a
    product drops its low bits. Session 36's copy of 0x7FFFFFFF (x 0.5 x 2) gave 0x7FFFFFFF on the chip and
    0x7FFFFFFE on the model, which shifts X x the coefficient right by 15 (rounding down) before the scale. Each part
    loads X from a word set here, takes X x a coefficient x a scale into the result (format 00, bit 15), then writes
    the result to the second register (0x0070); the result and the second register are stored. No effect on; core
    1's program is cleared and put back at the end. Our own steps and words."""
    lines = ['# WSP probe, session 37 (docs/plans/wsp-probe-session-37.md). Made by scripts/wsp-probe.py session37.',
             '# Outputs unplugged; no effect on. Core 1 is written to from MARK 1, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def put(program, first):
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {first + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    # Words in 0x200-0x37F are in two banks that swap (session 2): each is written 8 times, a pause between, so
    # both banks hold it.
    new_mark("core 1's program cleared; the words set (8 times) and read back")
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    words = {0x2F0: 0x00000000}
    words.update({a: x for _, a, x, _, _ in SESSION37_PRODUCTS})
    for _ in range(8):
        for a, v in sorted(words.items()):
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(2):
        add('READMEM 1 0x2f0 16')

    plain = step(bit15=False)
    to_second = (0x0070, 0x0000, 0x0000)                   # the second register = the result; no product

    for comment, a, _, coef, scale in SESSION37_PRODUCTS:
        # X loaded, two fillers, the product into the result, a filler, the result into the second register, two
        # fillers; the result and the second register stored at 0x260 and 0x261.
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('SPIN 2000')
        program = [step(kind=4, addr=a, bit15=False), plain, plain, step(coef=coef, scale=scale), plain, to_second,
                   plain, plain, store(0x260), store(0x261, 2)]
        add('# 0x260-: result, second')
        put(program, 0)
        add('WAIT 10')
        for _ in range(2):
            add('READMEM 1 0x260 2')
    add('CLEAR 1 0 64')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


# Session 38's products with C's low half: (comment, first halfword, C's word, B's word, X's word, scale field).
# First halfword bits 1-0 = 1: X x C's low half; 3: B x C's low half; with bit 15, as an unsigned 16-bit fraction.
SESSION38_WORDS = {0x2F0: 0x00000000, 0x2F4: 0x00008000, 0x2F6: 0x00000001, 0x2F9: 0x00000003, 0x2FB: 0xFFFFFFFD,
                   0x2FF: 0x12345679}
SESSION38_PRODUCTS = [
    ('X x C low: 3 x 0x8000/65536 x 1 (1.5)', 0x0001, 0x2F4, 0x2F0, 0x2F9, 0),
    ('X x C low: 3 x 0x8000/65536 x 2 (3)', 0x0001, 0x2F4, 0x2F0, 0x2F9, 1),
    ('X x C low: 3 x 0x8000/65536 x 4 (6)', 0x0001, 0x2F4, 0x2F0, 0x2F9, 2),
    ('X x C low: 3 x 0x8000/65536 x 16 (24)', 0x0001, 0x2F4, 0x2F0, 0x2F9, 3),
    ('X x C low: -3 x 0x8000/65536 x 4 (-6)', 0x0001, 0x2F4, 0x2F0, 0x2FB, 2),
    ('0x0071 (X x C low, the result to the second register): 3 x 0x8000/65536 x 4', 0x0071, 0x2F4, 0x2F0, 0x2F9, 2),
    ('B x C low: 3 x 0x8000/65536 x 4 (6)', 0x0003, 0x2F4, 0x2F9, 0x2F0, 2),
    ('0x1073 (B x C low, the result to the third register): 3 x 0x8000/65536 x 4', 0x1073, 0x2F4, 0x2F9, 0x2F0, 2),
    ('X x C low: 0x12345679 x 1/65536 x 4 (0x48D1.59E4)', 0x0001, 0x2F6, 0x2F0, 0x2FF, 2),
]


def session38():
    """The thirty-eighth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 15): whether a
    product with C's low half (first halfword bits 1-0 = 1 or 3, bit 15) also applies its scale before it drops its
    low bits, as session 37 found for a Q15 coefficient. Isolator has six such steps at a scale of 4. Each part
    latches C and B, loads X, sets the second and third registers to 0, takes the product into the result, and
    stores the result, the second and the third register. No effect on; core 1's program is cleared and put back at
    the end. Our own steps and words."""
    lines = ['# WSP probe, session 38 (docs/plans/wsp-probe-session-38.md). Made by scripts/wsp-probe.py session38.',
             '# Outputs unplugged; no effect on. Core 1 is written to from MARK 1, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def put(program, first):
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {first + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    # Words in 0x200-0x37F are in two banks that swap (session 2): each is written 8 times, a pause between, so
    # both banks hold it.
    new_mark("core 1's program cleared; the words set (8 times) and read back")
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    for _ in range(8):
        for a, v in sorted(SESSION38_WORDS.items()):
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(2):
        add('READMEM 1 0x2f0 16')

    plain = step(bit15=False)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    zero_second = step(hw0=0x0060, coef=0, bit15=False)    # the second register = 0 << 16
    zero_third = step(hw0=0x1060, coef=0, bit15=False)     # the third register = 0 << 16

    for comment, hw0, c, b, x, scale in SESSION38_PRODUCTS:
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('SPIN 2000')
        program = [k(7, c), k(5, b), k(4, x), zero_second, zero_third, plain, plain,
                   step(hw0=hw0, coef=0, scale=scale), plain, plain, plain,
                   store(0x260), store(0x261, 2), store(0x262, 3)]
        add('# 0x260-: result, second, third')
        put(program, 0)
        add('WAIT 10')
        for _ in range(2):
            add('READMEM 1 0x260 3')
    add('CLEAR 1 0 64')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session39():
    """The thirty-ninth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 16): Filter+Drive's
    output with silence in. Core 1 runs Filter+Drive with no effect on too. On the core model its output words (0x214
    and 0x216) hold a steady offset with silence in, 0x0044A360 and 0x0044A358 (about 0.2% of full scale), which the
    emulator takes out with a 5 Hz high-pass. Run with no effect on and nothing playing. Nothing is written: core 1's
    program and working RAM are read once, and its words 0x200-0x21F (the input words 0x205 and 0x207, the output
    words 0x214 and 0x216) every 50 ms for 3 s."""
    lines = ['# WSP probe, session 39 (docs/plans/wsp-probe-session-39.md). Made by scripts/wsp-probe.py session39.',
             '# Outputs unplugged; no effect on. Nothing is written.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    new_mark("Filter+Drive as 1.07 runs it with no effect on: core 1's program, working RAM, words 0x200-0x21F")
    add('WAIT 100')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    add('READMEM 1 0x200 0x20')
    for n in range(3):
        new_mark(f'0x200-0x21F every 50 ms ({n + 1} of 3, 1 s each)')
        for _ in range(20):
            add('WAIT 50')
            add('READMEM 1 0x200 0x20')
    return '\n'.join(lines) + '\n'


# The 16-bit area's words for session 40, written through the 32-bit register: (index, value).
SESSION40_AREA = [(0x380, 0x00004000), (0x381, 0x12345678), (0x382, 0x0000C000), (0x383, 0x00007FFF),
                  (0x384, 0x00000001), (0x385, 0x00008000)]


def session40():
    """The fortieth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 17): what a program
    load from the 16-bit area (0x380-0x3BF) gets. Core 0's program (the mixer) loads C from 0x381-0x390 18 times a
    sample, and 1.07 writes there through core 0's registers +0x04 (n - 0x380) and +0x12C (0x4000 or 0). The CPU reads
    a word there as its low halfword twice (session 2). Here: the area set through the 32-bit register and through
    1.07's pair (on core 1), then loaded into X and into C by our own programs, a format 01 step pairing an X load
    from 0x2F0 with a C load from the area among them. Core 0's area and +0x04 are read once, nothing written to core
    0. No effect on; core 1's program is cleared and put back at the end. Our own steps and words."""
    lines = ['# WSP probe, session 40 (docs/plans/wsp-probe-session-40.md). Made by scripts/wsp-probe.py session40.',
             '# Outputs unplugged; no effect on. Core 1 is written to from MARK 1, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def put(program, first):
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {first + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    plain = step(bit15=False)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    x_once = step(coef=0x4000, scale=1)                     # the result = X x 1.0 (0x4000 at x2)
    x_by_v = step(hw0=0x0001, bit15=False, coef=0)          # the result = X x V, C's top half (session 27)
    x_by_c_low = step(hw0=0x0001, coef=0)                   # the result = X x C's low half / 65536 (session 27)

    def run(program, first_store, count):
        add('CLEAR 1 0 64')
        add('SPIN 2000')
        put(program, 0)
        add('WAIT 10')
        for _ in range(2):
            add(f'READMEM 1 {first_store:#05x} {count}')

    # 0x2F0 is in the banks that swap (session 2): written 8 times, a pause between. The 16-bit area isn't (session
    # 2: 50 writes at 0x3A0 all read back), written twice all the same.
    new_mark("core 1's program cleared; 0x2F0 and the area set and read back; core 0's area and +0x04 read")
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    for _ in range(8):
        add('MEM 1 0x2f0 0x10000000')
        add('SPIN 2000')
    for _ in range(2):
        for a, v in SESSION40_AREA:
            add(f'MEM 1 {a:#05x} {v:#010x}')
    for _ in range(2):
        add('READMEM 1 0x2f0 1')
        add('READMEM 1 0x380 8')
    add('READMEM 0 0x380 64')
    add('READREG 0 0x04 2 1')

    new_mark("1.07's pair on core 1: +0x04 = 6, +0x12C = 0x2000; +0x04 = 7, +0x12C = 0x11112222")
    add('REG 1 0x04 2 0x0006')
    add('REG 1 0x12c 4 0x00002000')
    add('REG 1 0x04 2 0x0007')
    add('REG 1 0x12c 4 0x11112222')
    add('SPIN 2000')
    for _ in range(2):
        add('READMEM 1 0x380 8')
    add('READREG 1 0x04 2 1')

    # Each part: the load, two fillers, the product into the result, three fillers, the result stored.
    new_mark('X loaded from 0x380-0x385, x 1.0, stored at 0x260-0x265')
    program = []
    for i, (a, _) in enumerate(SESSION40_AREA):
        program += [k(4, a), plain, plain, x_once, plain, plain, plain, store(0x260 + i)]
    add('# 0x260-: X from 0x380 ... 0x385')
    run(program, 0x260, 6)

    new_mark('C loaded from 0x380-0x383, X = 0x10000000 x V (C top), stored at 0x268-0x26B')
    program = []
    for i, a in enumerate((0x380, 0x381, 0x382, 0x383)):
        program += [k(7, a), k(4, 0x2F0), plain, plain, x_by_v, plain, plain, plain, store(0x268 + i)]
    add('# 0x268-: X x V with C from 0x380 ... 0x383')
    run(program, 0x268, 4)

    new_mark("C loaded from 0x380, 0x381, 0x384, 0x385, X = 0x10000000 x C's low half, stored at 0x26C-0x26F")
    program = []
    for i, a in enumerate((0x380, 0x381, 0x384, 0x385)):
        program += [k(7, a), k(4, 0x2F0), plain, plain, x_by_c_low, plain, plain, plain, store(0x26C + i)]
    add("# 0x26C-: X x C low with C from 0x380, 0x381, 0x384, 0x385")
    run(program, 0x26C, 4)

    # Format 01 (0x4000: no register write, sessions 7, 21, 29): X from 0x2F0 and C from 0x381 in one step. Both
    # operands are at 0x200 up, where session 30 found the second takes the first's word.
    new_mark('format 01: X from 0x2F0 and C from 0x381 in one step; X x V at 0x270, X x 1.0 at 0x271')
    pair = (0x4000, 4 << 10 | 0x2F0, 7 << 10 | 0x381)
    program = [pair, plain, plain, x_by_v, plain, plain, plain, store(0x270),
               x_once, plain, plain, plain, store(0x271)]
    add('# 0x270-: X x V, X')
    run(program, 0x270, 2)
    add('CLEAR 1 0 64')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


SESSION41_WORDS = {0x2F0: 0x00000000, 0x2F1: 0x40000000, 0x2F2: 0x01234567, 0x2F3: 0x10001000, 0x2F5: 0x30000000,
                   0x264: 0x5A5A5A5A, 0x265: 0x5A5A5A5A}


def session41():
    """The forty-first session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 18): the three
    format 10 forms core 0 (the mixer) uses that the probe hasn't measured, each a register write made when its
    condition holds: 0x8200 (the second register = 0 + B) and 0x9060 (the third = the coefficient << 16) under
    condition 8 (not negative), 0x8400 (the second = 0 + the second) under condition 1 (always). Each with its
    condition holding and not, and 0x8400 with the address bits format 11 jumps by. No effect on; core 1's program is
    cleared and put back at the end. Our own steps and words."""
    lines = ['# WSP probe, session 41 (docs/plans/wsp-probe-session-41.md). Made by scripts/wsp-probe.py session41.',
             '# Outputs unplugged; no effect on. Core 1 is written to from MARK 1, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def put(program, first):
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {first + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    plain = step(bit15=False)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)

    # Words in 0x200-0x37F are in two banks that swap (session 2): each is written 8 times, a pause between, so
    # both banks hold it.
    new_mark("core 1's program cleared; the words set (8 times) and read back")
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    for _ in range(8):
        for a, v in sorted(SESSION41_WORDS.items()):
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(2):
        add('READMEM 1 0x2f0 6')
        add('READMEM 1 0x264 2')

    def part(comment, test, after=(), second=0x1000, reads=4):
        # X 0x30000000, the result X x 0.5, the third register 0x08000000, then the second `second` << 16 (the last
        # register write, which the condition tests), C 0x10001000, R 0x40000000, B 0x01234567; two fillers, the step
        # under test (and what follows it), a filler; the result, the second and the third register stored at
        # 0x260-0x262.
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('SPIN 2000')
        program = [k(4, 0x2F5), step(coef=0x4000), step(hw0=0x1060, coef=0x0800, bit15=False),
                   step(hw0=0x0060, coef=second, bit15=False), k(7, 0x2F3), k(6, 0x2F1), k(5, 0x2F2), plain, plain,
                   test, *after, plain, store(0x260), store(0x261, 2), store(0x262, 3)]
        assert len(program) <= 64, len(program)
        add('# 0x260-: result, second, third' + (', and 0x264-0x265' if reads > 3 else ''))
        put(program, 0)
        add('WAIT 10')
        for _ in range(2):
            add('READMEM 1 0x260 3')
            if reads > 3:
                add('READMEM 1 0x264 2')

    part('format 10 0x8200 (the second = 0 + B), condition 8, the second register 0x10000000',
         (0x8200, 0x0008, 0x0000), reads=3)
    part('format 10 0x8200, condition 8, the second register 0xA0000000 (negative)',
         (0x8200, 0x0008, 0x0000), second=0xA000, reads=3)
    part('format 10 0x8400 (the second = 0 + the second), condition 1', (0x8400, 0x0001, 0x0000), reads=3)
    # Format 11 with these address bits (3) would run one more step, then skip two: the stores at 0x264 and 0x265.
    part('format 10 0x8400, condition 1, address bits 9-4 = 3; the second stored at 0x264 and 0x265 just after',
         (0x8400, 0x0031, 0x0000), after=[plain, store(0x264, 2), store(0x265, 2)])
    part('format 10 0x9060 (the third = 0x1234 << 16), condition 8, the second register 0x10000000',
         (0x9060, 0x0008, 0x1234), reads=3)
    part('format 10 0x9060, condition 8, the second register 0xA0000000 (negative)',
         (0x9060, 0x0008, 0x1234), second=0xA000, reads=3)
    add('CLEAR 1 0 64')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


SESSION42_WORDS = {0x2F0: 0x00000000, 0x2F1: 0x40000000, 0x2F2: 0x01234567, 0x2F3: 0x20000000, 0x2F4: 0x60000000,
                   0x2F5: 0x30000000, 0x2F6: 0x04000000, 0x2F7: 0x00ABCDEF, 0x266: 0x5A5A5A5A}
# The 16-bit area's words (a halfword each, which a load gets in its top half: session 40).
SESSION42_AREA = {0x380: 0x00004000, 0x381: 0x00000800}
# (comment, first halfword, scale, first operand (kind, address), second operand (kind, address))
SESSION42_FORMS = [
    ('format 01 0x4073 (B x V; the second = the result), scale x2; X from 0x2F6, C from 0x380', 0x4073, 1,
     (4, 0x2F6), (7, 0x380)),
    ('format 01 0x4079 (the second x V; the second = the result), scale x2; X from 0x2F6, C from 0x380', 0x4079, 1,
     (4, 0x2F6), (7, 0x380)),
    ('format 01 0x407B (the third x V; the second = the result), scale x2; X from 0x2F6, C from 0x380', 0x407B, 1,
     (4, 0x2F6), (7, 0x380)),
    ('format 01 0x417B (the third x V; the second = the result + X), scale x1; B from 0x2F7, C from 0x380', 0x417B,
     0, (5, 0x2F7), (7, 0x380)),
    ('format 01 0x4600 (the second = 0 + the second); C from 0x2F4, X from 0x381', 0x4600, 0, (7, 0x2F4),
     (4, 0x381)),
    ('format 01 0x4073, scale x2; the result stored at 0x266, C from 0x380', 0x4073, 1, (1, 0x266), (7, 0x380)),
]


def session42():
    """The forty-second session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 19): the five
    format 01 forms with a register write that core 0 (the mixer) uses and the probe hasn't measured: 0x4073, 0x4079,
    0x407B, 0x417B and 0x4600, in 10 steps. Each a product with V (C's top half, no bit 15) from B, the second or the
    third register, and the result, or the second register, written to the second register, beside a load (into X, B
    or C) and a load into C (or X) from the 16-bit area. Each part sets the registers apart, runs the step, and
    stores the result, the second and the third register, then X x V and X, to see what the step took and left. No
    effect on; core 1's program is cleared and put back at the end. Our own steps and words."""
    lines = ['# WSP probe, session 42 (docs/plans/wsp-probe-session-42.md). Made by scripts/wsp-probe.py session42.',
             '# Outputs unplugged; no effect on. Core 1 is written to from MARK 1, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def put(program, first):
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {first + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    plain = step(bit15=False)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    x_once = step(coef=0x4000, scale=1)                     # the result = X x 1.0
    x_by_v = step(hw0=0x0001, bit15=False, coef=0)          # the result = X x V

    # Words in 0x200-0x37F are in two banks that swap (session 2): each is written 8 times, a pause between, so
    # both banks hold it. The 16-bit area doesn't swap; written twice all the same.
    new_mark("core 1's program cleared; the words set (8 times) and read back")
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    for _ in range(8):
        for a, v in sorted(SESSION42_WORDS.items()):
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(2):
        for a, v in sorted(SESSION42_AREA.items()):
            add(f'MEM 1 {a:#05x} {v:#010x}')
    for _ in range(2):
        add('READMEM 1 0x2f0 8')
        add('READMEM 1 0x266 1')
        add('READMEM 1 0x380 2')

    for comment, hw0, scale, (k1, a1), (k2, a2) in SESSION42_FORMS:
        # X 0x30000000, the result X x 0.5 (0x18000000), the third register 0x08000000, the second 0x10000000, C
        # 0x20000000 (V 0.25), R 0x40000000, B 0x01234567; two fillers, the step under test, a filler; the result,
        # the second and the third register stored at 0x260-0x262; then X x V at 0x264 and X at 0x263.
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('SPIN 2000')
        test = (hw0, scale << 13 | k1 << 10 | a1, k2 << 10 | a2)
        program = [k(4, 0x2F5), step(coef=0x4000), step(hw0=0x1060, coef=0x0800, bit15=False),
                   step(hw0=0x0060, coef=0x1000, bit15=False), k(7, 0x2F3), k(6, 0x2F1), k(5, 0x2F2), plain, plain,
                   test, plain, plain, plain, store(0x260), store(0x261, 2), store(0x262, 3),
                   x_by_v, plain, plain, plain, store(0x264), x_once, plain, plain, plain, store(0x263)]
        assert len(program) <= 64, len(program)
        add('# 0x260-: result, second, third, X, X x V' + (', and 0x266' if k1 == 1 else ''))
        put(program, 0)
        add('WAIT 10')
        for _ in range(2):
            add(f'READMEM 1 0x260 {7 if k1 == 1 else 5}')
    add('CLEAR 1 0 64')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session43():
    """The forty-third session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 20): where core 0's
    stores go. The cores don't share their data memory, yet core 0 (the mixer) stores 0x200-0x206 and loads
    0x211-0x217, while core 1 loads 0x205/0x207 (Filter+Drive) or 0x201/0x203 (the others) and stores 0x214/0x216 or
    0x210/0x212: each store an even word, each load the odd word above. And core 0 stores its second and third
    registers at 0x3E0 and 0x3E1 each sample, an area that reads 0. Here core 1 stores markers that name their own
    address (0x0210 << 16 at 0x210, ...) at core 0's input words, its other words and 0x3E0-0x3E7, and the probe
    reads core 0's words 0x200-0x24F and core 1's, and captures what the WSP sends the CPU. Core 0 is only read. No
    effect on; core 1's program is cleared and put back at the end. Our own steps."""
    lines = ['# WSP probe, session 43 (docs/plans/wsp-probe-session-43.md). Made by scripts/wsp-probe.py session43.',
             '# Outputs unplugged; no effect on. Core 1 is written to from MARK 1, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def put(program, first):
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {first + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    def reads(capture=0):
        # 0x200-0x37F swap banks in runs of about seven reads (session 2): eight reads each, a pause between.
        for _ in range(8):
            add('READMEM 0 0x200 0x50')
            add('READMEM 1 0x200 0x50')
            add('SPIN 2000')
        if capture:
            add(f'CAPTURE {capture}')

    def markers(comment, addresses, capture=0):
        # For each address: the second register = the address << 16, two fillers, the second stored there.
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('SPIN 2000')
        program = []
        for a in addresses:
            program += [(0x0060, 0x02F0, a), (0x0000, 0x02F0, 0x4000), (0x0000, 0x02F0, 0x4000),
                        (0x0000, 2 << 10 | a, 0x4000)]
        assert len(program) <= 64, len(program)
        add('# each word: its own address << 16')
        put(program, 0)
        add('WAIT 10')
        reads(capture)

    new_mark("core 1's program cleared; core 0's and core 1's words 0x200-0x24F read; 4 blocks captured")
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    reads(capture=4)
    markers("markers at 0x210, 0x212, 0x214, 0x216 (core 1's outputs; core 0 loads 0x211-0x217)",
            [0x210, 0x212, 0x214, 0x216], capture=2)
    markers("markers at 0x200, 0x202, 0x204, 0x206 (what core 0 stores, core 1's inputs at the odd words)",
            [0x200, 0x202, 0x204, 0x206])
    markers("markers at 0x21C, 0x21E, 0x220, 0x222 (core 0 stores these and loads the odd words above)",
            [0x21C, 0x21E, 0x220, 0x222])
    markers("markers at 0x3E0-0x3E7 (core 0 stores its second and third registers at 0x3E0 and 0x3E1)",
            list(range(0x3E0, 0x3E8)), capture=4)
    add('CLEAR 1 0 64')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


def session44():
    """The forty-fourth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 21): where the
    CPU's sound enters core 0. Core 0 (the mixer) loads 0x3F0-0x3F7, eight words in an area that reads 0 to the host
    and, in session 21, to a program too, with nothing playing: the eight channels 1.07 sends each block (four
    stereo buses), most likely. Here the probe's SEND writes a known pattern over the blocks the CPU sends: channel
    c (0-7) at (c + 1) * 0x0800, then the same plus the frame's number (0-31). Our program on core 1 loads
    0x3E0-0x3FF each sample as session 21's did (each step multiplies the word loaded before by 0.5 x 2, the word
    itself, and the next step stores it), after 0x2F5 and 0x2F3 for the alignment, and stores them at 0x300 up. The
    probe also reads core 0's ring 0x200-0x23F (what it stores for the effect, from which buses) and captures what
    the WSP sends back. No effect on; core 1's program is cleared and put back at the end. Our own steps."""
    lines = ['# WSP probe, session 44 (docs/plans/wsp-probe-session-44.md). Made by scripts/wsp-probe.py session44.',
             '# Outputs unplugged; no effect on. Core 1 is written to from MARK 1, and put back at the end.', '']
    add = lines.append
    mark = [0]
    marker = 0x00A5A500

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, scale=0):
        return (0x0000, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr):
        return (0x0000, 1 << 10 | addr, 0x4000)

    addrs = [0x2F5, 0x2F3] + list(range(0x3E0, 0x400)) + [0x2F6]
    program = [step(kind=4, addr=addrs[0], bit15=False)]
    for k, a in enumerate(addrs[1:]):
        program += [step(kind=4, addr=a, scale=1), store(0x300 + k)]
    count = len(addrs) - 1
    assert len(program) <= 128 and 0x300 + count <= 0x380

    def reads(capture=2):
        for _ in range(4):
            add(f'READMEM 1 0x300 {count}')
            add('READMEM 0 0x200 0x40')
            add('SPIN 2000')
        if capture:
            add(f'CAPTURE {capture}')

    new_mark("core 1's program cleared; the copy program put in; 1.07's own blocks (silence); 2 blocks captured")
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    for _ in range(12):
        add('MEM 1 0x2f3 0xc0000000')
        add('MEM 1 0x2f5 0x60000000')
        add('SPIN 2000')
    for _ in range(2):
        add(f'FILL 1 0x300 {count:#x} {marker:#010x}')
        add('SPIN 2000')
    add('# 0x2F5, 0x2F3, 0x3E0-0x3FF, 0x2F6, each loaded and stored at 0x300 up')
    for n, (hw0, hw1, hw2) in enumerate(program):
        add(f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')
    add('WAIT 100')
    reads()

    new_mark('SEND 1: channel c of every frame the CPU sends at (c + 1) * 0x0800; 2 blocks captured')
    add('SEND 1')
    add('WAIT 100')
    reads()

    new_mark("SEND 2: the same plus the frame's number (0-31); 2 blocks captured")
    add('SEND 2')
    add('WAIT 100')
    reads()

    new_mark("SEND 0: 1.07's own blocks again")
    add('SEND 0')
    add('WAIT 100')
    reads(capture=0)

    new_mark('put back, and read back to check')
    add('CLEAR 1 0 128')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


SESSION45_WORDS = dict(SESSION42_WORDS)
SESSION45_AREA = dict(SESSION42_AREA)
SESSION45_RING_MARK = 0x5A5A5A5A
# (comment, first halfword, first operand (kind, address), second operand (kind, address)). Loads come from 0x2F0 up
# and the 16-bit area (a second operand there takes its own word: session 40); a store of the second register goes
# to the ring (a ring operand beside one from 0x200 up takes its own: session 30), where it fills every word.
SESSION45_FORMS = [
    ('0x4071 (X x V; the second = the result); X from 0x2F6, C from 0x380', 0x4071, (4, 0x2F6), (7, 0x380)),
    ('0x4100 (the second = X); X from 0x2F6, C from 0x380', 0x4100, (4, 0x2F6), (7, 0x380)),
    ('0x4170 (the second = the result + X); C from 0x2F4, B from 0x381', 0x4170, (7, 0x2F4), (5, 0x381)),
    ('0x4290; X from 0x2F6, the second stored in the ring', 0x4290, (4, 0x2F6), (2, 0x050)),
    ('0x4470; X from 0x2F6, C from 0x380', 0x4470, (4, 0x2F6), (7, 0x380)),
    ('0x4470; R from 0x2F1, B from 0x381', 0x4470, (6, 0x2F1), (5, 0x381)),
    ('0x4471 (X x V); X from 0x2F6, C from 0x380', 0x4471, (4, 0x2F6), (7, 0x380)),
    ('0x44B0; X from 0x2F6, the second stored in the ring', 0x44B0, (4, 0x2F6), (2, 0x050)),
    ('0x5070; the second stored at 0x266 and in the ring', 0x5070, (2, 0x266), (2, 0x050)),
    ('0x5570; X from 0x2F6, C from 0x380', 0x5570, (4, 0x2F6), (7, 0x380)),
    ('0x6170; B from 0x2F7, the second stored in the ring', 0x6170, (5, 0x2F7), (2, 0x050)),
]


def session45():
    """The forty-fifth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 23): the ten format 01
    forms with a register write that 1.07's MFX use and the probe hasn't measured (0x4071, 0x4100, 0x4170, 0x4290,
    0x4470, 0x4471, 0x44B0, 0x5070, 0x5570, 0x6170: 29 steps in MFX 1, 11, 14, 15, 16, 18, 19 and 22), each with bit
    15 clear and scale x1 as there, and with operands of the kinds those steps use. As in session 42, each part sets
    the registers apart, runs the step, and stores the result, the second and the third register, then X x V and X;
    a store of the second register by the step itself fills the ring, which is read too. No effect on; core 1's
    program is cleared and put back at the end. Our own steps and words."""
    lines = ['# WSP probe, session 45 (docs/plans/wsp-probe-session-45.md). Made by scripts/wsp-probe.py session45.',
             '# Outputs unplugged; no effect on. Core 1 is written to from MARK 1, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def put(program, first):
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {first + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    plain = step(bit15=False)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    x_once = step(coef=0x4000, scale=1)                     # the result = X x 1.0
    x_by_v = step(hw0=0x0001, bit15=False, coef=0)          # the result = X x V

    new_mark("core 1's program cleared; the words set (8 times) and read back")
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    for _ in range(8):
        for a, v in sorted(SESSION45_WORDS.items()):
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(2):
        for a, v in sorted(SESSION45_AREA.items()):
            add(f'MEM 1 {a:#05x} {v:#010x}')
    for _ in range(2):
        add('READMEM 1 0x2f0 8')
        add('READMEM 1 0x266 1')
        add('READMEM 1 0x380 2')

    for comment, hw0, (k1, a1), (k2, a2) in SESSION45_FORMS:
        # As in session 42: X 0x30000000, the result 0x18000000, the third register 0x08000000, the second
        # 0x10000000, C 0x20000000 (V 0.25), R 0x40000000, B 0x01234567; two fillers, the step under test, a filler;
        # the result, the second and the third register stored at 0x260-0x262; then X x V at 0x264 and X at 0x263.
        new_mark('format 01 ' + comment)
        add('CLEAR 1 0 64')
        add('SPIN 2000')
        ring = k2 == 2
        if ring:
            for _ in range(2):
                add(f'FILL 1 0x000 0x200 {SESSION45_RING_MARK:#010x}')
                add('SPIN 2000')
        test = (hw0, k1 << 10 | a1, k2 << 10 | a2)
        program = [k(4, 0x2F5), step(coef=0x4000), step(hw0=0x1060, coef=0x0800, bit15=False),
                   step(hw0=0x0060, coef=0x1000, bit15=False), k(7, 0x2F3), k(6, 0x2F1), k(5, 0x2F2), plain, plain,
                   test, plain, plain, plain, store(0x260), store(0x261, 2), store(0x262, 3),
                   x_by_v, plain, plain, plain, store(0x264), x_once, plain, plain, plain, store(0x263)]
        assert len(program) <= 64, len(program)
        add('# 0x260-: result, second, third, X, X x V' + (', and 0x266' if a1 == 0x266 else '')
            + ('; the ring' if ring else ''))
        put(program, 0)
        add('WAIT 10')
        for _ in range(2):
            add(f'READMEM 1 0x260 {7 if a1 == 0x266 else 5}')
            if ring:
                add('READMEM 1 0x000 8')
    add('CLEAR 1 0 64')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


SESSION46_WORDS = {0x2F0: 0, 0x2F1: 0x40000000, 0x2F2: 0x04000000, 0x2F3: 0x1000C000, 0x2F4: 0x60002000,
                   0x2F5: 0x60000000, 0x2F6: 0x10000000, 0x2F7: 0x20000000}


def session46():
    """The forty-sixth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 24): three of the
    guesses 1.07's MFX 2, 16 and 19 still make the core model take. (1) Bits 1-0 = 1 with bit 15, C's low half, with
    the R, second-register and result inputs (session 27 saw it with X only), and 0x0079, MFX 2's form. (2) Bits 1-0 =
    2 with the second-register input and no bit 15, which session 27 found giving 0x01000000 whatever C held: with
    the third register, B, C and the coefficient each changed, and 0x006A, MFX 16's form. (3) Format 10 conditions
    two steps after a write to the third register, with the second register of the other sign: 0x8100 with codes 9
    and 10 (MFX 19's), 0x9060 with code 8 and 0x90E0 with code 9 (MFX 16's). No effect on; core 1's program is
    cleared and put back at the end. Our own steps and words."""
    lines = ['# WSP probe, session 46 (docs/plans/wsp-probe-session-46.md). Made by scripts/wsp-probe.py session46.',
             '# Outputs unplugged; no effect on. Core 1 is written to from MARK 1, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    plain = step(bit15=False)
    empty = (0, 0, 0)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)

    def setup(third=0x0800, second=0x1000, c=0x2F3, b=0x2F2):
        # X 0x60000000, the result X x 0.5 (0x30000000), the third register and the second the coefficient << 16
        # (0x1060 and 0x0060, session 41), C, R 0x40000000 and B from their words.
        return [k(4, 0x2F5), step(coef=0x4000), step(hw0=0x1060, coef=third, bit15=False),
                step(hw0=0x0060, coef=second, bit15=False), k(7, c), k(6, 0x2F1), k(5, b), plain, plain]

    def part(comment, program, reads):
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('SPIN 2000')
        assert len(program) <= 64, len(program)
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')
        add('WAIT 10')
        for _ in range(2):
            add(f'READMEM 1 0x260 {reads}')

    new_mark("core 1's program cleared; the words set (8 times) and read back")
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    for _ in range(8):
        for a, v in sorted(SESSION46_WORDS.items()):
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(2):
        add('READMEM 1 0x2f0 8')

    # (1) Each product step, then three fillers and the result stored at 0x260 up; 0x0079 last, which also writes
    # the second register; then the second and the third register.
    for c, name in ((0x2F3, '0x1000C000'), (0x2F4, '0x60002000')):
        program = setup(c=c)
        n = 0
        for hw0 in (0x000D, 0x0005, 0x0009, 0x0001, 0x0079):
            program += [(hw0, 0x8000 | 0x2F0, 0), plain, plain, plain, store(0x260 + n)]
            n += 1
        program += [store(0x265, 2), store(0x266, 3)]
        part(f'bits 1-0 = 1 with bit 15 (C {name}): the result, R, second, X inputs; 0x0079; the second, the third',
             program, 7)

    # (2) 0x000A without bit 15, coefficients 0 and 0x2000; then 0x006A with 0x2000, which also writes the second
    # register; then the second and the third register.
    for comment, kw in (('the third 0x08000000, B 0x04000000, C 0x1000C000', {}),
                        ('the third 0x20000000', {'third': 0x2000}),
                        ('B 0x10000000', {'b': 0x2F6}),
                        ('C 0x20000000', {'c': 0x2F7})):
        program = setup(**kw)
        for n, (hw0, coef) in enumerate(((0x000A, 0), (0x000A, 0x2000), (0x006A, 0x2000))):
            program += [(hw0, 0x2F0, coef), plain, plain, plain, store(0x260 + n)]
        program += [store(0x263, 2), store(0x264, 3)]
        part('bits 1-0 = 2, the second-register input, no bit 15; ' + comment, program, 5)

    # (3) The second register set, then the third written with the other sign, an empty step, and format 10 with
    # its condition in address bits 3-0 (coefficient 0x1234); then the second and the third register.
    for hw0, code, what in ((0x8100, 9, 'the second = X'), (0x8100, 0xA, 'the second = X'),
                            (0x9060, 8, 'the third = 0x12340000'), (0x90E0, 9, 'the third = -0x12340000')):
        for second, third, signs in ((0x1000, 0x9000, 'the second +, the third -'),
                                     (0xA000, 0x0800, 'the second -, the third +')):
            program = setup(third=0x0400, second=second)
            program += [step(hw0=0x1060, coef=third, bit15=False), empty, (hw0, code, 0x1234), plain, plain, plain,
                        store(0x260, 2), store(0x261, 3)]
            part(f'format 10 {hw0:#06x} code {code} ({what}) after a write to the third; {signs}', program, 2)
    add('CLEAR 1 0 64')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


SESSION47_PORTS = [0x20C, 0x20F, 0x212, 0x215, 0x216, 0x218, 0x219, 0x21B, 0x21C, 0x21F]


def session47():
    """The forty-seventh session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 25): the last
    guesses 1.07's MFX make on the core model. Run with DJFX LOOPER on, so core 1's working RAM holds the table 1.07
    gives it (two write words, no read word); nothing of it is written here. Parts P: read requests at the ten ports
    MFX 20 and 21 use (0x20C, 0x20F, 0x212, 0x215, 0x218, 0x21B; 0x216, 0x219, 0x21C, 0x21F), each read as session 35
    read 0x20D, 0x210 and 0x213. Parts J: format 11 0xC200 (MFX 11's: the second register = B, with a jump on code 8),
    with its condition met and not. Parts N: bits 1-0 = 2 with the second register's input and no bit 15 (0x000A, and
    0x006A, MFX 16's) with a negative third register. Our own steps and words."""
    lines = ['# WSP probe, session 47 (docs/plans/wsp-probe-session-47.md). Made by scripts/wsp-probe.py session47.',
             '# Outputs unplugged; DJFX LOOPER on. Core 1 is written to from MARK 1, and put back at the end.', '']
    add = lines.append
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def put(program, first):
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {first + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    new_mark("core 1's program cleared; the words set (8 times); the Looper's table read")
    add('READMEM 1 0x3000 0x40')
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    words = {0x2F0: 0x00000000, 0x2F1: 0x40000000, 0x2F2: 0x04000000, 0x2F3: 0x10001000, 0x2F5: 0x60000000}
    for _ in range(8):
        for a, v in words.items():
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(2):
        add('READMEM 1 0x2f0 6')
        add('READMEM 1 0x3014 9')

    plain = step(bit15=False)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    copy = step(scale=1)                                   # X x 0.5 x 2: X itself, as the result

    def request(comment, address, port):
        # As in session 35: each sample the third register counts up 0x2000 and is stored at the write port 0x308
        # and at 0x27F; the second register is set to the address, then the kind-0 step at the port; the port's
        # word at 0x1xx up and the next two are loaded and copied to 0x260-0x262.
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('SPIN 2000')
        put([step(hw0=0x1060, coef=0, bit15=False)], 0)    # the third register = 0
        add('WAIT 10')
        program = [step(hw0=0x1550, coef=0x0002, bit15=False), plain, store(0x308, 3), store(0x27F, 3),
                   step(hw0=0x0060, coef=address >> 16, bit15=False),
                   step(hw0=0x0440, coef=(address & 0xFFFF) >> 8, bit15=False), (0x0000, port, 0x0000)]
        for i in range(3):
            program.extend([k(4, 0x100 + port + i), plain, copy, store(0x260 + i)])
        assert len(program) <= 63
        add(f'# 0x260-0x262: {0x100 + port:#05x}-{0x102 + port:#05x} loaded; 0x27F: the count (0x2000 a sample,'
            f' stored at 0x308); the address {address:#010x}')
        put(program, 1)
        put([(0, 0, 0)], 0)
        for wait in (10, 90, 400):
            add(f'WAIT {wait}')
            add('READMEM 1 0x260 0x20')
            add('READMEM 1 0x300 0x24')
        add('CLEAR 1 0 64')

    for port in SESSION47_PORTS:
        request(f"the Looper's table: address 0x20002800 (0x308's word + 2, half a word), the step at {port:#05x}",
                0x20002800, port)

    def setup(third=0x0800, second=0x1000):
        # X 0x60000000, the result X x 0.5 (0x30000000), the third register and the second the coefficient << 16
        # (0x1060 and 0x0060), C 0x10001000, R 0x40000000, B 0x04000000.
        return [k(4, 0x2F5), step(coef=0x4000), step(hw0=0x1060, coef=third, bit15=False),
                step(hw0=0x0060, coef=second, bit15=False), k(7, 0x2F3), k(6, 0x2F1), k(5, 0x2F2), plain, plain]

    def part(comment, program, reads, marker=False):
        new_mark(comment)
        add('CLEAR 1 0 64')
        add('SPIN 2000')
        if marker:
            for _ in range(2):
                add('MEM 1 0x264 0x5a5a5a5a')
                add('MEM 1 0x265 0x5a5a5a5a')
        assert len(program) <= 64, len(program)
        put(program, 0)
        add('WAIT 10')
        for _ in range(2):
            add(f'READMEM 1 0x260 {reads}')

    # Parts J: 0xC200 with code 8 (not negative) and the distance 4: after one more step it goes on at the fifth,
    # skipping the two stores of the result at 0x264 and 0x265 (0x5A5A5A5A before). Then the second and the third.
    for second, comment in ((0x1000, 'the second register + (it jumps)'), (0xA000, 'the second register - (no jump)')):
        program = setup(second=second) + [(0xC200, 0x0048, 0x0000), plain, store(0x264), store(0x265), plain,
                                          plain, plain, store(0x260, 2), store(0x261, 3)]
        part('format 11 0xC200, code 8, distance 4; ' + comment + '; the second, the third, 0x264, 0x265',
             program, 6, marker=True)

    # Parts N: 0x000A without bit 15, coefficients 0 and 0x2000; then 0x006A with 0x2000, which also writes the
    # second register; then the second and the third register.
    for third, name in ((0x8000, '0x80000000'), (0xC000, '0xC0000000'), (0xF800, '0xF8000000')):
        program = setup(third=third)
        for n, (hw0, coef) in enumerate(((0x000A, 0), (0x000A, 0x2000), (0x006A, 0x2000))):
            program += [(hw0, 0x2F0, coef), plain, plain, plain, store(0x260 + n)]
        program += [store(0x263, 2), store(0x264, 3)]
        part(f'bits 1-0 = 2, the second-register input, no bit 15; the third {name}', program, 5)
    add('CLEAR 1 0 64')

    new_mark('put back, and read back to check')
    add('RESTORE 1')
    add('READSTEP 1 0 1536')
    add('READMEM 1 0x3000 192')
    return '\n'.join(lines) + '\n'


# Session 48's effects, in the order it resamples them: (name, how to choose it, bank, destination pad). 'fx n'
# taps FX n; 'mfx n' holds MFX (and FX 5 for 13-24) and taps pad ((n - 1) % 12) + 1, as 1.07 chooses MFX n.
SESSION48_EFFECTS = [
    ('dry', None, 'A', 2), ('MFX 7 DISTORTION', 'mfx 7', 'A', 3), ('MFX 13 EQUALIZER', 'mfx 13', 'A', 4),
    ('MFX 14 BIT CRASH', 'mfx 14', 'A', 5), ('MFX 1 REVERB', 'mfx 1', 'A', 6), ('MFX 11 OCTAVE', 'mfx 11', 'A', 7),
    ('MFX 21 PITCH', 'mfx 21', 'A', 8), ('MFX 12 COMP', 'mfx 12', 'A', 9), ('FX 1 FILTER+DRIVE', 'fx 1', 'A', 10),
    ('FX 2 VOICE TRANS', 'fx 2', 'A', 11), ('FX 3 DELAY', 'fx 3', 'A', 12), ('FX 4 ISOLATOR', 'fx 4', 'B', 2),
    ('FX 5 DJFX LOOPER', 'fx 5', 'B', 3), ('MFX 2 TAPE ECHO', 'mfx 2', 'B', 4), ('MFX 23 SUBSONIC', 'mfx 23', 'B', 5),
]
SESSION48_RECORD_MS = 6000       # each resample's length, from the pad on: the sound and its tail


def sound48():
    """Session 48's test sound, as a mono 16-bit 44.1 kHz WAV file: a click at 0, a logarithmic sweep from 50 Hz to
    15 kHz from 0.25 to 1.25 s, a 440 Hz tone from 1.5 to 2 s, a noise burst from 2.25 to 2.5 s, then silence to
    3 s. Each part at about -12 dB, the click at -6 dB. Our own sound, the same on every run."""
    import math
    rate = 44100
    out = [0] * (3 * rate)
    out[0] = 16000
    a, b = 0.25 * rate, 1.25 * rate
    f0, f1 = 50.0, 15000.0
    k = math.log(f1 / f0)
    for i in range(int(a), int(b)):
        t = (i - a) / rate
        phase = 2 * math.pi * f0 * (b - a) / rate / k * (math.exp(k * t * rate / (b - a)) - 1)
        out[i] = round(8000 * math.sin(phase) * min(1.0, (i - a) / 441, (b - i) / 441))
    for i in range(int(1.5 * rate), 2 * rate):
        out[i] = round(8000 * math.sin(2 * math.pi * 440 * (i - 1.5 * rate) / rate))
    seed = 1
    for i in range(int(2.25 * rate), int(2.5 * rate)):
        seed = (seed * 1103515245 + 12345) & 0x7FFFFFFF
        out[i] = (seed >> 15) % 16001 - 8000
    data = struct.pack(f'<{len(out)}h', *out)
    return (b'RIFF' + struct.pack('<I', 36 + len(data)) + b'WAVEfmt ' +
            struct.pack('<IHHIIHH', 16, 1, 1, rate, rate * 2, 2, 16) + b'data' + struct.pack('<I', len(data)) + data)


def session48():
    """The forty-eighth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 26): 1.07's
    effects on the chip, to compare with the core model. The probe presses the panel's keys (KEY): for each effect in
    SESSION48_EFFECTS it chooses the effect and resamples pad A1 (B1 in bank B), which holds sound48(), onto the
    effect's destination pad, the three CTRL knobs fully right. 1.07 switches the effect off after a resample; the
    source pad is played once after each, so that the next effect stays on through its own (as the emulator
    shows). Working RAM is read after each effect is chosen: the parameters 1.07 gave it. Nothing is written to the
    cores."""
    lines = ['# WSP probe, session 48 (docs/plans/wsp-probe-session-48.md). Made by scripts/wsp-probe.py session48.',
             '# The CTRL knobs fully right; pads A1 and B1 hold the test sound (sound48), A2-A12 and B2-B5 empty.',
             '# The probe presses the keys; the display is the Play page\'s until the end.', '']
    add = lines.append
    ids = {'RESAMPLE': 33, 'REC': 32, 'MFX': 30, 'BANK A': 15, 'BANK B': 16}
    ids.update({f'FX {n}': 24 + n for n in range(1, 6)})
    ids.update({str(n): n for n in range(1, 13)})

    def down(key):
        add(f'KEY {ids[key]} 1')

    def up(key):
        add(f'KEY {ids[key]} 0')

    def tap(key):
        down(key)
        add('WAIT 100')
        up(key)
        add('WAIT 100')

    add('WAIT 3000   # FUNC and SUB PAD let go')
    for n, (name, choose, bank, dest) in enumerate(SESSION48_EFFECTS, 1):
        add('')
        add(f'MARK {n}   # {name}: onto {bank}{dest}')
        if bank == 'B':
            tap('BANK B')
        if choose:
            kind, number = choose.split()
            number = int(number)
            if kind == 'fx':
                tap(f'FX {number}')
            else:
                down('MFX')
                add('WAIT 100')
                if number > 12:
                    down('FX 5')
                    add('WAIT 100')
                tap(str((number - 1) % 12 + 1))
                if number > 12:
                    up('FX 5')
                    add('WAIT 100')
                up('MFX')
                add('WAIT 100')
        add('READMEM 1 0x3000 192')
        tap('RESAMPLE')
        tap('REC')
        tap(str(dest))
        tap('REC')
        add('WAIT 300')
        tap('1')
        add(f'WAIT {SESSION48_RECORD_MS}')
        tap('REC')
        add('WAIT 2500   # the sample written')
        tap('1')
        add('WAIT 3500   # played once: the next effect stays on')
        if bank == 'B':
            tap('BANK A')
    add('')
    add(f'MARK {len(SESSION48_EFFECTS) + 1}   # the end')
    return '\n'.join(lines) + '\n'


SESSION50_EFFECTS = [
    ('dry', None, 'A', 2), ('MFX 3 CHORUS', 'mfx 3', 'A', 3), ('MFX 4 FLANGER', 'mfx 4', 'A', 4),
    ('MFX 5 PHASER', 'mfx 5', 'A', 5), ('MFX 6 TREMOLO/PAN', 'mfx 6', 'A', 6), ('MFX 8 OVERDRIVE', 'mfx 8', 'A', 7),
    ('MFX 9 FUZZ', 'mfx 9', 'A', 8), ('MFX 10 WAH', 'mfx 10', 'A', 9), ('MFX 15 NOISE GEN', 'mfx 15', 'A', 10),
    ('MFX 16 VINYL SIM', 'mfx 16', 'A', 11), ('MFX 17 RADIO TUNING', 'mfx 17', 'A', 12),
    ('MFX 18 SLICER+FLG', 'mfx 18', 'B', 2), ('MFX 19 RING MOD', 'mfx 19', 'B', 3),
    ('MFX 20 CHROMATIC PS', 'mfx 20', 'B', 4), ('MFX 22 C.CANCELER', 'mfx 22', 'B', 5),
    ('MFX 24 BPM LOOPER', 'mfx 24', 'B', 6), ('MFX 12 COMP', 'mfx 12', 'B', 7), ('MFX 21 PITCH', 'mfx 21', 'B', 8),
    ('FX 2 VOICE TRANS', 'fx 2', 'B', 9), ('MFX 7 DISTORTION', 'mfx 7', 'B', 10),
    ('FX 1 FILTER+DRIVE', 'fx 1', 'B', 11),
]


def session50():
    """The fiftieth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 28): the 15 MFX never
    compared with the chip, and five that were off, resampled as in session 48 (SESSION50_EFFECTS), but with the
    knobs turned after each effect is chosen (KNOB: each to 0, then fully right), so that the effect takes the
    knobs' settings and not those it had stored, which differ between the unit and the emulator. Working RAM is
    read after the knobs are turned. Nothing is written to the cores."""
    lines = ['# WSP probe, session 50 (docs/plans/wsp-probe-session-50.md). Made by scripts/wsp-probe.py session50.',
             '# The CTRL knobs fully right; pads A1 and B1 hold the test sound (sound48), A2-A12 and B2-B11 empty.',
             '# The probe presses the keys and turns the knobs; the display is the Play page\'s until the end.', '']
    add = lines.append
    ids = {'RESAMPLE': 33, 'REC': 32, 'MFX': 30, 'BANK A': 15, 'BANK B': 16}
    ids.update({f'FX {n}': 24 + n for n in range(1, 6)})
    ids.update({str(n): n for n in range(1, 13)})

    def down(key):
        add(f'KEY {ids[key]} 1')

    def up(key):
        add(f'KEY {ids[key]} 0')

    def tap(key, after=100):
        down(key)
        add('WAIT 100')
        up(key)
        add(f'WAIT {after}')

    add('WAIT 3000   # FUNC and SUB PAD let go')
    for n, (name, choose, bank, dest) in enumerate(SESSION50_EFFECTS, 1):
        add('')
        add(f'MARK {n}   # {name}: onto {bank}{dest}')
        if bank == 'B' and SESSION50_EFFECTS[n - 2][2] == 'A':
            tap('BANK B')
        if choose:
            kind, number = choose.split()
            number = int(number)
            if kind == 'fx':
                tap(f'FX {number}')
            else:
                down('MFX')
                add('WAIT 100')
                if number > 12:
                    down('FX 5')
                    add('WAIT 100')
                tap(str((number - 1) % 12 + 1))
                if number > 12:
                    up('FX 5')
                    add('WAIT 100')
                up('MFX')
                add('WAIT 100')
            for knob in range(3):
                add(f'KNOB {knob} 0')
            add('WAIT 200')
            for knob in range(3):
                add(f'KNOB {knob} 127')
            add('WAIT 300   # the knobs turned fully right: the effect takes them')
        add('READMEM 1 0x3000 192')
        tap('RESAMPLE')
        tap('REC')
        tap(str(dest))
        tap('REC', 400)
        tap('1', 100 + SESSION48_RECORD_MS)
        tap('REC', 2600)                   # the sample written
        tap('1', 3600)                     # played once: the next effect stays on
    tap('BANK A')
    add('')
    add(f'MARK {len(SESSION50_EFFECTS) + 1}   # the end')
    return '\n'.join(lines) + '\n'


def session49():
    """The forty-ninth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 27): the two places
    1.07 loads an effect in, and what is left in the delay memory. Part 1 (marks 1-3), 1.07's own effects, the probe
    pressing the keys as in session 48: DJFX LOOPER chosen and pad A1 resampled through it onto A2, then TAPE ECHO
    chosen (in the same place, with the same table words, as in session 48), and the delay ports of both places read
    every 50 ms for 2 s while nothing plays: on the model they hold the Looper's recording. Part 2 (marks 4-10), our
    own programs and tables on core 1, after the effect is switched off: a count stored at a write port each sample
    and the read ports loaded, with tables at 0x3014 and at 0x3050, the control word's split, read requests at 0x232
    and 0x247, a control word whose reads start with its writes and eight words (Reverb's form), and a table cleared
    and set again. Our own numbers throughout."""
    lines = ['# WSP probe, session 49 (docs/plans/wsp-probe-session-49.md). Made by scripts/wsp-probe.py session49.',
             '# The CTRL knobs fully right; pad A1 holds the test sound (sound48), A2 is empty.',
             "# The probe presses the keys; the display is the Play page's until the end. Core 1 is written to from",
             '# MARK 4, and put back at the end.', '']
    add = lines.append
    ids = {'RESAMPLE': 33, 'REC': 32, 'MFX': 30, 'FX 5': 29}
    ids.update({str(n): n for n in range(1, 13)})
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def tap(key):
        add(f'KEY {ids[key]} 1')
        add('WAIT 100')
        add(f'KEY {ids[key]} 0')
        add('WAIT 100')

    def ports():
        add('READMEM 1 0x308 0x18')
        add('READMEM 1 0x330 0x18')

    # Part 1: 1.07's effects. The working RAM read here holds 1.07's tables: keep the results local.
    add('WAIT 3000   # FUNC and SUB PAD let go')
    new_mark('DJFX LOOPER chosen; A1 resampled through it onto A2 (as for B3 in session 48)')
    tap('FX 5')
    add('READMEM 1 0x3000 0x90')
    tap('RESAMPLE')
    tap('REC')
    tap('2')
    tap('REC')
    add('WAIT 300')
    tap('1')
    add(f'WAIT {SESSION48_RECORD_MS}')
    tap('REC')
    add('WAIT 2500   # the sample written')
    tap('1')
    add('WAIT 3500   # played once')
    new_mark('TAPE ECHO chosen (MFX + pad 2); nothing playing: the delay ports of both places every 50 ms, 2 s')
    add('KEY 30 1')
    add('WAIT 100')
    tap('2')
    add('KEY 30 0')
    add('WAIT 100')
    add('READMEM 1 0x3000 0x90')
    for _ in range(40):
        ports()
        add('WAIT 50')
    new_mark('pad A1 played through TAPE ECHO: the ports while it sounds, every 100 ms; then TAPE ECHO off')
    tap('1')
    for _ in range(20):
        ports()
        add('WAIT 100')
    add('WAIT 2000')
    tap('MFX')
    add('WAIT 1000')
    add('READMEM 1 0x3000 0x90')

    # Part 2: our own programs.
    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def put(program, first):
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {first + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    plain = step(bit15=False)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    copy = step(scale=1)                                   # X x 0.5 x 2: X itself, as the result

    def tables(first=(), second=()):
        for at, table in ((0x3014, first), (0x3050, second)):
            for i in range(9):
                add(f'MEM 1 {at + i:#06x} {table[i] if i < len(table) else 0:#010x}')

    def count(comment, to, loads, first=(), second=(), request=None, words=()):
        # Each sample the third register counts up 0x2000 and is stored at the write port `to` and at 0x27F; with
        # `request` (port, address), the second register is set to the address and the kind-0 step made at the port;
        # then each of `loads` is loaded and copied to 0x260 on. `words` are put in data memory first.
        new_mark(comment)
        add('CLEAR 1 0 64')
        tables(first, second)
        for a, v in words:
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
        put([step(hw0=0x1060, coef=0, bit15=False)], 0)    # the third register = 0
        add('WAIT 10')
        program = [step(hw0=0x1550, coef=0x0002, bit15=False), plain, store(to, 3), store(0x27F, 3)]
        if request:
            port, address = request
            program += [step(hw0=0x0060, coef=address >> 16, bit15=False),
                        step(hw0=0x0440, coef=(address & 0xFFFF) >> 8, bit15=False), (0x0000, port, 0x0000)]
        for i, a in enumerate(loads):
            program.extend([k(4, a), plain, copy, store(0x260 + i)])
        assert len(program) <= 63
        add(f'# 0x260-: {", ".join(f"{a:#05x}" for a in loads)} loaded; 0x27F: the count (0x2000 a sample, stored at'
            f' {to:#05x})')
        put(program, 1)
        put([(0, 0, 0)], 0)
        for wait in (10, 90, 400):
            add(f'WAIT {wait}')
            add('READMEM 1 0x260 0x20')
            add('READMEM 1 0x300 0x50')
            add('READMEM 1 0x3014 9')
            add('READMEM 1 0x3050 9')

    marker = 0x005A5A00
    add('')
    add("# Part 2: 1.07's program cleared; both tables cleared before each mark")
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    count('a table at 0x3014, control word 0x1F880A: the count at 0x308; are 0x30A and 0x30B read ports (the count'
          ' 10 + 4 samples back)?', 0x308, [0x30A, 0x30B, 0x30C, 0x332],
          first=[0x001F880A, 0x00220000, 0x00230000, 0x0022000A, 0x0023000A], words=[(0x30C, marker)])
    count('a table at 0x3050 only, control word 0x1FB032: the count at 0x330; is 0x332 a read port? 0x30A not?',
          0x330, [0x332, 0x333, 0x30A, 0x30C],
          second=[0x001FB032, 0x00250000, 0x00260000, 0x0025000A, 0x0026000A], words=[(0x30A, marker)])
    count('a table at 0x3014 only (0x1F8808, one word): the count at 0x308; a request at 0x232 for 0x20002800: does'
          ' 0x332 read without a table at 0x3050?', 0x308, [0x332, 0x333, 0x334, 0x30A],
          first=[0x001F8808, 0x00220000], request=(0x232, 0x20002800))
    count('a table at 0x3050 only (0x1FB030, one word): the count at 0x330; a request at 0x232 for 0x50002800 (the'
          ' word + 2, half a word): 0x332-0x334 the count 7 and 8 samples back, the fraction?', 0x330,
          [0x332, 0x333, 0x334, 0x30A], second=[0x001FB030, 0x00250000], request=(0x232, 0x50002800))
    count('the same, the request at 0x247 (MFX 20\'s last): 0x347-0x349?', 0x330, [0x347, 0x348, 0x349, 0x332],
          second=[0x001FB030, 0x00250000], request=(0x247, 0x50002800))
    count('control word 0x1F8808 with eight words (as Reverb\'s): the count at 0x308; the fifth word 10 after the'
          ' first: is 0x30C a read port (the count) or not (the marker stays)?', 0x308, [0x30C, 0x30D, 0x30A, 0x30F],
          first=[0x001F8808, 0x00220000, 0x00221000, 0x00222000, 0x00223000, 0x0022000A, 0x0022100A, 0x0022200A,
                 0x0022300A], words=[(0x30C, marker), (0x30D, marker), (0x30F, marker)])
    count('a 0x1F880A table with its reads 44,100 samples (1 s) behind: the count at 0x308, read back at 0x30A',
          0x308, [0x30A, 0x30B, 0x30C, 0x332], first=[0x001F880A, 0x00220000, 0x00230000, 0x0022AC44, 0x0023AC44])
    new_mark('that table cleared for 200 ms, the program running, then set again; 0x30A right after: about 52,900'
             ' samples back (the pointer stopped while cleared), 44,103 (it went on), or 0 (the memory cleared)?')
    add('WAIT 800   # 1.3 s of counts written')
    add('READMEM 1 0x260 0x20')
    add('MEM 1 0x3014 0')
    add('READMEM 1 0x260 0x20')
    add('WAIT 200')
    add('READMEM 1 0x260 0x20')
    add('MEM 1 0x3014 0x001F880A')
    for _ in range(3):
        add('READMEM 1 0x260 0x20')
    for wait in (10, 300, 1100):
        add(f'WAIT {wait}')
        add('READMEM 1 0x260 0x20')
    add('CLEAR 1 0 64')
    tables()
    new_mark('the end: core 1 put back by the probe')
    return '\n'.join(lines) + '\n'


SESSION51_RECORD_MS = 9000       # the staircase resample's length, from the pad on
SESSION51_LEVELS = (-60, -54, -48, -42, -36, -30, -24, -18, -12, -6, 0)


def sound51():
    """Session 51's staircase, as a mono 16-bit 44.1 kHz WAV file: a 440 Hz tone at each of SESSION51_LEVELS dBFS
    (0 dBFS = 32000) for 0.4 s with 0.2 s of silence after it, from 0.1 s; then, from 6.7 s, the tone at 0, -12 and
    -24 dBFS for 0.3 s each with no gap, so that each step down shows the release; silence to 8 s. 2 ms fades in
    and out of silence. Our own sound, the same on every run."""
    import math
    rate = 44100
    out = [0.0] * int(8 * rate)

    def tone(start, parts):
        i = int(start * rate)
        first = i
        for level, seconds in parts:
            for _ in range(int(seconds * rate)):
                out[i] = 32000 * 10 ** (level / 20) * math.sin(2 * math.pi * 440 * (i - first) / rate)
                i += 1
        fade = int(0.002 * rate)
        for n in range(fade):
            out[first + n] *= n / fade
            out[i - 1 - n] *= n / fade

    for n, level in enumerate(SESSION51_LEVELS):
        tone(0.1 + 0.6 * n, [(level, 0.4)])
    tone(6.7, [(0, 0.3), (-12, 0.3), (-24, 0.3)])
    data = struct.pack(f'<{len(out)}h', *(round(v) for v in out))
    return (b'RIFF' + struct.pack('<I', 36 + len(data)) + b'WAVEfmt ' +
            struct.pack('<IHHIIHH', 16, 1, 1, rate, rate * 2, 2, 16) + b'data' + struct.pack('<I', len(data)) + data)


# Session 51's words, written to both banks of 0x2F0-0x2FB: the registers' sources, positive and negative.
SESSION51_WORDS = {0x2F0: 0x60000000, 0x2F1: 0xA0000000, 0x2F2: 0x01234567, 0x2F3: 0xFEDCBA99, 0x2F4: 0x50000000,
                   0x2F5: 0xC8000000, 0x2F6: 0x02000000, 0x2F7: 0xFC000000, 0x2F8: 0x00ABC000, 0x2F9: 0x30000000,
                   0x2FA: 0xD0000000, 0x2FB: 0x7FFF0000}


def session51():
    """The fifty-first session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 30). Part 1
    (mark 1), 1.07's MFX 12 COMP with the knobs fully right: pad A1, which holds sound51() (a 440 Hz staircase from
    -60 to 0 dBFS), resampled through it onto A2, for COMP's static curve, attack and release, chip against model.
    Then, core 1's program cleared, single steps in an observer as in session 42, our own steps and words. Part 2,
    the magnitude (docs/hardware/wsp.md, 2026-12-20): bits 10-8 = 4 to 7 with the second and third registers
    negative, alone, after the result and taken from it. Part 3, the forms COMP's level detector and gain use, each
    with the signs of its inputs changed, a store into the ring loaded into C and C's top half used at once, and
    format 11's jump on a sign written one to three steps before. Core 1 is put back by the probe at the end."""
    lines = ['# WSP probe, session 51 (docs/plans/wsp-probe-session-51.md). Made by scripts/wsp-probe.py session51.',
             '# The CTRL knobs fully right; pad A1 holds the staircase (sound51), A2 is empty.',
             "# The probe presses the keys; the display is the Play page's until the end. Core 1 is written to from",
             '# MARK 2, and put back at the end.', '']
    add = lines.append
    ids = {'RESAMPLE': 33, 'REC': 32, 'MFX': 30}
    ids.update({str(n): n for n in range(1, 13)})
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def tap(key, after=100):
        add(f'KEY {ids[key]} 1')
        add('WAIT 100')
        add(f'KEY {ids[key]} 0')
        add(f'WAIT {after}')

    # Part 1: 1.07's COMP, as in session 50.
    add('WAIT 3000   # FUNC and SUB PAD let go')
    new_mark('MFX 12 COMP chosen, the knobs turned fully right; A1 (the staircase) resampled through it onto A2')
    add(f'KEY {ids["MFX"]} 1')
    add('WAIT 100')
    tap('12')
    add(f'KEY {ids["MFX"]} 0')
    add('WAIT 100')
    for knob in range(3):
        add(f'KNOB {knob} 0')
    add('WAIT 200')
    for knob in range(3):
        add(f'KNOB {knob} 127')
    add('WAIT 300   # the knobs turned fully right: the effect takes them')
    tap('RESAMPLE')
    tap('REC')
    tap('2')
    tap('REC', 400)
    tap('1', 100 + SESSION51_RECORD_MS)
    tap('REC', 2600)                   # the sample written
    tap('1', 6000)                     # played once, as after each resample of session 50

    # Parts 2 and 3: our own steps.
    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    def store(addr, f=1):
        return (0x0000, f << 10 | addr, 0x4000)

    def put(program, first):
        for n, (hw0, hw1, hw2) in enumerate(program):
            add(f'STEP 1 {first + n} {hw0:#06x} {hw1:#06x} {hw2:#06x}')

    plain = step(bit15=False)
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    x_once = step(coef=0x4000, scale=1)                     # the result = X x 1.0
    x_by_v = step(hw0=0x0001, bit15=False, coef=0)          # the result = X x V
    word = {v: a for a, v in SESSION51_WORDS.items()}

    def setup(x=0x60000000, result=0x4000, second=0x1000, third=0x0800, b=0x01234567, r=0x02000000, c=0x50000000):
        # X loaded, the result X x `result` (Q15), the third and the second register `third` and `second` << 16,
        # C, R and B loaded; two plain steps.
        return [k(4, word[x]), step(coef=result), step(hw0=0x1060, coef=third, bit15=False),
                step(hw0=0x0060, coef=second, bit15=False), k(7, word[c]), k(6, word[r]), k(5, word[b]), plain, plain]

    # One layout for every part: the setup at steps 0-8, the steps under test from 9 (up to 8, plain steps after
    # them), then three plain steps and the observer from 20. Only the steps that differ from the part before are
    # written, so that the session fits the probe's records.
    tail = [plain, plain, plain, store(0x260), store(0x261, 2), store(0x262, 3), x_by_v, plain, plain, plain,
            store(0x264), x_once, plain, plain, plain, store(0x263)]
    held = [None] * 64

    def observe(comment, program):
        # The program (the setup and the steps under test); the result, the second and the third register stored
        # at 0x260-0x262; then X x V at 0x264 and X at 0x263.
        new_mark(comment)
        assert len(program) <= 17, len(program)
        program = program + [plain] * (17 - len(program)) + tail
        for n, s in enumerate(program):
            if held[n] != s:
                put([s], n)
                held[n] = s
        add('WAIT 10')
        for _ in range(2):
            add('READMEM 1 0x260 5')

    def one(comment, test, **registers):
        observe(comment, setup(**registers) + [test])

    add('')
    add("# Parts 2 and 3: 1.07's program cleared; the words set (8 times: both banks) and read back")
    new_mark("core 1's program cleared; the words at 0x2F0-0x2FB set and read back")
    add('CLEAR 1 0 1536')
    add('WAIT 100')
    for _ in range(8):
        for a, v in sorted(SESSION51_WORDS.items()):
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(2):
        add('READMEM 1 0x2f0 12')

    # Part 2: the magnitude. X 0x60000000, the result 0x30000000, the second register 0xD0000000, the third
    # 0xF4000000, unless said; each step format 00, bit 15 clear, coefficient 0, at 0x2F8.
    neg = dict(second=0xD000, third=0xF400)
    t = lambda hw0: step(addr=0x2F8, coef=0, hw0=hw0, bit15=False)
    for hw0, what in ((0x0400, 'the second register (4)'), (0x0500, 'the third (5)'),
                      (0x0600, '6: the second, or its magnitude'), (0x0700, '7: the third, or its magnitude'),
                      (0x0670, 'the result + 6'), (0x0770, 'the result + 7'), (0x0E70, 'the result - 6 (bit 11)'),
                      (0x0F70, 'the result - 7 (bit 11)'), (0x1700, '7 into the third register (bit 12)'),
                      (0x06F0, 'minus the result + 6 (bit 7)')):
        one(f'{hw0:#06x}, {what}: the second register 0xD0000000, the third 0xF4000000', t(hw0), **neg)
    one('0x0600 with the second register 0x80000000 (its magnitude out of range)', t(0x0600), second=0x8000)
    one('0x0700 with the third register 0x80000000', t(0x0700), third=0x8000)
    one('format 01 0x4600, both operands kind 0: the second register 0xD0000000',
        (0x4600, 0x02F8, 0x02F8), **neg)
    one('0x0600, bit 15, x4 (scale 3), coefficient 0xD000: X 0x60000000, the second 0xD0000000',
        step(addr=0x2F8, coef=0xD000, hw0=0x0600, scale=3), **neg)

    # Part 3: the forms COMP's detector and gain use, each with its inputs' signs changed.
    f = lambda hw0, coef=0, bit15=False, scale=0, kind=0, addr=0x2F8: step(kind, bit15, addr, coef, hw0, scale)
    one('0x0009, x2 (scale 1): the second register (0xD0000000) x V (0.625)', f(0x0009, scale=1), **neg)
    one('0x0009, x2: the second register (0x10000000) x V (0xC800)', f(0x0009, scale=1), c=0xC8000000)
    one('0x0079: the result (0xD0000000) into the second; the second (0x10000000) x V (0.625)', f(0x0079),
        result=0xC000)
    one('0x0079: the result (0x30000000); the second (0xD0000000) x V (0xC800)', f(0x0079), c=0xC8000000, **neg)
    one('0x1470: the result (0xD0000000) + the second (0xD0000000) into the third', f(0x1470), result=0xC000, **neg)
    one('0x1470: the result (0x30000000) + the second (0xD0000000)', f(0x1470), **neg)
    one('0x000A, bit 15, coefficient 0x8000: the third (0x08000000) x -1.0', f(0x000A, 0x8000, True))
    one('0x000A, bit 15, coefficient 0x8000: the third (0xF4000000) x -1.0', f(0x000A, 0x8000, True), **neg)
    one('0x000A, bit 15, coefficient 0x8000: the third (0x80000000) x -1.0', f(0x000A, 0x8000, True), third=0x8000)
    one('0x007A, bit 15, x2, coefficient 0x3000: the result (0xD0000000); the third (0xF4000000)',
        f(0x007A, 0x3000, True, 1), result=0xC000, **neg)
    one('0x007A, bit 15, x2, coefficient 0x3000: the result (0x30000000); the third (0x08000000)',
        f(0x007A, 0x3000, True, 1))
    one('0x007B: the result (0x30000000); the third (0xF4000000) x V (0xC800)', f(0x007B), c=0xC8000000, **neg)
    one('0x007B: the result (0xD0000000); the third (0x08000000) x V (0.625)', f(0x007B), result=0xC000)
    one('0x000C, bit 15, x4 (scale 2), coefficient 0x6000: the result (0xD0000000)', f(0x000C, 0x6000, True, 2),
        result=0xC000)
    one('0x000C, bit 15, x4, coefficient 0x6000: the result (0x30000000)', f(0x000C, 0x6000, True, 2))
    one('0x00F2, bit 15, coefficient 0x0040: minus the result (0x30000000); B (0xFEDCBA99) x 0x0040',
        f(0x00F2, 0x0040, True), b=0xFEDCBA99)
    one('0x00F2, bit 15, coefficient 0x0040: minus the result (0xD0000000); B (0x01234567)',
        f(0x00F2, 0x0040, True), result=0xC000)
    one('0x00F1: minus the result (0x30000000); X (0xA0000000) x V (0.625)', f(0x00F1), x=0xA0000000,
        result=0xC000)
    one('0x00F1: minus the result (0xD0000000); X (0x60000000) x V (0xC800)', f(0x00F1), result=0xC000,
        c=0xC8000000)
    one('0x0100: the second register = X (0xA0000000)', f(0x0100), x=0xA0000000)

    # A store into the ring, loaded into C, C's top half used: the third (0xF4000000) stored at ring 0x050, C
    # loaded from there, then 0x007B (the third x V); right after each other, or a plain step between.
    s = store(0x050, 3)
    for comment, steps in (('one after the other', [s, k(7, 0x050), f(0x007B)]),
                           ('a plain step after the store', [s, plain, k(7, 0x050), f(0x007B)]),
                           ('a plain step after the load', [s, k(7, 0x050), plain, f(0x007B)])):
        observe(f'the third (0xF4000000) stored at ring 0x050, C loaded from it, 0x007B (the third x V): {comment}',
                setup(**neg) + steps)

    # Format 11's jump: 0xC002 with condition 9 (negative) and distance 4, after 0x0100 (the second register = X)
    # one, two or three steps before. The step after it sets the third register to 0x22220000 (it runs anyway);
    # the next sets the second to 0x33330000: kept if no jump.
    for x in (0xA0000000, 0x60000000):
        for gap in (0, 1, 2):
            program = setup(x=x) + [f(0x0100)] + [k(7, word[0x50000000])] * gap + [
                (0xC002, 4 << 4 | 9, 0x0000), step(hw0=0x1060, coef=0x2222, bit15=False),
                step(hw0=0x0060, coef=0x3333, bit15=False), plain, plain]
            observe(f'X {x:#010x}, 0x0100, {gap} C load(s), format 11 0xC002 jumping 4 if negative: the second '
                    f'0x33330000 if no jump', program)
    add('CLEAR 1 0 64')
    new_mark('the end: core 1 put back by the probe')
    return '\n'.join(lines) + '\n'


SESSION52_EFFECTS = [
    ('MFX 22 C.CANCELER', 'mfx 22'), ('MFX 12 COMP', 'mfx 12'), ('MFX 17 RADIO TUNING', 'mfx 17'),
    ('MFX 8 OVERDRIVE', 'mfx 8'), ('MFX 9 FUZZ', 'mfx 9'), ('MFX 7 DISTORTION', 'mfx 7'),
    ('FX 1 FILTER+DRIVE', 'fx 1'), ('MFX 4 FLANGER', 'mfx 4'), ('MFX 5 PHASER', 'mfx 5'),
    ('MFX 16 VINYL SIM', 'mfx 16'), ('MFX 15 NOISE GEN', 'mfx 15'),
]


def session52():
    """The fifty-second session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 31): the
    programs 1.07 leaves on core 1. For each effect in SESSION52_EFFECTS (the ones still off on the model, and
    C.CANCELER, which matches, as a control) the probe chooses it and turns the knobs as in session 50, then reads
    core 1's whole program, its data memory and working RAM, to compare with the emulator's: session 51 found COMP's
    arithmetic as the model has it but a parameter 1.07 writes 2.4 dB apart. Nothing is resampled or written to
    the cores. The results hold 1.07's programs: they stay in out/."""
    lines = ['# WSP probe, session 52 (docs/plans/wsp-probe-session-52.md). Made by scripts/wsp-probe.py session52.',
             '# The CTRL knobs fully right. The probe presses the keys and turns the knobs; nothing is resampled.', '']
    add = lines.append
    ids = {'MFX': 30}
    ids.update({f'FX {n}': 24 + n for n in range(1, 6)})
    ids.update({str(n): n for n in range(1, 13)})

    def tap(key):
        add(f'KEY {ids[key]} 1')
        add('WAIT 100')
        add(f'KEY {ids[key]} 0')
        add('WAIT 100')

    add('WAIT 3000   # FUNC and SUB PAD let go')
    for n, (name, choose) in enumerate(SESSION52_EFFECTS, 1):
        add('')
        add(f'MARK {n}   # {name} chosen, the knobs turned; core 1 read')
        kind, number = choose.split()
        number = int(number)
        if kind == 'fx':
            tap(f'FX {number}')
        else:
            add(f'KEY {ids["MFX"]} 1')
            add('WAIT 100')
            if number > 12:
                add(f'KEY {ids["FX 5"]} 1')
                add('WAIT 100')
            tap(str((number - 1) % 12 + 1))
            if number > 12:
                add(f'KEY {ids["FX 5"]} 0')
                add('WAIT 100')
            add(f'KEY {ids["MFX"]} 0')
            add('WAIT 100')
        for knob in range(3):
            add(f'KNOB {knob} 0')
        add('WAIT 200')
        for knob in range(3):
            add(f'KNOB {knob} 127')
        add('WAIT 1000   # the knobs turned fully right, and the parameters smoothed')
        add('READSTEP 1 0 1536')
        add('READMEM 1 0 0x400')
        add('READMEM 1 0x3000 192')
    add('')
    add(f'MARK {len(SESSION52_EFFECTS) + 1}   # the end')
    return '\n'.join(lines) + '\n'



# Session 53's observer: what it watches in each effect (the ring words 1.07's program stores, as session 52 read
# the programs in those places), with the first word watched again last, to tell a read made within one sample.
SESSION53_EFFECTS = [
    ('MFX 5 PHASER', 'mfx 5', [0x04F, 0x069, 0x06B, 0x063, 0x065, 0x067, 0x058, 0x051, 0x056, 0x053, 0x055, 0x059,
                               0x05A, 0x05B, 0x05D, 0x05F, 0x04F]),
    ('MFX 4 FLANGER', 'mfx 4', [0x0EF, 0x108, 0x0E3, 0x0E5, 0x0E7, 0x0E1, 0x0E2, 0x100, 0x102, 0x0E9, 0x0EB, 0x0F0,
                                0x0ED, 0x0F2, 0x0F6, 0x0F4, 0x0F7, 0x0EF]),
    ('MFX 22 C.CANCELER', 'mfx 22', None),
    ('MFX 16 VINYL SIM', 'mfx 16', [0x205, 0x0C1, 0x0C2, 0x0DB, 0x0DD, 0x0DF, 0x0E0, 0x0E1, 0x0E3, 0x0E7, 0x0EA,
                                    0x0F0, 0x0F3, 0x0F8, 0x0FD, 0x108, 0x0C5, 0x214, 0x205]),
]
SESSION53_END = 1073             # the step 1.07's pass end is at, in each of these effects (session 52)
SESSION53_READS = 30


def sound53():
    """Session 53's tone, as a mono 16-bit 44.1 kHz WAV file: 440 Hz at -12 dBFS (0 dBFS = 32000) for 6 s, with 2 ms
    fades. Our own sound, the same on every run."""
    import math
    rate = 44100
    n = 6 * rate
    fade = int(0.002 * rate)
    out = [32000 * 10 ** (-12 / 20) * math.sin(2 * math.pi * 440 * i / rate) * min(1, i / fade, (n - 1 - i) / fade)
           for i in range(n)]
    data = struct.pack(f'<{n}h', *(round(v) for v in out))
    return (b'RIFF' + struct.pack('<I', 36 + len(data)) + b'WAVEfmt ' +
            struct.pack('<IHHIIHH', 16, 1, 1, rate, rate * 2, 2, 16) + b'data' + struct.pack('<I', len(data)) + data)


def _mfx_keys(add):
    """For sessions with KEYs: tap(key, after) presses and lets go of a key, choose(number) chooses MFX `number` and
    turns the three CTRL knobs fully left, then fully right (as session 50)."""
    ids = {'MFX': 30}
    ids.update({f'FX {n}': 24 + n for n in range(1, 6)})
    ids.update({str(n): n for n in range(1, 13)})

    def tap(key, after=100):
        add(f'KEY {ids[key]} 1')
        add('WAIT 100')
        add(f'KEY {ids[key]} 0')
        add(f'WAIT {after}')

    def choose(number):
        add(f'KEY {ids["MFX"]} 1')
        add('WAIT 100')
        if number > 12:
            add(f'KEY {ids["FX 5"]} 1')
            add('WAIT 100')
        tap(str((number - 1) % 12 + 1))
        if number > 12:
            add(f'KEY {ids["FX 5"]} 0')
            add('WAIT 100')
        add(f'KEY {ids["MFX"]} 0')
        add('WAIT 100')
        for knob in range(3):
            add(f'KNOB {knob} 0')
        add('WAIT 200')
        for knob in range(3):
            add(f'KNOB {knob} 127')
        add('WAIT 1000   # the knobs turned fully right, and the parameters smoothed')

    return tap, choose


# Steps of our own that run after 1.07's program (sessions 53, 54): a pass end, and a plain step after it.
PASS_END = (0xC000, 0x0C00, 0x0000)
PLAIN = (0x0000, 0x02F0, 0x4000)


def _observer(words):
    """Session 53's observer: for each word, a load of it, X x 1.0, three plain steps and a store of the result at
    0x260 up; then a pass end."""
    load = lambda a: (0x0000, 4 << 10 | a, 0x0000)
    x_once = (0x0000, 0x8000 | 1 << 13 | 0x2F0, 0x4000)       # the result = X x 1.0
    store = lambda a: (0x0000, 1 << 10 | a, 0x4000)
    steps = []
    for i, a in enumerate(words):
        steps += [load(a), x_once, PLAIN, PLAIN, PLAIN, store(0x260 + i)]
    return steps + [PASS_END, PLAIN]


def _after_pass_end(add, steps):
    """Writes `steps` where 1.07's pass end is (step SESSION53_END): the steps after it first, its own step last, so
    the program never runs half of them."""
    for k, (hw0, hw1, hw2) in list(enumerate(steps))[1:] + [(0, steps[0])]:
        add(f'STEP 1 {SESSION53_END + k} {hw0:#06x} {hw1:#06x} {hw2:#06x}')


def session53():
    """The fifty-third session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 33): where 1.07's
    PHASER, FLANGER and VINYL SIM part from the model. Each effect in SESSION53_EFFECTS is chosen, in session 52's
    order so that it takes the same place, and the knobs turned fully right as in session 50. Then the probe puts
    an observer of our own where 1.07's pass end was (step SESSION53_END): for each word watched, a load of it, X x
    1.0, three plain steps and a store of the result at 0x260 up; and a pass end after it. 1.07's program runs on
    unchanged before it, so each sample the observer copies the words the program stored that sample, which the
    host reads in one piece (the ring moves under a host read; 0x260 up doesn't). The words are read
    SESSION53_READS times. PHASER and FLANGER run with silence in (their LFO), VINYL SIM while pad A1 plays a
    440 Hz tone (sound53). C.CANCELER is chosen between them only so that VINYL SIM takes the second place. Core 1
    is put back by the probe at the end. The results hold 1.07's working values: they stay in out/."""
    lines = ['# WSP probe, session 53 (docs/plans/wsp-probe-session-53.md). Made by scripts/wsp-probe.py session53.',
             '# The CTRL knobs fully right; pad A1 holds a 440 Hz tone (sound53). The probe presses the keys and',
             "# turns the knobs; the display is the Play page's until the end. Core 1 is put back at the end.", '']
    add = lines.append
    tap, choose = _mfx_keys(add)

    add('WAIT 3000   # FUNC and SUB PAD let go')
    for n, (name, mfx, words) in enumerate(SESSION53_EFFECTS, 1):
        add('')
        number = int(mfx.split()[1])
        if words is None:
            add(f'MARK {n}   # {name} chosen and the knobs turned, so that the next effect takes the second place')
            choose(number)
            continue
        add(f'MARK {n}   # {name} chosen, the knobs turned; the observer at step {SESSION53_END} watches '
            + ' '.join(f'{a:#05x}' for a in words))
        choose(number)
        add(f'READSTEP 1 {SESSION53_END - 2} 4   # the pass end still where session 52 found it')
        _after_pass_end(add, _observer(words))
        add('WAIT 100')
        if 0x205 in words:
            tap('1', 500)              # the tone playing (6 s): the reads made during it
        for _ in range(SESSION53_READS):
            add(f'READMEM 1 0x260 {len(words)}')
    add('')
    add(f'MARK {len(SESSION53_EFFECTS) + 1}   # the end: core 1 put back by the probe')
    return '\n'.join(lines) + '\n'


# Session 54's patches to 1.07's programs: each effect, the words its observer watches, and the steps emptied in
# turn (each stage keeps the ones before). Emptied steps are all-zero steps of our own.
SESSION54_EFFECTS = [
    ('MFX 5 PHASER', 5, [0x04F, 0x058, 0x055, 0x059, 0x04F], [('step 31 emptied', [31]),
                                                             ('steps 56 and 68 emptied too', [56, 68])]),
    ('MFX 4 FLANGER', 4, [0x0EF, 0x100, 0x0E9, 0x0F6, 0x0EF], [('step 386 emptied', [386])]),
    ('MFX 22 C.CANCELER', 22, None, []),
    ('MFX 16 VINYL SIM', 16, [0x0F0, 0x0F1, 0x0F0], [('steps 439 and 440 emptied', [439, 440])]),
]
SESSION54_READS = 10


def session54():
    """The fifty-fourth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 34): what session
    53 left open. (A) Test programs of our own, run after 1.07's program where its pass end was (step
    SESSION53_END), as session 53's observer was: a session with KEYs can't clear core 1 and put it back. Bits 1-0 =
    2 with the second-register input and bit 15 (0x000A, VINYL SIM's step 441 and PHASER's step 30): which third
    register it takes when that was written 1 to 5 steps before, and after format 10 writes to it as VINYL SIM has
    them; bits 1-0 = 2 with the X input (0x0002, FLANGER's step 386): which B; and FLANGER's and PHASER's forms
    around the store that session 53 found holding the phase. (B) Patches to 1.07's programs: PHASER, FLANGER and
    VINYL SIM chosen in session 53's order, each watched by session 53's observer, then steps emptied in turn
    (SESSION54_EFFECTS), to see which step writes the word. No sound in; no pad played. Core 1 is put back by the
    probe at the end. The results of (B) hold 1.07's working values: they stay in out/."""
    lines = ['# WSP probe, session 54 (docs/plans/wsp-probe-session-54.md). Made by scripts/wsp-probe.py session54.',
             '# The CTRL knobs fully right. The probe presses the keys and turns the knobs; the display is the',
             "# Play page's until the end. Core 1 is put back at the end.", '']
    add = lines.append
    tap, choose = _mfx_keys(add)
    mark = [0]

    def new_mark(comment):
        mark[0] += 1
        add('')
        add(f'MARK {mark[0]}   # {comment}')

    def step(kind=0, bit15=True, addr=0x2F0, coef=0x4000, hw0=0x0000, scale=0):
        return (hw0, (0x8000 if bit15 else 0) | scale << 13 | kind << 10 | addr, coef)

    store = lambda addr, f=1: (0x0000, f << 10 | addr, 0x4000)
    plain = PLAIN
    k = lambda kind, addr: step(kind=kind, addr=addr, bit15=False, coef=0)
    third = lambda v: (0x1060, 0x02F0, v)        # the third register = v << 16 (session 41)
    second = lambda v: (0x0060, 0x02F0, v)       # the second register = v << 16
    vinyl = lambda kind=0, addr=0x2F0: (0x000A, 0x8000 | kind << 10 | addr, 0x2800)

    def setup(b=0x2F2):
        # X 0x60000000, the result 0x30000000, the third 0x08000000, the second 0x10000000, C 0x1000C000, R
        # 0x40000000, B from its word.
        return [k(4, 0x2F5), step(coef=0x4000), third(0x0800), second(0x1000), k(7, 0x2F3), k(6, 0x2F1), k(5, b),
                plain, plain]

    def part(comment, program, reads):
        new_mark(comment)
        _after_pass_end(add, program + [PASS_END, plain])
        add('WAIT 50')
        for _ in range(2):
            add(f'READMEM 1 0x260 {reads}')

    add('WAIT 3000   # FUNC and SUB PAD let go')
    new_mark('our words set (4 times) and read back')
    for _ in range(4):
        for a, v in sorted(SESSION46_WORDS.items()):
            add(f'MEM 1 {a:#05x} {v:#010x}')
        add('SPIN 2000')
    for _ in range(2):
        add('READMEM 1 0x2f0 8')

    # (A1) 0x000A, coefficient 0x2800, the third register written 1 to 5 steps before; the result stored at 0x260
    # up after three plain steps; then the second and the third register.
    program = setup()
    for i, (d, v) in enumerate(((1, 0x4000), (2, 0x2000), (3, 0x1000), (4, 0x0400), (5, 0x0200))):
        program += [third(v)] + [plain] * (d - 1) + [vinyl(), plain, plain, plain, store(0x260 + i)]
    program += [store(0x265, 2), store(0x266, 3)]
    part('0x000A (bits 1-0 = 2, the second-register input, bit 15), coefficient 0x2800: the third register written '
         '1, 2, 3, 4, 5 steps before; then the second and the third', program, 7)

    # (A2) VINYL SIM's form: the second register set, format 10 0x9060 code 8 and 0x90E0 code 9 (coefficient 0x7FFF)
    # writing the third, then what comes between, then 0x000A. The result, the third and the second stored.
    for comment, sec, between, product in (
            ('the second negative; two writes to the third between', 0xA000, [third(0xC000), third(0x2000)], vinyl()),
            ('the second negative; nothing between', 0xA000, [], vinyl()),
            ('the second negative; two plain steps between', 0xA000, [plain, plain], vinyl()),
            ('the second positive; two writes to the third between', 0x1000, [third(0xC000), third(0x2000)],
             vinyl()),
            ('the second negative; two writes to the third between; 0x000A loads X', 0xA000,
             [third(0xC000), third(0x2000)], vinyl(4, 0x2F6))):
        program = setup() + [second(sec), plain, (0x9060, 8, 0x7FFF), (0x90E0, 9, 0x7FFF)] + between + [
            product, plain, plain, plain, store(0x260), store(0x261, 3), store(0x262, 2)]
        part('format 10 0x9060 code 8 and 0x90E0 code 9 (0x7FFF), then 0x000A (0x2800): ' + comment, program, 3)

    # (A3) 0x0002 (bits 1-0 = 2, the X input, bit 15, scale x4), coefficient 0x4000: B set 1 to 3 steps before.
    program = setup(b=0x2F1)
    for i, (d, w) in enumerate(((1, 0x2F2), (2, 0x2F6), (3, 0x2F7))):
        program += [k(5, w)] + [plain] * (d - 1) + [(0x0002, 0x8000 | 2 << 13 | 0x2F0, 0x4000), plain, plain, plain,
                                                     store(0x260 + i)]
    part('0x0002 (bits 1-0 = 2, the X input, bit 15, scale x4), coefficient 0x4000: B set 1, 2, 3 steps before',
         program, 3)

    # (A4) FLANGER's form around step 386: X loaded, 0x0160 (the second = the coefficient << 16 + X) setting B, then
    # 0x0002 storing the second at 0x260; then the result, the second and the third.
    for comment, gap in (('as in FLANGER', []), ('a plain step before the store', [plain])):
        program = setup() + [k(4, 0x2F5), (0x0160, 5 << 10 | 0x2F2, 0x0095)] + gap + [
            (0x0002, 0x8000 | 2 << 13 | 2 << 10 | 0x260, 0x4000), plain, plain, plain, store(0x261), store(0x262, 2),
            store(0x263, 3)]
        part('0x0160 then 0x0002 storing the second: ' + comment, program, 4)

    # (A5) PHASER's form around step 31: the third written (0x1060, 0x7FFC, storing the second at 0x263), 0x000A
    # with coefficient 0x4000, and the result stored at once; then again after three plain steps, and the third.
    for comment, addr in (('at address 0, as in PHASER', 0x000), ('at 0x2F0', 0x2F0)):
        program = setup() + [(0x1060, 2 << 10 | 0x263, 0x7FFC), (0x000A, 0x8000 | addr, 0x4000),
                             (0x0000, 1 << 10 | 0x260, 0x0000), plain, plain, plain, store(0x261), store(0x262, 3)]
        part('0x1060 writing the third, then 0x000A (0x4000) ' + comment + ', then the result stored at once',
             program, 4)

    # (B) 1.07's programs, watched by session 53's observer, then steps emptied in turn.
    for name, number, words, patches in SESSION54_EFFECTS:
        if words is None:
            new_mark(f'{name} chosen and the knobs turned, so that the next effect takes the second place')
            choose(number)
            continue
        new_mark(f'{name} chosen, the knobs turned; the observer at step {SESSION53_END} watches '
                 + ' '.join(f'{a:#05x}' for a in words))
        choose(number)
        add(f'READSTEP 1 {SESSION53_END - 2} 4   # the pass end where session 52 found it, or our last steps')
        _after_pass_end(add, _observer(words))
        add('WAIT 100')
        for _ in range(SESSION54_READS):
            add(f'READMEM 1 0x260 {len(words)}')
        for comment, steps in patches:
            new_mark(f'{name}: {comment}')
            for n in steps:
                add(f'STEP 1 {n} 0x0000 0x0000 0x0000')
            add('WAIT 100')
            for _ in range(SESSION54_READS):
                add(f'READMEM 1 0x260 {len(words)}')
    new_mark('the end: core 1 put back by the probe')
    return '\n'.join(lines) + '\n'


# Session 55's observers on VINYL SIM: each mark watches the input word, up to 8 of its words, and the input again,
# with a three-step group a word (session 54: a store takes the product of the step before), so that the pass ends
# at step 1105 at most, as session 54's did (1177 steps didn't fit in a sample).
SESSION55_WATCH = [
    [0x205, 0x0C1, 0x0C2, 0x0DB, 0x0DD, 0x0DF, 0x0E0, 0x0E1, 0x0E3, 0x205],
    [0x205, 0x0E7, 0x0EA, 0x0F0, 0x0F3, 0x0F8, 0x0FD, 0x108, 0x0C5, 0x205],
    [0x205, 0x214, 0x0C5, 0x205],
]
SESSION55_CHECK = [0x205, 0x214, 0x205]       # with session 53's six-step group, as a check of the short one
SESSION55_READS = 30


def _short_observer(words):
    """Session 55's observer: for each word, a load of it, X x 1.0 and a store of the result at 0x260 up; then a
    pass end."""
    steps = []
    for i, a in enumerate(words):
        steps += [(0x0000, 4 << 10 | a, 0x0000), (0x0000, 0x8000 | 1 << 13 | 0x2F0, 0x4000),
                  (0x0000, 1 << 10 | (0x260 + i), 0x0000)]
    return steps + [PASS_END, PLAIN]


def session55():
    """The fifty-fifth session, for the WSP run milestone (docs/plans/wsp-run-milestone.md, step 35): VINYL SIM's
    signal path, where it gives 1.5 dB more on the model than on the chip. Session 53 watched it with an observer
    that made the pass longer than a sample holds (session 54). Here C.CANCELER is chosen first, so that VINYL SIM
    takes the second place as in sessions 52 and 53, and the knobs are turned fully right. Then, for each list in
    SESSION55_WATCH and for SESSION55_CHECK, the probe puts an observer of our own where 1.07's pass end was (step
    SESSION53_END), pad A1 plays a 440 Hz tone (sound53), and the words are read SESSION55_READS times. Each list
    starts and ends with the input word, which the tone changes every sample. Core 1 is put back by the probe at
    the end. The results hold 1.07's working values: they stay in out/."""
    lines = ['# WSP probe, session 55 (docs/plans/wsp-probe-session-55.md). Made by scripts/wsp-probe.py session55.',
             '# The CTRL knobs fully right; pad A1 holds a 440 Hz tone (sound53). The probe presses the keys and',
             "# turns the knobs; the display is the Play page's until the end. Core 1 is put back at the end.", '']
    add = lines.append
    tap, choose = _mfx_keys(add)
    add('WAIT 3000   # FUNC and SUB PAD let go')
    add('')
    add('MARK 1   # MFX 22 C.CANCELER chosen and the knobs turned, so that VINYL SIM takes the second place')
    choose(22)
    add('')
    add('MARK 2   # MFX 16 VINYL SIM chosen and the knobs turned')
    choose(16)
    add(f'READSTEP 1 {SESSION53_END - 2} 4   # the pass end where session 52 found it')
    watches = [(w, _short_observer(w), 'three steps a word') for w in SESSION55_WATCH]
    watches.append((SESSION55_CHECK, _observer(SESSION55_CHECK), "session 53's six steps a word"))
    for n, (words, steps, how) in enumerate(watches, 3):
        assert SESSION53_END + len(steps) <= 1105, len(steps)
        add('')
        add(f'MARK {n}   # the observer ({how}) watches ' + ' '.join(f'{a:#05x}' for a in words)
            + '; the tone plays')
        _after_pass_end(add, steps)
        add('WAIT 100')
        tap('1', 500)
        for _ in range(SESSION55_READS):
            add(f'READMEM 1 0x260 {len(words)}')
        add('WAIT 6000   # the tone ends')
    add('')
    add(f'MARK {len(watches) + 3}   # the end: core 1 put back by the probe')
    return '\n'.join(lines) + '\n'


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    sub = ap.add_subparsers(dest='cmd', required=True)
    a = sub.add_parser('asm', help='text to PROBE.IN')
    a.add_argument('text')
    a.add_argument('-o', default='PROBE.IN')
    s = sub.add_parser('show', help='PROBE.OUT, readable')
    s.add_argument('results')
    g = sub.add_parser('session1', help="the first session's experiments, as text")
    g.add_argument('-o', help='file to write (default: standard output)')
    g.add_argument('--asm', help='also write them as an experiment file here')
    g2 = sub.add_parser('session2', help="the second session's experiments, as text")
    g2.add_argument('-o', help='file to write (default: standard output)')
    g2.add_argument('--asm', help='also write them as an experiment file here')
    g3 = sub.add_parser('session3', help="the third session's experiments, as text")
    g3.add_argument('-o', help='file to write (default: standard output)')
    g3.add_argument('--asm', help='also write them as an experiment file here')
    g4 = sub.add_parser('session4', help="the fourth session's experiments, as text")
    g4.add_argument('-o', help='file to write (default: standard output)')
    g4.add_argument('--asm', help='also write them as an experiment file here')
    g5 = sub.add_parser('session5', help="the fifth session's experiments, as text")
    g5.add_argument('-o', help='file to write (default: standard output)')
    g5.add_argument('--asm', help='also write them as an experiment file here')
    g6 = sub.add_parser('session6', help="the sixth session's experiments, as text")
    g6.add_argument('-o', help='file to write (default: standard output)')
    g6.add_argument('--asm', help='also write them as an experiment file here')
    g7 = sub.add_parser('session7', help="the seventh session's experiments, as text")
    g7.add_argument('-o', help='file to write (default: standard output)')
    g7.add_argument('--asm', help='also write them as an experiment file here')
    g8 = sub.add_parser('session8', help="the eighth session's experiments, as text")
    g8.add_argument('-o', help='file to write (default: standard output)')
    g8.add_argument('--asm', help='also write them as an experiment file here')
    g9 = sub.add_parser('session9', help="the ninth session's experiments, as text")
    g9.add_argument('-o', help='file to write (default: standard output)')
    g9.add_argument('--asm', help='also write them as an experiment file here')
    g10 = sub.add_parser('session10', help="the tenth session's experiments, as text")
    g10.add_argument('-o', help='file to write (default: standard output)')
    g10.add_argument('--asm', help='also write them as an experiment file here')
    g11 = sub.add_parser('session11', help="the eleventh session's experiments, as text")
    g11.add_argument('-o', help='file to write (default: standard output)')
    g11.add_argument('--asm', help='also write them as an experiment file here')
    g12 = sub.add_parser('session12', help="the twelfth session's experiments, as text")
    g12.add_argument('-o', help='file to write (default: standard output)')
    g12.add_argument('--asm', help='also write them as an experiment file here')
    g13 = sub.add_parser('session13', help="the thirteenth session's experiments, as text")
    g13.add_argument('-o', help='file to write (default: standard output)')
    g13.add_argument('--asm', help='also write them as an experiment file here')
    g14 = sub.add_parser('session14', help="the fourteenth session's experiments, as text")
    g14.add_argument('-o', help='file to write (default: standard output)')
    g14.add_argument('--asm', help='also write them as an experiment file here')
    g15 = sub.add_parser('session15', help="the fifteenth session's experiments, as text")
    g15.add_argument('-o', help='file to write (default: standard output)')
    g15.add_argument('--asm', help='also write them as an experiment file here')
    g16 = sub.add_parser('session16', help="the sixteenth session's experiments, as text")
    g16.add_argument('-o', help='file to write (default: standard output)')
    g16.add_argument('--asm', help='also write them as an experiment file here')
    g17 = sub.add_parser('session17', help="the seventeenth session's experiments, as text")
    g17.add_argument('-o', help='file to write (default: standard output)')
    g17.add_argument('--asm', help='also write them as an experiment file here')
    g18 = sub.add_parser('session18', help="the eighteenth session's experiments, as text")
    g18.add_argument('-o', help='file to write (default: standard output)')
    g18.add_argument('--asm', help='also write them as an experiment file here')
    g19 = sub.add_parser('session19', help="the nineteenth session's experiments, as text")
    g19.add_argument('-o', help='file to write (default: standard output)')
    g19.add_argument('--asm', help='also write them as an experiment file here')
    g20 = sub.add_parser('session20', help="the twentieth session's experiments, as text")
    g20.add_argument('-o', help='file to write (default: standard output)')
    g20.add_argument('--asm', help='also write them as an experiment file here')
    g21 = sub.add_parser('session21', help="the twenty-first session's experiments, as text")
    g21.add_argument('-o', help='file to write (default: standard output)')
    g21.add_argument('--asm', help='also write them as an experiment file here')
    g22 = sub.add_parser('session22', help="the twenty-second session's experiments, as text")
    g22.add_argument('-o', help='file to write (default: standard output)')
    g22.add_argument('--asm', help='also write them as an experiment file here')
    g23 = sub.add_parser('session23', help="the twenty-third session's experiments, as text")
    g23.add_argument('-o', help='file to write (default: standard output)')
    g23.add_argument('--asm', help='also write them as an experiment file here')
    g24 = sub.add_parser('session24', help="the twenty-fourth session's experiments, as text")
    g24.add_argument('-o', help='file to write (default: standard output)')
    g24.add_argument('--asm', help='also write them as an experiment file here')
    g25 = sub.add_parser('session25', help="the twenty-fifth session's experiments, as text")
    g25.add_argument('-o', help='file to write (default: standard output)')
    g25.add_argument('--asm', help='also write them as an experiment file here')
    g26 = sub.add_parser('session26', help="the twenty-sixth session's experiments, as text")
    g26.add_argument('-o', help='file to write (default: standard output)')
    g26.add_argument('--asm', help='also write them as an experiment file here')
    g27 = sub.add_parser('session27', help="the twenty-seventh session's experiments, as text")
    g27.add_argument('-o', help='file to write (default: standard output)')
    g27.add_argument('--asm', help='also write them as an experiment file here')
    g28 = sub.add_parser('session28', help="the twenty-eighth session's experiments, as text")
    g28.add_argument('-o', help='file to write (default: standard output)')
    g28.add_argument('--asm', help='also write them as an experiment file here')
    g29 = sub.add_parser('session29', help="the twenty-ninth session's experiments, as text")
    g29.add_argument('-o', help='file to write (default: standard output)')
    g29.add_argument('--asm', help='also write them as an experiment file here')
    g30 = sub.add_parser('session30', help="the thirtieth session's experiments, as text")
    g30.add_argument('-o', help='file to write (default: standard output)')
    g30.add_argument('--asm', help='also write them as an experiment file here')
    g31 = sub.add_parser('session31', help="the thirty-first session's experiments, as text")
    g31.add_argument('-o', help='file to write (default: standard output)')
    g31.add_argument('--asm', help='also write them as an experiment file here')
    g32 = sub.add_parser('session32', help="the thirty-second session's experiments, as text")
    g32.add_argument('-o', help='file to write (default: standard output)')
    g32.add_argument('--asm', help='also write them as an experiment file here')
    g33 = sub.add_parser('session33', help="the thirty-third session's experiments, as text")
    g33.add_argument('-o', help='file to write (default: standard output)')
    g33.add_argument('--asm', help='also write them as an experiment file here')
    g34 = sub.add_parser('session34', help="the thirty-fourth session's experiments, as text")
    g34.add_argument('-o', help='file to write (default: standard output)')
    g34.add_argument('--asm', help='also write them as an experiment file here')
    g35 = sub.add_parser('session35', help="the thirty-fifth session's experiments, as text")
    g35.add_argument('-o', help='file to write (default: standard output)')
    g35.add_argument('--asm', help='also write them as an experiment file here')
    g36 = sub.add_parser('session36', help="the thirty-sixth session's experiments, as text")
    g36.add_argument('-o', help='file to write (default: standard output)')
    g36.add_argument('--asm', help='also write them as an experiment file here')
    g37 = sub.add_parser('session37', help="the thirty-seventh session's experiments, as text")
    g37.add_argument('-o', help='file to write (default: standard output)')
    g37.add_argument('--asm', help='also write them as an experiment file here')
    g38 = sub.add_parser('session38', help="the thirty-eighth session's experiments, as text")
    g38.add_argument('-o', help='file to write (default: standard output)')
    g38.add_argument('--asm', help='also write them as an experiment file here')
    g39 = sub.add_parser('session39', help="the thirty-ninth session's experiments, as text")
    g39.add_argument('-o', help='file to write (default: standard output)')
    g39.add_argument('--asm', help='also write them as an experiment file here')
    g40 = sub.add_parser('session40', help="the fortieth session's experiments, as text")
    g40.add_argument('-o', help='file to write (default: standard output)')
    g40.add_argument('--asm', help='also write them as an experiment file here')
    g41 = sub.add_parser('session41', help="the forty-first session's experiments, as text")
    g41.add_argument('-o', help='file to write (default: standard output)')
    g41.add_argument('--asm', help='also write them as an experiment file here')
    g42 = sub.add_parser('session42', help="the forty-second session's experiments, as text")
    g42.add_argument('-o', help='file to write (default: standard output)')
    g42.add_argument('--asm', help='also write them as an experiment file here')
    g43 = sub.add_parser('session43', help="the forty-third session's experiments, as text")
    g43.add_argument('-o', help='file to write (default: standard output)')
    g43.add_argument('--asm', help='also write them as an experiment file here')
    g44 = sub.add_parser('session44', help="the forty-fourth session's experiments, as text")
    g44.add_argument('-o', help='file to write (default: standard output)')
    g44.add_argument('--asm', help='also write them as an experiment file here')
    g45 = sub.add_parser('session45', help="the forty-fifth session's experiments, as text")
    g45.add_argument('-o', help='file to write (default: standard output)')
    g45.add_argument('--asm', help='also write them as an experiment file here')
    g46 = sub.add_parser('session46', help="the forty-sixth session's experiments, as text")
    g46.add_argument('-o', help='file to write (default: standard output)')
    g46.add_argument('--asm', help='also write them as an experiment file here')
    g48 = sub.add_parser('session48', help="the forty-eighth session's experiments, as text")
    g48.add_argument('-o', help='file to write (default: standard output)')
    g48.add_argument('--asm', help='also write them as an experiment file here')
    s48 = sub.add_parser('sound48', help="session 48's test sound, as a WAV file")
    s48.add_argument('-o', required=True)
    g49 = sub.add_parser('session49', help="the forty-ninth session's experiments, as text")
    g50 = sub.add_parser('session50', help="the fiftieth session's experiments, as text")
    g50.add_argument('-o', help='file to write (default: standard output)')
    g50.add_argument('--asm', help='also write them as an experiment file here')
    g49.add_argument('-o', help='file to write (default: standard output)')
    g49.add_argument('--asm', help='also write them as an experiment file here')
    g51 = sub.add_parser('session51', help="the fifty-first session's experiments, as text")
    g51.add_argument('-o', help='file to write (default: standard output)')
    g51.add_argument('--asm', help='also write them as an experiment file here')
    s51 = sub.add_parser('sound51', help="session 51's staircase, as a WAV file")
    s51.add_argument('-o', required=True)
    g52 = sub.add_parser('session52', help="the fifty-second session's experiments, as text")
    g52.add_argument('-o', help='file to write (default: standard output)')
    g52.add_argument('--asm', help='also write them as an experiment file here')
    g53 = sub.add_parser('session53', help="the fifty-third session's experiments, as text")
    g53.add_argument('-o', help='file to write (default: standard output)')
    g53.add_argument('--asm', help='also write them as an experiment file here')
    s53 = sub.add_parser('sound53', help="session 53's tone, as a WAV file")
    s53.add_argument('-o', required=True)
    g54 = sub.add_parser('session54', help="the fifty-fourth session's experiments, as text")
    g54.add_argument('-o', help='file to write (default: standard output)')
    g54.add_argument('--asm', help='also write them as an experiment file here')
    g55 = sub.add_parser('session55', help="the fifty-fifth session's experiments, as text")
    g55.add_argument('-o', help='file to write (default: standard output)')
    g55.add_argument('--asm', help='also write them as an experiment file here')
    g47 = sub.add_parser('session47', help="the forty-seventh session's experiments, as text")
    g47.add_argument('-o', help='file to write (default: standard output)')
    g47.add_argument('--asm', help='also write them as an experiment file here')
    args = ap.parse_args()
    if args.cmd == 'asm':
        data = assemble(open(args.text).read())
        open(args.o, 'wb').write(data)
        print(f'wrote {args.o}: {(len(data) - 4) // 16} records')
        print(f'results: at most {bound(open(args.text).read())} bytes (the probe keeps up to {OUT_MAX})')
    elif args.cmd == 'show':
        show(open(args.results, 'rb').read())
    elif args.cmd == 'sound48':
        open(args.o, 'wb').write(sound48())
    elif args.cmd == 'sound51':
        open(args.o, 'wb').write(sound51())
    elif args.cmd == 'sound53':
        open(args.o, 'wb').write(sound53())
    else:
        text = {'session1': session1, 'session2': session2, 'session3': session3,
                'session4': session4, 'session5': session5,
                'session6': session6, 'session7': session7,
                'session8': session8, 'session9': session9, 'session10': session10,
                'session11': session11, 'session12': session12, 'session13': session13,
                'session14': session14, 'session15': session15, 'session16': session16,
                'session17': session17, 'session18': session18,
                'session19': session19, 'session20': session20,
                'session21': session21, 'session22': session22,
                'session23': session23, 'session24': session24, 'session25': session25, 'session26': session26, 'session27': session27, 'session28': session28, 'session29': session29, 'session30': session30, 'session31': session31, 'session32': session32, 'session33': session33, 'session34': session34, 'session35': session35, 'session36': session36, 'session37': session37, 'session38': session38, 'session39': session39, 'session40': session40, 'session41': session41, 'session42': session42, 'session43': session43, 'session44': session44, 'session45': session45, 'session46': session46, 'session47': session47, 'session48': session48, 'session49': session49, 'session50': session50, 'session51': session51, 'session52': session52, 'session53': session53, 'session54': session54, 'session55': session55}[args.cmd]()
        if args.o:
            open(args.o, 'w').write(text)
        else:
            sys.stdout.write(text)
        if args.asm:
            open(args.asm, 'wb').write(assemble(text))
        if bound(text) > OUT_MAX:
            raise SystemExit(f'results may reach {bound(text)} bytes: the probe keeps up to {OUT_MAX}')


if __name__ == '__main__':
    main()
