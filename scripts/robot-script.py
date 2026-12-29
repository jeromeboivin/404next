#!/usr/bin/env python3
"""A robot script (scripts/hardware-test-3.10-robot.txt) into the ROBOT.IN the test robot plays
(firmware/src/firmware/robot/robot.c has the records).

  python3 scripts/robot-script.py <script> <ROBOT.IN> [<parts, as in 2,3>]
"""
import struct
import sys

KEY, KNOB, WAIT, UNTIL, REC, SAVE, PEAK, LEAVE, MASH, PART, ELSE, WATCH, END, CLOCK, HEAP, QUIET, LOAD = range(1, 18)
NUDGE = 19
BUTTONS = {str(n): n for n in range(1, 13)} | {
    "SUB": 0, "EXT": 13, "HOLD": 14, "A": 15, "B": 16, "C": 17, "D": 18, "E": 19, "FUNC": 20, "PTN": 22, "LENGTH": 23, "QTZ": 24, "FILTER": 25, "DELAY": 27, "DEL": 31, "REC": 32, "RESAMPLE": 33,
    "CANCEL": 34, "MARK": 36, "LOFI": 37, "LEVEL": 39, "BPM": 40, "LOOP": 42, "TAP": 44}
# The place of CTRL 1 in the menu, by six features, and what the display says there.
FEATURES = {"LIB": (10, "Lib"), "STP": (32, "StP"), "SDC": (53, "SdC"), "DRU": (74, "drU"), "RND": (96, "rnd"), "CUT": (118, "CUt")}
# 1.07's font (crates/four0four-next-machine/src/panel.rs), as far as the scripts need it.
FONT = {"_": 0, "0": 0x3F, "1": 0x06, "2": 0x5B, "3": 0x4F, "4": 0x66, "5": 0x6D, "6": 0x7D, "7": 0x07, "8": 0x7F, "9": 0x6F,
        "A": 0x77, "b": 0x7C, "C": 0x39, "d": 0x5E, "E": 0x79, "F": 0x71, "G": 0x3D, "i": 0x04, "L": 0x38, "n": 0x54, "o": 0x5C, "P": 0x73,
        "r": 0x50, "S": 0x6D, "t": 0x78, "U": 0x3E, "-": 0x40}
# Step entry's ratchets, in CTRL 2's order (firmware/src/firmware/steps/steps.h).
MOTIFS = ("o... o.o. ooo oooo oo.. o..o ooo. oo.o o.oo .o.. ..o. ...o .oo. .o.o ..oo .ooo o.. oo. o.o .o. ..o .oo").split()
MAX = (0x3400 - 8) // 8                          # robot.c: IN_MAX


def segments(text):
    digits = []
    for c in text:
        if c == ".":
            digits[-1] |= 0x80
        else:
            digits.append(FONT[c])
    a, b, c = digits
    return a << 16 | b << 8 | c


def drawn(motif):
    """A ratchet as step entry draws it: parts 1 to 3 in the upper circles, part 4 in the lower one of the first digit."""
    d = [0x63 if c == "o" else 0x40 for c in motif[:3]]
    if len(motif) == 4:
        d[0] |= 0x5C if motif[3] == "o" else 0x08
    return d[0] << 16 | d[1] << 8 | d[2]


