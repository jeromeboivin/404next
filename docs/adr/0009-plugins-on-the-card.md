# Card-loaded features are plugins, one file each, behind one host

[ADR 0007](0007-one-extension-file-for-every-card-loaded-feature.md) put every card-loaded feature in one file sharing
16 KB. The browser, the sidechain and step entry nearly filled it, each reached into the others' code, and the drums
([milestone](../plans/drums-milestone.md)) need 64 KB. We decided that the file the update file loads
(`/404NEXT/BROWSER.BIN`: the browser, and a small host) loads the other features itself, each from a file of its own in
`/404NEXT`: `SIDECHN.PLG`, `STEPS.PLG`, `DRUMS.PLG`. The loader in the update file, full to the byte, keeps knowing one
path and one address, which was ADR 0007's reason against a second file.

- **A plugin is linked for its own place** in the extension's RAM, and starts with a header (`plugin.h`): magic with the
  interface's version, base, size, checksum, and its entry points. The host leaves out a file that is missing, damaged,
  or made for another version or place; the rest works on. `build.py` and `host.c` both list the places, and the build
  stops if they differ.
- **The host gives plugins** the pages (one is on at a time, entered from its menu and left to it), links in the audio interrupt's mixer chain, and Roland's
  import of a file onto a pad. All else a plugin takes from 1.07 is in `plugin.h`, once.
- **The reserved RAM grows from 16 to 128 KB**, taken from the bottom of Roland's heap (1.4 MB) as before. That is the
  main change to the update file, so its patch data must be made again for the next release. The interface version in
  `ext.h` goes from 1 to 2: an update file of 3.00 refuses this `BROWSER.BIN` rather than letting plugins run over its
  heap, and this update file refuses 3.00's.

## Considered Options

- **One larger file (ADR 0007 as it stands):** one file to copy. Rejected: a card without the drums would still give
  them its RAM and load time, and a change to one feature is a new build of all of them.
- **Position-independent plugins, placed as loaded:** no fixed places. Rejected: SH-2A code for that is larger and
  slower, in the audio interrupt above all, and there are four plugins, not forty.
- **Loading a page's plugin when it opens, over the last one's place:** less RAM. Rejected: the sidechain and the drums
  work while other pages are on.

## Consequences

- Supersedes ADR 0007. The rename to `404NEXT.BIN` it planned is not done here; it can still be, with the loader's path.
- An owner copies four files instead of one; those left out only take their feature away.
- Plugins don't know of each other: SHIFT + SUB PAD opens the host's menu, CTRL 1 chooses, REC enters, and a page's
  last CANCEL comes back to it. At first each feature had a shortcut of its own from the browser (SUB PAD, PATTERN
  SELECT, SHIFT + SUB PAD), which the owner found unclear, and each plugin had to know the others'. A new one needs a line in
  the menu and no button.
- Both interfaces are at version 3 since 3.10's stage 6: a Backup Save or Load loads the extension if need be and gives it the job
  (`backup` in `ext.h`), and after a Load the host calls each plugin's `init` again, so that it reads its file again.
- The four places fill the 128 KB; 28 KB of the drums' are unused. A fifth plugin takes from those, or from the heap.
- The fifth is the pattern render (3.10's stage 7), and it took from the heap: 12 KB more, 140 KB in all, at 0x0CE54C54. The drums fill
  theirs by now. The update file sets the heap's start, so both interfaces went to version 4: an update file that keeps 128 KB and
  a host with five places must not meet. In the emulator 1.2 MB of the heap stay free at the worst: every pad full, and the 36 KB the
  render borrows while it runs.
- The drums' bass took 12 KB more from the heap: the reserved RAM is 188 KB, 106 KB of them the drums', and both interfaces went to
  version 7. The bass is part of the drums' file, not a plugin: it runs on their sequencer and shares their page and their time in the
  audio interrupt.
- Step entry's pitch view took 4 KB from the sidechain's place, which used 2.8 of its 8 KB: 4 KB and 16 KB now. Nothing else moves, and the reserved
  RAM and the versions stay as they are.
- MIDI for the drums and the bass took 5 KB more: 3 from the render's place and 2 from the generator's, now 9 and 24 KB, and the drums'
  is 111 KB. The reserved RAM and the versions stayed, so a file of an older build does not fit its place and is left out: all the files on
  the card must be of one build.
- The loop trim is a plugin with a place of its own, 16 KB more from the heap: 204 KB in all, and both interfaces went to version 8.
