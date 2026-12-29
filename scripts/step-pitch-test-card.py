#!/usr/bin/env python3
"""The card of step pitch's test on the machine (docs/plans/hardware-test-step-pitch.md).

  python3 card.py                prepares the card, then says each time what comes next, and reads the robot's results
  python3 card.py again          puts the test card back as it was at first, to run the robot again
  python3 card.py restore        puts the card and the machine back as they were before the test
  python3 card.py restore keep   puts your sounds back, and keeps the version with the pitch view
  --card FOLDER                  the card, if it isn't found alone

The steps are those of generator.py (scripts/generator-test-card.py): the folders beside this script are the same, and the
same things on the card are left alone. Here are the checks. They measure the pitches heard: the emulator's are only compared
for when the notes come.
"""
import sys
from collections import Counter

import numpy as np

import generator as kit
from common import NONE, OK, PTN, WRONG, Stop
from generator import sound_held, t_silence, take

kit.MARK = "404NEXT/TESTPITC.TXT"
kit.OTHERS = ("404NEXT/TEST310.TXT", "404NEXT/TESTSTEP.TXT", "404NEXT/TESTGEN.TXT", "404NEXT/TESTBASS.TXT")
kit.KEPT = "the pitch view"
kit.LEFT = ("ROBOT.OUT",)
kit.RUN = kit.RUN.replace("about 5 minutes", "about 3 minutes")

RATE = 22_050
BAR = 4 * 60 / 102                                           # s: the tempo 1.07 has at power-on
OWN = 440                                                    # the tones on A1 and A2
MELODY = [-24, -12, 0, 7, 12, 24] * 2
A1, A3 = 47, 49                                              # their notes in a pattern


# --- one tone at a time -----------------------------------------------------------------------------------------------

