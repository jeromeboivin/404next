/* 404Next: the WSP probe, a debug extension (docs/plans/wsp-probe-milestone.md). Never released: build.py --probe
   makes it, and its owner copies it to the card in place of the sample browser's file for a test session. FUNC +
   SUB PAD on the Play page opens it, as it opens the browser.

   It reads experiments from /404NEXT/PROBE.IN, runs them on the WSP, and writes what it read to /404NEXT/PROBE.OUT.
   The display shows the last MARK's number while it runs, then End, or E and an error number (below). CANCEL
   closes it once it has finished. The outputs must be unplugged: the experiments may make any sound.

   Only core 1, the effects core, is written to; core 0, the mixer, is only read. Before the first record the probe
   saves core 1's program (1536 steps) and working RAM (0x3000-0x30BF), and after the last it writes them back, as
   RESTORE does (in a session with KEYs, don't use RESTORE: it runs in the UI task). 1.07 itself rewrites core 1's program and working RAM while it runs, to change effects.

   PROBE.IN: the magic "WPI1", then 16-byte records, each a command byte, a core byte (0 or 1), two zero bytes and
   three big-endian words a, b, c. Indexes are those of the index register: data memory 0x000-0x3FF, steps at
   0x1000 + 4n, working RAM 0x3000-0x30BF, tables 0x4000-0x47FF.
     MARK      1  a = number                       shown on the display, and put in the results
     MEM       2  a = index, b = value             writes a word through the index register (1.07's driver)*
     READMEM   3  a = first index, b = count       reads words through the index register (1.07's driver; b < 65536)
     REG       4  a = offset, b = size, c = value  writes a register of the core directly (size 2 or 4)*
     READREG   5  a = offset, b = size, c = count  reads a register `count` times, as fast as it can
     WAIT      6  a = milliseconds                 lets the 100 ms tick run on (rounded up to whole ticks)
     SPIN      7  a = loops                        a busy loop, within the tick (at most 10^7 loops)
     STEP      8  a = n, b = hw0 << 16 | hw1, c = hw2    writes program step n*
     COEF      9  a = n, b = coefficient           writes step n's third halfword alone*
     CLEAR    10  a = first step, b = count        writes steps as 0000 0000 0000, as 1.07 clears them*
     READSTEP 11  a = first step, b = count        reads steps back: hw0 << 16 | hw1, then hw2, for each
     RESTORE  12                                   writes back core 1's program and working RAM*
     FILL     13  a = first index, b = count, c = value  writes words through the index register*
     READDIFF 14  a = first index, b = count, c = value  reads words; keeps (index, word) of those not c (b < 32768)
     CAPTURE  15  a = blocks                       copies the next blocks the WSP sends on DMA channel 0
     SEND     16  a = pattern                      what the CPU sends the WSP from the next block on: 0 what 1.07
                                                   mixes, 1 channel c (0-7) at (c + 1) * 0x0800 in every frame,
                                                   2 the same plus the frame's number (0-31)
     KEY      17  a = button, b = 1 down, 0 up     a panel button, as the key scan reports it (button ids: 0 SUB
                                                   PAD, 1-12 the pads, 15-19 the banks, 20 FUNC, 25-29 FX 1-5,
                                                   30 MFX, 32 REC, 33 RESAMPLE, 34 CANCEL; up to 44)
     KNOB     18  a = knob, b = position (0-127)   a CTRL knob moved there, as the knob scan reports it (knobs
                                                   0-2, the A/D converter's channels); the knob's real position
                                                   is reported again only when it moves
   * core 1 only. SEND ends with the experiments, as 1.07's mixer comes back.
   A session with a KEY or a KNOB in it drives the unit (choose effects, resample): the Play page is 1.07's until the
   experiments end, its events (the panel's and the KEYs') going to 1.07's own handler and 1.07 drawing the display.
   Its records run from the UI task's knob scan, every 10 ms on every page, instead of the 100 ms tick, which 1.07
   pauses on some pages (resampling); waits count 10 ms a scan. Core 1 is put back at the end only if the
   experiments wrote to it: 1.07 changes its effects itself.
   PROBE.OUT: the magic "WPO1", then for MARK and each read a header word (command << 24 | core << 16 | n), the
   record's a, and n result words. A CAPTURE block is 128 words: 8 channels of 32 16-bit samples, one channel after
   another, two to a word. An error ends the results with the header 0xEE000000 and the word code << 16 | the
   record's number.

   Errors: E01 no PROBE.IN, or not one; E02 unknown command; E03 bad core, size or count; E04 results full;
   E05 PROBE.OUT can't be written; E06 no memory; E07 the blocks didn't come; E08 the audio interrupt's mixer
   isn't 1.07's. */
