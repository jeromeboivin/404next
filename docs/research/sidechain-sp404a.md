# Sidechain on the SP-404A: what the MkII does, and what our unit could do

A side study (2026-12-19): could a sidechain like the SP-404MKII's be done on the SP-404A, in 1.07, in a 404Next
extension, or in our own effect programs? The MkII part summarises Roland's *SP-404MKII Reference Manual*
(Version 5.50, English, issue 04), downloaded from roland.com into `out/research/sp404mk2/` for local reading
only: it is never committed. The SP-404A part rests on [`docs/hardware/wsp.md`](../hardware/wsp.md),
[`docs/firmware/preview.md`](../firmware/preview.md) and the probe plans.

## Verdict

- **A ducker is feasible, the cheapest way on the CPU**, in a 404Next extension, without touching the DSP: put
  the key pad on a bus of its own, follow its level in the audio interrupt's mixer hook (where the browser's
  preview and the probe's `SEND` already sit), and turn down the bus that goes through the effect. It acts
  before the effect, not after it as on the MkII, and resampling would record it. One probe session settles
  whether the key's bus plays dry while an effect is on.
- **A true sidechain compressor after the effect** (the MkII's placement) needs the DSP. In an effect program on
  core 1 it depends on one unknown: what core 0 stores at 0x20C/0x20E, which 1.07's COMP alone loads. If that is
  another bus, a new core 1 program is enough. If not, only our own program on core 0 (the mixer) gives the key,
  which is replacement-firmware work and against the probe's current rule of leaving core 0 alone.
- **The MkII's full model** (choose any of five buses as source and target, effects on two buses at once) needs
  our own core 0 program and our own firmware. It's the largest option and has the most unknowns.

## The MkII's sidechain, in short

Page numbers are the manual's.

- **Buses** (p. 30). Samples and the external inputs go to BUS 1, BUS 2 or DRY. BUS 1 and BUS 2 carry the
  performance effects and run in series (routing type A) or in parallel (type B). Both then go through BUS 3
  and BUS 4, two master effects in series. DRY bypasses all four, or can join just before BUS 3 (DRY Routing,
  p. 114, p. 143).
- **Choosing a sound's bus** (p. 33–34). Each sample has an output bus. Holding REMAIN shows each pad's bus as a
  colour, and pads can be moved between BUS 1, BUS 2 and DRY. The external input's bus (INPUT and LINE IN
  together) is a setting of its own: DRY, BUS 1 or BUS 2 (Input Bus, p. 122, p. 142). So the input can be a key
  or a target like a pad.
- **SIDE CHAIN** (p. 117–119; settings table p. 141–142; it's under SHIFT + pad 13, EFX SET, the SIDE CHAIN
  tab, p. 113). It's one compressor, set up globally rather than per pad:
  - SOURCE: the key bus, DRY or BUS 1–4.
  - TARGET: the bus that is turned down, OFF or DRY or BUS 1–4. Any setting other than OFF turns the sidechain on.
  - THRESHOLD (0–255, higher means it acts on quieter keys), RATIO (0–255, the top of the range turns the
    target down to silence), RELEASE (0–255), and GAIN (makeup, 0 to +6 dB). There is no attack setting in the
    manual.
  - Above the threshold, the target is turned down in proportion to how far the key exceeds it. Setting SOURCE
    and TARGET to the same bus makes it an ordinary compressor.
  - DRY can't be source or target when DRY Routing puts it before BUS 3.
- **Where it sits** (the diagram on p. 118): the key is taken at a bus's output, after that bus's effect. The
  compressor sits at the target bus's output, so it acts after the target's effect too. It works across buses:
  for example a kick on DRY ducking BUS 1. The manual's tips (p. 119) suggest the kick on DRY or on its own bus
  in type B, the parts that crowd it on the target, and a release that fits the tempo. They also mention the
  deliberate pumping that extreme settings give.
- **Resampling records it.** In the audio diagram (p. 165), resampling takes the mixer's output, after all buses,
  and a pattern can be resampled with its effects (p. 72). The external input reaches the buses through INPUT FX
  and the input bus selector.
- Apart from this, the MkII's Compressor effect (p. 154) is an ordinary compressor with no key input.

## The SP-404A today (1.07)

What we know, from the project's docs:

- **The CPU mixes, the WSP adds effects.** 1.07's `mixer` (0x0C093000) sums 12 voices into four stereo buses
  of the block it sends to the WSP every 32 frames: channels 0/1, 4/5, 2/3 and 6/7. It takes each voice's bus
  from a word of that voice's state (0 to 3; `preview.md`).
