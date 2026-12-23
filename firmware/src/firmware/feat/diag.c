/* SP-404SX/A EXTRAfirmware: the diagnostics recorder (DIAG=1 builds only; one translation unit: included by extra.c).
   diag_block: after every block the sample task's drain makes (fill_stub -> chr_fillbrk): the queue's depth, drain
   passes, the channels playing and their speed. diag_tick: every 100 ms tick past the UI guard: an interval opens
   when something sounds and closes after 2 s of silence (every voice slot free); the file is written a second after that, while
   still silent, with the settings saves' file call and lock; a failed write is counted and tried again only after the
   next interval. Nothing here calls Roland from the drain: plain reads and writes. */
#if DIAG
struct diag_ram diag SECT(".vbss");
static const char diag_path[] SECT(".rodata.diag") = "/ROLAND/SP-404SX/DIAG.BIN";
/* the file's header, as written: copied in 7 words (struct diag_file's first 28 bytes) */
static const struct { char magic[4]; u16 bom, version, size, ncnt; char id[16]; } diag_head SECT(".rodata.diag")
    __attribute__((aligned(4))) = { "DIAG", 0x0102, DIAG_VERSION, sizeof(struct diag_file), DC_N, DIAG_ID };

static void diag_words(u32 *d, const u32 *s, int n) { while (n--) *d++ = s ? *s++ : 0; }   /* (no memcpy / memset) */

/* Roland's 12 voice slots: busy = any not free (playing, stopping, waiting for the hardware); the channels playing
   and the sum of their voices' speeds (a stereo voice: two slots, two channels). */
NOINLINE static unsigned diag_scan(const struct diag_ram *d, u32 *sum, unsigned *busy) {
    const unsigned char *s = SLOTS, *e = s + 32 * 12;
    unsigned n = 0, b = 0; u32 x = 0;
    for (; s < e; s += 32) {
        b |= s[15];
        if (s[15] == 3) { n++; x += d->vr[s[23] & 15]; }
    }
    *sum = x; *busy = b;
    return n;
}
NOINLINE static void diag_voices(struct diag_iv *v, unsigned n, u32 sum) {
    if (n > v->vmax) v->vmax = (unsigned char)n;
    if (sum > v->smax) v->smax = sum;
}
static void diag_pass(struct diag_iv *v, unsigned depth, int start, unsigned n, u32 sum) {
    v->blocks++;
    if (start) {
        v->passes++;
        if (depth > 1) v->p1++;
        if (depth > 4) v->p4++;
        if (depth > 16) v->p16++;
    }
    if (depth > v->qmax) v->qmax = (u16)depth;
    diag_voices(v, n, sum);
}
static void diag_open(struct diag_ram *d) {
    diag_words((u32 *)&d->cur, 0, sizeof d->cur / 4);
    d->open = 1;
}

/* (format 2) Every tick while anything sounds: slots on the stopping / waiting lists and how long, a lone channel;
   the first time either lasts a second, the snapshot. */
NOINLINE static void diag_hang(struct diag_iv *v, unsigned n, unsigned age, int lone) {
    if (n > v->hang_n) v->hang_n = (unsigned char)n;
    if (age > v->hang_ms) v->hang_ms = (u16)age;
    v->lone += (u16)lone;
}
NOINLINE static void diag_watch(struct diag_ram *d, int ms) {
    const unsigned char *s = SLOTS;
    unsigned first = 0, n = 0, age = 0, i;
    int lone = 0;
    for (i = 0; i < 12; i++, s += 32) {
        unsigned l = s[15], a = 0;
        if (l == 3 && !s[22]) first |= 1u << (s[23] & 15);
        if (l == 7 || l == 8) {
            n++;
            a = d->age[i] + ms;
            if (a > 60000) a = 60000;
            if (a > age) age = a;
        }
        d->age[i] = (u16)a;
    }
    for (s = SLOTS, i = 0; i < 12; i++, s += 32)
        if (s[15] == 3 && s[22] && !(first >> (s[23] & 15) & 1)) lone = 1;
    d->lone_ms = lone ? (u16)(d->lone_ms + ms) : 0;
    diag_hang(&d->cur, n, age, lone); diag_hang(&d->f.total, n, age, lone);
    if (!d->f.snap.why && (age >= 1000 || d->lone_ms >= 1000)) {
        d->f.snap.tick = d->f.ticks;
        d->f.snap.why = age >= 1000 ? 1 : 2;
        diag_words(d->f.snap.slots, (const u32 *)SLOTS, 12 * 8);
        for (i = 0; i < sizeof d->f.snap.pv; i++) ((unsigned char *)d->f.snap.pv)[i] = ((const unsigned char *)chr_pv)[i];
    }
}

