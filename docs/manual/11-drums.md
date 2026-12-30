# 11. Drums

[Contents](README.md)

> **Prototype, new in 3.10.** It has been played on one SP-404A. **Exchanging sounds
> with a real PO-32 has not been tried.** Details may change.

A drum machine that makes its own sounds, inspired by and compatible with the Teenage Engineering PO-32: 16 sounds, 16 patterns of 16 steps,
chains, 16 effects, and two sound knobs. It can put what it plays onto pads.

It adds new synthesis of its own, in five of the first sounds: a **metal** section, six square oscillators (hats, cowbell), and a
**partials** section, up to 96 decaying sines over bands of noise (shaker, clave, tambourine, cymbals).

The card needs `BROWSER.BIN` and `DRUMS.PLG` in `/404NEXT`.

## Opening it

1. Press **[SHIFT] + [SUB PAD]**, turn [CTRL 1] to `drU` and press [REC].

   ![Choose drU](images/drums-menu.png)

2. The display shows the pattern, `P 1`.

   ![The drums screen](images/drums-page.png)

[LO-FI] opens the other side of this screen, the [bass](15-bass.md) (from version 3.21).

[CANCEL] goes back to the menu. The drums keep playing. To stop them, open this screen again and press [SUB PAD].

## The 16 keys

The 12 pads are keys 1 to 12. BANK [A/F] to BANK [D/I] are keys 13 to 16.

| Key | Key | Key | Key |
|---|---|---|---|
| Pad 1 | Pad 2 | Pad 3 | Pad 4 |
| Pad 5 | Pad 6 | Pad 7 | Pad 8 |
| Pad 9 | Pad 10 | Pad 11 | Pad 12 |
| [A/F] | [B/G] | [C/H] | [D/I] |

The four sounds in a column share one voice: only one of them sounds at a time.

## Playing

1. With the drums stopped, press a key: you hear its sound and it becomes the chosen sound.

   ![A sound is chosen](images/drums-key.png)

2. Press **[SUB PAD]** to play the pattern, and again to stop.

   ![Playing](images/drums-playing.png)

| Do this | To |
|---|---|
| Hold a key while playing | Mute its column |
| Hold [EXT SOURCE] + a key | Choose a sound; while playing, hear its column alone |
| Hold [SHIFT] + a key | Play the sound at any time |
| [CTRL 1] | Pitch of the chosen sound, -15 to 15 semitones |
| [CTRL 2] | Morph between the two versions of the sound, `b 0` to `b99` |
| [CTRL 3] | Level of the drums |
| [FX 1] to [MFX] | The sampler's own effects |

![Choosing a sound](images/drums-choose.png)

![Pitch](images/drums-pitch.png)

![Morph](images/drums-morph.png)

## Effects

Hold **[HOLD]** and a key. The effect lasts as long as you hold the key.

![The LO effect](images/drums-effect.png)

| Key | Display | Effect | Key | Display | Effect |
|---|---|---|---|---|---|
| 1 | `LO` | Octave down, half speed | 9 | `NOI` | More noise |
| 2 | `DST` | Distortion | 10 | `6-8` | 6/8 time |
| 3 | `LNG` | Longer | 11 | `TRI` | Repeat the step in triplets |
| 4 | `DLY` | Delay | 12 | `RPT` | Repeat the step quickly |
| 5 | `LFO` | Pitch up and down | 13 | `FN` | Frequency modulation |
| 6 | `EQ` | Equalizer sweep | 14 | `FLA` | Flam |
| 7 | `PHR` | Pitch and morph sweep | 15 | `SFT` | Soft attack |
| 8 | `UP` | Rising pitch | 16 | `BAL` | Bouncing ball |

The display draws the letter M like an N.

## Writing a pattern

1. Choose a sound ([EXT SOURCE] + a key).
2. Press **[REC]**. The display shows the sound, `S 1`. The 16 keys are now the 16 steps.

   ![Writing](images/drums-write.png)

3. Press keys to put or remove the sound on steps.

   ![A step added](images/drums-step.png)

4. Press [REC] again to go back to playing.

| Do this | To |
|---|---|
| Hold a key + [CTRL 1] or [CTRL 2] | Give that step its own pitch or morph |
| Hold a key + [TIME/BPM] | Repeat hits in the step: 1, 2, 3, 4, 6 or 8 |
| Hold BANK [E/J] + a key | Accent the step |
| Hold [SHIFT] + a key, while playing | Record a sound as you play it |
| Hold [HOLD] + a key, while playing | Record the effect |
| Hold [HOLD] alone, while playing | Erase the effects |
| Hold [REC] + [CTRL 1] or [CTRL 2], while playing | Record the knob |
| Hold [REC] + [SELECT] + a key | Copy the pattern |
| [DEL] + [SELECT] | Clear the pattern |
| [DEL] + [HOLD] | Clear the pattern's effects |
| [DEL] + a key | Clear the step for every sound. With [REC] off: remove that key's sound from the pattern |
| [DEL] + [EXT SOURCE] + a key | Restore the original sound of that key |

