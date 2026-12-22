/* The test build's page (measure.h): the list of measurements, and the text for the card. drums.c includes it where the
   page's own things are known. */
/* ---- the results, as text */
static void me_str(const char *s) { while (*s && me.len < (int)sizeof me.text) me.text[me.len++] = *s++; }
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
static void me_line(const char *what, int plays) {
    if (me.len > (int)sizeof me.text - 300) return;
    me_str(what);
    me_pc(": mixer ", me.mean[ME_MIX] / ME_WINDOW); me_pc(" longest ", me.max[ME_MIX]);
    me_pc(", drums ", me.mean[ME_DRUMS] / ME_WINDOW); me_pc(" longest ", me.max[ME_DRUMS]);
    me_pc(", both ", me.mean[ME_BOTH] / ME_WINDOW); me_pc(" longest ", me.max[ME_BOTH]);
    me_pc(", block to block ", me.gap);
    me_str(", lost "); me_int(me.lost);
    me_str(", restarts "); me_int(ME_RESTARTS - me.restarts);
    if (me.bounce) me_pc(", bounce ", me.bounce);
    if (me.why) {
        me_str(", limit "); me_int((unsigned)me.limit);
        me_str(me.why == ME_LOST ? " (lost)" : me.why == ME_RESTART ? " (restart)" : " (end)");
        me.why = 0;
    }
    if (plays && !me.guard) me_str(", cut short");
    me_str("\r\n");
    me.saved = 1;
}

/* Is the on-chip RAM the drums take (drums.ld) really theirs? Their code there against the file's, and what is left of
   it, filled at the start. */
extern unsigned fast_image[], fast_start[], fast_end[], fast_bss[], fast_bss_end[];
#define ME_FAST_END ((volatile unsigned *)0xFFF90000)
#define ME_FILL     0x5AA55AA5u
static void me_ours(void) {
    volatile unsigned *p;
    unsigned bad = 0;
    for (p = fast_start; p < fast_end; p++) bad += *p != fast_image[p - fast_start];
    for (p = fast_end; p < fast_bss; p++) bad += *p != ME_FILL;
    for (p = fast_bss_end; p < ME_FAST_END; p++) bad += *p != ME_FILL;
    me_str("on-chip RAM: "); me_int(bad); me_str(" words changed\r\n");
    me.saved = 1;
}

static void me_init(void) {
    volatile unsigned *p;
    for (p = fast_end; p < fast_bss; p++) *p = ME_FILL;
    for (p = fast_bss_end; p < ME_FAST_END; p++) *p = ME_FILL;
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
    me.head = me.len;
}

/* ---- the measurements (UI task, every 100 ms) */
enum { MO_PLAY, MO_STOP, MO_FIND, MO_FINE, MO_BOUNCE };
/* The pattern (0 none, 17 the heaviest we know how to make), the effect held, 1 with bank C's twelve pads ringing, what
   is measured, and for how many 100 ms. */
static const struct { const char *name; u8 pat, fx, pads, op, len; } me_plan[] = {
    { "silence", 0, 0, 0, MO_PLAY, 30 },
    { "12 pads", 0, 0, 1, MO_PLAY, 40 },
    { "12 pads stop", 0, 0, 1, MO_STOP, 10 },
    { "the limit", 0, 0, 0, MO_FIND, 0 },
    { "the limit, finer", 0, 0, 0, MO_FINE, 0 },
    { "pattern 1", 1, 0, 0, MO_PLAY, 45 }, { "pattern 2", 2, 0, 0, MO_PLAY, 45 },
    { "pattern 3", 3, 0, 0, MO_PLAY, 45 }, { "pattern 4", 4, 0, 0, MO_PLAY, 45 },
    { "pattern 5", 5, 0, 0, MO_PLAY, 45 }, { "pattern 6", 6, 0, 0, MO_PLAY, 45 },
    { "pattern 7", 7, 0, 0, MO_PLAY, 45 }, { "pattern 8", 8, 0, 0, MO_PLAY, 45 },
    { "pattern 4, LFO", 4, 5, 0, MO_PLAY, 45 },
    { "pattern 2, 12 pads", 2, 0, 1, MO_PLAY, 45 },
    { "pattern 6, 12 pads", 6, 0, 1, MO_PLAY, 45 },
    { "pattern 4, LFO, 12 pads", 4, 5, 1, MO_PLAY, 45 },
    { "pattern 2, 12 pads stop", 2, 0, 1, MO_STOP, 10 },
    { "pattern 2, 12 pads stop", 2, 0, 1, MO_STOP, 10 },
    { "pattern 2, 12 pads stop", 2, 0, 1, MO_STOP, 10 },
    { "bounce", 2, 0, 0, MO_BOUNCE, 0 },
    { "heaviest", 17, 0, 0, MO_PLAY, 45 },
    { "heaviest, LFO", 17, 5, 0, MO_PLAY, 45 },
};
#define ME_N ((int)(sizeof me_plan / sizeof me_plan[0]))
enum { MP_START, MP_PADS, MP_SETTLE, MP_RESET, MP_RUN, MP_END, MP_DONE };

