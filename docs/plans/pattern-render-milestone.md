# Milestone 3: live resample and pattern render

**Goal:** on the SP-404SX/A itself, two ways to put a pattern onto a pad:

- **Live resample:** the stock resample, with the pattern playing on through it and all 12 voices, effects and
  pads played meanwhile captured.
- **Pattern render:** 1, 2, 4 or 8 passes written onto an empty pad, dry, exactly as the pattern's pads sound.

Stock 1.07 stops the pattern when resampling starts and plays at most 4 mono or 2 stereo voices while it
records. The terms are defined in `CONTEXT.md` (pattern, pass, resampling, live resample, pattern render,
extension file). Release: **404Next 3.10**.

**Changed on 2026-12-23** ([3.10 milestone](v3.10-milestone.md)), and not rewritten below: the render opens from the
features menu, not with RESAMPLE in pattern mode; it is a plugin of its own
([ADR 0009](../adr/0009-plugins-on-the-card.md)), so R2 falls away; its speed is measured on the SP-404A before it is
built; R6 is the 3.10 release.

**R3 to R5 are done (2026-12-23), in the emulator only:** the results are in the [3.10 milestone](v3.10-milestone.md), stage 7. What differs from the text below:
the pad's file is written directly, not by the stock import, and mono is the average of the two sides. How the engine is stepped is in
[`docs/firmware/patterns.md`](../firmware/patterns.md).

**Inputs:** milestone 2's extension loader and browser; the emulator and flash gate; the fork's C code
(`firmware/`); Roland's 1.07 update file and the SP-404A manuals (local only).

## Decisions: live resample (2026-12-12)

The prototype on branch `proto/resample-voices` showed that the limits of stock resampling are firmware rules,
not hardware ones, and its build A resampled an 11-voice pattern through an effect on the SP-404A.
[ADR 0008](../adr/0008-live-resample-by-lifting-rolands-rules.md). As settled with the owner:

- **The stock gesture.** RESAMPLE (SELECT off) → REC → destination → REC, as in 1.07. The SELECT-lit gesture
  below stays the pattern render.
- **The pattern never stops.** It plays on, and is heard, from RESAMPLE through the destination choice, the
  recording and after REC ends it.
- **The final REC starts recording at once,** wherever the pattern is in its loop.
- **No pattern playing:** a plain resample, with all 12 voices, recording from the final REC as sampling does.
- **Everything heard is captured:** the pattern, pads played meanwhile, and the effects that are on.
- **Voices:** all 12, as when not recording.
- **Line-in sampling:** the pattern stops as in stock, and it gets 12 voices too (the reservation is shared, and
  there is no room to keep it apart).

## Decisions: pattern render (2026-12-11)

As settled with the owner:

- **Render, dry.** The result is without effects; the live resample is the way to capture them.
- **Exact, through Roland's engine.** The audio comes from 1.07's own sequencer, voices and mixer, so every pad
  setting is reproduced: start and end, reverse, loop and gate, Time Modify, varispeed, pan, mute groups.
  [ADR 0006](../adr/0006-render-patterns-through-rolands-own-engine.md).
- **Starting a render:**
  1. With SELECT lit (pattern mode), press RESAMPLE. This depends on R1 confirming that stock RESAMPLE does
     nothing in pattern mode.
  2. Press the pattern's pad. Pads that hold a pattern blink.
  3. Set the passes with CTRL 1 (1, 2, 4 or 8) and the tempo with CTRL 2. The display shows the last knob turned.
  4. Press REC, then choose the destination as when sampling. Only empty pads blink, in any bank, and none in a
     protected bank.
  5. Press REC again to start.
- **Tempo.** It defaults to the pattern's tempo. A tempo set with CTRL 2 applies to the render only, and the
  pattern keeps its own.
- **Length.** Exactly the chosen number of passes. Whatever is still ringing at the end of the last pass wraps
  onto the start, as it would when the pattern loops, so the pad loops seamlessly.
- **Level.** As heard when the pattern plays, so a dense pattern can clip, saturating as the output does. Effects
  that are on are ignored.
- **Channels.** The STEREO button decides, as for stock sampling.
- **The new pad.** Its BPM is the render tempo and Loop is on. It's written the way the stock import writes a pad,
  so a full card behaves as it does when stock sampling fills it.
- **While rendering:**
  - The aim is silent and faster than real time, with the percentage done on the display (`  0` to ` 99`) and
    the pads locked.
  - If R3 shows the card streaming can't beat real time, the render runs in real time instead. It plays aloud
    the dry mix it captures, and pads played meanwhile are captured with the pattern. Knobs don't change the
    render.
