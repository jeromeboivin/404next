/* 404Next: step entry's pattern, without the SP-404 (host tests: src/tests/test_steps.c). Included by step.c.

   A pattern is a list of hits sorted by time: the tick (96 to a quarter note, 384 to a bar), its bytes that say which
   pad, its velocity and how long it is held. It is read from and written to 1.07's pattern file a record of 8 bytes at a
   time (docs/plans/step-entry-milestone.md has the format): byte 0 the ticks to the next record, byte 1 the pad as
   its MIDI note (47 for pad 1 of banks A and F .. 106 for pad 12 of banks E and J) or 0x80 for a record that only
   takes up time or 0x8C for the end, byte 2 the channel (0 for A-E, 1 for F-J) with bit 6 set as 1.07 records it,
   (7 when it came by MIDI), byte 4 the velocity, byte 5 the release velocity (64), bytes 6-7 the length. After the end
   record comes one whose first two bytes are the length in bars. A hit keeps its bytes 1, 2, 4 and 5 as they were read.

   Byte 3 is 0 in 1.07's patterns, and 1.07 carries it (and byte 5) along untouched to where the note plays: the
   probabilities of a step go there. The hits of a pad in a step share two draws a pass, made at the first of them:
   does the step sound, and if so does its ratchet, or one plain hit instead. Byte 3 of that first hit is 1 + the
   step's probability (0..100), with bit 7 set when the hit is the plain one; its byte 5 is the ratchet's probability,
   or 127 when the step has none. Byte 3 of the others is 102, or 103 for the plain hit. All 0 when both are 100.

   A step at a pitch of its own (-24..+24 semitones, 0: the pad's) has it in byte 3 of each of its hits, for the update
   file to play (feat/chroma.c, chr_ptnpad), and what byte 3 said moves to byte 5: 0..100 the step's first hit, and the
   probability that it sounds; 101 another of its hits; 103 the plain hit of a ratchet with a probability of its own,
   which is then the step's first. The record after that one, on the same pad and tick, never sounds and gives the
   chances: byte 3 is 116, byte 4 is 1 + the step's probability, byte 5 the ratchet's. Byte 5 must stay under 128: over
   it, on a pattern's first tick, 1.07 stops playing. In the list a hit has its pitch in p, x and rv are as without
   one, and the record of chances is only in the file (se_dec, se_chances, se_write).

   EXTRAfirmware 2.40 and later record a chop slice as its pad's note on channel 12 or 13 (the pad's 0 or 1, + 12): it
   plays only while the pad is a slice, and so does the pad's plain note, as always. So a pad that is a slice now
   (SE_SLICE + the pad, for the functions below) has both kinds, and gets slices; a pad that isn't has its plain notes
   only. Chromatic notes (channels 2 to 11), and the slices of a pad that is none now, belong to no sample: only what
   shows, clears or moves the hits of every sample touches them.

   Steps are spans of ticks [t, t + step): a step holds a pad when one of its hits starts in it, so hits off the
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
#define SE_SLICE  120            /* + the pad: the pad as a slice */
#define SE_OTHER  255            /* se_pad of a note that names no pad */

#define SE_WITH   102            /* byte 3 of a hit after its step's first */
#define SE_INSTEAD 103           /* the same, for the plain hit that plays when the ratchet doesn't */
#define SE_NORATCH 127           /* byte 5 of a step's first hit: no ratchet */

#define SE_ODDS   116            /* byte 3 of a record of chances */

/* note, ch, v, rv, x: bytes 1, 2, 4, 5, 3; p: the pitch in semitones */
struct se_hit { unsigned short t, len; unsigned char note, ch, v, rv, x; signed char p; unsigned char pad[2]; } __attribute__((aligned(4)));
struct se { struct se_hit *h; int n, max, bars; };

