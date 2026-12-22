# Render patterns through Roland's own sequencer and voices, not our own player

Pattern render writes a pattern onto a pad, dry, as it sounds when it plays. We decided to produce the audio by
running 1.07's own pattern sequencer, voices and mixer with the audio output detached, and capturing the mixer's
output, instead of reading the pattern file and mixing the pads with our own code. Every pad setting is applied on
the CPU by Roland's code and EXTRAfirmware's wrappers (start and end, reverse, loop and gate, Time Modify,
varispeed, pan, mute groups), so only Roland's engine reproduces all of them, Time Modify above all, which we
would otherwise have to rewrite. The owner chose "exact, as heard" over a quicker build.

## Considered Options

- **Our own player and mixer:** parse the pattern file, stream the pads' files and mix them ourselves. Quicker to
  start, independent of how Roland's sequencer is clocked. Rejected: no Time Modify, and every pad setting would
  be a second implementation that can drift from what the owner hears.
- **Stock resampling with the pattern playing:** real time, through the effects. Rejected for now: limited to
  4 mono or 2 stereo voices, and not a render. (2026-12-12: those limits turned out to be firmware rules; 3.01
  adds the live resample beside the render, see ADR 0008. The render keeps its place: dry, exact passes, a
  seamless loop and no playing along.)

## Consequences

- We must map the sequencer and how it is clocked, and drive it, the voices and the card streaming block by
  block outside the audio interrupt. That is the milestone's main risk.
- If the card streaming cannot run faster than real time, the render runs in real time and plays aloud the dry
  mix it captures, and pads played meanwhile are captured too (decided with the owner).
- The render's level is the mix as heard, so it depends on the real output gain, which we must measure on
  hardware.
