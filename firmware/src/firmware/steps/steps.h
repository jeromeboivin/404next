/* 404Next: step entry's pattern, without the SP-404 (host tests: src/tests/test_steps.c). Included by step.c.

   A pattern is a list of hits sorted by time: the tick (96 to a quarter note, 384 to a bar), the pad (0..119), its
   velocity and how long it is held. It is read from and written to 1.07's pattern file a record of 8 bytes at a
   time (docs/plans/step-entry-milestone.md has the format): byte 0 the ticks to the next record, byte 1 the pad as
   its MIDI note (47 for pad 1 of banks A and F .. 106 for pad 12 of banks E and J) or 0x80 for a record that only
   takes up time or 0x8C for the end, byte 2 the channel (0 for A-E, 1 for F-J) with bit 6 set as 1.07 records it,
   byte 4 the velocity, byte 5 the release velocity (64), bytes 6-7 the length. After the end record comes one whose
   first two bytes are the length in bars.

   A note naming no pad is kept as it was read, and written back: EXTRAfirmware 2.40 and later record chromatic notes
   and chop slices on channels 2 to 13 (byte 2). It belongs to no sample: only what shows, clears or moves the hits of
   every sample touches it.

   Steps are spans of ticks [t, t + step): a step holds a pad when a hit of the pad starts in it, so hits off the
   grid are kept and found by the step they fall in. No division by a variable: the SP-404 build has no libgcc. */
#ifndef STEPS_H
#define STEPS_H

#define SE_BEAT   96
#define SE_BAR    384
#define SE_BARS   99             /* the longest pattern 1.07 makes */
#define SE_REST   0x80
#define SE_END    0x8C
#define SE_NOTE   47             /* pad 1 of banks A and F */
#define SE_VEL    127
#define SE_OTHER  255            /* a hit's p when its note names no pad: x0, x1 are then its bytes 1 and 2 */

struct se_hit { unsigned short t, len; unsigned char p, v, x0, x1; } __attribute__((aligned(4)));
struct se { struct se_hit *h; int n, max, bars; };

/* A hit copied as two words: a struct assignment would call memcpy, which the extension doesn't have. */
typedef unsigned __attribute__((may_alias)) se_word;
static void se_cp(struct se_hit *d, const struct se_hit *s) {
    ((se_word *)d)[0] = ((const se_word *)s)[0];
    ((se_word *)d)[1] = ((const se_word *)s)[1];
}

static unsigned se_div(unsigned a, unsigned b) {
    unsigned q = 0, bit = 1;
    if (!b) return 0;
    while (b < a && !(b & 0x80000000u)) { b <<= 1; bit <<= 1; }
    for (; bit; b >>= 1, bit >>= 1) if (a >= b) { a -= b; q |= bit; }
    return q;
}

/* Where swing puts the second sixteenth of an eighth, in ticks after the straight one: 50 (straight) .. 75. */
static unsigned se_offset(int swing) { return (unsigned)(swing - 50) * 48 / 100; }

static unsigned se_ticks(const struct se *s) { return (unsigned)s->bars * SE_BAR; }

/* The first hit at or after tick t. */
static int se_at(const struct se *s, unsigned t) {
    int lo = 0, hi = s->n, m;
    while (lo < hi) { m = (lo + hi) >> 1; if (s->h[m].t < t) lo = m + 1; else hi = m; }
    return lo;
}

/* Adds a hit after any at the same tick. -1 when the list is full. */
static int se_add(struct se *s, unsigned t, int p, int len) {
    int i = se_at(s, t + 1), j;
    if (s->n >= s->max) return -1;
    for (j = s->n; j > i; j--) se_cp(&s->h[j], &s->h[j - 1]);
    s->h[i].t = (unsigned short)t; s->h[i].p = (unsigned char)p; s->h[i].v = SE_VEL;
    s->h[i].len = (unsigned short)len; s->h[i].x0 = s->h[i].x1 = 0;
    s->n++;
    return i;
}

static void se_del(struct se *s, int i) {
    for (s->n--; i < s->n; i++) se_cp(&s->h[i], &s->h[i + 1]);
}

/* Hits of pad p (any pad when p < 0) starting in [t0, t1). */
static int se_count(const struct se *s, int p, unsigned t0, unsigned t1) {
    int i, c = 0;
    for (i = se_at(s, t0); i < s->n && s->h[i].t < t1; i++) if (p < 0 || s->h[i].p == p) c++;
    return c;
}

/* The pad of the first hit that has one, -1 when none does. */
static int se_first(const struct se *s) {
    int i;
    for (i = 0; i < s->n; i++) if (s->h[i].p != SE_OTHER) return s->h[i].p;
    return -1;
}

static void se_clear(struct se *s, int p, unsigned t0, unsigned t1) {
    int i = se_at(s, t0);
    while (i < s->n && s->h[i].t < t1)
        if (p < 0 || s->h[i].p == p) se_del(s, i); else i++;
}

/* Pad p in the step at t0, `step` ticks long: off, or r hits evenly in it (1 = a plain hit at t0 + off). 0, or -1
   when the list is full. */
static int se_put(struct se *s, int p, unsigned t0, unsigned step, unsigned off, int r) {
    unsigned d = r > 1 ? se_div(step, (unsigned)r) : step - off;
    int k;
    se_clear(s, p, t0, t0 + step);
    if (r == 1) return se_add(s, t0 + off, p, (int)d) < 0 ? -1 : 0;
    for (k = 0; k < r; k++) if (se_add(s, t0 + (unsigned)k * d, p, (int)d) < 0) return -1;
    return 0;
}

