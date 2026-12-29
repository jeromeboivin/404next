/* 404Next: step entry, after the SP-404MKII's step recording. A plugin (../plugin.h). See
   docs/plans/step-entry-milestone.md for the gestures and why.

   Opening. STP in the host's menu (../browser/host.c). CANCEL on the pattern pads goes back to it, as FUNC + SUB PAD
   does from anywhere (saving the pattern on the way).

   The page. First the pattern pads of a pattern bank (recorded ones lit, empty ones blinking); a pad opens its
   pattern, which the tick reads from the card into a list of hits (steps.h) in a block from Roland's malloc. Then
   the steps of the chosen sample on the pads, a page at a time; CANCEL has the tick write the file back and 1.07
   reload it (load_pattern, as 1.07's copy job does), and shows the pattern pads again.

   Hearing it: REC saves if needed, then starts 1.07's own sequencer on the pattern (as the pattern page does). While
   it runs we play the list ourselves on its clock, and its own notes are left out: an edit is heard at once, and the
   pattern goes on (1.07's sequencer goes silent when the pattern it plays is reloaded). The file waits for CANCEL.

   Probabilities (steps.h) work wherever a pattern plays, from the time the plugin is loaded: two words of 1.07's
   sequencer lead here, the call made at each tick and the call that plays a note. A hit of a step with probabilities
   is drawn there, and its end is ours: 1.07 would also end the hits left out. Recording over a pattern writes it
   again from what plays: the hits left out go to the recorder alone, and all keep their probabilities. A step's pitch
   goes on in byte 3, to the update file (chr_ptnpad).

   The volume view (START/END/LEVEL): 4 steps a page, a column of pads each, lit from the bottom to the step's level.

   The pitch view (TIME/BPM): the normal one, but that CTRL 3 on a held step is its pitch, a new step has the last pitch
   set or looked at, and a step held for half a second stays when it is let go. While the pattern is stopped, each new
   pitch is heard: its step's first hit goes to the pads as the sequencer sends them, and ends when the step is let go.

   Tasks: event and refresh in the UI task, open and tick in the background task that may use the card. While the
   tick reads or writes (`busy`), the UI task leaves the list alone. LEDs are set from the refresh only. The hooks run
   in 1.07's sequencer task, which can come between two instructions of the UI task: while an event changes the list
   (`edit`) they leave it alone, and catch up at the next tick. */
#include "../plugin.h"
#include "steps.h"

#define R_LOADPTN ((void (*)(int n))0x0C0BB6CC)                       /* reads pattern n's file into RAM  */
#define R_DELPTN  ((void (*)(int n))0x0C0BBCE0)                       /* deletes pattern n, file and RAM  */
#define R_PTNNEW  ((void (*)(void))0x0C0B5484)                        /* after the current one is reloaded */
#define R_SEQSET  ((void (*)(int what, int v, int next))0x0C0B9BD4)   /* 2: choose the pattern            */
#define R_SEQGO   ((void (*)(void))0x0C0B9AC0)
#define R_SEQSTOP ((void (*)(void))0x0C0B9AA4)
#define R_NOTE    ((void (*)(const unsigned char *r))0x0C0BBC28)      /* a record to the pads, as a pattern's note */
#define R_PLAYING ((int (*)(int pad))0x0C0842CC)                   /* the pad sounds                   */
#define PTN_BARS  ((volatile unsigned short *)0x0CDAE36C)             /* pattern n's bars at [4n]; 0 none */

#define SEQ_TICKFN ((unsigned volatile *)0x0C0B40E0)                  /* called at each tick, before SEQ_TICK moves */
#define SEQ_NOTEFN ((unsigned volatile *)0x0C0B40FC)                  /* called with each record that plays */
#define R_SEQTICK 0x0C0B5A04u
#define R_SEQNOTE 0x0C0B8C0Cu
#define R_SEQREC ((void (*)(unsigned char *))0x0C0B892C)              /* to the recorder only: R_SEQNOTE calls it too */
#define SEQ_REC  ((volatile unsigned short *)0x0C13B280)              /* word 0: 1 recording; word 9: 1 it takes notes */
/* The digit's segments: a..g as bits 0..6; and its dot off. */
#define R_SEGS   ((void (*)(int digit, int segs, int mask, int on))0x0C0AE5C8)
#define R_DOTOFF ((void (*)(int digit))0x0C0CFF14)

#define ST_MAX     4096          /* hits: 48 KB */
#define ST_IO      512           /* bytes read or written at a time */
/* The grids: a step's ticks and the steps on a page (16, 32, 8.3, 16.3); the volume view's pages have 4. */
static const unsigned char g_tick[4] = { 24, 12, 32, 16 };
static const unsigned char g_steps[4] = { 8, 8, 12, 12 };
static const char * const g_name[4] = { " 16", " 32", " 8.3", "16.3" };

