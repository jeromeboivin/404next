/* Only in the test build (DRUMS_MEASURE, ../drumtest/make.py): what the drums and 1.07's mixer take of each block on a
   real machine, and how late a block can be. See docs/plans/hardware-test-drums.md. drums.c includes it, with its own
   dr_hook in place of the usual one.

   The page runs a list of measurements by itself as it opens (me_plan, measure_page.h), shows its number (`T 1`...), and writes a line
   for each to /404NEXT/DRTEST.TXT; `END` when it is done. CANCEL stops it. It plays bank C's pads.

   The search for the limit: the drums are silent and a steady tone plays, while the interrupt is made to last longer
   and longer, until a block is lost.

   The clock is CMT1, which 1.07 leaves alone: 0.24 us a count, 3023 counts a block, round every 15.7 ms. */
#define ME_CMT(o)   (*(volatile unsigned short *)(0xFFFEC000u + (o)))
#define ME_NOW()    ME_CMT(0xA)
#define ME_RESTARTS (*(volatile unsigned *)0x0C137934)     /* audio_watchdog adds 1 as it restarts the streams */
#define ME_BLOCK    3023
#define ME_WINDOW   1024         /* blocks a mean is taken over: 0.74 s */
#define ME_QUEUE    ((void *)0x0CCAE0C4)                   /* what 1.07's note handler passes the play request */
#define ME_STOP     ((void (*)(int pad))0x0C084B74)        /* stops a pad, whatever its GATE */
#define ME_PADS     24           /* the first of bank C's */

enum { ME_MIX, ME_DRUMS, ME_BOTH };
enum { ME_LOST = 1, ME_RESTART, ME_END };         /* why the search stopped */
static struct {
    unsigned sum[3];             /* counts, in this window */
    volatile unsigned mean[3];   /* the busiest window's sum */
    volatile unsigned max[3], gap;       /* the longest; the longest from one block to the next */
    volatile unsigned lost, bounce;      /* blocks that never came; the longest a bounce kept interrupts out */
    unsigned restarts;           /* ME_RESTARTS when the figures began */
    int n, over, started, phase;
    unsigned short last;
    volatile int reset;
    volatile int level;          /* the search: per cent of a block, 0 off */
    int by, stay;                /* its steps, and the blocks each lasts */
    volatile int guard;          /* blocks the drums may still play: too much work leaves the UI task no time to stop them */
    volatile int limit, why;     /* where it stopped */
    volatile int left; volatile unsigned wait, lost0, restarts0;
    unsigned miss, hit;          /* counts for 1024 reads from the SDRAM, and from the cache */
    int at, step, ticks, pad;    /* the measurement, and where it is */
    int head;                    /* the length of the text before the first */
    volatile int len, saved, failed;
    char text[8192];
} me;

static void me_level(int l) {    /* level last: the interrupt goes by it */
    me.lost0 = me.lost; me.restarts0 = ME_RESTARTS;
    me.left = me.stay; me.wait = (unsigned)l * ME_BLOCK / 100u; me.level = l;
}
static void me_done(int why) { me.limit = me.level; me.why = why; me.level = 0; }

static void me_add(int i, unsigned t) { me.sum[i] += t; if (t > me.max[i]) me.max[i] = t; }

__attribute__((used, noinline)) static void dr_hook(void *voices, int n) {
    unsigned short t0 = ME_NOW(), t1, t2;
    unsigned gap = (unsigned short)(t0 - me.last);
    short *out;
    int i, v;
    me.last = t0;
    dr_link.next(voices, n);
    t1 = ME_NOW();
    a.clock += (unsigned)n;
    out = (short *)(*(volatile unsigned *)(OUT + 4) + ((unsigned)OUT[0] << 10));
    if (me.level) {
        for (i = 0; i < n; i++) {
            if (++me.phase >= 100) me.phase = 0;
            v = (me.phase < 50 ? me.phase : 100 - me.phase) * 160 - 4000;                /* 441 Hz */
            out[i] = out[i + 32] = (short)v;
        }
    } else if (me.guard > 0 && dr_busy()) dr_fp(dr_mix, (int)out, n);
    t2 = ME_NOW();

    if (me.guard > 0) me.guard--;
    if (me.reset) {
        for (i = 0; i < 3; i++) me.sum[i] = me.mean[i] = me.max[i] = 0;
        me.gap = me.lost = me.bounce = 0;
        me.n = me.over = 0;
        me.restarts = ME_RESTARTS;
        me.reset = 0;
        me.started = 0;
    }
    /* A block that never came leaves the time from one to the next a block longer: `over` is what is too much. */
    if (me.started) {
        if (gap > me.gap) me.gap = gap;
        me.over += (int)gap - ME_BLOCK;
        if (me.over > ME_BLOCK / 2) { me.over -= ME_BLOCK; me.lost++; }
    }
    me.started = 1;
    if (!me.level) {
        me_add(ME_MIX, (unsigned short)(t1 - t0));
        me_add(ME_DRUMS, (unsigned short)(t2 - t1));
        me_add(ME_BOTH, (unsigned short)(t2 - t0));
    }
    if (++me.n >= ME_WINDOW) {
        for (i = 0; i < 3; i++) { if (me.sum[i] > me.mean[i]) me.mean[i] = me.sum[i]; me.sum[i] = 0; }
        me.n = me.over = 0;      /* the two clocks need not agree to the last count */
    }
    if (!me.level) return;
    if (me.lost != me.lost0) me_done(ME_LOST);
    else if (ME_RESTARTS != me.restarts0) me_done(ME_RESTART);
    else if (--me.left <= 0) { if (me.level >= 100) me_done(ME_END); else me_level(me.level + me.by); }
    else while ((unsigned short)(ME_NOW() - t0) < me.wait) ;
}

/* What a line of the SDRAM takes: 1024 reads a line apart, against the same loop over 64 lines the cache then has.
   Through dr_fp, which keeps interrupts out. */
__attribute__((noinline)) static unsigned me_reads(unsigned mask) {
    unsigned short t = ME_NOW();
    unsigned i, x = 0;
    for (i = 0; i < 1024; i++) x += *(volatile unsigned *)(0x0C080000 + (i & mask) * 16);
    __asm__ volatile ("" : : "r" (x));
    return (unsigned short)(ME_NOW() - t);
}
static void me_memory(int x, int y) {
    (void)x; (void)y;
    me_reads(1023);
    me.miss = me_reads(1023);
    me_reads(63);
    me.hit = me_reads(63);
}
