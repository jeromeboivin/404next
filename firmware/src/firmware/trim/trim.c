/* 404Next: the loop trim: a sample's start and end points on its beats, a whole number of bars apart, so that it loops.
   A plugin (../plugin.h). See docs/plans/loop-trim.md for what it does and why. The beats are detect.h's to find, and
   what the knobs do to them is bars.h's.

   The page, chosen in the host's menu (CUT), is about one pad at a time, the current one; another pad pressed takes its
   place, of any bank.
   - The pad plays from its start point, round and round, and stops. LOOP plays the seam: the last bar, then the first.
   - CTRL 3: the bars, or OFF, which only takes the silence off both ends. With SHIFT: 4 beats a bar, or 3.
   - CTRL 1: the start, by beats. CTRL 2: the end, by beats; at OFF, how much counts as silence. With SHIFT, CTRL 1 does
     nothing, which lets it be turned back, and CTRL 2 halves or doubles the tempo.
   - MARK while it plays: the start is the beat heard. TAP TEMPO while it plays, four times or more: the tempo.
   - REC stores the points on the pad, with the BPM measured and LOOP on (not at OFF). DEL then offers to delete what is
     outside them, and once more does it. CANCEL leaves; what wasn't stored is as it was.

   Tasks. event and refresh run in the UI task: they queue what is asked, and show what the tick last published (`now`).
   The tick has the sample's file, the detector and the player's ring; the audio interrupt (tp_mix) empties the ring. A
   tick lasts a slice while the page is on, so a press is answered within a few ms; the detector's longer steps call
   TD_PAUSE, which keeps the ring full. The pad's own record is not touched before REC, nor are 1.07's voices used.

   The file. 1.07 keeps a loaded pad's file open and won't open it twice, but a handle can be duplicated, as its own pad
   loader does. */
static void tp_pause(void);
#define TD_PAUSE() tp_pause()
#include "../plugin.h"
#include "bars.h"

#define R_SEEK     ((int (*)(int fd, unsigned off, int a, int whence))0x0C0D2DD4)
#define R_DUP      ((int (*)(int fd))0x0C0D3028)
#define R_PADCLOSE ((void (*)(void *buf))0x0C08A880)       /* its record as an empty pad's */
#define R_LOADPAD  ((int (*)(void *buf, int pad))0x0C08AAEC)
#define R_SAVEINFO ((int (*)(void))0x0C089DE4)             /* PAD_INFO.BIN; 0 done. Takes lock 14 itself */
#define R_STOPPAD  ((void (*)(int pad))0x0C084B74)
#define R_MASK     ((void (*)(void))0x0C0EE8B4)            /* interrupts out, and in */
#define R_UNMASK   ((void (*)(void))0x0C0EE8C0)
#define HEADBUF(p) ((unsigned char *)(0x0C18B32C + (p) * 90684))
#define HB_FILE    90156         /* the pad's file as first opened: the only one that can be duplicated */

/* The fork's speeds, as in render.c: a pad's speed, and the fingerprint of its sample. */
#define VARI_TAB   ((signed char *)0x0CE343C8)
#define VARI_DIRTY (*(volatile int *)0x0CE343C4)

/* 1.07's truncate, as its own page asks for it: a job of the file task on the current pad, whose reply comes to the
   Play page's message slot. */
#define P_PADNOW   52
#define CMD_TRUNC  10
#define T_FILE     6
#define T_AUDIO    1
typedef void (*msgfn)(void *page, unsigned char *m);
#define MSG_SLOT   ((msgfn volatile *)0x0C12E068)

#define KNOBPOS    ((volatile const short *)0x0CDAA428)    /* the knobs, 0..127 */

#define BTN_MARK   36
#define BTN_LOOP   42
#define BTN_TAP    44
#define LED_LOOP   19
#define LED_MARK   18

#define HOP        (2 * TD_HOP)  /* a detector's frame, in the pad's frames */
#define LEAST      1100          /* frames: 1.07 empties a pad whose points are closer than 1,024 */
#define BEFORE     (10 * 44100 / HOP)    /* what is read before the pad's own start, in detector's frames */
#define MOST       120000        /* the detector's frames at most: 10 minutes */
#define SPARE      0x10000       /* bytes left to 1.07 */
#define RING       16384         /* frames: 0.37 s */
#define PIECE      2048          /* frames read at once for the ring, */
#define CHUNK      4096          /* and for the detector */
#define LATE       1323          /* frames from the interrupt to the ear and back to the button: 30 ms */
#define WORK       14            /* blocks: 10 ms, then */
#define REST       2             /* ms for the panel */
#define SLICE      110           /* blocks: a tick's work, 80 ms */

