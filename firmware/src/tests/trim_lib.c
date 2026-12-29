/* The trim's detector as a library, for the Python that measures it on recordings (src/tests/trim_measure.py). */
#include <stdlib.h>
#include "trim/detect.h"
struct lib { struct td t; int acf[TD_ACF]; };
struct lib *tl_open(const short *x, int n) {
    struct lib *l = malloc(sizeof *l);
    int max = n / TD_HOP + 1;
    unsigned char *m = malloc(4 * (size_t)max + TD_COLOURS * TD_PITCHES);
    td_begin(&l->t, m, m + max, m + 2 * max, m + 3 * max, m + 4 * max, max);
    td_feed(&l->t, x, n);
    return l;
}
void tl_close(struct lib *l) { free(l->t.rise); free(l); }
int tl_frames(struct lib *l) { return l->t.n; }
const unsigned char *tl_rise(struct lib *l) { return l->t.rise; }
const unsigned char *tl_low(struct lib *l) { return l->t.low; }
int tl_tempo(struct lib *l, int from, int near) { return td_tempo(&l->t, from, near, l->acf); }
int tl_follow(struct lib *l, int from, int first, int p, int *beat, int most) { return td_follow(&l->t, from, first, p, beat, most, l->acf); }
int tl_first(struct lib *l, const int *beat, int n, int bar) { return td_first(&l->t, beat, n, bar, l->acf); }
int tl_sound(struct lib *l, int more, int *last, int *level) { return td_sound(&l->t, more, last, level, l->acf); }
int tl_reach(const short *x, int n, int level) { return td_reach(x, n, level); }
