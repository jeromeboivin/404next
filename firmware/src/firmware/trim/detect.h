/* 404Next trim: finds the beats of a sample, to trim it to a whole number of bars. Integers only: the SP-404's tasks may
   not use the FPU with interrupts on. Compiled for the SP-404 and on the host (src/tests).

   The audio is read once, from its start, as mono at 22,050 Hz (td_mix makes it from a pad's 44,100 Hz):
   1. td_feed: every 110 samples (a frame, 5 ms), how much louder each of 18 bands has become: `rise`; and how
      loud the lowest bands are, `low`. Two bytes a frame. For td_first, `colour`: 24 levels every 40 ms.
   2. td_tempo: the beat's length, from how `rise` looks like itself a beat, two beats ... eight beats later.
   3. td_follow: the beats, all of them at once: the path through the frames that meets the most rises at steps close to
      the beat's length. It follows musicians who drift. One more byte a frame.
   4. td_first: which beat of a bar the bars start on.
   And td_sound: what is left of a sample without the silence around it.
   Nothing here allocates, waits or keeps a state of its own; `work` is room for TD_ACF ints, not
   on the stack, which is a task's. Times are in frames; a beat's length is in 1/16 frames. */
#ifndef TRIM_DETECT_H
#define TRIM_DETECT_H

#ifndef TD_PAUSE
#define TD_PAUSE() ((void)0)                 /* called often: lets a long step be stopped, or its progress shown */
#endif

#define TD_ABS(v) ((v) < 0 ? -(v) : (v))
#define TD_NONE (-0x40000000)

enum { TD_RATE = 22050, TD_HOP = 110, TD_FFT = 512, TD_BANDS = 18, TD_LOWS = 5, TD_LAG = 3, TD_POOL = 8, TD_PITCHES = 24, TD_COLOURS = 1536,
       TD_MINP = 54 * 16, TD_MAXP = 241 * 16,        /* a beat's length: 220 to 50 BPM */
       TD_MULT = 8, TD_WINDOW = 6000, TD_ACF = 241 * TD_MULT + 2, TD_RING = 512, TD_BEATS = 130,
       TD_FLOOR = 328,                               /* a band this quiet, -40 dB and below, counts as silence */
       TD_TIGHT = 5,                                 /* what a step costs that isn't the beat's length: 1 less, twice as much */
       TD_MID = 102, TD_WIDE = 3,                    /* the likeliest beat, in frames (118 BPM), and how much likelier */
       TD_SURE = 32,                                 /* td.sure under this is noise: no beat (music is under it 1 time in 60) */
       TD_LEAD = 2 };                                /* cut this much before a beat, at both ends: its attack may be early */

struct td {
    unsigned char *rise, *low, *back, *peak;         /* room for `max` frames each */
    int max, n, peaks;                               /* frames: room, made, and of `peak` */
    int top, tops;                                   /* the loudest sample of the frame being made, and how many it has */
    short in[TD_FFT + 2 * TD_HOP], re[TD_FFT], im[TD_FFT];
    int at;                                          /* samples in `in` */
    unsigned char *colour;                           /* room for TD_COLOURS x TD_PITCHES; or 0: td_first does with less */
    int pool[TD_PITCHES], pooled;                    /* the one being made: TD_POOL frames, 40 ms */
    int was[TD_LAG * TD_BANDS];                      /* the last frames' levels */
    int turn;                                        /* the oldest of them */
    int slow;                                        /* rise's own mean, x 256: what is always there doesn't count */
    int sure;                                        /* td_tempo's: how much of itself the sound finds a beat later, x 1024 */
};

/* No library here to divide with: b < 2^31, and a's sign is kept */
static int td_div(int a, unsigned b) {
    unsigned x = a < 0 ? 0u - (unsigned)a : (unsigned)a, q = 0, d = b;
    while (d <= x >> 1) d <<= 1;
    for (; d >= b; d >>= 1) { q <<= 1; if (x >= d) { x -= d; q |= 1; } }
    return a < 0 ? -(int)q : (int)q;
}

/* 64 x log2(x), x > 0 */
static int td_lg(unsigned x) {
    int e = 0, m;
    if (x >> 16) e = 16;
    if (x >> (e + 8)) e += 8;
    if (x >> (e + 4)) e += 4;
    if (x >> (e + 2)) e += 2;
    if (x >> (e + 1)) e++;
    m = e > 6 ? (int)(x >> (e - 6)) & 63 : (int)(x << (6 - e)) & 63;
    return e * 64 + m + ((m * (64 - m) * 11) >> 11);          /* the curve between two powers, to 1/64 */
}

