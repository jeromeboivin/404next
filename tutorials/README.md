# Video tutorials

Tools that make the 404Next video tutorials: a 3D unit on a desk at night, on which a session of the emulator is replayed while a voice explains it.
What is seen and heard is what the firmware did: a script holds the presses and what must come of them, and no film is made if the firmware does
something else.

The unit has the size and layout of the SP-404A, with our own `404NEXT` marks (ADR 0005). Where each control is comes from the emulator's panel
drawing, `crates/four0four-next-emu/assets/panel.svg`. The shape comes from Roland's manual and from photos; `model/unit.py` gives the figures. The
drawing only sketches the round part with the effect buttons, so `effects.json` has its measures from a photo.

## Making the pictures

Needs Blender 4.5, Node.js 20 or later, Google Chrome and ffmpeg. Everything made goes to `out/tutorials/`, which Git ignores.

```sh
(cd tutorials && npm ci --ignore-scripts)            # Three.js
blender --background --factory-startup --python-exit-code 1 --python tutorials/model/build.py -- \
    crates/four0four-next-emu/assets/panel.svg out/tutorials/scene.glb
node tutorials/render.mjs stills                     # out/tutorials/stills/*.png
node tutorials/render.mjs clip --frames 60           # out/tutorials/clip.mp4, and the time a frame takes
```

The build stops if the unit's size is more than 3 mm away from Roland's figures.

## Reading a script

`scripts/` has a file for each tutorial: what the voice says, and what is seen and heard with it. The voice is
[Kokoro](https://github.com/thewh1teagle/kokoro-onnx), which runs on this computer. Put `kokoro-v1.0.onnx` and `voices-v1.0.bin`, from its
`model-files-v1.0` release, in `out/tutorials/voice/model/`.

```sh
python3 -m venv out/tutorials/voice/venv
out/tutorials/voice/venv/bin/pip install kokoro-onnx soundfile
out/tutorials/voice/venv/bin/python tutorials/voice.py tutorials/scripts/loop-trim.toml     # out/tutorials/loop-trim/voice/*.wav
```

A line is read again only when its words, the voice or the speed change.

## Making the film

After the scene and the voice, with the emulator built (`cargo build --release -p four0four-next-emu`) and a build of the firmware, here `out/v3.21`:

```sh
python3 tutorials/beats/lofi.py out/v3.21/sp404sx_up.bin out/tutorials/beat/lofi               # the sample
python3 tutorials/session.py tutorials/scripts/loop-trim.toml out/v3.21/sp404sx_up.bin         # film.json, and the sessions' records
node tutorials/render.mjs film --name loop-trim --size 640x360 --samples 4                     # a quick look
python3 tutorials/mix.py loop-trim --size 640x360
node tutorials/render.mjs film --name loop-trim                                                # the picture, 1080p
python3 tutorials/mix.py loop-trim                                                             # out/tutorials/loop-trim/loop-trim.mp4, and .srt
```

- **The voice sets the pace.** `session.py` finds when each word is said from the pauses in the voice, and has the presses made then.
- **The camera never moves**, and shows the whole unit from above.
- **The unit never plays while the voice speaks.** `session.py` stops if it does.
- **Time is never sped up.** A wait longer than 1.2 s is left out, and the picture goes dark for a moment there.
- **The sample** is played by 404Next's own drums and bass, over MIDI, in the emulator.
- **The picture** is drawn in pieces of 10 s; a stopped run carries on from the last one. A picture like one of the last few isn't drawn again.
- **A script can have several sessions**, each on a unit just switched on. `takes` puts on a pad what an earlier session resampled. `--run cuts`
  runs only the session `cuts`, with the records there are of the others.
- After a change of the captions only, `session.py --plan` plans the film again without running the sessions.

The second tutorial, `lofi-beat`, is made in the same way. Its sounds come from `hits.py`'s drum hits, which need
[Pythonic](https://github.com/jeromeboivin/pythonic)'s own Python environment, and `worn.py` makes the messy samples out of them:

```sh
<pythonic>/venv/bin/python tutorials/beats/worn.py out/tutorials/beat/worn
```

## The files

| File | What it does |
|---|---|
| `model/unit.py`, `model/desk.py` | Build the unit, and the desk with its objects, in Blender. `model/shapes.py` has the shapes they share |
| `paint.js` | Paints the lettering, the lit buttons and the display from the panel drawing |
| `effects.json` | Where the effect buttons, their names and the green arc are |
| `rubber.js` | The buttons' milky rubber: how light spreads in it, and the glow of the lamps under it |
| `scene.js` | Lights and draws the scene |
| `wood.js` | Draws the table's wood |
| `shots.js` | The camera's places, and the state of the unit in the stills |
| `scripts/`, `voice.py` | The tutorials' words with what is done at each, and what reads them aloud |
| `beats/` | The music that is sampled: `lofi.py` for the loop trim; `hits.py` (drum hits from Pythonic patches), then `worn.py`, for the next one |
| `session.py` | Runs the script in the emulator (`script --record`), and plans the film |
| `film.js` | The film at one moment: the unit's state, the dots, the caption |
| `overlay.js` | The dots that stand for fingers, and the captions |
| `mix.py` | The sound, the subtitles and the finished file |
| `render.mjs`, `page.js` | Run the scene in headless Chrome, and save what it draws |

## How a picture is made

Each picture is the mean of many passes. In each pass the lamp, the light of the room and the lens move a little, which gives soft shadows and
blur out of focus. More passes (`--samples`) give a smoother picture and take longer: on an Intel HD P530, a 1080p frame takes about 0.8 s with
16 passes and 1.5 s with 32. The places are the same in every frame, so nothing flickers.
