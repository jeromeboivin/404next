/* 404Next: the host: loads the plugins from the card, keeps track of whose page is on, and gives them what they
   share (../plugin.h). Included by browser.c: the browser is page 0, always there.

   The plugins load when the extension opens for the first time after power-on, or at a Backup Save or Load, and stay. From then on the host's
   entry stands in front of the fork's 100 ms tick, so a plugin gets its tick with its page off too: the sidechain and
   the drums work, and save, while 1.07's own pages are on. A file that is missing, for another version or damaged is
   left out, and its page can't be chosen.

   The menu. FUNC + SUB PAD opens it, on the feature used last (on step entry from pattern mode). CTRL 1 chooses among
   the features whose files are there (LIB the sample browser, STP step entry, SDC the sidechain, DRU the drums, RND the
   pattern render, CUT the loop trim), REC
   (blinking) enters the one shown, and CANCEL closes, back to the mode it was opened from. A feature's CANCEL steps
   back through its own screens, and from the first one returns here, as FUNC + SUB PAD does from any of them.

   In pattern mode the menu opens once the extension has been open since power-on: m_ptnev then stands in the pattern
   page's event slot (the update file has no room to do it earlier). It goes to the Play page and hands the press to
   the loader there. Not while a resample uses that page. */
#include "mixchain.h"

static const char p_sidechain[] = "/404NEXT/SIDECHN.PLG";
static const char p_steps[] = "/404NEXT/STEPS.PLG";
static const char p_drums[] = "/404NEXT/DRUMS.PLG";
static const char p_render[] = "/404NEXT/RENDER.PLG";
static const char p_generate[] = "/404NEXT/GENERATE.PLG";
static const char p_convert[] = "/404NEXT/CONVERT.PLG";
static const char p_trim[] = "/404NEXT/TRIM.PLG";

/* The slots, by page: PLUGINS in src/tools/build.py. */
static const struct { const char *path; unsigned base, len; } slots[PG_N] = {
    { 0, 0, 0 },
    { p_sidechain, 0x0CE38C54u, 0x1000 },
    { p_steps,     0x0CE39C54u, 0x4000 },
    { p_drums,     0x0CE3DC54u, 0x1bc00 },
    { p_render,    0x0CE59854u, 0x2400 },
    { p_generate,  0x0CE5BC54u, 0x6000 },
    { p_convert,   0x0CE61C54u, 0x2000 },
    { p_trim,      0x0CE63C54u, 0x4000 },
};
#define PLG(p) ((struct plg_hdr *)slots[p].base)
#define SAMPLER (*(volatile const int *)0x0CC1CB8C)     /* 1.07's sampler: 0 idle, 1 armed, 3 recording */

/* 1.07's timer task keeps the tick's address (the fork's tick_stub, ../stubs.S) in a register from power-on, but the
   stub loads the C function it calls each time, from the fourth of the words after its code. The third is 1.07's own
   tick: that is how the place is recognized. */
#define TICK_PTR  ((const unsigned *)0x0C0EF4E8)
#define TICK_LITS ((volatile unsigned *)((*TICK_PTR + 0x22 + 3) & ~3u))
#define ROM_TICK  0x0C08A700u
typedef int (*tickfn)(int ret, int ms);

#define PG_MENU    PG_N          /* the host's own page */
#define PAGES      ((void * volatile *)0x0CDAF84C)     /* 1.07's page registry */
#define PTN_EVENT  ((evfn volatile *)0x0C12EFFC)       /* the pattern page's event slot */
#define SLOT_PTN   18

/* The menu's entries, in CTRL 1's order, and what each shows (by page). The generator and the conversion aren't: the drums
   open them. */
#define M_N 6
static const unsigned char m_order[M_N] = { PG_BROWSER, PG_STEPS, PG_SIDECHAIN, PG_DRUMS, PG_RENDER, PG_TRIM };
static const char m_name[PG_N][4] = { "LIB", "SDC", "STP", "DRU", "RND", "", "", "CUT" };

static struct {
    int up;                      /* the plugins were loaded */
    unsigned has;                /* a bit for each page there */
    int page, sel;               /* the page on; the menu's choice */
    int asked, ptn;              /* opening from pattern mode; opened from there, so closing goes back */
    int leds;                    /* the menu's LEDs need setting */
    evfn ptnev;                  /* the pattern page's own event */
    tickfn tick;
} hs = { .has = 1u << PG_BROWSER };

/* ------------------------------------------------------------------ 1.07's import job */

/* The jobs, WAV (34) and AIFF (35): the source folder prefix each puts before the name in parameter 46, and the
   literal word holding the delete call each uses (for its temporary file and, last, the source). The job builds the
   source path in a 128-byte buffer. While it runs, the prefix is blanked, so the name we give it is the whole path,
   and the delete call is ours, which can leave the source alone. Its reply comes to the Play page's message slot. */