static const char t_off[] = "OFF", t_none[] = "---", t_don[] = "DON", t_trc[] = "TRC", t_err[] = "ERR", t_ejc[] = "EJC",
                  t_ful[] = "FUL", t_prt[] = "PRT", t_chp[] = "CHP", t_34[] = "3-4", t_44[] = "4-4";

static const struct host *H;

struct mem {                     /* malloc'd for a pad */
    struct tr t;
    unsigned ring[RING];         /* left in the high half, at the level the pad plays */
    short piece[PIECE * 2], chunk[CHUNK * 2], mono[CHUNK / 2];
    unsigned char det[];         /* bars.h's: 4 bytes a frame, and the colours */
};

enum { C_CHOOSE, C_PLAY, C_STOP, C_SEAM, C_MARK, C_TAP, C_START, C_END, C_BARS, C_BAR, C_TWICE, C_REC, C_TRUNC };
enum { W_BARS, W_START, W_END, W_BPM, W_BAR };                    /* what the display shows for a while */
enum { TJ_OFF, TJ_ASK, TJ_WAIT, TJ_DONE };                        /* a truncate: TJ_ASK is the UI task's */
enum { PL_OFF, PL_PAD, PL_SEAM };

static struct {
    /* the UI task's */
    volatile int on;             /* the page is: once it isn't, the tick puts its things away */
    int bank, ask;               /* the bank shown; DEL was pressed once */
    int show, nshow;
    const char *note; int nticks;
    int knob[2], dots;           /* where CTRL 1 and 2 last counted from */
    reqfn req;
    msgfn msg;
    char txt[4];
    unsigned char led[67];       /* as render.c's */
    /* between the two */
    struct { unsigned char op; int v, at; } cmd[16];
    volatile unsigned cw, cr;
    volatile int alive;          /* the tick has the page's things: the menu waits for it to put them away */
    volatile int pad;            /* the pad, -1 none */
    const char * volatile say;   /* the tick's word */
    volatile int job, bad;       /* a truncate, and what came of it */
    volatile int stored, whole;  /* the points shown are the pad's; and there is nothing outside them */
    struct { int have, sel, p, n, done, ready, percent, bpm, bar, adj, more, s; } now;
    /* the tick's */
    int fd;
    struct mem *m;
    unsigned char *e;            /* the pad's record */
    int fb, little, stereo, level;       /* its frames' bytes; its format; its level */
    unsigned data, base, all;    /* its audio, in the file; the first frame read, and how many, in frames */
    int moved;                   /* the pad was loaded again since c.m is there */
    unsigned fed, rested;        /* frames read; when the panel last had its turn */
    unsigned char keep[32];
} c;

static struct {
    volatile int on;
    volatile unsigned blocks;    /* the interrupt's, ever */
    volatile unsigned rd, wr;    /* frames played, and made, since it began */
    int mode, leg, fin;
    unsigned pos;                /* frames from c.base */
    unsigned a[2], b[2];         /* what is played, a part after the other */
    struct { unsigned at, pos; } jump[8];        /* where each run of the ring's frames comes from */
    volatile unsigned nj;
} pl;

/* ------------------------------------------------------------------ the audio interrupt */

static void tp_mix(void *voices, int n);
ROM_STUB(tp_stub, tp_mix);
static struct mixhook tp_link = { (mixfn)tp_stub, (mixfn)MIXER };

__attribute__((used, noinline)) static void tp_mix(void *voices, int n) {
    short *out;
    unsigned r, f;
    int i, v;
    tp_link.next(voices, n);
    pl.blocks++;
    if (!pl.on) return;
    out = (short *)(*(volatile unsigned *)(OUT + 4) + ((unsigned)OUT[0] << 10));
    for (i = 0, r = pl.rd; i < n && r != pl.wr; i++, r++) {
        f = c.m->ring[r & (RING - 1)];
        v = out[i] + (short)(f >> 16);
        out[i] = (short)(v > 32767 ? 32767 : v < -32768 ? -32768 : v);
        v = out[i + 32] + (short)f;
        out[i + 32] = (short)(v > 32767 ? 32767 : v < -32768 ? -32768 : v);
    }
    pl.rd = r;
}