#include "../ext.h"

typedef signed char s8;
struct event { int type; unsigned char id; s8 val; };

#define R_SHOWS   ((void (*)(const char *s, int f))0x0C0CFF84)        /* display text                     */
#define R_SETPAGE ((void (*)(void *mgr, int slot))0x0C0BE884)          /* show page `slot` (1 = play page) */
#define R_LOCK    ((void (*)(int n))0x0C0EE838)                        /* card lock 14                     */
#define R_UNLOCK  ((void (*)(int n))0x0C0EE844)
#define R_OPEN    ((int (*)(const char *path, int mode))0x0C0D2940)    /* 1 = read                         */
#define R_CREATE  ((int (*)(const char *path))0x0C0D2A04)              /* creates or replaces a file       */
#define R_READ    ((int (*)(int fd, void *buf, int n))0x0C0D2A80)
#define R_WRITE   ((int (*)(int fd, const void *buf, int n))0x0C0D2B30)
#define R_CLOSE   ((void (*)(int fd))0x0C0D2B8C)
#define R_MALLOC  ((void *(*)(unsigned n))0x0C0EFF70)
#define R_FREE    ((void (*)(void *p))0x0C0F0010)
/* The key scan's report (id, pressed): it queues the event for the UI task, as a key press does. */
#define R_KEY     (*(void (*volatile *)(int id, int pressed))0x0C1389C8)
/* The knob scan's report (knob, position 0-127), as it makes it when a knob moves. */
#define R_KNOB    (*(void (*volatile *)(int knob, int pos))0x0C138998)
/* 1.07's own Play page event handler and refresh, as the fork's hooks call them (src/tools/build.py PEV_FN,
   PREF_FN). */
#define R_PEV     ((int (*)(void *page, struct event *e))0x0C0C5384)
#define R_PREF    ((int (*)(void *page))0x0C0C53F4)
/* The UI task's loop calls the knob scan through this literal (reloaded each time), when the A/D converter's
   10 ms conversion is in. */
#define KNOB_LIT  (*(volatile unsigned *)0x0C0D1C48)
#define KNOB_SCAN 0x0C0AD538u
#define KNOB_MS   10

/* 1.07's WSP driver (CWSPDrv): its two objects, one per core, and the methods that reach the memories through
   the index register. Each masks interrupts around its register accesses, so 1.07's own writes can't come
   between the index and the data. */
#define W_WRITE_IRAM ((void (*)(void *drv, unsigned index, const unsigned *v))0x0C0A44CC)
#define W_READ_IRAM  ((void (*)(void *drv, unsigned index, unsigned *v))0x0C0A4504)
#define W_WRITE_STEP ((void (*)(void *drv, unsigned n, const unsigned short *s))0x0C0A46A8)
#define W_READ_STEP  ((void (*)(void *drv, unsigned n, unsigned short *s))0x0C0A4714)
#define W_WRITE_COEF ((void (*)(void *drv, unsigned n, unsigned v))0x0C0A4764)
#define W_DRV(core)  ((void *)((core) ? 0x0CDA95CCu : 0x0CDA95C0u))
#define W_REGS(core) (0x30000000u + ((core) ? 0x200u : 0u))   /* uncached */
#define W_REGS_LEN   0x200u
#define STEPS        1536
#define IRAM         0x3000u
#define IRAM_LEN     192

/* The stream object of DMA channel 0 (WSP to CPU): byte 0 says which of its two buffers, at word 1 and 1024 bytes
   on, the WSP has just filled; word 2 is the callback the block-end interrupt calls, with the object. */
typedef void (*streamfn)(void *stream);
#define STREAM     ((volatile unsigned char *)0x0C179330)
#define STREAM_BUF (*(volatile unsigned *)(STREAM + 4))
#define STREAM_FN  (*(streamfn volatile *)(STREAM + 8))
#define BLOCK_WORDS 128

