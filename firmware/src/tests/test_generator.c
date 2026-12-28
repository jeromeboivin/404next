/* The generator's models (generator/model.h) without the real files: small ones made here, their sums checked against plain
   ones; damaged files refused; chance and the curves. Against pythonic: test_generator_py.py, by hand. */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static int pauses;
#define GN_PAUSE() ((void)pauses++)
#include "generator/model.h"
#include "generator/tracks.h"
#include "drums/seq.h"

static int bad;
#define CHECK(c, ...) do { if (!(c)) { bad++; printf("FAILED line %d: ", __LINE__); printf(__VA_ARGS__); putchar('\n'); } } while (0)

/* ---- a file, as make_models.py writes them */
static unsigned char *file;
static u32 size;
static u32 seed = 1;

static void word(u32 at, u32 x) { int i; for (i = 0; i < 4; i++) file[at + i] = (unsigned char)(x >> (24 - 8 * i)); }
static u32 get(u32 at) { return (u32)file[at] << 24 | file[at + 1] << 16 | file[at + 2] << 8 | file[at + 3]; }
static void real(float f) { union { float f; u32 u; } v; v.f = f; word(size, v.u); size += 4; }
static float chance(void) { return (float)((double)gn_random(&seed) / 4294967296.0) * 2.0f - 1.0f; }
static void reals(int n, float around, float by) { while (n--) real(around + by * chance()); }
static void bytes(int n) { while (n--) file[size++] = (unsigned char)(gn_random(&seed) >> 24); }
static void matrix(int rows, int cols) {
    rows = (rows + 3) & ~3;
    reals(rows, 0.0015f, 0.0005f);
    reals(rows, 0.0f, 0.1f);
    bytes(rows * cols);
}
static void begin(u32 kind, const int *dim, int n) {
    int i;
    file = calloc(1, 400000);
    word(0, 0x47454E31u);
    word(4, kind);
    for (i = 0; i < n; i++) word(16 + 4 * i, (u32)dim[i]);
    size = 48;
}
static void sum(void) {
    u32 i, s = 0;
    word(8, size);
    word(12, 0);
    for (i = 0; i < size; i += 4) s += get(i);
    word(12, s);
}
static void drums_file(void) {
    static const int dim[2] = { 24, 2 };
    begin(1, dim, 2);
    matrix(24, 82), matrix(24, 24), matrix(24, 24), matrix(28, 24);
    sum();
}
static void patterns_file(void) {
    static const int dim[5] = { 16, 2, 2, 20, 12 };
    int i;
    begin(2, dim, 5);
    matrix(16, 48), matrix(16, 64), matrix(16, 16), reals(12 * 16, 0, 1);
    for (i = 0; i < 2; i++) {
        reals(16, 1, 0.1f), reals(16, 0, 0.1f), reals(16, 1, 0.1f), reals(16, 0, 0.1f);
        matrix(48, 16), matrix(16, 16), matrix(20, 16), matrix(16, 20);
    }
    reals(16, 1, 0.1f), reals(16, 0, 0.1f);
    matrix(384, 16), matrix(16, 16);
    reals(4, 0.001f, 0), reals(4, 100, 0), bytes(4 * 16);    /* chains: every one */
    matrix(12, 48), matrix(256, 12);
    reals(256, 0.001f, 0), reals(256, 0.8f, 0);
    bytes(256 * 260 / 2);
    for (i = 0; i < 12; i++) matrix(16, 240), matrix(16, 16);
    sum();
}
/* The file in a block of just its size, so that a read past it is caught; how gn_open took it. */
static void *copy;
static int opens(int patterns, void *m, u32 n) {
    free(copy);
    copy = malloc(n ? n : 1);
    memcpy(copy, file, n);
    return patterns ? gn_open_patterns(m, copy, n) : gn_open_drums(m, copy, n);
}

/* ---- the sums, the plain way */
static double weight(const struct gn_mat *m, int r, int c) { return m->w[(r & ~3) * m->cols + c * 4 + (r & 3)] * (double)m->scale[r]; }