static const char t_uns[] = "UNS";
static const char t_ful[] = "FUL";

static const struct host *H;

static struct {
    int stage;                   /*  0 the pattern pads, 1 reading, 2 editing, 3 writing */
    volatile int busy, want;     /* want: 1 read, 2 write, 3 write then play */
    int quit;                    /* FUNC + SUB PAD while editing: on to the menu once saved */
    reqfn req;                   /* the play request before opening */
    struct se s;
    int ptn, pbank;              /* the pattern edited (0..119); the pattern bank shown (0..9) */
    int smp, sbank;              /* the sample (0..119); its bank, while choosing */
    int grid, page, swing;
    int held, used;              /* the step pad held (0..11, -1 none), and whether a gesture used it */
    int volview, vpad, pend;     /* the volume view is on; its pad for `held`; the pads that clear their step when let go */
    int pview, semis, hold;      /* the pitch view is on; the last pitch there; the refreshes `held` has been down */
    unsigned char hear[8] __attribute__((aligned(4)));   /* the note heard while stopped: a record, but byte 0:
                                    1 a loop without GATE; byte 1 0: none */
    int qused, lenview;          /* QUANTIZE held turned CTRL 2; the length view is on */
    int dirty, playing, go;
    int sound, ratchet;          /* the held step's probabilities, 0..100 */
    int motif;                   /* what the display shows of the note: 0 its text, else 1 + a motif */
    int blink;                   /* counts refreshes: a step with a probability blinks */
    int err;                     /* the tick's message for the refresh */
    const char *note; int nticks;
    int fd, iol;
    char txt[6];
    unsigned char led[65];       /* each LED's state + 1 as last set, 0 unknown: a blink set again restarts */
    char num[4];
    char path[32];               /* a pattern's file: se_path */
    unsigned char buf[ST_IO] __attribute__((aligned(4)));
} st;

static int st_nsteps(void) { return st.volview ? 4 : g_steps[st.grid]; }
static unsigned st_pticks(void) { return (unsigned)g_tick[st.grid] * (unsigned)st_nsteps(); }
static int st_npages(void) { return (int)se_div(se_ticks(&st.s), st_pticks()); }
static unsigned st_t0(void) { return (unsigned)st.page * st_pticks(); }
static int st_has(int n) { return PTN_BARS[4 * n] != 0; }
/* Display text: letter c, then n (1..99) in two places ("S50", "A12"). */
static const char *num(int c, int n) {
    int d = 0;
    while (n >= 10) { n -= 10; d++; }
    st.num[0] = (char)c; st.num[1] = d ? (char)('0' + d) : ' '; st.num[2] = (char)('0' + n); st.num[3] = 0;
    return st.num;
}
/* n (0..199) in three places. */
static const char *num3(int n) {
    const char *t = num(' ', n < 100 ? n : n - 100);
    if (n >= 100) { st.num[0] = '1'; if (st.num[1] == ' ') st.num[1] = '0'; }
    return t;
}
/* A pitch: "  7", " -5", "-12". */
static const char *numq(int q) {
    int n = q < 0 ? -q : q;
    num(q < 0 && n >= 10 ? '-' : ' ', n);
    if (q < 0 && n < 10) st.num[1] = '-';
    return st.num;
}
static void st_say(const char *t) { st.note = t; st.nticks = 10; st.motif = 0; }
/* A probability: c, then 0..99, or 100. */
static void st_sayodds(int c, int n) { st_say(n < 100 ? num(c, n) : "100"); }
/* On and off are set again every time: 1.07 lights a pad that plays, and puts it out when it ends. */
static void st_led(int id, int v) { if (v != 2 || st.led[id] != v + 1) { st.led[id] = (unsigned char)(v + 1); R_LED(id, v); } }

/* 1 while pad n is a slice: 1.07 reaches a pad's settings through a pointer, and only chop mode has it anywhere but on the
   pad's own entry of 1.07's table (feat/chop.c, chop_set). */
static int st_slice(int n) { return PADPTR[n] != PADINFO + n * 32; }
/* The sample, as steps.h takes it. */
static int st_smp(void) { return st_slice(st.smp) ? SE_SLICE + st.smp : st.smp; }

/* Step k of the page: its start, and where a hit of it goes (swing on the sixteenths' second of each eighth). */
static unsigned st_step(int k) { return st_t0() + (unsigned)k * g_tick[st.grid]; }
static unsigned st_off(int k) { return st.grid == 0 && (k & 1) ? se_offset(st.swing) : 0; }

