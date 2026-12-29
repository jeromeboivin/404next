/* 404Next: the test robot, a debug extension (docs/plans/hardware-test-3.10.md). Never released: build.py --robot makes
   it, and the test's card has it in place of BROWSER.BIN. It is the browser and the host as they are, whole, and a player
   that works the panel: the update file and the plugins tested are the ones to be released, byte for byte.

   The first SHIFT + SUB PAD after power-on reads /404NEXT/ROBOT.IN, if it is there, and plays it: buttons and knobs go in
   where 1.07's own scans report them (as the WSP probe's KEY and KNOB did on the machine, sessions 48 and 50), so every
   page is worked as by hand. The panel itself is ignored meanwhile, but for CANCEL, which stops the robot. What it sees and
   hears goes to /404NEXT/ROBOT.OUT and ROBOT<n>.WAV. END, or E and the number of parts that failed, once it is over.

   ROBOT.IN: "RBT1", then records of 8 bytes: the operation, a byte a, a halfword b, a word c.
     KEY    1  a = button, b = 1 down, 0 up
     KNOB   2  a = knob, b = position 0-127
     WAIT   3  c = ms
     UNTIL  4  b = tenths of a second at most, c = the display's three digits (segments): else the part has failed. a = tenths of a
               second they have to stay: where a count goes through them on its way
     REC    5  c = ms: what 1.07 mixes, kept in memory from here on (stereo, before the effects); a = 1: the left alone, at
               22,050 Hz, and for less long, down to 1.3 s, if the memory isn't there: the generator's models take most
               of it
     SAVE   6  a = n: waits for that to be over, then writes ROBOT<n>.WAV. Nothing should be playing
     PEAK   7  a = a name, b = ms: the loudest sample from here on, into the results
     LEAVE  8  CANCEL until the features' menu is closed
     MASH   9  b = ms between two moves, c = ms: four of the pads at a time, down and up without order, then all up
     PART  10  a = its number: the results so far are written to the card
     ELSE  11  b = records: skipped if the part went well. A part that fails goes on from here
     WATCH 12  b = 1: a machine that stops answering for 20 s shows bLc (the display is written by the interrupt)
     END   13
     CLOCK 14  a = 0: starts; a = a name: the time since then, the longest between two blocks of sound, the blocks that never
               came, and how often 1.07 restarted its streams, into the results. And whose time the blocks took (TASKS, 18, in the
               results only): how many came while a task before the timer's ran, the timer's or the next, the panel's or nobody,
               and how many while the panel waited to be scanned
     HEAP  15  a = a name: the largest piece of memory that 1.07 would give, into the results
     QUIET 16  stops the drums if they play: for what comes after a part that failed
     LOAD  17  a = 0: starts; a = a name: how long 1.07's mixer and what is hooked to it took of the blocks since then, the
               longest, all together, how many blocks, and how many took over 92 % of one, into the results. With the
               plugin's page open already, or its part isn't counted
     NUDGE 19  a = knob, c = how far to turn it from where the panel has it (back, if there is no room): for a page that counts from
               there, as 1.07 keeps the places its own scan read, not the robot's
   ROBOT.OUT: "RBO1", then records of 8 bytes: the operation, a, the record's number, a word. PART; PEAK its level; UNTIL,
   a failure, with what the display showed; LEAVE and SAVE, failures; CLOCK four times, ms, us and two counts; LOAD four times, the clock's counts (3023.4 a block), twice, and two
   numbers of blocks; HEAP, bytes; END, the parts
   that failed.

   Tasks: the records run in the UI task, from its knob scan every 10 ms, on every page; the card and the memory in the
   tick; the sound is taken in the audio interrupt. */
#define ROBOT
#define LIBRARY "/404NEXT/ROBOTLIB"     /* the browser's folder: the owner's /LIBRARY isn't touched */
#include "../browser/browser.c"
#include "../drums/api.h"

/* The key scan's and the knob scan's reports (probe/probe.c), and the literal the UI task calls the knob scan through. */
typedef void (*reportfn)(int id, int v);
#define KEY_FN    (*(reportfn volatile *)0x0C1389C8)
#define KNOB_FN   (*(reportfn volatile *)0x0C138998)
#define KNOB_LIT  (*(volatile unsigned *)0x0C0D1C48)
#define KNOB_SCAN 0x0C0AD538u
#define SCAN_MS   10
#ifndef KNOBPOS
#define KNOBPOS   ((volatile const short *)0x0CDAA428)     /* where that scan last had each knob, 0-127 */
#endif
#define DIGITS    ((volatile unsigned char *)0x0CDAA4AC)     /* the display's segments, as the matrix scan takes them; the blinking dots are apart */

