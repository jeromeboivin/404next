#!/usr/bin/env python3
"""Filter+Drive's behaviour on the WSP core model, as plots and sounds (docs/plans/wsp-run-milestone.md, step 5).

    python3 scripts/wsp-response.py official/sp404sx_sys_v107/sp404sx_up.bin

Runs `four0four-next-emu wsp-run` (build it first: cargo build --release -p four0four-next-emu) for each setting and
writes, in out/wsp-run/response/ (git-ignored: the sounds and curves come from 1.07's program):

    cutoff.svg, resonance.svg   the frequency response (an impulse minus a run with silence) as CTRL 1 or CTRL 2 turns
    drive.svg                   the spectrum of a 200 Hz sine at half scale as CTRL 3 turns, the filter open
    sweep-<knobs>.wav           a sine sweep, 20 Hz to 20 kHz over three seconds, through each setting plotted
    drive-<knobs>.wav           a 110 Hz sine, two seconds, through each drive setting

Python 3.8 or newer, no packages.
"""

import argparse
import cmath
import math
import os
import struct
import subprocess
import sys

RATE = 44100
N = 16384                                     # the response's length, in samples
CUTOFF = ['0,0,0', '256,0,0', '512,0,0', '768,0,0', '1023,0,0']
RESONANCE = ['512,0,0', '512,256,0', '512,512,0', '512,768,0', '512,1023,0']
DRIVE = ['1023,0,0', '1023,0,512', '1023,0,768', '1023,0,1023']
COLOURS = ['#1f5fbf', '#2a9d8f', '#e9a03b', '#d1495b', '#6a4c93']


def run(emu, update, out, knobs, signal, samples, level=0.5, wav=None):
    """The left output, as fractions of full scale, of `signal` through the effect at `knobs`."""
    raw = os.path.join(out, 'run.raw')
    cmd = [emu, 'wsp-run', update, '--knobs', knobs, '--signal', signal, '--level', str(level),
           '--samples', str(samples), '--tap', '0x214,0x216', '--raw', raw]
    if wav:
        cmd += ['--out', wav]
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode:
        sys.exit(f'wsp-run failed for {knobs} {signal}:\n{r.stderr}')
    data = open(raw, 'rb').read()
    os.remove(raw)
    return [v / 2147483648 for v in struct.unpack(f'<{len(data) // 4}i', data)[0::2]]