/* `n` frames of a pad at 44,100 Hz (channels 1 or 2) to n / 2 samples */
static int td_mix(short *out, const short *in, int n, int channels) {
    int i;
    n >>= 1;
    if (channels == 2) for (i = 0; i < n; i++, in += 4) out[i] = (short)((in[0] + in[1] + in[2] + in[3]) >> 2);
    else for (i = 0; i < n; i++, in += 2) out[i] = (short)((in[0] + in[1]) >> 1);
    return n;
}

/* sin(2 pi i / 512) for i = 0 .. 128, x 32767 */
static const short td_quarter[129] = {
    0, 402, 804, 1206, 1608, 2009, 2410, 2811, 3212, 3612, 4011, 4410, 4808, 5205, 5602, 5998,
    6393, 6786, 7179, 7571, 7962, 8351, 8739, 9126, 9512, 9896, 10278, 10659, 11039, 11417, 11793, 12167,
    12539, 12910, 13279, 13645, 14010, 14372, 14732, 15090, 15446, 15800, 16151, 16499, 16846, 17189, 17530, 17869,
    18204, 18537, 18868, 19195, 19519, 19841, 20159, 20475, 20787, 21096, 21403, 21705, 22005, 22301, 22594, 22884,
    23170, 23452, 23731, 24007, 24279, 24547, 24811, 25072, 25329, 25582, 25832, 26077, 26319, 26556, 26790, 27019,
    27245, 27466, 27683, 27896, 28105, 28310, 28510, 28706, 28898, 29085, 29268, 29447, 29621, 29791, 29956, 30117,
    30273, 30424, 30571, 30714, 30852, 30985, 31113, 31237, 31356, 31470, 31580, 31685, 31785, 31880, 31971, 32057,
    32137, 32213, 32285, 32351, 32412, 32469, 32521, 32567, 32609, 32646, 32678, 32705, 32728, 32745, 32757, 32765,
    32767 };

static int td_sin(int i) {
    int h = i & 255, v = td_quarter[h > 128 ? 256 - h : h];
    return i & 256 ? -v : v;
}

/* The bands' first bins, 43 Hz each, and the end: 40 Hz to 10 kHz, evenly by ear */
static const unsigned char td_edge[TD_BANDS + 1] = { 1, 2, 3, 4, 5, 7, 9, 12, 15, 20, 26, 34, 45, 59, 77, 102, 134, 177, 233 };

static void td_begin(struct td *t, unsigned char *rise, unsigned char *low, unsigned char *back, unsigned char *peak, unsigned char *colour, int max) {
    int i;
    t->rise = rise; t->low = low; t->back = back; t->peak = peak; t->peaks = t->top = t->tops = 0; t->colour = colour; t->max = max; t->n = t->slow = t->turn = t->pooled = 0;
    t->at = TD_FFT / 2;                                                      /* so that frame i is centred on its time */
    for (i = 0; i < TD_FFT / 2; i++) t->in[i] = 0;
    for (i = 0; i < TD_PITCHES; i++) t->pool[i] = 0;
    for (i = 0; i < TD_LAG * TD_BANDS; i++) t->was[i] = 0x7FFF;              /* the first frames rise from nothing: not a beat */
}

/* One frame from its levels */
static void td_frame(struct td *t, const int *sum) {
    int k, up = 0, low = 0, *was = t->was + t->turn;
    t->turn = t->turn == (TD_LAG - 1) * TD_BANDS ? 0 : t->turn + TD_BANDS;
    for (k = 0; k < TD_BANDS; k++) {
        int l = td_lg((unsigned)sum[k] + TD_FLOOR), d = l - was[k];
        was[k] = l;
        if (d > 0) up += d;
        if (k < TD_LOWS) low += l;
    }
    if (t->n >= t->max) return;
    t->slow += up - (t->slow >> 8);
    up = (up - (t->slow >> 8)) >> 2;
    t->rise[t->n] = (unsigned char)(up < 0 ? 0 : up > 255 ? 255 : up);
    t->low[t->n] = (unsigned char)(low / (4 * TD_LOWS));
    t->n++;
}

/* Two frames at once: one in the real part of a 512-point transform, the next in the imaginary part. Each pass halves,
   so 16 bits are enough. */