/* What the CPU sends: each block, DMA channel 1's end handler calls the mixer through MIXP with the voices' state
   and 32 frames, and the mixer writes the block of the stream object at OSTREAM (at its word 1, plus 1024 bytes if
   its byte 0 is set): 8 channels of 32 16-bit samples, one channel after another (docs/firmware/preview.md). */
#define MIXER      0x0C093000u
#define MIXP       ((volatile unsigned *)0xFFF80F94)
#define OSTREAM    ((volatile unsigned char *)0x0C17931C)

#define BTN_CANCEL 34
#define BTN_LAST   44
#define IN_MAX     0x4000u       /* bytes of experiments: 1023 records */
#define OUT_MAX    0x40000u      /* bytes of results, at most */
#define OUT_MIN    0x8000u
#define REC        16
#define CAP_MS     2000          /* the most a capture may take */

enum { C_MARK = 1, C_MEM, C_READMEM, C_REG, C_READREG, C_WAIT, C_SPIN, C_STEP, C_COEF, C_CLEAR, C_READSTEP,
       C_RESTORE, C_FILL, C_READDIFF, C_CAPTURE, C_SEND, C_KEY, C_KNOB };
enum { E_IN = 1, E_CMD, E_ARG, E_FULL, E_OUT, E_MEM, E_CAP, E_MIX };
enum { S_LOAD, S_RUN, S_SAVE, S_DONE };

static const char t_in[] = "/404NEXT/PROBE.IN";
static const char t_out[] = "/404NEXT/PROBE.OUT";
static const char t_prb[] = "PRB";
static const char t_end[] = "END";

static struct {
    unsigned char *in;           /* malloc'd: the experiments, the saved program, then the results */
    unsigned short *prog;        /* core 1's program as saved: three halfwords a step */
    unsigned *iram;              /* core 1's working RAM as saved */
    unsigned *out;
    unsigned outmax;             /* words of room for results */
    int state, nin, rec;         /* rec: the next record */
    unsigned nout;               /* words of results */
    int wait;                    /* ms still to wait */
    int err;
    int keys;                    /* a session with KEYs: the Play page is 1.07's until the end, records run in
                                    the knob scan */
    int wrote;                   /* core 1 was written to: put it back at the end */
    char txt[4];
} p;

/* A capture: the interrupt's hook copies blocks to `to` until `left` is 0. */
static struct {
    streamfn orig;
    unsigned *volatile to;
    volatile int left;
    int ms;                      /* waited so far */
} cap;

static unsigned be32(const unsigned char *b) { return (unsigned)b[0] << 24 | b[1] << 16 | b[2] << 8 | b[3]; }

/* Room for n more words of results. */
static int room(unsigned n) { return n <= p.outmax && p.nout + n <= p.outmax; }

/* c and the last two digits of n (no division: the SH-2A's library isn't linked). */
static void num(char c, unsigned n) {
    static const unsigned tens[] = { 1000000000u, 100000000u, 10000000u, 1000000u, 100000u, 10000u, 1000u, 100u };
    int t = 0, i;
    for (i = 0; i < 8; i++) while (n >= tens[i]) n -= tens[i];
    while (n >= 10) { n -= 10; t++; }
    p.txt[0] = c;
    p.txt[1] = (char)(t ? '0' + t : ' ');
    p.txt[2] = (char)('0' + n);
    p.txt[3] = 0;
}

static void fail(int code) {
    p.err = code;
    if (p.out && room(2)) { p.out[p.nout++] = 0xEE000000u; p.out[p.nout++] = (unsigned)code << 16 | (unsigned)p.rec; }
}

/* The header of a read of n words; where its words go. */
static unsigned *result(int cmd, int core, unsigned a, unsigned n) {
    unsigned *h = p.out + p.nout;
    h[0] = (unsigned)cmd << 24 | (unsigned)core << 16 | n;
    h[1] = a;
    p.nout += 2 + n;
    return h + 2;
}

static void restore(void) {
    unsigned i;
    for (i = 0; i < STEPS; i++) W_WRITE_STEP(W_DRV(1), i, p.prog + 3 * i);
    for (i = 0; i < IRAM_LEN; i++) W_WRITE_IRAM(W_DRV(1), IRAM + i, p.iram + i);
}

