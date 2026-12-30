/* The trim's detector as a library, for the Python that measures it on recordings (src/tests/trim_measure.py). */
#include <stdlib.h>
#include "trim/bars.h"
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
int tl_follow(struct lib *l, int from, int first, int p, int *beat, int most) { return td_follow(&l->t, from, from, first, p, beat, most, l->acf); }
int tl_first(struct lib *l, const int *beat, int n, int bar) { return td_first(&l->t, beat, n, bar, l->acf); }
int tl_sound(struct lib *l, int more, int *last, int *level) { return td_sound(&l->t, more, last, level, l->acf); }
int tl_reach(const short *x, int n, int level) { return td_reach(x, n, level); }
int tl_sure(struct lib *l) { return l->t.sure; }
/* and the page's logic (trim/bars.h): the sample read as the page reads it, then what the owner does */
struct tr *tp_open(const short *x, int n, int hint, int hintlen, int bar) {
    struct tr *t = malloc(sizeof *t);
    static const short none[1024];
    int total = n / TD_HOP, max = total + 16, i;
    tr_begin(t, malloc(4 * (size_t)max + TD_COLOURS * TD_PITCHES), max, total, hint, hintlen);
    t->bar = bar;
    for (i = 0; i < n; i += 2048) { td_feed(&t->d, x + i, n - i < 2048 ? n - i : 2048); tr_look(t, 0); }
    td_feed(&t->d, none, 1024);
    tr_look(t, 1);
    return t;
}
void tp_close(struct tr *t) { free(t->d.rise); free(t); }
void tp_mark(struct tr *t, int at) { tr_mark(t, at); }
void tp_twice(struct tr *t, int faster) { tr_twice(t, faster); }
void tp_move(struct tr *t, int beats) { tr_move(t, beats); }
void tp_bars(struct tr *t, int sel) { tr_bars(t, sel); }
int tp_points(struct tr *t, int *a, int *b) { return tr_points(t, a, b); }
int tp_sel(struct tr *t) { return tr_list[t->sel]; }
int tp_p(struct tr *t) { return t->p; }
void tp_tap(struct tr *t, int when, int at) { tr_tap(t, when, at); }
