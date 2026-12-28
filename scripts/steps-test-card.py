#!/usr/bin/env python3
"""The card of the steps' test on the machine (docs/plans/hardware-test-steps.md).

  python3 card.py                prepares the card, then, run again after the robot, reads the results
  python3 card.py again          puts the test card back as it was at first, to run the robot again
  python3 card.py restore        puts the card back as it was before the test
  python3 card.py restore keep   the same, with the new STEPS.PLG
  --card FOLDER                  the card, if it isn't found alone

The script's folder holds test/ (the test card's content, robot included), expected/ (what the same robot gives in the
emulator), STEPS.PLG and common.py (scripts/hardware-test-3.10.py); it writes backups/ and results/ there. It touches neither
/LIBRARY nor anything else on the card than ROLAND, 404NEXT and BKUP, and erases nothing whose copy it hasn't checked first.
"""
import argparse
import hashlib
import json
import os
import secrets
import shutil
import sys
from collections import Counter
from pathlib import Path

try:
    import numpy as np
except ImportError:
    sys.exit("STOP: numpy is missing (sudo apt install python3-numpy).")

import common
from common import FOLDERS, NONE, OK, PTN, UPDATE, WRONG, Notes, Stop, copy, eject, files, find, put, replace, same, state

HERE = Path(__file__).resolve().parent
MARK = "404NEXT/TESTSTEP.TXT"
common.SEGMENTS.update({0x63: "°", 0x6B: "ō", 0x48: "=", 0x08: "_"})
RUN = ("On the machine: turn the volume down, put the card in, switch on, wait a few seconds, then SHIFT + SUB PAD.\n"
       "Leave it alone for about 4 minutes, until End (or E and a digit). Switch off, put the card back and run again:\n"
       "  python3 card.py")
A1, A2 = 47, 48                 # their notes in a pattern


# --- what the robot heard ---------------------------------------------------------------------------------------------