static void test_files(int patterns) {
    union { struct gn_drums d; struct gn_patterns p; } m;
    u32 n = size, at;
    CHECK(opens(patterns, &m, n) == 0, "a good file is refused");
    CHECK(opens(!patterns, &m, n), "the other kind is taken");
    CHECK(opens(patterns, &m, 0) && opens(patterns, &m, 44) && opens(patterns, &m, n - 4), "a short file is taken");
    for (at = 0; at < n; at += n / 97) {
        file[at] ^= 0x10;
        CHECK(opens(patterns, &m, n), "damaged at %u and taken", at);
        file[at] ^= 0x10;
    }
    for (at = 0; at < (patterns ? 5u : 2u); at++) {          /* other dimensions with the right sum: too short or too long */
        static const u32 not[] = { 0, 1, 3, 8, 28, 1024, 1025, 0x7FFFFFFF, 0xFFFFFFFF };
        u32 was = get(16 + 4 * at), i;
        for (i = 0; i < sizeof not / sizeof *not; i++) {
            word(16 + 4 * at, not[i]);
            sum();
            if (!(patterns && at == 1 && (not[i] == 1 || not[i] == 8)))     /* so many heads would fit as well */
                CHECK(opens(patterns, &m, n), "dimension %u as %u is taken", at, not[i]);
        }
        word(16 + 4 * at, was);
        sum();
    }
}

static void test_drums(void) {
    struct gn_drums m;
    float z[GN_Z], *work;
    double x[82], h[24], y[24], worst = 0;
    unsigned short s[GN_NUMBERS];
    int i, r, c, b, k;
    CHECK(opens(0, &m, size) == 0, "drums");
    work = malloc(sizeof(float) * GN_DRUM_WORK(&m));
    for (k = 0; k < 40; k++) {
        gn_normals(z, GN_Z, 1.0f, &seed);
        gn_drum(&m, k % GN_TYPES, z, work, s);
        for (i = 0; i < 82; i++) x[i] = i < 64 ? z[i] : i - 64 == k % GN_TYPES;
        for (r = 0; r < 24; r++) { h[r] = m.in.bias[r]; for (c = 0; c < 82; c++) h[r] += weight(&m.in, r, c) * x[c]; h[r] = fmax(h[r], 0); }
        for (b = 0; b < 2; b++) {
            for (r = 0; r < 24; r++) { y[r] = m.block[b].bias[r]; for (c = 0; c < 24; c++) y[r] += weight(&m.block[b], r, c) * h[c]; }
            for (r = 0; r < 24; r++) h[r] += fmax(y[r], 0);
        }
        y[0] = m.out.bias[0];                                /* the first number is the pitch, as it is */
        for (c = 0; c < 24; c++) y[0] += weight(&m.out, 0, c) * h[c];
        worst = fmax(worst, fabs(s[1] / 65536.0 - 1 / (1 + exp(-y[0]))));
        CHECK(s[2] == 0 && (s[0] + 1) % 32768 <= 1 && (s[4] + 1) % 32768 <= 1, "sound %d", k);   /* 0, 32768 or 65535 */
    }
    CHECK(worst < 3e-5, "a drum is off by %g", worst);
    free(work);
}

