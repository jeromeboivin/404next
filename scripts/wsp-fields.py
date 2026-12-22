#!/usr/bin/env python3
"""Counts the step fields a WSP program uses (docs/plans/wsp-run-milestone.md, step 1), by what the probe learnt of
each field (docs/hardware/wsp.md). Prints counts only, never steps, so the output holds none of Roland's code.

    python3 scripts/wsp-fields.py out/wsp-run/core1-program.txt

The input is a program as `wsp-probe.py show` prints a READSTEP, or as tests/wsp_run.rs saves one: `n: hw0 hw1 hw2`.
Steps that are all zero are left out; so is everything after the first pass end (format 11, kind 3, at 0x3F1).
"""

import re
import sys
from collections import Counter

FORMATS = {0: '00 multiply', 1: '01 two operands', 2: '10 conditional write', 3: '11 write and jump'}
INPUT = {0: 'X', 1: 'K', 2: 'second register', 3: 'result'}             # bits 3-2
WRITE = {0: '0', 1: 'left alone', 2: 'third register', 3: 'X', 4: 'coef << 8', 5: 'coef << 12', 6: 'coef << 16',
         7: 'result'}                                                      # bits 6-4
KIND = {0: 'none', 1: 'store result', 2: 'store second', 3: 'store third', 4: 'load X', 5: '5 ?', 6: '6 ?',
        7: '7 ?'}
SCALE = {0: 'x1', 1: 'x2', 2: 'x4', 3: 'x16'}


def area(a):
    if a < 0x200:
        return 'ring 0x000-0x1FF'
    if a < 0x380:
        return 'banks 0x200-0x37F'
    if a < 0x3C0:
        return '16-bit 0x380-0x3BF'
    if a < 0x3E0:
        return 'constants 0x3C0-0x3DF'
    return 'zero 0x3E0-0x3FF'


def read(path):
    steps = []
    for line in open(path):
        m = re.match(r'\s*(\d+): (\w{4}) (\w{4}) (\w{4})', line)
        if m:
            steps.append((int(m.group(1)), *(int(x, 16) for x in m.groups()[1:])))
    return steps


def main():
    steps = read(sys.argv[1])
    used = []
    for n, a, b, c in steps:
        if a >> 14 == 3 and (b >> 10) & 7 == 3 and b & 0x3FF == 0x3F1:
            end = n
            break
        if a or b or c:
            used.append((n, a, b, c))
    else:
        end = None
    print(f'{len(used)} steps used before the pass end (step {end})')
    count = {k: Counter() for k in ('format', 'input', 'low bits', 'write', 'bits 13/12/11/10/9/8/7', 'bit 15', 'scale',
                                    'kind', 'area', 'coefficient', 'format 01 second operand',
                                    'format 10/11 condition', 'format 11 jump distance')}
    for n, a, b, c in used:
        f = a >> 14
        count['format'][FORMATS[f]] += 1
        count['input'][f'{FORMATS[f][:2]}: {INPUT[a >> 2 & 3]}'] += 1
        if a & 3:
            count['low bits'][f'{FORMATS[f][:2]}: bits 1-0 = {a & 3}'] += 1
        count['write'][f'{FORMATS[f][:2]}: {WRITE[a >> 4 & 7]}'] += 1
        for bit in (13, 12, 11, 10, 9, 8, 7):
            if a >> bit & 1:
                count['bits 13/12/11/10/9/8/7'][f'{FORMATS[f][:2]}: bit {bit}'] += 1
        if f != 2:
            count['bit 15'][f'{FORMATS[f][:2]}: {"set" if b >> 15 else "clear"}'] += 1
            count['scale'][SCALE[b >> 13 & 3]] += 1
            count['kind'][f'{FORMATS[f][:2]}: {KIND[b >> 10 & 7]}'] += 1
            if f in (0, 1):
                count['area'][f'{KIND[b >> 10 & 7]}: {area(b & 0x3FF)}'] += 1
        if f == 1:
            count['format 01 second operand'][f'{KIND[c >> 10 & 7]}, {area(c & 0x3FF)}, top bits {c >> 13}'] += 1
        else:
            count['coefficient'][f'{FORMATS[f][:2]}: {"0" if c == 0 else "non-zero"}'] += 1
        if f in (2, 3):
            count['format 10/11 condition'][f'{FORMATS[f][:2]}: code {b & 0xF:X}'] += 1
        if f == 3:
            count['format 11 jump distance'][f'{(b & 0x3FF) >> 4}'] += 1
    for name, c in count.items():
        print(f'\n{name}:')
        for k, v in sorted(c.items(), key=lambda kv: -kv[1]):
            print(f'  {v:5}  {k}')


if __name__ == '__main__':
    main()
