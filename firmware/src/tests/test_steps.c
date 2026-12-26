/* Host test: step entry's pattern (steps/steps.h): the hit list, the step gestures, swing, and the pattern file
   written and read back, checked against the format as the pads crate's codec writes it. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "steps/steps.h"

static int fails, checks;
#define CHECK(c) do { checks++; if (!(c)) { fails++; printf("FAIL %s:%d: %s\n", __FILE__, __LINE__, #c); } } while (0)

static struct se_hit buf[64];
static struct se pat(int bars) { struct se s = { buf, 0, 64, bars }; return s; }

static unsigned char file[4096];
static int flen;
static void put(const unsigned char *r, void *c) { (void)c; memcpy(file + flen, r, 8); flen += 8; }

static void sorted(const struct se *s) {
    int i;
    for (i = 1; i < s->n; i++) CHECK(s->h[i - 1].t <= s->h[i].t);
}

static void test_div(void) {
    unsigned a, b;
    for (a = 0; a < 2000; a += 7) for (b = 1; b < 50; b++) CHECK(se_div(a, b) == a / b);
    CHECK(se_div(0xFFFFFFFFu, 3) == 0xFFFFFFFFu / 3);
    CHECK(se_offset(50) == 0 && se_offset(75) == 12 && se_offset(66) == 7);
}

static void test_list(void) {
    struct se s = pat(1);
    CHECK(se_add(&s, 96, 0, 24) == 0);
    CHECK(se_add(&s, 0, 1, 24) == 0);
    CHECK(se_add(&s, 96, 2, 24) == 2);          /* after the hit already at 96 */
    CHECK(s.n == 3 && se_pad(&s.h[0]) == 1 && se_pad(&s.h[1]) == 0 && se_pad(&s.h[2]) == 2);
    CHECK(se_count(&s, -1, 96, 120) == 2 && se_count(&s, 0, 96, 120) == 1 && se_count(&s, 0, 0, 96) == 0);
    se_clear(&s, 0, 96, 120);
    CHECK(s.n == 2 && se_count(&s, 0, 0, 384) == 0);
    se_clear(&s, -1, 0, 384);
    CHECK(s.n == 0);
    s.max = 1;
    CHECK(se_add(&s, 0, 0, 24) == 0 && se_add(&s, 10, 0, 24) == -1);
}

static void test_steps(void) {
    struct se s = pat(1);
    CHECK(se_put(&s, 5, 48, 24, 0, 0, 100, 100) == 0);
    CHECK(s.n == 1 && s.h[0].t == 48 && s.h[0].len == 24 && se_pad(&s.h[0]) == 5 && s.h[0].v == 127);
    CHECK(se_put(&s, 5, 48, 24, 0, 2, 100, 100) == 0);    /* a ratchet replaces the plain hit */
    CHECK(s.n == 3 && s.h[0].t == 48 && s.h[1].t == 56 && s.h[2].t == 64 && s.h[2].len == 8);
    CHECK(se_put(&s, 5, 48, 24, 0, 0, 100, 100) == 0 && s.n == 1);
    CHECK(se_put(&s, 6, 72, 24, 7, 0, 100, 100) == 0);    /* swung: later in its step, shorter */
    CHECK(s.n == 2 && s.h[1].t == 79 && s.h[1].len == 17);
    se_tie(&s, 5, 48, 24, 144);                 /* to the end of the step at 120 */
    CHECK(s.h[0].len == 96 && s.h[1].len == 17);
    sorted(&s);
}

static void test_swing(void) {
    struct se s = pat(1);
    int k;
    for (k = 0; k < 16; k++) se_put(&s, 0, (unsigned)k * 24, 24, (k & 1) ? se_offset(50) : 0, 0, 100, 100);
    se_add(&s, 30, 1, 24);                      /* off the grid: stays */
    se_swing(&s, 50, 75);
    sorted(&s);
    CHECK(se_count(&s, 0, 36, 37) == 1 && se_count(&s, 0, 24, 36) == 0 && se_count(&s, 1, 30, 31) == 1);
    CHECK(se_count(&s, 0, 372, 373) == 1);
    se_swing(&s, 75, 60);
    CHECK(se_count(&s, 0, 24 + se_offset(60), 25 + se_offset(60)) == 1 && se_count(&s, 0, 36, 37) == 0);
    sorted(&s);
}

