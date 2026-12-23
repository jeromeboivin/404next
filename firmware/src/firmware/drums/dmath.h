/* 404Next drums: the maths the voices need, in single precision, without a library. Compiled for the SP-404 (the
   SH-2A's FPU) and on the host (src/tests), with the same results to the last bits that matter.
   The FPU flushes denormals to zero (FPSCR.DN is always 1 on an SH-2A). */
#ifndef DMATH_H
#define DMATH_H

#define DM_INLINE static inline __attribute__((always_inline))

typedef unsigned int u32;

DM_INLINE float dm_abs(float x) { return __builtin_fabsf(x); }
DM_INLINE float dm_sqrt(float x) { return __builtin_sqrtf(x); }
DM_INLINE float dm_min(float a, float b) { return a < b ? a : b; }
DM_INLINE float dm_max(float a, float b) { return a > b ? a : b; }
DM_INLINE float dm_clamp(float x, float lo, float hi) { return dm_min(dm_max(x, lo), hi); }
DM_INLINE float dm_bits(u32 b) { union { u32 u; float f; } v; v.u = b; return v.f; }

/* sin(2 pi x), x in -0.5..0.5 (cycles). With t = x (0.5 - |x|), the sine is t P(|t|) over the whole cycle: the
   parabola has the sine's symmetries, so nothing is folded. 2e-7 of the value. */
DM_INLINE float dm_sin1(float x) {
    float t = x * (0.5f - dm_abs(x)), u = dm_abs(t);
    return t * (12.566368f + u * (50.26688556f + u * (71.27498572f + u * 55.42057167f)));
}

/* 2^x - 1 for |x| <= 0.5, exact as x goes to 0: decay steps are 1e-5 and less. */
DM_INLINE float dm_exp2m1(float x) {
    return x * (0.6931471879f + x * (0.240226498f + x * (0.05550357432f + x * (0.009618237207f +
           x * (0.001339073603f + x * 0.00015403605f)))));
}

/* 2^x, for x in -126..127 (clamped). */
DM_INLINE float dm_exp2(float x) {
    int i;
    x = dm_clamp(x, -126.0f, 127.0f);
    i = (int)(x + (x < 0.0f ? -0.5f : 0.5f));
    return dm_bits((u32)(i + 127) << 23) * (1.0f + dm_exp2m1(x - (float)i));
}
/* log2 x, x > 0: 3e-7. */
DM_INLINE float dm_log2(float x) {
    union { u32 u; float f; } v;
    int e;
    float t, y;
    v.f = x;
    e = (int)((v.u - 0x3F3504F3u) >> 23);                     /* the mantissa in 0.707..1.414 */
    if (v.u < 0x3F3504F3u) e -= 512;
    v.u -= (u32)e << 23;
    t = (v.f - 1.0f) / (v.f + 1.0f);
    y = t * t;
    return (float)e + t * (2.885390082f + y * (0.9617966939f + y * (0.5770780164f + y * 0.4121985831f)));
}
#define DM_LOG2_10 3.321928095f
#define DM_LOG2_E  1.442695041f
DM_INLINE float dm_exp10(float x) { return dm_exp2(x * DM_LOG2_10); }
DM_INLINE float dm_exp(float x) { return dm_exp2(x * DM_LOG2_E); }

/* A phase is a u32, a whole turn being 2^32: it wraps by itself, and as an int it is -0.5..0.5 of a turn. */
#define DM_TURN 4294967296.0f
DM_INLINE float dm_phase(u32 p) { return (float)(int)p * (1.0f / DM_TURN); }
DM_INLINE u32 dm_turns(float w) { return (u32)(int)(w * DM_TURN); }          /* w in 0..0.49 */

/* Noise: a 32-bit linear congruential generator, its whole word as a number in -1..1. */
DM_INLINE float dm_noise(u32 *s) {
    *s = *s * 1664525u + 1013904223u;
    return (float)(int)*s * (1.0f / 2147483648.0f);
}

#endif