/* Pad p's hits in the step at t0 last until tick `end`: a tie over the steps up to it. */
static void se_tie(struct se *s, int p, unsigned t0, unsigned step, unsigned end) {
    int i;
    for (i = se_at(s, t0); i < s->n && s->h[i].t < t0 + step; i++)
        if (s->h[i].p == p && end > s->h[i].t) s->h[i].len = (unsigned short)(end - s->h[i].t);
}

/* Moves the hits on the second sixteenth of each eighth from swing a to swing b. */
static void se_swing(struct se *s, int a, int b) {
    unsigned from = 24 + se_offset(a), to = 24 + se_offset(b), t, e;
    int i, j;
    struct se_hit h;
    if (from == to) return;
    for (i = 0; i < s->n; i++) {
        t = s->h[i].t;
        e = se_div(t, 48) * 48;                /* the eighth it is in */
        if (t - e == from) s->h[i].t = (unsigned short)(e + to);
    }
    for (i = 1; i < s->n; i++)             /* back in order: a hit moves past at most a few others */
        for (j = i; j > 0 && s->h[j - 1].t > s->h[j].t; j--) { se_cp(&h, &s->h[j]); se_cp(&s->h[j], &s->h[j - 1]); se_cp(&s->h[j - 1], &h); }
}

/* Writing: put is called with each record in turn. Hits past the pattern's end are left out. */
typedef void (*se_putfn)(const unsigned char *r, void *c);
static void se_rest(unsigned gap, se_putfn put, void *c) {
    unsigned char r[8] = { 0, SE_REST, 0, 0, 0, 0, 0, 0 };
    for (; gap; gap -= r[0]) { r[0] = (unsigned char)(gap > 255 ? 255 : gap); put(r, c); }
}
static void se_write(const struct se *s, se_putfn put, void *c) {
    unsigned end = se_ticks(s), t, next, gap;
    unsigned char r[8];
    int i, n = se_at(s, end), p;
    se_rest(n ? s->h[0].t : end, put, c);
    for (i = 0; i < n; i++) {
        t = s->h[i].t; next = i + 1 < n ? s->h[i + 1].t : end; gap = next - t;
        p = s->h[i].p;
        r[0] = (unsigned char)(gap > 255 ? 255 : gap);
        r[1] = (unsigned char)(SE_NOTE + (p >= 60 ? p - 60 : p));
        r[2] = (unsigned char)(0x40 | (p >= 60));
        if (p == SE_OTHER) { r[1] = s->h[i].x0; r[2] = s->h[i].x1; }
        r[3] = 0; r[4] = s->h[i].v; r[5] = 0x40;
        r[6] = (unsigned char)(s->h[i].len >> 8); r[7] = (unsigned char)s->h[i].len;
        put(r, c);
        se_rest(gap - r[0], put, c);
    }
    r[0] = 0; r[1] = SE_END; r[2] = r[3] = r[4] = r[5] = r[6] = r[7] = 0;
    put(r, c);
    r[0] = (unsigned char)(s->bars >> 8); r[1] = (unsigned char)s->bars; r[2] = r[3] = r[4] = r[5] = r[6] = r[7] = 0;
    put(r, c);
}

/* Reading, a record at a time into an empty list: 1 once the trailer gave the length, -1 when the list is full or
   the length is not 1..99, else 0. A note naming no pad is kept as it is (SE_OTHER). */
struct se_rd { unsigned t; int end; };
static int se_read(struct se *s, struct se_rd *d, const unsigned char *r) {
    int note = r[1] - SE_NOTE, ch = r[2] & 15, i;
    if (d->end) {
        s->bars = r[0] << 8 | r[1];
        return s->bars >= 1 && s->bars <= SE_BARS ? 1 : -1;
    }
    if (r[1] == SE_END) { d->end = 1; return 0; }
    if (r[1] < SE_REST && d->t < 0x10000u) {
        int pad = note >= 0 && note < 60 && ch < 2;
        i = se_add(s, d->t, pad ? ch * 60 + note : SE_OTHER, r[6] << 8 | r[7]);
        if (i < 0) return -1;
        s->h[i].v = r[4] && r[4] < 128 ? r[4] : SE_VEL;
        if (!pad) { s->h[i].x0 = r[1]; s->h[i].x1 = r[2]; }
    }
    d->t += r[0];
    return 0;
}

/* The pattern file of pattern n (0 = pad A1 .. 119): /ROLAND/SP-404SX/PTN/PTN00001.BIN .. PTN00120.BIN. */
static const char se_dir[] = "/ROLAND/SP-404SX/PTN";
static void se_path(char *d, int n) {
    const char *s;
    int k;
    for (s = se_dir; *s; ) *d++ = *s++;
    *d++ = '/'; *d++ = 'P'; *d++ = 'T'; *d++ = 'N'; *d++ = '0'; *d++ = '0';
    n++;
    for (k = 0; n >= 100; k++) n -= 100;
    *d++ = (char)('0' + k);
    for (k = 0; n >= 10; k++) n -= 10;
    *d++ = (char)('0' + k); *d++ = (char)('0' + n);
    *d++ = '.'; *d++ = 'B'; *d++ = 'I'; *d++ = 'N'; *d = 0;
}

#endif