/* ---- playing: in 1.07's sequencer task ---- */
#define PL_MAX 64                /* notes that sound, as many as 1.07 keeps */
static struct {
    volatile int live, edit;     /* the editor plays the list; it is changing it */
    unsigned now, next;          /* the pattern's tick now, and the first one not played yet */
    unsigned last;               /* SEQ_TICK at the last tick */
    int n;
    struct se_hit wait;          /* a hit whose chances are in the next record; its note 0: none */
    struct { unsigned short left; unsigned char note, ch, v; } end[PL_MAX];   /* the notes whose end is ours */
    unsigned char drew[120];     /* se_plays */
    int nleft;
    unsigned left[16];           /* the notes left out while recording, whose end is to come (pl_key) */
    unsigned rnd;
    int idle;
} pl;

static void pl_post(unsigned char *r) { ((void (*)(unsigned char *))R_SEQNOTE)(r); }

static void pl_stopped(void) { pl.n = pl.nleft = pl.wait.note = 0; }

static void pl_end(int i) {
    unsigned char r[8] __attribute__((aligned(4)));
    r[0] = r[3] = r[6] = r[7] = 0; r[5] = 64;
    r[1] = pl.end[i].note; r[2] = pl.end[i].ch; r[4] = (unsigned char)(pl.end[i].v | 0x80);
    for (pl.n--; i < pl.n; i++) {
        pl.end[i].left = pl.end[i + 1].left; pl.end[i].note = pl.end[i + 1].note;
        pl.end[i].ch = pl.end[i + 1].ch; pl.end[i].v = pl.end[i + 1].v;
    }
    pl_post(r);
}

/* The draw: whether hit h plays. */
static int pl_draw(const struct se_hit *h) {
    int p = se_pad(h), a = se_d100(&pl.rnd), b = se_d100(&pl.rnd);
    if (p == SE_OTHER) return 1;
    if (p >= SE_SLICE) p -= SE_SLICE;
    return se_plays(&pl.drew[p], h->x, h->rv, a, b);
}

/* Plays hit h if its step's draw says so, and keeps its end. */
static void pl_hit(const struct se_hit *h) {
    unsigned char r[8] __attribute__((aligned(4)));
    if (!pl_draw(h)) return;
    if (pl.n == PL_MAX) pl_end(0);
    pl.end[pl.n].left = h->len ? h->len : 1; pl.end[pl.n].note = h->note; pl.end[pl.n].ch = h->ch; pl.end[pl.n].v = h->v;
    pl.n++;
    se_rec(h, r);
    r[0] = 0;
    if (h->x) { r[3] = (unsigned char)se_code(h->p); r[5] = 64; }
    pl_post(r);
}

/* What a note's record and its end's have in common: bytes 1, 2, 3 and 5. */
static unsigned pl_key(const unsigned char *r) { return (unsigned)r[1] << 24 | r[2] << 16 | r[3] << 8 | r[5]; }

/* The same while 1.07 records: record r (hit h) as it is, to the pads and the recorder, or to the recorder alone. */
static void pl_rec(unsigned char *r, const struct se_hit *h) {
    if (pl.nleft == 16 || pl_draw(h)) { pl_post(r); return; }
    pl.left[pl.nleft++] = pl_key(r);
    R_SEQREC(r);
}
/* And the end of a note. */
static void pl_recend(unsigned char *r) {
    int i;
    for (i = 0; i < pl.nleft && pl.left[i] != pl_key(r); i++) ;
    if (i == pl.nleft) { pl_post(r); return; }
    pl.left[i] = pl.left[--pl.nleft];
    R_SEQREC(r);
}
static int pl_recs(void) { return SEQ_REC[0] == 1 && SEQ_REC[9] == 1; }

/* The hit that waits plays: r is the next record (0: none came in its tick). */
static void pl_go(const unsigned char *r) {
    unsigned char w[8] __attribute__((aligned(4)));
    if (!pl.wait.note) return;
    w[0] = 0;
    se_chances(&pl.wait, r);
    if (pl_recs()) { se_rec(&pl.wait, w); pl_rec(w, &pl.wait); } else pl_hit(&pl.wait);
    pl.wait.note = 0;
}

/* The list's hits at tick t. */
static void pl_list(unsigned t) {
    int i;
    for (i = se_at(&st.s, t); i < st.s.n && st.s.h[i].t == t; i++) pl_hit(&st.s.h[i]);
}

static unsigned pl_wrap(unsigned t) {
    unsigned end = se_ticks(&st.s);
    while (end && t >= end) t -= end;
    return t;
}

