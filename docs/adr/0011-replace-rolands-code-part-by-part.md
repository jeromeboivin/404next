# Replace Roland's code part by part, with C that behaves the same

The owner first asked for an open source copy of 1.07, byte for byte. Source that compiles to Roland's exact bytes is
derived from Roland's code, so we could not publish it as ours. We chose publishable source over identical bytes: we
replace one part at a time, inside the user's own 1.07, with C of ours that a user can't tell from the original.
Some sessions (readers) study Roland's code and write descriptions; others (writers) write our code from the descriptions
and never see Roland's. This moves on from [ADR 0001](0001-fork-extrafirmware-instead-of-rust-replacement.md), which only
extended the stock firmware.

## Considered Options

- **Byte-for-byte source:** rejected: not publishable, and it needs Roland's compiler.
- **Reading Roland's code and rewriting it in the same session:** faster. Rejected: hard to show that the result isn't
  derived from theirs.
- **A complete firmware beside Roland's:** rejected: nothing to install for a long time, and nothing to compare part by
  part.
- **C++, as Roland used:** rejected: its reason was matching bytes, and our device code is already C.

## Consequences

- Behaviour is compared, not bytes, in the emulator.
- The effects end up as our own programs, as exact as possible, but not identical. Until then each comes from the user's
  file, as does every part not replaced yet.
- Replacements ship inside 404Next releases, after 3.10.
- Whether the separation is enough to publish is still being researched; no replacement is written before that is settled.
