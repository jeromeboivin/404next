# The drums: a drum synth and sequencer after the PO-32's, on the SP-404's pads

A prototype on the branch `po32-drum-synth`, made for the owner on 2026-12-21 and 22. The reference is `pythonic`, the
owner's drum synth in Python with the PO-32's audio transfer, and the
[PO-32's guide](https://teenage.engineering/guides/po-32/en). **Everything here runs in the emulator; none of it has
run on an SP-404 yet, and no real PO-32 has been compared by ear or taken part in a transfer live.** How to use it is in
the [user guide](../../firmware/docs/USER_GUIDE.md#drums).

## What there is

| Part | File (`firmware/src/firmware/drums/`) | What it does |
|---|---|---|
| The voice | `voice.h`, `dmath.h` | pythonic's classic synth path, in single-precision C; four of them, mono |
| The sequencer | `seq.h` | 16 sounds, 16 patterns of 16 steps, chains, accents, locks, multiples, swing, 16 effects |
| The transfer | `modem.h` | the PO-32's audio signal, both ways: sounds, patterns, knobs, tempo, chain |
| The plugin | `drums.c` | the page, the audio interrupt, recording, bounces, the file `/404NEXT/DRUMS.BIN` |
| The first bank | `kit.h` | 16 sounds and 8 patterns of ours, made by `src/tools/make_kit.py` from pythonic's own presets |
| Metal and partials | `extra.h`, `extra_kit.h` | A prototype: [drums-live-metal-partials.md](drums-live-metal-partials.md) |

It is a plugin ([ADR 0009](../adr/0009-plugins-on-the-card.md)), `DRUMS.PLG`; everything 404Next had stays as it was.

`scripts/play-firmware.sh [folder]` builds it all and opens it in the emulator's window; what is in the folder (a `LIBRARY`,
say) goes on the card too. The card is kept in `out/play.img`.

## The gestures, and why

- **Sixteen keys on twelve pads.** Pads 1 to 12 are keys 1 to 12, and BANK A to D are the fourth row, 13 to 16. They
  have LEDs, they are next to the pads, and the drums have no use for banks. A column is a voice on the PO-32, and
  still is. BANK E, the button left over, is the PO-32's accent button. Splitting the 16 steps over two pages of pads was
  the other way: it hides four steps and breaks the columns.
- **Two knobs.** CTRL 1 is pitch and CTRL 2 morph, as the PO-32's A and B. CTRL 3 is the drums' level.
- **Each PO-32 button has the SP-404 button of the nearest meaning**: write is REC, play is SUB PAD (it also opened the
  page), sound is EXT SOURCE, pattern is PATTERN SELECT, BPM is TIME/BPM, FX is HOLD (effects are held).
- **HOLD's effects are the synth's, FX 1–5 and MFX are the SP-404's**, and both work at once: the drums go through the
  bus pads go through.
- **What the PO-32 hasn't:** TAP TEMPO, following the SP-404's own sequencer, bouncing to a pad (RESAMPLE), and a key
  that always plays its sound (FUNC held), since write mode takes the keys.
- **Left out:** the PO-32's clock, alarm and click-track sync modes. Following the SP-404's sequencer stands in for sync.

## Resampling, two ways

- **The bounce** (RESAMPLE on the page) renders the pattern, the chain, or one sound, without playing it, to
  `/404NEXT/BOUNCE.WAV`; Roland's own import then puts it on the pad. It is exactly as long as its bars, so it loops.
- **Live:** close the page while the drums play and use the SP-404's own RESAMPLE: they are in what it records, with
  pads and the effect.

## Findings about the PO-32

From two recordings of real PO-32s sending their contents (pythonic's `audio_transfer/`), decoded with good checks:

- **An effect's byte** holds the effect in its low four bits, from 1, the 16th as 0, and in its high four the step the
  effect began in. So a sweep recorded over several steps carries on through them.
- **Accents** that sound are bit 7 of each hit's own byte; the pattern's 16-bit accent mask is only the editor's.
- **Pitch** bytes are not in semitone steps, a swing of 1 and a chain of 22 occur.
- **Which effect has which number** is inferred from the order of the 16 in the synth's developer's
  [account of them](https://soniccharge.com/forum/topic/893-po-32-synth-engine-fx), and what each does from the same
  text. No recording settles it.

Transfer format: the notes of [libpo32](https://github.com/ericlewis/libpo32) (MIT) and pythonic's `po32_codec.py`. The
code is our own. The factory sounds in those recordings are Teenage Engineering's and are not in this repository.

## Checked

| What | How | Result |
|---|---|---|
| The voice against pythonic | `src/tests/test_drums_voice.py` | sounds without noise agree to about 1e-4 |
| The transfer against pythonic | `src/tests/test_drums_modem.py`, both ways | the same bytes |
| Sequencer, effects, transfer | `src/tests/test_drums.c` (in `run_tests.sh`) | 1.5 million checks; the transfer with noise, at 2 % of full level, 1 % fast or slow |
| The SP-404's processor against this computer | `tests/drums.rs`, three patterns | the difference is −69 dB or lower |
| A transfer from one emulated SP-404 to another | `tests/drums.rs` | 35 s, everything arrives |
| The two recordings of real PO-32s, into the emulated line input | `tests/drums.rs`, by hand with `TRANSFER_WAV` | both received |
| Steps, locks, multiples, accents, copy, clear, recording by hand, of effects and knobs | `tests/drums.rs`, reading the saved file | as described in the guide |
| Following the SP-404's sequencer | `tests/drums.rs` | drums 1.5 to 10 ms ahead of the pads |
| Bounce, live resample, an SP-404 effect on the drums | `tests/drums.rs` | as described |
| The page, settings after a power cycle, plugins missing | `firmware/tests/scripts/drums-*.toml`, `plugins-left-out.toml` | pass, with every older session |
| Processor time | `tests/drums.rs` | 31.6 million instructions a second for a pattern with the LFO effect; the processor runs at 200 MHz |

The last figure is instructions, not cycles: the emulator doesn't model the cache or the FPU's waits. An estimate in
cycles, with what it leaves open, is in [drums-performance.md](drums-performance.md).

## Open, for the hardware

1. **Load.** Play pattern 1 with HOLD + 5, then 12 pads at once on top: dropouts? The only real answer on processor time.
2. **The floating-point unit.** 1.07 hardly uses it. The drums save and restore it around their work in the interrupt.
   A crash or a wrong sound here would show within minutes of playing.
3. **The effect.** Whether pads' first bus passes through the SP-404's effect is known in the emulator and not on the
   hardware: [preview.md](../firmware/preview.md) has the browser's preview, on the same bus, heard dry with an effect on.
   If the drums are dry too, they need another bus.
4. **Transfer out.** Turn the SP-404's effects off, play REC + EXT SOURCE into a real PO-32's (or pythonic's) input. Which
   volume it needs is unknown.
5. **Transfer in.** Whether the line input reaches the firmware while no sampling page is open, and at what level. The
   receiver works down to 2 % of full scale.
6. **The effects by ear**, against a real PO-32: numbers and character, 1 to 16.
7. **The card.** Bounce a chain of patterns while a pad plays: does the pad keep playing?