/* A sound's numbers against pythonic's formulas (po32_codec.py), at the ends and between. */
static void test_sound(void) {
    static const float far[3] = { -30, 0, 30 };
    float out[28];
    unsigned short s[GN_NUMBERS];
    int k, mode;
    for (k = 0; k < 3; k++)
        for (mode = 0; mode < 3; mode++) {
            double u = k * 0.5, rate = exp(log(0.001) + (log(100000) - log(0.001)) * u), n, ms = 1.5 * exp(log(0.001) + log(1e7) * u);
            int i;
            for (i = 0; i < 28; i++) out[i] = i < 16 ? far[k] : (i - 16) % 3 == (i < 25 ? mode : 1);
            gn_sound(out, s);
            n = s[5] / 65536.0;
            if (mode == 0) CHECK(fabs(n - fmin(1, 1030 / (3 * rate + 1000))) < 3e-5, "decay rate %g: %g", rate, n);
            else {
                double top = mode == 1 ? 2000 : 20000, back = top * n * pow(10, (mode == 1 ? 3.5 : 4) * (n - 1));
                CHECK(rate >= top ? s[5] == 65535 : fabs(back - rate) <= 0.01 * rate + 0.01, "rate %g gives %g", rate, back);
            }
            n = s[11] / 65536.0;
            CHECK(ms >= 10000 ? s[11] == 65535 : fabs(n * pow(10, (12 * n - 7) / 5) * 1000 - ms) <= 0.002 * ms + 0.001, "attack %g ms: %g", ms, n);
            CHECK(s[0] == (mode == 2 ? 65535 : mode * 32768) && s[10] == 32768, "choices");
            CHECK(s[6] == (k == 0 ? 0 : k == 1 ? 32768 : 65535), "amount %d", s[6]);
            CHECK(s[13] == (k == 0 ? 65535 : k == 1 ? 32768 : 0) && s[16] == (k == 2 ? 65535 : k * 32768), "mix, gain");
        }
}

static void test_patterns(void) {
    struct gn_patterns m;
    struct gn_set set, again;
    struct gn_job j;
    float e[GN_LATENT], was[GN_LATENT], normal[GN_LATENT], cond[GN_COND], *work;
    unsigned short sounds[8][GN_NUMBERS];
    const unsigned short *s[8];
    int i, k, r, c, steps = 0;
    double worst = 0;
    CHECK(opens(1, &m, size) == 0, "patterns");
    for (i = 0; i < 8; i++) for (k = 0; k < GN_NUMBERS; k++) s[i] = sounds[i], sounds[i][k] = (unsigned short)gn_random(&seed);
    gn_kit(s, 120.0f, 0.25f, cond);
    CHECK(fabs(cond[7] - (1 - sounds[1][13] / 65536.0)) < 1e-6 && cond[40] == 0.25f && cond[41] == 0.25f && cond[45] == 1.0f, "kit");

    gn_normals(normal, GN_LATENT, 1.0f, &seed);              /* the triangle, and a slot from the other 11 */
    gn_spread(&m, normal, e);
    for (r = 0; r < GN_LATENT; r++) {
        double v = normal[r] * (double)m.spread.bias[r];
        const signed char *w = m.spread.w + 8 * (r / 4) * (r / 4 + 1);
        for (c = 0; c < (r & ~3) + 4; c++) v += w[c * 4 + (r & 3)] * (double)m.spread.scale[r] * normal[c];
        worst = fmax(worst, fabs(v - e[r]));
    }
    CHECK(worst < 1e-4, "the latents are off by %g", worst);
    memcpy(was, e, sizeof e);
    work = malloc(sizeof(float) * GN_LATENT);
    gn_respread(&m, 5, normal, e, work);
    free(work);
    for (r = 0, worst = 0; r < GN_SLOT; r++) {
        double v = m.redo[5].from.bias[r] + (double)m.redo[5].spread.bias[r];
        for (c = 0; c < 240; c++) v += weight(&m.redo[5].from, r, c) * was[c < 144 ? c : c + 16];
        for (c = 0; c < 16; c++) v += weight(&m.redo[5].spread, r, c) * normal[c];
        worst = fmax(worst, fabs(v - e[144 + r]));
    }
    CHECK(worst < 1e-4, "a slot's latents are off by %g", worst);
    CHECK(!memcmp(was, e, 144 * 4) && !memcmp(was + 160, e + 160, 96 * 4), "the other slots moved");

    work = malloc(sizeof(float) * gn_work(&m));              /* just its size, for the address checks */
    memset(&set, 0xEE, sizeof set);
    gn_begin(&j, &m, cond, e, work, &set);
    do steps++; while (gn_step(&j));
    CHECK(steps == 4, "%d steps", steps);
    for (i = 0; i < GN_SLOTS; i++) {
        CHECK(set.length[i] >= 1 && set.length[i] <= 16, "length %d", set.length[i]);
        for (k = 0; k < GN_PARTS; k++)
            for (c = set.length[i]; c < GN_STEPS; c++) CHECK(!set.p[i][k][c][0] && !set.p[i][k][c][2], "a hit past the end");
    }
    CHECK(set.chain == 0x7FF, "chains %x: the last slot has none", set.chain);
    memset(work, 0x55, sizeof(float) * gn_work(&m));         /* nothing is left over from one set to the next */
    memset(&again, 0, sizeof again);
    gn_begin(&j, &m, cond, e, work, &again);
    while (gn_step(&j)) ;
    CHECK(!memcmp(&set, &again, sizeof set), "the same latents give another set");
    free(work);
}

