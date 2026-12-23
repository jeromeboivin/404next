#!/usr/bin/env python3
"""Roland code that nothing references any more, found transitively on a BUILT image.

deadcode.py looks for functions with no reference at all in the stock image. This one starts from a built
sp404sx_up.bin: the areas in link.ld hold our code now, so a Roland function whose only callers / pointers sat in
those areas has no reference left, and what only *it* referenced follows (repeat until nothing changes).
References counted: bsr / bra / bt / bf, every 32-bit word in the image that points into the function (any even
offset), pc-relative loads and mova into it from outside, falling into it from the code before, and the C library
part's position-independent calls (`mov.l off,rN; bsrf rN` and `mova; add r0,rN`).
A hit is a candidate by the same standard as build.py's checks, not a proof: each one still needs its entry
(EXTRA / HELPER_BLOCKS / POOL_HOLES) and the checks that come with it.

usage: python3 src/tools/deadclosure.py out/sp404sx_up.bin build/link.ld [-v]     (-v: who referenced what)
"""
import re, struct, sys, bisect


def load(path):
    """An unpacked image, or an update file (unpacked with sp404fw.py from this folder)."""
    data = open(path, 'rb').read()
    if data[4:8] == b'\x00\x0b\x8f\xf4':
        import os
        sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
        import sp404fw
        data = sp404fw.unpack(data)[0]
    return data


if len(sys.argv) < 3:
    sys.exit(__doc__)
P = load(sys.argv[1]); ld = open(sys.argv[2]).read()
VERBOSE = '-v' in sys.argv
BASE = 0x0C080000; N = len(P); CODE_END = 0x0C0F5000


def h(i): return (P[i] << 8) | P[i + 1]


ours = []
for m in re.finditer(r'^\s*(\w+)\s*\((\w+)\)\s*:\s*ORIGIN\s*=\s*(0x[0-9A-Fa-f]+),\s*LENGTH\s*=\s*(0x[0-9A-Fa-f]+|\d+)', ld, re.M):
    if m.group(1) != 'chopram':
        ours.append((int(m.group(3), 16), int(m.group(3), 16) + int(m.group(4), 0), m.group(1)))
ours.sort()


def in_ours(a): return any(lo <= a < hi for lo, hi, _ in ours)


pools = set()
br = []    # (src, tgt, is_call)
lds = []   # (src, tgt)
movas = 0
i = 0x800
while i < CODE_END - BASE:                    # one ascending pass: pc-relative loads only reach forward, so a word
    a = BASE + i; op = h(i)                   # is known to be pool data before the pass gets to it
    if a in pools or in_ours(a): i += 2; continue
    hi4 = op >> 12
    if hi4 == 0xD:
        t = (a & ~3) + 4 + (op & 0xFF) * 4; pools.update((t, t + 2)); lds.append((a, t))
    elif hi4 == 0x9:
        t = a + 4 + (op & 0xFF) * 2; pools.add(t); lds.append((a, t))
    elif op >> 8 == 0xC7:
        t = (a & ~3) + 4 + (op & 0xFF) * 4; lds.append((a, t)); movas += 1
    elif hi4 in (0xA, 0xB):
        d = op & 0xFFF; d -= 0x1000 if d & 0x800 else 0; br.append((a, a + 4 + 2 * d, hi4 == 0xB))
    elif op >> 8 in (0x89, 0x8B, 0x8D, 0x8F):
        d = op & 0xFF; d -= 0x100 if d & 0x80 else 0; br.append((a, a + 4 + 2 * d, False))
    elif (hi4 == 0 and (op & 0xF) in (0, 1) and (op & 0x0FF0)) or (op & 0xF00F) in (0x3001, 0x3009):
        i += 2                                # SH-2A 32-bit instruction: skip its second word
    i += 2
# position-independent calls (the C library part of the image): `mov.l off,rN ... bsrf/braf rN` -> bsrf + 4 + off,
# and `mov.l off,rN; mova L,r0; add r0,rN` -> L + off
loadmap = {a: t for a, t in lds}
pic = 0
for a, t in lds:
    op = h(a - BASE)
    if op >> 12 != 0xD: continue
    rn = (op >> 8) & 0xF
    v = struct.unpack_from('>i', P, t - BASE)[0]
    if not -0x40000 < v < 0x40000: continue
    b = a + 2; base_mova = None
    for _ in range(10):
        o = h(b - BASE)
        if b in pools: break
        if (o & 0xF0FF) in (0x0003, 0x0023) and ((o >> 8) & 0xF) == rn:      # bsrf / braf rN
            tgt = b + 4 + v
            if BASE + 0x800 <= tgt < CODE_END and tgt % 2 == 0: br.append((b, tgt, True)); pic += 1
            break
        if o >> 8 == 0xC7: base_mova = (b & ~3) + 4 + (o & 0xFF) * 4
        if (o & 0xF0FF) == 0x300C and ((o >> 8) & 0xF) == rn and base_mova is not None:   # add r0,rN
            tgt = base_mova + v
            if BASE + 0x800 <= tgt < BASE + N and tgt % 2 == 0: br.append((b, tgt, True)); pic += 1
            break
        if (o >> 12) in (0xE, 0xD, 0x9) and ((o >> 8) & 0xF) == rn: break    # register overwritten
        b += 2
