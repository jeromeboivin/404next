/* 404Next drums: the audio transfer, both ways: the tones a PO-32 and pythonic send and understand, carrying
   sounds, patterns and the knobs. After the notes of the libpo32 project (github.com/ericlewis/libpo32, MIT) and
   pythonic's po32_codec.py.

   The signal. A sine that changes speed only where it crosses zero: a long run of short half periods (6 samples)
   ends with one long half period (12). The number of short ones says how many 1 bits come before the next 0:
   4 + 6 n of them, then the long one, are n ones and a zero. 496 runs of 10 come first (the preamble). Bytes go
   lowest bit first.

   The bytes. 14 19 9D CF, then records: a tag (low byte first), a length, the data, and two check bytes, the state
   of a running CRC. Every byte after the first four is sent with the CRC's low byte added to it, the CRC being
   that of the plain bytes so far, so a wrong bit spoils everything after it, and the check finds it.

   Sending (md_tx) makes the signal from a finished frame; receiving (md_rx) takes samples as they come and calls
   md_record for each good record. Both work a sample at a time, in the audio interrupt. */
#ifndef DRUM_MODEM_H
#define DRUM_MODEM_H
#include "seq.h"

#define MD_PATCH    0x37B2
#define MD_PATTERN  0xD022
#define MD_SLOT     0x496F                       /* a pattern's number alone: an empty pattern */
#define MD_STATE    0x505A
#define MD_KNOB     0xA354
#define MD_END      0x71C3
#define MD_PREAMBLE 496

/* The largest frame: every sound twice, every pattern, the state with a full chain, the end. */
#define MD_FRAME    (4 + 32 * (43 + 5) + 16 * (211 + 5) + (35 + DR_CHAIN + 5) + 5)

DM_INLINE u16 md_crc(u16 crc, u8 b) {
    u32 x = ((u32)crc >> 8 ^ b) & 0xFF;
    x ^= x >> 4;
    return (u16)((u32)crc << 8 ^ x << 12 ^ x << 5 ^ x);
}

/* ------------------------------------------------------------------ the frame, built whole before sending */

struct md_frame { u8 *p; int n; u16 crc; };

static void md_put(struct md_frame *f, u8 b) {
    f->p[f->n++] = (u8)(b + (f->crc & 0xFF));
    f->crc = md_crc(f->crc, b);
}
static void md_begin(struct md_frame *f, u8 *buf) {
    f->p = buf;
    buf[0] = 0x14; buf[1] = 0x19; buf[2] = 0x9D; buf[3] = 0xCF;
    f->n = 4;
    f->crc = 0x1D0F;
}
static void md_head(struct md_frame *f, int tag, int len) { md_put(f, (u8)tag); md_put(f, (u8)(tag >> 8)); md_put(f, (u8)len); }
static void md_tail(struct md_frame *f) { u16 c = f->crc; md_put(f, (u8)c); md_put(f, (u8)(c >> 8)); }

/* One pattern. Steps that follow the knobs are sent with the knobs as they are. */
static void md_put_pattern(struct md_frame *f, const struct dr_bank *b, int k) {
    const struct dr_pattern *p = &b->pat[k];
    int i, s, j, t;
    md_head(f, MD_PATTERN, 211);
    md_put(f, (u8)k);
    for (i = 0; i < DR_LANES; i++) {
        for (s = 0; s < DR_STEPS; s++) md_put(f, p->lane[i].trig[s]);
        for (s = 0; s < DR_STEPS; s++) {
            t = p->lane[i].trig[s];
            for (j = 0; j < 2; j++)
                md_put(f, p->lock[j][i] >> s & 1 ? p->lane[i].pm[s][j]
                         : t & DR_TIMES ? b->knob[i + 4 * DR_GROUP(t)][j] : (u8)(j ? 0x01 : 0x80));
        }
    }
    for (s = 0; s < DR_STEPS; s++) md_put(f, p->fx[s]);
    md_put(f, p->accent[0]);
    md_put(f, p->accent[1]);
    md_tail(f);
}