/* ------------------------------------------------------------------ the sample's file. The tick */

/* n frames from frame `at` on (from c.base), as the CPU has its shorts; 0 when the card won't. `room` frames are asked for:
   the driver takes whole sectors, and gives what there is up to the file's end. */
static int get(short *to, unsigned at, int n, int room) {
    int i, k = n * c.fb, got;
    R_LOCK(14);
    got = R_SEEK(c.fd, c.data + (c.base + at) * (unsigned)c.fb, 0, 0) < 0 ? -1 : R_READ(c.fd, to, room * c.fb);
    R_UNLOCK(14);
    if (got < k) return 0;
    if (c.little) for (i = 0; i < k >> 1; i++) to[i] = (short)((unsigned short)to[i] << 8 | (unsigned short)to[i] >> 8);
    return 1;
}
static void fclose_(void) {
    if (c.fd < 0) return;
    R_LOCK(14);
    R_CLOSE(c.fd);
    R_UNLOCK(14);
    c.fd = -1;
}
static int fopen_(void) {
    R_LOCK(14);
    c.fd = R_DUP(*(int *)(HEADBUF(c.pad) + HB_FILE));
    R_UNLOCK(14);
    return c.fd >= 0;
}

/* ------------------------------------------------------------------ the player. The tick */

static void pl_stop(void) { pl.on = 0; pl.mode = PL_OFF; }

static unsigned place(int frame) {               /* a detector's frame in the pad's, inside it */
    unsigned v = frame < 0 ? 0 : (unsigned)frame * HOP;
    return v > c.all ? c.all : v;
}

/* The parts: the whole loop, or its last bar and its first. While there are no points yet, from the start on. */
static void pl_set(void) {
    const struct tr *t = &c.m->t;
    int a, b, k, e;
    if (!tr_points(t, &a, &b)) {
        a = t->start >= 0 ? t->start - TD_LEAD : t->hint >= 0 ? t->hint - TD_LEAD : 0;
        b = t->total;
        if (pl.mode == PL_SEAM) pl.mode = PL_PAD;
    }
    pl.a[0] = place(a); pl.b[0] = b >= t->total ? c.all : place(b);
    pl.a[1] = pl.a[0]; pl.b[1] = pl.b[0];
    if (pl.mode != PL_SEAM || !t->sel) return;
    e = tr_end(t);
    k = e - t->bar;
    if (k <= t->s) return;                       /* a bar or less: it is its own seam */
    pl.a[0] = place(t->beat[k] + t->off - TD_LEAD);
    pl.b[1] = place(t->beat[t->s + t->bar] + t->off - TD_LEAD);
}

static void pl_jump(void) {
    pl.pos = pl.a[pl.leg];
    pl.jump[pl.nj & 7].at = pl.wr;
    pl.jump[pl.nj & 7].pos = pl.pos;
    pl.nj++;
}
static void pl_fill(void) {
    unsigned n, w, i;
    const short *s;
    while (pl.mode && !pl.fin && RING - (pl.wr - pl.rd) >= PIECE) {
        if (pl.pos >= pl.b[pl.leg]) {
            if (!c.m->t.sel && c.now.ready) { pl.fin = 1; break; }           /* a single sound: once */
            pl.leg ^= 1;
            pl_jump();
            if (pl.pos >= pl.b[pl.leg]) { pl.fin = 1; break; }
        }
        n = pl.b[pl.leg] - pl.pos;
        if (n > PIECE) n = PIECE;
        if (!get(c.m->piece, pl.pos, (int)n, PIECE)) { c.say = R_CARDOK() ? t_err : t_ejc; pl_stop(); return; }
        for (i = 0, w = pl.wr, s = c.m->piece; i < n; i++, w++) {
            int l = *s++, r = c.stereo ? *s++ : l;
            c.m->ring[w & (RING - 1)] = (unsigned)((l * c.level) >> 10) << 16 | ((unsigned)((r * c.level) >> 10) & 0xFFFF);
        }
        pl.pos += n;
        pl.wr = w;
    }
    if (pl.fin && pl.rd == pl.wr) pl_stop();
}
static void pl_start(int mode) {
    pl.on = 0;
    pl.mode = mode;
    pl_set();
    pl.rd = pl.wr = pl.nj = 0;
    pl.leg = pl.fin = 0;
    pl_jump();
    pl_fill();
    if (pl.mode) pl.on = 1;
}
/* Between two pieces of the detector's work. The timer's task, which this is, comes before the panel's: without a rest the buttons
   and the display would wait for all of a step, half a second for the tempo. */