static void test_chance(void) {
    enum { N = 1 << 18 };
    static float x[N];
    double mean = 0, var = 0, far = 0;
    int i;
    gn_normals(x, N, 0.5f, &seed);
    for (i = 0; i < N; i++) mean += x[i], var += x[i] * x[i], far += fabs(x[i]) > 1;
    CHECK(fabs(mean / N) < 0.004 && fabs(sqrt(var / N) - 0.5) < 0.003 && fabs(far / N - 0.0455) < 0.003, "chance: %g %g %g", mean / N,
          sqrt(var / N), far / N);
}

/* A set on the drums' 4 tracks. */
static void test_tracks(void) {
    static struct gn_set set;
    struct dr_pattern p, q;
    unsigned char chain[GN_SLOTS];
    int i, s, accents = 0, fills = 0, more;
    for (i = 0; i < GN_SLOTS; i++) set.length[i] = 16;
#define P(slot, part, step) set.p[slot][part][step]
    P(3, 0, 0)[0] = 200; P(3, 5, 0)[0] = 255;                /* main kick and second snare: the kick wins, pad 1 */
    P(3, 5, 4)[0] = 128; P(3, 5, 4)[1] = 255;                /* the second snare alone, accented: pad 5 */
    P(3, 5, 5)[0] = 127;                                     /* under one half */
    P(3, 7, 2)[0] = 130; P(3, 7, 2)[2] = 255;                /* open hat, a fill: pad 7 */
    P(3, 2, 15)[0] = 129;                                    /* percussion: pad 8 */
    gt_pattern(&set, 3, 128, 1, &p);
    CHECK(p.lane[0].trig[0] == 0x01 && p.lane[0].trig[4] == 0x91 && !p.lane[0].trig[5], "track 1: %02x %02x", p.lane[0].trig[0], p.lane[0].trig[4]);
    CHECK((p.lane[2].trig[2] & 0x7F) == 0x14 && p.lane[3].trig[15] == 0x11 && p.accent[0] == 0x10 && !p.accent[1], "tracks 3 and 4");
    for (i = s = 0; i < 64; i++) s += p.lane[i & 3].trig[i >> 2] != 0;
    CHECK(s == 4, "%d hits", s);
    gt_pattern(&set, 3, 127, 1, &p);
    CHECK(p.lane[0].trig[5] == 0x11, "density");
    set.length[3] = 6;                                       /* starts again: steps 1, 7 and 13 */
    gt_pattern(&set, 3, 128, 1, &p);
    CHECK(p.lane[0].trig[0] && p.lane[0].trig[6] && p.lane[0].trig[12] && p.lane[0].trig[10] && !p.lane[3].trig[15], "a short one");
    for (i = 0; i < 16; i++) for (s = 0; s < 8; s++) P(7, s, i)[0] = (unsigned char)(i * 16), P(7, s, i)[1] = 64, P(7, s, i)[2] = 32;
    for (i = 0; i < 400; i++) {
        gt_pattern(&set, 7, 128, (u32)i * 77, &p);
        gt_pattern(&set, 7, 40, (u32)i * 77, &q);
        for (s = more = 0; s < 64; s++) {
            int a = p.lane[s & 3].trig[s >> 2], b = q.lane[s & 3].trig[s >> 2];
            accents += a >> 7, fills += (a & 15) == 4, more += !a && b;
            CHECK(!a || a == b, "density changed a hit");
        }
        CHECK(more == 5 * 4, "density: %d more", more);
    }
    CHECK(abs(accents - 3200) < 250 && abs(fills - 1600) < 200, "%d accents, %d fills of 12800", accents, fills);
    set.chain = 0x006 | 0x400;                               /* 2-3-4, 11-12 */
    CHECK(gt_chain(&set, 0, chain) == 1 && chain[0] == 0, "alone");
    CHECK(gt_chain(&set, 2, chain) == 3 && chain[0] == 2 && chain[1] == 3 && chain[2] == 1, "from the middle");
    CHECK(gt_chain(&set, 11, chain) == 2 && chain[0] == 11 && chain[1] == 10, "the last");
}

