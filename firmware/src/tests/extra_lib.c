/* The drums' metal and sections by themselves, for test_drums_extra.py, which writes extra_test.h: dx_kit, the sounds
   under test. */
#pragma GCC diagnostic ignored "-Wunused-function"
#include <stdlib.h>
#include "extra_test.h"

/* A section's hit, nb blocks (a multiple of 8) added to out, at a pitch. what: 1 its partials, 2 its noise, 3 both. */
void section_render(int i, float vel, float ratio, int what, int nb, u32 seed, float *out) {
    static struct ps x; static struct px p;
    static float (*w)[2]; static struct ps_ready *r;
    const struct ps_sound *s = dx_kit[i][0].ps;
    int b;
    if (!w) { w = malloc(8192 * 8); r = malloc(sizeof *r + 8192 * 2 * 4); }
    px_begin(&p, s, w, r, 77u + (seed >> 16));
    while (!px_step(&p)) ;
    x.seed = seed;
    ps_start(&x, s, r, what & 2 && s->loops ? (short *)(r + 1) : 0, vel);
    if (!(what & 1)) x.m = 0;
    x.level = 1.0f;
    x.want = ratio;
    for (b = 0; b < nb; b += 8) ps_render(&x, out + 4 * b, 8, 1.0f);
}

/* Metal's, its oscillators from these phases (turns). */
void metal_render(int i, float vel, const double *phase, int nb, float *out) {
    static struct mt m;
    int k, b;
    __builtin_memset(&m, 0, sizeof m);
    mt_table();
    mt_derive(&m, dx_kit[i][0].mt, 1.0f);
    mt_start(&m, dx_kit[i][0].mt, vel);
    for (k = 0; k < 6; k++) m.ph[k] = (u32)(phase[k] * 4294967296.0);
    for (b = 0; b < nb && m.st; b += 8) mt_render(&m, out + 4 * b, 8);
}