/* 1.07 calls this at each tick of a pattern, before the tick's notes. */
int pl_tick(void) {
    unsigned t = SEQ_TICK;
    int i;
    ((void (*)(void))R_SEQTICK)();
    if (t && t != pl.last + 1) pl_stopped();            /* not the tick after the last one: another start */
    pl.last = t;
    pl_go(0);
    for (i = 0; i < pl.n; ) if (!--pl.end[i].left) pl_end(i); else i++;
    if (!pl.live) return 0;
    pl.now = pl_wrap(pl.now + 1);
    if (pl.edit) return 0;
    for (;;) {
        pl.next = pl_wrap(pl.next);
        pl_list(pl.next);
        if (pl.next == pl.now) break;
        pl.next++;
    }
    pl.next++;
    return 0;
}
ROM_STUB(pl_tick_stub, pl_tick);

/* And this with each record that plays: a note, its end (velocity from 0x80) or something else. */
int pl_note(unsigned char *r) {
    struct se_hit h;
    int on = r[4] && r[4] < 0x80;
    if (r[1] < 0x80) {
        if (pl.live) return 0;
        if (on) pl_go(r);
        se_dec(&h, r);
        if (r[3] == SE_ODDS) { if (pl_recs()) R_SEQREC(r); return 0; }    /* never sounds; kept by a recording */
        if (h.x) {                                                        /* (a pitched hit has one too) */
            if (on && se_waits(&h)) se_cp(&pl.wait, &h);
            else if (!pl_recs()) { if (on) pl_hit(&h); }
            else if (on) pl_rec(r, &h);
            else pl_recend(r);
            return 0;
        }
    }
    pl_post(r);
    return 0;
}
ROM_STUB(pl_note_stub, pl_note);

/* From the top, when 1.07's sequencer starts. */
static void pl_start(void) {
    pl_stopped(); pl.next = 0; pl.now = se_ticks(&st.s) - 1;
    pl.live = 1;
}

/* ---- the card, in the tick, under lock 14 ---- */
static void st_put(const unsigned char *r, void *c) {
    int i;
    (void)c;
    for (i = 0; i < 8; i++) st.buf[st.iol++] = r[i];
    if (st.iol == ST_IO) { R_WRITE(st.fd, st.buf, ST_IO); st.iol = 0; }
}

/* Reads pattern st.ptn, or starts a new one of a bar. */
static void st_read(void) {
    struct se_rd d = { 0, 0 };
    int n = 0, i, r = 0;
    st.s.n = 0; st.s.bars = 1;
    if (!st_has(st.ptn)) return;
    se_path(st.path, st.ptn);
    R_LOCK(14);
    st.fd = R_OPEN(st.path, 1);
    if (st.fd >= 0) {
        while (!r && (n = R_READ(st.fd, st.buf, ST_IO)) >= 8)
            for (i = 0; i + 8 <= n && !r; i += 8) r = se_read(&st.s, &d, st.buf + i);
        R_CLOSE(st.fd);
    }
    R_UNLOCK(14);
    if (r < 0) st.err = 1;
    if (r <= 0) { st.s.n = 0; st.s.bars = 1; }
}

/* Writes pattern st.ptn and has 1.07 reload it; a pattern with no hits is deleted. */
static void st_write(void) {
    unsigned char *q;
    if (!st.s.n || !se_at(&st.s, se_ticks(&st.s))) {
        if (st_has(st.ptn)) R_DELPTN(st.ptn);
        st.dirty = 0;
        return;
    }
    se_path(st.path, st.ptn);
    R_LOCK(14);
    R_MKDIR(se_dir);
    R_DELETE(st.path);
    st.fd = R_CREATE(st.path);
    if (st.fd >= 0) {
        st.iol = 0;
        se_write(&st.s, st_put, 0);
        if (st.iol) R_WRITE(st.fd, st.buf, st.iol);
        R_CLOSE(st.fd);
    }
    R_UNLOCK(14);
    if (st.fd < 0) { st.err = 2; return; }
    R_LOADPTN(st.ptn);
    q = SEQ_BLOCK;
    if (*(short *)(q + 2) == st.ptn || *(short *)(q + 4) == st.ptn) R_PTNNEW();
    st.dirty = 0;
}

/* ---- opening and closing ---- */
static int st_request(void *q, int kind, int pad, int vel) {
    int r = 0;
    if (kind != K_PANEL) return st.req(q, kind, pad, vel);
    if (st.stage == 2 && R_HELD(BTN_SUBPAD)) {
        volatile int *h = HOLDST + st.sbank * 12 + pad % 12;
        int was = *h;
        *h = 1;                                     /* down, though its bank may not be the panel's (chr_request) */
        r = st.req(q, kind, st.sbank * 12 + pad % 12, vel);
        *h = was;
    }
    return r;
}