static void td_pair(struct td *t) {
    short *re = t->re, *im = t->im;
    int i, j, k, size, turn, a[TD_BANDS], b[TD_BANDS];
    for (i = 0, j = 0; i < TD_FFT; i++) {                                    /* Hann's window, in bit-reversed order */
        int w = (32767 - td_sin(i + 128)) >> 1;
        re[j] = (short)((t->in[i] * w) >> 15);
        im[j] = (short)((t->in[i + TD_HOP] * w) >> 15);
        for (k = TD_FFT / 2; j & k; k >>= 1) j ^= k;
        j |= k;
    }
    for (size = 1, turn = TD_FFT / 2; size < TD_FFT; size <<= 1, turn >>= 1) {
        for (j = 0; j < size; j++) {
            int step = turn * j, c = td_sin(step + 128), s = td_sin(step);
            for (i = j; i < TD_FFT; i += 2 * size) {
                int r = re[i + size], m = im[i + size], x = (r * c + m * s) >> 15, y = (m * c - r * s) >> 15, u = re[i], v = im[i];
                re[i] = (short)((u + x) >> 1); im[i] = (short)((v + y) >> 1);
                re[i + size] = (short)((u - x) >> 1); im[i + size] = (short)((v - y) >> 1);
            }
        }
    }
    #define TD_SIZE(x, y) ((x) > (y) ? (x) + ((3 * (y)) >> 3) : (y) + ((3 * (x)) >> 3))      /* sqrt(x x + y y), nearly */
    for (k = 0; k < TD_BANDS; k++) {
        int p = 0, q = 0;
        for (i = td_edge[k]; i < td_edge[k + 1]; i++) {
            int r = re[i], m = im[i], r2 = re[TD_FFT - i], m2 = im[TD_FFT - i], x, y;
            x = r + r2; y = m - m2; x = TD_ABS(x); y = TD_ABS(y); p += TD_SIZE(x, y);
            x = m + m2; y = r2 - r; x = TD_ABS(x); y = TD_ABS(y); q += TD_SIZE(x, y);
        }
        a[k] = p >> 1; b[k] = q >> 1;
    }
    td_frame(t, a);
    td_frame(t, b);
    if (!t->colour || t->pooled >= TD_COLOURS * TD_POOL) return;
    j = t->pooled / TD_POOL * TD_PITCHES;
    t->pooled += 2;
    for (k = 0; k < TD_PITCHES; k++) {                                       /* both frames' power together is enough here */
        int r = re[k + 1], m = im[k + 1], r2 = re[TD_FFT - 1 - k], m2 = im[TD_FFT - 1 - k], x = TD_ABS(r), y = TD_ABS(m);
        t->pool[k] += TD_SIZE(x, y);
        x = TD_ABS(r2); y = TD_ABS(m2);
        t->pool[k] += TD_SIZE(x, y);
        if (!(t->pooled % TD_POOL)) { t->colour[j + k] = (unsigned char)(td_lg((unsigned)t->pool[k] / TD_POOL + TD_FLOOR / 3) >> 2); t->pool[k] = 0; }
    }
}

static void td_feed(struct td *t, const short *x, int n) {
    while (n--) {
        int v = *x++;
        t->in[t->at++] = (short)v;
        v = TD_ABS(v);
        if (v > t->top) t->top = v;
        if (++t->tops == TD_HOP) {
            if (t->peaks < t->max) t->peak[t->peaks++] = (unsigned char)(td_lg((unsigned)t->top + 1) >> 2);
            t->top = t->tops = 0;
        }
        if (t->at == TD_FFT + TD_HOP) {
            int i;
            td_pair(t);
            for (i = 0; i < TD_FFT - TD_HOP; i++) t->in[i] = t->in[i + 2 * TD_HOP];
            t->at = TD_FFT - TD_HOP;
            TD_PAUSE();
        }
    }
}

/* ---------------------------------------------------------------- silence */

/* Where the sound starts and ends, in frames: first .. *last - 1. Levels are 16 a doubling, 2.66 a dB. The noise is what
   a tenth of the frames stay under; the sound is 10 dB and `more` dB over it, but at least 30 dB (17 when the noise is
   steady) and at most 54 dB under the loudest. A click shorter than 15 ms isn't the sound. *level: that level, a sample's value, for td_reach. */