/* Block-end interrupt of DMA channel 0: the block just filled, then 1.07's own callback. */
static void cap_hook(void *stream) {
    const unsigned *b;
    unsigned *to = cap.to;
    int i;
    if (cap.left > 0) {
        b = (const unsigned *)(STREAM_BUF + (STREAM[0] ? 1024u : 0u));
        for (i = 0; i < BLOCK_WORDS; i++) to[i] = b[i];
        cap.to = to + BLOCK_WORDS;
        cap.left--;
    }
    cap.orig(stream);
}

static void cap_end(void) {
    if (STREAM_FN == cap_hook) STREAM_FN = cap.orig;
    cap.left = 0;
}

/* SEND's pattern, and the mixer that writes it over 1.07's block. send_stub saves MACH and MACL around it, as
   1.07's code expects of a call (as the browser's preview hook does). */
static volatile int send_kind;
__attribute__((used, noinline)) static void send_mix(void *voices, int n) {
    short *out;
    int c, i;
    ((void (*)(void *, int))MIXER)(voices, n);
    if (!send_kind) return;
    out = (short *)(*(volatile unsigned *)(OSTREAM + 4) + ((unsigned)OSTREAM[0] << 10));
    for (c = 0; c < 8; c++)
        for (i = 0; i < 32; i++) out[32 * c + i] = (short)(((c + 1) << 11) + (send_kind == 2 ? i : 0));
}
void send_stub(void *voices, int n);
__asm__(
    "    .text\n"
    "    .align 2\n"
    "send_stub:\n"
    "    sts.l   mach,@-r15\n"
    "    sts.l   macl,@-r15\n"
    "    sts.l   pr,@-r15\n"
    "    mov.l   1f,r0\n"
    "    jsr     @r0\n"
    "    nop\n"
    "    lds.l   @r15+,pr\n"
    "    lds.l   @r15+,macl\n"
    "    rts\n"
    "    lds.l   @r15+,mach\n"
    "    .align 2\n"
    "1:  .long   send_mix\n");

static void send_end(void) {
    send_kind = 0;
    if (*MIXP == (unsigned)send_stub) *MIXP = MIXER;
}