def notes(x):
    """The notes heard: when each begins (ms), and its pitch in semitones from the pad's own."""
    n = RATE // 200                                          # 5 ms
    loud = np.abs(x[:len(x) // n * n]).reshape(-1, n).max(axis=1)
    if not len(loud) or loud.max() < 200:
        return []
    on = np.flatnonzero(np.diff(np.concatenate([[0], loud > loud.max() * 0.1, [0]]).astype(int)))
    found = []
    for a, b in zip(on[::2], on[1::2]):
        s = x[a * n:b * n]
        s = s[len(s) // 8:len(s) - len(s) // 4]              # neither its attack nor its end
        up = np.flatnonzero((s[:-1] < 0) & (s[1:] >= 0))
        if len(up) < 4:
            continue
        at = up + s[up] / (s[up] - s[up + 1])
        found.append((a * 5, float(12 * np.log2(RATE * (len(at) - 1) / (at[-1] - at[0]) / OWN))))
    return found


def melody(take_no, wanted):
    """These pitches in this order, each to 10 cents, when they come in the emulator: to 15 ms, and 30 above an octave up, where a note
    of a long sample waits for the card (docs/plans/step-pitch-milestone.md)."""
    def t(r):
        x = r.take(take_no)
        if x is None:
            return NONE, ""
        got, there = notes(x), notes(take(r.expected / f"404NEXT/ROBOT{take_no}.WAV"))
        read = " ".join(f"{k:+.0f}" for _, k in got) or "silent"
        got, there = got[:len(wanted)], there[:len(wanted)]
        if len(got) < len(wanted) or any(abs(k - w) > 0.5 for (_, k), w in zip(got, wanted)):
            return WRONG, f"{read}, not {' '.join(f'{w:+d}' for w in wanted)}"
        off = max(abs(k - w) for (_, k), w in zip(got, wanted))
        late = [abs((a - got[0][0]) - (b - there[0][0])) for (a, _), (b, _) in zip(got, there)]
        in_time = all(ms <= (15 if w <= 12 else 30) for ms, w in zip(late, wanted))
        return (OK if off < 0.1 and in_time else WRONG), f"{len(got)} notes, to {100 * off:.0f} cents and {max(late)} ms"
    return t


def t_heard(r):
    """The knob goes through other pitches on its way: these, in this order, and nothing once the step is let go."""
    x = r.take(2)
    if x is None:
        return NONE, ""
    n = RATE // 20                                           # 50 ms: long notes, one after the other without a hole
    heard = []
    for i in range(0, len(x) - n, n):
        s = x[i:i + n]
        if np.abs(s).max() < 200:
            continue
        spectrum = np.abs(np.fft.rfft(s * np.hanning(n), 1 << 15))
        heard.append(round(float(12 * np.log2(np.argmax(spectrum) * RATE / (1 << 15) / OWN)), 1))
    left = iter(heard)
    if not all(any(abs(k - w) < 0.4 for k in left) for w in (7, -12, 24)):
        return WRONG, f"heard: {sorted(set(heard))}, not +7, then -12, then +24"
    if np.abs(x[-RATE // 2:]).max() > 50:
        return WRONG, "it goes on after the step is let go"
    return OK, "+7, -12, +24, then silence"


# --- the files --------------------------------------------------------------------------------------------------------

def pattern(card, n):
    """A pattern's notes: when, then the record's bytes without the delay and the bit that says 1.07 recorded it."""
    data, t, found = (card / PTN / f"PTN{n:05d}.BIN").read_bytes(), 0, []
    for i in range(0, len(data) - 7, 8):
        r = data[i:i + 8]
        if r[1] == 0x8C:
            break
        if r[1] < 0x80:
            found.append((t, r[1], r[2] & 0x3F, r[3], r[4], r[5], r[6] << 8 | r[7]))
        t += r[0]
    return found


def written(n, part):
    def t(r):
        if part not in r.notes.parts:
            return NONE, ""
        a, b = pattern(r.card, n), pattern(r.expected, n)
        return (OK, f"{len(a)} records, as expected") if a == b else (WRONG, f"they differ: {sorted(set(a) ^ set(b))[:4]}")
    return t


def t_over(r):
    if 4 not in r.notes.parts:
        return NONE, ""
    a, b = pattern(r.card, 4), pattern(r.expected, 4)
    lost = Counter(n for n in b if n[1] == A1) - Counter(n for n in a if n[1] == A1)
    if lost:
        return WRONG, f"lost or changed: {sorted(lost)[:4]}"
    return (OK, "all pitches and probabilities kept") if any(n[1] == A3 for n in a) else (WRONG, "the note played over it isn't recorded")


# --- many at once -----------------------------------------------------------------------------------------------------

def whole(x, hz):
    """Whether this tone goes on without a hole or a jump: its level and its phase from one 60 ms to the next."""
    n = RATE * 60 // 1000
    e = np.exp(-2j * np.pi * hz / RATE * np.arange(len(x)))
    z = np.array([(x[i:i + n] * e[i:i + n] * np.hanning(n)).sum() for i in range(0, len(x) - n, n // 2)])
    level = np.abs(z) / max(np.median(np.abs(z)), 1e-9)
    turn = np.angle(z[1:] * np.conj(z[:-1]))
    return bool(np.median(np.abs(z)) > 50 * n / 2 and (np.abs(level - 1) < 0.25).all() and (np.abs(turn - np.median(turn)) < 0.35).all())


def together(x, up, counts):
    """In each bar, how many of the pads that play are whole."""
    m = np.abs(x)
    if not len(x) or m.max() < 200:
        return None
    start = int(np.argmax(m > m.max() * 0.05))
    found = []
    for bar, count in enumerate(counts):
        a = start + round(bar * BAR * RATE)
        s = x[a + RATE * 15 // 100:a + RATE * 170 // 100]
        found.append(sum(whole(s, (200 + 35 * i) * 2 ** (up / 12)) for i in range(count)))
    return found


def many(n, up, counts):
    """What the card can follow is for the notes of docs/plans/step-pitch-milestone.md: only the fewest pads have to be whole."""
    def t(r):
        x = r.take(n)
        if x is None:
            return NONE, ""
        got = together(x, up, counts)
        if got is None:
            return WRONG, "silent"
        there = together(take(r.expected / f"404NEXT/ROBOT{n}.WAV"), up, counts)
        read = ", ".join(f"{g} of {c}" for g, c in zip(got, counts))
        return (OK if got[0] == counts[0] else WRONG), f"whole: {read} (in the emulator {', '.join(map(str, there))})"
    return t


# The robot's part, the name, the check.
kit.TESTS = [
    (1, "Six pitches, in mono and in stereo", melody(1, MELODY)),
    (2, "Pitch view: heard while stopped", t_heard),
    (2, "Pitch view: the pattern saved", written(2, 2)),
    (3, "Changed while it plays", melody(3, [0, 0, 0, 0, 12, 0, 0, 0, 12, -12, 0, 0])),
    (3, "  the pattern saved", written(3, 3)),
    (4, "With a ratchet and probabilities at 0 %", melody(4, [7, 0, 7, 0])),
    (4, "Recorded over", t_over),
    (5, "Long, stereo, an octave up: 2, 4, 6 pads", many(7, 12, (2, 4, 6))),
    (5, "Long, stereo, two octaves up", many(8, 24, (2, 4, 6))),
    (5, "The sound meanwhile", sound_held(7, 8)),
    (6, "Long, mono, an octave up: 4, 8, 12 pads", many(9, 12, (4, 8, 12))),
    (6, "Long, mono, two octaves up", many(6, 24, (4, 8, 12))),
    (6, "The sound meanwhile", sound_held(9, 10)),
    (7, "The first pattern again", melody(5, MELODY)),
    (7, "Silence at the end", t_silence),
]

if __name__ == "__main__":
    kit.FROM = (kit.HERE / "back/NAME").read_text().strip()
    try:
        kit.main(__doc__)
    except (Stop, OSError) as x:
        sys.exit(f"STOP: {x}")