def fft(x):
    """The discrete Fourier transform of `x` (its length a power of two)."""
    n = len(x)
    a = [complex(v) for v in x]
    j = 0
    for i in range(1, n):
        bit = n >> 1
        while j & bit:
            j ^= bit
            bit >>= 1
        j |= bit
        if i < j:
            a[i], a[j] = a[j], a[i]
    size = 2
    while size <= n:
        w = cmath.exp(-2j * math.pi / size)
        for start in range(0, n, size):
            wk = 1
            for k in range(size // 2):
                u, v = a[start + k], a[start + k + size // 2] * wk
                a[start + k], a[start + k + size // 2] = u + v, u - v
                wk *= w
        size *= 2
    return a


def db(v):
    return 20 * math.log10(max(v, 1e-9))


def response(emu, update, out, knobs):
    """The magnitude response at `knobs`, in dB, by FFT bin up to half the rate."""
    level = 0.05                                  # small, so drive's clipper stays out of it
    imp = run(emu, update, out, knobs, 'impulse', N, level)
    sil = run(emu, update, out, knobs, 'silence', N, level)
    h = fft([(a - b) / level for a, b in zip(imp, sil)])
    return [db(abs(v)) for v in h[:N // 2]]


def spectrum(emu, update, out, knobs):
    """The spectrum of a 200 Hz sine at half scale through `knobs`, in dB below its peak."""
    y = run(emu, update, out, knobs, 'sine:200', N, 0.5)
    w = [v * (0.5 - 0.5 * math.cos(2 * math.pi * i / (N - 1))) for i, v in enumerate(y)]
    m = [abs(v) for v in fft(w)[:N // 2]]
    top = max(m)
    return [db(v / top) for v in m]


def plot(path, title, curves, ylo, yhi, ylabel):
    """A log-frequency plot, 20 Hz to 20 kHz, of `curves` ((label, dB by FFT bin)), as an SVG file."""
    w, h, l, r, t, b = 760, 440, 64, 170, 40, 48
    pw, ph = w - l - r, h - t - b
    x = lambda f: l + pw * math.log10(f / 20) / 3
    y = lambda v: t + ph * (yhi - min(max(v, ylo), yhi)) / (yhi - ylo)
    s = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" font-family="sans-serif" font-size="12">',
         f'<rect width="{w}" height="{h}" fill="white"/>',
         f'<text x="{l}" y="24" font-size="15" font-weight="bold">{title}</text>']
    for f in (20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000):
        s.append(f'<line x1="{x(f):.1f}" y1="{t}" x2="{x(f):.1f}" y2="{t + ph}" stroke="#ddd"/>')
        label = f'{f // 1000}k' if f >= 1000 else str(f)
        s.append(f'<text x="{x(f):.1f}" y="{t + ph + 16}" text-anchor="middle">{label}</text>')
    for v in range(ylo, yhi + 1, 10):
        s.append(f'<line x1="{l}" y1="{y(v):.1f}" x2="{l + pw}" y2="{y(v):.1f}" stroke="{"#999" if v == 0 else "#ddd"}"/>')
        s.append(f'<text x="{l - 6}" y="{y(v) + 4:.1f}" text-anchor="end">{v}</text>')
    s.append(f'<text x="{l + pw / 2}" y="{h - 8}" text-anchor="middle">Hz</text>')
    s.append(f'<text x="16" y="{t + ph / 2}" text-anchor="middle" transform="rotate(-90 16 {t + ph / 2})">{ylabel}</text>')
    for i, (label, values) in enumerate(curves):
        pts = []
        for k in range(1, len(values)):
            f = k * RATE / N
            if 20 <= f <= 20000:
                pts.append(f'{x(f):.1f},{y(values[k]):.1f}')
        c = COLOURS[i % len(COLOURS)]
        s.append(f'<polyline fill="none" stroke="{c}" stroke-width="1.6" points="{" ".join(pts)}"/>')
        ly = t + 10 + 20 * i
        s.append(f'<line x1="{l + pw + 14}" y1="{ly}" x2="{l + pw + 38}" y2="{ly}" stroke="{c}" stroke-width="3"/>')
        s.append(f'<text x="{l + pw + 44}" y="{ly + 4}">{label}</text>')
    s.append('</svg>')
    open(path, 'w').write('\n'.join(s) + '\n')
    print(f'wrote {path}')


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('update', help='the update file the emulator boots (1.07)')
    ap.add_argument('--emu', default='target/release/four0four-next-emu')
    ap.add_argument('--out', default='out/wsp-run/response')
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)
    go = lambda *args, **kw: run(a.emu, a.update, a.out, *args, **kw)

    curves = [(f'CTRL 1 = {k.split(",")[0]}', response(a.emu, a.update, a.out, k)) for k in CUTOFF]
    plot(os.path.join(a.out, 'cutoff.svg'), 'Filter+Drive on the model: cutoff (resonance, drive 0)',
         curves, -80, 40, 'dB')
    curves = [(f'CTRL 2 = {k.split(",")[1]}', response(a.emu, a.update, a.out, k)) for k in RESONANCE]
    plot(os.path.join(a.out, 'resonance.svg'), 'Filter+Drive on the model: resonance (cutoff 512, drive 0)',
         curves, -80, 40, 'dB')
    curves = [(f'CTRL 3 = {k.split(",")[2]}', spectrum(a.emu, a.update, a.out, k)) for k in DRIVE]
    plot(os.path.join(a.out, 'drive.svg'), 'Filter+Drive on the model: a 200 Hz sine through drive (filter open)',
         curves, -120, 0, 'dB below the peak')

    for k in dict.fromkeys(CUTOFF + RESONANCE):
        wav = os.path.join(a.out, f'sweep-{k}.wav')
        go(k, 'sweep:20:20000', 3 * RATE, 0.25, wav)
        print(f'wrote {wav}')
    for k in DRIVE:
        wav = os.path.join(a.out, f'drive-{k}.wav')
        go(k, 'sine:110', 2 * RATE, 0.5, wav)
        print(f'wrote {wav}')


if __name__ == '__main__':
    main()
