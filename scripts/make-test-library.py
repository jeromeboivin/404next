#!/usr/bin/env python3
"""Writes a sample browser test library: python3 scripts/make-test-library.py <card folder>

Makes <card folder>/LIBRARY with the files the hardware test (docs/plans/hardware-test-3.00.md) uses: every
format the browser plays, long files, a folder of more than 120 files, and files it must skip or refuse. All
sounds are made here (tones, a chord, clicks); nothing is copied from anywhere. Python 3.8 or newer, no packages.
"""

import math
import os
import struct
import sys

RATE = 44100


def tone(seconds, freqs, rate=RATE, amp=0.3, fade=0.01):
    """Frames of `freqs` (one per channel, or one list of frequencies summed) as floats from -1 to 1."""
    n = int(seconds * rate)
    out = []
    for i in range(n):
        t = i / rate
        env = min(1.0, t / fade, (seconds - t) / fade)
        frame = []
        for f in freqs:
            parts = f if isinstance(f, (list, tuple)) else [f]
            v = sum(math.sin(2 * math.pi * p * t) for p in parts) / len(parts)
            frame.append(amp * env * v)
        out.append(frame)
    return out


def melody(seconds, rate=RATE, step=0.25, amp=0.3):
    """A slow scale up and down, one note every `step` seconds, so a gap or a stutter is easy to hear."""
    notes = [0, 2, 4, 5, 7, 9, 11, 12, 11, 9, 7, 5, 4, 2]
    out = []
    per = int(step * rate)
    for k in range(int(seconds / step)):
        f = 220 * 2 ** (notes[k % len(notes)] / 12)
        for i in range(per):
            t = i / rate
            env = min(1.0, t / 0.005, (step - t) / 0.02)
            v = amp * env * math.sin(2 * math.pi * f * t)
            out.append([v, v * 0.8])
    return out


def clip(v, top):
    return max(-top - 1, min(top, int(round(v * top))))


def pcm(frames, bits, big_endian=False):
    """Interleaved samples: 8 bits unsigned (WAV), else signed little-endian (WAV) or big-endian (AIFF)."""
    out = bytearray()
    for frame in frames:
        for v in frame:
            if bits == 8:
                out.append(clip(v, 127) + 128)
            else:
                s = clip(v, (1 << (bits - 1)) - 1) & ((1 << bits) - 1)
                b = s.to_bytes(bits // 8, 'little')
                out += b[::-1] if big_endian else b
    return bytes(out)


def wav(path, frames, rate=RATE, bits=16):
    ch = len(frames[0])
    data = pcm(frames, bits)
    fmt = struct.pack('<HHIIHH', 1, ch, rate, rate * ch * bits // 8, ch * bits // 8, bits)
    body = b'WAVE' + b'fmt ' + struct.pack('<I', len(fmt)) + fmt + b'data' + struct.pack('<I', len(data)) + data
    write(path, b'RIFF' + struct.pack('<I', len(body)) + body)


def extended(rate):
    """An 80-bit IEEE extended float, as AIFF's COMM chunk stores the sample rate."""
    e = int(math.floor(math.log2(rate)))
    mantissa = int(rate * 2 ** (63 - e))
    return struct.pack('>HQ', 16383 + e, mantissa)


def aiff(path, frames, rate=RATE, bits=16):
    ch = len(frames[0])
    data = pcm(frames, bits, big_endian=True)
    comm = struct.pack('>hIh', ch, len(frames), bits) + extended(rate)
    ssnd = struct.pack('>II', 0, 0) + data
    body = (b'AIFF' + b'COMM' + struct.pack('>I', len(comm)) + comm
            + b'SSND' + struct.pack('>I', len(ssnd)) + ssnd)
    write(path, b'FORM' + struct.pack('>I', len(body)) + body)


def write(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'wb') as f:
        f.write(data)


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__.strip().splitlines()[0])
    lib = os.path.join(sys.argv[1], 'LIBRARY')

    # 1 FORMATS: one file of each kind the browser plays, each its own pitch.
    d = os.path.join(lib, '1 FORMATS')
    wav(os.path.join(d, 'A 16BIT MONO.WAV'), tone(2, [440]))
    wav(os.path.join(d, 'B 24BIT STEREO 48K.WAV'), tone(2, [330, 495], rate=48000), rate=48000, bits=24)
    wav(os.path.join(d, 'C 8BIT 22K.WAV'), tone(2, [550], rate=22050), rate=22050, bits=8)
    aiff(os.path.join(d, 'D CHORD.AIF'), tone(2, [[262, 330, 392], [262, 330, 392]]))
    aiff(os.path.join(d, 'E 24BIT.AIFF'), tone(2, [660], ), bits=24)
    wav(os.path.join(d, 'F a long file name that scrolls across the display.wav'), tone(1, [392]))
    # A 1 kHz tone, to load onto a pad and compare the pad with its preview.
    wav(os.path.join(d, 'G LEVEL 1K.WAV'), tone(4, [1000], amp=0.5))

    # 2 LONG: the card keeping up, and a long load.
    d = os.path.join(lib, '2 LONG')
    wav(os.path.join(d, 'MELODY 40S.WAV'), melody(40))
    wav(os.path.join(d, 'MELODY 120S.WAV'), melody(120))

    # 3 MANY: 130 files, past one group of 120, each a short blip a semitone apart (in steps of 12).
    d = os.path.join(lib, '3 MANY')
    for k in range(1, 131):
        f = 110 * 2 ** ((k % 36) / 12)
        wav(os.path.join(d, f'HIT {k:03d}.WAV'), tone(0.3, [f], amp=0.4))

    # 4 ODD: only "OK.WAV" and "UNSUPPORTED.AIF" are listed; the latter shows UnS.
    d = os.path.join(lib, '4 ODD')
    wav(os.path.join(d, 'OK.WAV'), tone(1, [294]))
    write(os.path.join(d, 'UNSUPPORTED.AIF'), b'This file is named .aif but holds text, not sound.\n')
    write(os.path.join(d, 'README.TXT'), b'Not a sound: the browser does not list it.\n')
    wav(os.path.join(d, '.HIDDEN.WAV'), tone(1, [880]))

    # 5 EMPTY: an empty folder shows ENP.
    os.makedirs(os.path.join(lib, '5 EMPTY'), exist_ok=True)
    print(f'{lib}: test library written')


if __name__ == '__main__':
    main()