#define CMD_WAV   34
#define CMD_AIFF  35
#define PREFIX_WAV  ((char *)0x0C0F5780)
#define PREFIX_AIFF ((char *)0x0C0F5794)
#define DEL_WAV   ((void * volatile *)0x0C088424)
#define DEL_AIFF  ((void * volatile *)0x0C0886B8)
#define SRC_MAX   128
#define T_FILE    6              /* the file task, in a message */
#define T_AUDIO   1              /* told first, as the import does */
#define P_NAME    46
#define P_PAD     61
#define R_INPUTS_OFF ((void (*)(void))0x0C0EF4AC)                      /* the import's calls around a load */
#define R_INPUTS_ON  ((void (*)(void))0x0C0EF4BC)

typedef void (*msgfn)(void *page, unsigned char *m);
#define MSG_SLOT  ((msgfn volatile *)0x0C12E068)       /* the Play page's vtable word */

static struct {
    volatile int busy;
    int result, keep;
    msgfn msg;                   /* the Play page's message handler */
    char *prefix; void * volatile *del; char saved; void *del0;
    char src[SRC_MAX];
} im;

static int lower(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }
/* A WAV (1) or AIFF (2) file by its extension, as the stock import takes them; 0 neither. */
static int audio(const char *s) {
    const char *dot = 0;
    for (; *s; s++) if (*s == '.') dot = s;
    if (!dot) return 0;
    if (lower(dot[1]) == 'w' && lower(dot[2]) == 'a' && lower(dot[3]) == 'v' && !dot[4]) return 1;
    return lower(dot[1]) == 'a' && lower(dot[2]) == 'i' && lower(dot[3]) == 'f' &&
           (!dot[4] || (lower(dot[4]) == 'f' && !dot[5])) ? 2 : 0;
}

/* The job's delete call: everything but the source, unless that goes too. Runs in the file task. */
static int im_delete(const char *path) {
    const char *a = path, *c = im.src;
    while (*a && *a == *c) a++, c++;
    if (*a == *c && im.keep) return 0;
    return R_DELETE(path);
}

/* The job's reply: byte 2 is 1 when it worked, 2 or 4 when not, with the reason in byte 4. UI task. */
static void im_msg(void *page, unsigned char *m) {
    if (m[0] != 0xA4 || (m[3] != CMD_WAV && m[3] != CMD_AIFF) || (m[2] != 1 && m[2] != 2 && m[2] != 4)) {
        im.msg(page, m);
        return;
    }
    *im.prefix = im.saved;
    *im.del = im.del0;
    *MSG_SLOT = im.msg;
    R_DOTS_OFF();
    R_INPUTS_ON();
    im.result = m[2] == 1 ? 0 : m[4] ? m[4] : 1;
    im.busy = 0;
}

/* Queues the job, as the import page does. From then on 1.07's timer task leaves the ticks out, but still has the audio task
   see whether a block of sound came since the last time, and restart the streams if none did (h_tick, below). A tick that took
   long, as a render's does, leaves the next one due at once: it is let through first, or the two looks would have no block
   between them, and a pad that plays would have a hole. */
#define OVERDUE 20               /* ms: two ticks with nothing to do, and their waits */
static int h_import(const char *path, int pad, int keep) {
    int i, kind = audio(path);
    if (im.busy || !kind) return -1;
    for (i = 0; path[i]; i++) { if (i == SRC_MAX - 1) return -1; im.src[i] = path[i]; }
    im.src[i] = 0;
    im.keep = keep;
    im.prefix = kind == 1 ? PREFIX_WAV : PREFIX_AIFF;
    im.del = kind == 1 ? DEL_WAV : DEL_AIFF;
    im.saved = *im.prefix; im.del0 = *im.del;
    *im.prefix = 0;
    *im.del = (void *)im_delete;
    im.msg = *MSG_SLOT;
    *MSG_SLOT = im_msg;
    im.busy = 1;
    R_DELAY(OVERDUE);
    R_INPUTS_OFF();
    R_DOTS_ON();
    R_POSTING(1);
    R_POST(0, T_AUDIO, 0, 0, 0);
    R_PSET(P_NAME, (int)im.src, -1);
    R_PSET(P_PAD, pad, -1);
    R_POST(kind == 1 ? CMD_WAV : CMD_AIFF, T_FILE, 0, 0, 0);
    R_POSTING(0);
    return 0;
}
static int h_importing(void) { return im.busy ? 1 : im.result ? im.result : 0; }

/* ------------------------------------------------------------------ pages */

static void b_open(void);

