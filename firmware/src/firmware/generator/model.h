/* 404Next generator: the two small models that make drum sounds, and sets of 12 patterns for 8 drums. They are trained
   to answer as pythonic's (its small_models/), and stored by src/tools/make_models.py, which describes the files.

   The SP-404's tasks may only use the FPU with interrupts off (generator.c): GN_PAUSE() lets them in, at least every
   2,500 cycles or so, where no float is in a register but those a call keeps. No large arrays on the stack: it is a
   task's.

   A file is used in place: gn_open_drums and gn_open_patterns check it once and point into it. Nothing here allocates,
   waits or keeps a state of its own. Compiled for the SP-404 (the SH-2A's FPU) and on the host (src/tests).

   A drum:     gn_normals for its 64 latents, gn_drum.
   A set:      gn_kit for the condition, gn_draw for the latents, gn_begin, gn_step until it returns 0.
   One slot:   gn_redraw on the same latents, then gn_begin and gn_step again: the other slots stay in its style.

   The latents of a set are kept as distances from the mean its kit gives, so they mean the same for another kit. */
#ifndef GENERATOR_MODEL_H
#define GENERATOR_MODEL_H
#include "../drums/dmath.h"

#ifndef GN_PAUSE
#define GN_PAUSE() ((void)0)
#endif

enum { GN_TYPES = 18, GN_Z = 64,                                             /* drums */
       GN_SLOTS = 12, GN_PARTS = 8, GN_STEPS = 16, GN_BANK = 64, GN_SLOT = 16, /* patterns */
       GN_LATENT = GN_BANK + GN_SLOTS * GN_SLOT, GN_COND = 48, GN_TOKENS = 2 + GN_SLOTS,
       GN_NUMBERS = 21, GN_MAXLAYERS = 8, GN_MAXWIDTH = 1024 };
enum { GN_BD = 1, GN_CH = 3, GN_CLAP = 4, GN_OH = 9, GN_PERC = 10, GN_SD = 12 };  /* pythonic's DRUM_TYPES, those we name */
enum { GN_HIT, GN_ACCENT, GN_FILL, GN_FEATURES };

struct gn_mat { const float *scale, *bias; const signed char *w; int rows, cols; };       /* rows: a multiple of four */
struct gn_drums { int hidden, blocks; struct gn_mat in, block[GN_MAXLAYERS], out; };
struct gn_layer { const float *n1, *n2; struct gn_mat qkv, o, a, b; };
struct gn_patterns {
    int d, heads, width, layers, ff, prior;      /* width: of a head */
    struct gn_mat cond, bank, z, grid, length, chain, prior1, prior2;
    const float *slot, *norm;
    struct gn_layer layer[GN_MAXLAYERS];
    struct gn_mat spread;                        /* a triangle; bias: its diagonal */
    struct { struct gn_mat from, spread; } redo[GN_SLOTS];
};

/* What a set is: probabilities as 0..255, 128 and more being one half and more; 0 past a pattern's length. */
struct gn_set {
    unsigned char p[GN_SLOTS][GN_PARTS][GN_STEPS][GN_FEATURES];
    unsigned char length[GN_SLOTS];              /* 1..16 */
    unsigned chain;                              /* bit n: slot n goes on to slot n + 1 */
};

/* ---------------------------------------------------------------- the files */

struct gn_read { unsigned char *p; u32 left; int bad; };

static const void *gn_take(struct gn_read *r, u32 n) {
    void *p = r->p;
    if (n > r->left) { r->bad = 1; return 0; }
    r->p += n;
    r->left -= n;
    return p;
}
static const float *gn_floats(struct gn_read *r, int n) {
    const void *p = gn_take(r, (u32)n * 4);
#if __BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__
    if (p) { u32 *w = (u32 *)p; int i; for (i = 0; i < n; i++) w[i] = __builtin_bswap32(w[i]); }
#endif
    return (const float *)p;
}
static void gn_matrix(struct gn_read *r, struct gn_mat *m, int rows, int cols) {
    m->rows = (rows + 3) & ~3;
    m->cols = cols;
    m->scale = gn_floats(r, m->rows);
    m->bias = gn_floats(r, m->rows);
    m->w = (const signed char *)gn_take(r, (u32)(m->rows * cols));
}