/* The stream object of DMA channel 0, whose block-end interrupt comes once for each block mixed (probe/probe.c). */
typedef void (*streamfn)(void *stream);
#define STREAM_FN (*(streamfn volatile *)0x0C179338)
#define BLOCK     32

enum { O_KEY = 1, O_KNOB, O_WAIT, O_UNTIL, O_REC, O_SAVE, O_PEAK, O_LEAVE, O_MASH, O_PART, O_ELSE, O_WATCH, O_END, O_CLOCK, O_HEAP, O_QUIET, O_LOAD, O_TASKS, O_NUDGE };
enum { R_IDLE, R_READY, R_RUN, R_OVER };
enum { J_NONE, J_ROOM, J_WAV, J_LOG, J_HEAP };                       /* what the tick is asked for */

#define IN_MAX    0x3400
#define LOG_MAX   256
#define SHORTEST  (1300 * 44)                                /* frames that a mono recording can be cut down to */
#define HEAP_ALL  0x180000                                   /* more than 1.07's heap */
#define STUCK     27562                                      /* blocks in 20 s */
/* The clock is CMT1, as the drums' measuring build has it (../drums/measure.h): 1.07 leaves it alone. 0.24 us a count, 3023.4
   a block, round every 15.7 ms. */
#define CMT(o)    (*(volatile unsigned short *)(0xFFFEC000u + (o)))
#define PER_BLOCK 3023u
#define TOO_LONG  (PER_BLOCK * 92u / 100u)                   /* a block longer than this may be lost (docs/plans/drums-performance.md) */
#define RESTARTS  (*(volatile unsigned *)0x0C137934)         /* 1.07's audio task adds 1 */
/* The priority of the task that runs, and the flags of the panel's: as dr_guard has them (../drums/drums.c). */
#define TASK_NOW  (*(const volatile unsigned char *)0x0CDB06E8)
#define AT(a)     (*(const volatile unsigned *)(a))
#define SCAN_WAITS (AT(AT(0x0CDB0898u + 4 * AT(0x0C138E2Cu + 24 * AT(0x0CDB24D4u + 40) + 8)) + 4) & 4)

struct op { unsigned char op, a; unsigned short b; unsigned c; };
struct res { unsigned char op, a; unsigned short n; unsigned v; };

static struct {
    int state, open;
    struct op *in; int n, pc;
    struct res *log; int nlog;                               /* log[0] is the file's first word */
    int wait, same, begun, bad, failed;                            /* begun: this record has started; bad: this part has failed */
    volatile int job, ok; int arg;
    volatile int stop;                                       /* CANCEL on the panel */
    unsigned char held[48];
    unsigned seed, down;                                     /* MASH */
    reportfn key, knob;
    char txt[4];
} r;

/* What the interrupt takes. */
static struct {
    streamfn orig;
    short *buf;                                              /* the WAV's header, then its frames, little-endian */
    unsigned size;
    int one, half;                                           /* the left alone, half the frames; the one before */
    volatile unsigned left, n;                               /* frames still to take, and taken */
    volatile int peaking, peak, watch;
    volatile unsigned quiet;                                 /* blocks since the UI task's last scan */
    volatile int timing;                                     /* CLOCK: 1 from the next block on, then 2 */
    volatile unsigned counts, lost;                          /* the clock's, and the blocks that never came */
    unsigned restarts, tasks[4];
    unsigned short last, before, worst;                      /* the clock at the last block, the longest */
} au;

#define WAV_HEAD 44

