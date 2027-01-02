"""The tutorials' lo-fi beat, played by 404Next's own drums and bass in the emulator, over MIDI.

usage: python tutorials/beats/lofi.py out/v3.21/sp404sx_up.bin out/tutorials/beat/lofi
Needs numpy, and the emulator's release build. Each part is a session of its own, all at once: the drums, the bass, and four voices of
chords, since the bass plays one note at a time. Writes the parts; beat.wav, the mix, from its first beat one; and sample.wav, the piece of it that
the tutorials trim: eight bars, with a messy start and tail.
"""
import json
import pathlib
import random
import subprocess
import sys
import wave

import numpy as np

ROOT = pathlib.Path(__file__).resolve().parents[2]
EMULATOR = ROOT / "target/release/four0four-next-emu"
BPM, BARS, RATE = 84, 11, 44100
BEAT = 60 / BPM
LEAD, TAIL = 2.5, 3.9                                     # beats sampled before the eight bars, and after
SWING = 0.17                                              # how late the second of two sixteenths is, in sixteenths x 2
START = 5.0                                               # s after the drums' screen is there
KEYS = {n: str(n) for n in range(1, 13)} | {13: "BANK A/F", 14: "BANK B/G", 15: "BANK C/H", 16: "BANK D/I"}

KICK, SNARE, GHOST, HAT = 40, 41, 37, 42                  # the keys' notes: kick 2, snare 2, snare 1, the hats
# Two chords a bar: Am7 D9 | Fmaj7 E7, then the same with the last bar turning back up.
CHORDS = [(45, 52, 55, 60), (42, 52, 57, 60), (45, 52, 57, 60), (44, 50, 56, 59)]
ROOTS = [45, 50, 41, 40]


def at(bar, step):
    """Seconds from the first beat one to a sixteenth."""
    return (bar * 16 + step + (SWING if step % 2 else 0)) * BEAT / 4


def drums():
    notes = []
    for bar in range(BARS):
        kicks = [(0, 127), (7, 80), (8, 127)] if bar % 2 == 0 else [(0, 127), (8, 127), (11, 84)]
        notes += [(at(bar, s), KICK, v, 0.1) for s, v in kicks]
        notes += [(at(bar, s) + 0.012, SNARE, v, 0.1) for s, v in ((4, 112), (12, 112))]
        if bar % 2 == 1:
            notes.append((at(bar, 15), GHOST, 24, 0.1))
    return notes


def hats():
    rng = random.Random(404)
    return [(at(bar, s) + rng.uniform(0, 0.008), HAT, (26 if s % 4 == 2 else 14) + rng.randint(-3, 3), 0.05) for bar in range(BARS) for s in range(0, 16, 2)]


def bass():
    notes = []
    for bar in range(BARS):
        for half in (0, 1):
            root = ROOTS[(bar * 2 + half) % 4]
            notes.append((at(bar, half * 8), root, 92, BEAT * 1.15))
            notes.append((at(bar, half * 8 + 5), root, 70, BEAT * 0.4))
    return notes


def chord(voice):
    return [(at(bar, half * 8) + 0.014 * voice, CHORDS[(bar * 2 + half) % 4][voice], 62, BEAT * 1.8) for bar in range(BARS) for half in (0, 1)]


# Each part: its channel, the bass's sound and knobs (Control Change), its notes, its level and its place in the mix.
PARTS = {
    "drums": (10, None, {}, drums(), 1.6, 0.0),
    "hats": (10, None, {}, hats(), 0.8, 0.15),
    "bass": (11, 8, {74: 56, 79: 6}, bass(), 0.85, 0.0),
} | {f"chord-{v}": (11, 3, {74: 58, 71: 10, 76: 22, 75: 80, 77: 12, 79: 0}, chord(v), 0.4, (-0.5, -0.15, 0.2, 0.5)[v]) for v in range(4)}


def session(name, channel, sound, knobs, notes):
    """The part as a scripted session: its notes as MIDI bytes, and the waits between them."""
    steps = ['until_display = "---"', 'wait = "300ms"', 'hold = "FUNC"', 'tap = "SUB PAD"', 'release = "FUNC"', 'turn = "CTRL 1", to = 700',
             'until_display = "drU"', 'tap = "REC"', 'until_display = "P 1"', 'wait = "500ms"']
    if sound:
        steps += ['tap = "LO-FI"', 'until_display = "b 1"', 'wait = "300ms"', 'hold = "EXT SOURCE"', f'tap = "{KEYS[sound]}"', 'release = "EXT SOURCE"']
    steps += [f"midi = [{0xB0 | channel - 1}, {n}, {v}]" for n, v in knobs.items()] + [f'wait = "{START}s"', 'cue = "one"']
    events = sorted([(t, 1, [0x90 | channel - 1, n, v]) for t, n, v, _ in notes] + [(t + d, 0, [0x80 | channel - 1, n, 0]) for t, n, _, d in notes])
    now = 0.0
    for t, _, data in events:
        if t > now:
            steps.append(f'wait = "{(t - now) * 1000:.3f}ms"')
            now = t
        steps.append(f"midi = {data}")
    steps.append('wait = "1s"')
    body = "\n".join(f"  {{ {s} }}," for s in steps)
    return (f'name = "the beat: {name}"\nstep = [\n{body}\n]\n[build_files]\n"/404NEXT/BROWSER.BIN" = "BROWSER.BIN"\n'
            '"/404NEXT/DRUMS.PLG" = "DRUMS.PLG"\n')


def read(path):
    with wave.open(str(path)) as w:
        return np.frombuffer(w.readframes(w.getnframes()), "<i2").reshape(-1, w.getnchannels()) / 32768


def write(path, x):
    with wave.open(str(path), "wb") as w:
        w.setnchannels(2), w.setsampwidth(2), w.setframerate(RATE)
        w.writeframes((np.clip(x, -1, 1) * 32767).astype("<i2").tobytes())


def main():
    build, out = sys.argv[1], pathlib.Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    changed = []
    for name, (channel, sound, knobs, notes, _, _) in PARTS.items():
        path, text = out / f"{name}.toml", session(name, channel, sound, knobs, notes)
        if not (path.exists() and path.read_text() == text and path.with_suffix(".wav").exists()):
            path.write_text(text)
            path.with_suffix(".wav").unlink(missing_ok=True)
            changed.append(path)
    if changed:
        subprocess.run([EMULATOR, "script", build, "--record", out, *changed], check=True)
    mix = np.zeros((int(BARS * 4 * BEAT * RATE), 2))
    for name, (*_, level, side) in PARTS.items():
        one = int(dict((c, t) for t, c in json.loads((out / f"{name}.json").read_text())["cues"])["one"] * RATE)
        x = read(out / f"{name}.wav")[one:one + len(mix)]
        print(f"{name:8} peak {np.abs(x).max():.3f}  rms {np.sqrt((x ** 2).mean()):.4f}")
        if name == "drums":
            x = np.tanh(5 * x) * 0.3                      # pushed, as on a tape: longer and rounder
        mix[:len(x)] += x * level * [1 - max(side, 0) * 0.6, 1 + min(side, 0) * 0.6]
    mix *= 0.8 / np.abs(mix).max()
    write(out / "beat.wav", mix)
    write(out / "sample.wav", mix[int((4 - LEAD) * BEAT * RATE):int((4 + 32 + TAIL) * BEAT * RATE)])


if __name__ == "__main__":
    main()
