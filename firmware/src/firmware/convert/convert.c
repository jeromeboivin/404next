/* 404Next conversion: what the drums play (../drums), their pattern or their chain, made into samples on the pads of a bank
   and a pattern of the SP-404's that plays them. A plugin (../plugin.h) that SHIFT + RESAMPLE opens from the drums' page.
   tracks.h says what goes on which pad and where the hits go.

   The page. First the bank for the samples: its pads blink where one goes, and are lit where it would take another's
   place. REC, then the pattern's pad, as step entry shows them; REC. It asks before it replaces anything. CANCEL steps
   back, and stops the work: the samples already made stay, no pattern is written.

   The work. For each pad the tick has the drums make the sound (drums/api.h) into a file, and the UI task has 1.07 import
   it. Then the tick sets the pads and writes the pattern, and the UI task chooses it, at the drums' tempo.

   How loud. A sample is the sound hit as an accent is, and the plain hits get the volume that makes them as loud as they
   were. Where an accent would be cut at full scale and the pattern has none, it is the sound hit plainly.

   The pads: GATE and LOOP off, and a mute group for each column of the drums that has more than one sound here, as they cut
   each other there. */
#include "../plugin.h"
#include "../drums/api.h"
#include "tracks.h"

#define BTN_RESAMPLE 33
#define LED_RESAMPLE 17

#define R_LOADPTN  ((void (*)(int n))0x0C0BB6CC)           /* reads pattern n's file into RAM */
#define R_PTNNEW   ((void (*)(void))0x0C0B5484)            /* after the current one is reloaded */
#define R_SEQSET   ((void (*)(int what, int v, int next))0x0C0B9BD4)   /* 2: choose the pattern. UI task */
#define R_SEQSTOP  ((void (*)(void))0x0C0B9AA4)            /* UI task */
#define R_SETTEMPO ((void (*)(int bpm100))0x0C0B2A44)      /* 4000 to 20000 */
#define P_TEMPO    27                                      /* parameter: the patterns' BPM, which 1.07 saves */
#define PTN_BARS   ((volatile unsigned short *)0x0CDAE36C) /* pattern n's bars at [4n]; 0 none */
#define R_SAVEINFO ((int (*)(void))0x0C089DE4)             /* PAD_INFO.BIN; 0 done. Takes lock 14 itself */

/* The fork's mute groups (src/tools/build.py checks it): each pad's, 0 none, 1..10; and the time since they changed. */
#define MUTE_TAB   ((unsigned char *)0x0C0CE458)
#define MUTE_DIRTY (*(volatile int *)(MUTE_TAB + 128))
#define GROUPS     10

#define HITS       4096          /* 48 KB */
#define IO         512

static const char t_pad[] = "PAD", t_ptn[] = "PTN", t_rep[] = "REP", t_prt[] = "PRT", t_chp[] = "CHP", t_ful[] = "FUL",
                  t_ejc[] = "EJC", t_err[] = "ERR", t_don[] = "DON", t_enp[] = "ENP", t_end[] = "END";

enum { ST_BANK, ST_PTN, ST_REP, ST_RUN, ST_DONE };
enum { RN_OFF, RN_MAKE, RN_FILE, RN_IMPORT, RN_WRITE, RN_SET };         /* RN_MAKE and RN_WRITE are the tick's */

static const struct host *H;
static const struct drums_api *D;

static struct {
    int stage, dbank, pbank, ptn;            /* the bank for the samples; of patterns; the pattern or -1 */
    int n, heard;                            /* the hits; the drums' pattern */
    struct cv_pad pad[CV_PADS];
    volatile int run, cancel;
    int at, wait;                            /* the pad being made; ticks to let go by */
    const char *file;
    const char *volatile err;
    reqfn req;
    const char *note; int nticks;
    struct se s;
    int fd, iol;
    char txt[4];
    unsigned char led[65];                   /* each LED's state + 1 as last set, 0 unknown */
    char path[32];
    unsigned char buf[IO] __attribute__((aligned(4)));
} c;

/* ------------------------------------------------------------------ the work (the tick) */

