/* 404Next: the sidechain, after the SP-404MKII's SIDE CHAIN: while the key pads sound, the other pads are turned
   down (ducking), and come back as the key fades. Included by browser.c: it shares the extension file, its 16 KB
   and its entry points (x_open .. x_tick below). See docs/plans/sidechain-milestone.md.

   Each pad has a role: a target (the default: turned down), a key (what turns them down), or left alone. The
   settings are the MKII's: threshold, ratio, release and makeup gain (duck.h), and on or off.

   The page. SHIFT + SUB PAD opens the extension on the page used last; SUB PAD goes from the browser's folders to
   the sidechain page and back. On the page: the pads of the bank show their roles (a key lit, a pad left alone
   blinking, a target dark) and a pad pressed takes the next role; the bank buttons choose the bank; CTRL 1 sets the
   threshold, CTRL 2 the ratio, CTRL 3 the release and SHIFT + CTRL 3 the makeup gain, each shown for a second; REC
   turns the sidechain on and off (REC lit: on); CANCEL closes. The display shows S.on or S.oF, or while the targets
   are turned down by 1 dB or more, by how much (-12). Panel pads don't play on the page; patterns and MIDI do.
   The settings are kept in /404NEXT/SIDECHN.BIN, written half a second after the last change, and read the first
   time the extension opens after power-on: the sidechain works from then on, the extension closed or not.

   The sound. While the sidechain is on and a pad is a key, the mixer pointer runs sc_stub (mixchain.h). For each
   block of 32 frames it adds up the key voices' samples as 1.07's mixer will (sample x level x gain >> 17), takes
   the block's peak, and works out the targets' gain (duck.h). Then it scales the target voices' level words by that
   gain, runs the mixer, and puts the words back: the mix is 1.07's own, on whatever bus 1.07 put each voice, so the
   effects, the resample and the line input are as before. At unity gain (no key over the threshold, no makeup) no
   word changes, and with the sidechain off the hook isn't in the chain at all: the sound is 1.07's bit for bit.

   The voices. The mixer gets 1.07's voice table: for each of its 12 voices, at these word offsets, a pointer to the
   voice's object (whose first byte is the pad, 0..119, or 0xFF when idle), the left and right sample pointers
   (the mixer reads 32 frames from each), the level and the gain. 1.07 rewrites the level and gain words before
   every block. */
#include "duck.h"

#define R_CREATE  ((int (*)(const char *path))0x0C0D2A04)
#define R_WRITE   ((int (*)(int fd, const void *buf, int n))0x0C0D2B30)
#define R_CARDOK  ((int (*)(void))0x0C0EF484)              /* a card is in and ready */
#define R_HELD    ((int (*)(int id))0x0C0BEA7C)            /* 1 while a panel button is held */

#define VOICES     12
#define V_OBJ      0             /* word offsets in the voice table */
#define V_LEFT     24
#define V_RIGHT    36
#define V_LEVEL    48
#define V_GAIN     60
#define PADS       120

#define BTN_SUBPAD 0
#define BTN_SHIFT  20
#define LED_SUBPAD 62
#define KNOB_CTRL2 1
#define KNOB_CTRL3 2

#define ROLE_TARGET 0
#define ROLE_KEY    1
#define ROLE_KEEP   2

#define SC_MAGIC   0x53434831u   /* "SCH1" */
#define SC_QUIET   500           /* ms after the last change before the file is written */
#define SC_SHOW    10            /* refreshes a value stays on the display */

struct sc_file {
    unsigned magic;
    unsigned char on;
    struct duck_set set;
    unsigned char spare[3];
    unsigned char role[PADS];
};

static const char sc_path[] = "/404NEXT/SIDECHN.BIN";
static const char t_scon[] = "S.ON";
static const char t_scoff[] = "S.OF";

static struct {
    struct sc_file f;
    struct duck d;
    volatile int keys;           /* pads that are keys, with the sidechain on: the hook is linked */
    int loaded, dirty;           /* dirty: ms since an unsaved change, 0 none */
    int bank, leds, show;        /* the bank shown, 0..9; the LEDs need setting; refreshes left showing txt */
    reqfn req;
    char txt[5];
} sc;

static int x_page;               /* the extension's page: 0 the browser, 1 the sidechain */

/* ------------------------------------------------------------------ the sound (audio interrupt) */

