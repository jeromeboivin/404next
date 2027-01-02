"""Plays a tutorial's sessions in the emulator, at the pace of the voice, and plans the film from what happened.

usage: python tutorials/session.py tutorials/scripts/loop-trim.toml out/v3.21/sp404sx_up.bin [--plan | --run session,session]
Needs numpy, the voice's lines (voice.py), the samples (beats/) and the emulator's release build. Writes to out/tutorials/<script>/:
sessions/ (the scripted sessions made, and their records) and film.json (which pieces of them follow each other, the voice and the captions,
against the film's time). It stops if the firmware doesn't do what the script says, or if the unit plays while the voice speaks. --plan keeps the records there are, --run those of the
other sessions.
"""
import argparse
import json
import pathlib
import re
import subprocess
import tomllib
import wave

import numpy as np

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "out/tutorials"
EMULATOR = ROOT / "target/release/four0four-next-emu"
BEFORE, AFTER = 0.2, 0.4                                  # s of quiet round what is said
PRESS = 0.16                                              # s a tap stays down
CUT = 1.2                                                 # s of waiting that are left in; a longer wait is cut, in sight
NAMED = 1.6                                               # s a caption stays, if the script doesn't say
FILM = {"at", "after", "caption", "seconds"}              # keys that aren't a step's
PLUGINS = "BROWSER.BIN", "TRIM.PLG", "DRUMS.PLG", "CONVERT.PLG", "RENDER.PLG"       # what the features menu offers