/* The plain hits' volume next to an accent's. */
static int volume(unsigned plain, unsigned accent) {
    unsigned v;
    while ((plain | accent) >> 24) { plain >>= 1; accent >>= 1; }
    v = se_div(plain * 127 + (accent >> 1), accent);
    return v < 1 ? 1 : v > 127 ? 127 : (int)v;
}

/* The sound for pad c.at into a file. */
static void make(void) {
    struct cv_pad *p = &c.pad[c.at];
    struct dr_take t[2];
    int i, r;
    if (p->key == CV_NONE) { c.at++; return; }
    for (i = 0; i < 2; i++) {
        t[i].key = p->key; t[i].pitch = p->pitch; t[i].morph = p->morph; t[i].vel = i ? 127 : 64;
        r = D->sample(&t[i], 0);
        if (r > 0) return;                       /* the drums aren't ready: at the next tick */
    }
    i = p->accent || t[1].peak <= 32767;
    if (!t[i].loud) { p->key = CV_NONE; c.at++; return; }                    /* silent */
    p->vol = (u8)(i ? volume(t[0].loud, t[1].loud) : 127);
    if (D->sample(&t[i], &c.file)) { c.err = R_CARDOK() ? t_ful : t_ejc; return; }
    c.run = RN_FILE;
}

/* The pads as one-shots, and their mute groups: free ones, as long as there are. */
static void pads(void) {
    unsigned char *g = MUTE_TAB, *e;
    unsigned used = 1, col;
    int i, k, n, first = c.dbank * 12;
    for (i = 0; i < 120; i++) if (i < first || i >= first + CV_PADS || c.pad[i - first].key == CV_NONE) used |= 1u << g[i];
    for (i = 0; i < CV_PADS; i++) {
        if (c.pad[i].key == CV_NONE) continue;
        e = (unsigned char *)PADINFO + (first + i) * 32;
        e[18] = e[19] = 0;
        g[first + i] = 0;
    }
    for (col = 0; col < DR_LANES; col++) {
        for (i = n = 0; i < CV_PADS; i++) n += c.pad[i].key != CV_NONE && (c.pad[i].key & 3) == col;
        for (k = 1; k <= GROUPS && used >> k & 1; k++) ;
        if (n < 2 || k > GROUPS) continue;
        used |= 1u << k;
        for (i = 0; i < CV_PADS; i++) if (c.pad[i].key != CV_NONE && (c.pad[i].key & 3) == col) g[first + i] = (unsigned char)k;
    }
    MUTE_DIRTY = 1;
    if (R_SAVEINFO()) c.err = R_CARDOK() ? t_ful : t_ejc;
}

static void put(const unsigned char *r, void *x) {
    int i;
    (void)x;
    for (i = 0; i < 8; i++) c.buf[c.iol++] = r[i];
    if (c.iol == IO) { if (R_WRITE(c.fd, c.buf, IO) != IO) c.err = t_ful; c.iol = 0; }
}
/* The pattern's file, which 1.07 then reads. */
static void pattern(void) {
    unsigned char *q = SEQ_BLOCK;
    if (!(c.s.h = R_MALLOC(HITS * sizeof *c.s.h))) { c.err = t_err; return; }
    c.s.max = HITS;
    if (cv_hits(D->bank, c.heard, c.pad, c.dbank * 12, &c.s)) c.err = t_ful;
    else {
        se_path(c.path, c.ptn);
        R_LOCK(14);
        R_MKDIR(se_dir);
        R_DELETE(c.path);
        c.fd = R_CREATE(c.path);
        if (c.fd >= 0) {
            c.iol = 0;
            se_write(&c.s, put, 0);
            if (c.iol && R_WRITE(c.fd, c.buf, c.iol) != c.iol) c.err = t_ful;
            R_CLOSE(c.fd);
        } else c.err = t_ful;
        if (c.err) R_DELETE(c.path);
        R_UNLOCK(14);
        if (c.err && !R_CARDOK()) c.err = t_ejc;
        R_LOADPTN(c.ptn);
        if (*(short *)(q + 2) == c.ptn || *(short *)(q + 4) == c.ptn) R_PTNNEW();
    }
    R_FREE(c.s.h);
}

