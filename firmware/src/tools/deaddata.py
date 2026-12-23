#!/usr/bin/env python3
"""Read-only data that only reclaimed code pointed to.

In the data part of the stock image (0x0C0F5000 and up): every address some 32-bit word points to starts an
"object" that runs to the next address anything points to. An object is listed when every pointer to it sat in an
area that link.ld has taken (so nothing in a built image points to it any more). Adjacent hits are merged.
Candidates only: data can also be reached by an offset from an earlier object, so each block needs its neighbours
read (what indexes the object before it, and how far) before it is used.

usage: python3 src/tools/deaddata.py official/sp404sx_up.bin build/link.ld
"""
import re,struct,sys,bisect


def load(path):
    """An unpacked image, or an update file (unpacked with sp404fw.py from this folder)."""
    data = open(path, 'rb').read()
    if data[4:8] == b'\x00\x0b\x8f\xf4':
        import os
        sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
        import sp404fw
        data = sp404fw.unpack(data)[0]
    return data


if len(sys.argv) != 3:
    sys.exit(__doc__)
S=load(sys.argv[1]); ld=open(sys.argv[2]).read()
BASE=0x0C080000; N=len(S); CODE_END=0x0C0F5000; END=BASE+N
ours=[(int(m.group(3),16),int(m.group(3),16)+int(m.group(4),0),m.group(1)) for m in re.finditer(r'^\s*(\w+)\s*\((\w+)\)\s*:\s*ORIGIN\s*=\s*(0x[0-9A-Fa-f]+),\s*LENGTH\s*=\s*(0x[0-9A-Fa-f]+|\d+)',ld,re.M) if m.group(1)!='chopram']
def in_ours(a): return any(lo<=a<hi for lo,hi,_ in ours)
live=set(); deadsrc={}
for i in range(0,N-3,2):
    a=BASE+i
    v=struct.unpack_from('>I',S,i)[0]
    if CODE_END<=v<END:
        if in_ours(a): deadsrc.setdefault(v,[]).append(a)
        else: live.add(v)
alltg=sorted(live|set(deadsrc))
runs=[]
for t in sorted(deadsrc):
    if t in live or in_ours(t): continue
    k=bisect.bisect_right(alltg,t)
    nxt=alltg[k] if k<len(alltg) else END
    # stop at the next address a live pointer hits; merge following dead-only objects
    runs.append((t,nxt))
m=[]
for s,e in runs:
    if m and m[-1][1]==s: m[-1][1]=e
    else: m.append([s,e])
tot=0
for s,e in m:
    if e-s>=24:
        tot+=e-s
        txt=S[s-BASE:min(e,s+48)-BASE]
        print(f'0x{s:08X}..0x{e:08X} {e-s:5d} B  {txt!r}')
print('total',tot)