/* The head: its kind and dimensions, all from 1 to GN_MAXWIDTH. 0, or 1: not such a file, or damaged. */
static int gn_head(struct gn_read *r, void *file, u32 size, u32 kind, int *dim, int dims) {
    const u32 *w = (const u32 *)file;
    u32 i, sum = 0, head[12];
#if __BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__
#define GN_WORD(x) __builtin_bswap32(x)
#else
#define GN_WORD(x) (x)
#endif
    if (size < 48 || size & 3) return 1;
    for (i = 0; i < 12; i++) head[i] = GN_WORD(w[i]);
    if (head[0] != 0x47454E31u || head[1] != kind || head[2] != size) return 1;
    for (i = 0; i < size / 4; i++) sum += GN_WORD(w[i]);
    if (sum - head[3] != head[3]) return 1;
    for (i = 0; i < (u32)dims; i++) {
        dim[i] = (int)head[4 + i];
        if (dim[i] < 1 || dim[i] > GN_MAXWIDTH) return 1;
    }
    r->p = (unsigned char *)file + 48;
    r->left = size - 48;
    r->bad = 0;
    return 0;
}

/* A file as read from the card, on a multiple of four; on a little-endian host its words are turned, so once only. */
static int gn_open_drums(struct gn_drums *m, void *file, u32 size) {
    struct gn_read r;
    int i, dim[2];
    if (gn_head(&r, file, size, 1, dim, 2) || dim[0] & 3 || dim[1] > GN_MAXLAYERS) return 1;
    m->hidden = dim[0];
    m->blocks = dim[1];
    gn_matrix(&r, &m->in, m->hidden, GN_Z + GN_TYPES);
    for (i = 0; i < m->blocks; i++) gn_matrix(&r, &m->block[i], m->hidden, m->hidden);
    gn_matrix(&r, &m->out, 28, m->hidden);
    return r.bad || r.left;
}
static int gn_open_patterns(struct gn_patterns *m, void *file, u32 size) {
    struct gn_read r;
    int i, d, dim[5];
    if (gn_head(&r, file, size, 2, dim, 5) || dim[0] & 3 || dim[3] & 3 || dim[4] & 3 || dim[2] > GN_MAXLAYERS ||
        dim[4] > 2 * GN_TOKENS * dim[0]) return 1;
    m->d = d = dim[0];
    m->heads = dim[1];
    for (m->width = 1; m->width * m->heads < d; m->width++) ;                /* there is no division on the SP-404 */
    if (m->width * m->heads != d) return 1;
    m->layers = dim[2];
    m->ff = dim[3];
    m->prior = dim[4];
    gn_matrix(&r, &m->cond, d, GN_COND);
    gn_matrix(&r, &m->bank, d, GN_BANK);
    gn_matrix(&r, &m->z, d, GN_SLOT);
    m->slot = gn_floats(&r, GN_SLOTS * d);
    for (i = 0; i < m->layers; i++) {
        struct gn_layer *l = &m->layer[i];
        l->n1 = gn_floats(&r, 2 * d);
        l->n2 = gn_floats(&r, 2 * d);
        gn_matrix(&r, &l->qkv, 3 * d, d);
        gn_matrix(&r, &l->o, d, d);
        gn_matrix(&r, &l->a, m->ff, d);
        gn_matrix(&r, &l->b, d, m->ff);
    }
    m->norm = gn_floats(&r, 2 * d);
    gn_matrix(&r, &m->grid, GN_PARTS * GN_STEPS * GN_FEATURES, d);
    gn_matrix(&r, &m->length, GN_STEPS, d);
    gn_matrix(&r, &m->chain, 1, d);
    gn_matrix(&r, &m->prior1, m->prior, GN_COND);
    gn_matrix(&r, &m->prior2, GN_LATENT, m->prior);
    m->spread.rows = m->spread.cols = GN_LATENT;
    m->spread.scale = gn_floats(&r, GN_LATENT);
    m->spread.bias = gn_floats(&r, GN_LATENT);
    m->spread.w = (const signed char *)gn_take(&r, GN_LATENT * (GN_LATENT + 4) / 2);
    for (i = 0; i < GN_SLOTS; i++) {
        gn_matrix(&r, &m->redo[i].from, GN_SLOT, GN_LATENT - GN_SLOT);
        gn_matrix(&r, &m->redo[i].spread, GN_SLOT, GN_SLOT);
    }
    return r.bad || r.left;
}

