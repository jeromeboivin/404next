#!/usr/bin/env python3
"""Compares two sets of resampled pads, the unit's (the chip) and the emulator's (the core model), for WSP probe
session 48 (docs/plans/wsp-probe-session-48.md).

    python3 scripts/compare-resamples.py <chip-folder> <emulator-folder> [--pads A2,A3,...]

Each folder holds the pads as 16-bit WAV files named after the pad (A2.WAV, ...), as
`four0four-next-emu pads <card> export A2 A2.WAV` writes them, or as the session 48 test writes them
(WSP_PROBE_PADS). For each pad: the two are aligned (the lag that best matches their envelopes, then their
samples), then it prints their levels, how far apart they are (the residual's level against the chip's, with no
gain and with the best gain), and the level of each part of the test sound (scripts/wsp-probe.py sound48) on each:
the click, the sweep in ten bands (50 Hz to 15 kHz, as the sweep passes them), the tone, the noise and the tail.
A residual of -60 dB or lower is a match to the last bits; -20 dB is clearly the same effect, not the same sound.

Python 3.8 or newer, no packages.
"""

import argparse
import math
import os
import struct
import sys
from array import array

RATE = 44100
# The parts of sound48, in seconds from the pad's start: name, from, to.
SWEEP = (0.25, 1.25, 50.0, 15000.0)
PARTS = ([('click', 0.0, 0.05)] +
         [(f'sweep {round(SWEEP[2] * (SWEEP[3] / SWEEP[2]) ** (i / 10))}-'
           f'{round(SWEEP[2] * (SWEEP[3] / SWEEP[2]) ** ((i + 1) / 10))} Hz',
           SWEEP[0] + i * (SWEEP[1] - SWEEP[0]) / 10, SWEEP[0] + (i + 1) * (SWEEP[1] - SWEEP[0]) / 10)
          for i in range(10)] +
         [('tone 440 Hz', 1.5, 2.0), ('noise', 2.25, 2.5), ('tail 3-6 s', 3.0, 6.0)])