__attribute__((used, noinline)) static void sc_mix(void *voices, int n) {
    unsigned *v = voices, keep[VOICES], g, peak = 0, a;
    int j, i, k, key[VOICES], nk = 0, l, r;
    const short *pl, *pr;
    unsigned char pad;
    for (j = 0; j < VOICES; j++) {
        pad = *(const unsigned char *)v[V_OBJ + j];
        if (pad < PADS && sc.f.role[pad] == ROLE_KEY && v[V_LEVEL + j]) key[nk++] = j;
    }
    for (i = 0; i < n; i++) {
        for (l = r = 0, k = 0; k < nk; k++) {
            j = key[k];
            pl = (const short *)v[V_LEFT + j];
            pr = (const short *)v[V_RIGHT + j];
            l += (int)(pl[i] * (int)v[V_LEVEL + j] * (int)v[V_GAIN + j]) >> 17;
            r += (int)(pr[i] * (int)v[V_LEVEL + j] * (int)v[V_GAIN + j]) >> 17;
        }
        a = (unsigned)(l < 0 ? -l : l);
        if (a > peak) peak = a;
        a = (unsigned)(r < 0 ? -r : r);
        if (a > peak) peak = a;
    }
    g = duck_block(&sc.d, peak);
    if (g == DUCK_ONE) { SC_HOOK->next(voices, n); return; }
    for (j = 0; j < VOICES; j++) {
        pad = *(const unsigned char *)v[V_OBJ + j];
        keep[j] = v[V_LEVEL + j];
        if (pad >= PADS || sc.f.role[pad] == ROLE_TARGET) v[V_LEVEL + j] = duck_level(keep[j], g);
    }
    SC_HOOK->next(voices, n);
    for (j = 0; j < VOICES; j++) v[V_LEVEL + j] = keep[j];
}
__asm__(
    "    .text\n"
    "    .align 2\n"
    "sc_stub:\n"
    "    sts.l   mach,@-r15\n"
    "    sts.l   macl,@-r15\n"
    "    sts.l   pr,@-r15\n"
    "    mov.l   1f,r0\n"
    "    jsr     @r0\n"
    "    nop\n"
    "    lds.l   @r15+,pr\n"
    "    lds.l   @r15+,macl\n"
    "    rts\n"
    "    lds.l   @r15+,mach\n"
    "    .align 2\n"
    "1:  .long   sc_mix\n");

/* The settings as the hook runs them, and the hook in or out of the chain. */
static void sc_apply(void) {
    int p, n = 0;
    duck_config(&sc.d, &sc.f.set);
    if (sc.f.on)
        for (p = 0; p < PADS; p++) n += sc.f.role[p] == ROLE_KEY;
    if (n && !sc.keys) { sc.d.red = 0; mix_link(SC_HOOK); }
    else if (!n && sc.keys) mix_unlink(SC_HOOK);
    sc.keys = n;
}

/* ------------------------------------------------------------------ the settings file (background task) */

static void sc_defaults(void) {
    unsigned char *w = (unsigned char *)&sc.f;
    unsigned i;
    for (i = 0; i < sizeof sc.f; i++) w[i] = 0;
    sc.f.magic = SC_MAGIC;
    sc.f.set.thr = 128;          /* -32 dB */
    sc.f.set.ratio = 100;        /* the MKII manual's suggestion */
    sc.f.set.rel = 128;          /* 160 ms */
}

static void sc_load(void) {
    int n = 0, fd, p;
    R_LOCK(14);
    fd = R_OPEN(sc_path, 1);
    if (fd >= 0) { n = R_READ(fd, &sc.f, sizeof sc.f); R_CLOSE(fd); }
    R_UNLOCK(14);
    if (n != (int)sizeof sc.f || sc.f.magic != SC_MAGIC || sc.f.on > 1 || sc.f.set.gain > 60) sc_defaults();
    for (p = 0; p < PADS; p++)
        if (sc.f.role[p] > ROLE_KEEP) sc.f.role[p] = ROLE_TARGET;
    sc.loaded = 1;
    sc_apply();
}

static void sc_tick(int ms) {
    int fd;
    if (!sc.dirty) return;
    sc.dirty += ms;
    if (sc.dirty <= SC_QUIET || !R_CARDOK()) return;
    sc.dirty = 0;                /* a change made while writing is written next time */
    R_LOCK(14);
    fd = R_CREATE(sc_path);
    if (fd >= 0) { R_WRITE(fd, &sc.f, sizeof sc.f); R_CLOSE(fd); }
    R_UNLOCK(14);
}

/* ------------------------------------------------------------------ the page (UI task) */

static void sc_changed(void) {
    sc.dirty = 1;
    sc.leds = 1;
    sc_apply();
}

/* n (0..255) on the display, right-aligned; with tenths (0.0 .. 6.0) when dot. */
static void sc_value(int n, int dot) {
    char *t = sc.txt;
    int h = 0, d = 0;
    while (n >= 100) { n -= 100; h++; }
    while (n >= 10) { n -= 10; d++; }
    if (dot) { t[0] = ' '; t[1] = (char)('0' + d); t[2] = '.'; t[3] = (char)('0' + n); t[4] = 0; }
    else {
        t[0] = h ? (char)('0' + h) : ' ';
        t[1] = h || d ? (char)('0' + d) : ' ';
        t[2] = (char)('0' + n); t[3] = 0;
    }
    sc.show = SC_SHOW;
}

