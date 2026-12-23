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
    CHECK(se_put(&s, 5, 48, 24, 0, 1) == 0);
    CHECK(s.n == 1 && s.h[0].t == 48 && s.h[0].len == 24 && se_pad(&s.h[0]) == 5 && s.h[0].v == 127);
    CHECK(se_put(&s, 5, 48, 24, 0, 3) == 0);    /* a ratchet replaces the plain hit */
    CHECK(s.n == 3 && s.h[0].t == 48 && s.h[1].t == 56 && s.h[2].t == 64 && s.h[2].len == 8);
    CHECK(se_put(&s, 5, 48, 24, 0, 1) == 0 && s.n == 1);
    CHECK(se_put(&s, 6, 72, 24, 7, 1) == 0);    /* swung: later in its step, shorter */
    CHECK(s.n == 2 && s.h[1].t == 79 && s.h[1].len == 17);
    se_tie(&s, 5, 48, 24, 144);                 /* to the end of the step at 120 */
    CHECK(s.h[0].len == 96 && s.h[1].len == 17);
    sorted(&s);
}

static void test_swing(void) {
    struct se s = pat(1);
    int k;
    for (k = 0; k < 16; k++) se_put(&s, 0, (unsigned)k * 24, 24, (k & 1) ? se_offset(50) : 0, 1);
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
    CHECK(se_put(&s, 0, 0, 24, 0, 1) == 0 && s.n == 6);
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
    CHECK(se_put(&s, SE_SLICE + a2, 24, 24, 0, 1) == 0 && se_put(&s, SE_SLICE + 119, 360, 24, 0, 1) == 0);
    CHECK(s.n == 8 && s.h[s.n - 1].t == 360);
    flen = 0;
    se_write(&s, put, 0);
    CHECK(file[16] == 24 && file[17] == 48 && file[18] == 0x4C && file[20] == 127 && file[21] == 64 && file[23] == 24);
    CHECK(file[flen - 24] == 24 && file[flen - 23] == 106 && file[flen - 22] == 0x4D);
    /* a ratchet and a tie; a plain note in the step gives way to the slices */
    se_add(&s, 30, a2, 24);
    CHECK(se_put(&s, SE_SLICE + a2, 24, 24, 0, 2) == 0 && se_count(&s, SE_SLICE + a2, 24, 48) == 2 && !se_count(&s, a2, 24, 48));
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
    test_div(); test_list(); test_steps(); test_swing(); test_file(); test_other_notes(); test_slices(); test_path();
    printf("%d checks, %d failed\n", checks, fails);
    return fails != 0;
}
