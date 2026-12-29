/* 404Next: what the host (browser/host.c) and the plugins it loads from the card share: 1.07's routines and words,
   the panel, and the interface between them. See docs/adr/0009-plugins-on-the-card.md.

   A plugin is a file in /404NEXT, linked for its own slot of the extension RAM (the PG_ list below; the slots are in
   src/tools/build.py and host.c). It starts with struct plg_hdr. The host loads the ones that are there the first
   time the extension opens, and calls:
   - init(host): before anything else, from the tick or the UI task (card access allowed, lock 14 not held); not 0: the
     plugin stays out. And again after a Backup Load, its page off, from the UI task with the tick off: it reads its file
     again, with the audio interrupt running.
   - open(): its page comes on. From the tick or the UI task.
   - event(page, e): every Play page event while its page is on. Always 0: a page closes by putting away what it
     changed and calling menu(), on CANCEL from its first screen and on SHIFT + SUB PAD from anywhere.
   - refresh(page): every 100 ms while its page is on, in the UI task: the display and the LEDs are its own.
   - tick(ms): every 100 ms from init on, its page on or not (card access allowed, lock 14 not held). Before a Backup
     Save or Load, once with 1000: what waits to be written is written now.
   The host's menu is the only way from one page to another, but for the generator and the conversion, which open from
   the drums' page and use them (drums/api.h). */
#ifndef PLUGIN_H
#define PLUGIN_H

#define PLG_VERSION 8u               /* bumped whenever this interface changes: a mismatched file is left out. 3: init
                                        after a Backup Load. 4: a fifth slot. 5: two more; one
                                        plugin may open and use another. 6: a larger sixth slot. 7: a larger fourth, and
                                        4 KB of the second's for the third.
                                        8: an eighth page (7 was test builds only) */
#define PLG_MAGIC   (0x34504C00u | PLG_VERSION)   /* "4PL" and the version */

enum { PG_BROWSER, PG_SIDECHAIN, PG_STEPS, PG_DRUMS, PG_RENDER, PG_GENERATE, PG_CONVERT, PG_TRIM, PG_N };

typedef signed char s8;
struct event { int type; unsigned char id; s8 val; };      /* type 0: a button, val 1 pressed; 1: a knob, 0..127 */

typedef void (*mixfn)(void *voices, int n);
struct mixhook { mixfn stub; mixfn volatile next; };       /* the audio interrupt's mixer chain: mixchain.h */

struct host {
    void (*menu)(void);                          /* back to the menu, once the page has put its things away */
    void (*mix_link)(struct mixhook *h);         /* in and out of the mixer chain */
    void (*mix_unlink)(struct mixhook *h);
    int  (*import)(const char *path, int pad, int keep);   /* 1.07's import of a WAV or AIFF file onto a pad (0..119),
                                                    keep: 0 deletes the file after. UI task. 0, or -1 not started */
    int  (*importing)(void);                     /* 1 while it runs; then 0, or what 1.07 said went wrong (IMP_) */
    const struct plg_hdr *(*plugin)(int page);   /* 0 if it isn't there */
    void (*go)(int page);                        /* to the page of one that is, this one's things put away */
};
#define IMP_UNSUPPORTED 4
#define IMP_NOCARD      19
#define IMP_PROTECTED   20                       /* any other: the card is full */

struct plg_hdr {
    unsigned magic, base, size, sum, end;        /* size: the file's; sum: 32-bit sum of its words with this field as
                                                    0; end: of its memory, which the host clears after the file */
    int  (*init)(const struct host *h);
    void (*open)(void);
    int  (*event)(void *page, struct event *e);
    int  (*refresh)(void *page);
    void (*tick)(int ms);
    const void *api;                             /* for other plugins, or 0 */
};
/* base, size, sum and end are filled in by src/tools/build.py */
#define PLUGIN(init, open, event, refresh, tick) PLUGIN_API(init, open, event, refresh, tick, 0)
#define PLUGIN_API(init, open, event, refresh, tick, api) \
    __attribute__((section(".ext.header"), used)) const struct plg_hdr ext_header = { \
        PLG_MAGIC, 0, 0, 0, 0, init, open, event, refresh, tick, api }

/* An entry for 1.07 to call, `name`, around the C function `fn` (up to four arguments, an int back): 1.07's calls
   expect MACH and MACL kept, C's don't. */