def clicks(s, hz, threshold=0.15):
    """The clicks of this pitch: when they begin (ms) and their level. The threshold is a part of the loudest."""
    n = 44
    v = s[:len(s) // n * n, 0].reshape(-1, n)
    t = np.arange(n) * 2 * np.pi * hz / 44100
    force = np.hypot(v @ np.cos(t), v @ np.sin(t)) * 2 / n
    if force.max() < 50:
        return np.array([]), np.array([])
    loud = force > force.max() * threshold
    starts = [i for i in np.flatnonzero(loud) if not loud[max(0, i - 4):i].any()]
    return np.array(starts, float), np.array([force[i:i + 9].max() for i in starts])


class Reading:
    def __init__(self, card):
        self.card, self.expected = card, HERE / "expected"
        self.notes = Notes(card / "404NEXT/ROBOT.OUT")

    def take(self, n, hz=1500, threshold=0.15):
        f = f"404NEXT/ROBOT{n}.WAV"
        if not (self.card / f).is_file():
            return None
        return tuple(clicks(common.take(d / f), hz, threshold) for d in (self.card, self.expected))

    def pattern(self, n):
        """A pattern's notes: when, then the record's bytes without the delay. And what was expected."""
        both = []
        for d in (self.card, self.expected):
            f = d / PTN / f"PTN{n:05d}.BIN"
            if not f.is_file():
                return None
            data, t, notes = f.read_bytes(), 0, []
            for i in range(0, len(data) - 7, 8):
                r = data[i:i + 8]
                if r[1] == 0x8C:
                    break
                if r[1] < 0x80:
                    # Bit 6 of the channel only says that 1.07 recorded the note.
                    notes.append((t, r[1], r[2] & 0x3F, r[3], r[4], r[5], r[6] << 8 | r[7]))
                t += r[0]
            both.append(notes)
        return both


def apart(t, t0):
    """The largest difference (ms) between two rows of clicks, set to begin together."""
    return float(np.abs((t - t[0]) - (t0 - t0[0])).max())


def same_rhythm(p, tolerance=6):
    """Empty if the clicks come when they do in the emulator."""
    (t, _), (t0, _) = p
    if not len(t):
        return "silent"
    if len(t) != len(t0):
        return f"{len(t)} hits instead of {len(t0)}"
    e = apart(t, t0)
    return f"a hit out of place by {e:.0f} ms" if e > tolerance else ""


def written(n, what):
    def t(r):
        m = r.pattern(n)
        if not m:
            return NONE, ""
        return (OK, what) if m[0] == m[1] else (WRONG, f"the saved pattern A{n} differs: {sorted(set(m[0]) ^ set(m[1]))[:4]}")
    return t


def t_levels(r):
    p = r.take(1)
    if not p:
        return NONE, ""
    said = same_rhythm(p)
    if said:
        return WRONG, said
    v = p[0][1]
    pc = [100 * v[i] / v[0] for i in range(3)]
    read = " / ".join(f"{x:.0f}" for x in pc) + " %"
    return (OK, read) if abs(pc[1] - 66) < 4 and abs(pc[2] - 33) < 4 else (WRONG, f"{read} instead of 100 / 66 / 33")


def t_live(r):
    """Three rounds: four hits at 100 %, four at 33 %, three at 66 %."""
    p = r.take(2)
    if not p:
        return NONE, ""
    said = same_rhythm(p)
    if said:
        return WRONG, said
    v = p[0][1]
    rounds = [v[:4], v[4:8], v[8:11]]
    pc = [100 * float(np.median(x)) / float(np.median(rounds[0])) for x in rounds]
    read = ", then ".join(f"{x:.0f} %" for x in pc)
    good = abs(pc[1] - 33) < 4 and abs(pc[2] - 66) < 4 and all(np.ptp(x) < 0.08 * v[0] for x in rounds)
    return (OK, f"{read}, without a restart") if good else (WRONG, f"{read} instead of 100, 33 and 66 %")


def t_beats(r):
    """A click on each beat, in a full pattern that the robot never stops changing."""
    p = r.take(3, threshold=0.4)        # the six other sounds, started over and over, make noises too
    if not p:
        return NONE, ""
    t, t0 = p[0][0], p[1][0]
    if len(t) < 4:
        return WRONG, f"{len(t)} beats heard instead of {len(t0)}"
    beat = float(np.median(np.diff(t0)))
    worst = float(np.abs(np.diff(t) - beat).max())
    if len(t) < len(t0) - 1 or worst > 6:
        return WRONG, f"{len(t)} beats out of {len(t0)}, the worst out of place by {worst:.0f} ms"
    return OK, f"{len(t)} regular beats, to within {worst:.0f} ms"


def t_played(r):
    """The hits of the steps changed while it plays are heard too."""
    p = r.take(3, 5000, 0.4)
    if not p:
        return NONE, ""
    n, n0 = len(p[0][0]), len(p[1][0])
    return (OK, f"{n} hits heard") if n0 * 0.5 <= n <= n0 * 1.5 else (WRONG, f"{n} hits heard, {n0} in the emulator")


def t_ratchets(r):
    p = r.take(4)
    if not p:
        return NONE, ""
    said = same_rhythm(p)
    return (WRONG, said) if said else (OK, f"{len(p[0][0])} hits, to within {apart(p[0][0], p[1][0]):.0f} ms")


def t_drawings(r):
    if 4 not in r.notes.parts:
        return NONE, ""
    return (WRONG, "") if 4 in r.notes.failed else (OK, "the 22 drawings are the expected ones")


def t_half(r):
    """Eight steps at 50 %, in the editor then in pattern mode: neither always nor never, and about half."""
    a, b = r.take(5), r.take(6)
    if not a or not b:
        return NONE, ""
    played, places = [len(x[0][0]) for x in (a, b)], 24        # eight steps, three rounds in six seconds
    read = f"{played[0]} hits out of {places} in the editor, {played[1]} in pattern mode"
    good = all(0 < j < places for j in played) and 0.22 < sum(played) / (2 * places) < 0.78
    return (OK, read) if good else (WRONG, read)


def t_never(r):
    """r 0: the plain hit, never the ratchet. P 0: never. Two hits a round are left."""
    p = r.take(7)
    if not p:
        return NONE, ""
    said = same_rhythm(p)
    return (WRONG, said) if said else (OK, f"{len(p[0][0])} hits, neither the ratchet nor the step at 0 %")


def t_over(r):
    m = r.pattern(6)
    if not m:
        return NONE, ""
    read, wanted = ([n for n in x if n[1] == A1] for x in m)
    added = [n for n in m[0] if n[1] == A2]
    lost = Counter((n[0], n[3]) for n in wanted) - Counter((n[0], n[3]) for n in read)
    if lost:
        return WRONG, f"notes or their probabilities are lost (tick, byte): {sorted(lost)[:4]}"
    return (OK, "the probabilities are kept") if added else (WRONG, "the note played over it isn't recorded")


def t_pages(r):
    if 7 not in r.notes.parts:
        return NONE, ""
    return (WRONG, "") if 7 in r.notes.failed else (OK, "CTRL 1, SHIFT + CTRL 1 and the length")


# The robot's part, the name, the check.
TESTS = [
    (1, "Levels 100 / 66 / 33 %", t_levels),
    (1, "Saved pattern, levels", written(2, "the levels are in the file")),
    (2, "Level changed while it plays", t_live),
    (2, "Fine setting", written(3, "100 on step 1, the rest as chosen")),
    (3, "Beat of a full pattern, changed fast", t_beats),
    (3, "Steps changed while it plays", t_played),
    (4, "The ratchets' drawings", t_drawings),
    (4, "The ratchets' sound", t_ratchets),
    (4, "Saved pattern, ratchets", written(4, "the ratchets are in the file")),
    (5, "Probability 50 %", t_half),
    (5, "Saved pattern, probabilities", written(5, "the probabilities are in the file")),
    (6, "Probability 0 %", t_never),
    (6, "Recorded over", t_over),
    (7, "Pages and pads 9 to 12", t_pages),
]


# --- the steps --------------------------------------------------------------------------------------------------------

def install(card, save):
    replace(HERE / "test", card, keep={MARK})
    state(save, step="tests")
    print("\nREADY. " + RUN)


def prepare(card):
    b = card / "404NEXT/BROWSER.BIN"
    if not b.is_file() or hashlib.sha256(b.read_bytes()).hexdigest() != (HERE / "BROWSER.SHA256").read_text().strip():
        raise Stop("this card doesn't have 404Next 3.10: the test needs 3.10 on the machine. Nothing is changed.")
    if (card / UPDATE).exists():
        raise Stop(f"there is a {UPDATE} on the card. Take it off first; nothing is changed.")
    if (card / common.MARK).exists():
        raise Stop("this is the card of 3.10's test. Finish that one first; nothing is changed.")
    size = sum((card / d / f).stat().st_size for d in FOLDERS for f in files(card / d))
    if shutil.disk_usage(HERE).free < size + 200_000_000:
        raise Stop(f"not enough room on the computer to copy the card ({size >> 20} MB). Nothing is changed.")
    if shutil.disk_usage(card).free < 50_000_000:
        raise Stop("the card needs 50 MB free. Nothing is changed.")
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
    print(f"Copy checked, in {save}. Putting the test on the card...")
    install(card, save)


def keep_results(card, save):
    """What the robot left, copied under a new number if it is new."""
    n = 1
    while (HERE / "results" / f"{save.name}-run-{n}").exists():
        n += 1
    old = HERE / "results" / f"{save.name}-run-{n - 1}"
    if n > 1 and (old / "404NEXT/ROBOT.OUT").read_bytes() == (card / "404NEXT/ROBOT.OUT").read_bytes() and \
            same(card / PTN, old / PTN):
        return old
    res = HERE / "results" / f"{save.name}-run-{n}"
    copy(card / PTN, res / PTN)
    (res / "404NEXT").mkdir(parents=True, exist_ok=True)
    for f in (card / "404NEXT").glob("ROBOT*"):
        if f.suffix in (".OUT", ".WAV"):
            shutil.copyfile(f, res / "404NEXT" / f.name)
    return res


def check(card):
    """The checks, shown. What each found."""
    r = Reading(card)
    n, done, part = r.notes, {}, None
    for p, name, test in TESTS:
        if p != part:
            print(f"Part {p}" + (f": {n.failed[p]}" if p in n.failed else ""))
            part = p
        try:
            v, detail = test(r)
        except (OSError, ValueError, IndexError) as x:
            v, detail = WRONG, f"can't be read: {x}"
        if v == NONE and p in n.parts and not n.stopped:        # begun, and nothing came of it
            v, detail = WRONG, detail or "nothing was recorded"
        done[name] = [v, detail]
        print(f"  {v:<10} {name}{': ' + detail if detail else ''}")
    return n, done


def read(card, save):
    if not Notes(card / "404NEXT/ROBOT.OUT").there:
        print("\nThe robot hasn't played yet.\n" + RUN)
        return
    res = keep_results(card, save)
    print()
    n, done = check(card)
    state(save, tests=done)
    (res / "checks.json").write_text(json.dumps(done, ensure_ascii=False, indent=1))
    print()
    if n.stopped:
        print("The robot was stopped by CANCEL.")
    elif not n.ended:
        print(f"The robot didn't reach its end: the machine froze, or was switched off, during part {n.parts[-1]}.")
    wrong = [k for k, v in done.items() if v[0] == WRONG]
    missing = [k for k, v in done.items() if v[0] == NONE]
    if wrong:
        print(f"{len(wrong)} to look into. Everything is kept in {res}.")
    if missing:
        print(f"Not done: {', '.join(missing)}.")
    if wrong or missing or not n.ended:
        print("To run the robot again: python3 card.py again")
    else:
        print(f"All {len(TESTS)} checks are good.")
    print("To put your card back: python3 card.py restore, or restore keep to keep the new STEPS.PLG.")


def restore(card, save, keep):
    if state(save).get("step") == "tests" and Notes(card / "404NEXT/ROBOT.OUT").there:
        read(card, save)
    state(save, step="restore", keep=keep)
    print("\nPutting your sounds back...")
    replace(save, card, keep={MARK})
    if keep:
        put(HERE / "STEPS.PLG", card / "404NEXT/STEPS.PLG")
    (card / MARK).unlink()
    os.sync()
    for d in FOLDERS:
        extra = [f for f in files(card / d) if f not in files(save / d)]
        if extra:
            raise Stop(f"left on the card: {', '.join(map(str, extra))}")
    state(save, step="done")
    print("Done: the card is as before" + (", with the new STEPS.PLG." if keep else "."))


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("what", nargs="?", choices=["again", "restore", "check"])
    a.add_argument("version", nargs="?", choices=["keep"])
    a.add_argument("--card")
    o = a.parse_args()
    if o.what == "check":                       # a folder of results, without a card: the kit's own check
        _, done = check(Path(o.card))
        sys.exit(any(v[0] != OK for v in done.values()))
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
        s = state(save)
        if s.get("step") == "restore":
            print("Putting your sounds back was interrupted: going on with it.")
            restore(card, save, s.get("keep", False))
        elif o.what == "restore":
            restore(card, save, o.version == "keep")
        elif o.what == "again" or s.get("step") == "copy":
            print("Putting the test on the card...")
            install(card, save)
        else:
            read(card, save)
    eject(card, o.card)


if __name__ == "__main__":
    try:
        main()
    except (Stop, OSError) as x:
        sys.exit(f"STOP: {x}")