class Script:
    def __init__(self):
        self.out, self.macros, self.otherwise = [], {}, None

    def op(self, op, a=0, b=0, c=0):
        self.out.append((op, a, b, c))

    def key(self, name, down):
        self.op(KEY, BUTTONS[name], down)

    def press(self, names):
        for n in names:
            self.key(n, 1)
            self.op(WAIT, c=100)
            self.key(n, 0)
            self.op(WAIT, c=100)

    def turn(self, knob, to):
        self.op(KNOB, knob - 1, to - 25 if to > 64 else to + 25)
        self.op(WAIT, c=150)
        self.op(KNOB, knob - 1, to)
        self.op(WAIT, c=250)

    def until(self, text, ms):
        self.op(UNTIL, 0, ms // 100, segments(text))

    def line(self, words):
        name, args = words[0], words[1:]
        if name in self.macros:
            names, body = self.macros[name]
            given = dict(zip(names, args))
            for w in body:
                self.line([w[0]] + [given.get(x, x) for x in w[1:]])
        elif name == "press":
            self.press(args)
        elif name in ("down", "up"):
            for a in args:
                self.key(a, int(name == "down"))
        elif name == "hold":
            held = args[0].rstrip(":")
            self.key(held, 1)
            self.op(WAIT, c=150)
            self.press(args[1:])
            self.key(held, 0)
            self.op(WAIT, c=150)
        elif name == "turn":
            self.turn(int(args[0]), int(args[1]))
        elif name == "feature":
            place, shows = FEATURES[args[0]]
            self.line(["hold", "FUNC:", "SUB"])
            self.op(WAIT, c=1500)
            self.turn(1, place)
            self.until(shows, 2000)
            self.press(["REC"])
            self.op(WAIT, c=400)
        elif name == "wait":
            self.op(WAIT, c=int(args[0]))
        elif name == "until":
            self.until(args[0], int(args[1]))
        elif name == "stays":           # as until, and there for a second: a count goes through it on its way
            self.op(UNTIL, 10, int(args[1]) // 100, segments(args[0]))
        elif name == "nudge":           # a knob, from where the panel has it
            self.op(NUDGE, int(args[0]) - 1, c=int(args[1]))
            self.op(WAIT, c=250)
        elif name == "motif":           # CTRL 2 on this ratchet, a step being held
            self.turn(2, (2 * MOTIFS.index(args[0]) + 1) * 64 // len(MOTIFS))
            self.op(UNTIL, 0, 5, drawn(args[0]))
        elif name == "rec":
            self.op(REC, int(args[1:] == ["mono"]), c=int(args[0]))
        elif name == "save":
            self.op(SAVE, int(args[0]))
        elif name == "peak":
            self.op(PEAK, int(args[0]), int(args[1]))
        elif name == "leave":
            self.op(LEAVE)
        elif name == "mash":
            self.op(MASH, 0, int(args[0]), int(args[1]))
        elif name == "watch":
            self.op(WATCH, 0, int(args[0]))
        elif name == "clock":
            self.op(CLOCK, int(args[0]) if args else 0)
        elif name == "load":
            self.op(LOAD, int(args[0]) if args else 0)
        elif name == "heap":
            self.op(HEAP, int(args[0]))
        elif name == "quiet":
            self.op(QUIET)
        elif name == "part":
            self.op(PART, int(args[0]))
        elif name == "else":
            self.otherwise = len(self.out)
            self.op(ELSE)
        elif name == "end":
            self.out[self.otherwise] = (ELSE, 0, len(self.out) - self.otherwise - 1, 0)
        elif name == "finish":          # the menu, where the robot says END
            self.last = len(self.out)
            self.line(["hold", "FUNC:", "SUB"])
            self.op(WAIT, c=1500)
            self.op(END)
        else:
            raise ValueError(f"unknown: {name}")

    def read(self, text, parts=None):
        macro = None
        for n, raw in enumerate(text.splitlines(), 1):
            words = raw.split("#")[0].split()
            if not words:
                continue
            if macro is not None and raw[0] == " ":
                macro.append(words)
                continue
            macro = None
            if words[0] == "macro":
                macro = []
                self.macros[words[1]] = (words[2:], macro)
                continue
            try:
                self.line(words)
            except (KeyError, ValueError, IndexError, TypeError) as x:
                raise SystemExit(f"line {n}: {raw.strip()}: {x!r}")
        if parts:                       # these only, with what comes before the first and after the last
            keep, out = True, []
            for i, o in enumerate(self.out):
                keep = o[1] in parts if o[0] == PART else keep or i >= self.last
                if keep:
                    out.append(o)
            self.out = out
        if len(self.out) > MAX:
            raise SystemExit(f"{len(self.out)} records, more than {MAX}")
        return b"RBT1" + bytes(4) + b"".join(struct.pack(">BBHI", *o) for o in self.out)


if __name__ == "__main__":
    if len(sys.argv) not in (3, 4):
        sys.exit(__doc__)
    made = Script().read(open(sys.argv[1]).read(), [int(n) for n in sys.argv[3].split(",")] if sys.argv[3:] else None)
    open(sys.argv[2], "wb").write(made)
    print(f"{(len(made) - 8) // 8} records of {MAX}")