/* ---------------------------------------------------------------- the sums */

/* Four rows of weights against n numbers, added to four sums: where nearly all of the time goes. */
DM_INLINE void gn_four(const signed char *w, const float *x, int n, float *sum) {
    float a = sum[0], b = sum[1], c = sum[2], d = sum[3];
    do {
        float v = *x++;
        a += v * (float)w[0];
        b += v * (float)w[1];
        c += v * (float)w[2];
        d += v * (float)w[3];
        w += 4;
    } while (--n);
    sum[0] = a, sum[1] = b, sum[2] = c, sum[3] = d;
}

static void gn_sums(const signed char *w, const float *x, int n, float *sum) {
    int k;
    for (k = 0; k < 4; k++) sum[k] = 0.0f;
    for (; n > 0; n -= 112, w += 4 * 112, x += 112) {
        GN_PAUSE();
        gn_four(w, x, n < 112 ? n : 112, sum);
    }
}

/* y = W x + b for rows from..from + rows - 1, for each of n vectors, xs and ys floats apart. The weights go by once: four
   rows of them stay in the cache while every vector meets them. */
static void gn_rows(const struct gn_mat *m, int from, int rows, const float *x, int xs, float *y, int ys, int n) {
    int r, i, k;
    for (r = 0; r < rows; r += 4) {
        const signed char *w = m->w + (from + r) * m->cols;
        const float *scale = m->scale + from + r, *bias = m->bias + from + r;
        for (i = 0; i < n; i++) {
            float sum[4], *to = y + i * ys + r;
            gn_sums(w, x + i * xs, m->cols, sum);
            for (k = 0; k < 4; k++) to[k] = sum[k] * scale[k] + bias[k];
        }
    }
}
static void gn_linear(const struct gn_mat *m, const float *x, int xs, float *y, int ys, int n) {
    gn_rows(m, 0, m->rows, x, xs, y, ys, n);
}
static void gn_relu(float *x, int n) {
    int i;
    for (i = 0; i < n; i++) {
        if (!(i & 255)) GN_PAUSE();
        x[i] = dm_max(x[i], 0.0f);
    }
}
static void gn_add(float *x, const float *y, int n) {
    int i;
    for (i = 0; i < n; i++) {
        if (!(i & 255)) GN_PAUSE();
        x[i] += y[i];
    }
}
DM_INLINE float gn_sigmoid(float x) { return 1.0f / (1.0f + dm_exp(-x)); }

/* to = x with mean 0 and deviation 1, times the gains k[0..d - 1], plus the offsets after them. */
static void gn_norm(const float *k, const float *x, float *to, int d) {
    float mean = 0.0f, var = 0.0f, one;
    int i;
    GN_PAUSE();
    one = 1.0f / (float)d;
    for (i = 0; i < d; i++) mean += x[i];
    mean *= one;
    for (i = 0; i < d; i++) { float v = x[i] - mean; var += v * v; }
    one = 1.0f / dm_sqrt(var * one + 1e-5f);
    for (i = 0; i < d; i++) to[i] = (x[i] - mean) * one * k[i] + k[d + i];
}