static void st_leds_off(void) {
    int i;
    for (i = 0; i < 65; i++) st.led[i] = 0;
    for (i = 0; i < 12; i++) R_LED(LED_PAD + i, 0);
    for (i = 0; i < 5; i++) R_LED(LED_BANK + i, 0);
    R_LED(LED_REC, 0); R_LED(LED_QTZ, 0); R_LED(LED_LENGTH, 0); R_LED(LED_HOLD, 0); R_LED(LED_BPM, 0);
}

/* The pattern pads of the bank of the current pattern. */
static void st_begin(void) {
    int p = R_SEQGET(2, 0);
    st_leds_off();
    st.stage = 0; st.busy = 0; st.want = 0; st.err = 0; st.nticks = 0; st.quit = 0;
    st.pbank = p >= 0 && p < 120 ? (int)se_div((unsigned)p, 12) : 0;
    st.req = *REQ_PTR;
    *REQ_PTR = st_request;
    if (!st.s.h) st.s.h = R_MALLOC(ST_MAX * sizeof(struct se_hit));
    st.s.max = st.s.h ? ST_MAX : 0;
}

static void st_stop(void) {
    if (st.playing && R_SEQGET(0, 0)) R_SEQSTOP();
    st.playing = 0; st.go = 0;
}

/* The held step's sample, at its pitch; and its end. To a loop without GATE that sounds, 1.07 takes a note for its stop. */
static void st_hear(void) {
    const struct se_hit *h = &st.s.h[se_at(&st.s, st_step(st.held))];
    int on = st.hear[1] || R_PLAYING(st.smp);
    if (st.playing || st.go) return;
    while (!se_is(h, st_smp())) h++;                 /* (the step has a hit) */
    se_rec(h, st.hear);
    st.hear[0] = !PADPTR[st.smp][19] && PADPTR[st.smp][18] == 1;
    if (on && st.hear[0]) R_NOTE(st.hear);
    R_NOTE(st.hear);
}
static void st_hush(void) {
    if (!st.hear[1]) return;
    if (!st.hear[0]) { st.hear[4] |= 0x80; st.hear[5] = 64; }
    R_NOTE(st.hear);
    st.hear[1] = 0;
}

/* Back to the menu. UI task. */
static void st_close(void) {
    st_hush();
    st_stop();
    st_leds_off();
    *REQ_PTR = st.req;
    st.s.n = 0;                                      /* first: the hooks may still read the list */
    if (st.s.h) R_FREE(st.s.h);
    st.s.h = 0;
    H->menu();
}

static int st_init(const struct host *h) {
    H = h;
    if (*SEQ_TICKFN == R_SEQTICK && *SEQ_NOTEFN == R_SEQNOTE) {
        pl.rnd = 0x404E6578u;
        *SEQ_NOTEFN = (unsigned)pl_note_stub;
        *SEQ_TICKFN = (unsigned)pl_tick_stub;
    }
    return 0;
}

/* ---- editing ---- */
static void st_edit(void) { st.dirty = 1; }

static void st_open_pattern(int n) {
    st.ptn = n; st.stage = 1; st.want = 1;
    st.grid = 0; st.page = 0; st.swing = 50; st.held = -1; st.lenview = 0; st.dirty = 0;
    st.volview = st.pend = st.pview = st.semis = 0;
}

/* The pads held let go: what they were on is no longer there. */
static void st_letgo(void) { st.held = -1; st.pend = 0; }
static void st_turn(int page) { st.page = page; st.nticks = 0; st_letgo(); }
/* Another grid or view, on the page where this one starts. */
static void st_view(int grid, int volview) {
    unsigned t = st_t0();
    st.grid = grid; st.volview = volview;
    st_turn((int)se_div(t, st_pticks()));
}

/* A step pad pressed (k 0..11) on the page. */
static void st_press(int k) {
    unsigned t = st_step(k), d = g_tick[st.grid];
    if (st.held >= 0 && st.held != k) {           /* a tie from the held step to this one */
        if (k > st.held) { se_tie(&st.s, st_smp(), st_step(st.held), d, t + d); st_edit(); }
        st.used = 1;
        return;
    }
    st.held = k; st.used = st.hold = 0;
    se_odds(&st.s, st_smp(), t, d, &st.sound, &st.ratchet);
    if (!se_count(&st.s, st_smp(), t, t + d)) {
        if (se_put(&st.s, st_smp(), t, d, st_off(k), 0, 100, 100) < 0) st_say(t_ful);
        else if (st.pview) se_setpitch(&st.s, st_smp(), t, d, st_off(k), st.semis);
        st_edit();
        st.used = 1;
    } else if (st.pview) st.semis = se_semis(&st.s, st_smp(), t, d);
}

