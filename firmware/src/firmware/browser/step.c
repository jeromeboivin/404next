/* 404Next: step entry, after the SP-404MKII's step recording. Included by browser.c: it shares the extension file,
   its 16 KB and its entry points, which hand over to the st_* functions here while step entry is open. See
   docs/plans/step-entry-milestone.md for the gestures and why.

   Opening. FUNC + SUB PAD in pattern mode, once the extension has been opened since power-on (its first open puts
   st_ptnev in the pattern page's event slot; the update file has no room to do it earlier), or PATTERN SELECT in the
   browser. The first goes to the Play page and hands the press to the loader there, which opens the extension: its
   open sees `pend` and starts step entry instead of the browser.

   The page. First the pattern pads of a pattern bank (recorded ones lit, empty ones blinking); a pad opens its
   pattern, which the tick reads from the card into a list of hits (steps.h) in a block from Roland's malloc. Then
   the steps of the chosen sample on the pads, a page at a time; CANCEL has the tick write the file back and 1.07
   reload it (load_pattern, as 1.07's copy job does), and shows the pattern pads again.

   Hearing it: REC saves if needed, then starts 1.07's own sequencer on the pattern (as the pattern page does), and
   the step under its tick counter blinks. An edit while it plays is saved half a second later, and the pattern
   starts again from the top: 1.07's sequencer goes silent when the pattern it plays is reloaded.

   Tasks: event and refresh in the UI task, open and tick in the background task that may use the card. While the
   tick reads or writes (`busy`), the UI task leaves the list alone. LEDs are set from the refresh only. */
#include "steps.h"

typedef int (*evfn)(void *page, struct event *e);
#define R_CREATE  ((int (*)(const char *path))0x0C0D2A04)
#define R_WRITE   ((int (*)(int fd, const void *buf, int n))0x0C0D2B30)
#define R_HELD    ((int (*)(int id))0x0C0BEA7C)                       /* 1 while a panel button is held   */
#define R_LOADPTN ((void (*)(int n))0x0C0BB6CC)                       /* reads pattern n's file into RAM  */
#define R_DELPTN  ((void (*)(int n))0x0C0BBCE0)                       /* deletes pattern n, file and RAM  */
#define R_PTNNEW  ((void (*)(void))0x0C0B5484)                        /* after the current one is reloaded */
#define R_SEQGET  ((int (*)(int what, int i))0x0C0B9A8C)              /* 0: playing; 2: the pattern       */
#define R_SEQSET  ((void (*)(int what, int v, int next))0x0C0B9BD4)   /* 2: choose the pattern            */
#define R_SEQGO   ((void (*)(void))0x0C0B9AC0)
#define R_SEQSTOP ((void (*)(void))0x0C0B9AA4)
#define SEQ_TICK  (*(volatile unsigned *)0x0C13B234)                  /* ticks played                     */
#define SEQ_BLOCK (*(unsigned char * volatile *)0x0C13B230)           /* +2 the current pattern, +4 next  */
#define PTN_BARS  ((volatile unsigned short *)0x0CDAE36C)             /* pattern n's bars at [4n]; 0 none */
#define PAGES     ((void * volatile *)0x0CDAF84C)                     /* the page registry                */
#define PTN_EVENT ((evfn volatile *)0x0C12EFFC)                       /* the pattern page's event slot    */
#define PLAY_EVENT ((evfn volatile *)0x0C12E060)                      /* the Play page's (the loader's)   */
#define SLOT_PTN  18

#define BTN_SUBPAD 0
#define BTN_HOLD   14
#define BTN_FUNC   20
#define BTN_PTN    22
#define BTN_LENGTH 23
#define BTN_QTZ    24
#define BTN_DEL    31
#define LED_HOLD   48
#define LED_LENGTH 14
#define LED_QTZ    15
#define KNOB_CTRL2 1
#define KNOB_CTRL3 2
#define ST_MAX     4096          /* hits: 32 KB */
#define ST_IO      512           /* bytes read or written at a time */
/* The browser is closed while step entry is open: its folder entry and path buffers serve as step entry's. */
#define ST_BUF     b.entry
#define ST_PATH    b.path

/* The grids: a step's ticks and the steps on a page (16, 32, 8.3, 16.3). */
static const unsigned char g_tick[4] = { 24, 12, 32, 16 };
static const unsigned char g_steps[4] = { 8, 8, 12, 12 };
static const char * const g_name[4] = { " 16", " 32", " 8.3", "16.3" };

static const char t_stp[] = "STP";