#define ROM_STUB(name, fn) \
    extern void name(void); \
    __asm__("    .text\n    .align 2\n" #name ":\n" \
            "    sts.l   mach,@-r15\n    sts.l   macl,@-r15\n    sts.l   pr,@-r15\n" \
            "    mov.l   1f,r0\n    jsr     @r0\n    nop\n" \
            "    lds.l   @r15+,pr\n    lds.l   @r15+,macl\n    rts\n    lds.l   @r15+,mach\n" \
            "    .align 2\n1:  .long   " #fn "\n")

/* ------------------------------------------------------------------ 1.07's routines */

#define R_SHOWS   ((void (*)(const char *s, int f))0x0C0CFF84)        /* display text                     */
#define R_SETPAGE ((void (*)(void *mgr, int slot))0x0C0BE884)          /* show page `slot` (1 = play page) */
#define R_LED     ((void (*)(int led, int v))0x0C0AD8F4)               /* LED: 0 off, 1 on, 2 blink        */
#define R_HELD    ((int (*)(int id))0x0C0BEA7C)                       /* 1 while a panel button is held   */
#define R_LOCK    ((void (*)(int n))0x0C0EE838)                        /* card lock 14                     */
#define R_UNLOCK  ((void (*)(int n))0x0C0EE844)
#define R_CARDOK  ((int (*)(void))0x0C0EF484)                         /* a card is in and ready           */
#define R_DELAY   ((void (*)(int ms))0x0C0ED4AC)                      /* the calling task sleeps         */
#define R_OPEN    ((int (*)(const char *path, int mode))0x0C0D2940)    /* files and folders; 1 = read      */
#define R_CREATE  ((int (*)(const char *path))0x0C0D2A04)
#define R_READ    ((int (*)(int fd, void *buf, int n))0x0C0D2A80)      /* a folder: one entry per call     */
#define R_WRITE   ((int (*)(int fd, const void *buf, int n))0x0C0D2B30)
#define R_CLOSE   ((void (*)(int fd))0x0C0D2B8C)
#define R_MKDIR   ((int (*)(const char *path))0x0C0D28A8)
#define R_DELETE  ((int (*)(const char *path))0x0C0D2C50)
#define R_STAT    ((int (*)(const char *path, unsigned *st))0x0C0D306C)  /* < 0: not there; st: 5 words, the 2nd its size */
#define R_MALLOC  ((void *(*)(unsigned n))0x0C0EFF70)
#define R_FREE    ((void (*)(void *p))0x0C0F0010)
#define R_OPURGE  ((void (*)(unsigned a, unsigned n))0x0C080828)       /* operand cache purge over a range */
#define R_PGET    ((int (*)(int id, int i))0x0C082B34)                /* parameters                       */
#define R_PSET    ((void (*)(int id, int v, int i))0x0C08F274)
#define R_POST    ((void (*)(int cmd, int to, int b2, int w6, int w8))0x0C08F244)  /* a 0xA4 message to a task */
#define R_POSTING ((void (*)(int on))0x0C08FCBC)                      /* set around posting, as the import does */
#define R_HAS     ((int (*)(int pad))0x0C0903D4)                       /* the pad (0..119) has a sample    */
#define R_DOTS_ON    ((void (*)(void))0x0C0F15B4)                      /* the display's dots blink         */
#define R_DOTS_OFF   ((void (*)(void))0x0C0F15E0)
#define R_SEQGET  ((int (*)(int what, int i))0x0C0B9A8C)              /* 0: playing; 2: the pattern       */
#define SEQ_TICK  (*(volatile unsigned *)0x0C13B234)                  /* ticks played, 96 a quarter       */
#define SEQ_BLOCK (*(unsigned char * volatile *)0x0C13B230)           /* +2 the current pattern, +4 next  */

/* Pad n's settings are at PADPTR[n]: PADINFO + 32 n, but for chop mode's slices (roland.h has the same two). */
#define PADPTR   ((const unsigned char * volatile *)0x0C17B14C)
#define PADINFO  ((const unsigned char *)0x0C179344)

#define P_PROTECT 5              /* parameters 5..14: bank A..J protected */
#define P_BANK    53             /* the Play page's bank, 0..9 */

/* The audio interrupt calls the mixer through MIXP (with the voices' state and 32 frames); the mixer writes the
   output block of the stream object OUT: its buffer at word 1, plus 1024 times its byte 0; 8 channels of 32 samples,
   one channel after another, the first stereo bus on channels 0 and 1. */
#define MIXER     0x0C093000u
#define MIXP      ((volatile unsigned *)0xFFF80F94)
#define OUT       ((volatile unsigned char *)0x0C17931C)

/* Roland's note handler calls the play request through this word (the fork points it at its req_stub). A page points
   it at its own while it is on, so the pads choose things instead of playing. */
typedef int (*reqfn)(void *q, int kind, int pad, int vel);
#define REQ_PTR   ((reqfn volatile *)0x0C08948C)
#define K_PANEL    6             /* a play request from a pad on the panel */
#define HOLDST    ((volatile int *)0x0CE327DC)   /* by pad: not 0 while a pad with GATE is down or latched */

/* The Play page's event slot: the loader's hook. */
typedef int (*evfn)(void *page, struct event *e);
#define PLAY_EVENT ((evfn volatile *)0x0C12E060)

/* ------------------------------------------------------------------ the panel */

#define BTN_SUBPAD 0
#define BTN_EXT    13            /* pads 1..12 are buttons 1..12 */
#define BTN_HOLD   14
#define BTN_BANK   15            /* BANK A/F .. BANK E/J: 15..19, their LEDs 0..4 */
#define BTN_FUNC   20            /* SHIFT on the SP-404SX */
#define BTN_PTN    22
#define BTN_LENGTH 23
#define BTN_QTZ    24
#define BTN_DEL    31
#define BTN_REC    32
#define BTN_CANCEL 34
#define BTN_LEVEL  39            /* START/END/LEVEL */
#define BTN_BPM    40            /* TIME/BPM */
#define KNOB_CTRL1 0
#define KNOB_CTRL2 1
#define KNOB_CTRL3 2

#define LED_BANK   0
#define LED_LENGTH 14
#define LED_QTZ    15
#define LED_PTN    16
#define LED_BPM    21
#define LED_LEVEL  22
#define LED_HOLD   48
#define LED_PAD    49            /* pads 1..12: LEDs 49..60 */
#define LED_SUBPAD 62
#define LED_DEL    63
#define LED_REC    64

#endif
