# Live resample by lifting 1.07's resampling rules, not with our own recorder

Stock 1.07 stops the pattern when resampling starts, plays nothing of it while the destination is being chosen,
and parks 8 of its 12 voices while recording, leaving the 4 mono or 2 stereo voices the manual gives. A
prototype (branch `proto/resample-voices`) showed all three are rules in the firmware, not limits of the CPU, the
WSP or the card: with the voice reservation and the sequencer stop removed, the SP-404A resampled 11 voices at
once through Vinyl Sim and a distortion, without dropouts. We decided to make the live resample by lifting
these rules in Roland's own recorder, and to start recording at the final REC wherever the pattern is.

## Considered Options

- **Our own recorder:** capture the mixer's output ourselves while the pattern plays. Rejected: Roland's
  recorder already captures the effects, writes the pad and handles a full card; only its rules are in the way.
- **Recording from the next loop top or bar:** a clean loop every time. Rejected by the owner: REC should record
  when pressed.
- **Starting a stopped pattern with the recording:** rejected by the owner; with no pattern playing, the live
  resample is a plain resample. (2026-12-23: changed by the owner for 3.10. Once the destination is chosen, PATTERN
  SELECT and a pattern start both together, as EXTRAfirmware 2.40 does; the final REC still records at once. See
  [the 3.10 milestone](../plans/v3.10-milestone.md).)

## Consequences

- The voice and sequencer rules may be shared with line-in sampling; lifting them there too changes stock
  behaviour, so L1 must find out and the owner decides.
- With 12 voices streaming while recording, card bandwidth is the main risk. Long, stereo, Time Modify and
  varispeed pads on a slow card must be tried on hardware before release.
- The effects were never emulated, and need not be: voices and the sequencer are decided on the CPU, and the
  effects are checked on hardware.