/* Runs one record; 0 to go on, 1 to wait, < 0 on an error. */
static int run(const unsigned char *r) {
    int cmd = r[0], core = r[1];
    unsigned a = be32(r + 4), b = be32(r + 8), c = be32(r + 12), i, n, *w;
    unsigned short s[3];
    volatile unsigned char *regs = (volatile unsigned char *)W_REGS(core);
    if (core > 1) return -E_ARG;
    switch (cmd) {
    case C_MEM: case C_REG: case C_STEP: case C_COEF: case C_CLEAR: case C_RESTORE: case C_FILL:
        if (core != 1) return -E_ARG;
        p.wrote = 1;
    }
    switch (cmd) {
    case C_MARK:
        if (!room(2)) return -E_FULL;
        result(cmd, core, a, 0);
        num(' ', a);
        return 0;
    case C_MEM:
        W_WRITE_IRAM(W_DRV(core), a & 0xFFFF, &b);
        return 0;
    case C_FILL:
        if (b > 0x10000) return -E_ARG;
        for (i = 0; i < b; i++) W_WRITE_IRAM(W_DRV(core), (a + i) & 0xFFFF, &c);
        return 0;
    case C_READMEM:
        if (b > 0xFFFF) return -E_ARG;
        if (!room(2 + b)) return -E_FULL;
        w = result(cmd, core, a, b);
        for (i = 0; i < b; i++) W_READ_IRAM(W_DRV(core), (a + i) & 0xFFFF, w + i);
        return 0;
    case C_READDIFF:
        if (b > 0x7FFF) return -E_ARG;
        if (!room(2)) return -E_FULL;
        w = result(cmd, core, a, 0);
        for (i = n = 0; i < b; i++) {
            if (!room(2)) return -E_FULL;
            W_READ_IRAM(W_DRV(core), (a + i) & 0xFFFF, w + n + 1);
            if (w[n + 1] != c) { w[n] = (a + i) & 0xFFFF; n += 2; p.nout += 2; }
        }
        w[-2] |= n;
        return 0;
    case C_READREG:
        if (c > 0xFFFF || (b != 2 && b != 4) || a + b > W_REGS_LEN || (a & (b - 1))) return -E_ARG;
        if (!room(2 + c)) return -E_FULL;
        w = result(cmd, core, a, c);
        if (b == 2) for (i = 0; i < c; i++) w[i] = *(volatile unsigned short *)(regs + a);
        else for (i = 0; i < c; i++) w[i] = *(volatile unsigned *)(regs + a);
        return 0;
    case C_REG:
        if ((b != 2 && b != 4) || a + b > W_REGS_LEN || (a & (b - 1))) return -E_ARG;
        if (b == 2) *(volatile unsigned short *)(regs + a) = (unsigned short)c;
        else *(volatile unsigned *)(regs + a) = c;
        return 0;
    case C_WAIT:
        p.wait = (int)(a > 600000 ? 600000 : a);
        return p.wait > 0;
    case C_SPIN:
        if (a > 10000000) return -E_ARG;
        for (n = a; n; n--) __asm__ volatile ("" ::: "memory");
        return 0;
    case C_STEP:
        if (a >= STEPS) return -E_ARG;
        s[0] = (unsigned short)(b >> 16); s[1] = (unsigned short)b; s[2] = (unsigned short)c;
        W_WRITE_STEP(W_DRV(core), a, s);
        return 0;
    case C_COEF:
        if (a >= STEPS) return -E_ARG;
        W_WRITE_COEF(W_DRV(core), a, b & 0xFFFF);
        return 0;
    case C_CLEAR:
        if (a >= STEPS || b > STEPS - a) return -E_ARG;
        s[0] = s[1] = s[2] = 0;
        for (i = 0; i < b; i++) W_WRITE_STEP(W_DRV(core), a + i, s);
        return 0;
    case C_READSTEP:
        if (a >= STEPS || b > STEPS - a) return -E_ARG;
        if (!room(2 + 2 * b)) return -E_FULL;
        w = result(cmd, core, a, 2 * b);
        for (i = 0; i < b; i++) {
            W_READ_STEP(W_DRV(core), a + i, s);
            w[2 * i] = (unsigned)s[0] << 16 | s[1];
            w[2 * i + 1] = s[2];
        }
        return 0;
    case C_RESTORE:
        restore();
        return 0;
    case C_CAPTURE:
        if (!a || a > 0xFFFF / BLOCK_WORDS) return -E_ARG;
        if (!room(2 + a * BLOCK_WORDS)) return -E_FULL;
        cap.to = result(cmd, core, a, a * BLOCK_WORDS);
        cap.ms = 0;
        cap.left = (int)a;
        cap.orig = STREAM_FN;
        STREAM_FN = cap_hook;
        return 1;
    case C_SEND:
        if (a > 2) return -E_ARG;
        if (!a) { send_end(); return 0; }
        if (*MIXP != MIXER && *MIXP != (unsigned)send_stub) return -E_MIX;
        send_kind = (int)a;
        *MIXP = (unsigned)send_stub;
        return 0;
    case C_KEY:
        if (a > BTN_LAST || b > 1) return -E_ARG;
        R_KEY((int)a, (int)b);
        return 0;
    case C_KNOB:
        if (a > 2 || b > 127) return -E_ARG;
        R_KNOB((int)a, (int)b);
        return 0;
    }
    return -E_CMD;
}

static void load(void) {
    int fd, n = -1;
    unsigned i, size = OUT_MAX;
    unsigned char *b;
    while (!(b = R_MALLOC(IN_MAX + STEPS * 6 + IRAM_LEN * 4 + size)) && size > OUT_MIN) size >>= 1;
    if (!b) { p.err = E_MEM; return; }
    p.in = b;
    p.prog = (unsigned short *)(b + IN_MAX);
    p.iram = (unsigned *)(b + IN_MAX + STEPS * 6);
    p.out = p.iram + IRAM_LEN;
    p.outmax = size / 4;
    R_LOCK(14);
    fd = R_OPEN(t_in, 1);
    if (fd >= 0) { n = R_READ(fd, b, IN_MAX); R_CLOSE(fd); }
    R_UNLOCK(14);
    p.out[p.nout++] = 0x57504F31u;                                   /* "WPO1" */
    if (n < 4 || (n - 4) % REC || be32(b) != 0x57504931u) { fail(E_IN); return; }   /* "WPI1" */
    p.nin = (n - 4) / REC;
    for (i = 0; i < (unsigned)p.nin; i++) if (b[4 + i * REC] == C_KEY || b[4 + i * REC] == C_KNOB) p.keys = 1;
    for (i = 0; i < STEPS; i++) W_READ_STEP(W_DRV(1), i, p.prog + 3 * i);
    for (i = 0; i < IRAM_LEN; i++) W_READ_IRAM(W_DRV(1), IRAM + i, p.iram + i);
    p.state = S_RUN;
}