static void test_file(void) {
    struct se s = pat(2), r = pat(0);
    struct se_rd d = { 0, 0 };
    int i, res = 0;
    se_add(&s, 0, 0, 24);                       /* A1 */
    se_add(&s, 96, 1, 17);                      /* A2 */
    se_add(&s, 300, 60, 24);                    /* F1 */
    se_add(&s, 700, 119, 400);                  /* J12 */
    s.h[1].v = 100;
    se_add(&s, 800, 2, 24);                     /* past the end of a 2-bar pattern: */
    s.bars = 2;
    flen = 0;
    se_write(&s, put, 0);
    /* 0: A1, 96 to the next; A2 at 96 with 204 to F1 at 300; F1 400 to J12: 255 then a rest of 145; J12 68 to the end */
    CHECK(file[0] == 96 && file[1] == 47 && file[2] == 0x40 && file[4] == 127 && file[5] == 64 && file[7] == 24);
    CHECK(file[8] == 204 && file[9] == 48 && file[12] == 100 && file[15] == 17);
    CHECK(file[16] == 255 && file[17] == 47 && file[18] == 0x41);
    CHECK(file[24] == 145 && file[25] == 0x80);
    CHECK(file[32] == 68 && file[33] == 106 && file[34] == 0x41 && file[38] == 1 && file[39] == 144);
    CHECK(file[41] == 0x8C && file[48] == 0 && file[49] == 2 && flen == 56);
    for (i = 0; i < flen && res == 0; i += 8) res = se_read(&r, &d, file + i);
    CHECK(res == 1 && i == flen && r.bars == 2 && r.n == 4);
    for (i = 0; i < 4; i++) CHECK(r.h[i].t == s.h[i].t && se_pad(&r.h[i]) == se_pad(&s.h[i]) && r.h[i].len == s.h[i].len && r.h[i].v == s.h[i].v);
    /* an empty pattern of 3 bars: rests of 255 up to 1152 ticks */
    s.n = 0; s.bars = 3; flen = 0;
    se_write(&s, put, 0);
    CHECK(flen == 8 * 7 && file[0] == 255 && file[32] == 132 && file[41] == 0x8C && file[49] == 3);
    r = pat(0); d.t = 0; d.end = 0;
    for (i = 0, res = 0; i < flen && res == 0; i += 8) res = se_read(&r, &d, file + i);
    CHECK(res == 1 && r.n == 0 && r.bars == 3);
    /* a length of 0 is refused */
    r = pat(0); d.t = 0; d.end = 0;
    file[48] = file[49] = 0;
    for (i = 0, res = 0; i < flen && res == 0; i += 8) res = se_read(&r, &d, file + i);
    CHECK(res == -1);
}

/* The pads that are slices now, for se_first. */
static int no_slice(int pad) { (void)pad; return 0; }
static int slice_a2(int pad) { return pad == 1; }

/* Notes that name no pad as 1.07 does: chromatic notes (channels 2 to 11), which step entry can't edit, and chop slices
   (12, 13) of pads that are none now. It must not lose them. */
