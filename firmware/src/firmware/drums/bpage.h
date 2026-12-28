/* 404Next drums: the bass side of the page (docs/plans/bass-milestone.md). Part of drums.c: its keys, knobs, lights and
   words while LO-FI is lit, or held. The sound is in bass.h, the lines in bline.h. UI task; integers only.

   Tapping LO-FI goes to the other side; while it is held the 16 keys play the bass, from either side. While writing, the
   keys are the 16 steps, and what is held with a step or a knob says what changes. */
#ifndef BASS_PAGE_H
#define BASS_PAGE_H

#define BTN_LOFI   37
#define LED_LOFI   13
#define BL_QUIET   4             /* 100 ms ticks a note heard while stopped lasts */

static const char bl_path[] = "/404NEXT/BASS.BIN";
static const char t_on[] = "ON", t_off[] = "OFF";

static struct {
    int side;                    /* 1: the bass's */
    int lofi;                    /* LO-FI, held, was used for something: its release changes no side */
    int step, used;              /* the step key held (-1 none), and whether something used it */
    int note, base;              /* the last note played, what the next step gets; the first key's */
    int hear;                    /* ticks to the end of a note given to hear, 0 none */
    int n;                       /* the keys held that play, in order */
    u8 held[4];
    volatile int dirty;          /* ms since a change not saved yet, 0 none */
} bp;

static struct bl_line *b_line(void) { return &BB.line[E.pat & 15]; }
static struct bl_step *b_step(void) { return bp.step >= 0 && b_line()->step[bp.step].note ? &b_line()->step[bp.step] : 0; }
static struct bv_set *b_set(void) { return &BB.set[b_line()->sound & 15]; }
static int b_here(void) { return bp.side || R_HELD(BTN_LOFI); }
static void b_changed(void) { bp.dirty = 1; }
static int b_percent(int v) { return (v * 100 + 63) >> 7; }

/* A note's name: C-2, and a dot for a sharp. */
static const char *b_name(int note) {
    static const char name[12][3] = { "C", "C.", "D", "D.", "E", "F", "F.", "G", "G.", "A", "A.", "B" };
    int o = -1, i = 0;
    while (note >= 12) { note -= 12; o++; }
    u.txt[i++] = name[note][0];
    if (name[note][1]) u.txt[i++] = '.';
    u.txt[i++] = '-'; u.txt[i++] = (char)('0' + o); u.txt[i] = 0;
    return u.txt;
}
/* Two letters and a digit. */
static const char *b_word(const char *w, int digit) {
    u.txt[0] = w[0]; u.txt[1] = w[1]; u.txt[2] = (char)('0' + digit); u.txt[3] = 0;
    return u.txt;
}

/* A note to hear while the pattern is stopped. */
static void b_hear(int note, int hot) {
    if (E.playing) return;
    put(C_BASS, note, hot);
    bp.hear = BL_QUIET;
}

/* ---- the keyboard: one note at a time, the last key's; let go, it goes back to one still held */
static void b_play(int k) {
    int punch = E.playing && (R_HELD(BTN_FUNC) || R_HELD(BTN_REC));
    bp.note = bp.base + k;
    if (bp.n == 4) { bp.held[0] = bp.held[1]; bp.held[1] = bp.held[2]; bp.held[2] = bp.held[3]; bp.n = 3; }
    bp.held[bp.n++] = (u8)k;
    bp.hear = 0;
    put(punch ? C_BPUNCH : C_BASS, bp.note, R_HELD(BTN_ACC));
    if (R_HELD(BTN_REC)) u.recused = 1;
    say(b_name(bp.note));
}
static void b_release(int k) {
    int i, last = bp.n && bp.held[bp.n - 1] == k;
    for (i = 0; i < bp.n && bp.held[i] != k; i++) ;
    if (i == bp.n) return;
    for (bp.n--; i < bp.n; i++) bp.held[i] = bp.held[i + 1];
    if (!last) return;
    if (bp.n) { bp.note = bp.base + bp.held[bp.n - 1]; put(C_BASS, bp.note, 0); }
    else put(C_BASS, 0, 0);
}
static void b_silence(void) { bp.n = 0; bp.hear = 0; put(C_BASS, 0, 0); }