/* LOAD: around 1.07's mixer and every hook, first in their chain. In the audio interrupt. */
static struct { volatile unsigned longest, sum, blocks, over; } ld;
static struct mixhook ld_link;
static __attribute__((used)) void ld_take(void *voices, int n) {
    unsigned short t = CMT(0xA);
    ld_link.next(voices, n);
    t = (unsigned short)(CMT(0xA) - t);
    if (t > ld.longest) ld.longest = t;
    if (t > TOO_LONG) ld.over++;
    ld.sum += t;
    ld.blocks++;
}
ROM_STUB(ld_stub, ld_take);
static struct mixhook ld_link = { (mixfn)ld_stub, (mixfn)MIXER };
static void clock_on(void) { CMT(8) = 0; CMT(0xC) = 0xFFFF; CMT(0) |= 2; }

/* The block 1.07 has just mixed, every hook's part in it: the four stereo buses together. */
static __attribute__((used)) void au_take(void *stream) {
    const short *o = (const short *)(*(volatile unsigned *)(OUT + 4) + ((unsigned)OUT[0] << 10));
    int i, k, v[2], c;
    short *to;
    unsigned short t = CMT(0xA), d = (unsigned short)(t - au.last);
    au.last = t;
    if (au.timing == 1) { au.timing = 2; d = 0; }
    else if (au.timing) {            /* one that is late has the next one early; one that never came doesn't */
        au.counts += d;
        if (d > au.worst) au.worst = d;
        i = TASK_NOW;
        au.tasks[i < 8 ? 0 : i < 10 ? 1 : 2]++;
        if (SCAN_WAITS) au.tasks[3]++;
        if (au.before > PER_BLOCK * 3 / 2 && au.before + d > PER_BLOCK * 5 / 2) au.lost++;
    }
    au.before = d;
    if (au.left || au.peaking) {
        to = au.buf + WAV_HEAD / 2 + (au.one ? au.n >> 1 : 2 * au.n);
        for (i = 0; i < BLOCK; i++, o++) {
            v[0] = o[0] + o[64] + o[128] + o[192];
            v[1] = o[32] + o[96] + o[160] + o[224];
            for (k = 0; k < 2; k++) {
                c = v[k] < 0 ? -v[k] : v[k];
                if (c > au.peak) au.peak = c;
                if (!au.left) continue;
                c = v[k] * 4;
                if (au.one) {
                    if (k) continue;
                    if (!(i & 1)) { au.half = c; continue; }
                    c = (c + au.half) >> 1;
                }
                c = c > 32767 ? 32767 : c < -32768 ? -32768 : c;
                *to++ = (short)((c & 0xFF) << 8 | (c >> 8 & 0xFF));
            }
            if (au.left) { au.left--; au.n++; }
        }
    }
    if (au.watch && ++au.quiet > STUCK) { DIGITS[0] = 0x7C; DIGITS[1] = 0x38; DIGITS[2] = 0x58; }
    au.orig(stream);
}
ROM_STUB(au_hook, au_take);
static void au_on(void) {
    if (STREAM_FN == (streamfn)au_hook) return;
    au.orig = STREAM_FN;
    STREAM_FN = (streamfn)au_hook;
}
static void au_off(void) {
    if (!au.watch && !au.timing && STREAM_FN == (streamfn)au_hook) STREAM_FN = au.orig;
}

/* ------------------------------------------------------------------ the panel */

/* The panel while the robot works it: CANCEL alone. From the key scan. */
static __attribute__((used)) void key_ignored(int id, int v) { if (id == BTN_CANCEL && v) r.stop = 1; }
ROM_STUB(key_stub, key_ignored);
static void knob_ignored(int id, int v) { (void)id; (void)v; }

static void key(int id, int v) {
    if (id >= (int)sizeof r.held) return;
    r.held[id] = (unsigned char)v;
    r.key(id, v);
}
/* Lets one key go; 1 when none was down. */
static int one_up(void) {
    int i;
    for (i = 0; i < (int)sizeof r.held; i++) if (r.held[i]) { key(i, 0); return 0; }
    return 1;
}
static void all_up(void) {
    int i;
    for (i = 0; i < (int)sizeof r.held; i++) if (r.held[i]) key(i, 0);
}

/* ------------------------------------------------------------------ the results */

static void note(int op, int a, unsigned v) {
    struct res *l = r.log + r.nlog;
    if (r.nlog >= LOG_MAX) return;
    l->op = (unsigned char)op; l->a = (unsigned char)a; l->n = (unsigned short)r.pc; l->v = v;
    r.nlog++;
}
static unsigned shown_now(void) { return (unsigned)DIGITS[0] << 16 | DIGITS[1] << 8 | DIGITS[2]; }