static void tp_pause(void) {
    if (pl.on) pl_fill();
    if (pl.blocks - c.rested >= WORK) { R_DELAY(REST); c.rested = pl.blocks; }
}

/* The place heard as a button goes down, in the detector's frames; -1 nothing plays. The UI task: the tick waits. */
static int heard(void) {
    unsigned at = pl.rd, i, k;
    if (!pl.on) return -1;
    at = at > LATE ? at - LATE : 0;
    for (i = 1; i <= 8 && i <= pl.nj; i++) {
        k = (pl.nj - i) & 7;
        if (pl.jump[k].at <= at) return td_div((int)(pl.jump[k].pos + at - pl.jump[k].at), HOP);
    }
    return -1;
}

/* ------------------------------------------------------------------ a pad. The tick */

static void copy(volatile unsigned *to, const volatile unsigned *from) { int i; for (i = 0; i < 8; i++) to[i] = from[i]; }
/* A pad loaded again while c.m is there gets its 600 bytes behind it, and they stay: the heap would be in two pieces, and the
   generator, which needs 723 KB in one, say FUL. So it is loaded once more, with c.m gone. */
static void put_away(void) {
    unsigned was[8];
    pl_stop();
    fclose_();
    c.now.have = 0;
    if (c.m) R_FREE(c.m);
    c.m = 0;
    if (c.moved && R_CARDOK()) {
        R_STOPPAD(c.pad);
        R_DELAY(30);
        copy(was, (unsigned *)c.e);
        R_PADCLOSE(HEADBUF(c.pad));              /* its record goes with it */
        copy((unsigned *)c.e, was);
        R_LOADPAD(HEADBUF(c.pad), c.pad);
    }
    c.moved = 0;
}

static unsigned word(int at) { return *(volatile unsigned *)(c.e + at); }

/* `again`: the pad has just been cut to its loop. */
static void choose(int pad, int again) {
    unsigned size, start, end, total;
    int max, hint, len;
    put_away();
    c.pad = pad;
    c.stored = c.whole = 0;
    c.e = (unsigned char *)PADPTR[pad];
    c.stereo = c.e[22] == 2; c.fb = c.stereo ? 4 : 2; c.little = c.e[21] != 0;
    c.level = c.e[16];
    c.data = word(0);
    total = (unsigned)td_div((int)(word(4) - c.data), (unsigned)c.fb);
    start = (unsigned)td_div((int)(word(8) - c.data), (unsigned)c.fb);
    end = (unsigned)td_div((int)(word(12) - c.data), (unsigned)c.fb);
    len = start || end < total || again ? td_div((int)(end - start) + HOP / 2, HOP) : -1;
    hint = td_div((int)start, HOP);
    c.base = (unsigned)(hint > BEFORE ? hint - BEFORE : 0) * HOP;
    c.all = total - c.base;
    max = td_div((int)c.all, HOP);
    if (max > MOST) max = MOST;
    hint = start ? td_div((int)(start - c.base) + HOP / 2, HOP) + TD_LEAD : len > 0 ? 0 : -1;
    for (;; max >>= 1) {
        size = sizeof *c.m + 4 * (unsigned)(max + 16) + TD_COLOURS * TD_PITCHES;
        c.m = R_MALLOC(size + SPARE);
        if (c.m) { R_FREE(c.m); c.m = R_MALLOC(size); }
        if (c.m) break;
        if (max < TR_FIRST) { c.pad = -1; c.say = t_ful; return; }
    }
    if ((unsigned)max * HOP + HOP <= c.all) c.all = (unsigned)max * HOP;
    tr_begin(&c.m->t, c.m->det, max + 16, max, hint, len);
    c.fed = 0;
    R_STOPPAD(pad);
    if (HOLDST[pad] == 3) HOLDST[pad] = 0;
    if (!fopen_()) { put_away(); c.pad = -1; c.say = R_CARDOK() ? t_err : t_ejc; }
}