def silences(path, least=0.06):
    """The middles and lengths of the quiet places inside a line."""
    with wave.open(str(path)) as w:
        rate, x = w.getframerate(), np.frombuffer(w.readframes(w.getnframes()), "<i2") / 32768
    n = rate // 100
    level = np.sqrt((x[:len(x) // n * n].reshape(-1, n) ** 2).mean(1))
    quiet = np.concatenate([[0], level < 0.012, [0]]).astype(int)
    edges = np.flatnonzero(np.diff(quiet)).reshape(-1, 2) / 100
    return [(a, b) for a, b in edges if b - a >= least and a > 0.1 and b < len(level) / 100 - 0.15]


def clock(text, path, seconds):
    """When each character of `text` is said: the pauses are matched to its punctuation, the rest is spread evenly."""
    ends = [m.end() for m in re.finditer(r"[.,:?!]+(?= )", text)]
    weight = np.cumsum([0.0] + [0.3 if c == " " else 1.0 for c in text])
    share = lambda i: weight[i] / weight[-1] * seconds
    found = silences(path)
    # The cheapest way to give each mark a pause, in order; a comma may have none.
    best = {0: (0.0, [])}
    for e in ends:
        new = {}
        for used, (cost, picks) in best.items():
            skip = cost + (0.25 if text[e - 1] == "," else 3.0)
            if used not in new or skip < new[used][0]:
                new[used] = (skip, picks + [None])
            for k in range(used, len(found)):
                a, b = found[k]
                c = cost + abs((a + b) / 2 - share(e)) - (0.6 if text[e - 1] == "," else 3.0) * min(b - a, 0.5)
                if k + 1 not in new or c < new[k + 1][0]:
                    new[k + 1] = (c, picks + [k])
        best = new
    picks = min(best.values(), key=lambda v: v[0])[1]
    at, when = [0.0], [0.0]
    for e, k in zip(ends, picks):
        if k is not None:
            at += [weight[e], weight[e + 1] if e + 1 < len(weight) else weight[e]]
            when += [found[k][0], found[k][1]]
    at.append(weight[-1]), when.append(seconds)
    return lambda i: float(np.interp(weight[i], at, when))


def heard(path, a, b):
    """How much of the time from a to b the unit is heard, 0 to 1."""
    with wave.open(str(path)) as w:
        w.setpos(int(a * w.getframerate()))
        x = np.frombuffer(w.readframes(int((b - a) * w.getframerate())), "<i2") / 32768
        n = w.getframerate() // 5 * w.getnchannels()
    return float((np.sqrt((x[:len(x) // n * n].reshape(-1, n) ** 2).mean(1)) > 0.01).mean())


def toml(value):
    if isinstance(value, bool):
        return str(value).lower()
    if isinstance(value, (list, tuple)):
        return "[" + ", ".join(map(toml, value)) + "]"
    return json.dumps(value)


def one_by_one(do):
    """`taps`, buttons pressed one after the other, as so many `tap`s."""
    for d in do:
        if "taps" not in d:
            yield d
            continue
        rest = {k: v for k, v in d.items() if k not in {"taps", "every", "caption", "seconds"}}
        for i, b in enumerate(d["taps"]):
            named = {k: d[k] for k in ("caption", "seconds") if k in d and i == 0}
            yield {**rest, **named, "tap": b, "after": d.get("after", 0.0) + i * d.get("every", 0.4)}


class Line:
    """A line's times, in seconds from its start."""

    def __init__(self, line, folder, spoken):
        self.line, self.id = line, line["id"]
        self.spoken = "text" in line
        self.voice = BEFORE if self.spoken else 0.0
        self.end = self.voice + (spoken[self.id] if self.spoken else 0.0)
        self.long = self.end + (line["seconds"] if "hear" in line else AFTER)
        self.words = line.get("say", line.get("text", ""))
        if self.spoken:
            self.said = clock(self.words, folder / "voice" / f"{self.id}.wav", spoken[self.id])
        self.do = sorted(((self.when(d), i, d) for i, d in enumerate(one_by_one(line.get("do", [])))), key=lambda v: v[:2])

    def when(self, d):
        at = d["at"]
        if at == "end":
            at = self.end + 0.15
        elif isinstance(at, str):
            assert self.words.count(at) == 1, f"{self.id}: {at!r} is not there just once"
            at = self.voice + self.said(self.words.index(at))
        return at + d.get("after", 0.0)


def steps_of(session, lines):
    """The session's steps: what the lines do when they are said, and waits between."""
    steps = [{"until_display": "---", "within": "4s"}, {"wait": "400ms"}, *session.get("setup", [])]
    for ln in (lines[i] for i in session["lines"]):
        steps += ln.line.get("unseen", []) + [{"cue": f"{ln.id}"}]
        now = 0.0

        def wait(until):
            nonlocal now
            if until > now + 0.001:
                steps.append({"wait": f"{(until - now) * 1000:.0f}ms"})
                now = until

        for at, _, d in ln.do:
            step = {k: v for k, v in d.items() if k not in FILM}
            if not step:
                continue
            wait(at)
            if "tap" in step:
                steps += [{"hold": step["tap"]}, {"wait": f"{(PRESS - 0.1) * 1000:.0f}ms"}, {"release": step["tap"]}]
                now += PRESS + 0.1
            elif "until_display" in step:
                steps += [{"cue": f"{ln.id} waits"}, step, {"cue": f"{ln.id} goes on"}]
            else:
                steps.append(step)
                now += 0.1 if {"hold", "release", "turn"} & step.keys() else 1.5 if {"expect_blinking", "expect_steady"} & step.keys() else 0
                now += float(step["over"].rstrip("s")) if "over" in step else 0
        wait(ln.long)
        steps.append({"cue": f"{ln.id} ends"})
    return steps


def session_file(session, lines, title, made):
    """The scripted session: its steps, and what is on the card before."""
    text = [f"name = {toml(title)}", f"effects = {toml(session.get('effects', False))}", "step = ["]
    text += ["  { " + ", ".join(f"{k} = {toml(v)}" for k, v in step.items()) + " }," for step in steps_of(session, lines)] + ["]"]
    files = {pad: OUT / path for pad, path in session.get("pads", {}).items()}
    for pad, take in session.get("takes", {}).items():
        files[pad] = made / f"{session['name']}-{pad}.wav"
        cut_take(made / take["session"], take["from"], take["to"], files[pad])
    for pad, path in files.items():
        text += [f"[sounds.{pad}]", f"file = {toml(str(path))}", "stereo = true"]
    text += ["[pads]"] + [f"{pad} = {toml(pad)}" for pad in files]
    for pad, pattern in session.get("patterns", {}).items():
        text += [f"[patterns.{pad}]", f"bars = {pattern['bars']}", f"hits = {toml(pattern['hits'])}"]
    text += ["[build_files]"] + [f'"/404NEXT/{name}" = "{name}"' for name in PLUGINS]
    path = made / f"{session['name']}.toml"
    path.write_text("\n".join(text) + "\n")
    return path


def cut_take(record, a, b, to):
    """What a session before resampled: what it played between two of its cues."""
    cues = {n: t for t, n in json.loads(record.with_suffix(".json").read_text())["cues"]}
    with wave.open(str(record.with_suffix(".wav"))) as w, wave.open(str(to), "wb") as made:
        made.setparams(w.getparams())
        w.setpos(round(cues[a] * w.getframerate()))
        made.writeframes(w.readframes(round((cues[b] - cues[a]) * w.getframerate())))


def main():
    p = argparse.ArgumentParser()
    p.add_argument("script", type=pathlib.Path)
    p.add_argument("build", type=pathlib.Path)
    p.add_argument("--plan", action="store_true")
    p.add_argument("--run", type=lambda v: v.split(","))
    a = p.parse_args()
    script, folder = tomllib.loads(a.script.read_text()), OUT / a.script.stem
    made = folder / "sessions"
    made.mkdir(parents=True, exist_ok=True)
    spoken = {v["id"]: v["seconds"] for v in json.loads((folder / "voice/lines.json").read_text())["lines"]}
    lines = {v["id"]: Line(v, folder, spoken) for v in script["line"]}
    assert sorted(i for s in script["session"] for i in s["lines"]) == sorted(lines), "each line belongs to one session"

    wanted = [s for s in script["session"] if not a.plan and (not a.run or s["name"] in a.run)]
    for later in (False, True):                           # those that use a take of another session come after it
        files = [session_file(s, lines, f"{a.script.stem}: {s['name']}", made) for s in wanted if ("takes" in s) == later]
        if files:
            subprocess.run([EMULATOR, "script", a.build, "--record", made, *files], check=True)

    of = {i: s["name"] for s in script["session"] for i in s["lines"]}
    cues = {s["name"]: {n: t for t, n in json.loads((made / f"{s['name']}.json").read_text())["cues"]} for s in script["session"]}
    film = {"title": script["title"], "view": script["view"], "clips": [], "lines": [], "captions": []}
    at, wrong = 0.0, []
    for line in script["line"]:
        ln, c = lines[line["id"]], cues[of[line["id"]]]
        start, stop = c[ln.id], c[f"{ln.id} ends"]
        record = made / f"{of[ln.id]}.wav"
        if "hear" in line:
            part = heard(record, stop - line["seconds"] + 0.5, stop - 0.7)
            if part <= line.get("heard", 0.8):
                wrong.append(f"{ln.id}: `hear` is not heard ({part:.2f})")
        pieces = [(start, stop)]
        if f"{ln.id} waits" in c:
            a0, b0 = c[f"{ln.id} waits"], c[f"{ln.id} goes on"]
            if b0 - a0 > CUT:
                pieces = [(start, a0 + CUT / 3), (b0 - CUT / 3, stop)]
            print(f"{ln.id}: {b0 - a0:.1f} s of waiting" + (", cut" if len(pieces) > 1 else ""))
        first = at
        for m0, m1 in pieces:
            film["clips"].append({"line": ln.id, "session": of[ln.id], "at": round(at, 4), "from": round(m0, 4), "long": round(m1 - m0, 4)})
            at += m1 - m0
        if ln.spoken:
            if heard(record, start, start + ln.end):
                wrong.append(f"{ln.id}: the unit plays under the voice")
            film["lines"].append({"id": ln.id, "at": round(first + ln.voice, 4), "long": spoken[ln.id], "text": line["text"], "marks": subtitle_marks(ln)})
        for when, _, d in ln.do:
            if "caption" in d:
                film["captions"].append({"at": round(first + when, 4), "long": d.get("seconds", NAMED), "keys": d["caption"].split(" + ")})
        print(f"{first:7.2f}  {ln.id:13} " + "  ".join(f"{when - ln.voice:.1f} {next(k for k in d if k not in {'at', 'after'})}" for when, _, d in ln.do))
    if wrong:
        raise SystemExit("\n".join(wrong))
    film["long"] = round(at, 4)
    (folder / "film.json").write_text(json.dumps(film, indent=1) + "\n")
    print(f"{int(at // 60)}:{at % 60:04.1f}")


def subtitle_marks(ln):
    """When each word of the subtitles starts, in seconds from the line's first."""
    text, words = ln.line["text"], ln.words
    share = lambda i: ln.said(round(i / len(text) * len(words)))
    if text == words:
        share = ln.said
    return [round(share(m.start()), 3) for m in re.finditer(r"\S+", text)]


if __name__ == "__main__":
    main()
