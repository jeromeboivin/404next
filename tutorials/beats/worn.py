"""The sounds of the second tutorial: a slow lo-fi beat in pieces, each as messy as the story needs it.

usage: python tutorials/beats/worn.py out/tutorials/beat/worn
Needs numpy and scipy, and the drum hits (hits.py) in <folder>/hits. Writes to the folder:
keys.wav   an electric piano, a take played without a click: noodling, the good part (two times four bars, from bar GOOD on), a wrong end
bass.wav   the 808 bass: a slide into the first beat one, four bars, and a bit too much
snare.wav  one hit, late on the sample, with its room and tape hiss after it
rain.wav   rain outside, with a faint drip in the gutter about in time: no beat until it is tapped
tambourine.wav   a clean hit
break.wav  a bar of drums, to be found chopped
and truth.json: when the beats of the keys and the bass are, in seconds.
"""
import json
import pathlib
import sys
import wave

import numpy as np
from scipy.signal import butter, fftconvolve, sosfilt

RATE, BPM = 44100, 74
BEAT = 60 / BPM
SWING = 0.16                                              # how late the second of two sixteenths is, in eighths
GOOD, BARS = 12, 25                                       # the good part's first bar, the bar the take stops at
rng = np.random.default_rng(404)

F, BB, EB, AB = range(4)
VOICES = {F: (56, 60, 63, 67), BB: (56, 60, 61, 65), EB: (55, 60, 61, 65), AB: (55, 58, 60, 63)}      # Fm9, Bbm9, Eb13, Abmaj9
ROOTS = {F: 41, BB: 46, EB: 39, AB: 44}
RIFFS = [
    {F: [(0.5, 72), (1, 75), (1.75, 72), (2.5, 70)], BB: [(0.5, 68), (1, 70), (2, 72)], EB: [(0.5, 70), (1, 72), (1.75, 70), (2.5, 67)],
     AB: [(0.5, 63), (1.5, 67), (2.5, 68), (3.5, 70)]},
    {F: [(0, 79), (0.75, 77), (1.5, 75), (2.5, 72)], BB: [(0, 77), (1, 75), (1.75, 72), (3, 70)], EB: [(0, 75), (0.75, 72), (1.5, 70), (2.5, 67)],
     AB: [(0, 72), (1, 70), (2, 67), (3, 63)]},
]


def read(path):
    with wave.open(str(path)) as w:
        return np.frombuffer(w.readframes(w.getnframes()), "<i2").reshape(-1, w.getnchannels()) / 32768


def write(path, x, peak=0.8):
    x = x * peak / np.abs(x).max()
    with wave.open(str(path), "wb") as w:
        w.setnchannels(2), w.setsampwidth(2), w.setframerate(RATE)
        w.writeframes((x * 32767).astype("<i2").tobytes())


def low(x, hz, order=2):
    return sosfilt(butter(order, hz, fs=RATE, output="sos"), x, axis=0)


def hiss(n, db):
    x = low(rng.standard_normal((n, 2)), 7000)
    return x / np.sqrt((x ** 2).mean()) * 10 ** (db / 20)


def add(x, y, at):
    a = round(at * RATE)
    n = min(len(y), len(x) - a)
    if n > 0:
        x[a:a + n] += y[:n]


def piano(note, seconds, loud):
    """A note of a tine piano: a sine bent by itself, less and less, and the tine's ping."""
    f = 440 * 2 ** ((note - 69) / 12)
    t = np.arange(int((seconds + 0.25) * RATE)) / RATE
    w = 2 * np.pi * f * t
    x = np.sin(w + 1.5 * loud * np.exp(-3.2 * t) * np.sin(w)) + 0.12 * loud * np.exp(-11 * t) * np.sin(14 * w)
    x *= np.exp(-t * (0.8 + f / 900)) * np.minimum(1, t / 0.004) * np.clip((seconds + 0.2 - t) / 0.2, 0, 1)
    return x * loud * (220 / f) ** 0.25