static void bounce_start(int x, int y);
static void bounce_block(int x, int y);
static void me_bounce(void);

/* The heaviest: every sound a saw with a fast sine on its pitch, noise in bursts that never decays, the shaper and the
   EQ (voice.h's DV_* in order, in 65536ths); eight accented hits a step in every lane, at 240 BPM. In pattern 16. */
static void me_heaviest(void) {
    static const unsigned short v[21] = { 65535, 40632, 0, 65535, 32768, 62258, 65535, 32768, 39321, 19660, 65535, 32768,
                                          65535, 32768, 32768, 32768, 58982, 45875, 0, 0, 0 };
    unsigned short *d = (unsigned short *)&B.sound[0];
    int i, k;
    for (k = 0; k < (int)(sizeof B.sound / 42); k++) for (i = 0; i < 21; i++) *d++ = v[i];
    for (i = 0; i < DR_LANES; i++) for (k = 0; k < DR_STEPS; k++) B.pat[15].lane[i].trig[k] = 0x88;
    B.bpm = 240;
    B.extra[0] = B.extra[1] = 0;
    put(C_TOUCH, 255, 0);
}
static void me_quiet(void) {
    int i;
    put(C_STOP, 0, 0);
    E.hold = 0;
    for (i = 0; i < 12; i++) ME_STOP(ME_PADS + i);
}
static void me_open(void) {
    copy(&B, &dr_kit, sizeof B);                           /* the first bank, whatever is on the card; never saved */
    B.follow = 0;
    put(C_TOUCH, 255, 0);
    me.len = me.head;
    me.at = me.step = me.ticks = me.why = me.failed = 0;
    me.level = 0;
}
static void me_close(void) { me_quiet(); me.level = 0; me.step = MP_DONE; }

static void me_run(void) {
    int i;
    if (me.step == MP_DONE) return;
    if (me.ticks > 0) { me.ticks--; return; }
#define P me_plan[me.at]
    switch (me.step) {
    case MP_START:
        me.guard = (P.len + 60) * 138;                     /* 6 s more than it should take */
        if (P.pat == 17) me_heaviest();
        if (P.pat && P.op != MO_BOUNCE) {
            B.nchain = 1; B.chain[0] = (u8)(P.pat == 17 ? 15 : P.pat - 1);
            put(C_PATTERN, 0, 0);
            put(C_PLAY, 0, 0);
            E.hold = P.fx;
        }
        me.pad = 0;
        me.step = P.pads ? MP_PADS : MP_SETTLE;
        break;
    case MP_PADS:                                          /* one after another, as fingers do */
        u.req(ME_QUEUE, K_PANEL, ME_PADS + me.pad, 127);
        if (++me.pad == 12) me.step = MP_SETTLE;
        break;
    case MP_SETTLE:
        me.ticks = 3; me.step = MP_RESET;
        break;
    case MP_RESET:                                         /* the interrupt does it before the next step: a search counts from 0 */
        me.reset = 1; me.step = MP_RUN;
        break;
    case MP_RUN:
        me.step = MP_END; me.ticks = P.len;
        if (P.op == MO_STOP) for (i = 0; i < 12; i++) ME_STOP(ME_PADS + i);
        else if (P.op == MO_FIND) { me.by = 4; me.stay = 1378; me_level(40); }
        else if (P.op == MO_FINE) { me.by = 1; me.stay = 2067; me_level(me.limit > 48 ? me.limit - 8 : 40); }
        else if (P.op == MO_BOUNCE) me_bounce();
        break;
    case MP_END:
        if (me.level) return;                              /* still looking */
        me_line(P.name, P.pat);
        me_quiet();
        me.ticks = 5; me.step = MP_START;
        if (++me.at == ME_N) { me.step = MP_DONE; me_ours(); }
        break;
    }
#undef P
}
static const char *me_show(void) {
    if (me.level) return num('L', me.level);
    if (me.step != MP_DONE) return num('T', me.at + 1);
    return me.failed ? t_err : me.saved ? num('T', ME_N) : t_end;
}
static void me_save(void) {      /* from the tick */
    int fd, n = me.len;
    if (!me.saved || !R_CARDOK()) return;
    me.saved = 0;
    R_LOCK(14);
    fd = R_CREATE("/404NEXT/DRTEST.TXT");
    if (fd >= 0) { if (R_WRITE(fd, me.text, n) != n) me.failed = 1; R_CLOSE(fd); } else me.failed = 1;
    R_UNLOCK(14);
}
