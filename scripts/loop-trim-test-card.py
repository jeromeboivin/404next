#!/usr/bin/env python3
"""The card of the loop trim's test on the machine (docs/plans/hardware-test-loop-trim.md).

  python3 card.py                prepares the card, then says each time what comes next, and reads the robot's results
  python3 card.py again          puts the test card back as it was at first, to run the robot again
  python3 card.py restore        puts the card and the machine back as they were before the test
  python3 card.py restore keep   puts your sounds back, and keeps the version with the loop trim
  --card FOLDER                  the card, if it isn't found alone

The steps are those of generator.py (scripts/generator-test-card.py): the folders beside this script are the same, and the
same things on the card are left alone. Here are the checks: where the drums made for this test were cut, to the frame, and
whether what was heard is those samples, one after the other.
"""
import struct
import sys
from functools import cache

import numpy as np

import generator as kit
from common import NONE, OK, SMPL, WRONG, Stop
from generator import HERE, lasts, seconds, sound_held, t_silence

kit.MARK = "404NEXT/TESTTRIM.TXT"
kit.OTHERS = ("404NEXT/TEST310.TXT", "404NEXT/TESTSTEP.TXT", "404NEXT/TESTGEN.TXT", "404NEXT/TESTBASS.TXT", "404NEXT/TESTPITC.TXT")
kit.KEPT = "the loop trim"
kit.LEFT = ("ROBOT.OUT",)
kit.RUN = (kit.RUN.replace("about 5 minutes", "about 7 minutes")
           .replace("Turn the volume down,", "Turn the volume down, CTRL 1 to 3 to the middle,"))

RATE = 44_100
BAR, LEAD = RATE * 240 / 118, 1.3 * RATE                     # the drums of crates/four0four-next-machine/tests/common/beats.rs
NEED = 740 * 1024                                            # bytes in one piece: the generator's models, and its work
STAY = 1000                                                  # ms: what the robot's `stays` adds to a clock


# --- the pads ---------------------------------------------------------------------------------------------------------

class Pad:
    """A pad of a card: its record (docs/firmware: 1.07's PAD_INFO.BIN) and its frames, as the file has them."""

    def __init__(self, card, n):
        self.record = r = (card / SMPL / "PAD_INFO.BIN").read_bytes()[32 * (n - 1):32 * n]
        _, size, start, end = struct.unpack(">4I", r[:16])
        self.level, self.loop, self.gate, self.wav, self.channels = r[16], r[18], r[19], r[21], r[22]
        self.bpm = struct.unpack(">I", r[24:28])[0] / 10
        wide = 2 * self.channels
        self.start, self.end, self.length = (start - 512) // wide, (end - 512) // wide, (size - 512) // wide
        self.path = card / SMPL / f"A{n:07d}.{'WAV' if self.wav else 'AIF'}"

    def audio(self):
        return self.path.read_bytes()[512:512 + self.length * 2 * self.channels]


def cut(card, n):
    """Where a pad is cut: the first and last frame of what is left, in the sample as it was, and the pad. By its points if
    nothing was deleted, else by finding its bytes there."""
    was, pad = Pad(HERE / "test", n), Pad(card, n)
    if pad.length == was.length:
        return pad.start, pad.end, pad
    left, whole = pad.audio(), was.audio()
    at = whole.find(left)
    if not left or at < 0 or at % (2 * pad.channels) or (pad.start, pad.end) != (0, pad.length):
        return None, None, pad
    return at // (2 * pad.channels), at // (2 * pad.channels) + pad.length, pad


def on_bars(a, b, n, first=True):
    """What is wrong with a start on a first beat (or any), and an end n bars later."""
    beat = BAR if first else BAR / 4
    at = (a + RATE * 0.01 - LEAD) / beat
    off = (at - round(at)) * beat / RATE * 1000
    long = (b - a - n * BAR) / RATE * 1000
    said = []
    if abs(off) > 15:
        said.append(f"the start is {off:+.0f} ms from a beat")
    if abs(long) > 6:
        said.append(f"{n:g} bars are {long:+.0f} ms too long")
    return said


def placed(part, n, bars, deleted=True, first=True, tempo=118.0):
    """Cut to these bars (any of them, if several), with LOOP on and the drums' tempo; the rest of the record as it was."""
    def t(r):
        if part not in r.notes.parts:
            return NONE, ""
        a, b, pad = cut(r.card, n)
        was = Pad(HERE / "test", n)
        if a is None:
            return WRONG, "what is left on the pad isn't a piece of the sample"
        if deleted != (pad.length < was.length):
            return WRONG, "nothing was deleted" if deleted else "the rest was deleted"
        if (a, b) == (0, was.length):
            return WRONG, "the pad is as it was"
        tries = [on_bars(a, b, k, first) for k in bars]
        said = min(tries, key=len)
        if not pad.loop:
            said.append("LOOP is off")
        if abs(pad.bpm - tempo) > 1:
            said.append(f"{pad.bpm:g} BPM instead of {tempo:g}")
        if (pad.level, pad.gate, pad.wav, pad.channels) != (was.level, was.gate, was.wav, was.channels):
            said.append("the level, GATE or the format has changed")
        if said:
            return WRONG, "; ".join(said)
        a0, b0, _ = cut(r.expected, n)
        same = "as in the emulator" if (a, b) == (a0, b0) else f"in the emulator {(a0 - a) / RATE:+.3f} s and {(b0 - b) / RATE:+.3f} s"
        return OK, f"{(b - a) / BAR:.3f} bars from {a / RATE:.3f} s, {pad.bpm:g} BPM; {same}"
    return t