static void test_other_notes(void) {
    static const unsigned char in[][8] = {
        { 24, 64, 0x42, 0, 90, 64, 0, 24 },         /* bank A's chromatic note, from the pads, first in the pattern */
        { 24, 47, 0x40, 0, 100, 64, 0, 24 },        /* A1 */
        { 0, 48, 0x4C, 0, 80, 64, 1, 4 },           /* A2 as a slice, with another note at the same tick */
        { 200, 127, 0x8B, 0, 1, 33, 0, 24 },        /* bank J's chromatic note, by MIDI (bit 7) */
        { 136, 20, 0x40, 0, 70, 64, 0, 24 },        /* a pad's channel, a note below the pads */
        { 0, SE_END, 0, 0, 0, 0, 0, 0 },
        { 0, 1, 0, 0, 0, 0, 0, 0 },
    };
    struct se s = pat(0);
    struct se_rd d = { 0, 0 };
    int i, res = 0;
    for (i = 0; i < 7 && !res; i++) res = se_read(&s, &d, in[i]);
    CHECK(res == 1 && s.n == 5 && s.bars == 1);
    CHECK(se_first(&s, no_slice) == 0);             /* the first pad, not the note before it */
    flen = 0;
    se_write(&s, put, 0);
    CHECK(flen == 7 * 8 && !memcmp(file, in, sizeof in));       /* unchanged: written back as it was */
    /* they belong to no sample, and show among all of them */
    CHECK(se_count(&s, 0, 0, 384) == 1 && se_count(&s, 1, 0, 384) == 0 && se_count(&s, -1, 0, 24) == 1);
    /* editing a sample's steps leaves them alone, also in the same step */
    CHECK(se_put(&s, 0, 0, 24, 0, 0, 100, 100) == 0 && s.n == 6);
    se_tie(&s, 0, 0, 24, 96);
    se_clear(&s, 0, 0, 384);
    CHECK(s.n == 4 && se_first(&s, no_slice) == -1);
    flen = 0;
    se_write(&s, put, 0);
    CHECK(file[0] == 48 && !memcmp(file + 1, in[0] + 1, 7) && !memcmp(file + 8, in[2], 4 * 8));
    /* clearing every sample clears them too */
    se_clear(&s, -1, 0, 48);
    CHECK(s.n == 3);
    se_clear(&s, -1, 0, 384);
    CHECK(s.n == 0);
}

static void test_motifs(void) {
    static const char *const want[SE_MOTIFS] = {
        "o---", "o-o-", "ooo", "oooo", "oo--", "o--o", "ooo-", "oo-o", "o-oo", "-o--", "--o-", "---o", "-oo-", "-o-o",
        "--oo", "-ooo", "o--", "oo-", "o-o", "-o-", "--o", "-oo" };
    static const unsigned step[] = { 24, 12, 32, 16 };
    struct se s;
    unsigned char d[3], e[SE_MOTIFS][3];
    int m, g, k, n, off, a, b;
    for (m = 0; m < SE_MOTIFS; m++) {
        for (g = 0; g < 4; g++) for (off = 0; off <= (g ? 0 : 12); off++) for (a = 100; a >= 0; a -= 50) for (b = 100; b >= 0; b -= 50) {
            int sound, ratchet, i = 0, plain = 0;
            s = pat(1);
            CHECK(se_put(&s, 3, 96, step[g], off, m, a, b) == 0);
            sorted(&s);
            CHECK(se_motif(&s, 3, 96, step[g], off) == m);         /* read back as it was put */
            se_odds(&s, 3, 96, step[g], &sound, &ratchet);
            CHECK(sound == a && ratchet == (m ? b : 100));
            for (n = (int)strlen(want[m]), k = 0; k < n; k++) if (want[m][k] == 'o') i++;
            for (k = 0; k < s.n; k++) plain += se_instead(s.h[k].x);
            CHECK(plain == (m && b < 100) && s.n == i + plain);
            for (k = 0; k < s.n; k++) CHECK(s.h[k].t >= 96 && s.h[k].t + s.h[k].len <= 96 + step[g]);
            for (k = 0; k < s.n; k++) CHECK((k == 0 && (a < 100 || ratchet < 100)) == se_leads(s.h[k].x));
        }
        se_draw(m, d);
        n = (int)strlen(want[m]);
        for (k = 0; k < 3; k++) CHECK((d[k] & 0x23) == (want[m][k] == 'o' ? 0x23 : 0) && (d[k] & 0x40));
        CHECK((d[0] & 0x14) == (n == 4 && want[m][3] == 'o' ? 0x14 : 0) && (d[0] >> 3 & 1) == (n == 4));
        memcpy(e[m], d, 3);
        for (k = 0; k < m; k++) CHECK(memcmp(e[k], d, 3));       /* each its own */
    }
    s = pat(1);
    se_put(&s, 0, 0, 24, 0, 3, 100, 100);
    CHECK(s.n == 4 && s.h[1].t == 6 && s.h[3].t == 18 && s.h[3].len == 6);
    se_put(&s, 0, 0, 24, 0, 2, 100, 100);
    CHECK(s.n == 3 && s.h[1].t == 8 && s.h[2].t == 16 && s.h[2].len == 8);
    se_add(&s, 100, 0, 24);                     /* recorded off the grid: no motif, and its probability still goes */
    CHECK(se_motif(&s, 0, 96, 24, 0) == -1 && se_motif(&s, 0, 192, 24, 0) == -1);
    CHECK(se_setodds(&s, 0, 96, 24, 0, 30, 40) == 0 && s.n == 4 && s.h[3].x == 31 && s.h[3].rv == SE_NORATCH);
    CHECK(se_setodds(&s, 0, 96, 24, 0, 100, 40) == 0 && s.h[3].x == 0 && s.h[3].rv == 64 && s.h[3].t == 100);
    /* a full list keeps the ratchet, without the plain hit */
    s = pat(1); s.max = 4;
    CHECK(se_put(&s, 0, 0, 24, 0, 3, 100, 50) == -1 && s.n == 4 && se_motif(&s, 0, 0, 24, 0) == 3);
    /* a ratchet stays where it is when the swing changes, plain hits move */
    s = pat(1);
    se_put(&s, 0, 24, 24, 0, 3, 50, 50); se_put(&s, 1, 24, 24, 0, 0, 50, 100);
    se_swing(&s, 50, 63); sorted(&s);
    CHECK(se_motif(&s, 0, 24, 24, 6) == 3 && se_motif(&s, 1, 24, 24, 6) == 0 && se_count(&s, 1, 30, 31) == 1);
    /* half of it cleared on a finer grid: what is left keeps the step's odds */
    se_clear(&s, 0, 24, 36);
    CHECK(se_count(&s, 0, 24, 48) == 2 && se_leads(s.h[se_at(&s, 36)].x) && (s.h[se_at(&s, 36)].x & 127) == 51 && s.h[se_at(&s, 36)].rv == 50);
}