static void st_release(int k) {
    unsigned t = st_step(k);
    if (k != st.held) return;
    if (!st.used) { se_clear(&st.s, st_smp(), t, t + g_tick[st.grid]); st_edit(); }
    st.held = -1;
}

/* The volume view: pad k is its column's step at a level, the bottom row's 1. The step's own level clears it, when the
   pad is let go: held, it is for the knobs. */
static void st_vpress(int k) {
    int c = k & 3, l = 3 - (k >> 2), p = st_smp(), v;
    unsigned t = st_step(c), d = g_tick[st.grid];
    st.held = c; st.vpad = k; st.used = 0;
    st.pend &= ~(0x111 << c);
    se_odds(&st.s, p, t, d, &st.sound, &st.ratchet);
    v = se_vol(&st.s, p, t, d);
    if (l == se_level(v)) { st.pend |= 1 << k; st_say(num3(v)); return; }
    if (!v && se_put(&st.s, p, t, d, st_off(c), 0, 100, 100) < 0) { st_say(t_ful); return; }
    se_setvol(&st.s, p, t, d, se_levels[l]);
    st_say(num3(se_levels[l]));
    st_edit();
}

static void st_vrelease(int k) {
    unsigned t = st_step(k & 3);
    if ((st.pend >> k & 1) && !(k == st.vpad && st.used)) { se_clear(&st.s, st_smp(), t, t + g_tick[st.grid]); st_edit(); }
    st.pend &= ~(1 << k);
    if (k == st.vpad) st.held = -1;
}

static void st_bar_clear(int all) {
    unsigned t = se_div(st_t0(), SE_BAR) * SE_BAR;
    se_clear(&st.s, all ? -1 : st_smp(), t, t + SE_BAR);
    st_edit();
}

/* A knob turned while a step is held: 1 its probability, 2 its motif, 3 its ratchet's probability, or in the volume view
   its volume, in the pitch view its pitch. */
static void st_step_knob(int id, int v) {
    unsigned t = st_step(st.held), d = g_tick[st.grid], off = st_off(st.held);
    int p = st_smp(), k, r = 0;
    st.used = 1;
    if (id == KNOB_CTRL2) {
        k = (v * SE_MOTIFS) >> 7;
        r = se_put(&st.s, p, t, d, off, k, st.sound, st.ratchet);
        st_edit(); st_say(0); st.motif = 1 + k;
    } else if (id == KNOB_CTRL3 && st.volview) {
        k = v ? v : 1;
        se_setvol(&st.s, p, t, d, k);
        st_edit(); st_say(num3(k));
    } else if (id == KNOB_CTRL3 && st.pview) {
        if (!se_count(&st.s, p, t, t + d)) return;   /* (cleared while held, or the list is full) */
        k = se_turned(v);
        st.nticks = 0;                               /* the refresh shows it */
        if (k == se_semis(&st.s, p, t, d)) return;
        r = se_setpitch(&st.s, p, t, d, off, st.semis = k);
        st_edit(); st_hear();
    } else {
        k = (v * 101) >> 7;
        if (id == KNOB_CTRL1) { st.sound = k; st_sayodds('P', k); }
        else if (se_motif(&st.s, p, t, d, off) > 0) { st.ratchet = k; st_sayodds('r', k); }
        else { st_say("---"); return; }
        r = se_setodds(&st.s, p, t, d, off, st.sound, st.ratchet);
        st_edit();
    }
    if (r < 0) st_say(t_ful);
}