/* sounds, patterns: a bit for each one to send. Returns the frame's length. */
static int md_build(u8 *buf, const struct dr_bank *b, u32 sounds, u32 patterns) {
    struct md_frame f;
    int i, j, k, n = 0;
    md_begin(&f, buf);
    for (i = 0; i < DR_SOUNDS; i++) {
        if (!(sounds >> i & 1)) continue;
        for (j = 0; j < 2; j++) {
            md_head(&f, MD_PATCH, 43);
            md_put(&f, (u8)((j ? 0x20 : 0x10) | i));
            for (k = 0; k < DV_N; k++) { md_put(&f, (u8)b->sound[i].side[j][k]); md_put(&f, (u8)(b->sound[i].side[j][k] >> 8)); }
            md_tail(&f);
        }
    }
    for (i = 0; i < DR_PATTERNS; i++)
        if (patterns >> i & 1) { md_put_pattern(&f, b, i); n++; }
    if (n) {
        k = b->nchain ? b->nchain : 1;
        md_head(&f, MD_STATE, 35 + k);
        for (i = 0; i < DR_SOUNDS; i++) { md_put(&f, b->knob[i][0]); md_put(&f, b->knob[i][1]); }
        md_put(&f, b->bpm);
        md_put(&f, b->swing);
        md_put(&f, (u8)k);
        for (i = 0; i < k; i++) md_put(&f, b->nchain ? b->chain[i] : 0);
        md_tail(&f);
    }
    md_head(&f, MD_END, 0);
    md_tail(&f);
    return f.n;
}

/* ------------------------------------------------------------------ sending */

struct md_tx {
    const u8 *p;
    int bits, at;                                /* the frame's bits, and the next one */
    int pre, high;                               /* preamble runs left; short half periods left in this run */
    u8 k, step, neg, done;                       /* in the half period: 0..11, 2 a sample (short) or 1 (long) */
};

static void md_tx_start(struct md_tx *t, const u8 *frame, int n) {
    t->p = frame;
    t->bits = n * 8;
    t->at = 0;
    t->pre = MD_PREAMBLE;
    t->high = 10;
    t->k = t->neg = t->done = 0;
    t->step = 2;
}

/* The next run: the ones up to the next zero. */
static void md_tx_run(struct md_tx *t) {
    int n = 0;
    if (t->pre > 1) { t->pre--; t->high = 10; return; }
    if (t->pre == 1) t->pre = 0;
    if (t->at >= t->bits) { if (t->at++ > t->bits) t->done = 1; t->high = 10; return; }   /* one run to end on */
    while (t->at < t->bits && t->p[t->at >> 3] >> (t->at & 7) & 1) { n++; t->at++; }
    t->at++;
    if (t->at > t->bits) t->at = t->bits;
    t->high = 4 + 6 * n;
}

/* The next sample, -1..1; 0 for ever once t->done. */
static float md_tx_sample(struct md_tx *t) {
    static const float half[12] = { 0.0f, 0.2588190451f, 0.5f, 0.7071067812f, 0.8660254038f, 0.9659258263f, 1.0f,
                                    0.9659258263f, 0.8660254038f, 0.7071067812f, 0.5f, 0.2588190451f };
    float x;
    if (t->done) return 0.0f;
    x = half[t->k];
    if (t->neg) x = -x;
    t->k = (u8)(t->k + t->step);
    if (t->k >= 12) {
        t->k = 0;
        t->neg ^= 1;
        if (t->step == 1) { t->step = 2; md_tx_run(t); }      /* the long one ended a run */
        else if (--t->high == 0) t->step = 1;
    }
    return x;
}

/* ------------------------------------------------------------------ receiving */

enum { MDR_IDLE, MDR_SYNC, MDR_DATA, MDR_DONE, MDR_BAD };     /* md_rx.state */

