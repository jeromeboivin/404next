/* 404Next trim: what the page knows of a sample as it is read, and what the owner's knobs and buttons do to it: the beats,
   the start, the number of bars and the end. No hardware here: trim.c reads the card and calls these from one task (the
   tick); src/tests/test_trim.c does from a table. Places are in frames of 110 samples at 22,050 Hz (detect.h). */
#ifndef TRIM_BARS_H
#define TRIM_BARS_H
#include "detect.h"

enum { TR_BEATS = 2400, TR_LIST = 13, TR_OFF = 0, TR_FOUR = 4, TR_TAPS = 8,
       TR_FIRST = 3000,                              /* frames read before the first look: 15 s */
       TR_PMIN = 600, TR_PMAX = 5600 };              /* a beat's length, halved or doubled or tapped: 320 to 34 BPM */
static const unsigned char tr_list[TR_LIST] = { 0, 1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 64, 128 };      /* bars; 0 OFF */

struct tr {
    struct td d;
    int total;                   /* frames in what is read, once all of it is */
    int hint, hintlen;           /* the pad's own start, if it has one, and its length: -1 */
    int done, look;              /* all is read; frames at the next look */
    int first, last, level;      /* the sound without its silence, once done (td_sound) */
    int p, own;                  /* the beat's length, 0 none; the owner gave it */
    int heard, even;             /* the reading found a beat; nothing did, near the owner's tempo either: the beats are even */
    int slow;                    /* how many times the owner halved the tempo the beats are followed at (-: doubled) */
    int bar;                     /* 3 or 4 beats */
    int n, s, start;             /* beats; the start's, and its place, -1 none yet */
    int off;                     /* the start's distance from its beat: the end is as far from its own */
    int touched;                 /* the start is the owner's */
    int sel, chosen;             /* the bars, in tr_list; the owner chose them */
    int adj, more;               /* the end's move, in beats; dB on td_sound's level */
    int taps, tapt[TR_TAPS], tapped;     /* when, in frames of sound played; where the first was */
    int work[TD_ACF], beat[TR_BEATS];
};

static int tr_abs(int v) { return v < 0 ? -v : v; }

static void tr_begin(struct tr *t, unsigned char *mem, int max, int total, int hint, int hintlen) {
    td_begin(&t->d, mem, mem + max, mem + 2 * max, mem + 3 * max, mem + 4 * max, max);
    t->total = total; t->hint = hint; t->hintlen = hintlen;
    t->done = t->first = t->level = t->p = t->own = t->heard = t->even = t->slow = t->n = t->s = t->touched = t->sel = t->chosen = t->adj = t->more = t->taps = t->tapped = 0;
    t->last = total;
    t->look = TR_FIRST;
    t->bar = 4;
    t->start = -1;
}

/* A beat's length at the end of what is known, or at its start: the last or first four, in 1/4 frames */
static int tr_step(const struct tr *t, int end) {
    int k = t->n - 1 < 4 ? t->n - 1 : 4;
    if (k < 1) return t->p >> 2;
    return td_div((end ? t->beat[t->n - 1] - t->beat[t->n - 1 - k] : t->beat[k] - t->beat[0]) * 4, (unsigned)k);
}
static int tr_near(const struct tr *t, int at) {
    int k, best = 0;
    for (k = 1; k < t->n; k++) if (tr_abs(t->beat[k] - at) < tr_abs(t->beat[best] - at)) best = k;
    return best;
}

/* The beats, again: through the start, if there is one. A sample cut to its beats has none found on its very first and
   last sample: those are added. A start that is the owner's stays where it is. At a tempo that was halved, the beats are
   every second one of those before: followed on their own, they go over to the snares in between when those are louder.
   In a sound without a beat there is nothing to follow: they are the owner's tempo, through the start. */