static int st_edit_event(struct event *e) {
    int id = e->id, v = e->val, k, n;
    if (e->type == 1) {
        if (st.held >= 0 && id <= KNOB_CTRL3) st_step_knob(id, v);
        else if (id == KNOB_CTRL1 && R_HELD(BTN_FUNC)) {    /* the bar's pages: a long pattern has more than the knob */
            n = (int)se_div(SE_BAR, st_pticks());
            st_turn((int)se_div(st_t0(), SE_BAR) * n + ((v * n) >> 7));
        } else if (id == KNOB_CTRL1) {
            st_turn((v * st_npages()) >> 7);
        } else if (id == KNOB_CTRL2 && R_HELD(BTN_QTZ)) {
            k = 50 + ((v * 26) >> 7);
            se_swing(&st.s, st.swing, k);
            st.swing = k; st.qused = 1; st_edit();
            st_say(num('S', k));
        } else if (id == KNOB_CTRL3 && st.lenview) {
            k = v < 32 ? 1 + (v >> 2) : 9 + (v - 32) * 90 / 95;     /* 1..8 a few degrees each, then on to 99 */
            if (k != st.s.bars) { st.s.bars = k; st_edit(); if (st.page >= st_npages()) st_turn(st_npages() - 1); }
        }
        return 0;
    }
    if (id >= 1 && id <= 12) {
        k = id - 1;
        if (R_HELD(BTN_SUBPAD)) { if (v) { st_letgo(); st.smp = st.sbank * 12 + k; st_say(num('A' + st.sbank, k + 1)); } return 0; }
        if (st.volview) { if (v) st_vpress(k); else st_vrelease(k); return 0; }
        if (k >= g_steps[st.grid]) return 0;
        if (v) st_press(k); else st_release(k);
        return 0;
    }
    if (id == BTN_QTZ && !v) {
        if (!st.qused) { st_view((st.grid + 1) & 3, st.volview); st_say(g_name[st.grid]); }
        return 0;
    }
    if (!v) return 0;
    if (id == BTN_SUBPAD && R_HELD(BTN_FUNC)) {
        st_stop();
        st.stage = 3; st.want = 2; st.quit = 1; R_DOTS_ON();
        return 0;
    }
    if (id == BTN_QTZ) st.qused = 0;
    else if (id == BTN_DEL && st.held >= 0) {
        se_clear(&st.s, -1, st_step(st.held), st_step(st.held) + g_tick[st.grid]);
        st.used = 1; st_edit();
    } else if (id >= BTN_BANK && id < BTN_BANK + 5) {
        k = id - BTN_BANK;
        if (R_HELD(BTN_SUBPAD)) st.sbank = st.sbank == k ? k + 5 : k;
        else if (R_HELD(BTN_DEL)) st_bar_clear(0);
    } else if (id == BTN_HOLD && R_HELD(BTN_DEL)) st_bar_clear(1);
    else if (id == BTN_LENGTH) st.lenview = !st.lenview;
    else if (id == BTN_LEVEL) { st.pview = 0; st_view(st.grid, !st.volview); }
    else if (id == BTN_BPM) { st.pview = !st.pview; st_view(st.grid, 0); }
    else if (id == BTN_REC) {
        if (st.playing) st_stop();
        else if (st.dirty) st.want = 3;
        else st.go = 1;
    } else if (id == BTN_CANCEL) {
        st_stop();
        if (R_HELD(BTN_FUNC)) st.stage = 0;
        else { st.stage = 3; st.want = 2; R_DOTS_ON(); }
    }
    return 0;
}

static int st_event(void *page, struct event *e) {
    int id = e->id;
    (void)page;
    if (st.busy || st.want || st.stage == 1 || st.stage == 3) return 0;
    if (st.stage == 2) { pl.edit = 1; st_edit_event(e); pl.edit = 0; return 0; }
    if (e->type != 0 || !e->val) return 0;
    if (id == BTN_CANCEL || (id == BTN_SUBPAD && R_HELD(BTN_FUNC))) { st_close(); return 0; }
    if (id >= BTN_BANK && id < BTN_BANK + 5) { id -= BTN_BANK; st.pbank = st.pbank == id ? id + 5 : id; }
    else if (id >= 1 && id <= 12) {
        if (!st.s.h) { st_say(t_ful); return 0; }
        st_open_pattern(st.pbank * 12 + id - 1);
    }
    return 0;
}

/* ---- the display and LEDs, every 100 ms ---- */
/* Bar and beat, and a dot after them between two beats. */
static void st_show_pos(unsigned t) {
    unsigned bar = se_div(t, SE_BAR), beat = se_div(t - bar * SE_BAR, SE_BEAT);
    unsigned bar0 = bar * 4;
    char *d = st.txt;
    bar++;
    if (bar >= 10) { *d++ = (char)('0' + se_div(bar, 10)); bar -= se_div(bar, 10) * 10; } else *d++ = ' ';
    *d++ = (char)('0' + bar); *d++ = '.'; *d++ = (char)('1' + beat);
    if (t - (bar0 + beat) * SE_BEAT) *d++ = '.';
    *d = 0;
    R_SHOWS(st.txt, 1);
}

static void st_show_motif(void) {
    unsigned char d[3];
    int i;
    se_draw(st.motif - 1, d);
    for (i = 0; i < 3; i++) { R_DOTOFF(i); R_SEGS(i, d[i], 0xFF00, 1); }
}

