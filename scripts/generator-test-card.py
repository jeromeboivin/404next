#!/usr/bin/env python3
"""The card of the generator's test on the machine (docs/plans/hardware-test-generator.md).

  python3 card.py                prepares the card, then says each time what comes next, and reads the robot's results
  python3 card.py again          puts the test card back as it was at first, to run the robot again
  python3 card.py restore        puts the card and the machine back as they were before the test (3.10)
  python3 card.py restore keep   puts your sounds back, and keeps the version with the generator
  --card FOLDER                  the card, if it isn't found alone

The script's folder holds test/ (the test card's content, robot included), expected/ (what the same robot gives in the
emulator), new/ (the version tested), back/ (3.10's update) and common.py (scripts/hardware-test-3.10.py); it writes backups/
and results/ there. It touches neither /LIBRARY nor anything else on the card than ROLAND, 404NEXT, BKUP and the update file,
and erases nothing whose copy it hasn't checked first.
"""
import argparse
import hashlib
import json
import os
import secrets
import shutil
import sys
from pathlib import Path

try:
    import numpy as np
except ImportError:
    sys.exit("STOP: numpy is missing (sudo apt install python3-numpy).")

from common import FOLDERS, NONE, OK, PTN, SMPL, UPDATE, WRONG, Notes, Stop, copy, eject, files, find, put, replace, same, saw_fin, state

HERE = Path(__file__).resolve().parent
MARK = "404NEXT/TESTGEN.TXT"
FROM, KEPT = "3.10", "the generator"                         # what the machine has before, and what `restore keep` leaves
LEFT = ("DRUMS.BIN", "GENUNDO.BIN", "ROBOT.OUT")             # what of /404NEXT is kept with the results
OTHERS = ("404NEXT/TEST310.TXT", "404NEXT/TESTSTEP.TXT")     # the cards of the tests before
BLOCK = 725.6                                                # us: 32 frames
SWITCH_ON = ("On the machine, with its power supply:\n"
             "  1. Put the card in, switch on. The display shows UPd, then Fin. Never switch off during UPd.\n"
             "  2. Switch off, put the card back in the computer and run again: python3 card.py")
RUN = ("On the machine:\n"
       "  1. Turn the volume down, put the card in, switch on. Wait a few seconds.\n"
       "  2. SHIFT + SUB PAD, and leave it alone: the robot plays by itself, about 5 minutes. CANCEL stops it.\n"
       "  3. At the end the display shows End (or E and a digit). Switch off, put the card back in the computer and run again:\n"
       "     python3 card.py")


# --- what the robot noted and heard -----------------------------------------------------------------------------------

def take(path):
    """What the robot recorded: a mono WAV at 22,050 Hz."""
    return np.frombuffer(path.read_bytes()[44:], "<i2").astype(float)


def from_first_sound(s):
    m = np.abs(s)
    return s[int(np.argmax(m > m.max() * 0.02)):] if len(s) and m.max() > 50 else s[:0]


def distance(a, b):
    """From 0 (the same) to 1: by the level of each 20 ms, as the drums' noise is never the same twice. The first hit of a
    pattern of 1.07's comes a few ms after its place: so to within 6 ms."""
    a, b = from_first_sound(a), from_first_sound(b)
    n = min(len(a), len(b), 44_100) // 441 * 441 - 441
    if n < 22_050:
        return None

    def levels(x, k):
        return np.sqrt((x[k:k + n].reshape(-1, 441) ** 2).mean(axis=1))

    tries = [(levels(a, k), levels(b, 0)) for k in range(0, 133, 22)] + [(levels(a, 0), levels(b, k)) for k in range(22, 133, 22)]
    return min(float(np.abs(x - y).sum() / (x + y).sum()) for x, y in tries)


class Reading:
    def __init__(self, card):
        self.card, self.expected = card, HERE / "expected"
        self.notes = Notes(card / "404NEXT/ROBOT.OUT")
        self.reference = Notes(self.expected / "404NEXT/ROBOT.OUT")

    def take(self, n):
        f = self.card / f"404NEXT/ROBOT{n}.WAV"
        return take(f) if f.is_file() else None


def seconds(ms):
    return f"{ms / 1000:.1f} s"


# A clock of the robot's: the time (ms), the longest wait between two blocks of sound (us), the blocks that never came, and how
# often 1.07 restarted the sound.