/* A hit copied as three words: a struct assignment would call memcpy, which the extension doesn't have. */
typedef unsigned __attribute__((may_alias)) se_word;
static void se_cp(struct se_hit *d, const struct se_hit *s) {
    ((se_word *)d)[0] = ((const se_word *)s)[0];
    ((se_word *)d)[1] = ((const se_word *)s)[1];
    ((se_word *)d)[2] = ((const se_word *)s)[2];
}

/* Byte 3: the first hit of a step with probabilities; the plain hit in place of a ratchet; one we know. */
static int se_leads(int x) { x &= 127; return x >= 1 && x <= 101; }
static int se_instead(int x) { return x == SE_INSTEAD || (x > 128 && se_leads(x)); }
static int se_known(int x) { return se_leads(x) || x == SE_WITH || x == SE_INSTEAD; }

/* Byte 3 of a hit q semitones up, 0 for 0. */
static int se_code(int q) { return !q ? 0 : q < -12 ? q + 254 : q <= 12 ? q + 116 : q + 229; }

/* A note's record as a hit. A pitched plain hit then waits for its chances, in the next record. */
static void se_dec(struct se_hit *h, const unsigned char *r) {
    int b = r[3], k = r[5];
    h->note = r[1]; h->ch = r[2]; h->v = r[4]; h->len = (unsigned short)(r[6] << 8 | r[7]);
    h->p = 0; h->x = (unsigned char)(se_known(b) ? b : 0); h->rv = (unsigned char)k;
    if (((unsigned)(b - 104) > 24 || b == SE_ODDS) && (unsigned)(b - 230) >= 24) return;
    h->p = (signed char)(b - (b < 230 ? 116 : b < 242 ? 254 : 229));
    h->x = (unsigned char)(k == 101 ? SE_WITH : k == SE_INSTEAD ? k : k < 100 ? k + 1 : 101);
    h->rv = se_leads(h->x) ? SE_NORATCH : 64;
}
/* The hit as a record, but for byte 0: 1 when its chances go in the next one. */
static int se_rec(const struct se_hit *h, unsigned char *r) {
    int k = (h->x & 127) - 1;                           /* a first hit's: whether the step sounds */
    r[1] = h->note; r[2] = h->ch; r[3] = h->x; r[4] = h->v; r[5] = h->rv;
    r[6] = (unsigned char)(h->len >> 8); r[7] = (unsigned char)h->len;
    if (!h->p) return 0;
    r[3] = (unsigned char)se_code(h->p);
    if (h->x > 128) { r[5] = SE_INSTEAD; return 1; }
    if (k < 0) k = 100;
    else if (k > 100) k = 101;
    else if (h->rv < 100) k = (k * h->rv + 99) / 100;   /* (what is left of a ratchet whose plain hit is gone) */
    r[5] = (unsigned char)k;
    return 0;
}
static int se_waits(const struct se_hit *h) { return h->p && h->x == SE_INSTEAD; }
/* Record r comes after the hit h, which waits: 1 when it was its chances, now taken. Else h plays always, and so does
   what follows it in its step. */
static int se_chances(struct se_hit *h, const unsigned char *r) {
    int ok = r && r[3] == SE_ODDS && r[1] == h->note && r[2] == h->ch && se_leads(r[4]) && r[4] < 128 && r[5] <= 100;
    h->x = (unsigned char)(ok ? r[4] | 128 : 101);
    h->rv = ok ? r[5] : SE_NORATCH;
    return ok;
}