static struct {
    int on, stage;               /* stage: 0 the pattern pads, 1 reading, 2 editing, 3 writing */
    volatile int busy, want;     /* want: 1 read, 2 write, 3 write then play */
    int pend;                    /* FUNC + SUB PAD in pattern mode asked for step entry */
    evfn ptnev;                  /* the pattern page's own event */
    reqfn req;                   /* the play request before opening */
    struct se s;
    int ptn, pbank;              /* the pattern edited (0..119); the pattern bank shown (0..9) */
    int smp, sbank;              /* the sample (0..119); its bank, while choosing */
    int grid, page, swing;
    int held, used;              /* the step pad held (0..11, -1 none), and whether a gesture used it */
    int qused, lenview;          /* QUANTIZE held turned CTRL 2; the length view is on */
    int dirty, playing, go, edits;   /* edits: refreshes left before an edit made while playing is saved */
    int err;                     /* the tick's message for the refresh */
    const char *note; int nticks;
    int fd, iol;
    char txt[6];
    unsigned char led[65];       /* each LED's state + 1 as last set, 0 unknown: a blink set again restarts */
} st = { 0, 0, 0, 0, 0, 0, 0 };

static unsigned st_pticks(void) { return (unsigned)g_tick[st.grid] * g_steps[st.grid]; }
static int st_npages(void) { return (int)se_div(se_ticks(&st.s), st_pticks()); }
static unsigned st_t0(void) { return (unsigned)st.page * st_pticks(); }
static int st_has(int n) { return PTN_BARS[4 * n] != 0; }
static void st_say(const char *t) { st.note = t; st.nticks = 10; }
static void st_led(int id, int v) { if (st.led[id] != v + 1) { st.led[id] = (unsigned char)(v + 1); R_LED(id, v); } }

/* Step k of the page: its start, and where a hit of it goes (swing on the sixteenths' second of each eighth). */
static unsigned st_step(int k) { return st_t0() + (unsigned)k * g_tick[st.grid]; }
static unsigned st_off(int k) { return st.grid == 0 && (k & 1) ? se_offset(st.swing) : 0; }

/* ---- the card, in the tick, under lock 14 ---- */
static void st_put(const unsigned char *r, void *c) {
    int i;
    (void)c;
    for (i = 0; i < 8; i++) ST_BUF[st.iol++] = r[i];
    if (st.iol == ST_IO) { R_WRITE(st.fd, ST_BUF, ST_IO); st.iol = 0; }
}