/* What plays, over many passes: the hits of a step together, a ratchet or the plain hit, as often as asked. */
static void test_volume(void) {
    struct se_hit h[16];
    struct se s = { h, 0, 16, 1 };
    int i, j, v;
    CHECK(se_vol(&s, 0, 0, 24) == 0 && se_level(0) == 0);
    for (i = 0; i < 4; i++) CHECK(se_level(se_levels[i]) == i);
    for (v = 1; v < 128; v++) {                                    /* the nearest level, and never none */
        i = se_level(v);
        CHECK(i >= 1);
        for (j = 1; j < 4; j++) CHECK(abs(v - se_levels[i]) <= abs(v - se_levels[j]));
    }
    se_put(&s, 0, 24, 24, 0, 0, 100, 100); se_put(&s, 1, 24, 24, 0, 0, 100, 100);
    CHECK(se_vol(&s, 0, 24, 24) == 127);
    se_setvol(&s, 0, 24, 24, 50);
    CHECK(se_vol(&s, 0, 24, 24) == 50 && se_vol(&s, 1, 24, 24) == 127 && se_vol(&s, -1, 24, 24) == 127 && !se_vol(&s, 0, 0, 24));
    CHECK(se_put(&s, 0, 24, 24, 0, 3, 40, 60) == 0 && s.n == 6);   /* a ratchet, its plain hit and odds: as loud */
    for (i = 0; i < s.n; i++) CHECK(s.h[i].v == (s.h[i].note == SE_NOTE ? 50 : 127));
    CHECK(se_setodds(&s, 0, 24, 24, 0, 100, 100) == 0 && se_put(&s, 0, 24, 24, 0, 0, 100, 100) == 0);
    CHECK(s.n == 2 && se_vol(&s, 0, 24, 24) == 50);
    se_clear(&s, 0, 24, 48);
    CHECK(se_put(&s, 0, 24, 24, 0, 0, 100, 100) == 0 && se_vol(&s, 0, 24, 24) == 127);   /* a new step: full */
    s.h[0].v = 20; s.h[1].v = 90;                                  /* as recorded: the loudest hit's */
    s.h[1].note = s.h[0].note;
    CHECK(se_vol(&s, 0, 24, 24) == 90 || se_vol(&s, 1, 24, 24) == 90);
}