![Repeated hits on a step](images/drums-step-hits.png)

## Tempo

| Do this | To |
|---|---|
| Press [TIME/BPM] | Tempo 80, 120 or 140 |
| Hold [TIME/BPM] + [CTRL 2] | Any tempo from 60 to 240 |
| Hold [TIME/BPM] + [CTRL 1] | Swing, `S 0` to `S11` |
| Hold [TIME/BPM] + a key | Level, 16 steps |
| [TAP TEMPO] | Tap the tempo |

![Tempo 140](images/drums-tempo.png)

## Chaining patterns

Hold **[SELECT]** and press a key to choose a pattern. Press more keys, one after the other, to build a chain of up to
64 patterns (`C 2`...).

![A chain of two patterns](images/drums-chain.png)

## Putting it on a pad

1. Press **[RESAMPLE]**. The free pads blink.

   ![Choose a destination](images/drums-bounce.png)

2. Choose a bank and a pad. [CTRL 1] sets how many times the pattern goes round: 1, 2, 4 or 8.

   ![A pad is chosen](images/drums-bounce-pad.png)

3. Press **[REC]**. The pattern or chain lands on the pad, cut to its bars, ready to loop.

- A pad that already has a sample asks `rEP` first. [CANCEL] goes back.
- Hold [EXT SOURCE] + [RESAMPLE] to put only the chosen sound on a pad. You get a single hit, recorded until it goes
  silent, not the sound's part of the pattern.
- From version 3.21: with one of the sampler's effects on, the pattern goes through it. It then plays as it records, and
  the pad is in stereo. [CANCEL] stops it.
- **MEMO:** To record the drums with your pads and effects, press [CANCEL] twice while they play, then use the
  sampler's own resampling.

## Turning it into samples and a pattern

> **New in 3.20.** The card also needs `CONVERT.PLG`.

Makes a sample of each sound, and one of the sampler's own patterns that plays them.

1. Choose the pattern, then hold **[SHIFT]** and press **[RESAMPLE]**. The display shows `PAd`, then the bank.
2. Choose a bank with the bank buttons. The pads it will use blink. Press **[REC]**.
3. The display shows `Ptn`. Press the pad for the pattern, then **[REC]**. It takes 10 to 15 seconds, then shows `don`.

- If a pad or the pattern is already used, it asks `rEP`. [REC] replaces it, [CANCEL] goes back.
- Sounds 1 to 8 always go to pads 1 to 8, so several patterns of the same kit can share a bank.
- The 16 effects are not carried over. A plain hit is the accented sample played softer, so it can sound a little different.
- The tempo becomes the one of all the sampler's patterns, 200 at most.

## Playing with the sampler's patterns

Hold BANK [E/J] and press [TIME/BPM]. The display shows `SYN` and the drums start, stop and keep time with the
sampler's patterns. Do it again to go back to their own tempo (`INT`).

![Synchronized](images/drums-sync.png)

## Playing by MIDI

A keyboard or a sequencer can play the drums, start them and set their tempo: see
[Drums and bass by MIDI](16-midi.md) (from version 3.21).

## Exchanging with a PO-32

> **Not tried with a real PO-32 yet.**

The PO-32 sends and receives all its sounds and patterns as audio. It takes about 35 seconds. The
SP-404 sends it a version without the metal and partials sections, which it can't play.

**Sending**

1. Turn the sampler's effects off and connect its output to the PO-32 input.
2. Start receiving on the PO-32.
3. Hold [REC] and press [EXT SOURCE]. The display shows `SND`, then the progress, then `don`.

   ![Sending](images/drums-send.png)

**Receiving**

1. Connect the PO-32 output to the sampler's line input.
2. Hold BANK [E/J] and press [EXT SOURCE]. The display shows `rdY`.

   ![Waiting to receive](images/drums-receive.png)

3. Start sending on the PO-32. The display ends with `don`, or `Err`.

**NOTE:** Receiving **replaces all your drum sounds and patterns**, and only if everything arrived without error.

## Saving

Everything is saved by itself in `/404NEXT/DRUMS.BIN`. Copy that file to keep a set. Delete it to get the first sounds
and patterns back. [Backup Save](13-other-changes.md#backups) includes it.