static void tr_follow(struct tr *t) {
    int q, k, a = t->start - 5, slow = t->slow > 0 ? t->slow : 0, p = t->p >> slow;
    if (a < 0) a = 0;
    t->n = t->s = 0;
    if (!t->p) return;
    if (t->even) {
        a = (t->start < 0 ? t->tapped : t->start - t->off) * 16;
        for (a -= td_div(a, (unsigned)t->p) * t->p; t->n < TR_BEATS - 16 && a >> 4 < t->d.n; a += t->p) t->beat[t->n++] = a >> 4;
        if (t->n < 2) t->n = 0;
        else if (t->start >= 0) { t->s = tr_near(t, t->start); t->off = t->start - t->beat[t->s]; }
        return;
    }
    k = t->start >= 0 && tr_abs(t->off) < 6 && a + 11 < t->d.n - (p >> 4);
    t->n = td_follow(&t->d, 0, a, k ? 11 : 0, p, t->beat, TR_BEATS - 16, t->work);
    if (slow && t->n) {
        for (q = 0, k = tr_near(t, t->start < 0 ? 0 : t->start) & ((1 << slow) - 1); k < t->n; k += 1 << slow) t->beat[q++] = t->beat[k];
        t->n = q;
    }
    if (t->n < 2) { t->n = 0; return; }
    for (k = 0, q = tr_step(t, 0); k < 4 && t->beat[0] * 4 >= q - (q >> 3) && t->beat[0]; k++) {
        int i, b = t->beat[0] - (q >> 2);
        for (i = t->n++; i > 0; i--) t->beat[i] = t->beat[i - 1];
        t->beat[0] = b < 0 ? 0 : b;
    }
    if (t->done)
        for (k = 0, q = tr_step(t, 1); k < 8 && t->beat[t->n - 1] < t->total && t->beat[t->n - 1] * 4 + q <= t->total * 4 + (q >> 3); k++) {
            int b = t->beat[t->n - 1] + (q >> 2);
            t->beat[t->n++] = b > t->total ? t->total : b;
        }
    if (t->start >= 0) { t->s = tr_near(t, t->start); t->off = t->start - t->beat[t->s]; }
}

/* Beats from beat k to the sample's end: as counted, or as the tempo has it while it is still read. The last bar may be
   silent at its end, not from its start. */
static int tr_left(const struct tr *t, int k) {
    int e = t->n - 1, q;
    if (!t->done) return t->p ? td_div((t->total - t->beat[k]) * 16 + (t->p >> 3), (unsigned)t->p) : 0;
    q = tr_step(t, 1);
    while (e - t->bar > k && t->beat[e - t->bar] * 4 + (q >> 1) >= t->last * 4) e -= t->bar;
    if (t->beat[e] + t->off > t->total + (q >> 5)) e--;      /* the end is as far after its beat as the start */
    return e - k;
}
static int tr_cap(const struct tr *t, int beats) {   /* the most bars of the list in so many beats */
    int i = TR_LIST - 1;
    while (i && tr_list[i] * t->bar > beats) i--;
    return i;
}
static int tr_fit(const struct tr *t) { return t->p && t->n ? tr_cap(t, tr_left(t, t->s) - t->adj) : TR_OFF; }

static int tr_end(const struct tr *t) { return t->s + tr_list[t->sel] * t->bar + t->adj; }
/* Beats that further reading won't move */
static int tr_known(const struct tr *t) {
    int k = t->n - 1;
    if (!t->done) while (k > 0 && t->beat[k] * 16 > t->d.n * 16 - 3 * t->p) k--;
    return k;
}
static int tr_ready(const struct tr *t) {
    if (t->sel == TR_OFF) return t->done;
    return t->p && t->start >= 0 && tr_end(t) <= tr_known(t);
}
/* What the reading has done of what the bars shown need, 0..99 */
static int tr_percent(const struct tr *t) {
    int need = t->total, v;
    if (!t->p && !t->chosen && need > TR_FIRST) need = TR_FIRST;
    else if (t->sel && t->p) {
        v = (t->start < 0 ? 0 : t->start) + (((tr_list[t->sel] * t->bar + t->adj + 4) * t->p) >> 4);
        if (v < need) need = v;
        if (need < TR_FIRST && t->total >= TR_FIRST) need = TR_FIRST;
    }
    v = td_div(t->d.n * 100, (unsigned)need + 1);
    return v > 99 ? 99 : v;
}

static void tr_clamp(struct tr *t) {
    int fit = tr_fit(t);
    if (t->sel > fit) t->sel = fit;
    if (t->sel && tr_end(t) <= t->s) t->adj = 1 - tr_list[t->sel] * t->bar;
    if (t->sel && t->done && tr_end(t) > t->n - 1) t->adj = t->n - 1 - t->s - tr_list[t->sel] * t->bar;
}

/* A start chosen by ear: the closest beat; or, off the beat by more than a quarter, the half between two. The beats then
   stay where the music has them. */
