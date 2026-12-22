/* Only in a build made by measure.py (DRUMS_MEASURE): what the drums and 1.07's mixer take of each block on a real
   machine, and how late a block can be. See docs/plans/hardware-test-drums.md. drums.c includes it, with its own
   dr_hook in place of the usual one.

   The clock is CMT1, which 1.07 leaves alone: 0.24 us a count, 3023 counts a block, round every 15.7 ms.

   On the drums' page: MARK shows the next figure, QUANTIZE writes a line of them into /404NEXT/DRTEST.TXT and starts
   them afresh, LENGTH starts or stops the search for the limit. In the search the drums are silent and a steady tone
   plays; the interrupt is made to last 40 % of a block, then 2 % more every two seconds (MARK: at once), until a block
   is lost. */
#define ME_CMT(o)   (*(volatile unsigned short *)(0xFFFEC000u + (o)))
#define ME_NOW()    ME_CMT(0xA)
#define ME_RESTARTS (*(volatile unsigned *)0x0C137934)     /* audio_watchdog adds 1 as it restarts the streams */
#define ME_BLOCK    3023
#define ME_WINDOW   1024         /* blocks a mean is taken over: 0.74 s */
#define ME_STAY     2756         /* blocks at each length of the search: 2 s */
#define BTN_MARK    36

enum { ME_MIX, ME_DRUMS, ME_BOTH };
enum { ME_LOST = 1, ME_RESTART, ME_HAND, ME_END };         /* why the search stopped */
static struct {
    unsigned sum[3];             /* counts, in this window */
    volatile unsigned mean[3];   /* the busiest window's sum */
    volatile unsigned max[3], gap;       /* the longest; the longest from one block to the next */
    volatile unsigned lost, bounce;      /* blocks that never came; the longest a bounce kept interrupts out */
    unsigned restarts;           /* ME_RESTARTS when the figures began */
    int n, over, started, phase;
    unsigned short last;
    volatile int reset;
    volatile int level, stop;    /* the search: per cent of a block, 0 off; 1: stop it */
    volatile int limit, why;     /* where it stopped */
    volatile int left; volatile unsigned wait, lost0, restarts0;
    unsigned miss, hit;          /* counts for 1024 reads from the SDRAM, and from the cache */
    int shown;                   /* the figure on the display, 0 none */
    int lines, len, saved;
    char text[8192];
} me;

static void me_level(int l) {    /* level last: the interrupt goes by it */
    me.lost0 = me.lost; me.restarts0 = ME_RESTARTS;
    me.left = ME_STAY; me.wait = (unsigned)l * ME_BLOCK / 100u; me.level = l;
}
static void me_done(int why) { me.limit = me.level; me.why = why; me.level = 0; me.stop = 0; me.reset = 1; }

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
    } else if (dr_busy()) dr_fp(dr_mix, (int)out, n);
    t2 = ME_NOW();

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
    else if (me.stop) me_done(ME_HAND);
    else if (--me.left <= 0) { if (me.level >= 100) me_done(ME_END); else me_level(me.level + 2); }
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

/* ---- the results, as text */
static void me_str(const char *s) { while (*s && me.len < (int)sizeof me.text) me.text[me.len++] = *s++; }
static unsigned udiv(unsigned x, unsigned y);
static void me_int(unsigned v) {
    char t[12]; int i = 11;
    t[11] = 0;
    do { unsigned q = udiv(v, 10); t[--i] = (char)('0' + v - q * 10); v = q; } while (v);
    me_str(t + i);
}
static void me_hex(const char *name, unsigned v) {
    char t[9]; int i;
    for (i = 0; i < 8; i++) t[i] = "0123456789ABCDEF"[v >> (28 - 4 * i) & 15];
    t[8] = 0;
    me_str(name); me_str(t);
}
static unsigned me_tenths(unsigned counts) { return udiv(counts * 1000 + ME_BLOCK / 2, ME_BLOCK); }
static void me_pc(const char *name, unsigned counts) {     /* per cent of a block, one decimal */
    unsigned t = me_tenths(counts), q = udiv(t, 10);
    me_str(name); me_int(q); me_str("."); me_int(t - q * 10);
}
static void me_line(void) {
    if (me.len > (int)sizeof me.text - 200) return;
    me_int((unsigned)++me.lines);
    me_pc(": mixer ", me.mean[ME_MIX] / ME_WINDOW); me_pc(" longest ", me.max[ME_MIX]);
    me_pc(", drums ", me.mean[ME_DRUMS] / ME_WINDOW); me_pc(" longest ", me.max[ME_DRUMS]);
    me_pc(", both ", me.mean[ME_BOTH] / ME_WINDOW); me_pc(" longest ", me.max[ME_BOTH]);
    me_pc(", block to block ", me.gap);
    me_str(", lost "); me_int(me.lost);
    me_str(", restarts "); me_int(ME_RESTARTS - me.restarts);
    me_pc(", bounce ", me.bounce);
    me_str(", limit "); me_int((unsigned)me.limit);
    me_str(me.why == ME_LOST ? " (lost)" : me.why == ME_RESTART ? " (restart)" : me.why == ME_HAND ? " (by hand)"
           : me.why == ME_END ? " (end)" : " (not searched)");
    me_str("\r\n");
    me.reset = 1;
    me.saved = 1;
}