static void test_odds(void) {
    static const int sound[] = { 0, 25, 50, 100 }, ratchet[] = { 0, 30, 100 };
    unsigned rnd = 1;
    int i, j, k, m, pass;
    for (m = 0; m < SE_MOTIFS; m++) for (i = 0; i < 4; i++) for (j = 0; j < 3; j++) {
        struct se s = pat(1);
        unsigned char d = 3;
        int silent = 0, plain = 0, full = 0, n = 0;
        se_put(&s, 0, 0, 24, 0, m, sound[i], ratchet[j]);
        for (k = 0; k < s.n; k++) n += !se_instead(s.h[k].x);
        for (pass = 0; pass < 4000; pass++) {
            int hits = 0, in = 0;
            for (k = 0; k < s.n; k++) {
                int a = se_d100(&rnd), b = se_d100(&rnd);
                CHECK(a >= 0 && a < 100 && b >= 0 && b < 100);
                if (!se_plays(&d, s.h[k].x, s.h[k].rv, a, b)) continue;
                hits++; in += se_instead(s.h[k].x);
            }
            if (!hits) silent++; else if (in) { plain++; CHECK(hits == 1); } else { full++; CHECK(hits == n); }
        }
        CHECK(abs(silent - 40 * (100 - sound[i])) < 200);
        CHECK(abs(full - (m ? 4000 * sound[i] / 100 * ratchet[j] / 100 : 40 * sound[i])) < 200);
        if (sound[i] == 0) CHECK(silent == 4000);
        if (sound[i] == 100) CHECK(silent == 0);
        if (m && ratchet[j] == 0) CHECK(full == 0);
        if (ratchet[j] == 100) CHECK(plain == 0);
    }
}

/* The odds in the file: 1.07's own records are as before, and what isn't ours is read as 0. */
static void test_odds_file(void) {
    struct se s = pat(1), r;
    static struct se_hit other[64];
    struct se_rd d = { 0, 0 };
    int i, res = 0;
    se_put(&s, 0, 0, 24, 0, 0, 100, 100);
    se_put(&s, 0, 24, 24, 0, 9, 40, 70);        /* .o..: the plain hit leads */
    se_put(&s, 0, 48, 24, 0, 0, 0, 100);
    flen = 0;
    se_write(&s, put, 0);
    CHECK(file[3] == 0 && file[5] == 64);
    CHECK(file[11] == (41 | 128) && file[13] == 70 && file[19] == SE_WITH && file[21] == 64 && file[27] == 1 && file[29] == 127);
    r.h = other; r.n = 0; r.max = 64; r.bars = 0;
    for (i = 0; i < flen && !res; i += 8) res = se_read(&r, &d, file + i);
    CHECK(res == 1 && r.n == s.n);
    for (i = 0; i < r.n; i++) CHECK(r.h[i].x == s.h[i].x && r.h[i].rv == s.h[i].rv && r.h[i].t == s.h[i].t);
    r.n = 0; d.t = 0; d.end = 0; file[3] = 200 + 40;
    se_read(&r, &d, file);
    CHECK(r.n == 1 && r.h[0].x == 0);
}