def t_hit(r):
    if 1 not in r.notes.parts:
        return NONE, ""
    a, b, pad = cut(r.card, 4)
    was = Pad(HERE / "test", 4)
    if a is None or pad.length == was.length:
        return WRONG, "the silence is still there" if a is not None else "what is left isn't a piece of the sample"
    read = f"{a / RATE:.3f} to {b / RATE:.3f} s, the hit being from 0.500 to 0.900"
    return (OK if 0.48 <= a / RATE <= 0.5 and 0.86 <= b / RATE <= 0.95 and not pad.loop else WRONG), read


def t_settings(r):
    """The speed, the mute group and the pan: 3 files, with a fingerprint each, without which the fork drops them."""
    if 3 not in r.notes.parts:
        return NONE, ""

    def of(card):
        s, g, p = ((card / SMPL / f).read_bytes() for f in ("VARISPD.BIN", "MUTEGRP.BIN", "PAN.BIN"))
        return struct.unpack("b", s[6:7])[0], g[5], struct.unpack("b", p[5:6])[0]
    now, was = of(r.card), of(HERE / "test")
    return (OK, f"speed {now[0]:+d}, group {now[1]}, pan {now[2]:+d}") if now == was else (WRONG, f"{now} instead of {was}")


def t_untouched(r):
    if 7 not in r.notes.parts:
        return NONE, ""
    now, was = Pad(r.card, 7), Pad(HERE / "test", 7)
    if now.record != was.record:
        return WRONG, "the pad's record has changed"
    return (OK, "record and sample as they were") if now.path.read_bytes() == was.path.read_bytes() else (WRONG, "the sample has changed")


# --- what was heard ---------------------------------------------------------------------------------------------------

@cache
def halves(card, n):
    """A pad's left side as the robot records it (the mean of two frames, for each of the two ways to pair them), and the first
    way's spectrum, in blocks."""
    pad = Pad(card, n)
    x = np.frombuffer(pad.audio(), "<i2" if pad.wav else ">i2").astype(float)[::pad.channels]
    return [(x[k:len(x) - 1:2] + x[k + 1::2][:len(x[k:len(x) - 1:2])]) / 2 for k in (0, 1)]


def where(s, x):
    """The place of s in x, and how alike they are (1: the same but for the level)."""
    size = 1 << int(np.ceil(np.log2(len(x) + len(s))))
    c = np.fft.irfft(np.fft.rfft(x, size) * np.conj(np.fft.rfft(s, size)), size)[:len(x) - len(s) + 1]
    e = np.concatenate([[0], np.cumsum(x ** 2)])
    c = c / np.sqrt(np.maximum((e[len(s):] - e[:-len(s)]) * (s ** 2).sum(), 1))
    k = int(np.argmax(c))
    return k, float(c[k])