/* What a hit is on: a pad (0..119), SE_SLICE + the pad for its slice, or SE_OTHER. */
static int se_pad(const struct se_hit *h) {
    int n = h->note - SE_NOTE, c = h->ch & 15, s = 0;
    if (c >= 12) { c -= 12; s = SE_SLICE; }
    return n >= 0 && n < 60 && c < 2 ? s + c * 60 + n : SE_OTHER;
}
/* 1 when the hit is among pad p's: any for p < 0, and a plain note too for a slice. */
static int se_is(const struct se_hit *h, int p) {
    int q = se_pad(h);
    return p < 0 || q == p || (p >= SE_SLICE && q == p - SE_SLICE);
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

/* Adds a hit of pad p (a slice's for SE_SLICE + the pad) after any at the same tick. -1 when the list is full. */
static int se_add(struct se *s, unsigned t, int p, int len) {
    int i = se_at(s, t + 1), j;
    if (s->n >= s->max) return -1;
    for (j = s->n; j > i; j--) se_cp(&s->h[j], &s->h[j - 1]);
    s->h[i].t = (unsigned short)t; s->h[i].len = (unsigned short)len;
    s->h[i].ch = 0x40;
    if (p >= SE_SLICE) { p -= SE_SLICE; s->h[i].ch = 0x4C; }
    if (p >= 60) { p -= 60; s->h[i].ch++; }
    s->h[i].note = (unsigned char)(SE_NOTE + p); s->h[i].v = SE_VEL; s->h[i].rv = 64;
    s->h[i].x = 0; s->h[i].p = 0;
    s->n++;
    return i;
}

static void se_del(struct se *s, int i) {
    for (s->n--; i < s->n; i++) se_cp(&s->h[i], &s->h[i + 1]);
}

/* Hits of pad p (any pad when p < 0) starting in [t0, t1). */
static int se_count(const struct se *s, int p, unsigned t0, unsigned t1) {
    int i, c = 0;
    for (i = se_at(s, t0); i < s->n && s->h[i].t < t1; i++) if (se_is(&s->h[i], p)) c++;
    return c;
}

/* The pad (0..119) of the first hit that is on one, -1 when none is. A slice's counts when `slice` says its pad is one. */
static int se_first(const struct se *s, int (*slice)(int pad)) {
    int i, p;
    for (i = 0; i < s->n; i++) {
        p = se_pad(&s->h[i]);
        if (p < SE_SLICE) return p;
        if (p != SE_OTHER && slice(p - SE_SLICE)) return p - SE_SLICE;
    }
    return -1;
}

/* Hit i goes: when it leads a step, the next one of the step leads (a finer grid than the step's clears a part of it). */
static void se_handover(struct se *s, int i) {
    struct se_hit *h = &s->h[i];
    int j, p = se_pad(h), x;
    if (!se_leads(h->x) || p == SE_OTHER) return;
    if (p >= SE_SLICE) p -= SE_SLICE;
    for (j = i + 1; j < s->n; j++) {
        x = s->h[j].x;
        if (!se_is(&s->h[j], SE_SLICE + p)) continue;
        if (x == SE_WITH || x == SE_INSTEAD) { s->h[j].x = (unsigned char)((h->x & 127) | (x == SE_INSTEAD ? 128 : 0)); s->h[j].rv = h->rv; }
        return;
    }
}

static void se_clear(struct se *s, int p, unsigned t0, unsigned t1) {
    int i = se_at(s, t0);
    while (i < s->n && s->h[i].t < t1)
        if (se_is(&s->h[i], p)) { se_handover(s, i); se_del(s, i); } else i++;
}

/* The volume of pad p's step: the velocity (1..127) of its loudest hit, 0 when it has none. */
static int se_vol(const struct se *s, int p, unsigned t0, unsigned step) {
    int i, v = 0;
    for (i = se_at(s, t0); i < s->n && s->h[i].t < t0 + step; i++)
        if (se_is(&s->h[i], p)) { if (!v) v = 1; if (s->h[i].v > v) v = s->h[i].v; }
    return v;
}
/* The volume and the pitch of all its hits: v 0, q SE_KEEP leave them. */
#define SE_KEEP 127
static void se_set(struct se *s, int p, unsigned t0, unsigned step, int v, int q) {
    int i;
    for (i = se_at(s, t0); i < s->n && s->h[i].t < t0 + step; i++) {
        if (!se_is(&s->h[i], p)) continue;
        if (v) s->h[i].v = (unsigned char)v;
        if (q != SE_KEEP) s->h[i].p = (signed char)q;
    }
}
static void se_setvol(struct se *s, int p, unsigned t0, unsigned step, int v) { se_set(s, p, t0, step, v, SE_KEEP); }
/* The volume view's levels, a third each, and the nearest to a volume. */
static const unsigned char se_levels[4] = { 0, 42, 84, SE_VEL };
static int se_level(int v) { return !v ? 0 : v < 63 ? 1 : v < 106 ? 2 : 3; }

/* The pitch of pad p's step: its first hit's. */
static int se_semis(const struct se *s, int p, unsigned t0, unsigned step) {
    int i;
    for (i = se_at(s, t0); i < s->n && s->h[i].t < t0 + step; i++) if (se_is(&s->h[i], p)) return s->h[i].p;
    return 0;
}

/* The motifs of a step, in CTRL 2's order: which of 4 even positions are hit (bit 0 the first), or of 3 (SE_THREE). The
   first is the plain hit, which lasts the whole step; the others' hits last one position. */
#define SE_THREE  0x10
#define SE_MOTIFS 22
static const unsigned char se_motifs[SE_MOTIFS] = {
    0x01, 0x05, 0x17, 0x0F,                                    /* o... o.o. ooo oooo */
    0x03, 0x09, 0x07, 0x0B, 0x0D,                              /* oo.. o..o ooo. oo.o o.oo */
    0x02, 0x04, 0x08, 0x06, 0x0A, 0x0C, 0x0E,                  /* .o.. ..o. ...o .oo. .o.o ..oo .ooo */
    0x11, 0x13, 0x15, 0x12, 0x14, 0x16                         /* o.. oo. o.o .o. ..o .oo */
};
/* Position k of n (3 or 4) in a step. */
static unsigned se_sub(unsigned step, int k, int n) { return n == 4 ? (unsigned)k * step >> 2 : (unsigned)k * step / 3; }

/* The motif of pad p in the step at t0 (off: where a plain hit goes, with swing): its place in se_motifs, or -1 when
   the step is empty or its hits make none. */
static int se_motif(const struct se *s, int p, unsigned t0, unsigned step, unsigned off) {
    int i, k, n, c = 0, m, all;
    unsigned o = 0, len = 0;
    for (i = se_at(s, t0); i < s->n && s->h[i].t < t0 + step; i++)
        if (se_is(&s->h[i], p) && !se_instead(s->h[i].x)) { c++; o = s->h[i].t - t0; len = s->h[i].len; }
    if (!c) return -1;
    if (c == 1 && (o == off || !o) && len != se_sub(step, 1, 3) && (!o || len != se_sub(step, 1, 4))) return 0;
    for (n = 4; n >= 3; n--) {
        if (n == 4 && c == 1 && !o) continue;                  /* one short hit at the start: o.. */
        m = n == 3 ? SE_THREE : 0; all = 1;
        for (i = se_at(s, t0); i < s->n && s->h[i].t < t0 + step; i++) {
            if (!se_is(&s->h[i], p) || se_instead(s->h[i].x)) continue;
            for (k = 0; k < n && t0 + se_sub(step, k, n) != s->h[i].t; k++) ;
            if (k < n) m |= 1 << k; else all = 0;
        }
        for (k = 0; all && k < SE_MOTIFS; k++) if (se_motifs[k] == m) return k;
    }
    return c == 1 && o == off ? 0 : -1;
}

/* The probabilities of pad p's step at t0, 0..100: that it sounds, and that its ratchet does. */
static void se_odds(const struct se *s, int p, unsigned t0, unsigned step, int *sound, int *ratchet) {
    int i;
    *sound = *ratchet = 100;
    for (i = se_at(s, t0); i < s->n && s->h[i].t < t0 + step; i++)
        if (se_is(&s->h[i], p) && se_leads(s->h[i].x)) {
            *sound = (s->h[i].x & 127) - 1;
            if (s->h[i].rv <= 100) *ratchet = s->h[i].rv;
            return;
        }
}

/* Sets them. A ratchet that may not play gets the plain hit that plays instead, at the start of the step (with a pitch,
   before every other hit there); ratchet is left aside when the step has none. 0, or -1 when the list is full. */
static int se_setodds(struct se *s, int p, unsigned t0, unsigned step, unsigned off, int sound, int ratchet) {
    int i, m, x, first = 1, r = 0, v = se_vol(s, p, t0, step), q;
    struct se_hit h;
    for (i = se_at(s, t0); i < s->n && s->h[i].t < t0 + step; )
        if (se_is(&s->h[i], p) && se_instead(s->h[i].x)) se_del(s, i); else i++;
    m = se_motif(s, p, t0, step, off);
    if (m <= 0) ratchet = 100;
    if (ratchet < 100) {
        q = se_semis(s, p, t0, step);
        i = se_add(s, t0, p, (int)step);
        if (i < 0) { ratchet = 100; r = -1; }
        else {
            s->h[i].x = SE_INSTEAD; s->h[i].v = (unsigned char)v; s->h[i].p = (signed char)q;
            if (q) for (; i && s->h[i - 1].t == t0; i--) { se_cp(&h, &s->h[i]); se_cp(&s->h[i], &s->h[i - 1]); se_cp(&s->h[i - 1], &h); }
        }
    }
    for (i = se_at(s, t0); i < s->n && s->h[i].t < t0 + step; i++) {
        if (!se_is(&s->h[i], p)) continue;
        x = s->h[i].x;
        if (sound == 100 && ratchet == 100) {
            if (x) { s->h[i].x = 0; s->h[i].rv = 64; }
            continue;
        }
        if (first) {
            s->h[i].x = (unsigned char)((sound + 1) | (se_instead(x) ? 128 : 0));
            s->h[i].rv = (unsigned char)(m > 0 ? ratchet : SE_NORATCH);
        } else {
            s->h[i].x = se_instead(x) ? SE_INSTEAD : SE_WITH;
            s->h[i].rv = 64;
        }
        first = 0;
    }
    return r;
}

/* Pad p in the step at t0, `step` ticks long: motif m of se_motifs (0: a plain hit at t0 + off), with its odds. It
   keeps the volume and the pitch it had. 0, or -1 when the list is full. */
static int se_put(struct se *s, int p, unsigned t0, unsigned step, unsigned off, int m, int sound, int ratchet) {
    int k, n = se_motifs[m] & SE_THREE ? 3 : 4, v = se_vol(s, p, t0, step), q = se_semis(s, p, t0, step);
    se_clear(s, p, t0, t0 + step);
    if (!m) { if (se_add(s, t0 + off, p, (int)(step - off)) < 0) return -1; }
    else for (k = 0; k < n; k++)
        if ((se_motifs[m] >> k & 1) && se_add(s, t0 + se_sub(step, k, n), p, (int)se_sub(step, 1, n)) < 0) return -1;
    se_set(s, p, t0, step, v, q);
    return se_setodds(s, p, t0, step, off, sound, ratchet);
}
/* The step at pitch q (-24..24): its odds again, as the plain hit's place depends on it. As se_put. */
static int se_setpitch(struct se *s, int p, unsigned t0, unsigned step, unsigned off, int q) {
    int sound, ratchet;
    se_odds(s, p, t0, step, &sound, &ratchet);
    se_set(s, p, t0, step, 0, q);
    return se_setodds(s, p, t0, step, off, sound, ratchet);
}

/* The pitch at a knob's place (0..127): -24..24, 0 in the middle with a margin. */
static int se_turned(int v) { return v < 61 ? v * 24 / 61 - 24 : v < 67 ? 0 : (v - 67) * 24 / 61 + 1; }

/* Whether a hit plays, from its bytes 3 and 5: d is what its pad's last step drew (bit 0 it sounds, bit 1 its
   ratchet), kept from one hit of the step to the next; a and b are two draws, 0..99. */
static int se_plays(unsigned char *d, int x, int rv, int a, int b) {
    if (!se_known(x)) return 1;
    if (se_leads(x)) *d = (unsigned char)((a < (x & 127) - 1) | (rv > 100 || b < rv) << 1);
    return (*d & 1) && (*d >> 1) != se_instead(x);
}
static unsigned se_rnd(unsigned *x) { *x ^= *x << 13; *x ^= *x >> 17; *x ^= *x << 5; return *x; }
static int se_d100(unsigned *x) { return (int)((se_rnd(x) >> 16) * 100 >> 16); }

/* The digits of motif m on a 3-digit display, segments a..g as bits 0..6: positions 1 to 3 are the upper circles of the
   digits, position 4 the lower circle of the first. A silence is that circle's own bottom segment. */
static void se_draw(int m, unsigned char *d) {
    int k, c = se_motifs[m];
    for (k = 0; k < 3; k++) d[k] = c >> k & 1 ? 0x63 : 0x40;
    if (!(c & SE_THREE)) d[0] |= c & 8 ? 0x5C : 0x08;
}

/* Pad p's hits in the step at t0 last until tick `end`: a tie over the steps up to it. */
static void se_tie(struct se *s, int p, unsigned t0, unsigned step, unsigned end) {
    int i;
    for (i = se_at(s, t0); i < s->n && s->h[i].t < t0 + step; i++)
        if (se_is(&s->h[i], p) && end > s->h[i].t) s->h[i].len = (unsigned short)(end - s->h[i].t);
}

/* Moves the hits on the second sixteenth of each eighth from swing a to swing b, but for ratchets: they stay. */
static void se_swing(struct se *s, int a, int b) {
    unsigned from = 24 + se_offset(a), to = 24 + se_offset(b), t, e;
    int i, j, p;
    struct se_hit h;
    if (from == to) return;
    for (i = 0; i < s->n; i++) {
        t = s->h[i].t;
        e = se_div(t, 48) * 48;                /* the eighth it is in */
        if (t - e != from) continue;
        p = se_pad(&s->h[i]);
        if (p != SE_OTHER && se_motif(s, p, e + 24, 24, from - 24) > 0) continue;
        s->h[i].t = (unsigned short)(e + to);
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
    const struct se_hit *h;
    int i, n = se_at(s, end);
    se_rest(n ? s->h[0].t : end, put, c);
    for (i = 0; i < n; i++) {
        h = &s->h[i];
        t = h->t; next = i + 1 < n ? s->h[i + 1].t : end; gap = next - t;
        if (se_rec(h, r)) {
            r[0] = 0;
            put(r, c);
            r[3] = SE_ODDS; r[4] = h->x & 127; r[5] = h->rv;
        }
        r[0] = (unsigned char)(gap > 255 ? 255 : gap);
        put(r, c);
        se_rest(gap - r[0], put, c);
    }
    r[0] = 0; r[1] = SE_END; r[2] = r[3] = r[4] = r[5] = r[6] = r[7] = 0;
    put(r, c);
    r[0] = (unsigned char)(s->bars >> 8); r[1] = (unsigned char)s->bars; r[2] = r[3] = r[4] = r[5] = r[6] = r[7] = 0;
    put(r, c);
}

/* Reading, a record at a time into an empty list: 1 once the trailer gave the length, -1 when the list is full or
   the length is not 1..99, else 0. */
struct se_rd { unsigned t; int end; };
static int se_read(struct se *s, struct se_rd *d, const unsigned char *r) {
    int i = s->n - 1;                                   /* the last hit */
    if (i >= 0 && se_waits(&s->h[i]) && se_chances(&s->h[i], r)) { d->t += r[0]; return 0; }
    if (d->end) {
        s->bars = r[0] << 8 | r[1];
        return s->bars >= 1 && s->bars <= SE_BARS ? 1 : -1;
    }
    if (r[1] == SE_END) { d->end = 1; return 0; }
    if (r[1] < SE_REST && r[3] != SE_ODDS && d->t < 0x10000u) {
        i = se_add(s, d->t, 0, 0);
        if (i < 0) return -1;
        se_dec(&s->h[i], r);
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