static int h_has(int p) { return hs.has >> p & 1; }
static void h_go(int p) {
    hs.page = p;
    hs.sel = m_name[p][0] ? p : PG_DRUMS;
    if (p) PLG(p)->open(); else b_open();
}
static const struct plg_hdr *h_plugin(int p) { return h_has(p) ? PLG(p) : 0; }
static void h_menu(void) { hs.page = PG_MENU; hs.leds = 1; }

static const struct host host = { h_menu, mix_link, mix_unlink, h_import, h_importing, h_plugin, h_go };

/* ------------------------------------------------------------------ the menu */

/* CTRL 1's travel, shared out among the features there. */
static void m_choose(int v) {
    int i, n = 0, k;
    for (i = 0; i < M_N; i++) n += h_has(m_order[i]);
    k = v > 0 ? (v * n) >> 7 : 0;
    if (k >= n) k = n - 1;
    for (i = 0; i < M_N; i++)
        if (h_has(m_order[i]) && !k--) { hs.sel = m_order[i]; return; }
}

static int m_event(struct event *e) {
    if (e->type == 1) {
        if (e->id == KNOB_CTRL1) m_choose(e->val);
        return 0;
    }
    if (!e->val) return 0;
    if (e->id == BTN_REC) { R_LED(LED_REC, 0); h_go(hs.sel); }
    else if (e->id == BTN_CANCEL) {
        R_LED(LED_REC, 0);
        R_SETPAGE(0, hs.ptn ? SLOT_PTN : 1);
        return -1;
    }
    return 0;
}

static int m_refresh(void) {
    int i;
    if (hs.leds) {               /* once: a blink set again starts over */
        hs.leds = 0;
        for (i = 0; i < 12; i++) R_LED(LED_PAD + i, 0);
        for (i = 0; i < 5; i++) R_LED(LED_BANK + i, 0);
        R_LED(LED_SUBPAD, 0);
        R_LED(LED_REC, 2);
    }
    R_SHOWS(m_name[hs.sel], 1);
    return 0;
}

/* FUNC + SUB PAD in pattern mode: on to the Play page, where the loader takes the same press and opens the menu. Not on
   the pattern page of a resample (the sampler armed or recording): the Play page would leave it running there. */
static int m_ptnev(void *page, struct event *e) {
    if (e->type == 0 && e->id == BTN_SUBPAD && e->val && R_HELD(BTN_FUNC) && !SAMPLER) {
        hs.asked = 1;
        R_SETPAGE(0, 1);
        return (*PLAY_EVENT)(PAGES[1], e);
    }
    return hs.ptnev(page, e);
}

/* The fork's tick, then the plugins'. After it, 1.07's timer task has the audio task see whether blocks of sound came since the
   last time, and restart the streams if none did: a hole of up to a block. A tick that took longer than 100 ms, as the
   generator's do, is followed by the next one at once, with no block between the two. So each leaves time for some. */
#define BREATH 3                 /* ms: four blocks */
static int h_tick(int ret, int ms) {
    int r = hs.tick(ret, ms), p;
    mix_keep();
    for (p = 1; p < PG_N; p++) if (h_has(p)) PLG(p)->tick(ms);
    R_DELAY(BREATH);
    return r;
}

/* 1.07's heap starts here (build.py raises it over the extension RAM): a slot past it isn't ours. */
#define HEAP_LO (*(const volatile unsigned *)0x0C138F50)

static void h_load(int p) {
    struct plg_hdr *h = PLG(p);
    unsigned *w = (unsigned *)h, sum = 0;
    int fd, n = 0, i;
    if (slots[p].base + slots[p].len > HEAP_LO) return;
    R_LOCK(14);
    fd = R_OPEN(slots[p].path, 1);
    if (fd >= 0) { n = R_READ(fd, h, (int)slots[p].len); R_CLOSE(fd); }
    R_UNLOCK(14);
    if (n < (int)sizeof *h || h->magic != PLG_MAGIC || h->base != slots[p].base || h->size != (unsigned)n ||
        h->end < h->base + h->size || h->end > h->base + slots[p].len) return;
    for (i = 0; i < n >> 2; i++) sum += w[i];
    if (sum - h->sum != h->sum) return;                     /* the sum counted its own word as 0 */
    for (i = n >> 2; &w[i] < (unsigned *)h->end; i++) w[i] = 0;
    R_OPURGE(h->base, h->end - h->base);                    /* the code out to where the instruction cache reads */
    if (!h->init(&host)) hs.has |= 1u << p;
}

/* ------------------------------------------------------------------ backups */