- **There's one effect, on one bus.** With no effect on, 1.07 puts the voices on 4/5. With an effect on it moves
  them all to 0/1, and that bus goes through the effect on core 1 (`wsp.md`, "The model"). So on 1.07 today the
  whole mix goes through the effect on one stereo pair. No second signal is chosen for the effect.
- **Core 0 is the mixer program.** It most likely loads the four buses at 0x3F0–0x3F7, as four pairs (session 44).
  Core 1 reads 0 there, so **core 1 can't see the buses directly.** It only gets what core 0 stores in the 64-word
  ring 0x200–0x23F that the two cores share. Something core 0 stores at an even word reaches the odd word above
  it one sample later (session 43).
- **Effect inputs and outputs.** The two places 1.07 loads an effect in (session 48):
  - In the first place, core 0 stores the input at 0x200/0x202, core 1 loads it at 0x201/0x203, and core 1's
    output at 0x210/0x212 reaches core 0 at 0x211/0x213.
  - In the second place, everything is 4 words higher (0x204/0x206 in, 0x214/0x216 out), and the delay table and
    ports are 0x28 higher.
  - Core 0's own output is most likely 0x3E0/0x3E1, to the converters. That's a guess the chip hasn't confirmed.
- **Core 0 already stores a second pair: 0x20C/0x20E.** It reaches core 1 at 0x20D/0x20F. Of the 29 effects,
  only MFX 12 COMP loads it, alongside its normal input ("1.07's 29 effects on the core model"). The emulator
  doesn't feed it, yet COMP still makes sound on the model (session 48), so what COMP does with it is unknown.
  The source of 0x20C/0x20E is unknown too: another bus, the dry sum, the line input, or a copy of the effect's
  input.
- **Effect programs are ours to write.** The probe runs our own programs on core 1, and the instruction set,
  the delay tables (bit 21 = write, session 49) and the ring are measured well enough for 1.07's effects to run
  on the model. A sample has 1536 steps, and 1.07's effects use 160–350 non-empty ones each. There is room for
  an envelope follower and a gain stage, which take a few dozen steps.
- **The CPU can already change the block before it's sent.** The browser's preview (`pv_stub`) and the probe's
  `SEND` (session 44) both replace the mixer pointer at 0xFFF80F94. They call `mixer`, then change the block.
  That's the hook a CPU-side ducker would use.
- **Resampling.** 1.07 records channels 0/1 of what the WSP sends back. A step of core 0 at 0x19DC chooses
  whether that's the input or the mix. Session 48 resampled through effects on the unit, so whatever changes
  the mix before core 0 sends it back is recorded, and so is anything core 0 or core 1 does to it.
- **The probe's rule** (`wsp-probe-milestone.md`, "Audio safety"): the probe writes only core 1 and leaves core
  0's mixer program alone. 1.07 itself rewrites a few core 0 slots while it runs (0x19DC, and the coefficients
  at 0x1A6B, 0x1A87, 0x1ABB, 0x1ADB).

## On the SP-404A: possible, not possible, unknown

### Possible

1. **A ducker on the CPU, before the effect** (a 404Next extension on 1.07, or our own firmware later):
   - Put the key pad's voice on a bus other than 0/1, say 4/5, by setting its bus word.
   - In the mixer hook, after `mixer` has run, measure the key bus's level each block (peak or RMS over 32
     frames, with attack and release smoothing).
   - Work out a gain from threshold, ratio and makeup, and apply it to channels 0/1, ramping it across the block
     so there's no zipper noise.
   - Unlike the MkII's sidechain, this ducks the effect's input, not its output: a reverb or delay tail isn't
     turned down. For a pumping kick under pads or a loop it's close.
   - It costs about 64 multiply-adds per block in the interrupt.
   - The key can be any pad, or several. It's heard dry on its own bus, or not at all if the hook clears that bus
     after measuring it.
   - The line input could be a key too: the CPU receives the input on channels 0/1 of each block from the WSP,
     except while resampling, when that channel carries the mix.
2. **Ducking a pad's own level** (the same hook, simpler). Leave every voice on 0/1, follow the key voice's own
   samples, and scale the other voices' levels. This needs our own `mixer`, or a second pass of it. It ducks
   individual pads, before the effect.
