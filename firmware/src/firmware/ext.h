/* 404Next: the interface between the loader (ext.c, in the update file) and an extension loaded from the
   card (the sample browser, browser/browser.c). See docs/adr/0004-load-the-sample-browser-from-the-card.md.

   The extension file is linked for EXT_BASE, RAM taken from the bottom of Roland's heap (link.ld region extram).
   It starts with struct ext_hdr. The loader reads the whole file to EXT_BASE, checks the header, writes the
   operand cache back over it (that RAM never held code, so the instruction cache has nothing stale), then calls
   the entry points:
   - open(): from the 100 ms tick (card access allowed, lock 14 not held); it always opens, and shows its own
     errors.
   - event(page, e): from the Play page event handler, for every event while open; < 0 = closed (the extension
     has put the Play page back itself).
   - refresh(page): the Play page refresh while open, in place of Roland's and the fork's (returns what they do).
   - tick(ms): from the 100 ms tick while open (card access allowed, lock 14 not held).
   - backup(slot, cb, job): 1.07's Backup Save or Load, `job`, with what the extension adds to it; returns what the job
     does. From the backup page in the UI task, 1.07's tick loop off, open or not (lock 14 not held). */
#ifndef EXT_H
#define EXT_H

#define EXT_VERSION 8u               /* bumped whenever this interface changes: a mismatched file is refused. 2: the update
                                        file keeps 128 KB for the extension, not 16: the plugins (plugin.h) need it.
                                        3: backup(). 4: 140 KB, for a fifth plugin. 5: 172 KB, for the generator and the
                                        conversion. 6: 176 KB, more for the generator (5 was test builds only).
                                        7: 188 KB, more for the drums, for their bass.
                                        8: 204 KB, for the loop trim (7 was test builds only) */
#define EXT_MAGIC   (0x53505800u | EXT_VERSION)   /* "SPX" and the version: one word for the loader to check */
#define EXT_BASE    0x0CE34C54u      /* = CHOPRAM + CHOPRAM_LEN in src/tools/build.py */
#define EXT_MAX     0x4000u          /* EXT_MAX in src/tools/build.py: the plugins' slots come after it */

struct event;
struct ext_hdr {
    unsigned magic, size, sum;            /* size: the file's; sum: 32-bit sum of its words with this field as 0
                                             (for tools: the loader checks the magic and the size) */
    void (*open)(void);
    int  (*event)(void *page, struct event *e);
    int  (*refresh)(void *page);
    void (*tick)(int ms);
    int  (*backup)(int slot, int cb, int (*job)(int slot, int cb));
};

#endif
