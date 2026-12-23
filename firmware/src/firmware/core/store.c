/* SP-404SX/A EXTRAfirmware: settings on the card (one translation unit: included by extra.c) */
/* ------------------------------------------------------------------ the files */
/* Five files in /ROLAND/SP-404SX/SMPL/, each read after Roland's PAD_INFO load and written 1 s after its table changed.
   VARISPD.BIN: "VSP1", per pad the speed (knob position - 64) and the fingerprint of its sample (244 B). CHROMA.BIN:
   "CHR1", per bank the source pad + 1, MIDI channel, mode, the source's fingerprint (44 B). MUTEGRP.BIN / PAN.BIN: a
   magic, per pad the value (mute group 0..10 / pan -50..+50), then per pad the fingerprint of the sample the value was
   set with (244 B). CHOP.BIN is chop mode's own (feat/chop.c, core/tick.c). */
static const char vari_path[] __attribute__((section(".rodata.wsp"))) = "/ROLAND/SP-404SX/SMPL/VARISPD.BIN";
static const char chr_path[] SECT(".rodata.chr") = "/ROLAND/SP-404SX/SMPL/CHROMA.BIN";
static const char mute_path[] __attribute__((section(".rodata.mute"))) = "/ROLAND/SP-404SX/SMPL/MUTEGRP.BIN";
static const char pan_path[] __attribute__((section(".rodata.mute"))) = "/ROLAND/SP-404SX/SMPL/PAN.BIN";
#define VARI_MAGIC 0x56535031u     /* "VSP1" */
#define TAB_HEAD   124             /* MUTEGRP / PAN: magic + values */
#define MUTE_MAGIC 0x4D555431u     /* "MUT1" */
#define PAN_MAGIC  0x50414E31u     /* "PAN1" */

/* 1-byte fingerprint of the sample on a pad: data end (= length), channels, format. 0 = empty pad. Read from
   Roland's table itself: a chopped bank's pads keep their own samples there (chop.c). */
#pragma GCC push_options                            /* without the size flags: smaller here */
#pragma GCC optimize ("optimize-sibling-calls", "move-loop-invariants", "tree-ch", "code-hoisting", "if-conversion")
NOINLINE                                         /* the dead filename helper now holds reval_stub (stubs.S) */
static unsigned char pad_fp(int pad) {
    const unsigned char *r = PADINFO + pad * 32;
    u32 end = *(const u32 *)(r + 4);
    if (end <= 512) return 0;
    u32 h = end ^ (end >> 8) ^ (end >> 16) ^ (end >> 24) ^ ((u32)r[21] << 3) ^ ((u32)r[22] << 5);
    h &= 0xFF;
    return h ? (unsigned char)h : 1;
}
#pragma GCC pop_options

/* Read (write = 0) or write one of our files under lock 14, like Roland's PAD_INFO: n bytes from / to a, then (if all
   of those moved) m bytes from / to b. Returns the bytes moved, -1 if the file can't be opened or created. */
NOINLINE static int file_io(const char *path, int write, void *a, int n, void *b, int m) {
    int fd, k = -1;
    R_LOCK(14);
    fd = write ? R_CREATE(path) : R_OPEN(path, 1);
    if (fd >= 0) {
        k = write ? R_WRITE(fd, a, n) : R_READ(fd, a, n);
        if (m && (write || k == n)) k += write ? R_WRITE(fd, b, m) : R_READ(fd, b, m);
        R_CLOSE(fd);
    }
    R_UNLOCK(14);
    DIAG_SAVE(write, k == n + m);
    return k;
}

