# Move our base to EXTRAfirmware 2.41, once

[ADR 0001](0001-fork-extrafirmware-instead-of-rust-replacement.md) made this a hard fork of EXTRAfirmware, taken at v2.30
and not followed since. Their v2.40 and v2.41 bring what we want too: backups that keep the settings, chords, chromatic
notes and chop slices in patterns, patterns and EXT SOURCE while resampling. They also rearranged their code to free
room, where our areas are full to the byte. We decided to take their v2.41 as our base and move our changes onto it,
for release 3.10. The plan is in [v3.10-milestone.md](../plans/v3.10-milestone.md).

## Considered Options

- **Copy the features one by one onto our base:** our code moves less. Rejected: without their rearranged code there
  is no room, above all for the chords.
- **Go back to their version:** rejected. The sample browser, the features menu, the plugins, step entry, the sidechain,
  the drums and the 12-voice resample are ours only.
- **Follow every later version, or look at each:** rejected by the owner. As in ADR 0001 we take the code once and
  diverge freely.

## Consequences

- A throwaway trial comes first. If our loader doesn't fit their free pieces, this decision is open again.
- Everything on the device has to be checked again, in the emulator and on the SP-404A.
- We inherit their known issue: rarely, under heavy load, a chord's note keeps sounding.
- Their code is under the MIT licence, as our base is: their notice and the credit stay.
- What we keep apart in files of our own moves easily; what we changed in theirs has to be redone. That holds for any
  later move too.