static void b_choose(int k) {
    if (R_HELD(BTN_DEL)) copy(&BB.set[k], &bv_kit[k].set, sizeof BB.set[k]);
    b_line()->sound = (u8)k;
    put(C_BTOUCH, 0, 0);
    b_changed();
    b_hear(bp.note, 0);
    say(bv_kit[k].name);
}

/* A step's key, while writing. */
static void b_write(int k) {
    struct bl_line *l = b_line();
    struct bl_step *x = &l->step[k], *h = b_step();
    int i;
    if (R_HELD(BTN_LENGTH)) { if (x->note) { x->flags ^= BL_SLIDE; b_changed(); } return; }
    if (R_HELD(BTN_ACC)) { if (x->note) { x->flags ^= BL_ACCENT; b_changed(); } return; }
    if (R_HELD(BTN_DEL)) { x->note = 0; b_changed(); say(t_clr); return; }
    if (h && k > bp.step) {                       /* the note held goes on to the end of this one */
        for (i = bp.step + 1; i <= k; i++) l->step[i].note = 0;
        h->len = (u8)(k - bp.step + 1);
        bp.used = 1; b_changed(); say(num('N', h->len));
        return;
    }
    bp.step = k;
    bp.used = !x->note;
    if (x->note) return;
    x->len = 1; x->flags = 0; x->chance = 100;
    x->note = (u8)bp.note;                        /* last: it may play at once */
    b_changed();
    b_hear(bp.note, 0);
}

static void b_down(int k) {
    if (R_HELD(BTN_LOFI)) { bp.lofi = 1; b_play(k); }
    else if (R_HELD(BTN_EXT)) b_choose(k);
    else if (u.write && !R_HELD(BTN_FUNC) && !(R_HELD(BTN_REC) && E.playing)) b_write(k);
    else if (!R_HELD(BTN_DEL)) b_play(k);
}
static void b_up(int k) {
    b_release(k);
    if (k != bp.step) return;
    if (!bp.used && b_line()->step[k].note) { b_line()->step[k].note = 0; b_changed(); }
    bp.step = -1;
}

/* ---- the knobs, 0..127, taken as they are */
static void b_knob(int id, int v) {
    static const char wave[BW_N][3] = { "SA", "SQ", "TR", "SI", "SU" };
    struct bv_set *t = b_set();
    struct bl_step *x = b_step();
    int i = -1, c = 0, n;
    if (R_HELD(BTN_LENGTH)) { if (id != KNOB_CTRL1) return; i = BV_GLIDE; c = 'G'; }
    else if (R_HELD(BTN_ACC)) { if (id != KNOB_CTRL1) return; i = BV_ACC; c = 'A'; }
    else if (R_HELD(BTN_EXT)) {
        if (id == KNOB_CTRL1 || (id == KNOB_CTRL2 && t->v[BV_W1] != BW_SUPER)) {
            i = id == KNOB_CTRL1 ? BV_W1 : BV_W2;
            n = (v * 5) >> 7;
            c = t->v[i] != n;
            t->v[i] = (u8)n;
            if (c) { put(C_BTOUCH, 0, 0); b_changed(); b_hear(bp.note, 0); }
            say(i == BV_W1 ? b_word(wave[n], 1) : n ? b_word(wave[n - 1], 2) : b_word("OF", 2));
            return;
        }
        i = id == KNOB_CTRL2 ? BV_SPREAD : BV_SUB; c = id == KNOB_CTRL2 ? 'S' : 'U';
    } else if (R_HELD(BTN_FUNC)) {
        i = id == KNOB_CTRL1 ? BV_DEC : id == KNOB_CTRL2 ? BV_ENV : BV_DRIVE;
        c = id == KNOB_CTRL1 ? 'D' : id == KNOB_CTRL2 ? 'E' : 'O';
    } else if (R_HELD(BTN_LOFI) && id == KNOB_CTRL1) {
        bp.lofi = 1;
        bp.base = BL_LOW + 12 * (v >> 5);
        say(b_name(bp.base));
        return;
    } else if (x) {
        if (id == KNOB_CTRL1) {                  /* from an octave under the first key to 15 semitones over it */
            n = bp.base - 12 + ((v * 28) >> 7);
            if (n < BL_LOW) n = BL_LOW;
            i = x->note != n;
            x->note = (u8)n; bp.note = n;
            if (i) b_hear(n, x->flags & BL_ACCENT);
            say(b_name(n));
        } else if (id == KNOB_CTRL3) { x->chance = (u8)((v * 101) >> 7); say(num('P', x->chance)); }
        else return;
        bp.used = 1; b_changed();
        return;
    } else if (id == KNOB_CTRL3) { BB.level = (u8)v; b_changed(); say(num('L', b_percent(v))); return; }
    else { i = id == KNOB_CTRL1 ? BV_CUT : BV_RES; c = id == KNOB_CTRL1 ? 'F' : 'R'; }
    t->v[i] = (u8)v;
    put(C_BTOUCH, 0, 0);
    b_changed();
    say(num(c, b_percent(v)));
}

