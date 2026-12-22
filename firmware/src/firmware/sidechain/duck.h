/* 404Next: the sidechain's level detector and gain, in integers (no division, no floating point: the SH-2A build
   has neither in its library). Pure functions, shared by the extension (sidechain.c) and the host test
   (src/tests/test_sidechain.c). See docs/plans/sidechain-milestone.md.

   Levels are base-2 logarithms in Q16: 65536 is a factor of two, 6.02 dB. 0 dB is a full-scale sample played at
   pad level 127: the mixer gives it as 4064 (sample x 127 >> 10, 1.07's headroom for twelve voices), and the
   output stage brings that back to full scale.

   Settings, in the SP-404MKII's ranges:
   - thr 0..255: the key's level above which the target is turned down, -thr/4 dB (0: 0 dB, 255: -63.75 dB);
   - ratio 0..255: how far the target goes down for each dB the key is above the threshold: ratio/64 dB
     (64: one dB a dB; 255: down to silence);
   - rel 0..255: how fast the target comes back, a time constant of 10 ms x 2^(rel/32) (10 ms to 2.5 s);
   - gain 0..60: makeup gain on the target, gain/10 dB (0.0 to 6.0 dB).
   The attack is one block (32 frames, 0.73 ms), as the MKII gives no attack setting. */
#ifndef DUCK_H
#define DUCK_H

#define DUCK_ONE   16384             /* unity gain, Q14 */
#define DUCK_DB    10885             /* 1 dB in log2 Q16 */
#define DUCK_FULL  (15 << 16)        /* log2 of 32768 */
#define DUCK_MIXED (3 << 16)         /* the mixer's x 1/8 for a pad at level 127 (4064 for full scale), undone */
#define DUCK_DEEP  (16 << 16)        /* a reduction this deep is silence */
#define DUCK_TAU0  4755              /* 32 frames / 10 ms, Q16: the release's step at rel = 0 */

struct duck_set { unsigned char thr, ratio, rel, gain; };
struct duck {
    int thr, ratio, mk;              /* the threshold and makeup (log2 Q16), the ratio (x64) */
    int dec;                         /* the release's step each block, Q16 */
    int red;                         /* the reduction now, log2 Q16 (0 = none) */
};

/* 16384 x 2^(i/32), i = 0..32 */
static const unsigned short duck_exp_t[33] = {
    16384, 16743, 17109, 17484, 17867, 18258, 18658, 19066, 19484, 19911, 20347, 20792, 21247, 21713, 22188, 22674,
    23170, 23678, 24196, 24726, 25268, 25821, 26386, 26964, 27554, 28158, 28774, 29405, 30048, 30706, 31379, 32066,
    32768 };
/* 65536 x log2(1 + i/32), i = 0..32 */
static const unsigned duck_log_t[33] = {
    0, 2909, 5732, 8473, 11136, 13727, 16248, 18704, 21098, 23433, 25711, 27936, 30109, 32234, 34312, 36346, 38336,
    40286, 42196, 44068, 45904, 47705, 49472, 51207, 52911, 54584, 56229, 57845, 59434, 60997, 62534, 64047, 65536 };
/* 65536 x 2^(-i/32), i = 0..31 */
static const unsigned short duck_neg_t[32] = {
    65535, 64132, 62757, 61413, 60097, 58809, 57549, 56316, 55109, 53928, 52773, 51642, 50535, 49452, 48393, 47356,
    46341, 45348, 44376, 43425, 42495, 41584, 40693, 39821, 38968, 38133, 37316, 36516, 35734, 34968, 34219, 33486 };

/* log2(x) in Q16, x > 0 (within 0.01 dB); 0 for x = 0, which no threshold is below. */
static int duck_log2(unsigned x) {
    int e = 31, i;
    unsigned m;
    if (!x) return 0;
    while (!(x & 0x80000000u)) { x <<= 1; e--; }
    m = x << 1;                                       /* the mantissa's fraction, 32 bits */
    i = (int)(m >> 27);
    return (e << 16) + (int)(duck_log_t[i] + (((duck_log_t[i + 1] - duck_log_t[i]) * ((m >> 16) & 0x7FF)) >> 11));
}

/* 2^(y / 65536) in Q14, y <= 65536 (+6.02 dB); 0 below -14 (-84 dB). Exactly DUCK_ONE for y = 0. */
static unsigned duck_exp2(int y) {
    int n = y >> 16, i = (y >> 11) & 31;
    unsigned v = duck_exp_t[i] + (((duck_exp_t[i + 1] - duck_exp_t[i]) * (unsigned)(y & 0x7FF)) >> 11);
    if (n >= 0) return v << n;
    if (n < -14) return 0;
    return (v + (1u << (-n - 1))) >> -n;
}

/* The settings, as the block runs them. The UI task calls it; the audio interrupt only reads the words. */
static void duck_config(struct duck *d, const struct duck_set *s) {
    d->thr = DUCK_FULL - s->thr * (DUCK_DB / 4);
    d->ratio = s->ratio;
    d->mk = s->gain * 1089;                           /* DUCK_DB / 10, rounded: no division */
    d->dec = (int)((DUCK_TAU0 * (unsigned)duck_neg_t[s->rel & 31]) >> (16 + (s->rel >> 5)));
    if (d->dec < 1) d->dec = 1;
}

/* One block: the key's peak in it (as the mixer sums it), and the target's gain for it in Q14. */
static unsigned duck_block(struct duck *d, unsigned peak) {
    int over = duck_log2(peak) + DUCK_MIXED - d->thr, want = 0, r = d->red;
    if (over > 0 && d->ratio) want = d->ratio >= 255 ? DUCK_DEEP : (int)(((unsigned)over * (unsigned)d->ratio) >> 6);
    if (want > DUCK_DEEP) want = DUCK_DEEP;
    if (want >= r) r = want;                          /* attack: at once */
    else {                                            /* release: a fraction of the way back each block */
        r -= (((r >> 8) * d->dec) >> 8) + 1;
        if (r < want) r = want;
    }
    d->red = r;
    return duck_exp2(d->mk - r);
}

/* A voice's level word scaled by the gain; unchanged at DUCK_ONE. */
static unsigned duck_level(unsigned level, unsigned g) {
    return g == DUCK_ONE ? level : (level * g + DUCK_ONE / 2) >> 14;
}

/* The reduction now in whole dB, for the display. */
static int duck_db(const struct duck *d) {
    return (int)(((unsigned)(d->red >> 8) * 1541u) >> 16);
}

#endif