def pieces(take, both):
    """A recording as pieces of the sample: heard from, to, and the piece's place, in frames. What isn't the sample is left out."""
    B, found, i = 4410, [], 0
    loud = np.abs(take).max() * 0.02
    limit = max(np.abs(take).max() * 0.02, 40)
    while i + B <= len(take):
        s = take[i:i + B]
        if np.abs(s).max() < loud:
            i += B // 4
            continue
        (k, like), way = max(((where(s, x), w) for w, x in enumerate(both)), key=lambda v: v[0][1])
        if like < 0.98:
            i += B // 8
            continue
        x = both[way]
        gain = (s * x[k:k + B]).sum() / (x[k:k + B] ** 2).sum()
        n = min(len(take) - i, len(x) - k)
        bad = np.flatnonzero(np.abs(take[i:i + n] - gain * x[k:k + n]) > limit)
        after = int(bad[0]) if len(bad) else n
        m = min(i, k)
        bad = np.flatnonzero(np.abs(take[i - m:i] - gain * x[k - m:k]) > limit)
        before = m - int(bad[-1]) - 1 if len(bad) else m
        if after < B // 2:
            i += B // 8
            continue
        found.append((2 * (i - before), 2 * (i + after), 2 * (k - before) + way))
        i += max(after, B // 8)
    return found


def heard(part, take_no, n, seam=False, own=False):
    """The recording is the pad's sample without a hole: one piece, or pieces that go from the end of the loop to its start.
    seam: it goes round there at least twice. own: 1.07 plays what is left on the pad, whose loop is all of it."""
    def t(r):
        x = r.take(take_no)
        if x is None:
            return NONE, ""
        a, b, pad = cut(r.card, n)
        if a is None:
            return WRONG, "the pad isn't cut"
        if own:
            a, b = 0, b - a
        p = pieces(x, halves(r.card if own else HERE / "test", n))
        if not p:
            return WRONG, "silent, or something else than the pad's sample"
        # Where it may jump, from and to, and how exactly that is known: the loop's end, and on the page the seam's two bars
        joins = [(b, a, RATE * 3 // 1000)] + ([(a + BAR, b - BAR, RATE * 40 // 1000)] if seam else [])
        holes, rounds = [], 0
        for (since, to, place), (at, _, new) in zip(p, p[1:]):
            if at - to > RATE * 3 // 1000:
                holes.append(f"{(at - to) / RATE * 1000:.0f} ms at {to / RATE:.2f} s")
                continue
            # A piece can begin in the quiet end of the one before, alike by chance: what counts is when each is at the join.
            ok = [abs((since + x - place) - (at + y - new)) <= near for x, y, near in joins]
            rounds += ok[0]
            if not any(ok):
                holes.append(f"a jump at {to / RATE:.2f} s, from {(place + to - since) / RATE:.3f} to {(new + to - at) / RATE:.3f} s in the sample")
        long = (p[-1][1] - p[0][0]) / RATE
        if holes:
            return WRONG, f"{len(holes)} breaks: {', '.join(holes[:3])}"
        if seam and rounds < 1:
            return WRONG, "it doesn't go round"
        return OK, f"{long:.1f} s without a hole" + (f", {rounds} times round" if rounds else "")
    return t


# --- the machine ------------------------------------------------------------------------------------------------------

def first(n, limit):
    """A clock with the second in it that the robot waits to be sure."""
    def t(r):
        v, detail = lasts(n, limit + STAY)(r)
        return v, detail and detail + ", 1 s of it the robot's own"
    return t


def t_card(r):
    """128 bars: 47 MB, read while the pad plays for ten seconds."""
    c = r.notes.clocks.get(4)
    if not c:
        return NONE, ""
    e = r.reference.clocks.get(4)
    read = f"{seconds(c[0])} for 260 s of sound" + (f" ({seconds(e[0])} in the emulator)" if e else "")
    return (OK if c[0] < 120_000 else WRONG), read


def t_load(r):
    v = r.notes.loads.get(6)
    if not v:
        return NONE, ""
    longest, _, blocks, over = v
    return (OK if over == 0 else WRONG), f"the longest block took {longest / 30.234:.0f} % of its time, {over} of {blocks} over 92 %"


def t_room(r):
    h = r.notes.heap.get(3)
    return (NONE, "") if h is None else (OK if h >= 40 * 1024 else WRONG, f"{h / 1024:.0f} KB left in one piece with 128 bars open")


def t_given_back(r):
    a, b = r.notes.heap.get(1), r.notes.heap.get(2)
    if a is None or b is None:
        return NONE, ""
    return (OK if b >= NEED else WRONG), f"{b / 1024:.0f} KB in one piece, {NEED / 1024:.0f} needed by the generator ({a / 1024:.0f} at first; the drums keep some)"


# The robot's part, the name, the check.
kit.TESTS = [
    (1, "A hit: the silence is gone", t_hit),
    (1, "  heard on the page", heard(1, 1, 4)),
    (2, "8 bars, cut", placed(2, 1, [8])),
    (2, "  the seam, heard on the page", heard(2, 2, 1, seam=True)),
    (2, "  then played by 1.07, round and round", heard(2, 3, 1, own=True)),
    (2, "  deleting the rest", lasts(2, 30_000)),
    (3, "MARK, CTRL 1, CTRL 2", placed(3, 2, [2.5, 1.5], deleted=False, first=False)),
    (3, "  the pad's settings stay", t_settings),
    (4, "AIFF, half the tempo tapped", placed(4, 3, [2, 4, 6, 8, 12], tempo=59.0)),
    (5, "128 bars: the first proposal", first(3, 15_000)),
    (5, "  all of it read", t_card),
    (5, "  heard while it reads", heard(5, 4, 5)),
    (5, "  the sound meanwhile", sound_held(3, 4)),
    (5, "  memory left", t_room),
    (5, "  the seam", heard(5, 5, 5, seam=True)),
    (5, "  cut", placed(5, 5, [128])),
    (5, "  deleting the rest", lasts(5, 300_000)),
    (5, "  then played by 1.07", heard(5, 6, 5, own=True)),
    (6, "With the drums playing: 12 bars", placed(6, 6, [12], deleted=False)),
    (6, "  the sound meanwhile", sound_held(6)),
    (6, "  the processor", t_load),
    (7, "Nothing stored without REC", t_untouched),
    (8, "Eight times in a row: memory given back", t_given_back),
    (8, "Silence at the end", t_silence),
]

if __name__ == "__main__":
    kit.FROM = (HERE / "back/NAME").read_text().strip()
    try:
        kit.main(__doc__)
    except (Stop, OSError) as x:
        sys.exit(f"STOP: {x}")
