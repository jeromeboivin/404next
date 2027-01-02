"""Drum hits from drum patches (.mtdrum), played by Pythonic, the drum synthesizer: synthesis, no recordings.

usage: <pythonic>/venv/bin/python tutorials/beats/hits.py <pythonic> <folder>
Writes a stereo WAV for each hit of HITS. The values after a patch take the place of its own: the kick is tuned to the bass's notes this way.
"""
import pathlib
import re
import sys
import tempfile
import wave

import numpy as np

RATE = 44100
KIT = "kits/Vintage-fit/Roland "
NOTES = {"f": 43.654, "bb": 58.270, "eb": 38.891, "ab": 51.913}
HITS = {
    "kick": ("TR-808/BD 808 Kick 28", {}, 1.2),
    "snare": ("TR-808/SD 808 Snare 03", {}, 0.6),
    "rim": ("TR-808/RS 808 Rim 01", {}, 0.4),
    "hat": ("CR-78/CH CR78 Closed Hat 01", {}, 0.4),
    "tambourine": ("CR-78/OH CR78 Tambourine 05", {}, 0.8),
    # The bass: the long kick, at each note's pitch; and the slide, which comes down to F from the C above.
    **{f"bass-{n}": ("TR-808/BD 808 Kick 25", {"OscFreq": f"{f} Hz", "OscDcy": "2600 ms", "ModAmt": "9 sm", "ModRate": "22 ms"}, 2.6) for n, f in NOTES.items()},
    "bass-slide": ("TR-808/BD 808 Kick 25", {"OscFreq": f"{NOTES['f']} Hz", "OscDcy": "2600 ms", "ModAmt": "12 sm", "ModRate": "420 ms"}, 1.0),
}


def main():
    home, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    sys.path.insert(0, str(home))
    from pythonic.preset_manager import PresetManager
    from pythonic.synthesizer import PythonicSynthesizer

    out.mkdir(parents=True, exist_ok=True)
    for name, (patch, changes, seconds) in HITS.items():
        text = (home / f"{KIT}{patch}.mtdrum").read_text()
        for key, value in changes.items():
            text, n = re.subn(rf'(\b{key}: )"[^"]*"', rf'\g<1>"{value}"', text)
            assert n == 1, f"{patch} has no {key}"
        synth = PythonicSynthesizer(RATE)                 # a new one each time: nothing rings on from the last hit
        with tempfile.NamedTemporaryFile("w", suffix=".mtdrum") as f:
            f.write(text), f.flush()
            PresetManager(synth).load_drum_patch(f.name, 0)
        synth.channels[0].trigger(110)
        x = np.array(synth.channels[0].process(int(seconds * RATE)))
        x[-441:] *= np.linspace(1, 0, 441)[:, None]
        x *= 0.9 / np.abs(x).max()
        with wave.open(str(out / f"{name}.wav"), "wb") as w:
            w.setnchannels(2), w.setsampwidth(2), w.setframerate(RATE)
            w.writeframes((x * 32767).astype("<i2").tobytes())


if __name__ == "__main__":
    main()