static void cv_tick(int ms) {
    (void)ms;
    if (c.run == RN_MAKE) {
        while (c.at < CV_PADS && c.pad[c.at].key == CV_NONE) c.at++;
        if (c.cancel || c.err) c.run = RN_SET;
        else if (c.at == CV_PADS) { c.wait = 2; c.run = RN_WRITE; }
        else make();
    } else if (c.run == RN_WRITE && --c.wait <= 0) {     /* the fork's tick has seen the last sample: it keeps the groups */
        pads();
        if (!c.err) pattern();
        c.run = RN_SET;
    }
}

/* ------------------------------------------------------------------ the page (UI task) */

static int has(int n) { return PTN_BARS[4 * n] != 0; }
static void say(const char *t) { c.note = t; c.nticks = 10; }
static void led(int id, int v) {                 /* on and off are set again every time: 1.07 lights a pad that plays */
    if (v != 2 || c.led[id] != v + 1) { c.led[id] = (unsigned char)(v + 1); R_LED(id, v); }
}
/* A bank, and a number in it from 0; -1: none. */
static const char *place(int bank, int n) {
    c.txt[0] = (char)('A' + bank);
    c.txt[1] = (char)(n < 0 ? '-' : n >= 9 ? '1' : ' ');
    c.txt[2] = (char)(n < 0 ? '-' : n >= 9 ? '0' + n - 9 : '1' + n);
    c.txt[3] = 0;
    return c.txt;
}

static int cv_request(void *q, int kind, int pad, int vel) {
    return kind == K_PANEL || c.stage == ST_RUN ? 0 : c.req(q, kind, pad, vel);
}
static void close(void) {
    int i;
    for (i = 0; i < 12; i++) R_LED(LED_PAD + i, 0);
    for (i = 0; i < 5; i++) R_LED(LED_BANK + i, 0);
    R_LED(LED_REC, 0); R_LED(LED_PTN, 0); R_LED(LED_RESAMPLE, 0);
    *REQ_PTR = c.req;
}

static void cv_open(void) {
    int p = R_SEQGET(2, 0), i;
    D = H->plugin(PG_DRUMS)->api;
    for (i = 0; i < (int)sizeof c.led; i++) c.led[i] = 0;
    c.stage = ST_BANK;
    c.run = RN_OFF;
    c.dbank = R_PGET(P_BANK, 0);
    c.pbank = p >= 0 && p < 120 ? (int)se_div((unsigned)p, 12) : 0;
    c.ptn = -1;
    c.heard = D->pattern();
    c.n = cv_plan(D->bank, c.heard, c.pad);
    c.req = *REQ_PTR;
    *REQ_PTR = cv_request;
    say(t_pad);
}

/* Why the bank can't take the samples, or 0. */
static const char *closed(void) {
    int i;
    if (R_PGET(P_PROTECT + c.dbank, -1)) return t_prt;
    for (i = c.dbank * 12; i < c.dbank * 12 + 12; i++) if (PADPTR[i] != PADINFO + i * 32) return t_chp;    /* slices */
    return 0;
}
static int replaces(void) {
    int i;
    for (i = 0; i < CV_PADS; i++) if (c.pad[i].key != CV_NONE && R_HAS(c.dbank * 12 + i)) return 1;
    return has(c.ptn);
}
static void start(void) {
    if (!R_CARDOK()) { say(t_ejc); return; }
    D->play(0);
    if (R_SEQGET(0, 0)) R_SEQSTOP();
    c.at = 0; c.cancel = 0; c.err = 0; c.nticks = 0;
    c.stage = ST_RUN;
    c.run = RN_MAKE;
}