struct md_rx {
    float last, dc, peak, at, cross;             /* at: samples since the last crossing; cross: where the one in hand is */
    int have;                                    /* a crossing waits for the signal to go past the threshold */
    int sign, run, pre;                          /* short half periods in this run; preamble runs seen */
    int state, quiet;
    u8 byte, nbit, tag0, tag1, len, nrec;
    int pos;                                     /* bytes since the preamble */
    int rpos;                                    /* in the record */
    u16 crc, want;
    u8 rec[256];
};

/* The bytes of a good record (drums.c, the tests). Returns 0 to go on. */
static void md_record(struct md_rx *r, int tag, const u8 *d, int n);

static void md_rx_start(struct md_rx *r) {
    unsigned char *p = (unsigned char *)r;
    unsigned i;
    for (i = 0; i < sizeof *r; i++) p[i] = 0;
    r->sign = 1;
}

static void md_rx_byte(struct md_rx *r, u8 b) {
    static const u8 head[4] = { 0x14, 0x19, 0x9D, 0xCF };
    int tag, i;
    if (r->pos < 4) {
        if (b != head[r->pos]) { r->state = MDR_IDLE; r->pre = 0; return; }
        if (++r->pos == 4) { r->crc = 0x1D0F; r->rpos = 0; }
        return;
    }
    i = r->rpos++;
    if (i == 3 + r->len && i >= 3) r->want = r->crc;
    b = (u8)(b - (r->crc & 0xFF));
    r->crc = md_crc(r->crc, b);
    if (i == 0) { r->tag0 = b; r->len = 0; return; }
    if (i == 1) { r->tag1 = b; return; }
    if (i == 2) { r->len = b; return; }
    if (i < 3 + r->len) { r->rec[i - 3] = b; return; }
    if (i == 3 + r->len) { if (b != (u8)r->want) r->state = MDR_BAD; return; }
    if (b != (u8)(r->want >> 8)) { r->state = MDR_BAD; return; }
    tag = r->tag0 | r->tag1 << 8;
    r->rpos = 0;
    if (tag == MD_END) { r->state = MDR_DONE; return; }
    r->nrec++;
    md_record(r, tag, r->rec, r->len);
}

static void md_rx_bit(struct md_rx *r, int bit) {
    r->byte = (u8)(r->byte >> 1 | bit << 7);
    if (++r->nbit == 8) { r->nbit = 0; md_rx_byte(r, r->byte); }
}

/* A half period of t samples. */
static void md_rx_half(struct md_rx *r, float t) {
    int n;
    if (t < 8.485f) { if (r->run < 10000) r->run++; return; }
    n = r->run;
    r->run = 0;
    if (r->state == MDR_DONE || r->state == MDR_BAD) return;
    if (r->state != MDR_DATA) {
        if (n >= 8 && n <= 12) { if (++r->pre == 20) r->state = MDR_SYNC; return; }
        if (r->state != MDR_SYNC) { r->pre = 0; return; }
        r->state = MDR_DATA;                     /* the first run that is not the preamble's: the first bits */
        r->pos = 0;
        r->nbit = 0;
        r->nrec = 0;
    }
    n = n < 4 ? 0 : (n - 1) / 6;                 /* 4 + 6 n, to the nearest */
    while (n-- > 0 && r->state == MDR_DATA) md_rx_bit(r, 1);
    if (r->state == MDR_DATA) md_rx_bit(r, 0);
}