ptr = []   # (src, value): any even offset in the whole image
for i in range(0, N - 3, 2):
    v = struct.unpack_from('>I', P, i)[0]
    if BASE + 0x800 <= v < CODE_END: ptr.append((BASE + i, v))
starts = set()
i = 0x800
while i < CODE_END - BASE:
    a = BASE + i; op = h(i)
    if a not in pools and (op == 0x4F22 or (op & 0xF0FF) == 0x2F06 and (op >> 4 & 0xF) >= 8):
        prev = h(i - 2); prev2 = h(i - 4)
        if prev in (0x0009, 0x006B, 0x000B) or prev2 in (0x000B, 0x006B) or (a - 2) in pools:
            starts.add(a)
            while (h(i) & 0xF0FF) == 0x2F06 or h(i) in (0x4F22, 0x4F12, 0x4F02, 0x4F13): i += 2
            continue
    i += 2
for s, t, call in br:
    if call and BASE + 0x800 <= t < CODE_END: starts.add(t)
for s, v in ptr:
    if v % 2 == 0 and s % 4 == 0: starts.add(v)
bounds = sorted(set(x for x in starts if not in_ours(x)) | {lo for lo, hi, _ in ours} | {hi for lo, hi, _ in ours} | {CODE_END})
funcs = [(bounds[k], bounds[k + 1]) for k in range(len(bounds) - 1)
         if not in_ours(bounds[k]) and BASE + 0x800 <= bounds[k] < CODE_END]
fs = [f[0] for f in funcs]


def fidx(a):
    k = bisect.bisect_right(fs, a) - 1
    if k >= 0 and funcs[k][0] <= a < funcs[k][1]: return k
    return None


refs = [set() for _ in funcs]
for s, t, _ in br:
    k = fidx(t)
    if k is not None and not funcs[k][0] <= s < funcs[k][1]: refs[k].add(('b', s))
for s, t in lds:
    k = fidx(t)
    if k is not None and not funcs[k][0] <= s < funcs[k][1]: refs[k].add(('l', s))
for s, v in ptr:
    k = fidx(v)
    if k is not None and not funcs[k][0] <= s < funcs[k][1]: refs[k].add(('p', s))


def end_delay(op): return op in (0x000B, 0x002B) or op >> 12 == 0xA or (op & 0xF0FF) in (0x402B, 0x0023)
def end_nodelay(op): return op == 0x006B or (op & 0xF0FF) == 0x007B


for k, (s, e) in enumerate(funcs):          # a function the code before it can fall into counts as referenced
    if k == 0 or funcs[k - 1][1] != s: continue
    p2 = h(s - BASE - 4); p1 = h(s - BASE - 2)
    if not (end_delay(p2) and (s - 4) not in pools or end_nodelay(p1) and (s - 2) not in pools or (s - 2) in pools):
        refs[k].add(('f', s - 2))
dead = set()
changed = True
while changed:
    changed = False
    for k, (s, e) in enumerate(funcs):
        if k in dead: continue
        if all((fidx(src) in dead) for kind, src in refs[k]):
            dead.add(k); changed = True
runs = []
for k in sorted(dead):
    s, e = funcs[k]
    if runs and runs[-1][1] == s: runs[-1][1] = e
    else: runs.append([s, e])
tot = 0; n = 0
for s, e in runs:
    if e - s >= 16:
        tot += e - s; n += 1
        adj = [nm for lo, hi, nm in ours if hi == s or lo == e]
        zero = all(b == 0 for b in P[s - BASE:e - BASE])
        print(f'0x{s:08X}..0x{e:08X} {e - s:5d} B  next to: {",".join(adj) or "-"}{"  (all zero bytes)" if zero else ""}')
        if VERBOSE:
            for k in sorted(dead):
                fs_, fe_ = funcs[k]
                if s <= fs_ < e:
                    print(f'      fn 0x{fs_:08X} {fe_ - fs_:5d} B refs from: ' + ' '.join(f'{kd}:{src:08X}' for kd, src in sorted(refs[k], key=lambda x: x[1])[:8]))
print('mova count', movas, 'pc-relative call/address references', pic); print('total', tot, 'B in', n, 'runs;', len(funcs), 'functions scanned')