/* ---------------------------------------------------------------- chance */

DM_INLINE u32 gn_random(u32 *s) {                /* PCG, RXS-M-XS: every number once in 2^32 */
    u32 x = *s;
    *s = x * 747796405u + 2891336453u;
    x = ((x >> ((x >> 28) + 4)) ^ x) * 277803737u;
    return x >> 22 ^ x;
}
/* n numbers (even) of a normal law, times daring: Box and Muller's. */
static void gn_normals(float *x, int n, float daring, u32 *seed) {
    int i;
    for (i = 0; i < n; i += 2) {
        float u;
        if (!(i & 15)) GN_PAUSE();
        u = ((float)(int)(gn_random(seed) >> 8) + 1.0f) * (1.0f / 16777216.0f);
        {
        float a = dm_phase(gn_random(seed)), r = daring * dm_sqrt(dm_log2(u) * (-2.0f / DM_LOG2_E)), c = a + 0.25f;
        x[i] = r * dm_sin1(a);
        x[i + 1] = r * dm_sin1(c > 0.5f ? c - 1.0f : c);
        }
    }
}

/* ---------------------------------------------------------------- drums */

#define GN_DRUM_WORK(m) (2 * (m)->hidden + GN_Z + GN_TYPES + 28)             /* floats */
#define GN_LN(lo, hi, u) (((lo) + ((hi) - (lo)) * (u)) * DM_LOG2_E)       /* log2 of a number whose ln is from lo to hi */

static unsigned short gn_u16(float x) {
    int i = (int)(dm_max(x, 0.0f) * 65536.0f + 0.5f);
    return (unsigned short)(i > 65535 ? 65535 : i);
}
/* The x from 0 to 1 where x 10^(k (x - 1)) is y, given log2 y: the curve of the attacks and of two modulation rates. */
static float gn_curve(float log2y, float k) {
    float lo = 0.0f, hi = 1.0f;
    int i;
    if (log2y >= 0.0f) return 1.0f;
    GN_PAUSE();
    for (i = 0; i < 22; i++) {
        float x = (lo + hi) * 0.5f;
        if (dm_log2(x) + k * DM_LOG2_10 * (x - 1.0f) < log2y) lo = x; else hi = x;
    }
    return (lo + hi) * 0.5f;
}
DM_INLINE float gn_attack(float log2ms) { return gn_curve(log2ms - 13.28771238f, 2.4f); }        /* log2 10,000 */