static void tr_ear(struct tr *t, int at) {
    int k, o, d;
    if (t->n < 2) return;
    k = tr_near(t, at);
    d = at - t->beat[k];
    o = d < 0 ? k - 1 : k + 1;
    t->start = t->beat[k];
    t->off = 0;
    if (o >= 0 && o < t->n && tr_abs(d) * 4 > tr_abs(t->beat[o] - t->beat[k])) {
        t->start = (t->beat[k] + t->beat[o]) >> 1;
        t->off = t->start - t->beat[k];
    }
    t->s = k;
}

/* A start, and a number of bars, that nobody chose: from the pad's own points, or the first bar's first beat. */
static void tr_propose(struct tr *t) {
    int k, a, b, left;
    t->start = -1;
    t->off = 0;
    tr_follow(t);
    if (!t->n) return;
    if (t->hint >= 0) tr_ear(t, t->hint);
    else {
        for (a = 0; a < t->n - 1 && t->beat[a] < t->first - 4; a++) ;
        k = td_first(&t->d, t->beat + a, t->n - a, t->bar, t->work) + a;
        b = tr_left(t, a);                           /* a short sample more likely starts where it starts */
        if (k >= t->n || (b <= 17 * t->bar && tr_cap(t, b) > tr_cap(t, tr_left(t, k)))) k = a;
        t->start = t->beat[k];
        t->s = k;
    }
    if (t->chosen) return;
    left = tr_left(t, t->s);
    t->sel = left <= 17 * t->bar ? tr_cap(t, left) : TR_FOUR;
    if (t->hintlen > 0)                              /* what the pad has, if that is a number of bars */
        for (k = 1; k < TR_LIST && k <= tr_cap(t, left); k++) {
            b = t->s + tr_list[k] * t->bar;          /* by the beats: over 128 bars the tempo alone isn't exact enough */
            b = (b < t->n ? (t->beat[b] - t->beat[t->s]) * 16 : (b - t->s) * t->p) - t->hintlen * 16;
            if (tr_abs(b) * 2 < t->p) t->sel = k;
        }
}

/* The tempo the owner tapped, p: the sound around `from` makes it exact, if it has a beat. In noise it would only make it
   another one. */
static void tr_own(struct tr *t, int from, int p) {
    int q = td_tempo(&t->d, from, p > TD_MAXP ? p >> 1 : p < TD_MINP ? p << 1 : p, t->work);
    t->even = !t->heard && t->d.sure < TD_SURE;
    t->p = q && !t->even && p >= TD_MINP && p <= TD_MAXP ? q : p;
}

/* After more was read, or all: the first tempo at 15 s, the second and last at 30, the beats each time it has doubled. */
static void tr_look(struct tr *t, int done) {
    int was = t->done, p;
    if (!done && t->d.n < t->look) return;
    if (was) return;
    t->done = done;
    if (done) {
        if (t->d.n < t->total) t->total = t->d.n;
        t->first = td_sound(&t->d, t->more, &t->last, &t->level, t->work);
    }
    if (!t->own && (t->look <= 2 * TR_FIRST || !t->p)) {
        p = td_tempo(&t->d, 0, t->touched || t->chosen ? t->p : 0, t->work);
        if (t->d.sure >= TD_SURE || !p) t->p = p;
        if (t->d.sure < TD_SURE && !t->touched && !t->chosen) t->p = 0;
        t->heard = t->p != 0;
    } else if (t->even && t->look <= 2 * TR_FIRST) {     /* tapped before there was enough to find a beat in */
        td_tempo(&t->d, 0, 0, t->work);
        t->heard = t->d.sure >= TD_SURE;
        tr_own(t, 0, t->p);
        if (!t->even) t->slow = 0;
    }
    while (t->look <= t->d.n) t->look *= 2;
    if (t->touched) tr_follow(t); else tr_propose(t);
    if (done && t->n && tr_left(t, t->s) < t->bar) t->sel = TR_OFF;
    if (done || t->n) tr_clamp(t);
}

/* ---------------------------------------------------------------- the owner's */