/* 1.07's Backup Save lists the files of SMPL and PTN whose names its filter passes, adds up their sizes, compares that
   with the card's free space, and packs each file with its path. Backup Load deletes both folders and writes each file
   back to its path (docs/DEV_NOTES.md, "Backups"; the fork's settings files go in through the same filter). Ours:
   - The sidechain's file is in SMPL: k_name has the filter pass it. A Load deletes it, so a backup without it gives the
     defaults.
   - The drums' and their bass's are in /404NEXT, which a Load leaves alone: a backup without them leaves both as they
     are. k_free, in place of Save's call for the free space, adds them to the list. At the end of it, though 1.07 sorted the list by path:
     a Load gives up at a file it can't create, and on a card without /404NEXT all the others are back by then. */
#define BK_SAVE    0x0C08135Cu   /* 1.07's Backup Save */
#define BK_NAME    ((void * volatile *)0x0C081138)     /* the filter's strcmp (EXTRAfirmware's bk_stub is there) */
#define BK_FREE    ((void * volatile *)0x0C081410)     /* Save's call for the free space */
#define R_CARDFREE ((int (*)(unsigned *hi, unsigned *lo))0x0C0D2E44)
#define BK_LIST    ((char (*)[256])0x0C164FD4)         /* the files' paths */
#define BK_MAX     256
#define BK_HEAD    262           /* what each file takes on top of its bytes: path, length, sum */

static const char p_banks[2][20] = { "/404NEXT/DRUMS.BIN", "/404NEXT/BASS.BIN" };
static const char n_sidechain[] = "SIDECHN.BIN";
static int (*k_strcmp)(const char *name, const char *ref);

static __attribute__((used)) int k_name(const char *name, const char *ref) {
    const char *a = name, *c = n_sidechain;
    while (*a && *a == *c) a++, c++;
    return *a == *c ? 0 : k_strcmp(name, ref);
}
ROM_STUB(k_namestub, k_name);

/* Save's words just before the first of the two it gives here: the number of files, their size (high and low word). */
static __attribute__((used)) int k_free(unsigned *hi, unsigned *lo) {
    unsigned *n = hi - 4, *size = hi - 3, st[5];
    const char *s;
    char *d;
    int i;
    for (i = 0; i < 2; i++) {
        s = p_banks[i];
        if (*n >= BK_MAX || R_STAT(s, st) < 0) continue;
        for (d = BK_LIST[(*n)++]; (*d = *s); d++) s++;
        st[1] += BK_HEAD;
        size[1] += st[1];
        size[0] += size[1] < st[1];
    }
    return R_CARDFREE(hi, lo);
}
ROM_STUB(k_freestub, k_free);

/* The plugins and the hooks, once. */
static void h_up(void) {
    int p;
    if (hs.up) return;
    hs.up = 1;
    hs.ptnev = *PTN_EVENT;
    *PTN_EVENT = m_ptnev;
    k_strcmp = (int (*)(const char *, const char *))*BK_NAME;
    *BK_NAME = (void *)k_namestub;
    if (*BK_FREE == (void *)R_CARDFREE) *BK_FREE = (void *)k_freestub;
    if (TICK_LITS[2] == ROM_TICK) {
        for (p = 1; p < PG_N; p++) h_load(p);
        hs.tick = (tickfn)TICK_LITS[3];
        TICK_LITS[3] = (unsigned)h_tick;
    }
}

/* Backup Save or Load: the plugins' changes written first; after a Load, whatever came of it, their files read again. */
static int x_backup(int slot, int cb, int (*job)(int slot, int cb)) {
    int p, r;
    h_up();
    for (p = 1; p < PG_N; p++) if (h_has(p)) PLG(p)->tick(1000);
    r = job(slot, cb);
    if ((unsigned)job != BK_SAVE)
        for (p = 1; p < PG_N; p++) if (h_has(p)) PLG(p)->init(&host);
    return r;
}

/* ------------------------------------------------------------------ the extension's entry points (../ext.h) */

static void x_open(void) {
    h_up();
    hs.ptn = hs.asked;
    hs.asked = 0;
    if (hs.ptn && h_has(PG_STEPS)) hs.sel = PG_STEPS;
    h_menu();
}
static int x_event(void *page, struct event *e) {
    if (hs.page == PG_MENU) return m_event(e);
    return hs.page ? PLG(hs.page)->event(page, e) : b_event(page, e);
}
static int x_refresh(void *page) {
    if (hs.page == PG_MENU) return m_refresh();
    return hs.page ? PLG(hs.page)->refresh(page) : b_refresh(page);
}
static void x_tick(int ms) { if (hs.page == PG_BROWSER) b_tick(ms); }

#ifndef ROBOT                    /* ../robot/robot.c has its own around these */
/* size and sum are filled in by src/tools/build.py */
__attribute__((section(".ext.header"), used)) const struct ext_hdr ext_header = {
    EXT_MAGIC, 0, 0, x_open, x_event, x_refresh, x_tick, x_backup,
};
#endif