static int cv_event(void *page, struct event *e) {
    int id = e->id, k;
    const char *no;
    (void)page;
    if (e->type || !e->val || c.stage == ST_DONE) return 0;
    if (c.stage == ST_RUN) { if (id == BTN_CANCEL) c.cancel = 1; return 0; }
    if (id == BTN_SUBPAD && R_HELD(BTN_FUNC)) { close(); H->menu(); return 0; }
    if (id == BTN_CANCEL) {
        c.nticks = 0;
        if (c.stage == ST_BANK) { close(); H->go(PG_DRUMS); }
        else { c.stage--; if (c.stage == ST_BANK) say(t_pad); }
    } else if (id >= BTN_BANK && id < BTN_BANK + 5) {
        int *b = c.stage == ST_BANK ? &c.dbank : &c.pbank;
        k = id - BTN_BANK;
        *b = *b == k ? k + 5 : k;
        c.nticks = 0;
        if (c.stage != ST_BANK) { c.stage = ST_PTN; c.ptn = -1; }
    } else if (id >= 1 && id <= 12) {
        if (c.stage == ST_BANK) return 0;
        c.stage = ST_PTN; c.ptn = c.pbank * 12 + id - 1; c.nticks = 0;
    } else if (id == BTN_REC) {
        if (c.stage == ST_BANK) {
            if (c.n <= 0) say(c.n ? t_ful : t_enp);
            else if ((no = closed()) != 0) say(no);
            else { c.stage = ST_PTN; c.ptn = -1; say(t_ptn); }
        } else if (c.stage == ST_PTN && c.ptn >= 0 && replaces()) { c.stage = ST_REP; c.nticks = 0; }
        else if (c.ptn >= 0) start();
    }
    return 0;
}

static void leds(void) {
    int i, v, bank = c.stage == ST_PTN || c.stage == ST_REP ? c.pbank : c.dbank;
    for (i = 0; i < 12; i++) {
        if (c.stage == ST_PTN || c.stage == ST_REP) {
            v = c.ptn >= 0 ? c.ptn == bank * 12 + i : has(bank * 12 + i) ? 1 : 2;
        } else if (c.pad[i].key == CV_NONE) v = 0;
        else if (c.stage == ST_BANK) v = R_HAS(bank * 12 + i) ? 1 : 2;
        else v = i < c.at ? 1 : i == c.at ? 2 : 0;
        led(LED_PAD + i, v);
    }
    for (i = 0; i < 5; i++) led(LED_BANK + i, bank == i ? 1 : bank == i + 5 ? 2 : 0);
    led(LED_RESAMPLE, c.stage == ST_BANK || c.stage == ST_RUN);
    led(LED_PTN, c.stage == ST_PTN || c.stage == ST_REP);
    led(LED_REC, c.stage == ST_RUN || c.stage == ST_DONE ? 0 : c.stage == ST_PTN && c.ptn < 0 ? 0 : 2);
}

/* 1.07's side of the work. */
static void run(void) {
    int r;
    if (c.run == RN_FILE) {
        if (H->import(c.file, c.dbank * 12 + c.at, 0)) { c.err = t_err; c.run = RN_SET; }
        else c.run = RN_IMPORT;
    } else if (c.run == RN_IMPORT && (r = H->importing()) != 1) {
        if (r) c.err = r == IMP_NOCARD ? t_ejc : r == IMP_PROTECTED ? t_prt : t_ful;
        c.at++;
        c.run = RN_MAKE;
    } else if (c.run == RN_SET) {
        c.run = RN_OFF;
        if (c.err || c.cancel) {
            c.n = cv_plan(D->bank, c.heard, c.pad);          /* the volumes and what was silent, again */
            c.stage = ST_PTN;
            say(c.err ? c.err : t_end);
            return;
        }
        R_SEQSET(2, c.ptn, 0);
        if (!D->bank->follow) {
            r = D->bank->bpm;
            if (r > 200) r = 200;
            R_SETTEMPO(r * 100);
            R_PSET(P_TEMPO, r, -1);
        }
        c.stage = ST_DONE;
        say(t_don);
    }
}

static int cv_refresh(void *page) {
    (void)page;
    run();
    if (c.stage == ST_DONE && c.nticks == 1) { close(); H->go(PG_DRUMS); return 0; }
    leds();
    if (c.nticks) { c.nticks--; R_SHOWS(c.note, 1); }
    else if (c.stage == ST_REP) R_SHOWS(t_rep, 1);
    else if (c.stage == ST_RUN) R_SHOWS(c.at < CV_PADS ? place(c.dbank, c.at) : t_ptn, 1);
    else if (c.stage == ST_PTN) R_SHOWS(place(c.pbank, c.ptn < 0 ? -1 : c.ptn - c.pbank * 12), 1);
    else R_SHOWS(place(c.dbank, -1), 1);
    return 0;
}

static int cv_init(const struct host *h) { H = h; return 0; }

PLUGIN(cv_init, cv_open, cv_event, cv_refresh, cv_tick);
