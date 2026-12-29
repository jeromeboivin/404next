#!/usr/bin/env python3
"""The card of the bass's test on the machine (docs/plans/hardware-test-bass.md).

  python3 card.py                prepares the card, then says each time what comes next, and reads the robot's results
  python3 card.py again          puts the test card back as it was at first, to run the robot again
  python3 card.py restore        puts the card and the machine back as they were before the test (3.20)
  python3 card.py restore keep   puts your sounds back, and keeps the version with the bass
  --card FOLDER                  the card, if it isn't found alone

The steps are those of generator.py (scripts/generator-test-card.py): the folders beside this script are the same, and the
same things on the card are left alone. Here are the checks.
"""
import sys

import numpy as np

import generator as kit
from common import NONE, OK, SMPL, WRONG, Stop
from generator import lasts, seconds, sound_held, t_silence, t_tone, take

kit.MARK = "404NEXT/TESTBASS.TXT"
kit.OTHERS = ("404NEXT/TEST310.TXT", "404NEXT/TESTSTEP.TXT", "404NEXT/TESTGEN.TXT")
kit.FROM, kit.KEPT = "3.20", "the bass"
kit.LEFT = ("DRUMS.BIN", "BASS.BIN", "ROBOT.OUT")
kit.RUN = kit.RUN.replace("about 5 minutes", "about 6 minutes")

BLOCK = 3023.4                                               # the robot's clock, in one block of 32 frames
ANSWERS = 12_000                                             # ms: the drums' guard acts in two steps of a second and a half or more
LIMIT = 92                                                   # per cent of a block: over it, one was lost on the machine
BAR = 88_200                                                 # frames: the card's patterns are at 120
BASS = "404NEXT/BASS.BIN"
LINES = 4 + 16 * 12


# --- the processor ----------------------------------------------------------------------------------------------------

def busy(n, name, may_lose=False):
    """What 1.07's mixer, the drums and the bass took of each block. The figures are the machine's alone: the emulator has no such
    clock. With pads ringing too, a lost block is something to know, not a failure: the estimate said so."""
    def t(r):
        load, clock = r.notes.loads.get(n), r.notes.clocks.get(n)
        if not load or not clock or len(load) < 4 or not load[2]:
            return NONE, ""
        longest, total, blocks, over = load
        read = f"{100 * longest / BLOCK:.0f} % of a block at most, {100 * total / blocks / BLOCK:.0f} % on average"
        if over:
            read += f", over {LIMIT} % {over} times in {blocks}"
        lost, restarts = clock[2], clock[3]
        tasks = r.notes.tasks.get(n)
        if tasks and sum(tasks[:3]):             # whose time it was: 1.07's sound, its timer, the buttons or nobody
            read += "; {:.0f}, {:.0f} and {:.0f} % of the time".format(*(100 * t / sum(tasks[:3]) for t in tasks[:3]))
            read += f", the buttons waited {100 * tasks[3] / sum(tasks[:3]):.0f} %"
        if clock[0] > ANSWERS:                   # they were 4 s of the robot's, which waits by the panel's own task
            return WRONG, f"{read}; no button answered for {seconds(clock[0] - 4000)}"
        if lost or restarts:
            read += f"; {lost} blocks lost, the sound restarted {restarts} times"
        return (WRONG if (lost or restarts) and not may_lose else OK), read
    t.__name__ = name
    return t


# --- the sounds -------------------------------------------------------------------------------------------------------