/* The part has failed: its ELSE is next. */
static void failed(int op, unsigned v) {
    note(op, 0, v);
    if (!r.bad) r.failed++;
    r.bad = 1;
    all_up();
    au.left = 0;
    while (r.pc < r.n && r.in[r.pc].op != O_ELSE && r.in[r.pc].op != O_PART && r.in[r.pc].op != O_END) r.pc++;
    r.begun = r.wait = 0;
}

/* Asks the tick; 1 once it has done it. */
static int job(int what, int arg) {
    if (r.begun) return r.job == J_NONE;
    r.begun = 1; r.arg = arg; r.ok = 0;
    r.job = what;
    return 0;
}

static int write_file(const char *path, const void *p, int n) {
    const char *c = p;
    int fd, k, ok = 0;
    R_LOCK(14);
    fd = R_CREATE(path);
    if (fd >= 0) {
        for (ok = 1; ok && n > 0; n -= k, c += k) {
            k = n > 0x4000 ? 0x4000 : n;
            ok = R_WRITE(fd, c, k) == k;
        }
        R_CLOSE(fd);
    }
    R_UNLOCK(14);
    return ok;
}

static void le32(unsigned char *p, unsigned v) { int i; for (i = 0; i < 4; i++, v >>= 8) p[i] = (unsigned char)v; }

static int save_wav(int n) {
    static const char head[] = "RIFF....WAVEfmt \20\0\0\0\1\0\2\0\104\254\0\0\20\261\2\0\4\0\20\0data....";
    static char path[] = "/404NEXT/ROBOT0.WAV";
    unsigned char *w = (unsigned char *)au.buf;
    int i, ok;
    if (!au.buf) return 0;
    path[14] = (char)('0' + n);
    for (i = 0; i < WAV_HEAD; i++) w[i] = (unsigned char)head[i];
    n = (int)au.n * 4;
    if (au.one) { n >>= 2; w[22] = 1; w[32] = 2; le32(w + 24, 22050); le32(w + 28, 44100); }
    le32(w + 4, (unsigned)n + WAV_HEAD - 8);
    le32(w + 40, (unsigned)n);
    ok = write_file(path, w, n + WAV_HEAD);
    R_FREE(au.buf);
    au.buf = 0;
    return ok;
}

/* Each piece is given back at once. */
static int largest(void) {
    int lo = 0, hi = HEAP_ALL, mid;
    void *p;
    while (hi - lo > 256) {
        mid = (lo + hi) >> 1;
        if ((p = R_MALLOC((unsigned)mid))) { R_FREE(p); lo = mid; } else hi = mid;
    }
    return lo;
}

/* The tick: the fork's and the plugins', then what the robot asked for. */
static int r_ticks(int ret, int ms) {
    ret = h_tick(ret, ms);
    switch (r.job) {
    case J_NONE: return ret;
    case J_ROOM:
        if (au.buf) R_FREE(au.buf);
        while (!(au.buf = R_MALLOC((unsigned)r.arg * (au.one ? 1 : 4) + WAV_HEAD)) && au.one && r.arg - (r.arg >> 2) >= SHORTEST)
            r.arg -= r.arg >> 2;
        r.ok = au.buf != 0;
        break;
    case J_WAV: r.ok = save_wav(r.arg); break;
    case J_HEAP: r.arg = largest(); break;
    case J_LOG: r.ok = write_file("/404NEXT/ROBOT.OUT", r.log, r.nlog * (int)sizeof(struct res)); break;
    }
    r.job = J_NONE;
    return ret;
}

/* ------------------------------------------------------------------ the records */

/* Four pads change at each move, out of a sequence that is always the same (a 32-bit xorshift). */
static void mash(void) {
    unsigned x = r.seed;
    int i, k;
    x ^= x << 13; x ^= x >> 17; x ^= x << 5;
    r.seed = x;
    for (i = 0; i < 4; i++, x >>= 8) {
        k = 1 + (int)(((x & 0xFF) * 12) >> 8);
        key(k, !r.held[k]);
    }
}