static void save(void) {
    int fd, ok = 0;
    R_LOCK(14);
    fd = R_CREATE(t_out);
    if (fd >= 0) { ok = R_WRITE(fd, p.out, (int)(p.nout * 4)) == (int)(p.nout * 4); R_CLOSE(fd); }
    R_UNLOCK(14);
    if (!ok && !p.err) p.err = E_OUT;
}

static void knob_unhook(void);

static void pr_open(void) {
    p.in = 0; p.out = 0; p.nout = 0; p.rec = 0; p.wait = 0; p.err = 0; p.nin = 0; p.outmax = 0;
    p.keys = 0; p.wrote = 0;
    cap.left = 0;
    send_end();
    p.state = S_LOAD;
    p.txt[0] = 0;
}

static void pr_close(void) {
    knob_unhook();
    if (p.in) R_FREE(p.in);
    p.in = 0; p.out = 0;
    R_SETPAGE(0, 1);
}

/* Everything waits while the experiments run (in a session with KEYs, it goes to 1.07's Play page instead); then
   CANCEL closes. */
static int pr_event(void *page, struct event *e) {
    if (p.keys && p.state != S_DONE) { R_PEV(page, e); return 0; }
    if (p.state != S_DONE || e->type != 0 || !e->val || e->id != BTN_CANCEL) return 0;
    pr_close();
    return -1;
}

static int pr_refresh(void *page) {
    if (p.keys && p.state != S_DONE) return R_PREF(page);
    if (p.state == S_DONE) {
        if (p.err) { num('E', (unsigned)p.err); if (p.err < 10) p.txt[1] = '0'; R_SHOWS(p.txt, 1); }
        else R_SHOWS(t_end, 1);
    } else R_SHOWS(p.txt[0] ? p.txt : t_prb, 1);
    return 0;
}

/* The experiments, `ms` after the last call: the records up to the next wait; S_SAVE once they have ended. */
static void step(int ms) {
    int r;
    if (cap.left > 0) {
        if ((cap.ms += ms) <= CAP_MS) return;
        cap_end();
        p.rec--;                                                     /* the capture's record */
        fail(E_CAP);
    } else if (STREAM_FN == cap_hook) cap_end();
    if (!p.err) {
        if (p.wait > 0 && (p.wait -= ms) > 0) return;
        p.wait = 0;
        while (p.rec < p.nin) {
            r = run(p.in + 4 + p.rec * REC);
            if (r < 0) { fail(-r); break; }
            p.rec++;
            if (r) return;
        }
    }
    send_end();
    p.state = S_SAVE;
}

/* The knob scan's hook (UI task, every 10 ms): 1.07's scan, then a session with KEYs. */
static void knob_hook(void) {
    ((void (*)(void))KNOB_SCAN)();
    if (p.keys && p.state == S_RUN) step(KNOB_MS);
}

static void knob_unhook(void) {
    if (KNOB_LIT == (unsigned)knob_hook) KNOB_LIT = KNOB_SCAN;
}

/* The background task, every 100 ms: loading, the experiments of a session without KEYs between waits, saving. */
static void pr_tick(int ms) {
    if (p.state == S_LOAD) {
        load();
        if (p.state == S_RUN && p.keys) {
            if (KNOB_LIT != KNOB_SCAN) fail(E_ARG);
            else { KNOB_LIT = (unsigned)knob_hook; return; }
        }
    }
    if (p.state == S_RUN && !p.keys) step(ms);
    if (p.state == S_RUN && p.err) p.state = S_SAVE;
    if (p.state == S_LOAD || p.state == S_SAVE) {
        knob_unhook();
        /* Here, in the background task, not at the experiments' end: in a session with KEYs that is the UI task's
           knob scan, and 1.07 stopped there after the write-back (in the emulator, with an address error). */
        if (p.wrote) restore();
        if (p.out) save();
        p.state = S_DONE;
    }
}

static int pr_backup(int slot, int cb, int (*job)(int slot, int cb)) { return job(slot, cb); }

/* size and sum are filled in by src/tools/build.py */
__attribute__((section(".ext.header"), used)) const struct ext_hdr ext_header = {
    EXT_MAGIC, 0, 0, pr_open, pr_event, pr_refresh, pr_tick, pr_backup,
};