def read_wav(path):
    """(channels, [samples of each channel]) of a 16-bit PCM WAV file (a pad's file too: any chunks)."""
    data = open(path, 'rb').read()
    if data[:4] != b'RIFF' or data[8:12] != b'WAVE':
        raise SystemExit(f'{path}: not a WAV file')
    i, fmt, pcm = 12, None, None
    while i + 8 <= len(data):
        cid, size = data[i:i + 4], struct.unpack('<I', data[i + 4:i + 8])[0]
        body = data[i + 8:i + 8 + size]
        if cid == b'fmt ':
            fmt = struct.unpack('<HHIIHH', body[:16])
        elif cid == b'data':
            pcm = body
        i += 8 + size + (size & 1)
    if not fmt or pcm is None or fmt[0] != 1 or fmt[5] != 16:
        raise SystemExit(f'{path}: not 16-bit PCM')
    channels = fmt[1]
    s = array('h')
    s.frombytes(pcm[:len(pcm) // 2 * 2])
    if sys.byteorder == 'big':
        s.byteswap()
    return channels, [s[c::channels] for c in range(channels)]


def envelope(x, block):
    return [sum(abs(v) for v in x[i:i + block]) for i in range(0, len(x) - block + 1, block)]


def best_lag(a, b, around, span):
    """The lag (b shifted by it best matches a) within around +- span, by the products' sum."""
    best, at = None, around
    n = len(a)
    for lag in range(around - span, around + span + 1):
        lo, hi = max(0, lag), min(n, len(b) + lag)
        if hi - lo < n // 4:
            continue
        s = 0
        for i in range(lo, hi):
            s += a[i] * b[i - lag]
        if best is None or s > best:
            best, at = s, lag
    return at


def align(chip, emu):
    """The lag of the emulator's sound against the chip's, in frames: from their onsets (the recordings start at
    different times before the sound), then on envelopes, then exact."""
    block = 64
    onset = start(chip) - start(emu)
    ea, eb = envelope(chip, block), envelope(emu, block)
    coarse = best_lag(ea, eb, round(onset / block), 8) * block
    # Exact, on the loudest second of the chip's sound.
    loud = max(range(0, max(1, len(chip) - RATE), RATE // 4), key=lambda i: sum(abs(v) for v in chip[i:i + RATE:8]))
    a = chip[loud:loud + RATE]
    best, at = None, coarse
    for lag in range(coarse - block, coarse + block + 1):
        s = 0
        for i in range(len(a)):
            j = loud + i - lag
            if 0 <= j < len(emu):
                s += a[i] * emu[j]
        if best is None or s > best:
            best, at = s, lag
    return at


def db(power):
    return 10 * math.log10(power) if power > 0 else -math.inf


def level(x):
    return db(sum(v * v for v in x) / max(1, len(x)) / 32768 ** 2)


def compare(chip, emu, lag):
    """(residual dB with gain 1, best gain, residual dB with it) over the chip's frames."""
    n = len(chip)
    shifted = [emu[i - lag] if 0 <= i - lag < len(emu) else 0 for i in range(n)]
    cc = sum(v * v for v in chip)
    ce = sum(a * b for a, b in zip(chip, shifted))
    ee = sum(v * v for v in shifted)
    if cc == 0:
        return math.inf if ee else -math.inf, 1.0, -math.inf, shifted
    r1 = sum((a - b) ** 2 for a, b in zip(chip, shifted))
    g = ce / ee if ee else 1.0
    rg = sum((a - g * b) ** 2 for a, b in zip(chip, shifted))
    return db(r1 / cc), g, db(rg / cc), shifted


def start(x):
    """The first frame of the sound: the sweep's start (the first frame above -20 dB) less 0.25 s. 1.07 fades a
    pad's first 128 frames in, so the click at 0 doesn't come through; and an echo of an earlier sound, left in the
    delay memory, can come before it, quieter."""
    for i, v in enumerate(x):
        if abs(v) > 3277:
            return max(0, i - int(SWEEP[0] * RATE))
    return 0


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('chip')
    ap.add_argument('emulator')
    ap.add_argument('--pads', help="pads to compare, as A2,A3 (default: every pad's file in the chip's folder)")
    a = ap.parse_args()
    found = sorted((f[:-4] for f in os.listdir(a.chip) if f.endswith('.WAV')), key=lambda p: (p[0], int(p[1:])))
    for pad in a.pads.split(',') if a.pads else found:
        paths = [os.path.join(d, f'{pad}.WAV') for d in (a.chip, a.emulator)]
        missing = [p for p in paths if not os.path.exists(p)]
        if missing:
            print(f'{pad}: missing {", ".join(missing)}\n')
            continue
        (cc, chip), (ce, emu) = read_wav(paths[0]), read_wav(paths[1])
        print(f'## {pad}: chip {len(chip[0])} frames, {cc} channels; emulator {len(emu[0])} frames, {ce} channels')
        for c in range(min(cc, ce)):
            x, y = chip[c], emu[c]
            lag = align(x, y)
            r1, g, rg, shifted = compare(x, y, lag)
            t0 = start(x)
            print(f'channel {c}: lag {lag:+d} frames; level chip {level(x):.1f} dB, emulator {level(y):.1f} dB; '
                  f'residual {r1:.1f} dB, with gain {g:.3f} {rg:.1f} dB; the sound starts at frame {t0}')
            row = []
            for name, f, t in PARTS:
                lo, hi = t0 + int(f * RATE), t0 + int(t * RATE)
                lc, le = level(x[lo:hi]), level(shifted[lo:hi])
                row.append(f'  {name:<20} chip {lc:7.1f}  emulator {le:7.1f}  difference {le - lc:+6.1f} dB')
            print('\n'.join(row))
        print()


if __name__ == '__main__':
    main()