/* After each block: the depth is the block just made and those still waiting ((write - read) mod 256); a pass starts
   with the first block after the queue was empty or after a break (brk: chr_fillbrk let the notes have their turn). */
NOINLINE void diag_block(int brk) {
    struct diag_ram *d = &diag;
    unsigned busy, n, depth = (unsigned)((BLKQ[0] - BLKQ[1]) & 255) + 1;
    int start = !d->inpass;
    u32 sum;
    n = diag_scan(d, &sum, &busy);
    if (n && !d->open) diag_open(d);
    diag_pass(&d->f.total, depth, start, n, sum);
    if (d->open) diag_pass(&d->cur, depth, start, n, sum);
    d->inpass = depth > 1 && !brk;
    if (brk) diag_n(DC_BRK);
}

NOINLINE void diag_n(int i) { diag.f.cnt[i]++; }
/* (format 3) One trace entry: what Roland's bank switch (0x0C0D0B10) and effect-on (0x0C0D14CC) read, now. Called
   from resmp.c's hooks (UI task), where Roland's own handlers read the same things. */
NOINLINE void diag_trace(int where, int id) {
    struct diag_file *f = &diag.f;
    struct diag_tr *t = &f->tr[f->pos];
    const volatile int *w = BANKST;
    if (++f->pos >= DIAG_TR) f->pos = 0;
    t->seq = (unsigned char)f->ntr++;
    t->where = (unsigned char)where; t->id = (unsigned char)id; t->mode = (unsigned char)PTNMODEW;
    t->sys1 = (s8)R_SYS(1); t->sys11 = (s8)R_SYS(11); t->sys23 = (s8)R_SYS(23);
    t->p52 = (s8)R_GET(52, -1); t->p53 = (s8)R_GET(53, -1); t->p54 = (s8)R_GET(54, -1);
    t->bankw = (s8)BANKW;
    t->sr = (unsigned char)(SMPSTATE << 4 | (RSMPAGE[2] & 15));
    t->pick = 0;                                    /* (two tests, not shifts of flags: GCC makes rotcl of those, which
                                                       the build's instruction list doesn't have) */
    if (PICKW[0]) t->pick = 1;
    if (PICKW[1]) t->pick |= 2;
    t->st[0] = (unsigned char)w[0]; t->st[1] = (unsigned char)w[1]; t->st[2] = (unsigned char)w[2];
}
NOINLINE int diag_ret(int k, int n, int i) {
    if (k < n) diag_n(i);
    return k;
}
#if DIAG_SETTINGS
NOINLINE void diag_save(int ok) { if (!diag.writing) diag_n(ok ? DC_SAVE_OK : DC_SAVE_FAIL); }
#endif
NOINLINE u32 diag_vret(u32 r, int v) { diag.vr[v & 15] = r; return r; }

NOINLINE static void diag_write(struct diag_ram *d) {
    struct diag_file *f = &d->f;
    int i, k;
    diag_words((u32 *)f, (const u32 *)&diag_head, sizeof diag_head / 4);
    f->writes++;
    d->writing = 1;
    k = file_io(diag_path, 1, f, sizeof *f, 0, 0);
    d->writing = 0;
    if (k != (int)sizeof *f) { f->writes--; diag_n(DC_DIAG_FAIL); }
}

/* Every tick past the UI guard (chop_tick). */
NOINLINE void diag_tick(int ms) {
    struct diag_ram *d = &diag;
    unsigned busy, n;
    u32 sum;
    n = diag_scan(d, &sum, &busy);
    d->f.ticks++;
    if (busy) {                                     /* something sounds: no write now; the interval runs */
        d->due = 0;
        if (!d->open) diag_open(d);
        d->cur.ticks++; d->f.total.ticks++;
        diag_voices(&d->cur, n, sum); diag_voices(&d->f.total, n, sum);
        diag_watch(d, ms);
        return;
    }
    if (!d->open && !d->due) return;
    d->due += ms;                                   /* silence: while open, how long; then since the close */
    if (d->open) {                                  /* 2 s of silence close the interval, the file is due a second later */
        if (d->due < DIAG_QUIET) return;
        diag_words((u32 *)&d->f.ring[d->f.closed & (DIAG_RING - 1)], (const u32 *)&d->cur, sizeof d->cur / 4);
        d->f.closed++;
        d->open = 0;
        d->due = 1;
        return;
    }
    if (d->due > 1000 && R_CARDOK()) { d->due = 0; diag_write(d); }
}
#endif
