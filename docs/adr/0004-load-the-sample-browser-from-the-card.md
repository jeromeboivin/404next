# Load the sample browser's code from a file on the card, not from the update file

The sample browser needs about 4–6 KB of code. EXTRAfirmware v2.30 has already filled every reclaimed hole in
Roland's 1.07 image: only the free area above the vector table has room, about 440 bytes once EXTRAfirmware's
variables move out of it. So the patched update file keeps only a small loader. The browser's code goes in a
second file on the card, which the loader reads into reserved RAM the first time the owner presses FUNC + SUB PAD. The patcher produces both files.

We decided this because the one safety property we rely on is that Roland's card updater runs at every
power-on, before any extension code. While that holds, any bad build can be replaced from the card. With the
code on the card, nothing new runs at power-on: a broken browser file can at worst crash the unit after boot,
which a power cycle and a card update undo.

## Considered Options

- **Code appended to the update file, run from flash:** one file only. Rejected because it depends on Roland's
  bootloader ignoring bytes after the compressed image. We don't have the bootloader, the emulator can't test it,
  and a wrong guess could stop the unit from booting.
- **More reclaimed Roland code:** one file and no new risk. Rejected because the work is slow, the code would
  be split into pieces of a few hundred bytes, and there may not be 4–6 KB of dead code left.

## Consequences

- The owner copies two files to the card. Without the browser file, FUNC + SUB PAD does nothing (the loader
  has no room for a message).
- The loader and the browser file carry a version, in the file's magic, so a mismatched pair is refused
  rather than run.
- The browser's code must be linked for the reserved RAM, and RAM must be reserved for it from Roland's heap.
- The loader only fit once EXTRAfirmware's variables moved from the free area to the heap RAM it already
  reserved, which the loader clears on its first tick.
- Later extensions can be loaded the same way.
- Changed for the first release (B4): the patchers make only the update file. `BROWSER.BIN` holds only our code, so
  it ships as an asset of the GitHub release, and the patch data records its hash. The card folder is `/404NEXT`
  ([ADR 0005](0005-release-under-our-own-name.md)).