/* The next piece of the sample to the detector */
static void listen(void) {
    struct mem *m = c.m;
    int n = c.all - c.fed > CHUNK ? CHUNK : (int)(c.all - c.fed) & ~1, i;
    if (n) {
        if (!get(m->chunk, c.fed, n, CHUNK)) { put_away(); c.pad = -1; c.say = R_CARDOK() ? t_err : t_ejc; return; }
        td_feed(&m->t.d, m->mono, td_mix(m->mono, m->chunk, n, c.stereo ? 2 : 1));
        c.fed += (unsigned)n;
        tp_pause();
        tr_look(&m->t, 0);
    } else {                     /* what its last frames need after them */
        for (i = 0; i < 1024; i++) m->mono[i] = 0;
        td_feed(&m->t.d, m->mono, 1024);
        tr_look(&m->t, 1);
    }
}

static void publish(void) {
    const struct tr *t = &c.m->t;
    int a, b, ready = tr_points(t, &a, &b), percent = tr_percent(t), bpm = tr_bpm(t);
    R_MASK();
    c.now.have = 1; c.now.sel = t->sel; c.now.p = t->p; c.now.n = t->n; c.now.done = t->done;
    c.now.ready = ready; c.now.percent = percent; c.now.bpm = bpm;
    c.now.bar = t->bar; c.now.adj = t->adj; c.now.more = t->more; c.now.s = t->s;
    R_UNMASK();
}

/* ------------------------------------------------------------------ what is stored. The tick */


/* pad_fp, core/store.c. */
static int fingerprint(const unsigned char *e) {
    unsigned end = *(const unsigned *)(e + 4), h = end ^ end >> 8 ^ end >> 16 ^ end >> 24 ^ (unsigned)e[21] << 3 ^ (unsigned)e[22] << 5;
    return h & 0xFF ? (int)(h & 0xFF) : 1;
}

/* The pad's record takes the points, as when 1.07 loads a pad: closed, its record written, its file opened again at its new
   start. PAD_INFO.BIN is written once the record is whole. */
static void store(void) {
    const struct tr *t = &c.m->t;
    unsigned was[8], a, b;
    int from, to, bpm = tr_bpm(t), bad;
    if (!tr_points(t, &from, &to)) return;
    if (!R_CARDOK()) { c.say = t_ejc; return; }
    pl_stop();
    fclose_();
    a = place(from); b = to >= t->total ? c.all : place(to);
    if (b - a < LEAST) b = a + LEAST > c.all ? c.all : a + LEAST;
    if (b - a < LEAST) a = b > LEAST ? b - LEAST : 0;
    a = c.data + (c.base + a) * (unsigned)c.fb; b = c.data + (c.base + b) * (unsigned)c.fb;
    copy(was, (unsigned *)c.e);
    copy((unsigned *)c.keep, was);
    *(unsigned *)(c.keep + 8) = a & ~3u; *(unsigned *)(c.keep + 12) = b & ~3u;
    if (t->sel) {
        while (bpm > 2000) bpm >>= 1;
        while (bpm < 400) bpm <<= 1;
        c.keep[18] = 1;
        *(unsigned *)(c.keep + 24) = *(unsigned *)(c.keep + 28) = (unsigned)bpm;
    }
    R_STOPPAD(c.pad);
    R_DELAY(30);
    R_PADCLOSE(HEADBUF(c.pad));
    copy((unsigned *)c.e, (unsigned *)c.keep);
    bad = R_SAVEINFO();
    if (bad) { copy((unsigned *)c.e, was); c.say = R_CARDOK() ? t_err : t_ejc; }
    R_LOADPAD(HEADBUF(c.pad), c.pad);
    c.moved = 1;
    if (!fopen_()) { put_away(); c.pad = -1; if (!c.say) c.say = t_err; return; }
    if (bad) return;
    c.whole = word(8) == word(0) && word(12) == word(4);
    c.stored = 1;
    c.say = t_don;
}

/* 1.07 deletes what is outside the points. This waits inside its tick: the fork's own part of it, which takes the speed, the
   mute group and the pan off a pad whose sample has changed, comes after the pad has its new fingerprint. */