/* The model's 16 numbers and 4 choices as a sound's 21 (drums/voice.h). Most have the same scale in both. */
static void gn_sound(const float *out, unsigned short *to) {
    float u[16], n[GN_NUMBERS], v;
    int i, k, pick[4];
    for (i = 0; i < 16; i++) u[i] = gn_sigmoid(out[i]);
    for (i = 0; i < 4; i++) {
        const float *c = out + 16 + 3 * i;
        k = c[1] > c[0];
        pick[i] = c[2] > c[k] ? 2 : k;
    }
    n[0] = (float)pick[0] * 0.5f;                                            /* wave */
    n[1] = u[0];                                                             /* pitch, 20 to 20,000 Hz */
    n[2] = 0.0f;                                                             /* attack: the model has none */
    n[3] = u[1];                                                             /* decay, 10 ms to 10 s */
    n[4] = (float)pick[1] * 0.5f;                                            /* modulation: decay, sine, noise */
    v = GN_LN(-6.907755279f, 11.51292546f, u[3]);                            /* its rate, 0.001 to 100,000 */
    n[5] = pick[1] == 0 ? dm_min(1030.0f / (3.0f * dm_exp2(v) + 1000.0f), 1.0f) :
           pick[1] == 1 ? gn_curve(v - 10.96578428f, 3.5f) : gn_curve(v - 14.28771238f, 4.0f);   /* log2 2,000; 20,000 */
    v = u[2] * 192.0f - 96.0f;                                               /* its amount, in semitones */
    k = pick[1] ? 48 : 96;
    v = v < 0.0f ? -dm_sqrt(dm_min(-v / (float)k, 1.0f)) : dm_sqrt(dm_min(v / (float)k, 1.0f));
    n[6] = 0.5f + 0.5f * v;
    n[7] = (float)pick[2] * 0.5f;                                            /* the noise's filter */
    n[8] = u[4];
    n[9] = (1.609437912f + 5.298317367f * u[5]) * (1.0f / 11.51302546f);     /* Q, 0.5 to 100, on 0.1 to 10,001 */
    n[10] = (float)pick[3] * 0.5f;                                           /* its envelope; the linear one is 1.5 longer */
    v = pick[3] == 1 ? 0.5849625007f : 0.0f;
    n[11] = gn_attack(GN_LN(-6.907755279f, 9.210340372f, u[6]) + v);
    n[12] = (4.0f * u[7] - 1.0f + v * (1.0f / DM_LOG2_10)) * (1.0f / 3.0f);  /* 1 ms to 10 s */
    n[13] = 1.0f - u[8];                                                     /* mix: the noise's share */
    n[14] = u[9];
    n[15] = u[10];
    n[16] = u[11];
    v = 70.0f * u[12] - 1.0f;                                                /* level: 49 + dB */
    n[17] = (v + dm_sqrt(v * v + 240.0f)) * (1.0f / 120.0f);
    for (i = 0; i < 3; i++) n[18 + i] = 2.0f * u[13 + i];                    /* velocities, 0 to 200 % */
    for (i = 0; i < GN_NUMBERS; i++) to[i] = gn_u16(n[i]);
}

/* A drum of a type from its 64 latents. work: GN_DRUM_WORK floats. */
static void gn_drum(const struct gn_drums *m, int type, const float *z, float *work, unsigned short *to) {
    float *h = work, *y = work + m->hidden, *x = y + m->hidden, *out = x + GN_Z + GN_TYPES;
    int i, b;
    for (i = 0; i < GN_Z; i++) x[i] = z[i];
    for (i = 0; i < GN_TYPES; i++) x[GN_Z + i] = i == type ? 1.0f : 0.0f;
    gn_linear(&m->in, x, 0, h, 0, 1);
    gn_relu(h, m->hidden);
    for (b = 0; b < m->blocks; b++) {
        gn_linear(&m->block[b], h, 0, y, 0, 1);
        gn_relu(y, m->hidden);
        gn_add(h, y, m->hidden);
    }
    gn_linear(&m->out, h, 0, out, 0, 1);
    GN_PAUSE();
    gn_sound(out, to);
}

/* ---------------------------------------------------------------- patterns */

/* What the patterns are made for: 8 sounds of 21 numbers, in the order of the model's parts, the tempo and the swing (0
   to 1). Fills of 4 and steps of 1/16 are the drums'. */
static void gn_kit(const unsigned short *const *sound, float bpm, float swing, float *cond) {
    static const unsigned char from[5] = { 1, 3, 13, 8, 14 };                /* pitch, decay, mix, noise filter, distortion */
    int i, k;
    for (i = 0; i < GN_PARTS; i++)
        for (k = 0; k < 5; k++) {
            float v = (float)(int)sound[i][from[k]] * (1.0f / 65536.0f);
            cond[i * 5 + k] = k == 2 ? 1.0f - v : v;                         /* the model's mix is the oscillator's share */
        }
    cond[40] = (dm_clamp(bpm, 60.0f, 300.0f) - 60.0f) * (1.0f / 240.0f);
    cond[41] = dm_clamp(swing, 0.0f, 1.0f);
    cond[42] = 0.5f;
    for (i = 43; i < GN_COND; i++) cond[i] = i == 45 ? 1.0f : 0.0f;
}