- **CANCEL** aborts at any point, and the destination pad stays empty.
- **Where the code lives.** In the extension file, which becomes `/404NEXT/404NEXT.BIN`.
  [ADR 0007](../adr/0007-one-extension-file-for-every-card-loaded-feature.md).

## What we already know

| Fact | Source |
|---|---|
| Patterns are `/ROLAND/SP-404SX/PTN/PTN000nn.BIN`; 96 ticks per quarter note, 1–99 measures, about 16,000 notes | 1.07's strings; reference manual pp. 32, 49; the owner's card backup |
| The sequencer (0x0C0BBB48) posts note events of kind 2 into the same queue as pads and MIDI; the sample task plays them through `play_pad` (0x0C084974) | `firmware/docs/DEV_NOTES.md` (chromatic and mute-group work) |
| Pattern tempo ×100 is the u16 at offset 6 of `*0x0C13B230` (default 10200, 4000–20000) | DEV_NOTES, build 10 |
| A 1 ms MTU2 tick adds 24 to a counter, probably the sequencer clock (unproven) | `docs/hardware/core.md` |
| Every pad setting except level, velocity and per-pad LO-FI is known to be applied on the CPU, in the fill path, before the mixer | DEV_NOTES |
| The mixer (0x0C093000) adds 12 voices into four stereo buses, each as sample × level × gain >> 17, 32 frames a block, called from the audio interrupt | `docs/hardware/wsp.md`, `docs/firmware/preview.md` |
| Samples stream from the card: a 64 KB head per pad in RAM, then 24 KB refills queued in the sample task | DEV_NOTES |
| The stock import job writes one file onto one pad with Roland's conversion and rollback; the browser already queues it for a load | `docs/firmware/card.md`, `browser.c` |
| Resampling's voice limit is a rule: the record start parks 8 of the 12 voices (0x0C084EE8, count at 0x0C084EFE and 0x0C084F16) | Prototype, emulator; build A on the SP-404A |
| The sampler start (0x0C090028) stops the sequencer through 0x0C0B9AA4, called at 0x0C09003A | Prototype, emulator |
| The resample page keeps the sequencer running but plays none of its notes while it waits for the destination (first REC to final REC): in state 1 its answer to "may this event sound?" (0x0C0CB170) is "none"; in state 2 the note handler (0x0C089330) drops every event while the recorder mode byte 0x0C17530E is 1 (standby). Pattern notes are event kind 2, pads kind 6 | Prototype, emulator; heard on the SP-404A |
| After the final REC the recorder starts on the next event, a pad or a pattern note even on an empty pad (0x0C08FDDC, armed block 0x0CC1CB88); sound alone doesn't start it | Prototype, emulator; the A12 recording |
| Line-in sampling has its own page, stops the pattern at its first REC and starts at the final REC; it shares only the voice reservation | Prototype, emulator |
| With the first two rules lifted, the SP-404A resampled 11 voices at once through Vinyl Sim and a distortion, without dropouts | Owner's test, 2026-12-12 |
| The extension RAM is 16 KB; `BROWSER.BIN` is 7,456 B; about 1.4 MB of Roland's heap is free after boot | `ext.h`, `browser.map`, sample-browser milestone |

## Unknowns, and where each gets resolved

| Unknown | Needed by | How we find out |
|---|---|---|
| What stock RESAMPLE does in pattern mode, and SELECT on the resample page | R1 | The emulator, with a scripted session |
| The pattern file's format and where a loaded pattern sits in RAM | R1 | The disassembly (scratchpad only), files recorded in the emulator |
| How the sequencer is clocked and how its position, tempo and passes are kept | R1 | The disassembly and traces in the emulator |
| Whether the sequencer, voices and card streaming can be stepped outside the audio interrupt, and how fast | R3 | A throwaway probe in the emulator, then timing on the SP-404A |
| Where level, velocity and per-pad LO-FI are applied (CPU or WSP) | R3 | The disassembly; comparing the mixer's output with the pad's file |
| The real output gain (for "as heard") | R3 | On the SP-404A: resample one dry pad at level 127 on stock and compare with the pad's own file |
| How stock mono sampling makes mono from the two channels | R4 | The disassembly of the sampling copy, and a mono sampling in the emulator |
| Whether the card keeps up with 12 stereo voices, long, Time Modify or varispeed pads while recording, on a slow card | L1 | The rest of the prototype's hardware checklist |
| Room in the loader for the hooks the render page needs (pattern mode, RESAMPLE) | R2 | The loader's map; the existing hook stubs |

## Steps

Each step ends with something runnable and a check that proves it. L1 comes first: it's small and proven.

