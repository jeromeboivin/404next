# Card files and the stock import (1.07)

What the sample browser needs from Roland's application to read the library and write pads: its file calls,
how it lists a folder, and how its import puts one file onto one pad. Step B1 of
[the sample browser plan](../plans/sample-browser-milestone.md). The names are in `symbols/1.07.sym`.

Evidence comes from two places:
- reading the application;
- a probe that called these functions in the emulator from 1.07's 100 ms background tick (`autosave`, where
  EXTRAfirmware does its own card work), on a card holding long file names. The probe printed what each call
  returned.

## File calls

All take C strings with absolute paths, and work under lock 14 (`lock` / `unlock`), as Roland's pad-settings
save and EXTRAfirmware's files do.

| Call | Arguments → result | Seen |
|---|---|---|
| `file_open` | (path, mode) → handle, negative on error; mode 1 reads | Opens files and **folders** |
| `file_create` | (path) → handle | Creates or replaces a file |
| `file_read` | (handle, buffer, bytes) → bytes read, negative at the end | On a folder, one entry per call (below) |
| `file_write` | (handle, buffer, bytes) | |
| `file_close` | (handle) | |
| `file_exists` | (path) → nonzero if there | Works with long names |
| `file_delete` | (path) | |
| `file_rename` | (old, new) | Used by the import (below) |
| `dir_create` | (path) → 0 when done | Created `/LIBRARY/Made By Probe`; the card's FAT shows it afterwards |

## Listing a folder

Open the folder with `file_open(path, 1)`, then call `file_read(handle, buffer, 520)` until it returns a
negative number (-19 at the end). Each call fills one entry:

| Offset | Size | Meaning |
|---|---|---|
| 0 | 4 | Attributes: 0x10 set for a folder (folders read 0x50, files 0x40) |
| 4 | 4 | File size in bytes (0 for a folder) |
| 8 | up to 256 | The name, ending with a zero byte |

The result is 9 plus the name's length. Entries:
- come in the order they sit on the card, not sorted;
- include `.` and `..`;
- carry **long names exactly as written**, with case and spaces, up to at least 80 characters in the probe.

The FAT code reads VFAT long names itself, so the browser needs no long-name code of its own.

`list_files` is Roland's own listing, used by the import. It takes a folder, a buffer, a pattern such as
`*.WAV` and a maximum. It keeps files only, matches the three-letter extension without regard to case, and
copies 255 bytes per name. The import calls it for `*.WAV` and `*.AIF`, 120 at most each, into one buffer.

## Order

The import sorts the names with its own table, not plain ASCII as the manual says:
1. the space;
2. the digits;
3. the letters, each capital just before its lowercase (`A a B b …`);
4. the punctuation.

The browser uses the same order.

## How the import writes one pad

`import_file` is a job for Roland's file task. It reads the file name from parameter 46 and the destination pad
from parameter 61 (`param_get`). The pad copy job uses parameters 60 and 61 the same way. Its steps:

1. Builds the source path, `/ROLAND/IMPORT/` and the name, and the destination, the pad's file
   `/ROLAND/SP-404SX/SMPL/<bank>00000<nn>.WAV` or `.AIF` (`pad_file_path`).
2. Deletes any leftover temporary file, keeps a copy of the pad's 32-byte settings record, and releases the
   pad's sample.
3. Renames the pad's old file to the temporary name, so it can be put back.
4. Opens the source, creates the destination, and runs `import_convert`, which reads a WAV or AIFF and writes a
   pad file: Roland's 512-byte header, then the audio.
5. On success, sets the pad's record:
   - start at 512, end at 512 plus the audio bytes;
   - the channels;
   - the tempo it works out from the length;
   - loop and gate both on or both off, depending on that tempo.

   It then saves the pad settings and reloads the pad. Last, it deletes the temporary file **and the source
   file**.
6. On failure, it puts the old record back and renames the old file back.

For the browser, steps 1 and 5 are the only ones that need changing: the source path comes from the library,
and the source must not be deleted. Everything else is Roland's own conversion and bookkeeping. That's why
the browser loads any WAV or AIFF the import accepts, not only pad-format files.

## Still open

- Names with characters outside ASCII (such as `é`): not tried.
- What `import_convert` needs in its context (`0x0C176060`) besides the two handles, and whether the job's
  own error displays (`UnS`) can be reused.
- Lock 14 around the import's steps: the job runs in the file task. Whether the browser can queue the same
  job, or must call the steps itself.