def lasts(n, limit):
    def t(r):
        c = r.notes.clocks.get(n)
        if not c:
            return NONE, ""
        e = r.reference.clocks.get(n)
        read = seconds(c[0]) + (f" ({seconds(e[0])} in the emulator)" if e else "")
        return (OK, read) if c[0] <= limit else (WRONG, f"{read}, over the {seconds(limit)} allowed")
    return t


def sound_held(*numbers):
    """During these clocks no block of sound was lost, and 1.07 didn't restart the sound."""
    def t(r):
        cs = [r.notes.clocks[n] for n in numbers if n in r.notes.clocks]
        if len(cs) < len(numbers):
            return NONE, ""
        worst, lost, restarts = max(c[1] for c in cs), sum(c[2] for c in cs), sum(c[3] for c in cs)
        read = f"the latest block comes {max(0, worst - BLOCK) / 1000:.2f} ms late"
        if lost or restarts:
            return WRONG, f"{lost} blocks of sound lost, the sound restarted {restarts} times; {read}"
        return OK, f"no block lost; {read}"
    return t


def alike(a, b, limit, other=None):
    """Recordings a and b sound the same; and not like `other`, or nothing is proved."""
    def t(r):
        x, y = r.take(a), r.take(b)
        if x is None or y is None:
            return NONE, ""
        d = distance(x, y)
        if d is None:
            return WRONG, "silent"
        read = f"{d:.0%} apart"
        if other is not None and r.take(other) is not None:
            far = distance(x, r.take(other))
            if far is not None and far < max(limit, 1.5 * d):
                return WRONG, f"{read}, but the pattern before sounds nearly the same ({far:.0%}): nothing is proved"
        return (OK, read) if d <= limit else (WRONG, read)
    return t


def bank(data):
    """DRUMS.BIN: the 16 sounds, the 16 patterns."""
    return [data[4 + 84 * k:88 + 84 * k] for k in range(16)], [data[1348 + 226 * n:1574 + 226 * n] for n in range(16)]


def t_kept(r):
    """REC: patterns 1 to 12 and the 8 sounds are new, patterns 13 to 16 and the other sounds stayed."""
    if 3 not in r.notes.parts:
        return NONE, ""
    (s0, p0), (s1, p1) = (bank((d / "404NEXT/DRUMS.BIN").read_bytes()) for d in (HERE / "test", r.card))
    said = [f"pattern {n + 1} hasn't changed" for n in range(12) if p0[n] == p1[n]]
    said += [f"pattern {n + 1} has changed" for n in range(12, 16) if p0[n] != p1[n]]
    said += [f"sound {k + 1} hasn't changed" for k in range(8) if s0[k] == s1[k]]
    said += [f"sound {k + 1} has changed" for k in range(8, 16) if s0[k] != s1[k]]
    return (WRONG, "; ".join(said)) if said else (OK, "patterns 1 to 12 and sounds 1 to 8 new, the rest untouched")


def t_undone(r):
    """After DEL, the next REC put aside exactly the drums of the start."""
    if 3 not in r.notes.parts:
        return NONE, ""
    if 3 in r.notes.failed:                      # the copy would be the first REC's
        return WRONG, "the robot stopped before the end of this part"
    f = r.card / "404NEXT/GENUNDO.BIN"
    if not f.is_file():
        return WRONG, "the copy from before REC is missing"
    a, b = f.read_bytes(), (HERE / "test/404NEXT/DRUMS.BIN").read_bytes()
    n = sum(x != y for x, y in zip(a, b)) + abs(len(a) - len(b))
    return (WRONG, f"{n} bytes differ from the drums of the start") if n else (OK, "the drums of the start came back, byte for byte")


def t_pads(r):
    if 4 not in r.notes.parts:
        return NONE, ""
    missing = [n for n in range(1, 9) if not (r.card / SMPL / f"B{n:07d}.WAV").is_file()]
    if missing or not (r.card / PTN / "PTN00002.BIN").is_file():
        return WRONG, f"pads B {', '.join(map(str, missing))} are missing" if missing else "pattern A2 is missing"
    # Many frames at full scale: the sound is cut. Something to know, not a failure.
    cut = []
    for n in range(1, 9):
        x = np.frombuffer((r.card / SMPL / f"B{n:07d}.WAV").read_bytes()[512:], "<i2").astype(int)
        if (np.abs(x) >= 32_767).sum() > 20:
            cut.append(f"B{n}")
    return OK, "the sounds on B1 to B8, the pattern on A2" + (f"; too loud, so cut: {', '.join(cut)}" if cut else "")