/* ------------------------------------------------------------------ the settings table */
/* One row per file. tab: the table in RAM, starting with its magic; size: the bytes of it the file starts with; dirty:
   its unsaved-change timer (> 0: ms since the last change). stride: per-pad values at tab + 4 + pad * stride (0: not
   per pad). lo < hi: the file ends with the pads' fingerprints (taken at the save); a value outside lo..hi, or whose
   pad holds another sample than the one it was set with, loads as 0, as does every value of a missing or invalid file.
   lo = hi: a missing or invalid file loads as all 0 (and the feature's own rules follow: resync, chr_check). The rows'
   order is the order of the loads and of the writes due in one tick. */
struct srow { const char *path; u32 *tab; volatile int *dirty; u32 magic; unsigned short size; unsigned char stride; s8 lo, hi; };
enum { ST_VARI, ST_CHR, ST_MUTE, ST_PAN, ST_ROWS };
static const struct srow st_rows[ST_ROWS] SECT(".rodata.st") = {
    { vari_path, (u32 *)&vari_tab, &vari_dirty_ms, VARI_MAGIC, sizeof vari_tab, 2, 0, 0 },
    { chr_path, (u32 *)&chr_tab, &chr_st.dirty, CHR_MAGIC, sizeof chr_tab, 0, 0, 0 },
    { mute_path, (u32 *)&mute_st, &mute_st.dirty, MUTE_MAGIC, TAB_HEAD, 1, 0, 10 },
    { pan_path, (u32 *)&pan_tab, &pan_tab.dirty, PAN_MAGIC, TAB_HEAD, 1, -50, 50 } };
#define ST_VAL(r, pad) ((s8 *)(r)->tab + 4 + (pad) * (r)->stride)
#define ST_PADROW(k) (&st_rows[(k) + ((k) > 0)])    /* the per-pad settings, k: 0 speed, 1 mute group, 2 pan */
/* One row's file: read (write = 0) and checked as its row says, or written. Either way its table is then unchanged. */
NOINLINE static void st_file(const struct srow *r, int write) {
    unsigned char fp[120];
    int m = r->lo < r->hi ? 120 : 0, p, n, bad;
    if (write) for (p = 0; p < m; p++) fp[p] = pad_fp(p);
    n = file_io(r->path, write, r->tab, r->size, fp, m);
    if (write) return;
    bad = n != r->size + m || r->tab[0] != r->magic;
    if (m) {
        for (p = 0; p < 120; p++) {
            s8 *v = ST_VAL(r, p);
            if (bad || *v < r->lo || *v > r->hi || !fp[p] || fp[p] != pad_fp(p)) *v = 0;
        }
    } else if (bad) {
        DIAG_SET(r == &st_rows[ST_VARI] ? DC_BAD_VARI : DC_BAD_CHROMA);
        for (p = 0; p < r->size / 4; p++) r->tab[p] = 0;
    }
    r->tab[0] = r->magic;
    *r->dirty = 0;
}
/* An unsaved change (*d > 0): count the ms since it; 1 = write the file now (1 s after the last change, with the card
   ready). The timer restarts before the write, so a change made while it runs is written next time. */
NOINLINE static int due(volatile int *d, int ms) {
    if (*d <= 0) return 0;
    *d += ms;
    if (*d <= 1000 || !R_CARDOK()) return 0;
    *d = 0;
    return 1;
}

/* ------------------------------------------------------------------ the features' rules */
/* Bring the speeds in line with PAD_INFO: a pad whose sample fingerprint changed takes the speed of the pad that held
   that sample before (copy, exchange), otherwise resets to normal. Returns 1 if anything changed. */
__attribute__((noinline)) static int resync(void) {
    s8 np[120];
    struct vtab *t = &vari_tab;
    int p, q, changed = 0;
    for (p = 0; p < 120; p++) {
        unsigned char f = pad_fp(p);
        np[p] = -128;
        if (f == t->e[p].fp) continue;
        np[p] = 0;
        if (f) for (q = 0; q < 120; q++)
            if (q != p && t->e[q].fp == f) { np[p] = t->e[q].pos; break; }
    }
    for (p = 0; p < 120; p++)
        if (np[p] != -128) { t->e[p].pos = np[p]; t->e[p].fp = pad_fp(p); changed = 1; }
    return changed;
}
/* Turn off every chromatic bank whose entry doesn't fit (source not in its bank, bad channel / octave) or whose source
   sample changed (deleted, replaced, recorded over). Returns 1 if any was. */
