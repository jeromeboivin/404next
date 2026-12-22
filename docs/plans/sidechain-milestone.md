# The sidechain: key pads turn the other pads down

**Goal:** on the SP-404SX/A, a pad (the key, a kick say) turns the other pads down while it sounds, and lets them
come back as it fades, the way the SP-404MKII's SIDE CHAIN does: the pumping of a kick under pads or a loop. It
runs in the 404Next extension (`BROWSER.BIN`), on the CPU, without touching the WSP's programs. Resampling,
patterns and MIDI go through it like the pads.

**Inputs:** the side study of what the MKII does and what our unit could do (kept locally, from the MKII's owner's
manual, which is not in the repo); `docs/hardware/wsp.md` (core 0's send and return, probe sessions 50–54); the
extension's loader (`ext.c`) and the browser's mixer hook (`browser.c`); the emulator.

**Status (2026-12-21):** built and working end to end in the emulator; not yet tried on the unit. The decisions
below were made without the owner, who was away: each says what was chosen, as close to the MKII as 12 pads, three
knobs and three digits allow, and why. They are the owner's to change.

## How it works

- **Where.** The audio interrupt mixes the 12 voices by calling 1.07's mixer through the mixer pointer
  (0xFFF80F94), 32 frames at a time. The browser's preview already puts a hook of its own there. The sidechain adds
  a second hook in the same chain (`browser/mixchain.h`): each hook calls the pointer that was there before it, so
  the preview and the sidechain work together in either order, and either can leave without breaking the other.
- **The key's level.** For each block the hook adds up the key voices' samples as the mixer will (sample × level ×
  gain >> 17, left and right) and takes the block's peak. It only reads them.
- **The gain** (`browser/duck.h`): the peak's level in dB above the threshold, times the ratio, is how far the
  targets go down; the attack is one block, and the release brings them back with the time constant set. All in
  integers (base-2 logarithms in Q16, with tables): the extension has no division and no floating point.
- **Applying it.** For one block, the hook scales the level word of each target voice in 1.07's voice table, calls
  the next hook (in the end 1.07's mixer), and puts the words back. The mixer does the rest as always: buses, fades,
  clamping.
- **Exactness.** With the sidechain off, or no pad a key, the hook is not in the chain at all. On, with the targets
  at unity gain (no key sounding, or all reduction released), it changes no word, and the release reaches unity
  exactly. So pads play bit for bit as before unless the key is turning them down; the emulator checks both.
- **Cost.** About 3 multiply-adds per key voice per frame, and one multiply per target voice per block. With one
  key, that's about 100 multiply-adds per 0.73 ms block.

### Why not a bus of its own (the study's option 1)

The study's first idea put the key on a bus of its own and turned down the bus the targets are on. Experiment E
found, in the emulator, that this can't work on 1.07:

- **The per-voice bus word** is word 72 of 1.07's voice table (byte 288 + 4 × voice), next to the left and right
  sample pointers (words 24 and 36), the level (word 48, 0x80 as a rule) and the gain (word 60, the pad's level).
  Each voice's object starts with its pad (0–119; 0xFF when idle).
- **1.07 rewrites the bus word of every voice every block**, from the pad's settings and the effect's state, just
  before it mixes. The mixer puts bus 0 on channels 0/1, bus 1 on 4/5, bus 2 on 2/3 and bus 3 on 6/7. So a bus word
  set by the extension lasts one block at most.
- **All four buses are in use**, so there is no free one for a key.
- **The mixer pointer is written only at power-on**: once at about 34 ms, then to the mixer from about 2.8 s. It isn't
  written while resampling or sampling, so a hook stays put through both.

The study's option 2, turning down each target's own level, needed "our own mixer, or a second pass of it".
Scaling the level words for one block and putting them back gives the same thing with 1.07's own mixer, and
doesn't depend on buses at all.

## What sessions 50–54 settle among the study's open questions

The study left five questions; `docs/hardware/wsp.md` (core 0's send and return, traced on the model; sessions
50–54) settles some of them:

| Study's question | Now |
|---|---|
| What core 0 stores at 0x20C/0x20E | **Settled on the model:** the first bus scaled by 43/32, the same signal as the effect's send, whatever the levels. It isn't a separate key, so the study's option 3 (a sidechain effect on core 1 keyed from there) is out unless our own core 0 program feeds it. What reads it is not known. |
| Where the per-voice bus word is, and where 1.07 sets it | **Settled in the emulator** (experiment E, above): word 72 of the voice table, rewritten by 1.07 every block. |
| What core 0 does with buses 4/5, 2/3 and 6/7 while an effect is on | **Partly.** On the model, with an effect chosen, core 0 sends the first bus (0x3F0/0x3F1) × 43/32 to the effect, gets the return at × 1, and adds the scaled bus at the dry level, which is 0 with any effect chosen (0x4000 with none). The third bus's load carries the same 43/32. What reaches 0x3F0–0x3F7 from which block channels is not measured on the chip, so the other buses' fate is still open. The sidechain doesn't depend on it: it turns voices down before buses. |
| Whether the two effect places run at once | **Partly.** Choosing an effect changes 2 of core 0's steps, the two places alternating from one effect to the next: 1.07 uses one place at a time. Whether both can run is still open. |
| Core 0's input and output map | Still open (since session 44). |

Also from wsp.md: **a resample goes through core 1 even with no effect on**, 1.07 putting every voice on the
first bus while resampling. That fits the bus word being rewritten every block, and means the sidechain's
ducking is in what a resample records, since it acts before the mix.

## Decisions (made for the owner, 2026-12-21)

- **Which pads are keys, which are turned down: a role per pad.** The MKII chooses a source bus and a target bus.
  The SP-404A has no buses a player can choose (1.07 sets them), and 12 pads a bank, each with an LED: so each pad
  has a role. **Target** (the default: turned down), **key** (turns the targets down), or **left alone**. A pad
  pressed on the page takes the next role. Its LED shows it: a key lit, left alone blinking, a target dark. Any
  number of keys; all keys together are one key signal, as a bus would be. Why: the source pads are easy to choose
  and to see at a glance, on the pads themselves, and the default (everything a target) makes the usual case, one
  kick ducking everything else, two presses.
- **The settings: the MKII's, in its ranges.** THRESHOLD 0–255 (higher acts on quieter keys: −threshold/4 dB),
  RATIO 0–255 (ratio/64 dB down for each dB over; 255 down to silence), RELEASE 0–255 (a time constant from 10 ms
  to 2.5 s, doubling every 32), GAIN 0.0–6.0 dB (makeup on the targets). No attack, as on the MKII (one block, 0.73
  ms). The manual gives the ranges but not the curves; the curves are ours (see the hardware checklist).
- **The knobs.** CTRL 1 threshold, CTRL 2 ratio, CTRL 3 release, SHIFT + CTRL 3 makeup gain. The value shows for a
  second as the knob turns (gain as `3.5`). Why: three knobs for the three settings a player turns most, in the
  MKII's order; gain is the one set once.
- **On and off: REC**, lit when on. The display shows `S.on` or `S.oF`, or while the targets are turned down by
  1 dB or more, by how much (`-12`), so the page doubles as a gain-reduction meter. The MKII turns it on by choosing
  a target; we have no target setting, so REC does it, as REC confirms elsewhere in 404Next.
- **Defaults.** Off, every pad a target, threshold 128 (−32 dB), ratio 100, release 128 (160 ms), gain 0.0.
- **The page: SUB PAD inside the extension.** SHIFT + SUB PAD opens the extension on the page used last (the browser
  after power-on); SUB PAD then goes from the browser's folders to the sidechain page and back; CANCEL closes. SUB
  PAD is lit on the sidechain page. Bank buttons choose the bank shown (pressed again: F to J). Panel pads don't play
  on the page (they set roles); patterns and MIDI do, so the ducking can be heard while setting it. Why: the
  loader's room in the update file is full (1024 of 1024 bytes), so no new combination can open it without moving
  code; the browser already owns SHIFT + SUB PAD, and the step-entry work owns pattern mode's entry. SUB PAD is the
  one button the browser didn't use.
- **Kept across a power cycle,** in `/404NEXT/SIDECHN.BIN` (132 bytes: `SCH1`, on, the four settings, three spare
  bytes, the 120 pads' roles), written half a second after the last change while the extension is open, and read
  the first time it opens after power-on. A file with anything out of range is ignored (the defaults instead). Why
  a file of its own: ADR 0007's single `404NEXT.BIN` isn't in the code yet; the sidechain's settings move into it
  when it is.
- **It works from the first time the extension is opened after power-on,** closed or not, until power-off. The
  loader loads the extension only when SHIFT + SUB PAD opens it, so before that nothing is ducked even if the
  settings say on. Loading it at power-on would be a loader change (room it doesn't have): the owner's call.
- **Before the effect, not after it.** The MKII ducks the target bus's output, after its effect, keyed from the
  source bus's output. Here the targets' voices are turned down before the mix, so an effect's tail (delay, reverb,
  the looper) isn't ducked, and the key is the key pads' own sound, before any effect. For a kick ducking pads or a
  loop it's close; an effect that depends on level (COMP, the drives) sees the ducked targets.
- **What the key hears.** Pads at their level (the pad's level and the voice's level, as the mixer weighs them),
  left and right. Patterns and MIDI play pads, so they key and duck like the pads. Chop mode's hidden slices (pads
  above 120) are targets.
- **Not done** (as on the MKII or not, but out of reach for now): the line input as key or target (the CPU gets it
  from the WSP, but not while resampling); a pad that is both key and target (the MKII's same-bus compressor);
  ducking after the effect, which needs our own core 0 program.

## Checked in the emulator

- `firmware/src/tests/test_sidechain.c` (host): `duck.h` against floating point — the logarithm and its inverse,
  unity exactly, the threshold, the ratio (0, 64, 128, 255), the release's time constants, the return to unity
  exactly, the attack, the makeup gain and the display's dB.
- `firmware/tests/scripts/sidechain-ducks-the-pads.toml` (the flash gate): the page from the panel (SUB PAD lit,
  REC, the knobs' values shown, roles on the LEDs); with no key sounding the target plays bit for bit; the key turns
  it from −6 dB to below −14 dB and it comes back within 1.5 s; a pad left alone isn't turned down.
- `firmware/tests/scripts/sidechain-keeps-its-settings.toml`: the settings and roles survive a power cycle.
- `crates/four0four-next-machine/tests/sidechain.rs`: with the sidechain off, target and key together are bit for
  bit as with the extension never opened, and on with no key sounding the target is too; the key turns the target
  down by more than 10 dB with no effect, and with FILTER+DRIVE on (the WSP running the effect); a pattern of the
  target and the key, resampled onto a pad, holds the target turned down after each key.
- The browser's scripted sessions, with the preview going through the same chain.

## Hardware checklist (for the owner, when there's time)

Load the build and `BROWSER.BIN` as for the browser. A kick-like key on A2 (short, loud) and a held pad or loop on
A1 are enough.

1. **The page.** SHIFT + SUB PAD opens the browser (`F 1` or `ENP`); SUB PAD shows `S.oF` and lights SUB PAD. Bank
   LEDs show bank A; REC dark. Pad presses change their LEDs (dark → lit → blinking → dark) and play nothing.
2. **The knobs.** CTRL 1, CTRL 2, CTRL 3 and SHIFT + CTRL 3 show values for a second, from 0 to 255 (gain 0.0 to
   6.0), the whole travel used. Note whether the ranges feel like the MKII's: threshold where ducking starts on a
   kick at pad level 127, ratio where it gets extreme, release in time with the tempo.
3. **The ducking.** A2 a key, REC lit, CANCEL. Play A1 held and hit A2: A1 dips and comes back. No clicks at the dip
   or the return, no dropouts, nothing else changes. With REC dark (or no key), A1 sounds as before.
4. **The meter.** On the page, with a pattern playing target and key: the display shows `-NN` on each kick.
5. **With an effect.** FX 1 (FILTER+DRIVE), FX 3 (DELAY), MFX 12 (COMP) on: the ducking is heard, the delay's repeats
   are not ducked. Note how it sounds against the MKII's (which ducks after the effect).
6. **Buses.** With an effect on: are the key and the targets heard as without the sidechain? (1.07 chooses the buses;
   this checks nothing in the sidechain changes them.) With a pad set to bypass the effect, if 1.07 offers it.
7. **Resampling.** Resample a pattern of the target and the key: the new pad holds the dips.
8. **Saving.** Change settings, wait a second, power off and on, open the extension, SUB PAD: the settings and LEDs
   are as left. Check `/404NEXT/SIDECHN.BIN` on the card (132 bytes).
9. **Before the first open.** After power-on, before SHIFT + SUB PAD: no ducking. After opening and closing it:
   ducking, the browser's preview still works.
10. **Load.** Twelve voices playing, several keys, a pattern at a fast tempo: no dropouts, the panel as responsive as
    without the sidechain.
11. **The browser.** Previewing a file with the sidechain on and a key sounding: the preview plays. Note whether it
    is ducked (the emulator doesn't check this).