/* The next sample of the input, at any level and offset. */
static void md_rx_sample(struct md_rx *r, float x) {
    float a, th;
    r->dc += (x - r->dc) * 0.002f;
    x -= r->dc;
    a = dm_abs(x);
    r->peak = a > r->peak ? a : r->peak * 0.9995f;
    th = r->peak * 0.2f;
    r->at += 1.0f;
    if ((x < 0.0f) == (r->sign > 0)) {           /* on the other side */
        if (!r->have) { r->have = 1; r->cross = r->at - x / (x - r->last); }
        if (a > th && r->peak > 0.001f) {        /* and it stays there: a real one */
            r->sign = -r->sign;
            r->have = 0;
            md_rx_half(r, r->cross);
            r->at -= r->cross;
        }
    } else r->have = 0;
    r->last = x;
    if (r->peak <= 0.001f || r->at > 200.0f) {   /* silence: a transfer that stopped short has failed */
        r->at = 200.0f;
        if (++r->quiet == 4410 && (r->state == MDR_DATA || r->state == MDR_SYNC)) r->state = r->state == MDR_DATA ? MDR_BAD : MDR_IDLE;
    } else r->quiet = 0;
}

/* A record into a bank. Returns what it was: 1 a sound, 2 a pattern, 3 the state, 0 nothing we know. */
static int md_apply(struct dr_bank *b, int tag, const u8 *d, int n) {
    struct dr_pattern *p;
    int i, j, s, k;
    if (tag == MD_PATCH && n == 43 && ((d[0] >> 4) == 1 || (d[0] >> 4) == 2)) {
        u16 *w = b->sound[d[0] & 15].side[(d[0] >> 4) - 1];
        for (i = 0; i < DV_N; i++) {
            u16 v = (u16)(d[1 + 2 * i] | d[2 + 2 * i] << 8);
            if (v != w[i]) b->extra[(d[0] & 15) < 8] &= (u8)~(1u << (d[0] & 7));     /* another sound: just these numbers */
            w[i] = v;
        }
        return 1;
    }
    if ((tag == MD_PATTERN && n == 211 && d[0] < 16) || (tag == MD_SLOT && n == 1 && d[0] < 16)) {
        p = &b->pat[d[0]];
        for (i = 0; i < (int)sizeof *p; i++) ((u8 *)p)[i] = 0;
        if (n == 1) return 2;
        d++;
        for (i = 0; i < DR_LANES; i++, d += 48) {
            for (s = 0; s < DR_STEPS; s++) {
                p->lane[i].trig[s] = d[s] & 0xBF;
                for (j = 0; j < 2; j++) p->lane[i].pm[s][j] = d[16 + 2 * s + j];
                if (d[s] & DR_TIMES) { p->lock[0][i] |= (u16)(1u << s); p->lock[1][i] |= (u16)(1u << s); }
            }
        }
        for (s = 0; s < DR_STEPS; s++) p->fx[s] = d[s];
        p->accent[0] = d[16];
        p->accent[1] = d[17];
        return 2;
    }
    if (tag == MD_STATE && n >= 36 && n == 35 + d[34]) {
        for (i = 0; i < DR_SOUNDS; i++) { b->knob[i][0] = d[2 * i]; b->knob[i][1] = d[2 * i + 1]; }
        if (d[32] >= 60 && d[32] <= 240) b->bpm = d[32];
        b->swing = d[33] > 11 ? 11 : d[33];
        k = d[34] > DR_CHAIN ? DR_CHAIN : d[34];
        b->nchain = (u8)k;
        for (i = 0; i < k; i++) b->chain[i] = d[35 + i] & 15;
        return 3;
    }
    return 0;
}

/* Once everything is in: a step whose pitch and morph are the sound's own follows the knobs again. */
static void md_unlock(struct dr_bank *b) {
    int k, i, s, j, t;
    struct dr_pattern *p;
    for (k = 0; k < DR_PATTERNS; k++)
        for (p = &b->pat[k], i = 0; i < DR_LANES; i++)
            for (s = 0; s < DR_STEPS; s++)
                for (j = 0; j < 2; j++) {
                    t = p->lane[i].trig[s];
                    if ((t & DR_TIMES) && p->lane[i].pm[s][j] == b->knob[i + 4 * DR_GROUP(t)][j]) {
                        p->lock[j][i] &= (u16)~(1u << s);
                        p->lane[i].pm[s][j] = (u8)(j ? 0x01 : 0x80);
                    }
                }
}

#endif
