"""Reads a tutorial's script aloud with Kokoro, a voice that runs on this computer.

usage: python tutorials/voice.py tutorials/scripts/loop-trim.toml [--voice am_michael] [--only id,id] [--out folder]
Needs kokoro-onnx and soundfile, and its two model files in out/tutorials/voice/model (tutorials/README.md). Writes one WAV a line to
out/tutorials/<script>/voice/, and lines.json: how long each one lasts, which sets the pace of the picture.
"""
import argparse
import json
import pathlib
import tomllib

import numpy as np
import soundfile
from kokoro_onnx import Kokoro

ROOT = pathlib.Path(__file__).resolve().parent.parent
MODEL = ROOT / "out/tutorials/voice/model"


def quiet_ends(x, rate, keep=0.03):
    """The line without the silence round it, but for `keep` seconds: the script's pauses are the only ones."""
    loud = np.flatnonzero(np.abs(x) > 0.004)
    pad = int(keep * rate)
    return x[max(loud[0] - pad, 0):loud[-1] + 3 * pad]


def phonemes_of(kokoro, script, line):
    phonemes = kokoro.tokenizer.phonemize(line.get("say", line["text"]), "en-us")
    for written, said in script.get("sounds", {}).items():
        phonemes = phonemes.replace(written, said)
    return phonemes


def main():
    p = argparse.ArgumentParser()
    p.add_argument("script", type=pathlib.Path)
    p.add_argument("--voice")
    p.add_argument("--only")
    p.add_argument("--out", type=pathlib.Path)
    a = p.parse_args()
    script = tomllib.loads(a.script.read_text())
    voice = a.voice or script["voice"]
    out = a.out or ROOT / "out/tutorials" / a.script.stem / "voice"
    out.mkdir(parents=True, exist_ok=True)
    kokoro = Kokoro(str(MODEL / "kokoro-v1.0.onnx"), str(MODEL / "voices-v1.0.bin"))
    index = out / "lines.json"
    before = {(v["id"], v["phonemes"], v["voice"], v["speed"]): v for v in json.loads(index.read_text())["lines"]} if index.exists() else {}
    lines = []
    spoken_lines = [line for line in script["line"] if "text" in line]
    for line in spoken_lines:
        if a.only and line["id"] not in a.only.split(","):
            continue
        made = {"id": line["id"], "phonemes": phonemes_of(kokoro, script, line), "voice": voice, "speed": line.get("speed", script.get("speed", 1.0))}
        wav = out / f"{line['id']}.wav"
        same = before.get(tuple(made.values()))           # read before, just like this: its sound is kept
        if same and wav.exists():
            made = same
        else:
            x, rate = kokoro.create(made["phonemes"], voice=voice, speed=made["speed"], is_phonemes=True)
            x = quiet_ends(x, rate)
            soundfile.write(wav, x, rate, subtype="PCM_16")
            made["seconds"] = round(len(x) / rate, 3)
        lines.append(made)
        rest = [v for v in before.values() if v["id"] not in {m["id"] for m in lines}]      # so that a stopped run carries on
        index.write_text(json.dumps({"lines": lines + rest}, indent=1, ensure_ascii=False) + "\n")
        print(f"{made['id']:14}{made['seconds']:6.2f} s  {made['phonemes']}", flush=True)
    words = sum(len(line["text"].split()) for line in spoken_lines if not a.only or line["id"] in a.only.split(","))
    spoken = sum(line["seconds"] for line in lines)
    print(f"{words} words in {spoken:.1f} s, {words / spoken * 60:.0f} a minute")


if __name__ == "__main__":
    main()