NOINLINE static int chr_check(void) {
    int b, any = 0;
    for (b = 0; b < 10; b++) {
        struct cbank *c = &chr_tab.b[b];
        if (c->src && (c->src > 120 || chr_bankof(c->src - 1) != b || c->ch > 15 || (c->mode & 7) > 4 || c->mode > 15 ||
                       pad_fp(c->src - 1) != c->fp)) { c->src = 0; any = 1; }
    }
    return any;
}

/* ------------------------------------------------------------------ the tick */
/* Every 100 ms (tick_stub, through chop_tick). Nothing at all until the first page is shown (the card updater has had
   its chance, DEV_NOTES "Power-on order"); the first tick past that clears the RAM (until then chr_play starts no
   voice). After Roland (re)loaded PAD_INFO (vari_need_load: 1 at power-on, 2 from load_stub) every file is read, and
   nothing written: each table starts unchanged, each chromatic source at its own pitch. Else: a pad whose sample
   changed since varispeed last looked (its fingerprint, which resync then updates) loses its mute group and pan; the
   speeds follow the samples; a chromatic bank whose source changed turns off; then each file due is written. */
NOINLINE int st_tick(int ret, int ms) {
    const struct srow *r;
    int p;
    if (vari_need_load) {
        vari_need_load = 0;
        DIAG_SET(DC_LOAD);
        for (r = st_rows; r < st_rows + ST_ROWS; r++) st_file(r, 0);
        resync();
        chr_check();
        for (p = 0; p < 10; p++) chr_st.cur[p] = 0;
        return ret;
    }
    for (p = 0; p < 120; p++)
        if ((mute_st.g[p] || pan_tab.v[p]) && pad_fp(p) != vari_tab.e[p].fp) {
            if (mute_st.g[p]) { mute_st.g[p] = 0; mute_st.dirty = 1; }
            if (pan_tab.v[p]) { pan_tab.v[p] = 0; pan_tab.dirty = 1; }
        }
    if (resync()) vari_dirty_ms = 1;
    if (chr_check()) chr_st.dirty = 1;
    chr_ledtick();
    for (r = st_rows; r < st_rows + ST_ROWS; r++)
        if (due(r->dirty, ms)) st_file(r, 1);
    return ret;
}

/* ------------------------------------------------------------------ copy and exchange */
/* Roland's pad copy (exch = 0) and exchange (1) workers (xcopy_stub / xexch_stub), run by its file task with the
   pads in params 60 (source) and 61 (destination); 0 = done. Speed, mute group and pan move with the sample
   explicitly: the fingerprints can't tell identical samples apart (a copy exchanged with its source, a copy over
   another copy). They are read before the job, as a tick may run on the half-done PAD_INFO meanwhile. The speed's
   fingerprint is set at once (resync must not take it for a sample that changed). */
NOINLINE int st_xop(int (*fn)(void), int exch) {
    int p[2], i, k, r;
    s8 s[2][3];
    for (i = 0; i < 2; i++) {
        p[i] = R_GET(60 + i, -1);
        if ((unsigned)p[i] >= 120) return fn();
        for (k = 0; k < 3; k++) s[i][k] = *ST_VAL(ST_PADROW(k), p[i]);
    }
    r = fn();
    if (!(r & 0xFF))
        for (i = !exch; i < 2; i++) {
            for (k = 0; k < 3; k++) { *ST_VAL(ST_PADROW(k), p[i]) = s[i ^ 1][k]; *ST_PADROW(k)->dirty = 1; }
            vari_tab.e[p[i]].fp = pad_fp(p[i]);
        }
    return r;
}
