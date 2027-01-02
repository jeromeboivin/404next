"""Puts a tutorial's film together: the picture, the voice, and what the unit plays. They never sound together (session.py checks it).

usage: python tutorials/mix.py loop-trim [--size 1920x1080] [--sound]
Needs numpy, ffmpeg, session.py's film.json and render.mjs's picture. Writes to out/tutorials/<script>/: <script>.mp4, <script>.srt and sound.wav.
--sound makes only the sound and the subtitles.
"""
import argparse
import json
import pathlib
import re
import subprocess
import wave

import numpy as np

OUT = pathlib.Path(__file__).resolve().parent.parent / "out/tutorials"
RATE = 48000
VOICE, UNIT = -19.0, -20.0                                # their mean levels, in dB, before the whole is brought to -14 LUFS
EDGE = 0.008                                              # s of fade where the sound is cut


def sound(path):
    """A WAV file at our rate, as ffmpeg resamples it: frames x 2."""
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", path, "-f", "f32le", "-ac", "2", "-ar", str(RATE), "-"], check=True, capture_output=True).stdout
    return np.frombuffer(raw, "<f4").reshape(-1, 2).astype(float)


def level(x):
    """The mean level where there is sound, in dB."""
    n = RATE // 20
    e = (x[:len(x) // n * n] ** 2).mean(1).reshape(-1, n).mean(1)
    e = e[e > 1e-5]
    return 10 * np.log10(e.mean()) if len(e) else -100.0


def make_sound(film, folder):
    n = int(film["long"] * RATE)
    unit, voice = np.zeros((n, 2)), np.zeros((n, 2))
    played = {s: sound(folder / f"sessions/{s}.wav") for s in {c["session"] for c in film["clips"]}}
    fade = np.linspace(0, 1, int(EDGE * RATE))[:, None]
    before = None
    for c in film["clips"]:
        a, b, at = round(c["from"] * RATE), round((c["from"] + c["long"]) * RATE), round(c["at"] * RATE)
        x = played[c["session"]][a:b][:n - at].copy()
        if before is None or before != (c["session"], round(c["from"], 3)):       # a cut, not the same session going on
            x[:len(fade)] *= fade
            if at:
                unit[max(at - len(fade), 0):at] *= fade[::-1]
        unit[at:at + len(x)] += x
        before = c["session"], round(c["from"] + c["long"], 3)
    unit *= 10 ** ((UNIT - level(unit)) / 20)

    for v in film["lines"]:
        x, at = sound(folder / f"voice/{v['id']}.wav"), round(v["at"] * RATE)
        voice[at:at + len(x)] += x[:n - at]
    voice *= 10 ** ((VOICE - level(voice)) / 20)

    whole = unit + voice
    end = np.linspace(1, 0, int(1.6 * RATE))[:, None] ** 2
    whole[-len(end):] *= end
    peak = np.abs(whole).max()
    if peak > 0.98:
        whole *= 0.98 / peak
    raw = folder / "sound-raw.wav"
    with wave.open(str(raw), "wb") as w:
        w.setnchannels(2), w.setsampwidth(2), w.setframerate(RATE)
        w.writeframes((whole * 32767).astype("<i2").tobytes())
    # To YouTube's level: measured first, then moved as a whole.
    aim = "loudnorm=I=-14:TP=-1.2:LRA=11"
    said = subprocess.run(["ffmpeg", "-hide_banner", "-i", raw, "-af", aim + ":print_format=json", "-f", "null", "-"], check=True, capture_output=True, text=True).stderr
    m = json.loads(re.findall(r"\{[^{}]*\}", said)[-1])
    aim += f":measured_I={m['input_i']}:measured_TP={m['input_tp']}:measured_LRA={m['input_lra']}:measured_thresh={m['input_thresh']}:offset={m['target_offset']}:linear=true"
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", raw, "-af", aim, "-ar", str(RATE), folder / "sound.wav"], check=True)
    raw.unlink()
    print(f"sound: {m['input_i']} LUFS before, true peak {m['input_tp']} dB")


def stamp(t):
    ms = round(t * 1000)
    return f"{ms // 3600000:02}:{ms // 60000 % 60:02}:{ms // 1000 % 60:02},{ms % 1000:03}"


def subtitles(film, path, most=84, line=42):
    """One or two short lines at a time, cut where the sentence allows it."""
    shown = []
    for v in film["lines"]:
        words, marks = v["text"].split(), v["marks"] + [v["long"]]
        a = 0
        while a < len(words):
            b, cut = a, None
            while b < len(words) and len(" ".join(words[a:b + 1])) <= most:
                b += 1
                if words[b - 1][-1] in ".?!" or (words[b - 1][-1] in ",:" and len(" ".join(words[a:b])) > most * 0.45):
                    cut = b
                    if words[b - 1][-1] in ".?!" and len(" ".join(words[a:b])) > most * 0.35:
                        break
            b = b if b == len(words) else cut or b
            shown.append([v["at"] + marks[a], v["at"] + marks[b], " ".join(words[a:b])])
            a = b
    for one, two in zip(shown, shown[1:] + [[film["long"], 0, ""]]):
        one[1] = min(max(one[1] + 0.25, one[0] + 1.0), two[0] - 0.04)              # long enough to read, and never over the next
    text = ""
    for i, (a, b, words) in enumerate(shown, 1):
        if len(words) > line:
            middle = min((m.start() for m in re.finditer(" ", words)), key=lambda k: abs(k - len(words) / 2))
            words = words[:middle] + "\n" + words[middle + 1:]
        text += f"{i}\n{stamp(a)} --> {stamp(b)}\n{words}\n\n"
    path.write_text(text)
    print(f"{path.name}: {len(shown)} subtitles")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("name")
    p.add_argument("--size", default="1920x1080")
    p.add_argument("--sound", action="store_true")
    a = p.parse_args()
    folder = OUT / a.name
    film = json.loads((folder / "film.json").read_text())
    make_sound(film, folder)
    subtitles(film, folder / f"{a.name}.srt")
    if a.sound:
        return
    to = folder / (f"{a.name}.mp4" if a.size == "1920x1080" else f"{a.name}-{a.size}.mp4")
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", folder / f"picture-{a.size}.mp4", "-i", folder / "sound.wav", "-map", "0:v", "-map", "1:a", "-c:v", "copy",
                    "-c:a", "aac", "-b:a", "256k", "-metadata", f"title={film['title']}", "-movflags", "+faststart", to], check=True)
    print(to)


if __name__ == "__main__":
    main()