/* A pad that is a slice (SE_SLICE + the pad): its slices and its plain notes are its steps, those entered are slices. */
static void test_slices(void) {
    static const unsigned char in[][8] = {
        { 0, 48, 0x8C, 0, 80, 9, 1, 4 },            /* A2 as a slice, by MIDI (bit 7) */
        { 24, 50, 0x4C, 0, 81, 64, 0, 24 },         /* A4 as a slice */
        { 24, 48, 0xC0, 0, 82, 7, 0, 24 },          /* A2, plain, by MIDI */
        { 48, 48, 0x4D, 0, 83, 64, 0, 24 },         /* F2 as a slice */
        { 24, 48, 0x42, 0, 84, 64, 0, 24 },         /* a chromatic note with A2's number */
        { 24, 107, 0x4C, 0, 85, 64, 0, 24 },        /* a slice's channel, a note above the pads */
        { 240, 48, 0x4C, 0, 0, 64, 0, 24 },         /* A2 as a slice, with a velocity of 0 */
        { 0, SE_END, 0, 0, 0, 0, 0, 0 },
        { 0, 1, 0, 0, 0, 0, 0, 0 },
    };
    const int a2 = 1, a4 = 3, f2 = 61, n = sizeof in / 8;
    struct se s = pat(0);
    struct se_rd d = { 0, 0 };
    int i, res = 0;
    for (i = 0; i < n && !res; i++) res = se_read(&s, &d, in[i]);
    CHECK(res == 1 && s.n == n - 2);
    flen = 0;
    se_write(&s, put, 0);
    CHECK(flen == n * 8 && !memcmp(file, in, sizeof in));       /* unchanged: written back as it was */
    /* the first note: a slice's pad while it is one, else the first note of a pad */
    CHECK(se_first(&s, slice_a2) == a2 && se_first(&s, no_slice) == a2);
    se_del(&s, 2);                                  /* (without A2's plain note) */
    CHECK(se_first(&s, slice_a2) == a2 && se_first(&s, no_slice) == -1);
    s = pat(0); d.t = 0; d.end = 0;
    for (i = 0; i < n; i++) se_read(&s, &d, in[i]);
    /* what is on A2 when it is a slice, and when it isn't; each pad its own */
    CHECK(se_count(&s, SE_SLICE + a2, 0, 384) == 3 && se_count(&s, a2, 0, 384) == 1);
    CHECK(se_count(&s, SE_SLICE + a4, 0, 384) == 1 && se_count(&s, a4, 0, 384) == 0);
    CHECK(se_count(&s, SE_SLICE + f2, 0, 384) == 1 && se_count(&s, f2, 0, 384) == 0);
    CHECK(se_count(&s, -1, 0, 384) == 7);
    /* as no slice: its plain note goes, its slices stay */
    se_clear(&s, a2, 0, 384);
    CHECK(s.n == 6 && se_count(&s, SE_SLICE + a2, 0, 384) == 2);
    /* as a slice: a step entered is a slice, on banks A-E and F-J */
    CHECK(se_put(&s, SE_SLICE + a2, 24, 24, 0, 0, 100, 100) == 0 && se_put(&s, SE_SLICE + 119, 360, 24, 0, 0, 100, 100) == 0);
    CHECK(s.n == 8 && s.h[s.n - 1].t == 360);
    flen = 0;
    se_write(&s, put, 0);
    CHECK(file[16] == 24 && file[17] == 48 && file[18] == 0x4C && file[20] == 127 && file[21] == 64 && file[23] == 24);
    CHECK(file[flen - 24] == 24 && file[flen - 23] == 106 && file[flen - 22] == 0x4D);
    /* a ratchet and a tie; a plain note in the step gives way to the slices */
    se_add(&s, 30, a2, 24);
    CHECK(se_put(&s, SE_SLICE + a2, 24, 24, 0, 1, 100, 100) == 0 && se_count(&s, SE_SLICE + a2, 24, 48) == 2 && !se_count(&s, a2, 24, 48));
    se_tie(&s, SE_SLICE + a2, 24, 24, 96);
    i = se_at(&s, 24);
    while (se_pad(&s.h[i]) != SE_SLICE + a2) i++;
    CHECK(s.h[i].t == 24 && s.h[i].len == 72);
    /* a tie from a step with its plain note holds that note, as it is */
    se_add(&s, 200, a2, 24);
    se_tie(&s, SE_SLICE + a2, 192, 24, 240);
    CHECK(se_pad(&s.h[se_at(&s, 200)]) == a2 && s.h[se_at(&s, 200)].len == 40);
    /* cleared as a slice: both kinds, nothing else */
    se_clear(&s, SE_SLICE + a2, 0, 384);
    CHECK(se_count(&s, SE_SLICE + a2, 0, 384) == 0 && s.n == 5);
    sorted(&s);
}

static void test_path(void) {
    char p[40];
    se_path(p, 0);   CHECK(!strcmp(p, "/ROLAND/SP-404SX/PTN/PTN00001.BIN"));
    se_path(p, 48);  CHECK(!strcmp(p, "/ROLAND/SP-404SX/PTN/PTN00049.BIN"));
    se_path(p, 119); CHECK(!strcmp(p, "/ROLAND/SP-404SX/PTN/PTN00120.BIN"));
}

int main(void) {
    test_div(); test_list(); test_steps(); test_swing(); test_file(); test_other_notes(); test_slices(); test_motifs(); test_volume(); test_odds(); test_odds_file(); test_path();
    printf("%d checks, %d failed\n", checks, fails);
    return fails != 0;
}