static int td_sound(const struct td *t, int more, int *last, int *level, int *work) {
    int *count = work, i, j, c, n = t->peaks, most = 0, noise = 0, floor = 0, at, a = 0, b;
    for (i = 0; i < 256; i++) count[i] = 0;
    for (i = 0; i < n; i++) { count[t->peak[i]]++; if (t->peak[i] > most) most = t->peak[i]; }
    for (i = 0; noise < 255 && (i += count[noise]) * 10 <= n; noise++) if (i * 40 <= n) floor = noise + 1;
    at = noise + 27;
    i = noise - floor <= 13 ? 45 : 80;                                       /* a steady noise is noise, even a loud one */
    if (at > most - i) at = most - i;
    if (at < most - 144) at = most - 144;
    at += more * 8 / 3;
    if (at > most - 16) at = most - 16;
    if (at < 16) at = 16;
    *level = ((16 + (at & 15)) << (at >> 4)) >> 4;
    #define TD_LOUD(from, step) for (c = 0, j = 0; j < 8; j++) { int k = (from) + (step) * j; c += k >= 0 && k < n && t->peak[k] >= at; }
    for (a = 0; a < n; a++) if (t->peak[a] >= at) { TD_LOUD(a, 1) if (c >= 3) break; }
    for (b = n; b > a; b--) if (t->peak[b - 1] >= at) { TD_LOUD(b - 1, -1) if (c >= 3) break; }
    *last = b;
    return a < n ? a : 0;
}

/* The first of n samples that reach the level, n if none does */
static int td_reach(const short *x, int n, int level) {
    int i;
    for (i = 0; i < n; i++) if (TD_ABS(x[i]) >= level) break;
    return i;
}

/* ---------------------------------------------------------------- tempo */

/* The beat's length in the TD_WINDOW frames from `from`, 1/16 frames; 0: none.
   near: 0, or a length to stay within 6 % of (a tap, or half or double of the last answer). */
static int td_tempo(struct td *t, int from, int near, int *work) {
    const unsigned char *x = t->rise + from;
    int *acf = work, sure = 0, n = t->n - from, lags = TD_ACF, i, l, mean = 0, best = 0, at = 0, p, most, lo = near ? near - (near >> 4) : TD_MINP,
        hi = near ? near + (near >> 4) : TD_MAXP;
    if (n > TD_WINDOW) n = TD_WINDOW;
    t->sure = 0;
    if (n < 200) return 0;
    if (lags > n * 3 / 4) lags = n * 3 / 4;
    for (i = 0; i < n; i++) mean += x[i];
    mean = td_div(mean * 16, n);
    for (l = 0; l < lags; l++) {
        unsigned s = 0;
        int m = n - l, a;
        for (i = 0; i < m; i++) s += (unsigned)(x[i] * x[i + l]);
        a = td_div((int)(s >> 1), ((unsigned)m >> 5) + 1) - ((mean * mean) >> 4);
        acf[l] = a;
        TD_PAUSE();
    }
    for (i = 0; i < 2; i++) {                                                /* smoothed: a beat is never exact */
        int a = acf[0], b;
        for (l = 1; l < lags - 1; l++) { b = acf[l]; acf[l] = (a + 2 * b + acf[l + 1]) >> 2; a = b; }
    }
    most = acf[0];
    if (most <= 0) return 0;
    for (p = lo < TD_MINP ? TD_MINP : lo; p <= hi && p <= TD_MAXP; p += near ? 1 : 1 + (p >> 9)) {
        int s = 0, m, c = 0, w;
        for (m = 1; m <= TD_MULT; m++) {
            int q = p * m, f = q & 15;
            q >>= 4;
            if (q + 1 >= lags) break;
            s += (acf[q] * (16 - f) + acf[q + 1] * f) >> 4;
            c++;
        }
        if (!c) break;
        s = c == TD_MULT ? s >> 3 : td_div(s, (unsigned)c);
        w = td_lg((unsigned)p) - td_lg(16 * TD_MID);                         /* about 118 BPM is likelier than 60 or 230 */
        m = s;
        w = near ? 1024 : 1024 - ((w * w) >> TD_WIDE);
        if (w < 64) w = 64;
        s = (s >> 5) * w;
        if (s > best) { best = s; at = p; sure = m; }
    }
    t->sure = td_div(sure * 64, (unsigned)(most >> 4) + 1);
    return at;
}

/* ---------------------------------------------------------------- beats */

/* Follows a beat of `p` 1/16 frames from frame `from` to the end. Fills beat[] with the frames of up to `most` beats,
   in order; how many. first: 0, or one of the `first` frames from `at` on is a beat, as the owner's ear put it: they are
   less than half a beat. */