/* The latents of a new set, GN_LATENT of them, from as many numbers of a normal law. */
static void gn_spread(const struct gn_patterns *m, const float *normal, float *e) {
    const signed char *w = m->spread.w;
    int r, k;
    for (r = 0; r < GN_LATENT; w += 4 * (r + 4), r += 4) {
        float sum[4];
        gn_sums(w, normal, r + 4, sum);
        for (k = 0; k < 4; k++) e[r + k] = sum[k] * m->spread.scale[r + k] + normal[r + k] * m->spread.bias[r + k];
    }
}
/* New latents for one slot, from GN_SLOT numbers of a normal law: they follow from the others', which stay. work:
   GN_LATENT floats, as for gn_draw and gn_redraw. */
static void gn_respread(const struct gn_patterns *m, int slot, const float *normal, float *e, float *work) {
    float *others = work, a[GN_SLOT], b[GN_SLOT];
    int i, own = GN_BANK + slot * GN_SLOT;
    for (i = 0; i < GN_LATENT - GN_SLOT; i++) others[i] = e[i < own ? i : i + GN_SLOT];
    gn_linear(&m->redo[slot].from, others, 0, a, 0, 1);
    gn_linear(&m->redo[slot].spread, normal, 0, b, 0, 1);
    for (i = 0; i < GN_SLOT; i++) e[own + i] = a[i] + b[i];
}
static void gn_draw(const struct gn_patterns *m, float daring, u32 *seed, float *e, float *work) {
    gn_normals(work, GN_LATENT, daring, seed);
    gn_spread(m, work, e);
}
static void gn_redraw(const struct gn_patterns *m, int slot, float daring, u32 *seed, float *e, float *work) {
    float normal[GN_SLOT];
    gn_normals(normal, GN_SLOT, daring, seed);
    gn_respread(m, slot, normal, e, work);
}

/* A set in the making: a step a call, so that the display and the keys go on. */
struct gn_job { const struct gn_patterns *m; const float *cond, *e; float *work; struct gn_set *set; int at; };

DM_INLINE int gn_wide(const struct gn_patterns *m) {                         /* of the widest buffer */
    int w = 3 * m->d > m->ff ? 3 * m->d : m->ff;
    return w > GN_STEPS * GN_FEATURES ? w : GN_STEPS * GN_FEATURES;
}
/* Floats of work: about 31 KB for the first files. */
static int gn_work(const struct gn_patterns *m) {
    return GN_TOKENS * (2 * m->d + gn_wide(m));
}
/* cond, e and work must stay until gn_step returns 0. */
static void gn_begin(struct gn_job *j, const struct gn_patterns *m, const float *cond, const float *e, float *work,
                     struct gn_set *set) {
    j->m = m, j->cond = cond, j->e = e, j->work = work, j->set = set, j->at = 0;
}

/* Each token's q asks, the k answer, and it takes in the v by how well they do; into to, d a token. */
static void gn_attend(const struct gn_patterns *m, const float *qkv, int ys, float *to) {
    int d = m->d, w = m->width, h, i, j, k;
    float scale = DM_LOG2_E / dm_sqrt((float)w);
    for (h = 0; h < m->heads; h++)
        for (i = 0; i < GN_TOKENS; i++) {
            const float *q = qkv + i * ys + h * w;
            float s[GN_TOKENS], top = -1e30f, sum = 0.0f, *o = to + i * d + h * w;
            GN_PAUSE();
            for (j = 0; j < GN_TOKENS; j++) {
                const float *key = qkv + j * ys + d + h * w;
                float v = 0.0f;
                for (k = 0; k < w; k++) v += q[k] * key[k];
                s[j] = v * scale;
                top = dm_max(top, s[j]);
            }
            for (j = 0; j < GN_TOKENS; j++) sum += s[j] = dm_exp2(s[j] - top);
            for (k = 0; k < w; k++) o[k] = 0.0f;
            sum = 1.0f / sum;
            GN_PAUSE();
            for (j = 0; j < GN_TOKENS; j++) {
                const float *val = qkv + j * ys + 2 * d + h * w;
                float a = s[j] * sum;
                for (k = 0; k < w; k++) o[k] += a * val[k];
            }
        }
}