static void truncate_(void) {
    int pad = c.pad, i;
    if (!c.stored || c.whole) return;
    c.moved = 0;                                 /* 1.07 loads it again */
    put_away();
    c.job = TJ_ASK;
    while (c.job != TJ_DONE) R_DELAY(5);
    if (!c.bad) {
        for (i = 16; i < 32; i++) c.e[i] = c.keep[i];        /* its BPM too, which 1.07 guesses from the length */
        VARI_TAB[5 + 2 * pad] = (signed char)fingerprint(c.e);
        VARI_DIRTY = 1;
        c.bad = R_SAVEINFO();
    }
    c.job = TJ_OFF;
    c.say = c.bad ? R_CARDOK() ? t_err : t_ejc : t_don;
    if (R_HAS(pad)) { choose(pad, !c.bad); if (c.m) c.stored = c.whole = !c.bad; }
    else c.pad = -1;
}

/* ------------------------------------------------------------------ the tick */

static void command(int op, int v, int at) {
    struct tr *t = c.m ? &c.m->t : 0;
    int mode = pl.on ? pl.mode : PL_OFF;
    if (op == C_CHOOSE) { choose(v, 0); return; }
    if (!t) return;
    switch (op) {
    case C_STOP: pl_stop(); return;
    case C_PLAY: pl_start(PL_PAD); return;
    case C_SEAM: pl_start(PL_SEAM); return;
    case C_REC: store(); return;
    case C_TRUNC: truncate_(); return;
    case C_MARK: tr_mark(t, at); break;
    case C_TAP: tr_tap(t, v, at); break;
    case C_START: tr_move(t, v); break;
    case C_END: tr_adjust(t, v); break;
    case C_BARS: tr_bars(t, v); break;
    case C_BAR: tr_beatsabar(t, v); break;
    case C_TWICE: tr_twice(t, v); break;
    }
    c.stored = 0;
    if (mode && (op == C_START || mode == PL_SEAM)) pl_start(mode);          /* heard at once */
}

static void tp_tick(int ms) {
    unsigned t0 = pl.blocks;
    (void)ms;
    if (!c.alive) return;
    do {
        if (!c.on) {                             /* left: whatever still waits */
            put_away();
            H->mix_unlink(&tp_link);
            c.alive = 0;
            return;
        }
        if (c.cr != c.cw) {
            int i = c.cr & 15;
            command(c.cmd[i].op, c.cmd[i].v, c.cmd[i].at);
            c.cr++;
        }
        if (c.m) {
            if (pl.mode) { pl_set(); pl_fill(); }
            if (!c.m->t.done) listen();
            else R_DELAY(4);
            if (c.m) publish();
        } else R_DELAY(10);
    } while (pl.blocks - t0 < SLICE);
}

/* ------------------------------------------------------------------ the page. The UI task */

static void ask(int op, int v, int at) {
    int i = c.cw & 15;
    if (c.cw - c.cr >= 16) return;
    c.cmd[i].op = (unsigned char)op; c.cmd[i].v = v; c.cmd[i].at = at;
    c.cw++;
}
static void say(const char *t) { c.note = t; c.nticks = 10; }
static void show(int what) { c.show = what; c.nshow = 12; c.nticks = 0; }
static void led(int id, int v) {
    if (v != 2 || c.led[id] != v + 1) { c.led[id] = (unsigned char)(v + 1); R_LED(id, v); }
}
/* v in three places, or a sign and two */
static const char *num(int v, int sign) {
    int a = v < 0 ? -v : v, h, d;
    if (a > 999) a = 999;
    h = td_div(a, 100); d = td_div(a - h * 100, 10);
    c.txt[0] = (char)(sign && v ? v < 0 ? '-' : '+' : h ? '0' + h : ' ');
    c.txt[1] = (char)(h || d ? '0' + d : ' ');
    c.txt[2] = (char)('0' + a - h * 100 - d * 10);
    c.txt[3] = 0;
    return c.txt;
}

/* The pads are the page's. A pattern's notes play, but for the pad's own while it is written. */
static int tp_request(void *q, int kind, int pad, int vel) {
    if (kind == K_PANEL || (pad == c.pad && c.job)) return 0;
    return c.req(q, kind, pad, vel);
}