static void sc_leds(void) {
    int i, r;
    sc.leds = 0;
    for (i = 0; i < 12; i++) {
        r = sc.f.role[sc.bank * 12 + i];
        R_LED(LED_PAD + i, r == ROLE_KEY ? 1 : r == ROLE_KEEP ? 2 : 0);
    }
    for (i = 0; i < 5; i++) R_LED(LED_BANK + i, sc.bank == i ? 1 : sc.bank == i + 5 ? 2 : 0);
    R_LED(LED_REC, sc.f.on);
}

static int sc_request(void *q, int kind, int pad, int vel) {
    if (kind == K_PANEL) return 0;
    return sc.req(q, kind, pad, vel);
}

static void sc_open(void) {
    sc.req = *REQ_PTR;
    *REQ_PTR = sc_request;
    sc.bank = R_PGET(P_BANK, 0);
    sc.show = 0;
    sc.leds = 1;
}

/* Leaves the page: the pads play again. */
static void sc_leave(void) {
    int i;
    for (i = 0; i < 12; i++) R_LED(LED_PAD + i, 0);
    R_LED(LED_REC, 0);
    R_LED(LED_SUBPAD, 0);
    *REQ_PTR = sc.req;
}

static int sc_event(void *page, struct event *e) {
    int id = e->id, v = e->val, p;
    (void)page;
    if (e->type == 1) {
        if (v < 0) v = 0;
        if (id == KNOB_CTRL1) { sc.f.set.thr = (unsigned char)(v * 2 + (v >> 6)); sc_value(sc.f.set.thr, 0); }
        else if (id == KNOB_CTRL2) { sc.f.set.ratio = (unsigned char)(v * 2 + (v >> 6)); sc_value(sc.f.set.ratio, 0); }
        else if (id == KNOB_CTRL3 && R_HELD(BTN_SHIFT)) { sc.f.set.gain = (unsigned char)((v * 61) >> 7); sc_value(sc.f.set.gain, 1); }
        else if (id == KNOB_CTRL3) { sc.f.set.rel = (unsigned char)(v * 2 + (v >> 6)); sc_value(sc.f.set.rel, 0); }
        else return 0;
        sc_changed();
        return 0;
    }
    if (!v) return 0;
    if (id == BTN_CANCEL) { sc_leave(); R_SETPAGE(0, 1); return -1; }
    if (id == BTN_REC) { sc.f.on ^= 1; sc.show = 0; sc_changed(); return 0; }
    if (id >= BTN_BANK && id < BTN_BANK + 5) {
        id -= BTN_BANK;
        sc.bank = sc.bank == id ? id + 5 : id;
        sc.leds = 1;
        return 0;
    }
    if (id >= 1 && id <= 12) {
        p = sc.bank * 12 + id - 1;
        sc.f.role[p] = (unsigned char)(sc.f.role[p] == ROLE_KEEP ? ROLE_TARGET : sc.f.role[p] + 1);
        sc_changed();
    }
    return 0;
}

static int sc_refresh(void *page) {
    int db;
    (void)page;
    if (sc.leds) sc_leds();
    R_LED(LED_SUBPAD, 1);        /* every time: the Play page's own refresh lights it too */
    if (sc.show) { sc.show--; R_SHOWS(sc.txt, 1); return 0; }
    db = sc.keys ? duck_db(&sc.d) : 0;
    if (db > 99) db = 99;
    if (db) {
        sc_value(db, 0);
        sc.show = 0;
        if (sc.txt[0] == ' ' && sc.txt[1] == ' ') sc.txt[1] = '-';
        else sc.txt[0] = '-';
        R_SHOWS(sc.txt, 1);
    } else R_SHOWS(sc.f.on ? t_scon : t_scoff, 1);
    return 0;
}

/* ------------------------------------------------------------------ the extension's entry points */

/* The sidechain page is the one open. Step entry (step.c) can open over either page, from pattern mode or the
   browser: it goes first, takes SUB PAD for itself, and leaves the page used last as it was. */
static int x_sc(void) { return x_page && !st.on; }

static void x_open(void) {
    if (!sc.loaded) sc_load();
    if (x_page && !st.pend) sc_open();
    else b_open();
}

static int x_event(void *page, struct event *e) {
    if (e->type == 0 && e->id == BTN_SUBPAD && !st.on) {
        if (!e->val) return 0;
        if (x_page) { sc_leave(); x_page = 0; b_open(); }
        else if (!b.busy && !b.want && !b.step && !b.level) { b_leave(); x_page = 1; sc_open(); }
        return 0;
    }
    return x_sc() ? sc_event(page, e) : b_event(page, e);
}

static int x_refresh(void *page) {
    return x_sc() ? sc_refresh(page) : b_refresh(page);
}

static void x_tick(int ms) {
    b_tick(ms);
    sc_tick(ms);
}