def pad(card, n):
    """Pad n of bank B: its frames, one column a channel. None if there is none."""
    f = card / SMPL / f"B{n:07d}.WAV"
    if not f.is_file():
        return None
    b = f.read_bytes()
    channels = int.from_bytes(b[22:24], "little")
    return np.frombuffer(b[512:512 + (len(b) - 512) // (2 * channels) * 2 * channels], "<i2").astype(float).reshape(-1, channels)


def pads(r, n, frames, channels):
    """The machine's pad and the emulator's; or what is wrong with the machine's."""
    a, b = pad(r.card, n), pad(r.expected, n)
    if a is None:
        return None, f"pad B{n} is missing"
    if a.shape != (frames, channels):
        return None, f"pad B{n} has {a.shape[0]} frames on {a.shape[1]} channels, not {frames} on {channels}"
    if np.abs(a).max() < 200:
        return None, f"pad B{n} is silent"
    return (a[:, 0], b[:, 0]), ""


def behind(a, b, most=2000):
    """How many frames b is behind a, and how alike they are there (1: the same but for the level). By their spectra."""
    n = 1 << (len(a) + most).bit_length()
    c = np.fft.irfft(np.fft.rfft(b, n) * np.conj(np.fft.rfft(a, n)), n)
    c = np.concatenate([c[-most:], c[:most + 1]])
    k = int(np.argmax(np.abs(c)))
    return k - most, float(abs(c[k]) / np.sqrt((a ** 2).sum() * (b ** 2).sum()))


def off(a, b):
    """How far a is from b, in dB."""
    return 10 * np.log10(max(((a - b) ** 2).sum(), 1.0) / (b ** 2).sum())


def same_engine(n):
    """The bass alone, dry: the machine's processor is to compute what the emulator's does, nearly to the bit."""
    def t(r):
        if 5 not in r.notes.parts:
            return NONE, ""
        got, wrong = pads(r, n, BAR, 1)
        if not got:
            return WRONG, wrong
        d = off(*got)
        return (OK if d < -40 else WRONG), f"{d:.0f} dB from the emulator's" if d > -120 else "the emulator's, to the bit"
    return t


def with_drums(n, part, limit):
    """Drums and bass: the drums' noise is never the same twice, so only how alike they are."""
    def t(r):
        if part not in r.notes.parts:
            return NONE, ""
        got, wrong = pads(r, n, BAR, 1)
        if not got:
            return WRONG, wrong
        late, alike = behind(got[1], got[0])
        return (OK if abs(late) <= 2 and alike > limit else WRONG), f"{alike:.0%} alike, {late:+d} frames"
    return t


def as_played(n):
    """The line as it plays, without drums: the emulator's, wherever the recording starts."""
    def t(r):
        a = r.take(n)
        if a is None:
            return NONE, ""
        b = take(r.expected / f"404NEXT/ROBOT{n}.WAV")
        if np.abs(a).max() < 200:
            return WRONG, "silent"
        m = min(len(a), len(b))
        late, alike = behind(b[:m], a[:m], 4000)
        return (OK if alike > 0.9 else WRONG), f"{alike:.1%} alike"
    return t


def through(n, part, dry, line):
    """Through an effect: in stereo, as long as the pattern to the frame, and starting where the emulator's does. The effects' own
    settings may differ a little from the emulator's, so this asks for little else."""
    def t(r):
        if part not in r.notes.parts:
            return NONE, ""
        got, wrong = pads(r, n, BAR, 2)
        if not got:
            return WRONG, wrong
        late, alike = behind(got[1], got[0])
        read = f"{late:+d} frames from the emulator's, {alike:.0%} alike"
        a = pad(r.card, dry)
        if a is not None and len(a) == len(got[0]) and behind(a[:, 0], got[0])[1] > 0.9999:
            return WRONG, "the effect isn't heard"
        return (OK if abs(late) <= 40 and alike > (0.8 if line else 0.6) else WRONG), read
    return t


def t_chance(r):
    """Eight rounds of a note that always plays, and eight notes that play half of the time."""
    if 6 not in r.notes.parts:
        return NONE, ""
    x = pad(r.card, 5)
    if x is None:
        return WRONG, "pad B5 is missing"
    if len(x) != 8 * BAR:
        return WRONG, f"{len(x)} frames, not {8 * BAR}"
    step = BAR // 16

    def level(bar, s):
        at = bar * BAR + s * step
        return float(np.sqrt((x[at + 200:at + step - 600, 0] ** 2).mean()))

    always = [level(b, 0) for b in range(8)]
    floor = min(always) / 4
    played = [sum(level(b, 2 * i + 1) > floor for i in range(8)) for b in range(8)]
    read = f"{sum(played)} of 64 played ({', '.join(map(str, played))} in each round)"
    if min(always) < 200:
        return WRONG, "the note that always plays is missing"
    return (OK if 16 <= sum(played) <= 48 and len(set(played)) > 1 else WRONG), read


def t_file(r):
    """What the robot wrote on the page, and all it had to leave alone: the emulator's file, byte for byte."""
    if 7 not in r.notes.parts:
        return NONE, ""
    a, b = ((d / BASS).read_bytes() for d in (r.card, r.expected))
    if len(a) != len(b):
        return WRONG, f"{len(a)} bytes, not {len(b)}"
    said = [f"sound {k + 1}" for k in range(16) if a[4 + 12 * k:16 + 12 * k] != b[4 + 12 * k:16 + 12 * k]]
    said += [f"line {n + 1}" for n in range(16) if a[LINES + 68 * n:LINES + 68 * n + 68] != b[LINES + 68 * n:LINES + 68 * n + 68]]
    said += ["the level"] if a[-4:] != b[-4:] else []
    return (WRONG, ", ".join(said) + " aren't as expected") if said else (OK, "the line written and the 15 others are right")


def t_backup(r):
    """1.07 swaps each pair of bits in a backup's files."""
    if 1 not in r.notes.parts:
        return NONE, ""

    def swap(b):
        return bytes((c & 0x55) << 1 | (c & 0xAA) >> 1 for c in b)

    held = b"".join(f.read_bytes() for f in sorted((r.card / "BKUP").rglob("*")) if f.is_file())
    if not held:
        return WRONG, "there is no backup"
    if swap(BASS.encode()) not in held:
        return WRONG, "BASS.BIN isn't in it"
    whole = swap((kit.HERE / "test" / BASS).read_bytes()[:400]) in held
    return (OK, "BASS.BIN is in it") if whole else (WRONG, "BASS.BIN is in it, but not as it was")


def t_muted(r):
    if 8 not in r.notes.parts:
        return NONE, ""
    x = pad(r.card, 6)
    if x is None:
        return WRONG, "pad B6 is missing"
    return (OK, "nothing is heard") if np.abs(x).max() < 20 else (WRONG, "the bass is still there")


def t_dry_again(r):
    if 12 not in r.notes.parts:
        return NONE, ""
    a, b = pad(r.card, 11), pad(r.card, 2)       # the same line and sound, before and after the effects
    if a is None or b is None:
        return WRONG, "pad B11 is missing" if a is None else "nothing to compare it with"
    if a.shape != b.shape:
        return WRONG, "an effect is still on"
    return (OK, "as the first one") if off(a[:, 0], b[:, 0]) < -60 else (WRONG, "not the first one's sound")


def t_heap(r):
    a, b = r.notes.heap.get(1), r.notes.heap.get(2)
    if a is None or b is None:
        return NONE, ""
    models = sum((kit.HERE / "test/404NEXT" / f).stat().st_size for f in ("GENDRUMS.MDL", "GENPATS.MDL"))
    need = models + 40 * 1024                    # the generator's: a render through an effect takes 192 KB
    read = f"{min(a, b) / 1024:.0f} KB in one piece, {need / 1024:.0f} needed"
    return (OK if min(a, b) >= need else WRONG), read


# The robot's part, the name, the check.
kit.TESTS = [
    (1, "Backup Save", t_backup),
    (2, "Heaviest drums, no bass", busy(1, "drums")),
    (2, "  with two waves", busy(2, "two waves")),
    (2, "  with acid", busy(3, "acid")),
    (2, "  with a supersaw", busy(4, "supersaw")),
    (3, "The same with 12 pads ringing, no bass", busy(5, "drums", True)),
    (3, "  with two waves", busy(6, "two waves", True)),
    (3, "  with acid", busy(7, "acid", True)),
    (3, "  with a supersaw", busy(8, "supersaw", True)),
    (4, "Acid, as it plays", as_played(1)),
    (4, "Two waves, as they play", as_played(2)),
    (4, "Supersaw, as it plays", as_played(3)),
    (5, "Acid, on a pad", same_engine(1)),
    (5, "Two waves, on a pad", same_engine(2)),
    (5, "Supersaw, on a pad", same_engine(3)),
    (5, "Drums and bass, on a pad", with_drums(4, 5, 0.9)),
    (5, "How long that takes", lasts(9, 30_000)),
    (6, "Chances over 8 rounds", t_chance),
    (7, "A line written on the page", t_file),
    (8, "Muted, the bass isn't rendered", t_muted),
    (13, "The generator, and the memory left", t_heap),
    (9, "A steady tone during a render", t_tone),
    (9, "The sound meanwhile", sound_held(10)),
    (10, "Through the delay: acid", through(8, 10, 1, True)),
    (10, "Through the delay: heaviest drums and bass", through(9, 10, 4, False)),
    (10, "The sound meanwhile", sound_held(11, 12)),
    (11, "Through the filter: two waves", through(10, 11, 2, True)),
    (11, "The sound meanwhile", sound_held(13)),
    (12, "Effects off: dry again", t_dry_again),
    (12, "Silence at the end", t_silence),
]

if __name__ == "__main__":
    try:
        kit.main(__doc__)
    except (Stop, OSError) as x:
        sys.exit(f"STOP: {x}")