static int td_follow(const struct td *t, int from, int at, int first, int p, int *beat, int most, int *work) {
    int *ring = work, *pen = work + TD_RING, lo = (p * 45) >> 10, hi = (p * 91) >> 10, i, l, n = t->n, best = 0, last = -1, k, scale, sum = 0, top;
    const unsigned char *x = t->rise;
    /* 0.70 to 1.42 beats. A rise is taken over five frames (1 2 3 2 1). The steps' cost: against the mean rise, so that
       a quiet recording is followed as a loud one. */
    for (i = from; i < n; i++) sum += x[i];
    scale = td_div(sum * 16, n - from) + 1;                             /* the mean, x 16 */
    if (hi - lo > 254) hi = lo + 254;
    for (l = lo; l <= hi; l++) {
        int d = td_lg((unsigned)l * 16) - td_lg((unsigned)p);
        pen[l - lo] = ((d * d) * scale) >> TD_TIGHT;
    }
    for (i = from; i < n; i++) {
        int s = x[i] * 3, most_ = -0x7FFFFFFF, w = 0;
        if (i > from) s += x[i - 1] * 2;
        if (i > from + 1) s += x[i - 2];
        if (i + 1 < n) s += x[i + 1] * 2;
        if (i + 2 < n) s += x[i + 2];
        for (l = lo; l <= hi && i - l >= (first && i >= at + first ? at : from); l++) {
            int v = ring[(i - l) & (TD_RING - 1)] - pen[l - lo];
            if (v > most_) { most_ = v; w = l - lo + 1; }
        }
        if (first && i >= at + first && (!w || most_ < TD_NONE / 2)) { w = 0; most_ = TD_NONE; }
        else if (!w || (first && i < at + first && most_ < 0)) most_ = w = 0;    /* nothing before it is worth the step */
        t->back[i] = (unsigned char)w;
        ring[i & (TD_RING - 1)] = most_ < TD_NONE / 2 ? TD_NONE : s + most_;
        if (i >= n - (p >> 4) && ring[i & (TD_RING - 1)] > best) { best = ring[i & (TD_RING - 1)]; last = i; }
        if (!(i & 63)) TD_PAUSE();
    }
    if (last < 0) return 0;
    for (k = 0, i = last; ; i -= t->back[i] - 1 + lo) { k++; if (!t->back[i]) break; }
    for (top = k, i = last; ; i -= t->back[i] - 1 + lo) { if (--k < most) beat[k] = i; if (!t->back[i]) break; }
    return top < most ? top : most;
}

/* v[1 .. n - 1] less their mean, over their mean distance from it: x 256 */
static void td_even(int *v, int n) {
    int i, m = 0, d = 0;
    for (i = 1; i < n; i++) m += v[i];
    m = td_div(m, (unsigned)n - 1);
    for (i = 1; i < n; i++) { v[i] -= m; d += TD_ABS(v[i]); }
    d = td_div(d, (unsigned)n - 1) + 1;
    for (i = 1; i < n; i++) { v[i] = td_div(v[i] * 256, (unsigned)d); if (v[i] > 1024) v[i] = 1024; if (v[i] < -1024) v[i] = -1024; }
}

/* Which of the first `bar` beats starts the bars: where the bass is loud and the notes change, over the first beats. */
static int td_first(const struct td *t, const int *beat, int n, int bar, int *work) {
    int *level = work, *change = work + TD_BEATS, b, k, i, best = -0x7FFFFFFF, at = 0, pools = t->pooled / TD_POOL;
    if (n > TD_BEATS) n = TD_BEATS;
    while (n > 2 && t->colour && (beat[n - 1] + TD_POOL / 2) / TD_POOL > pools) n--;
    if (n <= 2 * bar) return 0;
    for (k = 1; k < n - 1; k++) {
        int s = 0;
        for (i = beat[k]; i < beat[k] + 10; i++) s += t->low[i < t->n ? i : t->n - 1];
        level[k] = s;
        change[k] = 0;
        if (t->colour) {
            int a = (beat[k - 1] + TD_POOL / 2) / TD_POOL + 1, m = (beat[k] + TD_POOL / 2) / TD_POOL, e = (beat[k + 1] + TD_POOL / 2) / TD_POOL, p;
            if (m - a < 1 || e - m < 2) continue;
            for (p = 0; p < TD_PITCHES; p++) {
                int u = 0, v = 0;
                for (i = a; i < m; i++) u += t->colour[i * TD_PITCHES + p];
                for (i = m + 1; i < e; i++) v += t->colour[i * TD_PITCHES + p];
                u = td_div(u * 16, (unsigned)(m - a)) - td_div(v * 16, (unsigned)(e - m - 1));
                change[k] += TD_ABS(u);
            }
        }
    }
    td_even(level, n - 1);
    td_even(change, n - 1);
    for (b = 0; b < bar; b++) {
        int s = 0, c = 0;
        for (k = b ? b : bar; k < n - 1; k += bar, c++) s += level[k] + change[k];
        if (c && (s = td_div(s, (unsigned)c)) > best) { best = s; at = b; }
    }
    return at;
}
#endif