**L1: Live resample.** Lift the three rules in the fork: the 8 parked voices, the sequencer stop at the sampler
start, and the muting while choosing the destination. The final REC starts recording at once.
Done in place (16 halfwords, no code: every code area of the image is full), see `LIVE_RESAMPLE` in `build.py`
and "Live resample" in `firmware/docs/DEV_NOTES.md`. Sessions: `resample-hears-the-pattern`, `resample-records-at-rec`
(fork, both checking what the new pad holds), `sampling-stops-the-pattern` and `resample-records-a-pad` (every
build). The emulator records the mix while resampling (`docs/hardware/wsp.md`), so only the effects and the card's
real speed remain for hardware. Consequences: line-in sampling gets 12 voices too, and a
resample with nothing playing records from its final REC, as sampling does.
*Done when* scripted sessions show a pattern heard without a gap from RESAMPLE to after REC ends, a recording
that starts on the final REC with up to 12 voices, a plain resample with no pattern, and the gate passes; and
the owner has run the hardware checklist (stereo, long and Time Modify pads, a slow card).

**R1: Research patterns and the sequencer.** The pattern file format, the sequencer's clock and state, and what
RESAMPLE and SELECT do on each other's pages in stock 1.07. Record what we learn in `docs/firmware/patterns.md`,
in our own words and addresses only.
*Done when* the doc explains how to play a pattern from a chosen tick at a chosen tempo, and a scripted session
on 1.07 records what RESAMPLE does in pattern mode.

**R2: One extension file.** Rename `BROWSER.BIN` to `/404NEXT/404NEXT.BIN` and give its header an entry point for
each feature. The loader opens the render page from pattern mode as it opens the browser from FUNC + SUB PAD.
*Done when* every browser session passes with the renamed file, a session shows RESAMPLE in pattern mode
opening an empty render page that CANCEL closes, and Roland's 1.07 still passes the gate.

**R3: The render engine.** Step Roland's sequencer, voices and mixer block by block with the audio output
detached, for N passes plus the tail. Capture the sum of the buses at the measured output gain, saturating, and
wrap the tail onto the start. First a throwaway probe answers whether it can beat real time. If it can't, the
real-time mode decided above replaces it.
*Done when* host or emulator tests show the render of patterns using reverse, loop, gate, Time Modify,
varispeed, pan and mute groups equals the dry output the emulator plays for the same passes, sample for sample
wherever nothing clips.

**R4: Writing the pad.** Write the render as a temporary WAV, mono or stereo as the STEREO button says, and hand
it to the stock import job. Then set the pad's BPM to the render tempo and turn Loop on.
*Done when* sessions show a render onto an empty pad that plays back as the pattern sounded (also after a power
cycle), a full card behaving as with stock sampling, and the temporary file gone.

**R5: The render page.** The flow, the knobs, the percentage display, CANCEL at every step, protected banks, and
the passes (1, 2, 4, 8).
*Done when* scripted sessions cover each decision above, and the gate passes on builds A and B and on 1.07.

**R6: Release 3.01.** The flash gate; the owner's guide, install guide (the renamed file), troubleshooting and
changelog; a hardware test checklist like `hardware-test-3.00.md`.
*Done when* the owner has rendered patterns on the SP-404A following the checklist and the release carries
`404NEXT.BIN`.

## Exit criteria

- [ ] A live resample keeps the pattern playing and heard throughout, records from the final REC with up to 12
  voices and the effects, in the emulator (voices) and on the SP-404A.
- [ ] A pattern renders onto an empty pad from the panel alone, in the emulator (done) and on the SP-404A, and the pad
  loops it seamlessly at the render tempo.
- [x] Every pad setting renders as it is heard, Time Modify included.
- [x] Every decision above has a scripted session, and the flash gate runs them all.
- [x] The owner's guide describes pattern render.

## Risks

- **Card bandwidth while recording live.** 12 voices streaming while the recording is written; only short
  mono and stereo pads were tried. The hardware checklist goes on before L1 ships.
- **Roland's engine is tied to the audio interrupt and the card task.** Stepping it outside them may need deep
  changes, or turn out not to be possible at all. R3 starts with a probe so we find out early. The real-time mode
  is the fallback the owner chose.
- **Card bandwidth.** A render reads up to 12 pad files while it writes one. Faster than real time is a goal,
  not a promise.
- **Room.** The extension's 16 KB are shared with the browser, and the loader's free area is full. New hooks may
  need room taken back from elsewhere.
- **Card writes are not atomic.** A power cut while writing behaves as it does with stock sampling.
- **Roland's licence.** As before: never commit Roland's code or anything derived from it. Notes give addresses
  and behaviour in our own words.