def oddness(x):
    """What each frame has that a pure 220 Hz tone wouldn't, as a part of its level: next to nothing, but at a hole."""
    w = 2 * np.cos(2 * np.pi * 220 / 22_050)
    return float(np.abs(x[2:] - w * x[1:-1] + x[:-2]).max() / np.abs(x).max())


def t_tone(r):
    x = r.take(0)
    if x is None:
        return NONE, ""
    if not np.abs(x).max() > 200:
        return WRONG, "the steady tone isn't heard: nothing is proved"
    d, d0 = oddness(x), oddness(take(r.expected / "404NEXT/ROBOT0.WAV"))
    return (OK, "the steady tone stays pure") if d < max(3 * d0, 0.01) else (WRONG, f"a hole or a click in the steady tone ({d:.1%}, {d0:.1%} expected)")


def t_room(r):
    """The largest piece of memory left with the models loaded: 1.07 takes about 600 bytes for each file it opens, a pad that
    plays or one of ours, and plays 12 pads at most. Twice that, to be safe."""
    h = [r.notes.heap[n] for n in (2, 3, 4, 5) if n in r.notes.heap]
    if not h:
        return NONE, ""
    need = 2 * 16 * 640
    read = f"{min(h) / 1024:.0f} KB left, {need / 1024:.0f} needed"
    return (OK, read) if min(h) >= need else (WRONG, read)


def t_given_back(r):
    """After all that, on the drums' page: the models still fit in one piece. (Less than at first can be free in one piece: the
    drums make some of their sounds in advance, and may do so while the models are there.)"""
    a, b = r.notes.heap.get(1), r.notes.heap.get(6)
    if a is None or b is None:
        return NONE, ""
    need = sum((HERE / "new/404NEXT" / f).stat().st_size for f in ("GENDRUMS.MDL", "GENPATS.MDL")) + 40 * 1024
    read = f"{b / 1024:.0f} KB in one piece, {need / 1024:.0f} needed ({a / 1024:.0f} at first)"
    return (OK, read) if b >= need else (WRONG, read)


def t_ten(r):
    n = r.notes
    if 8 not in n.parts:
        return NONE, ""
    if 8 in n.failed or not n.ended:
        return WRONG, ""
    return OK, "opened, used and closed ten times"


def t_silence(r):
    v = [x for n in (1, 2) for x in r.notes.levels.get(n, [])]
    if len(v) < 2:
        return NONE, ""
    return (WRONG, f"some sound is left (level {max(v)})") if max(v) > 4 else (OK, "nothing sounds any more")


# A converted sound loses what goes past a sample's full scale, and 1.07 softens its attack: up to 15 % apart in the emulator
# with very loud sounds, when another pattern is 25 % away or more.
CONVERTED = 0.20

# The robot's part, the name, the check.
TESTS = [
    (1, "Opening the generator", lasts(1, 6000)),
    (1, "12 patterns", lasts(2, 2500)),
    (1, "8 sounds and 12 patterns", lasts(3, 3000)),
    (1, "The sound meanwhile", sound_held(1, 2, 3)),
    (2, "The drums play while it works", sound_held(4)),
    (3, "REC: what was heard is kept", alike(3, 4, 0.10, 2)),
    (3, "REC: what changes and what stays", t_kept),
    (3, "DEL: the drums from before are heard", alike(2, 5, 0.10)),
    (3, "DEL: the drums from before are back", t_undone),
    (4, "Conversion", lasts(5, 60_000)),
    (4, "Conversion: pads and pattern", t_pads),
    (4, "The converted pattern sounds as in drU", alike(6, 7, CONVERTED)),
    (5, "Another in its place", alike(8, 9, CONVERTED, 6)),
    (6, "A steady tone read from the card", t_tone),
    (6, "The sound meanwhile", sound_held(6)),
    (7, "All at once: 4 long pads, drums, generator", sound_held(7)),
    (8, "Ten times in a row", t_ten),
    (8, "Memory left with the models", t_room),
    (8, "Memory: the models still fit", t_given_back),
    (8, "Silence at the end", t_silence),
]


# --- the steps --------------------------------------------------------------------------------------------------------

def install(card, save):
    replace(HERE / "test", card, keep={MARK})
    put(HERE / "new" / UPDATE, card / UPDATE)
    state(save, step="install")
    print("\nREADY. " + SWITCH_ON)