/* ---- the lights of the 16 keys: 0, 1, 2 blinking; pos: the step playing, -1 none */
static int b_light(int i, int pos) {
    const struct bl_step *x = &b_line()->step[i], *h = b_step();
    int v, n;
    if (R_HELD(BTN_EXT)) return i == (b_line()->sound & 15);
    if (!u.write || R_HELD(BTN_LOFI)) {
        n = E.bass.now;                          /* the one that sounds, or, stopped, the last one played */
        if (!n && !E.playing) n = bp.note;
        return n == bp.base + i;
    }
    if (h) return i >= bp.step && i < bp.step + h->len;
    v = x->note && (!R_HELD(BTN_LENGTH) || x->flags & BL_SLIDE) && (!R_HELD(BTN_ACC) || x->flags & BL_ACCENT);
    if (v && x->chance < 100 && !E.playing) v = 2;
    return i == pos ? !v : v;
}

static const char *b_shows(void) {
    const struct bl_step *x = b_step();
    return u.write ? b_name(x ? x->note : bp.note) : num('B', E.pat + 1);
}

/* Every 100 ms. */
static void b_refresh(void) {
    if (bp.hear && !--bp.hear && !bp.n) put(C_BASS, 0, 0);
}

/* ---- the card (tick) */
static void b_original(void) {
    int i;
    memset(&BB, 0, sizeof BB);
    BB.magic = BL_MAGIC;
    for (i = 0; i < BL_SOUNDS; i++) copy(&BB.set[i], &bv_kit[i].set, sizeof BB.set[i]);
    for (i = 0; i < DR_PATTERNS; i++) BB.line[i].sound = 4;
    BB.level = 100;
}
static void b_load(void) {
    int fd, n = 0, i, k;
    R_LOCK(14);
    fd = R_OPEN(bl_path, 1);
    if (fd >= 0) { n = R_READ(fd, &BB, sizeof BB); R_CLOSE(fd); }
    R_UNLOCK(14);
    if (n != (int)sizeof BB || BB.magic != BL_MAGIC) { b_original(); return; }
    for (i = 0; i < BL_SOUNDS; i++) {
        for (k = 0; k < BV_NSET; k++) BB.set[i].v[k] &= 127;
        if (BB.set[i].v[BV_W1] >= BW_N) BB.set[i].v[BV_W1] = 0;
        if (BB.set[i].v[BV_W2] > BW_SINE + 1) BB.set[i].v[BV_W2] = 0;
    }
    for (i = 0; i < DR_PATTERNS; i++) {
        BB.line[i].sound &= 15;
        for (k = 0; k < DR_STEPS; k++) {
            struct bl_step *x = &BB.line[i].step[k];
            if (x->note < BL_LOW || x->note > BL_HIGH) x->note = 0;
            if (!x->note) continue;
            if (!x->len || k + x->len > DR_STEPS) x->len = 1;
            if (x->chance > 100) x->chance = 100;
        }
    }
    if (BB.level > 127) BB.level = 127;
}
static void b_save(void) {
    int fd;
    R_LOCK(14);
    fd = R_CREATE(bl_path);
    if (fd >= 0) { R_WRITE(fd, &BB, sizeof BB); R_CLOSE(fd); }
    R_UNLOCK(14);
}

#endif
