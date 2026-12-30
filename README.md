# 404Next

**New tricks for your SP-404SX or SP-404A.** 404Next is free custom firmware for Roland's classic sampler. Dig
through your sample library and load sounds onto pads right on the machine, with no computer. Bend pads like
tape, play a sample as a keyboard, chop a loop across the pads, write patterns step by step and turn them into loops, pump the
pads with a sidechain, and add a drum synth that makes up its own sounds and patterns.

<p align="center">
  <img src="firmware/docs/images/sample-browser.png" width="300" alt="An SP-404A running 404Next, with the sample browser open: P.1 on the display and seven file pads lit">
</p>

**[Get v3.20](https://github.com/jeromeboivin/404next/releases/tag/v3.20)** ·
[Try v3.21, a pre-release](https://github.com/jeromeboivin/404next/releases/tag/v3.21) ·
**[Make the update file in your browser](https://jeromeboivin.github.io/404next/)** ·
[User manual](docs/manual/README.md) · [User guide](firmware/docs/USER_GUIDE.md)

## What it does

### Sample browser (new in 404Next)

Keep your sounds in folders on the SD card and browse them from the pads. Press **SHIFT + SUB PAD**
(FUNC + SUB PAD on the SP-404SX), then **REC**: the pads light up with your folders, then with a folder's files, and each name
scrolls across the display.

- **Listen first.** Tap a file's pad to hear it, dry, straight from the card. Tap another to compare.
- **Load it anywhere.** Pick a file, press REC, choose a bank and a pad, press REC again. The sound lands on the
  pad just as Roland's own import would put it there, and stays in your library for next time.
- **Any WAV or AIFF**: 8, 16 or 24-bit, mono or stereo, any sample rate.
- **Big libraries welcome**: 12 files a page, ten pages on the bank buttons, and more groups of 120 on CTRL 1.

A pad that already holds a sample asks before it is replaced, and protected banks stay protected.

### New in 3.21, a pre-release

Its parts were tested, but not all of them on a real sampler ([details](firmware/docs/STATUS.md)).

- **Loop trim.** Makes a clean loop of the sample on a pad: it finds the beats, follows them even if the band speeds up, and puts the end 1 to 128 bars
  after the start. Hear the seam, then keep it. In the menu of the browser, as `CUt`.
- **Bass.** A bass synthesizer on the other side of the drums, with 16 sounds and a line for each pattern.
- **Drums and bass by MIDI.** Play and record them from a keyboard, or have them follow a clock.
- **A pitch for each step** in step entry, two octaves up or down.
- **From EXTRAfirmware 2.42:** erase the notes of one chromatic key or one slice in a pattern, and change the octave while recording.

### New in 3.20

- **Generator.** The sampler makes new drum sounds and patterns by itself, with two small trained models that run on the machine: a kit
  and 12 patterns in about a second, while the drums play on. Three knobs choose the type of sound, how daring it is and how busy the
  patterns are. Try as many as you like, and keep what you like. MARK on the drums' page opens it.
- **Drums onto pads.** A pattern of the drums becomes a sample for each sound, and one of the sampler's own patterns that plays them.
- **Step entry** gets free ratchet rhythms, a probability for each step, and volumes.

### Since 3.10

The first four are in the same menu as the browser: **SHIFT + SUB PAD**, then CTRL 1.

- **Step entry.** Write a pattern one step at a time on the pads, with slices, triplets, swing and ratchets.
- **Pattern render.** Put a pattern onto an empty pad, ready to loop, in silence and faster than it plays.
- **Sidechain.** Let a kick pump the other pads.
- **Drums** (a prototype). A drum machine played live by the sampler, inspired by and compatible with the PO-32: 16 sounds, 16 patterns
  and 16 effects on the pads. It adds new synthesis of its own:
  - a **metal** section, six square oscillators, for hats and cowbells;
  - a **partials** section, up to 96 decaying sines over bands of noise, for cymbals, tambourines and claves.

  Sounds and patterns can go to and from a PO-32 as audio, in its own format. The new sections stay on the SP-404: a PO-32 gets
  a version without them. The exchange has not been tried with a real PO-32 yet.
- **Live resample.** Press RESAMPLE while a pattern plays: it plays on while you record it, with all 12 voices, your pads, effects and the input over it.
- **From EXTRAfirmware 2.40 and 2.41:** chords on a chromatic bank, chromatic notes and slices recorded in patterns, and settings kept in Roland's backups, the sidechain's and the drums' too.

### From EXTRAfirmware

- **Varispeed.** CTRL 3 on the TIME/BPM page speeds a pad up or slows it down like a tape or a turntable:
  pitch and tempo move together, from half speed to +7 semitones, or locked to the pattern tempo. The display
  shows the BPM you actually hear.
- **Chromatic mode.** Turn a bank into a keyboard for one sample: pad 1 at its own pitch, each pad a semitone
  up. Play it from the pads or a MIDI keyboard, and resample your melodies.
- **Chop mode.** Cut a loop into 2 to 12 equal slices across a bank's pads, without touching the original on
  the card. Each slice is a normal pad.
- **Mute groups.** Put pads in a group so one cuts off the others, like open and closed hi-hats. Works from
  pads, MIDI and patterns, across banks.
- **Pan.** Every pad gets its own place in the stereo field, with smooth glides when you turn the knob.

Your settings are saved on the card, and a pad's speed, mute group and pan follow its sample when you copy or
exchange it. Pads you leave alone sound exactly as they do on Roland's firmware.

## Built on EXTRAfirmware

404Next stands on the shoulders of **[EXTRAfirmware](https://github.com/good-scoop-labs/sp-404sx-extrafirmware)**
by **good-scoop-labs**. They did the hard part: working out how the sampler's firmware thinks, finding room
inside it, and adding varispeed, chromatic mode, chop mode, mute groups and pan, each one checked on real
hardware and sounding bit-for-bit like stock when switched off. That is amazing work. 404Next is built on their v2.42,
which also brought chords, chromatic notes and slices in patterns, and settings kept in Roland's backups. The sample browser,
step entry, the pattern render, live resample, the sidechain, the drums, the bass, the generator and the loop trim are ours ([what comes from where](firmware/FORK.md)).

If you enjoy these features, go give their repository a star, and support them through
[GitHub Sponsors](https://github.com/sponsors/good-scoop-labs).

## How to get it

You need your SP-404SX or SP-404A, its AC adaptor and an SD card it formatted (back it up first).

1. Download **SP-404SX System Update Version 1.07** from
   [Roland's support page](https://www.roland.com/us/support/by_product/sp-404sx/updates_drivers/39ba2f11-6740-46d0-9286-0229f3c71bf7/)
   (the SP-404A uses the same file) and unzip it.
2. Drop its `sp404sx_up.bin` onto the **[web patcher](https://jeromeboivin.github.io/404next/)**. It makes the
   404Next file right in your browser; nothing is uploaded. It makes 3.20: for the pre-release, see [INSTALL.md](firmware/docs/INSTALL.md).
3. Copy the new file to the card, power on, and wait for `Fin`. Hold MARK at power-on: the display says the version, `3.20`.
4. For the browser, step entry, the sidechain, the drums, the generator and the render, put `BROWSER.BIN`, every `.PLG` file and the two
   `.MDL` files of the same version from the [release page](https://github.com/jeromeboivin/404next/releases/tag/v3.20) in a `404NEXT` folder on the
   card, and your sounds in folders inside a `LIBRARY` folder.

**Coming from an older version?** Change the update file and the files in `404NEXT` together: versions don't mix
([how](firmware/docs/INSTALL.md#coming-from-an-older-version)).

Step by step, with what the display shows at each step: [INSTALL.md](firmware/docs/INSTALL.md).

**Changed your mind?** Install Roland's original file the same way and your sampler is stock again (turn chop
mode off first). Never power off while the display shows `UPd`.

## Tested on real hardware, and on a virtual one

The features are tested on an SP-404A. For the generator and the drums onto pads, a robot on the test card worked the panel through 20
checks, all good, and the sampler's owner then tried them with their own sounds. That was a test build. The update file of 3.20
itself, which differs from it by four bytes, went onto the same SP-404A without trouble ([details](firmware/docs/STATUS.md)). Every build runs first in
**an emulator of the whole machine** that we wrote for this project. It plays the firmware with sound, replays a set of
recorded sessions (press this pad, turn that knob, expect this sound) and only then does a build go
near a real sampler. It comes with a debugger, too.

<p align="center">
  <img src="firmware/docs/images/debugger.png" width="640" alt="The emulator's debugger, running 404Next with the sample browser open; its code panes are blanked out here">
</p>

Curious, or want to help? The [developer guide](docs/DEVELOPERS.md) shows how to build and run it.

## More

- [User manual](docs/manual/README.md): each function step by step, with pictures
- [User guide](firmware/docs/USER_GUIDE.md): every feature, button by button
- [Install](firmware/docs/INSTALL.md) and [troubleshooting](firmware/docs/TROUBLESHOOTING.md)
- [What's new](firmware/CHANGELOG.md) and [what's been tested on hardware](firmware/docs/STATUS.md)
- [Developer guide](docs/DEVELOPERS.md)

Found a bug or have an idea? [Open an issue](https://github.com/jeromeboivin/404next/issues).

## The small print

Unofficial, and not affiliated with, endorsed by or supported by Roland Corporation. Installing custom firmware
is at your own risk. This repository contains no Roland code: you supply Roland's update file yourself. Please
don't share `sp404sx_up.bin` files, stock or modified; they are Roland's code. Share the patcher instead.

Roland, SP-404SX and SP-404A are trademarks or registered trademarks of Roland Corporation; they are used here
only to say which machines 404Next runs on. PO-32 is a product of Teenage Engineering, named here only to say what the drums are
compatible with; 404Next is not affiliated with or endorsed by them.

MIT licence ([LICENSE](LICENSE)). `firmware/` keeps EXTRAfirmware's MIT licence.