/* Runs record o; 1 when it is over. `wait` counts down in it. */
static int run(const struct op *o) {
    int first = !r.begun, i;
    switch (o->op) {
    case O_KEY: key(o->a, o->b); return 1;
    case O_KNOB: r.knob(o->a, o->b); return 1;
    case O_NUDGE:
        i = KNOBPOS[o->a];
        r.knob(o->a, i + (int)o->c > 127 ? i - (int)o->c : i + (int)o->c);
        return 1;
    case O_WAIT:
        if (first) { r.begun = 1; r.wait = (int)o->c; return 0; }
        return r.wait <= 0;
    case O_UNTIL:
        if (first) { r.wait = o->b * 100; r.same = 0; }
        if (shown_now() == o->c) {
            if (r.same >= o->a * 100) return 1;
            r.same += SCAN_MS;
        } else {
            r.same = 0;
            if (!first && r.wait <= 0) { failed(O_UNTIL, shown_now()); return 0; }
        }
        r.begun = 1;
        return 0;
    case O_REC:
        if (first) au.one = o->a;
        if (!job(J_ROOM, (int)(o->c * 44))) return 0;
        if (!r.ok) { failed(O_SAVE, 1); return 0; }
        au.n = 0;
        au.left = (unsigned)r.arg & ~(BLOCK - 1u);
        au_on();
        return 1;
    case O_SAVE:
        if (au.left) return 0;
        if (first) au_off();
        if (!job(J_WAV, o->a)) return 0;
        if (!r.ok) { failed(O_SAVE, 2); return 0; }
        return 1;
    case O_PEAK:
        if (first) { r.begun = 1; r.wait = o->b; au.peak = 0; au.peaking = 1; au_on(); return 0; }
        if (r.wait > 0) return 0;
        au.peaking = 0;
        if (!au.left) au_off();
        note(O_PEAK, o->a, (unsigned)au.peak);
        return 1;
    case O_LEAVE:                       /* the wait: 700 ms a press, down for the first 100 */
        if (first) { r.begun = 1; r.wait = 0; r.down = 0; }
        if (r.held[BTN_CANCEL]) { if (r.wait <= 600) key(BTN_CANCEL, 0); return 0; }
        if (r.wait > 0) return 0;
        if (!r.open) return 1;
        if (++r.down > 12) { failed(O_LEAVE, shown_now()); return 0; }
        key(BTN_CANCEL, 1);
        r.wait = 700;
        return 0;
    case O_MASH:
        if (first) { r.begun = 1; r.seed = 0x2545F491u; r.down = 0; r.wait = 0; }
        if (r.wait > 0) return 0;
        if (r.down >= o->c) return one_up();            /* one a scan, as fingers do */
        mash();
        r.down += o->b;
        r.wait += o->b;
        return 0;
    case O_PART:
        if (first) { r.bad = 0; note(O_PART, o->a, 0); }
        return job(J_LOG, 0);
    case O_ELSE: if (!r.bad) r.pc += o->b; return 1;
    case O_CLOCK:
        if (!o->a) {
            clock_on();
            au.counts = au.lost = au.worst = au.before = 0;
            au.restarts = RESTARTS;
            for (i = 0; i < 4; i++) au.tasks[i] = 0;
            au.timing = 1;
            au_on();
            return 1;
        }
        au.timing = 0;
        note(O_CLOCK, o->a, au.counts / 4167u);
        note(O_CLOCK, o->a, au.worst * 6u / 25u);
        note(O_CLOCK, o->a, au.lost);
        note(O_CLOCK, o->a, RESTARTS - au.restarts);
        for (i = 0; i < 4; i++) note(O_TASKS, o->a, au.tasks[i]);
        if (!au.left && !au.peaking) au_off();
        return 1;
    case O_HEAP:
        if (!job(J_HEAP, 0)) return 0;
        note(O_HEAP, o->a, (unsigned)r.arg);
        return 1;
    case O_QUIET:
        if (h_has(PG_DRUMS)) {
            const struct drums_api *d = PLG(PG_DRUMS)->api;
            if (d->playing()) d->play(0);
        }
        return 1;
    case O_LOAD:
        if (!o->a) {
            clock_on();
            ld.longest = ld.sum = ld.blocks = ld.over = 0;
            mix_link(&ld_link);
            return 1;
        }
        mix_unlink(&ld_link);
        note(O_LOAD, o->a, ld.longest);
        note(O_LOAD, o->a, ld.sum);
        note(O_LOAD, o->a, ld.blocks);
        note(O_LOAD, o->a, ld.over);
        return 1;
    case O_WATCH: au.quiet = 0; au.watch = o->b; if (o->b) au_on(); else au_off(); return 1;
    }
    if (first) { all_up(); note(O_END, 0, (unsigned)r.failed); }        /* END, or anything unknown */
    if (!job(J_LOG, 0)) return 0;
    r.state = R_OVER;
    KEY_FN = r.key;
    KNOB_FN = r.knob;
    KNOB_LIT = KNOB_SCAN;
    return 0;
}