3. **Ducking in an effect program, if core 0 already feeds a key.** If 0x20C/0x20E carries a bus the effect
   doesn't (see below), a core 1 program can run the effect, then duck its output by the level at 0x20D/0x20F
   before storing at 0x210/0x212. That's a real sidechain after the effect, at sample rate. It's a new effect
   program alone: the CPU part is only choosing the key pad's bus, as in option 1.

### Not possible without our own core 0 program

- **Two effect buses or any choice of source and target, as on the MkII.** On 1.07, one effect sees one bus. Only
  core 0 sees all four buses, and it decides what it passes to core 1 and what it does with the return.
- **Ducking dry buses after the effect, or ducking the whole mix after the effect** (unless 0x20C/0x20E turns out
  to be useful). Core 1 only touches what passes through it.
- Writing core 0 means one of two things. Either a new mixer program that keeps the slots 1.07 rewrites
  (0x19DC, 0x1A6B, …) meaning what they do, or our own firmware, where nothing else writes them. Both need its
  input and output words settled first (open since session 44). They also need the owner to lift the probe's
  core 0 rule, because a bad core 0 program silences the unit until the next power cycle.

### Unknown (would need probing)

- **What core 0 stores at 0x20C/0x20E**, and whether that changes with the effect on or off, the place, the
  voices' buses or resampling.
- **What core 0 does with buses 4/5, 2/3 and 6/7 while an effect is on**: dry to the output, muted, or also
  into the effect. Option 1 needs the key bus to be heard (or deliberately not). The emulator's stand-in sums all
  four, which is only a guess. `preview.md` lists the same question for the preview on bus 0/1.
- **Where the per-voice bus word is** in 1.07's voice state, and where 1.07 sets it when an effect is switched.
  This can be found in the emulator from 1.07's code; no probe is needed.
- **Whether the two effect places can run at once.** If both places' programs run every sample, two effects
  could run in parallel. That would be a first step toward the MkII's two buses, but core 0 still decides what
  each place gets.
- **Core 0's input map** (which block channel reaches which of 0x3F0–0x3F7) and its output (0x3E0/0x3E1).

## Rough effort

| Option | Where it runs | Needs | Size |
|---|---|---|---|
| 1. CPU ducker, before the effect | 404Next extension (mixer hook) | the bus word found in the emulator; probe A below; a UI for the key pad and four settings | small to medium: a few work sessions and one probe session. The panel UI for it is the largest part |
| 2. Pad-level ducking | the same, plus our own `mixer` | `mixer` rewritten to match 1.07's output exactly (the emulator can check it) | medium |
| 3. Sidechain effect on core 1 | a new effect program, plus option 1's bus choice | probe B finding a usable key at 0x20D/0x20F; an envelope follower and gain in the DSP's instructions (no divide: threshold and ratio as piecewise-linear gain) | medium, if B is favourable |
| 4. The MkII's model | our own core 0 program, in our own firmware | probes C and D; a full mixer program; the probe's core 0 rule lifted | large, and the riskiest |

All four can be tried in the emulator first. Options 1 and 2 run exactly there today (CPU code). Option 3 runs on
the core model. Option 4 needs core 0 run on the model, which isn't done yet.

## Probe experiments that would settle the unknowns

- **A. Which buses play dry with an effect on.** The probe's `SEND` writes a different tone onto one bus at a time
  (0/1, 4/5, 2/3, 6/7) with an effect on, such as MFX 13 EQUALIZER, which the model matches exactly. Then either
  resample it, or capture what the WSP sends back with resampling routed to the mix. That tells, for each bus,
  whether it's heard and whether it goes through the effect. Run it once with no effect on, and with the effect
  in each place. It writes only the CPU's block, so it's within the probe's current rules.
- **B. What reaches core 1 at 0x20D/0x20F.** Our program on core 1 copies 0x201/0x203 and 0x20D/0x20F each
  sample to words the CPU reads (as in session 44). Meanwhile `SEND` puts a changing pattern on one channel at a
  time, so each word's source shows by which channel moves it. Repeat with 1.07's COMP chosen beforehand, in
  each place, and while resampling. Also within the current rules.
- **C. Core 0's input and output map.** This is the open item from session 44, with a pattern that changes one
  channel at a time, plus a recording of the unit's output while core 1 stores a marker at 0x3E0. Option 4 needs
  it, and B helps read it.
- **D. Whether both places run at once.** Put our own program in both places, each storing its own counter, and
  read both. This is core 1 only.
- **E. (Emulator, no unit needed)** Find the per-voice bus word in 1.07's voice state and every write to it. Then
  prototype option 1 as a mixer hook and resample a pattern through it in the emulator, which is the project's
  goal anyway.