static void me_init(void) {
    ME_CMT(8) = 0;                                         /* a count every 8 of the peripheral clock, no interrupt */
    ME_CMT(0xC) = 0xFFFF;
    ME_CMT(0) |= 2;
    dr_fp(me_memory, 0, 0);
    me_str("404Next drums, measured. Per cent of a block.\r\n");
    me_hex("FRQCR ", *(volatile unsigned short *)0xFFFE0010);
    me_hex(", CCR1 ", *(volatile unsigned *)0xFFFC1000);
    me_hex(", CS3BCR ", *(volatile unsigned *)0xFFFC0010);
    me_hex(", CS3WCR ", *(volatile unsigned *)0xFFFC0034);
    me_hex(", SDCR ", *(volatile unsigned *)0xFFFC004C);
    me_hex(", RTCSR ", *(volatile unsigned *)0xFFFC0050);
    me_str("\r\n1024 reads: SDRAM "); me_int(me.miss); me_str(" counts, cache "); me_int(me.hit); me_str("\r\n");
    me.reset = 1;
}

/* ---- the page */
static const char *num(int c, int n);
static void say(const char *t);
static int me_event(int id, int v) {
    if (id != BTN_MARK && id != BTN_QTZ && id != BTN_LENGTH) return 0;
    if (!v) return 1;
    if (id == BTN_MARK && me.level) me.left = 1;
    else if (id == BTN_MARK) me.shown = me.shown >= 10 ? 0 : me.shown + 1;
    else if (id == BTN_QTZ) { if (!me.level) { me_line(); say(num('S', me.lines)); } }
    else if (me.level) me.stop = 1;
    else { put(C_STOP, 0, 0); me.shown = 9; me_level(40); }
    return 1;
}
/* A: the mixer's mean, B: its longest; C, D: the drums'; E, F: both; G: blocks lost; H: restarts; L: the limit;
   U: a bounce's longest. From 100 on, without the letter. */
static const char *me_show(void) {
    int i = me.shown - 1;
    if (me.level) return num('L', me.level);
    if (i < 0) return 0;
    if (i < 6) return num('A' + i, (int)udiv(me_tenths(i & 1 ? me.max[i >> 1] : me.mean[i >> 1] / ME_WINDOW) + 5, 10));
    return i == 6 ? num('G', me.lost > 999 ? 999 : (int)me.lost)
         : i == 7 ? num('H', (int)(ME_RESTARTS - me.restarts))
         : i == 8 ? num('L', me.limit)
         : num('U', (int)udiv(me_tenths(me.bounce) + 5, 10));
}
static void me_save(void) {      /* from the tick */
    int fd, n = me.len;
    if (!me.saved || !R_CARDOK()) return;
    me.saved = 0;
    R_LOCK(14);
    fd = R_CREATE("/404NEXT/DRTEST.TXT");
    if (fd >= 0) { if (R_WRITE(fd, me.text, n) != n) say(t_err); R_CLOSE(fd); } else say(t_err);
    R_UNLOCK(14);
}
static void me_bounced(unsigned short from) {
    unsigned t = (unsigned short)(ME_NOW() - from);
    if (t > me.bounce) me.bounce = t;
}