def prepare(card):
    b = card / "404NEXT/BROWSER.BIN"
    if not b.is_file() or hashlib.sha256(b.read_bytes()).hexdigest() != (HERE / "back/BROWSER.SHA256").read_text().strip():
        raise Stop(f"this card doesn't have 404Next {FROM}, which `restore` would put back. Nothing is changed.")
    if (card / UPDATE).exists():
        raise Stop(f"there is already a {UPDATE} on the card. Take it off first; nothing is changed.")
    if any((card / m).exists() for m in OTHERS):
        raise Stop("this is the card of an earlier test. Finish that one first; nothing is changed.")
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


def installed(card):
    saw_fin()
    (card / UPDATE).unlink(missing_ok=True)


def keep_results(card, save):
    """What the robot left, copied under a new number if it is new."""
    n = 1
    while (HERE / "results" / f"{save.name}-run-{n}").exists():
        n += 1
    old = HERE / "results" / f"{save.name}-run-{n - 1}"
    if n > 1 and (old / "404NEXT/ROBOT.OUT").read_bytes() == (card / "404NEXT/ROBOT.OUT").read_bytes():
        return old
    res = HERE / "results" / f"{save.name}-run-{n}"
    copy(card / PTN, res / PTN)
    copy(card / SMPL, res / SMPL)
    (res / "404NEXT").mkdir(parents=True, exist_ok=True)
    for f in (card / "404NEXT").iterdir():
        if f.name in LEFT or f.name.startswith("ROBOT") and f.suffix == ".WAV":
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
        done[f"{p}. {name}"] = [v, detail]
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
        where = f"during part {n.parts[-1]}" if n.parts else "before its first part"
        print(f"The robot didn't reach its end: the machine froze, or was switched off, {where}.")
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
    print(f"To finish: python3 card.py restore keep (your sounds, with {KEPT}), or python3 card.py restore (all as before, in {FROM}).")


def restore(card, save, keep):
    if state(save).get("step") == "tests" and Notes(card / "404NEXT/ROBOT.OUT").there:
        read(card, save)
    state(save, step="restore", keep=keep)
    print("\nPutting your sounds back...")
    replace(save, card, keep={MARK})
    if keep:
        for f in files(HERE / "new/404NEXT"):
            put(HERE / "new/404NEXT" / f, card / "404NEXT" / f)
        (card / UPDATE).unlink(missing_ok=True)
        finish(card, save, f"Done: the card has your sounds, and the machine keeps {KEPT}.")
    else:
        put(HERE / "back" / UPDATE, card / UPDATE)
        state(save, step="back")
        print(f"Your sounds are back. What is left is {FROM}, to put back in the machine. " + SWITCH_ON)


def finish(card, save, said):
    (card / MARK).unlink()
    os.sync()
    state(save, step="done")
    print(said + f"\nThe copy of your sounds stays in {save}.")


def main(doc=__doc__):
    a = argparse.ArgumentParser(description=doc, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("what", nargs="?", choices=["again", "restore", "check"])
    a.add_argument("version", nargs="?", choices=["keep"])
    a.add_argument("--card")
    o = a.parse_args()
    if o.what == "check":                       # a folder of results, without a card: the kit's own check
        n, done = check(Path(o.card))
        sys.exit(not n.ended or any(v[0] != OK for v in done.values()))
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
        step = s.get("step")
        if step == "restore":
            print("Putting your sounds back was interrupted: going on with it.")
            restore(card, save, s.get("keep", False))
        elif step == "back":
            installed(card)
            finish(card, save, f"Done: the machine is in {FROM} and the card is as before.")
        elif step == "copy":
            print("Putting the test on the card was interrupted: going on with it.")
            install(card, save)
        elif o.what == "restore":
            if step == "install" and o.version == "keep":
                installed(card)
            restore(card, save, o.version == "keep")
        elif step == "install":
            installed(card)
            state(save, step="tests")
            print("The update file is off the card, which is ready.\n" + RUN)
        elif o.what == "again":
            print("Putting the test on the card...")
            replace(HERE / "test", card, keep={MARK})
            print("READY. " + RUN)
        else:
            read(card, save)
    eject(card, o.card)


if __name__ == "__main__":
    try:
        main()
    except (Stop, OSError) as x:
        sys.exit(f"STOP: {x}")
