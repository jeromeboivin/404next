/* The drums' metal and sections by themselves, for test_drums_extra.py, which writes extra_test.h: dx_kit, the sounds
   under test. */
#pragma GCC diagnostic ignored "-Wunused-function"
#include <stdlib.h>
#include "extra_test.h"

/* A section's hit, nb blocks (a multiple of 8) added to out, at a pitch, its decays len times as long. what: 1 its
   partials, 2 its noise, 3 both. */
void section_render(int i, float vel, float ratio, float len, int what, int nb, u32 seed, float *out) {
    static struct ps x; static struct px p;
    static float (*w)[2]; static struct ps_ready *r;
    const struct ps_sound *s = dx_kit[i][0].ps;
    int b;
    if (!w) { w = malloc(8192 * 8); r = malloc(sizeof *r + 8192 * 2 * 4); }
    px_begin(&p, s, w, r, 77u + (seed >> 16));
    while (!px_step(&p)) ;
    x.seed = seed;
    x.lenwant = x.nlenwant = len;
    ps_start(&x, s, r, what & 2 && s->loops ? (short *)(r + 1) : 0, vel);
    if (!(what & 1)) x.m = 0;
    x.level = 1.0f;
    x.want = ratio;
    for (b = 0; b < nb; b += 8) ps_render(&x, out + 4 * b, 8, 1.0f);
}

/* Metal's, m of the way from sound i to j, its oscillators from these phases (turns). */
void metal_render(int i, int j, float m, float vel, const double *phase, int nb, float *out) {
    static struct mt t;
    struct mt_sound mix;
    int k, b;
    __builtin_memset(&t, 0, sizeof t);
    mt_table();
    mt_blend(&mix, dx_kit[i][0].mt, dx_kit[j][0].mt, m);
    mt_derive(&t, &mix, 1.0f, 1.0f);
    mt_start(&t, vel);
    for (k = 0; k < 6; k++) t.ph[k] = (u32)(phase[k] * 4294967296.0);
    for (b = 0; b < nb && t.st; b += 8) mt_render(&t, out + 4 * b, 8);
}