/* Reads pattern st.ptn, or starts a new one of a bar. */
static void st_read(void) {
    struct se_rd d = { 0, 0 };
    int n = 0, i, r = 0;
    st.s.n = 0; st.s.bars = 1;
    if (!st_has(st.ptn)) return;
    se_path(ST_PATH, st.ptn);
    R_LOCK(14);
    st.fd = R_OPEN(ST_PATH, 1);
    if (st.fd >= 0) {
        while (!r && (n = R_READ(st.fd, ST_BUF, ST_IO)) >= 8)
            for (i = 0; i + 8 <= n && !r; i += 8) r = se_read(&st.s, &d, ST_BUF + i);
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
    se_path(ST_PATH, st.ptn);
    R_LOCK(14);
    R_MKDIR(se_dir);
    R_DELETE(ST_PATH);
    st.fd = R_CREATE(ST_PATH);
    if (st.fd >= 0) {
        st.iol = 0;
        se_write(&st.s, st_put, 0);
        if (st.iol) R_WRITE(st.fd, ST_BUF, st.iol);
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
    if (kind != K_PANEL) return st.req(q, kind, pad, vel);
    if (st.stage == 2 && R_HELD(BTN_SUBPAD)) return st.req(q, kind, st.sbank * 12 + pad % 12, vel);
    return 0;
}

static void st_leds_off(void) {
    int i;
    for (i = 0; i < 65; i++) st.led[i] = 0;
    for (i = 0; i < 12; i++) R_LED(LED_PAD + i, 0);
    for (i = 0; i < 5; i++) R_LED(LED_BANK + i, 0);
    R_LED(LED_REC, 0); R_LED(LED_QTZ, 0); R_LED(LED_LENGTH, 0); R_LED(LED_HOLD, 0);
}

/* The pattern pads of the bank of the current pattern. */
static void st_begin(void) {
    int p = R_SEQGET(2, 0);
    st_leds_off();
    st.on = 1; st.stage = 0; st.busy = 0; st.want = 0; st.err = 0; st.nticks = 0;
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

/* Back to pattern mode. UI task. */
static int st_close(void) {
    st_stop();
    st_leds_off();
    *REQ_PTR = st.req;
    if (st.s.h) R_FREE(st.s.h);
    st.s.h = 0; st.s.n = 0;
    st.on = 0;
    R_SETPAGE(0, SLOT_PTN);
    return -1;
}

/* FUNC + SUB PAD in pattern mode: on to the Play page, where the loader takes the same press and opens us. */
static int st_ptnev(void *page, struct event *e) {
    if (e->type == 0 && e->id == BTN_SUBPAD && e->val && R_HELD(BTN_FUNC)) {
        st.pend = 1;
        R_SETPAGE(0, 1);
        return (*PLAY_EVENT)(PAGES[1], e);
    }
    return st.ptnev(page, e);
}

/* From the extension's open: puts the pattern-mode hook in, and starts step entry if it was asked for. */
static int st_open(void) {
    if (*PTN_EVENT != st_ptnev) { st.ptnev = *PTN_EVENT; *PTN_EVENT = st_ptnev; }
    if (!st.pend) return 0;
    st.pend = 0;
    st_begin();
    return 1;
}

/* ---- editing ---- */
static void st_edit(void) { st.dirty = 1; st.edits = 5; }

static void st_open_pattern(int n) {
    st.ptn = n; st.stage = 1; st.want = 1;
    st.grid = 0; st.page = 0; st.swing = 50; st.held = -1; st.lenview = 0; st.dirty = 0;
}

/* A step pad pressed (k 0..11) on the page. */
static void st_press(int k) {
    unsigned t = st_step(k), d = g_tick[st.grid];
    if (st.held >= 0 && st.held != k) {           /* a tie from the held step to this one */
        if (k > st.held) { se_tie(&st.s, st.smp, st_step(st.held), d, t + d); st_edit(); }
        st.used = 1;
        return;
    }
    st.held = k; st.used = 0;
    if (!se_count(&st.s, st.smp, t, t + d)) {
        if (se_put(&st.s, st.smp, t, d, st_off(k), 1) < 0) st_say(t_ful);
        st_edit();
        st.used = 1;
    }
}

static void st_release(int k) {
    unsigned t = st_step(k);
    if (k != st.held) return;
    if (!st.used) { se_clear(&st.s, st.smp, t, t + g_tick[st.grid]); st_edit(); }
    st.held = -1;
}

static void st_bar_clear(int all) {
    unsigned t = se_div(st_t0(), SE_BAR) * SE_BAR;
    se_clear(&st.s, all ? -1 : st.smp, t, t + SE_BAR);
    st_edit();
}

static int st_edit_event(struct event *e) {
    int id = e->id, v = e->val, k, n;
    if (e->type == 1) {
        if (id == KNOB_CTRL1) {
            n = st_npages();
            k = (v * n) >> 7;
            st.page = k < n ? k : n - 1;
        } else if (id == KNOB_CTRL2 && st.held >= 0) {
            k = 1 + ((v * 4) >> 7);
            if (se_put(&st.s, st.smp, st_step(st.held), g_tick[st.grid], st_off(st.held), k) < 0) st_say(t_ful);
            st.used = 1; st_edit();
            st.txt[0] = 'R'; st.txt[1] = ' '; st.txt[2] = (char)('0' + k); st.txt[3] = 0; st_say(st.txt);
        } else if (id == KNOB_CTRL2 && R_HELD(BTN_QTZ)) {
            k = 50 + ((v * 26) >> 7);
            se_swing(&st.s, st.swing, k);
            st.swing = k; st.qused = 1; st_edit();
            st_say(num('S', k));
        } else if (id == KNOB_CTRL3 && st.lenview) {
            k = v < 32 ? 1 + (v >> 2) : 9 + (v - 32) * 90 / 95;     /* 1..8 a few degrees each, then on to 99 */
            if (k != st.s.bars) { st.s.bars = k; st_edit(); if (st.page >= st_npages()) st.page = st_npages() - 1; }
        }
        return 0;
    }
    if (id >= 1 && id <= 12) {
        k = id - 1;
        if (R_HELD(BTN_SUBPAD)) { if (v) { st.smp = st.sbank * 12 + k; st_say(num('A' + st.sbank, k + 1)); } return 0; }
        if (k >= g_steps[st.grid]) {               /* pads 9..12: the bar's beats */
            if (v) st.page = (int)se_div(st_t0(), SE_BAR) * (int)se_div(SE_BAR, st_pticks()) +
                             (int)se_div((unsigned)(k - 8) * SE_BEAT, st_pticks());
            return 0;
        }
        if (v) st_press(k); else st_release(k);
        return 0;
    }
    if (id == BTN_QTZ && !v) {
        if (!st.qused) { st.grid = (st.grid + 1) & 3; st.page = (int)se_div(st_t0(), st_pticks()); st_say(g_name[st.grid]); }
        return 0;
    }
    if (!v) return 0;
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
    if (st.stage == 2) return st_edit_event(e);
    if (e->type != 0 || !e->val) return 0;
    if (id == BTN_CANCEL) return st_close();
    if (id >= BTN_BANK && id < BTN_BANK + 5) { id -= BTN_BANK; st.pbank = st.pbank == id ? id + 5 : id; }
    else if (id >= 1 && id <= 12) {
        if (!st.s.h) { st_say(t_ful); return 0; }
        st_open_pattern(st.pbank * 12 + id - 1);
    }
    return 0;
}

/* ---- the display and LEDs, every 100 ms ---- */
static void st_show_pos(unsigned t) {
    unsigned bar = se_div(t, SE_BAR), beat = se_div(t - bar * SE_BAR, SE_BEAT);
    char *d = st.txt;
    bar++;
    if (bar >= 10) { *d++ = (char)('0' + se_div(bar, 10)); bar -= se_div(bar, 10) * 10; } else *d++ = ' ';
    *d++ = (char)('0' + bar); *d++ = '.'; *d++ = (char)('1' + beat); *d = 0;
    R_SHOWS(st.txt, 1);
}

static void st_leds(void) {
    int i, v, n = g_steps[st.grid], on, all = R_HELD(BTN_HOLD), sub = R_HELD(BTN_SUBPAD);
    unsigned d = g_tick[st.grid], t0 = st_t0(), pos = 0, pb = 0, bar;
    if (st.playing) {
        pos = SEQ_TICK;
        pos -= se_div(pos, se_ticks(&st.s)) * se_ticks(&st.s);
    }
    for (i = 0; i < 12; i++) {
        if (i < n) {
            on = se_count(&st.s, all ? -1 : st.smp, t0 + (unsigned)i * d, t0 + (unsigned)(i + 1) * d) != 0;
            if (st.playing && pos >= t0 + (unsigned)i * d && pos < t0 + (unsigned)(i + 1) * d) on = !on;
            v = on;
        } else {                                     /* the bar's beats */
            bar = se_div(t0, SE_BAR) * SE_BAR;
            pb = bar + (unsigned)(i - 8) * SE_BEAT;
            v = st.playing && pos >= pb && pos < pb + SE_BEAT ? 2 : pb >= t0 && pb < t0 + st_pticks();
        }
        st_led(LED_PAD + i, v);
    }
    for (i = 0; i < 5; i++) st_led(LED_BANK + i, sub ? (st.sbank == i ? 1 : st.sbank == i + 5 ? 2 : 0) : 0);
    st_led(LED_REC, st.playing);
    st_led(LED_QTZ, st.grid != 0);
    st_led(LED_LENGTH, st.lenview);
}

static int st_refresh(void *page) {
    int i;
    (void)page;
    if (st.busy || st.want) return 0;
    if (st.err) { st_say(st.err == 1 ? t_uns : t_ful); st.err = 0; }
    if (st.go) {                                     /* the tick saved: play it */
        st.go = 0;
        R_SEQSET(2, st.ptn, 0);
        R_SEQGO();
        st.playing = 1;
    }
    if (st.playing && !R_SEQGET(0, 0)) st.playing = 0;
    if (st.playing && st.dirty && st.edits && !--st.edits) {   /* reloading stops 1.07's sequencer: again from the top */
        R_SEQSTOP();
        st.want = 3;
        return 0;
    }
    if (st.stage == 3) { R_DOTS_OFF(); st.stage = 0; }
    if (st.stage == 2) st_leds();
    else if (st.stage == 0) {
        for (i = 0; i < 12; i++) st_led(LED_PAD + i, st_has(st.pbank * 12 + i) ? 1 : 2);
        for (i = 0; i < 5; i++) st_led(LED_BANK + i, st.pbank == i ? 1 : st.pbank == i + 5 ? 2 : 0);
        st_led(LED_REC, 0); st_led(LED_QTZ, 0); st_led(LED_LENGTH, 0);
    }
    if (st.nticks) { st.nticks--; R_SHOWS(st.note, 1); }
    else if (st.stage == 0) R_SHOWS(t_stp, 1);
    else if (st.stage == 2 && st.lenview) R_SHOWS(num(' ', st.s.bars), 1);
    else if (st.stage == 2) st_show_pos(st_t0());
    return 0;
}

static void st_tick(int ms) {
    int w = st.want;
    (void)ms;
    if (!w) return;
    st.busy = 1;
    if (w == 1) {
        st_read();
        st.smp = st.s.n ? st.s.h[0].p : R_PGET(P_BANK, 0) * 12;
        st.sbank = (int)se_div((unsigned)st.smp, 12);
        st.stage = 2;
    } else {
        st_write();
        if (w == 3 && !st.err) st.go = 1;
    }
    st.want = 0;
    st.busy = 0;
}