static void st_leds(void) {
    int i, k, l, n = st_nsteps(), on, all = R_HELD(BTN_HOLD), sub = R_HELD(BTN_SUBPAD), sound, ratchet;
    unsigned d = g_tick[st.grid], t, pos = pl.now;
    if (++st.blink == 10) st.blink = 0;
    for (i = 0; i < 12; i++) {
        on = 0;                                      /* pads 9..12 stay dark where a page has 8 steps */
        if (i < n || st.volview) {
            k = st.volview ? i & 3 : i;
            t = st_step(k);
            l = se_level(se_vol(&st.s, all ? -1 : st_smp(), t, d));
            on = st.volview ? l >= 3 - (i >> 2) : l != 0;
            if (on && !all && !st.playing && st.blink >= 5) {      /* it blinks: set by hand, as 1.07 puts out a pad that ends */
                se_odds(&st.s, st_smp(), t, d, &sound, &ratchet);
                if (sound < 100) on = 0;
            }
            if (st.playing && pos >= t && pos < t + d) on = !l && (i < 4 || !st.volview);     /* the step playing: dark, or lit when empty */
        }
        st_led(LED_PAD + i, on);
    }
    for (i = 0; i < 5; i++) st_led(LED_BANK + i, sub ? (st.sbank == i ? 1 : st.sbank == i + 5 ? 2 : 0) : 0);
    st_led(LED_REC, st.playing);
    st_led(LED_QTZ, st.grid != 0);
    st_led(LED_LENGTH, st.lenview);
    st_led(LED_LEVEL, st.volview);
    st_led(LED_BPM, st.pview);
}

static int st_refresh(void *page) {
    int i;
    (void)page;
    if (st.held < 0 || st.playing || st.go || st.want || st.stage != 2) st_hush();
    if (st.busy || st.want) return 0;
    if (st.pview && st.held >= 0 && ++st.hold > 5) st.used = 1;      /* looked at, not tapped */
    if (st.err) { st_say(st.err == 1 ? t_uns : t_ful); st.err = 0; st.quit = 0; }   /* not saved: stay, showing why */
    if (st.go) {                                     /* the tick saved: play it */
        st.playing = 1;                              /* before `go` ends: the tick takes neither for stopped */
        st.go = 0;
        pl_start();
        R_SEQSET(2, st.ptn, 0);
        R_SEQGO();
    }
    if (st.playing && !R_SEQGET(0, 0)) st.playing = 0;
    if (st.stage == 3) {
        R_DOTS_OFF();
        st.stage = 0;
        if (st.quit) { st_close(); return 0; }
    }
    if (st.stage == 2) st_leds();
    else if (st.stage == 0) {
        for (i = 0; i < 12; i++) st_led(LED_PAD + i, st_has(st.pbank * 12 + i) ? 1 : 2);
        for (i = 0; i < 5; i++) st_led(LED_BANK + i, st.pbank == i ? 1 : st.pbank == i + 5 ? 2 : 0);
        st_led(LED_REC, 0); st_led(LED_QTZ, 0); st_led(LED_LENGTH, 0); st_led(LED_LEVEL, 0); st_led(LED_BPM, 0);
    }
    if (st.nticks) { st.nticks--; if (st.motif) st_show_motif(); else R_SHOWS(st.note, 1); }
    else if (st.stage == 0) {                        /* the pattern bank: A--, as the browser asks for a destination */
        num('A' + st.pbank, 0);
        st.num[1] = st.num[2] = '-';
        R_SHOWS(st.num, 1);
    }
    else if (st.stage == 2 && st.pview && st.held >= 0)
        R_SHOWS(numq(se_semis(&st.s, st_smp(), st_step(st.held), g_tick[st.grid])), 1);
    else if (st.stage == 2 && st.lenview) R_SHOWS(num(' ', st.s.bars), 1);
    else if (st.stage == 2) st_show_pos(st_t0());
    return 0;
}

static void st_tick(int ms) {
    int w = st.want;
    (void)ms;
    se_rnd(&pl.rnd);                                 /* the draws depend on when the pattern starts */
    pl.idle = R_SEQGET(0, 0) ? 0 : pl.idle + 1;
    if (pl.idle >= 2) { pl_stopped(); if (!st.playing && !st.go) pl.live = 0; }   /* stopped */
    if (!w) return;
    st.busy = 1;
    if (w == 1) {
        st_read();
        st.smp = se_first(&st.s, st_slice);
        if (st.smp < 0) st.smp = R_PGET(P_BANK, 0) * 12;
        st.sbank = (int)se_div((unsigned)st.smp, 12);
        st.stage = 2;
    } else {
        st_write();
        if (w == 3 && !st.err) st.go = 1;
    }
    st.want = 0;
    st.busy = 0;
}

PLUGIN(st_init, st_begin, st_event, st_refresh, st_tick);