/* Why a pad can't be trimmed, or 0. A chopped sample's slices hang on its points, and are in its own bank. */
static const char *closed(int pad) {
    int b = td_div(pad, 12), i;
    if (R_PGET(P_PROTECT + b, -1)) return t_prt;
    for (i = b * 12; i < b * 12 + 12; i++) if (PADPTR[i] != PADINFO + i * 32) return t_chp;
    return 0;
}
static void take(int pad) {
    const char *no = closed(pad);
    if (no) { say(no); return; }
    c.nticks = c.nshow = 0;
    c.knob[0] = KNOBPOS[0]; c.knob[1] = KNOBPOS[1];
    R_PSET(P_PADNOW, pad, -1);
    ask(C_CHOOSE, pad, 0);
}

static void leds_off(void) {
    int i;
    for (i = 0; i < 67; i++) c.led[i] = 0;
    for (i = 0; i < 12; i++) R_LED(LED_PAD + i, 0);
    for (i = 0; i < 5; i++) R_LED(LED_BANK + i, 0);
    R_LED(LED_REC, 0); R_LED(LED_DEL, 0); R_LED(LED_LOOP, 0); R_LED(LED_MARK, 0);
}
static void tp_open(void) {
    int pad = R_PGET(P_PADNOW, -1);
    leds_off();
    c.bank = R_PGET(P_BANK, 0);
    c.ask = c.nticks = c.nshow = c.dots = 0;
    c.cr = c.cw = 0;
    c.pad = -1; c.say = 0; c.job = TJ_OFF; c.stored = 0;
    c.knob[0] = KNOBPOS[0]; c.knob[1] = KNOBPOS[1];
    c.req = *REQ_PTR;
    *REQ_PTR = tp_request;
    H->mix_link(&tp_link);
    c.on = c.alive = 1;
    if (pad >= 0 && pad < 120 && R_HAS(pad)) { c.bank = td_div(pad, 12); take(pad); }
}
static void tp_close(void) {                     /* the refresh goes to the menu once the tick is done */
    pl.on = 0;
    c.on = 0;
}

/* A knob's turn, in steps of `step`; it counts from where it was as the pad was chosen */
static int turned(int k, int v, int step) {
    int n = td_div(v - c.knob[k], (unsigned)step);
    c.knob[k] += n * step;
    return n;
}

static int tp_event(void *page, struct event *e) {
    int id = e->id, v = e->val, k, shift = R_HELD(BTN_FUNC);
    (void)page;
    if (!c.on || c.job) return 0;
    if (e->type == 1) {
        if (c.ask) return 0;
        if (id == KNOB_CTRL3) {
            if (shift) { ask(C_BAR, v < 64 ? 3 : 4, 0); show(W_BAR); }
            else { ask(C_BARS, (v * TR_LIST) >> 7, 0); show(W_BARS); }
        } else if (id == KNOB_CTRL1) {
            if (shift) c.knob[0] = v;
            else if ((k = turned(0, v, 4)) != 0) { ask(C_START, k, 0); show(W_START); }
        } else if (id == KNOB_CTRL2) {
            if (!shift) { if ((k = turned(1, v, 4)) != 0) { ask(C_END, k, 0); show(W_END); } }
            else if ((k = turned(1, v, 24)) != 0) { ask(C_TWICE, k > 0, 0); show(W_BPM); }
        }
        return 0;
    }
    if (!v) return 0;
    if (id == BTN_SUBPAD && shift) { tp_close(); return 0; }
    if (c.ask) {                                 /* DEL again, or nothing is deleted */
        if (id == BTN_FUNC) return 0;
        c.ask = 0;
        if (id == BTN_DEL && c.stored) ask(C_TRUNC, 0, 0);
        return 0;
    }
    if (id == BTN_CANCEL) tp_close();
    else if (id >= BTN_BANK && id < BTN_BANK + 5) {
        k = id - BTN_BANK;
        c.bank = c.bank == k ? k + 5 : k;
    } else if (id >= 1 && id <= 12) {
        k = c.bank * 12 + id - 1;
        if (k == c.pad) { if (pl.on) { pl.on = 0; ask(C_STOP, 0, 0); } else ask(C_PLAY, 0, 0); }
        else if (R_HAS(k)) { pl.on = 0; take(k); }
    } else if (c.pad < 0) return 0;
    else if (id == BTN_LOOP) {
        if (pl.on && pl.mode == PL_SEAM) { pl.on = 0; ask(C_STOP, 0, 0); } else if (c.now.ready) ask(C_SEAM, 0, 0);
    } else if (id == BTN_MARK) { if ((k = heard()) >= 0) { ask(C_MARK, 0, k); show(W_BARS); } }
    else if (id == BTN_TAP) { if ((k = heard()) >= 0) { ask(C_TAP, td_div((int)(pl.blocks * 8), 55), k); show(W_BPM); } }
    else if (id == BTN_REC) { if (c.now.ready && !c.stored) ask(C_REC, 0, 0); }
    else if (id == BTN_DEL) { if (c.stored && !c.whole) { c.ask = 1; c.nticks = 0; } }
    return 0;
}

