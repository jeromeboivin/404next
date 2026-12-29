#!/usr/bin/env python3
"""The card of 3.10's test on the machine (docs/plans/hardware-test-3.10.md). The programs of the later tests share its first half.

  python3 card.py                prepares the card, then, run again after the robot, reads the results
  python3 card.py again          puts the test card back as it was at first, to run the robot again
  python3 card.py restore        puts the sounds from before back, and keeps 3.10
  python3 card.py restore 3.00   puts the sounds from before and 3.00 back
  --card FOLDER                  the card, if it isn't found alone

The script's folder holds 3.10/, 3.00/, robot/ (what presses the buttons: a BROWSER.BIN for tests, and its script), test/ (the
test card's content) and expected/ (what the same robot gives in the emulator); it writes backups/ and results/ there. It
touches neither /LIBRARY nor anything else on the card than ROLAND, 404NEXT, BKUP and the update file, and erases nothing
whose copy it hasn't checked first.
"""
import argparse
import filecmp
import json
import os
import secrets
import shutil
import struct
import subprocess
import sys
from pathlib import Path

try:
    import numpy as np
except ImportError:
    sys.exit("STOP: numpy is missing (sudo apt install python3-numpy).")

HERE = Path(__file__).resolve().parent
UPDATE = "sp404sx_up.bin"
MARK = "404NEXT/TEST310.TXT"
FOLDERS = ["ROLAND", "404NEXT", "BKUP"]
SMPL = "ROLAND/SP-404SX/SMPL"
PTN = "ROLAND/SP-404SX/PTN"
MS = 44.1


class Stop(Exception):
    pass


# --- files ------------------------------------------------------------------------------------------------------------

def files(d):
    return sorted(p.relative_to(d) for p in d.rglob("*") if p.is_file()) if d.exists() else []


def same(a, b):
    return files(a) == files(b) and all(filecmp.cmp(a / f, b / f, shallow=False) for f in files(a))


def copy(a, b):
    """The content of folder a into b."""
    b.mkdir(parents=True, exist_ok=True)
    for d in sorted(p for p in a.rglob("*") if p.is_dir()):
        (b / d.relative_to(a)).mkdir(parents=True, exist_ok=True)
    for f in files(a):
        shutil.copyfile(a / f, b / f)


def replace(source, card, keep=()):
    """The card's three folders become source's."""
    for d in FOLDERS:
        (card / d).mkdir(exist_ok=True)
        for f in files(card / d):
            if f"{d}/{f}" not in keep:
                (card / d / f).unlink()
        # An empty folder too many in /BKUP would be a backup too many.
        for v in sorted((p for p in (card / d).rglob("*") if p.is_dir()), reverse=True):
            if not any(v.iterdir()) and not (source / d / v.relative_to(card / d)).is_dir():
                v.rmdir()
        copy(source / d, card / d)
    os.sync()
    for d in FOLDERS:
        for f in files(source / d):
            if not filecmp.cmp(source / d / f, card / d / f, shallow=False):
                raise Stop(f"{d}/{f} is badly written on the card. Run the same command again.")


def put(a, b):
    shutil.copyfile(a, b)
    os.sync()
    if not filecmp.cmp(a, b, shallow=False):
        raise Stop(f"{b.name} is badly written on the card. Run the same command again.")


def find(folder):
    if folder:
        cards = [Path(folder)]
    else:
        user = os.environ.get("USER", "-")
        roots = [Path("/run/media") / user, Path("/media") / user, Path("/Volumes")]
        cards = [c for r in roots if r.is_dir() for c in sorted(r.iterdir())]
    cards = [c for c in cards if (c / SMPL / "PAD_INFO.BIN").is_file()]
    if not cards:
        raise Stop("no card formatted by the SP-404. Put it in the computer, open it once, then run this again.")
    if len(cards) > 1:
        raise Stop("several cards: " + ", ".join(map(str, cards)) + ". Add --card FOLDER.")
    return cards[0]