/* The next step; 0 once the set is complete. */
static int gn_step(struct gn_job *j) {
    const struct gn_patterns *m = j->m;
    int d = m->d, wide = gn_wide(m), at = j->at++, i, k, s;
    float *x = j->work, *n = x + GN_TOKENS * d, *y = n + GN_TOKENS * d;

    if (at == 0) {                               /* the latents, then a token for the kit, one for the set, one a slot */
        float *z = y;                            /* past what the prior's first half writes */
        gn_linear(&m->prior1, j->cond, 0, x, 0, 1);
        gn_relu(x, m->prior);
        gn_linear(&m->prior2, x, 0, z, 0, 1);
        for (i = 0; i < GN_LATENT; i++) z[i] += j->e[i];
        gn_linear(&m->cond, j->cond, 0, x, 0, 1);
        gn_linear(&m->bank, z, 0, x + d, 0, 1);
        gn_linear(&m->z, z + GN_BANK, GN_SLOT, x + 2 * d, d, GN_SLOTS);
        for (s = 0; s < GN_SLOTS; s++) {
            GN_PAUSE();
            for (i = 0, k = (2 + s) * d; i < d; i++) x[k + i] += m->slot[s * d + i] + x[d + i];
        }
        return 1;
    }
    if (at <= m->layers) {
        const struct gn_layer *l = &m->layer[at - 1];
        for (i = 0; i < GN_TOKENS; i++) gn_norm(l->n1, x + i * d, n + i * d, d);
        gn_linear(&l->qkv, n, d, y, wide, GN_TOKENS);
        gn_attend(m, y, wide, n);
        gn_linear(&l->o, n, d, y, d, GN_TOKENS);
        gn_add(x, y, GN_TOKENS * d);
        for (i = 0; i < GN_TOKENS; i++) gn_norm(l->n2, x + i * d, n + i * d, d);
        gn_linear(&l->a, n, d, y, m->ff, GN_TOKENS);
        gn_relu(y, GN_TOKENS * m->ff);
        gn_linear(&l->b, y, m->ff, n, d, GN_TOKENS);
        gn_add(x, n, GN_TOKENS * d);
        return 1;
    }
    for (s = 0; s < GN_SLOTS; s++) gn_norm(m->norm, x + (2 + s) * d, n + s * d, d);
    gn_linear(&m->length, n, d, y, GN_STEPS, GN_SLOTS);
    for (s = 0; s < GN_SLOTS; s++) {
        const float *l = y + s * GN_STEPS;
        for (i = 1, k = 0; i < GN_STEPS; i++) if (l[i] > l[k]) k = i;
        j->set->length[s] = (unsigned char)(k + 1);
    }
    gn_linear(&m->chain, n, d, y, 4, GN_SLOTS);
    j->set->chain = 0;
    for (s = 0; s < GN_SLOTS - 1; s++) if (y[s * 4] >= 0.0f) j->set->chain |= 1u << s;
    for (k = 0; k < GN_PARTS; k++) {
        const int many = GN_STEPS * GN_FEATURES;
        gn_rows(&m->grid, k * many, many, n, d, y, many, GN_SLOTS);
        for (s = 0; s < GN_SLOTS; s++)
            for (i = 0; i < many; i++) {
                int p;
                if (!(i & 15)) GN_PAUSE();
                p = (int)(gn_sigmoid(y[s * many + i]) * 256.0f);
                j->set->p[s][k][i / GN_FEATURES][i % GN_FEATURES] =
                    i / GN_FEATURES >= j->set->length[s] ? 0 : (unsigned char)(p > 255 ? 255 : p);
            }
    }
    return 0;
}

#endif