/* The truncate's reply: byte 2 is 1 when it worked, 2 or 4 when not. */
static void tp_msg(void *page, unsigned char *m) {
    if (m[0] != 0xA4 || m[3] != CMD_TRUNC || (m[2] != 1 && m[2] != 2 && m[2] != 4)) { c.msg(page, m); return; }
    *MSG_SLOT = c.msg;
    c.bad = m[2] != 1;
    c.job = TJ_DONE;
}
static void truncate_now(void) {
    c.job = TJ_WAIT;
    c.msg = *MSG_SLOT;
    *MSG_SLOT = tp_msg;
    R_POSTING(1);
    R_POST(0, T_AUDIO, 0, 0, 0);
    R_PSET(P_PADNOW, c.pad, -1);
    R_POST(CMD_TRUNC, T_FILE, 0, 0, 0);
    R_POSTING(0);
}

static const char *text(void) {
    int w = c.nshow ? c.show : W_BARS;
    if (c.ask || c.job) return t_trc;
    if (c.pad < 0) { num(0, 0); c.txt[0] = (char)('A' + c.bank); c.txt[1] = c.txt[2] = '-'; return c.txt; }
    if (!c.now.have) return num(0, 0);
    if (w == W_BAR) return c.now.bar == 3 ? t_34 : t_44;
    if (w == W_BPM) return c.now.p ? num(td_div(c.now.bpm + 5, 10), 0) : t_none;
    if (w == W_END) return num(c.now.sel ? c.now.adj : c.now.more, 1);
    if (w == W_START && c.now.n) return num(c.now.s + 1, 0);
    if (!c.now.ready && !(c.nshow && c.now.n)) return num(c.now.percent, 0);
    if (c.now.sel) return num(tr_list[c.now.sel], 0);
    return c.now.p || c.m->t.chosen || c.m->t.total < 400 ? t_off : t_none;
}

static int tp_refresh(void *page) {
    int i, wait;
    (void)page;
    if (!c.on) {
        if (c.alive) return 0;
        if (c.dots) R_DOTS_OFF();
        leds_off();
        *REQ_PTR = c.req;
        H->menu();
        return 0;
    }
    if (c.job == TJ_ASK) truncate_now();
    if (c.say) { say(c.say); c.say = 0; }
    if (c.nticks && c.note == t_err && !R_CARDOK()) say(t_ejc);             /* known at last: it went during a read */
    wait = c.job || (c.pad >= 0 && !c.now.ready && !c.now.done);
    if (wait != c.dots) { c.dots = wait; if (wait) R_DOTS_ON(); else R_DOTS_OFF(); }
    for (i = 0; i < 12; i++) {
        int k = c.bank * 12 + i;
        led(LED_PAD + i, k == c.pad ? pl.on ? 2 : 1 : c.pad < 0 && R_HAS(k) ? 2 : 0);
    }
    for (i = 0; i < 5; i++) led(LED_BANK + i, c.bank == i ? 1 : c.bank == i + 5 ? 2 : 0);
    led(LED_LOOP, pl.on && pl.mode == PL_SEAM);
    led(LED_REC, c.stored || !c.now.ready ? 0 : 2);
    led(LED_DEL, c.stored && !c.whole ? 2 : 0);
    if (c.nticks) { c.nticks--; R_SHOWS(c.note, 1); }
    else R_SHOWS(text(), 1);
    if (c.nshow) c.nshow--;
    return 0;
}

static int tp_init(const struct host *h) { H = h; c.fd = -1; return 0; }

PLUGIN(tp_init, tp_open, tp_event, tp_refresh, tp_tick);