def eject(card, given):
    os.sync()
    if not given:
        dev = subprocess.run(["findmnt", "-n", "-o", "SOURCE", "--mountpoint", str(card)], capture_output=True, text=True)
        if dev.returncode == 0:
            r = subprocess.run(["udisksctl", "unmount", "-b", dev.stdout.strip()], capture_output=True)
            if r.returncode == 0:
                print("The card is ejected: you can take it out.")
                return
    print("Eject the card before you take it out.")


# --- the sounds -------------------------------------------------------------------------------------------------------

def record(info, pad):
    return info[pad * 32:pad * 32 + 32]


def sound(path):
    """A pad's frames (two columns, even in mono)."""
    data = path.read_bytes()
    channels = struct.unpack("<H", data[22:24])[0]
    v = np.frombuffer(data[512:512 + (len(data) - 512) // 2 * 2], "<i2").astype(float)
    v = v[:len(v) // channels * channels].reshape(-1, channels)
    return np.repeat(v, 2, axis=1) if channels == 1 else v


def take(path):
    """What the robot recorded: an ordinary stereo WAV."""
    return np.frombuffer(path.read_bytes()[44:], "<i2").astype(float).reshape(-1, 2)


def peaks(s, n=2205):
    """The highest point of each 50 ms."""
    return np.abs(s).max(axis=1)[:len(s) // n * n].reshape(-1, n).max(axis=1)


def jump(s):
    """The largest difference between a frame and the next: what a click makes."""
    return np.abs(np.diff(s, axis=0)).max()


def start(s):
    """The first frame of the first sound: above 2 % of the highest."""
    m = np.abs(s).max(axis=1)
    return int(np.argmax(m > m.max() * 0.02)) if m.max() > 0 else None


def offsets(s, r):
    """s against r, 100 ms by 100 ms: how late each is (in frames), and the difference in level (dB)."""
    n, margin = 4410, 1323
    lags, levels, floor = [], [], np.abs(r).max() * 0.01
    s, r = s.sum(axis=1), r.sum(axis=1)
    for i in range(0, min(len(s), len(r)) - n + 1, n):
        a = r[i:i + n]
        lo, hi = max(0, i - margin), min(len(s), i + n + margin)
        b = s[lo:hi]
        ra, rb = np.sqrt((a ** 2).mean()), np.sqrt((s[i:i + n] ** 2).mean())
        if ra < floor and rb < floor:
            continue
        levels.append(20 * np.log10(max(rb, 1) / max(ra, 1)))
        if ra >= floor:
            size = 1 << int(np.ceil(np.log2(len(b) + n)))
            c = np.fft.irfft(np.fft.rfft(b, size) * np.conj(np.fft.rfft(a, size)), size)[:len(b) - n + 1]
            total = np.concatenate([[0], np.cumsum(b ** 2)])
            c = c / np.sqrt(np.maximum(total[n:] - total[:-n], 1) * (a ** 2).sum())
            k = int(np.argmax(c))
            lags.append((lo + k - i, c[k]))
    return np.array(lags).reshape(-1, 2), np.array(levels)


def compare(s, r, ms=4.0):
    """What tells s from the expected r, both set to begin together. Empty if nothing would be heard."""
    lags, levels = offsets(s, r)
    said = []
    if not len(lags):
        return ["silent"]
    sure = lags[lags[:, 1] > 0.6]
    late = np.abs(sure[:, 0]) > ms * MS
    if len(sure) < 0.9 * len(lags):
        said.append(f"{len(lags) - len(sure)} tenths of a second out of {len(lags)} aren't like what was expected")
    if late.sum() > 0.03 * max(len(sure), 1):
        said.append(f"{late.sum()} tenths of a second out of place, by up to {np.abs(sure[:, 0]).max() / MS:.0f} ms")
    median = float(np.median(levels))
    if abs(median) > 1.5:
        said.append(f"level {median:+.1f} dB")
    far = np.abs(levels - median) > 3
    if far.sum() > 0.05 * len(levels):
        said.append(f"{far.sum()} tenths of a second out of {len(levels)} too loud or too soft")
    return said


def holes(s):
    """The silences longer than 1.5 ms in the middle of a sound that doesn't stop."""
    n = 64
    m = np.abs(s).max(axis=1)[:len(s) // n * n].reshape(-1, n).max(axis=1)
    high, low = m.max() * 0.05, max(m.max() * 0.0005, 2)
    empty = [i for i in range(8, len(m) - 8) if m[i] <= low and m[i - 8:i].max() > high and m[i + 1:i + 9].max() > high]
    return [i * n / 44100 for i in empty]


def cuts(s):
    """The complete silences longer than 1.5 ms that cut a sound short: one that dies away by itself gets softer first."""
    m = np.abs(s).max(axis=1)
    edges = np.flatnonzero(np.diff(np.concatenate([[1], m > 0, [1]]).astype(int)))
    return [a / 44100 for a, b in zip(edges[::2], edges[1::2]) if b - a > 66 and a > 16 and m[a - 16:a].max() > m.max() * 0.02]


# --- the tests --------------------------------------------------------------------------------------------------------

OK, WRONG, NONE, KNOWN = "OK", "DIFFERENT", "not done", "KNOWN"

# What the display shows, in the robot's notes (the segments: scripts/robot-script.py).
SEGMENTS = {0: " ", 0x3F: "0", 0x06: "1", 0x5B: "2", 0x4F: "3", 0x66: "4", 0x6D: "5", 0x7D: "6", 0x07: "7", 0x7F: "8", 0x6F: "9",
            0x77: "A", 0x7C: "b", 0x39: "C", 0x58: "c", 0x5E: "d", 0x79: "E", 0x71: "F", 0x04: "i", 0x38: "L", 0x54: "n",
            0x5C: "o", 0x73: "P", 0x50: "r", 0x78: "t", 0x3E: "U", 0x40: "-", 0x3D: "G"}


class Notes:
    """ROBOT.OUT: the parts begun, the failures, the levels measured, the clocks, the processor's load, the memory left, and whether the robot reached its end."""

    def __init__(self, path):
        data = path.read_bytes() if path.is_file() else b""
        self.there = data[:4] == b"RBO1" and len(data) > 8
        self.parts, self.failed, self.levels, self.clocks, self.loads, self.heap, self.ended, self.stopped = [], {}, {}, {}, {}, {}, False, False
        self.tasks = {}
        for i in range(8, len(data) - 7, 8):
            op, a, n, v = struct.unpack(">BBHI", data[i:i + 8])
            if op == 10:
                self.parts.append(a)
            elif op == 7:
                self.levels.setdefault(a, []).append(v)
            elif op == 14:
                self.clocks.setdefault(a, []).append(v)
            elif op == 17:
                self.loads.setdefault(a, []).append(v)
            elif op == 18:
                self.tasks.setdefault(a, []).append(v)
            elif op == 15:
                self.heap[a] = v
            elif op == 13 and a:
                self.stopped = True
            elif op == 13:
                self.ended = True
            elif self.parts:
                seen = "".join(SEGMENTS.get(v >> k & 0x7F, "?") for k in (16, 8, 0))
                what = {4: f'the display showed "{seen}"', 6: "no memory" if v == 1 else "card badly written",
                        8: f'could not leave the menu ("{seen}")'}.get(op, f"code {op}")
                self.failed[self.parts[-1]] = f"the robot stopped at step {n}: {what}"


class Reading:
    def __init__(self, card):
        self.card, self.expected = card, HERE / "expected"
        self.info = (card / SMPL / "PAD_INFO.BIN").read_bytes()
        self.notes = Notes(card / "404NEXT" / "ROBOT.OUT")

    def take(self, n):
        """What the robot recorded, and what was expected."""
        f = self.card / "404NEXT" / f"ROBOT{n}.WAV"
        return (take(f), take(self.expected / "404NEXT" / f"ROBOT{n}.WAV")) if f.is_file() else None

    def pad(self, n):
        """The pad of E, or of J if the bank button was pressed once too often."""
        for letter, first in (("E", 48), ("J", 108)):
            f = self.card / SMPL / f"{letter}{n:07d}.WAV"
            if f.is_file():
                return f, record(self.info, first + n - 1), f"{letter}{n}"
        return None

    def ref(self, n):
        return sound(self.expected / "pads" / f"E{n}.WAV"), (self.expected / "pads" / f"E{n}.TXT").read_text()


def t_load(r):
    """All that backup 1 holds came back: the sounds, the patterns, the settings."""
    before = HERE / "test"
    names = [f"{SMPL}/{f}" for f in files(r.expected / SMPL) if f.suffix == ".WAV"]
    names += [f"{PTN}/PTN0000{n}.BIN" for n in (1, 2, 3)] + [f"{SMPL}/SIDECHN.BIN", f"{SMPL}/CHROMA.BIN", f"{SMPL}/CHOP.BIN"]
    wrong = [n for n in names if not (r.card / n).is_file() or not filecmp.cmp(r.card / n, r.expected / n, shallow=False)]
    # The files of all the pads: only banks A to D, the others are used later. Not the drums' settings, which the robot changes
    # later on: that their pattern came back is what E11 plays.
    for name, a, b in ((f"{SMPL}/PAD_INFO.BIN", 0, 48 * 32), (f"{SMPL}/VARISPD.BIN", 4, 4 + 96), (f"{SMPL}/PAN.BIN", 4, 4 + 96),
                       (f"{SMPL}/MUTEGRP.BIN", 4, 4 + 96)):
        read = (r.card / name).read_bytes()[a:b] if (r.card / name).is_file() else b""
        if read != (r.expected / name).read_bytes()[a:b]:
            wrong.append(name)
    if not wrong:
        return OK, "sounds, patterns, sidechain and speeds came back"
    if filecmp.cmp(r.card / SMPL / "A0000001.WAV", before / SMPL / "A0000001.WAV", shallow=False):
        return NONE, ""
    return WRONG, ", ".join(n.split("/")[-1] for n in wrong)


def t_save(r):
    """Backup 2 holds what the card had at that moment."""
    f = [p for p in (r.card / "BKUP" / "BKUP2").glob("*") if p.is_file()] if (r.card / "BKUP" / "BKUP2").is_dir() else []
    if not f:
        return NONE, ""
    swap = bytes(((x & 0x55) << 1) | ((x & 0xAA) >> 1) for x in range(256))
    read = b"".join(p.read_bytes() for p in sorted(f)).translate(swap)
    before = HERE / "test"
    names = [f"{SMPL}/{n}" for n in files(before / SMPL) if str(n) != "STPINFO.BIN"]
    names += [f"{PTN}/{n}" for n in files(before / PTN)] + ["404NEXT/DRUMS.BIN"]
    wrong = [n for n in names if (before / n).read_bytes() not in read]
    return (WRONG, "missing: " + ", ".join(n.split("/")[-1] for n in wrong)) if wrong else (OK, f"{len(names)} files in it")


def render(n):
    def t(r):
        p = r.pad(n)
        if not p:
            return NONE, ""
        f, rec, name = p
        s, (e, settings) = sound(f), r.ref(n)
        said = []
        bpm = struct.unpack(">I", rec[28:32])[0] / 10
        if rec[8:].hex() != settings[16:].strip() or rec[:8].hex() != settings[:16]:
            said.append(f"the pad's settings or length differ ({bpm:.0f} BPM)")
        if len(s) != len(e):
            return WRONG, "; ".join(said + [f"{len(s)} frames long instead of {len(e)}"])
        d = start(s)
        if d is None:
            return WRONG, "silent"
        if abs(d - start(e)) > 2 * MS:
            said.append(f"the first sound comes at {d / MS:.1f} ms instead of {start(e) / MS:.1f}")
        # The loop's seam: the jump from the last frame to the first.
        seam, seam0 = np.abs(s[0] - s[-1]).max(), np.abs(e[0] - e[-1]).max()
        if seam > seam0 + 0.05 * np.abs(e).max():
            said.append(f"a click at the loop's seam ({seam:.0f})")
        said += compare(s, e)
        return (WRONG, "; ".join(said)) if said else (OK, f"{name}, {len(s) / 44100:.2f} s, first sound at {d / MS:.1f} ms")
    return t


def t_cancel(r):
    if r.pad(5) or (r.card / SMPL / "RENDER.TMP").exists():
        return WRONG, "the cancelled render left something"
    return (OK, "E5 stayed empty") if r.pad(1) else (NONE, "")


def resample(n, effect=False):
    def t(r):
        p = r.pad(n)
        if not p:
            return NONE, ""
        s, e = sound(p[0]), r.ref(n)[0]
        d, d0 = start(s), start(e)
        if d is None:
            return WRONG, "silent"
        said = []
        if d > 12 * MS or d < 1:
            said.append(f"the first sound comes at {d / MS:.1f} ms (expected: {d0 / MS:.1f})")
        s, e = s[d:], e[d0:]
        if len(s) < 3 * 44100:
            said.append(f"too short ({len(s) / 44100:.1f} s)")
        m = min(len(s), len(e)) - 4410
        if effect:
            dry = r.ref(6)[0]
            dry = dry[start(dry):]
            m = min(m, len(dry))
            _, levels = offsets(s[:m], dry[:m])
            if len(levels) and np.median(np.abs(levels)) < 0.5:
                said.append("the effect isn't heard in the pad")
        else:
            said += compare(s[:m], e[:m], 6.0)
        return (WRONG, "; ".join(said)) if said else (OK, f"{p[2]}, {len(s) / 44100:.1f} s, first sound at {d / MS:.1f} ms")
    return t


def t_heavy(r):
    p = r.pad(8)
    if not p:
        return NONE, ""
    s = sound(p[0])
    if start(s) is None:
        return WRONG, "silent"
    h = holes(s)
    if len(s) < 5 * 44100:
        return WRONG, f"too short ({len(s) / 44100:.1f} s)"
    if h:
        return WRONG, f"{len(h)} holes in the sound, the first at {h[0]:.2f} s"
    return OK, f"{p[2]}, {len(s) / 44100:.1f} s, no hole"


def t_steps(r):
    f = r.card / PTN / "PTN00004.BIN"
    if not f.is_file():
        return NONE, ""
    return (OK, "pattern A4 is the expected one") if f.read_bytes() == (r.expected / PTN / "PTN00004.BIN").read_bytes() else (
        WRONG, "pattern A4 isn't the expected one: do it once more before you conclude")


def t_drums(r):
    p = r.pad(11)
    if not p:
        return NONE, ""
    s, e = sound(p[0]), r.ref(11)[0]
    if len(s) != len(e):
        return WRONG, f"{len(s)} frames long instead of {len(e)}"
    said = compare(s, e)
    return (WRONG, "; ".join(said)) if said else (OK, f"{p[2]}, {len(s) / 44100:.2f} s")


def t_sidechain(n):
    def t(r):
        p = r.take(n)
        if not p:
            return NONE, ""
        said = []

        def measure(c):
            before, hit = float(np.median(c[:7])), int(np.argmax(c))
            return before, c[hit:hit + 20].min() / max(before, 1), float(np.median(c[-10:])) / max(before, 1), hit
        (before, low, back, hit), (before0, low0, _, _) = measure(peaks(p[0])), measure(peaks(p[1]))
        if before < before0 / 2:
            return WRONG, "the held sound isn't heard"
        if not low0 / 2 < low < low0 * 2:
            said.append(f"the held sound goes down to {low:.0%} of its level instead of {low0:.0%}")
        if back < 0.8:
            said.append(f"it only comes back to {back:.0%}")
        after = p[0][(hit + 7) * 2205:]
        if len(after) > 4410 and jump(after) > 1.5 * jump(p[0][:7 * 2205]):
            said.append("a click while it comes back")
        return (WRONG, "; ".join(said)) if said else (OK, f"goes down to {low:.0%}, comes back to {back:.0%}, no click")
    return t


def t_runs(n):
    def t(r):
        p = r.take(n)
        if not p:
            return NONE, ""
        s, e = p
        c, said = peaks(s, 8820), []
        if c.min() < 0.1 * peaks(e, 8820).min():
            return WRONG, "the drums stop"
        off = 10 * np.log10((s ** 2).mean() / (e ** 2).mean())
        if abs(off) > 3:
            said.append(f"level {off:+.1f} dB")
        if jump(s) > 1.5 * jump(e):
            said.append("a click")
        if len(cuts(s)) > len(cuts(e)):
            said.append(f"the sound is cut at {cuts(s)[0]:.2f} s")
        return (WRONG, "; ".join(said)) if said else (OK, "they play all along, no click")
    return t


def t_silent(names, held=None):
    """Nothing may sound any more at the moments named; something must sound during `held`."""
    def t(r):
        seen = [v for n in names for v in r.notes.levels.get(n, [])]
        if not seen:
            return NONE, ""
        if held and not max(r.notes.levels.get(held, [0])) > 50:
            return WRONG, "the held key isn't heard: nothing is proved"
        left = [v for v in seen if v > 4]
        return (WRONG, f"some sound is left {len(left)} times out of {len(seen)} (level {max(left)})") if left else (
            OK, f"silence {len(seen)} times out of {len(seen)}")
    return t


def t_audition(r):
    p = r.take(5)
    if not p:
        return NONE, ""
    s, e = p
    if start(s) is None:
        return WRONG, "silent"
    s, e = s[start(s):], e[start(e):]
    m = min(len(s), len(e)) - 4410
    said = compare(s[:m], e[:m], 6.0)
    return (WRONG, "; ".join(said)) if said else (OK, "the whole file is heard")


def t_loaded(r):
    p = r.pad(12)
    if not p:
        return NONE, ""
    s, e = sound(p[0]), r.ref(12)[0]
    return (OK, f"{p[2]}, identical to the file") if s.shape == e.shape and (s == e).all() else (WRONG, "the pad doesn't have the file's sound")


def t_fast(r):
    """Fast but human playing; if it leaves notes on a card that part 11 overloads, it is the same fault."""
    v, detail = t_silent([5], 2)(r)
    return (KNOWN, detail + ", as in part 11: the card is slow") if v == WRONG and t_overload(r)[0] == KNOWN else (v, detail)


def t_overload(r):
    n = r.notes
    if 11 not in n.parts:
        return NONE, ""
    if n.stopped:
        return NONE, "the robot was stopped by CANCEL"
    if not n.ended:
        return KNOWN, "the machine no longer answered: the known fault, with this card"
    if max(n.levels.get(9, [0])) > 4:
        return KNOWN, "notes still sounded 13 seconds later: the known fault, with this card"
    if max(n.levels.get(7, [0]) + n.levels.get(8, [0])) > 4:
        return KNOWN, "notes hung on for a few seconds, then silence: the known fault, with this card"
    return OK, "no freeze, then silence"


# The robot's part, the name, the check.
TESTS = [
    (1, "Backup, Save", t_save),
    (1, "Backup, Load", t_load),
    (2, "Render E1", render(1)),
    (2, "Render E2, the same", render(2)),
    (2, "Render E3, long stereo at 200 BPM", render(3)),
    (2, "Render E4, chords and slices", render(4)),
    (2, "Cancelled render (E5)", t_cancel),
    (3, "Resample E6, with the pattern", resample(6)),
    (3, "Resample E7, over a pattern", resample(7)),
    (4, "Resample E8, all at once", t_heavy),
    (5, "Resample E9, with an effect", resample(9, True)),
    (6, "Pattern A4, step by step", t_steps),
    (6, "Drums on E11", t_drums),
    (7, "Sidechain", t_sidechain(1)),
    (7, "Sidechain, DELAY on", t_sidechain(2)),
    (7, "Sidechain off, A3 let go", t_silent([1])),
    (8, "Keyboard: another page, MARK", t_silent([3, 4], 2)),
    (8, "Keyboard: fast playing", t_fast),
    (9, "Drums, while the CTRLs turn", t_runs(3)),
    (9, "Drums, away from their page", t_runs(4)),
    (9, "Drums stopped", t_silent([6])),
    (10, "Library: audition", t_audition),
    (10, "Library: load onto E12", t_loaded),
    (11, "Overload, very fast playing", t_overload),
]


# --- the steps --------------------------------------------------------------------------------------------------------

def state(save, **change):
    """How far the test is, kept with the copy of the sounds."""
    f = save / "state.json"
    s = json.loads(f.read_text()) if f.is_file() else {}
    if change:
        s.update(change)
        f.write_text(json.dumps(s, ensure_ascii=False, indent=1))
    return s


def saw_fin():
    if input("Did the machine show Fin? [y/n] ").strip().lower()[:1] != "y":
        raise Stop("then put the card back in the machine and switch it on: UPd, then Fin. Nothing is changed.")


RUN = ("On the machine, with its power supply:\n"
       "  1. Turn the volume down, put the card in, switch on. Wait a few seconds.\n"
       "  2. SHIFT + SUB PAD, and leave it alone: the robot plays by itself, 6 to 10 minutes.\n"
       "     CANCEL stops it.\n"
       "  3. At the end the display shows End (or E and a digit), or bLc if the machine froze. Switch off,\n"
       "     put the card back in the computer and run again: python3 card.py")


def robot_card(card):
    """The test card, 3.10, and the robot in place of 3.10's BROWSER.BIN (which it contains)."""
    replace(HERE / "test", card, keep={MARK})
    for d in ("3.10", "robot"):
        for f in files(HERE / d / "404NEXT"):
            put(HERE / d / "404NEXT" / f, card / "404NEXT" / f)


def install(card, save):
    robot_card(card)
    put(HERE / "3.10" / UPDATE, card / UPDATE)
    state(save, step="install")
    print("\nREADY. On the machine, with its power supply:\n"
          "  1. Put the card in, switch on. The display shows UPd, then Fin. Never switch off during UPd.\n"
          "  2. Switch off, put the card back in the computer and run again: python3 card.py")


def prepare(card):
    if not (card / "404NEXT").is_dir():
        print("(404Next isn't on this card yet.)")
    if (card / UPDATE).exists():
        raise Stop(f"there is already a {UPDATE} on the card. Take it off first; nothing is changed.")
    size = sum((card / d / f).stat().st_size for d in FOLDERS for f in files(card / d))
    need = sum(f.stat().st_size for f in (HERE / "test").rglob("*") if f.is_file()) * 3
    if shutil.disk_usage(HERE).free < size + 500_000_000:
        raise Stop(f"not enough room on the computer to copy the card ({size >> 20} MB). Nothing is changed.")
    if shutil.disk_usage(card).free + size < need:
        raise Stop(f"the card needs {need >> 20} MB free. Nothing is changed.")
    name = secrets.token_hex(4)
    save = HERE / "backups" / name
    tmp = save.with_suffix(".incomplete")
    print(f"Copying your sounds to the computer ({size >> 20} MB)...")
    for d in FOLDERS:
        (card / d).mkdir(exist_ok=True)
        copy(card / d, tmp / d)
        if not same(card / d, tmp / d):
            raise Stop(f"the copy of {d} differs from the card. The card isn't changed.")
    os.sync()
    tmp.rename(save)
    state(save, step="copy", tests={})
    (card / MARK).write_text(name + "\n")
    os.sync()
    print("Copy checked. Putting the test on the card...")
    install(card, save)


def read(card, save):
    res = HERE / "results" / save.name
    res.mkdir(parents=True, exist_ok=True)
    r = Reading(card)
    n = r.notes
    if not n.there:
        print("\nThe robot hasn't played yet.\n" + RUN)
        return
    done, part = {}, None
    print()
    for p, name, test in TESTS:
        if p != part:
            print(f"Part {p}" + (f": {n.failed[p]}" if p in n.failed else ""))
            part = p
        try:
            v, detail = test(r)
        except (OSError, ValueError, IndexError, struct.error) as x:
            v, detail = WRONG, f"can't be read: {x}"
        if v == NONE and p in n.parts and not n.stopped:        # begun, and nothing came of it
            v = WRONG
            detail = detail or "nothing was recorded"
        done[name] = [v, detail]
        print(f"  {v:<10} {name}{': ' + detail if detail else ''}")
    state(save, tests=done)
    for d in (SMPL, PTN):
        copy(card / d, res / d)
    for f in files(card / "404NEXT"):
        if f.name == "DRUMS.BIN" or f.name.startswith("ROBOT") and f.suffix in (".OUT", ".WAV"):
            shutil.copyfile(card / "404NEXT" / f, res / f.name)
    # The robot is done: the real BROWSER.BIN takes its place, for the listening.
    put(HERE / "3.10/404NEXT/BROWSER.BIN", card / "404NEXT/BROWSER.BIN")
    (card / "404NEXT/ROBOT.IN").unlink(missing_ok=True)
    missing = [k for k, v in done.items() if v[0] == NONE]
    wrong = [k for k, v in done.items() if v[0] in (WRONG, KNOWN)]
    print()
    if n.stopped:
        print("The robot was stopped by CANCEL.")
    elif not n.ended:
        print(f"The robot didn't reach its end: the machine froze, or was switched off, during part {n.parts[-1]}.")
    if wrong:
        print(f"{len(wrong)} to look into. Everything is kept in {res}.")
    if missing:
        print(f"Not done: {', '.join(missing)}.")
    if wrong or missing:
        print("To run the robot again: python3 card.py again")
    else:
        print("All that the robot checks is good. What is left is the short listening in CHECKLIST.md, then: python3 card.py restore")


def again(card, save):
    if state(save).get("step") != "tests":
        raise Stop("the installation isn't finished: run python3 card.py first. Nothing is changed.")
    print("Putting the test back on the card...")
    robot_card(card)
    print("READY. " + RUN)


def go_on(card, save):
    s = state(save).get("step")
    if s == "copy":
        print("Putting the test on the card was interrupted: going on with it.")
        install(card, save)
    elif s == "install":
        saw_fin()
        if (card / UPDATE).exists():
            (card / UPDATE).unlink()
        state(save, step="tests")
        print("The update file is off the card, which is ready.\n" + RUN)
    elif s == "tests":
        read(card, save)
    elif s == "back":
        saw_fin()
        if (card / UPDATE).exists():
            (card / UPDATE).unlink()
        (card / MARK).unlink()
        state(save, step="done")
        print("Done: the machine is in 3.00 and the card has your sounds.")
    else:
        restore(card, save, state(save)["version"])


def restore(card, save, version):
    if state(save).get("step") == "tests":
        read(card, save)
    state(save, step="restore", version=version)
    print("Putting your sounds back...")
    replace(save, card, keep={MARK})
    for f in files(card / "404NEXT"):
        if f.suffix == ".PLG":
            (card / "404NEXT" / f).unlink()
    for f in files(HERE / version / "404NEXT"):
        put(HERE / version / "404NEXT" / f, card / "404NEXT" / f)
    if version == "3.00":
        put(HERE / "3.00" / UPDATE, card / UPDATE)
        state(save, step="back")
        print("Your sounds are back. Switch the machine on with the card: UPd, then Fin. Switch off, then run a last time:\n"
              "  python3 card.py")
    else:
        if (card / UPDATE).exists():
            (card / UPDATE).unlink()
        (card / MARK).unlink()
        state(save, step="done")
        print("Done: the card has your sounds, and 3.10 stays installed.")
    print(f"The copy of your sounds stays in {save}.")


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("what", nargs="?", choices=["restore", "again"])
    a.add_argument("version", nargs="?", choices=["3.10", "3.00"], default="3.10")
    a.add_argument("--card")
    o = a.parse_args()
    card = find(o.card)
    print(f"Card: {card}")
    mark = card / MARK
    if not mark.is_file():
        if o.what:
            raise Stop("this isn't the test card: nothing to put back, nothing is changed.")
        prepare(card)
    else:
        save = HERE / "backups" / mark.read_text().strip()
        if not (save / "state.json").is_file():
            raise Stop(f"the copy of this card isn't in {save}. Nothing is changed.")
        if o.what == "again":
            again(card, save)
        elif o.what:
            restore(card, save, o.version)
        else:
            go_on(card, save)
    eject(card, o.card)


if __name__ == "__main__":
    try:
        main()
    except (Stop, OSError) as x:
        sys.exit(f"STOP: {x}")