static void tr_mark(struct tr *t, int at) {
    if (t->n < 2) return;
    tr_ear(t, at);
    t->touched = 1;
    t->adj = 0;
    if (!t->sel) { t->sel = TR_FOUR; t->chosen = 1; }
    tr_clamp(t);
}
static void tr_move(struct tr *t, int beats) {
    int k = t->s + beats, left;
    if (!t->n || t->start < 0) return;
    if (k > t->n - 2) k = t->n - 2;
    if (k < 0) k = 0;
    if (k > t->s && t->sel) {                        /* the end goes with it: as far as there is an end */
        left = tr_left(t, t->s) - (tr_end(t) - t->s);
        if (k - t->s > left) k = t->s + (left > 0 ? left : 0);
    }
    while (t->beat[k] + t->off < 0) k++;
    t->s = k;
    t->start = t->beat[k] + t->off;
    t->touched = 1;
}
static void tr_bars(struct tr *t, int sel) {
    if (t->done || t->n) { t->sel = sel; t->chosen = 1; t->adj = 0; tr_clamp(t); }
}
static void tr_adjust(struct tr *t, int by) {
    if (t->sel) { t->adj += by; tr_clamp(t); }
    else {
        t->more += by;
        if (t->more > 24) t->more = 24;
        if (t->more < -24) t->more = -24;
        if (t->done) t->first = td_sound(&t->d, t->more, &t->last, &t->level, t->work);
    }
}
static void tr_beatsabar(struct tr *t, int bar) {
    if (bar == t->bar) return;
    t->bar = bar;
    t->adj = 0;
    if (!t->touched && t->p) tr_propose(t);
    if (t->n) tr_clamp(t);
}
static void tr_twice(struct tr *t, int faster) {
    int p = faster ? t->p >> 1 : t->p << 1;
    if (!t->p || p < TR_PMIN || p > TR_PMAX) return;
    t->p = p;
    t->slow += faster ? -1 : 1;
    t->own = t->touched = 1;
    t->adj = 0;
    tr_follow(t);
    tr_clamp(t);
}
/* A tap: `when`, in frames of sound played since anything; `at`, the place that was heard. From the fourth on they are
   the tempo, which a sound with a beat then makes exact. */
static void tr_tap(struct tr *t, int when, int at) {
    int i, p, q, even = t->even;
    if (t->taps && (when - t->tapt[t->taps - 1] > 500 || when <= t->tapt[t->taps - 1])) t->taps = 0;
    if (t->taps == TR_TAPS) { for (i = 1; i < TR_TAPS; i++) t->tapt[i - 1] = t->tapt[i]; t->taps--; }
    if (!t->taps) t->tapped = at;
    t->tapt[t->taps++] = when;
    if (t->taps < 4) return;
    p = td_div((when - t->tapt[0]) * 16, (unsigned)t->taps - 1);
    if (p < TR_PMIN || p > TR_PMAX) return;
    q = t->p >> (t->slow > 0 ? t->slow : 0);
    tr_own(t, at < t->d.n - TD_WINDOW / 2 ? at : 0, p);
    t->slow = t->n && !even && tr_abs(t->p - 2 * q) < q >> 3;    /* half of what was found */
    t->own = 1;
    t->adj = 0;
    if (t->start < 0) { t->start = t->tapped; t->off = 0; }
    tr_follow(t);
    if (!t->n) return;
    t->touched = 1;
    if (!t->sel) { t->sel = TR_FOUR; t->chosen = 1; }
    tr_clamp(t);
}

/* The points, in frames; 0 while there are none. Both go before their beats by as much, so the length stays. */
static int tr_points(const struct tr *t, int *a, int *b) {
    int lead;
    if (!tr_ready(t)) return 0;
    if (!t->sel) { *a = t->first; *b = t->last; return t->last > t->first; }
    *a = t->start; *b = t->beat[tr_end(t)] + t->off;
    if (*b > t->total) *b = t->total;
    lead = *a < TD_LEAD ? *a : TD_LEAD;
    *a -= lead; *b -= lead;
    return *b > *a;
}
/* BPM x 10: over the loop, or the beat's */
static int tr_bpm(const struct tr *t) {
    int v, a, b;
    if (!t->p) return 0;
    v = td_div(1924364 + (t->p >> 1), (unsigned)t->p);                       /* 600 x 22050 / 110 x 16 */
    if (t->sel && tr_points(t, &a, &b)) v = td_div((tr_end(t) - t->s) * 120273 + ((b - a) >> 1), (unsigned)(b - a));
    return v;
}
#endif