def worn(x, cents=7):
    """As from an old tape: the pitch wavers, the top is gone, the loud is squashed."""
    t = np.arange(len(x)) / RATE
    rate = cents / 1731 * (np.sin(2 * np.pi * 0.55 * t) + 0.35 * np.sin(2 * np.pi * 5.3 * t + 1))
    at = np.arange(len(x)) + np.cumsum(rate)
    at -= at[0]
    return low(np.tanh(np.stack([np.interp(at, np.arange(len(x)), c) for c in x.T], 1) * 1.6), 3800)


def chord_of(bar):
    return (AB, F, BB, EB)[(bar - GOOD) % 4]


def keys():
    """The take. Its beats aren't even: slower at first; about BPM over each four bars of the good part."""
    beats = np.arange(BARS * 4 + 1)
    bar = beats / 4 - GOOD - 1                            # 0 where the first four bars to keep start
    bpm = np.where(bar < -1, 71.5 + 1.2 * np.sin(beats * 0.7), np.where(bar >= 8, 72.5, BPM * (1 + 0.012 * np.sin(2 * np.pi * bar / 4))))
    when = 1.1 + np.concatenate([[0], np.cumsum(60 / bpm)])
    for part in (0, 1):                                   # exactly, over each of them
        a = (GOOD + 1 + 4 * part) * 4
        over = when[a + 16] - when[a] - 16 * BEAT
        when[a + 1:] -= np.minimum(np.arange(1, len(when) - a), 16) / 16 * over
    place = lambda b: float(np.interp(b, np.arange(len(when)), when))
    x = np.zeros((int((when[-1] + 1.5) * RATE), 2))

    def play(beat, note, long, loud, side=0.0):
        at = place(beat) + rng.uniform(-0.004, 0.006)
        y = piano(note, long * BEAT, loud * rng.uniform(0.92, 1.05))
        add(x, y[:, None] * [1 - max(side, 0), 1 + min(side, 0)], at)

    for bar in range(BARS):
        c, b, good = chord_of(bar), bar * 4, GOOD <= bar <= GOOD + 8
        if good:
            play(b, ROOTS[c], 1.8, 0.5)
            for i, n in enumerate(VOICES[c]):
                play(b, n, 1.4, 0.42, (i - 1.5) * 0.2)
            for k in range(1, 8):                         # the hand goes on in eighths
                for n in (VOICES[c][1:3] if k % 2 else VOICES[c][::3]):
                    play(b + k / 2, n, 0.45, 0.34 if k == 5 else 0.24, 0.1)
            if bar > GOOD:
                for at, n in RIFFS[(bar - GOOD - 1) // 4][c]:
                    play(b + at + (SWING / 2 if at % 0.5 else 0), n, 0.7, 0.55, 0.2)
        elif bar < GOOD or bar < BARS - 1:                # looking for something
            for i, n in enumerate(VOICES[c]):
                play(b + 0.03 * i, n, 1.7 if bar % 3 else 3.2, 0.34, (i - 1.5) * 0.2)
            for k in range(8):
                if rng.random() < 0.55:
                    play(b + k / 2, rng.choice([60, 63, 65, 67, 68, 70, 72]) if k % 2 else VOICES[c][k // 2], 0.5, rng.uniform(0.2, 0.36), 0.15)
    for n in (56, 57, 61, 66):                            # and a wrong chord to stop on
        play((BARS - 1) * 4, n, 1.2, 0.5)
    x = worn(x * 0.42)
    return x + hiss(len(x), -58), when


def bass(hits):
    """A slide half a beat before the one, four bars, and the first note again. It is recorded from a beat before."""
    line = [(-0.5, "slide", 0.46, 0.7)]                   # beat, note, beats long, loudness
    for bar, n in enumerate(("f", "bb", "eb", "ab", "f")):
        line += [(bar * 4, n, 1.7, 1)] + ([(bar * 4 + 2, n, 1.3, 0.8), (bar * 4 + 3.5 + SWING / 2, n, 0.4, 0.7)] if bar < 4 else [])
    one = 0.3 + BEAT
    x = np.zeros((int((one + 17.6 * BEAT) * RATE), 2))
    for at, n, long, loud in line:
        y = hits[f"bass-{n}"][:int(long * BEAT * RATE)].copy()
        y[-300:] *= np.linspace(1, 0, 300)[:, None]
        add(x, y * loud, one + at * BEAT)
    x = low(np.tanh(x * 1.8), 1800)                       # pushed, so that small speakers have it too
    return x + hiss(len(x), -62), one + np.arange(18) * BEAT


def hit(y, before, after, db):
    """A hit in a small room, on a tape that was started early and stopped late."""
    x = np.zeros((int((before + after) * RATE) + len(y), 2))
    add(x, np.tanh(y * 1.6), before)
    n = int(0.5 * RATE)
    room = low(rng.standard_normal((n, 2)) * np.exp(-np.arange(n) / RATE / 0.11)[:, None], 4500)
    wet = np.stack([fftconvolve(x[:, c], room[:, c])[:len(x)] for c in (0, 1)], 1)
    x += wet * 0.35 * np.abs(x).max() / np.abs(wet).max()
    return low(x, 8000) + hiss(len(x), db)


def rain(seconds):
    """Rain, and a drip in the gutter that keeps time, faint enough not to be found by itself: tapped, it is what the tempo holds on to."""
    r = np.random.default_rng(404)
    n = int(seconds * RATE)
    x = low(r.standard_normal((n, 2)), 3000) * 0.05
    for _ in range(int(seconds * 80)):                    # the drops, each when it likes
        t = np.arange(r.integers(300, 2500)) / RATE
        y = np.sin(2 * np.pi * r.uniform(900, 5000) * t) * np.exp(-t / r.uniform(0.0014, 0.011)) * r.exponential(0.25)
        add(x, y[:, None] * r.uniform(0.2, 1, 2), r.uniform(0, seconds - 0.1))
    x = low(x, 6000)
    x /= np.abs(x).max()
    beats = 0.35 + np.arange(int((seconds - 0.7) / BEAT)) * BEAT
    t = np.arange(4000) / RATE
    for i, at in enumerate(beats):
        one = i % 4 == 0
        y = np.sin(2 * np.pi * ((2200 if one else 1500) + 9000 * t) * t) * np.exp(-t / 0.02)
        add(x, y[:, None] * (0.3 if one else 0.25), at + r.normal(0, 0.012))
    return x, beats


def main():
    out = pathlib.Path(sys.argv[1])
    hits = {p.stem: read(p) for p in (out / "hits").glob("*.wav")}
    take, when = keys()
    write(out / "keys.wav", take, 0.4)
    line, ones = bass(hits)
    write(out / "bass.wav", line, 0.21)
    write(out / "snare.wav", hit(hits["snare"], 0.21, 1.3, -40), 0.8)
    write(out / "tambourine.wav", low(hits["tambourine"], 8000), 0.4)
    air, drips = rain(26)
    write(out / "rain.wav", air, 0.35)
    bar = np.zeros((int(4 * BEAT * RATE), 2))
    for at, n in [(0, "kick"), (1, "snare"), (1.75, "kick"), (2.5, "kick"), (3, "snare")] + [(k / 2, "hat") for k in range(8)]:
        add(bar, hits[n] * (0.3 if n == "hat" else 0.8), at * BEAT)
    write(out / "break.wav", np.tanh(bar * 1.5), 0.8)
    (out / "truth.json").write_text(json.dumps({"bpm": BPM, "good": GOOD, "keys": when.round(4).tolist(), "bass": ones.round(4).tolist(), "rain": drips.round(4).tolist()}) + "\n")
    for p in sorted(out.glob("*.wav")):
        x = read(p)
        print(f"{p.stem:11} {len(x) / RATE:6.2f} s  rms {20 * np.log10(np.sqrt((x ** 2).mean())):6.1f} dB")
    print(f"the good part starts at {when[GOOD * 4]:.2f} s")


if __name__ == "__main__":
    main()