/* The knobs: each type once, those the keys begin with among them; the density, from few hits to many. */
static void test_knobs(void) {
    unsigned seen = 0;
    int i, k;
    for (i = 0; i < GT_TYPES; i++) { CHECK(gt_order[i] < GN_TYPES - 1 && !(seen >> gt_order[i] & 1), "type %d", i); seen |= 1u << gt_order[i]; }
    for (k = 0; k < DR_SOUNDS; k++) CHECK(seen >> gt_type[k] & 1, "key %d's type", k + 1);
    CHECK(gt_least(0) == 250 && gt_least(50) == 128 && gt_least(100) == 17, "density: %d %d %d", gt_least(0), gt_least(50), gt_least(100));
    for (i = 1; i <= 100; i++) CHECK(gt_least(i) <= gt_least(i - 1), "density %d", i);
}

/* A new sound is heard on its plain hits, however far the model puts them under the accents. */
static void test_plain(void) {
    static struct dr_bank b;
    static struct de e;
    static const unsigned short sound[DV_N] = { 32768, 14000, 0, 23000, 0, 52000, 50000, 0, 26000, 31000, 65535, 2000, 39000, 13000, 0,
                                                37000, 32768, 52000, 65535, 65535, 65535 };
    float loud[2][2], buf[32];
    int limited, vel, i, k;
    for (limited = 0; limited < 2; limited++)
        for (vel = 0; vel < 2; vel++) {
            float top = 0;
            memset(&b, 0, sizeof b);
            memcpy(b.sound[7].side[0], sound, sizeof sound);
            if (limited) gt_plain(b.sound[7].side[0]);
            memcpy(b.sound[7].side[1], b.sound[7].side[0], sizeof sound);
            b.knob[7][0] = 128;
            b.level = 114; b.bpm = 120;
            de_init(&e, &b);
            de_sound(&e, 7, vel ? 127 : 64, 0, 0);
            de_hit(&e, &e.lane[3]);
            for (i = 0; i < 22050; i += 32) {
                memset(buf, 0, sizeof buf);
                de_render(&e, buf, 8, 8000.0f, -1);
                for (k = 0; k < 32; k++) if (fabsf(buf[k]) > top) top = fabsf(buf[k]);
            }
            loud[limited][vel] = top;
        }
    CHECK(loud[0][0] < 1 && loud[0][1] > 500, "as the model made it: %f, %f", loud[0][0], loud[0][1]);
    CHECK(loud[1][1] == loud[0][1], "the accent changed: %f, %f", loud[0][1], loud[1][1]);
    CHECK(loud[1][0] > 0.08f * loud[1][1], "a plain hit at %f, the accent at %f", loud[1][0], loud[1][1]);
}

int main(void) {
    drums_file();
    test_files(0);
    test_drums();
    free(file);
    patterns_file();
    test_files(1);
    test_patterns();
    free(file);
    free(copy);
    test_sound();
    test_chance();
    test_tracks();
    test_plain();
    test_knobs();
    CHECK(pauses > 1000, "pauses");
    if (bad) { printf("%d FAILED\n", bad); return 1; }
    printf("generator: files, drums, patterns, one slot redone, chance: ok\n");
    return 0;
}