/* The UI task's knob scan: 1.07's, then the records, up to the first that waits. The task keeps the address of 1.07's Auto
   Off in MACL across this call. Without the stub a multiplication here leaves a number there instead, and 1.07 takes
   what it reads at that address for its count: over, it switches the machine off. Very likely what turned the SP-404A
   off twice on 2026-12-25. */
static __attribute__((used)) void r_scan(void) {
    ((void (*)(void))KNOB_SCAN)();
    au.quiet = 0;
    if (r.state == R_READY) {           /* the press that opened this is to be over first */
        if (R_HELD(BTN_FUNC) || R_HELD(BTN_SUBPAD)) return;
        r.key = KEY_FN; r.knob = KNOB_FN;
        KEY_FN = (reportfn)key_stub;
        KNOB_FN = knob_ignored;
        r.state = R_RUN;
    }
    if (r.state != R_RUN) return;
    if (r.stop == 1 && r.job == J_NONE) {        /* over, as if the last record were next */
        r.stop = 2;
        note(O_END, 1, shown_now());
        r.failed++;
        r.pc = r.n; r.begun = 0;
        au.left = 0; au.peaking = 0; au.watch = 0; au_off();
        return;
    }
    if (r.wait > 0) r.wait -= SCAN_MS;
    while (r.state == R_RUN && run(r.pc < r.n ? r.in + r.pc : &(const struct op){ O_END, 0, 0, 0 })) {
        r.pc++;
        r.begun = 0;
    }
}

ROM_STUB(r_scanstub, r_scan);

/* The first time: ROBOT.IN, and the hooks. From the tick. */
static void r_load(void) {
    unsigned *f = R_MALLOC(IN_MAX + LOG_MAX * sizeof(struct res));
    int fd, n = 0;
    if (!f) return;
    R_LOCK(14);
    fd = R_OPEN("/404NEXT/ROBOT.IN", 1);
    if (fd >= 0) { n = R_READ(fd, f, IN_MAX); R_CLOSE(fd); }
    R_UNLOCK(14);
    if (n < 16 || f[0] != 0x52425431u || KNOB_LIT != KNOB_SCAN || TICK_LITS[3] != (unsigned)h_tick) { R_FREE(f); return; }
    r.in = (struct op *)(f + 2);        /* the word after the magic is 0 */
    r.n = (n - 8) >> 3;
    r.log = (struct res *)((char *)f + IN_MAX);
    *(unsigned *)r.log = 0x52424F31u;
    r.log[0].v = 0;
    r.nlog = 1;
    TICK_LITS[3] = (unsigned)r_ticks;
    r.state = R_READY;
    KNOB_LIT = (unsigned)r_scanstub;
}

/* ------------------------------------------------------------------ the extension's entry points: the host's, and END */

static void r_open(void) {
    x_open();
    r.open = 1;
    if (r.state == R_IDLE) r_load();
}
static int r_event(void *page, struct event *e) {
    int v;
    if (r.state == R_OVER && e->type == 0 && e->val) r.state = R_OVER + 1;      /* seen: the menu, as ever */
    v = x_event(page, e);
    if (v < 0) r.open = 0;
    return v;
}
static int r_refresh(void *page) {
    if (r.state != R_OVER) return x_refresh(page);
    r.txt[0] = 'E'; r.txt[1] = ' '; r.txt[2] = (char)('0' + (r.failed > 9 ? 9 : r.failed));
    R_SHOWS(r.failed ? r.txt : "END", 1);
    return 0;
}

/* size and sum are filled in by src/tools/build.py */
__attribute__((section(".ext.header"), used)) const struct ext_hdr ext_header = {
    EXT_MAGIC, 0, 0, r_open, r_event, r_refresh, x_tick, x_backup,
};
