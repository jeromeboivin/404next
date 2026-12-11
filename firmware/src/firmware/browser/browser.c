/* SP-404SX Plus: the sample browser, loaded from the card by the loader (../ext.c) the first time FUNC + SUB PAD
   is pressed on the Play page. See docs/plans/sample-browser-milestone.md and CONTEXT.md.

   B2, read-only: the library's folders, then a folder's WAV and AIFF files, 12 to a page on the pads, in the
   stock import's order. The bank buttons choose one of ten pages (a lit bank pressed again: its second page, the
   bank LED blinking); CTRL 1 chooses the page group of 120 (G 1 .. G99 on the display for a second). A pad
   scrolls its item's name once and blinks; a folder's pad pressed again opens the folder. CANCEL goes back to the
   folders, and from the folders closes the browser. The display shows the page (F 1 .. F10 for folders, P 1 ..
   P10 for files), or ENP for an empty list; a card without /LIBRARY gets an empty one.

   Tasks: event and refresh run in the UI task, open and tick in the background task that may use the card.
   Listing happens in the tick, with `busy` set so the UI task leaves the list alone meanwhile; LEDs are set from
   the refresh only. Names live in one block from Roland's malloc, taken on open and given back on close. */
#include "../ext.h"

typedef signed char s8;
struct event { int type; unsigned char id; s8 val; };

#define R_SHOWS   ((void (*)(const char *s, int f))0x0C0CFF84)        /* display text                     */
#define R_SETPAGE ((void (*)(void *mgr, int slot))0x0C0BE884)          /* show page `slot` (1 = play page) */
#define R_LED     ((void (*)(int led, int v))0x0C0AD8F4)               /* LED: 0 off, 1 on, 2 blink        */
#define R_LOCK    ((void (*)(int n))0x0C0EE838)                        /* card lock 14                     */
#define R_UNLOCK  ((void (*)(int n))0x0C0EE844)
#define R_OPEN    ((int (*)(const char *path, int mode))0x0C0D2940)    /* files and folders; 1 = read      */
#define R_READ    ((int (*)(int fd, void *buf, int n))0x0C0D2A80)      /* a folder: one entry per call     */
#define R_CLOSE   ((void (*)(int fd))0x0C0D2B8C)
#define R_MKDIR   ((int (*)(const char *path))0x0C0D28A8)
#define R_MALLOC  ((void *(*)(unsigned n))0x0C0EFF70)
#define R_FREE    ((void (*)(void *p))0x0C0F0010)

/* Roland's note handler calls the play request through this word (the fork points it at its req_stub). While
   the browser is open it points at b_request, so the pads choose items instead of playing. */
typedef int (*reqfn)(void *q, int kind, int pad, int vel);
#define REQ_PTR   ((reqfn volatile *)0x0C08948C)
#define K_PANEL    6             /* a play request from a pad on the panel */

#define BTN_CANCEL 34
#define BTN_BANK   15            /* BANK A/F .. BANK E/J: 15..19, their LEDs 0..4 */
#define LED_BANK   0
#define LED_PAD    49            /* pads 1..12: LEDs 49..60 */
#define KNOB_CTRL1 0
#define GROUP      120           /* items in a page group: ten pages of 12 */
#define MAXGROUPS  99            /* G99: the display's limit */
#define POOL_MAX   0x40000u      /* the name block asked of malloc, halved until it is given */
#define POOL_MIN   0x4000u
#define ENTRY      520           /* a folder entry: attributes, size, then the name */
#define ATTR_DIR   0x10

static const char t_library[] = "/LIBRARY";
static const char t_enp[] = "ENP";

static struct {
    reqfn req;                   /* the play request in REQ_PTR before opening */
    char *pool;                  /* malloc'd: names from the bottom, item pointers from the top */
    unsigned size;
    char **item;                 /* the list, sorted */
    int n, groups;
    volatile int busy, want;     /* want: 1 = list the folders, 2 = list the files of folder `back` */
    int level;                   /* 0 = folders, 1 = files */
    int group, page, sel;        /* sel: the pressed item, -1 none */
    int back;                    /* the folder last opened, -1 none */
    int show;                    /* refreshes left showing the group */
    int leds;                    /* the LEDs need setting */
    const char *name; int nlen, npos, ntick;   /* the name scrolling, 0 none */
    char txt[4];
    char path[ENTRY];
    unsigned char entry[ENTRY] __attribute__((aligned(4)));
} b;

/* The stock import's order (1.07's table): space, digits, letters with each capital just before its lowercase, then
   punctuation in ASCII order; anything else after. The end of a name sorts first. */
static int rank(unsigned char c) {
    if (!c) return -1;
    if (c == ' ') return 0;
    if (c >= '0' && c <= '9') return 1 + c - '0';
    if (c >= 'A' && c <= 'Z') return 11 + 2 * (c - 'A');
    if (c >= 'a' && c <= 'z') return 12 + 2 * (c - 'a');
    if (c > ' ' && c < 127 && c != '`') return 63 + c;
    return 255;
}
static int cmp(const char *x, const char *y) {
    int a, d;
    for (;; x++, y++) {
        a = rank((unsigned char)*x);
        d = a - rank((unsigned char)*y);
        if (d || a < 0) return d;
    }
}
static void sort(char **v, int n) {          /* Shell sort: small code, fast enough for thousands */
    int gap, i, j;
    char *t;
    for (gap = n >> 1; gap > 0; gap >>= 1)
        for (i = gap; i < n; i++)
            for (j = i - gap; j >= 0 && cmp(v[j], v[j + gap]) > 0; j -= gap) {
                t = v[j]; v[j] = v[j + gap]; v[j + gap] = t;
            }
}

static int lower(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }
/* A WAV or AIFF file by its extension, as the stock import takes them. */
static int audio(const char *s) {
    const char *dot = 0;
    for (; *s; s++) if (*s == '.') dot = s;
    if (!dot) return 0;
    if (lower(dot[1]) == 'w' && lower(dot[2]) == 'a' && lower(dot[3]) == 'v' && !dot[4]) return 1;
    return lower(dot[1]) == 'a' && lower(dot[2]) == 'i' && lower(dot[3]) == 'f' &&
           (!dot[4] || (lower(dot[4]) == 'f' && !dot[5]));
}

/* Lists folder `dir`: its folders, or its WAV and AIFF files, without hidden names (".", "..", "._x"). Up to
   MAXGROUPS groups, as many as the block holds. Card access: the background task only. -1 if it can't be opened. */
static int list(const char *dir, int files) {
    char **top = (char **)(b.pool + b.size), *names = b.pool, *name = (char *)b.entry + 8, *s;
    int fd, len, isdir;
    b.n = 0;
    R_LOCK(14);
    fd = R_OPEN(dir, 1);
    if (fd >= 0) {
        while (R_READ(fd, b.entry, ENTRY) >= 0) {
            isdir = (*(unsigned *)b.entry & ATTR_DIR) != 0;
            if (name[0] == '.' || (files ? isdir || !audio(name) : !isdir)) continue;
            for (len = 1, s = name; *s; s++) len++;
            if (b.n == MAXGROUPS * GROUP || names + len > (char *)(top - 1)) break;
            *--top = names;
            for (s = name; (*names++ = *s++) != 0;) ;
            b.n++;
        }
        R_CLOSE(fd);
    }
    R_UNLOCK(14);
    b.item = top;
    sort(top, b.n);
    for (b.groups = 1, len = GROUP; len < b.n; len += GROUP) b.groups++;
    return fd < 0 ? -1 : 0;
}

/* Display text: letter c, then n (1..99) in two places ("F 1", "P10", "G99"). */
static const char *num(int c, int n) {
    int d = 0;
    while (n >= 10) { n -= 10; d++; }
    b.txt[0] = (char)c; b.txt[1] = d ? (char)('0' + d) : ' '; b.txt[2] = (char)('0' + n); b.txt[3] = 0;
    return b.txt;
}

/* What a name's character shows: letters as capitals (1.07's font approximates them), digits, space and '-';
   anything else as a space. */
static char shown(int c) {
    if (c >= 'a' && c <= 'z') return (char)(c - 32);
    if ((c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '-') return (char)c;
    return ' ';
}

static void select(int idx) {
    const char *s = b.item[idx];
    int len = 0, i;
    for (i = 0; s[i]; i++) if (s[i] == '.' && b.level) len = i;   /* a file's name without its extension */
    b.sel = idx;
    b.name = s; b.nlen = len ? len : i; b.npos = 0; b.ntick = b.nlen > 3 ? 6 : 10;
    b.leds = 1;
}

static void unselect(void) { b.sel = -1; b.name = 0; b.leds = 1; }

static void set_leds(void) {
    int i, idx = b.group * GROUP + b.page * 12;
    b.leds = 0;
    for (i = 0; i < 12; i++, idx++) R_LED(LED_PAD + i, b.busy || idx >= b.n ? 0 : idx == b.sel ? 2 : 1);
    for (i = 0; i < 5; i++) R_LED(LED_BANK + i, b.page == i ? 1 : b.page == i + 5 ? 2 : 0);
}

/* Play requests while open: panel pads only choose items; MIDI notes still play. Called by Roland's note handler,
   in place of the fork's req_stub, which it hands everything else to. */
static int b_request(void *q, int kind, int pad, int vel) {
    if (kind == K_PANEL) return 0;
    return b.req(q, kind, pad, vel);
}

static void b_open(void) {
    unsigned size = POOL_MAX;
    b.req = *REQ_PTR;
    *REQ_PTR = b_request;
    b.busy = 1;
    b.n = 0; b.level = 0; b.group = 0; b.page = 0; b.back = -1; b.show = 0; b.want = 0;
    unselect();
    while (!(b.pool = R_MALLOC(size)) && size > POOL_MIN) size >>= 1;
    b.size = b.pool ? size : 0;
    b.want = 1;
    b.busy = 0;
}

static void b_close(void) {
    int i;
    for (i = 0; i < 12; i++) R_LED(LED_PAD + i, 0);
    *REQ_PTR = b.req;
    if (b.pool) R_FREE(b.pool);
    b.pool = 0; b.n = 0;
    R_SETPAGE(0, 1);
}

static int b_event(void *page, struct event *e) {
    int id = e->id, idx, g;
    (void)page;
    if (b.busy || b.want) return 0;                      /* listing: everything waits */
    if (e->type == 1) {
        if (id == KNOB_CTRL1) {
            g = (e->val * b.groups) >> 7;
            if (g >= b.groups) g = b.groups - 1;
            if (g != b.group) { b.group = g; b.page = 0; b.show = 10; unselect(); }
        }
        return 0;
    }
    if (!e->val) return 0;
    if (id == BTN_CANCEL) {
        if (b.level) { b.want = 1; return 0; }
        b_close();
        return -1;
    }
    if (id >= BTN_BANK && id < BTN_BANK + 5) {
        id -= BTN_BANK;
        b.page = b.page == id ? id + 5 : id;
        unselect();
        return 0;
    }
    if (id >= 1 && id <= 12) {
        idx = b.group * GROUP + b.page * 12 + id - 1;
        if (idx >= b.n) return 0;
        if (!b.level && idx == b.sel) { b.back = idx; b.want = 2; return 0; }
        select(idx);
    }
    return 0;
}

/* Every 100 ms on the Play page while open. A name shows its start for 600 ms, scrolls one character every
   200 ms, and its end stays 600 ms; a name of three characters or fewer stays a second. */
static int b_refresh(void *page) {
    char w[4];
    int i;
    (void)page;
    if (b.busy || b.want) return 0;
    if (b.leds) set_leds();
    if (b.name) {
        for (i = 0; i < 3; i++) w[i] = b.npos + i < b.nlen ? shown(b.name[b.npos + i]) : ' ';
        w[3] = 0;
        R_SHOWS(w, 1);
        if (--b.ntick <= 0) {
            if (b.npos + 3 < b.nlen) { b.npos++; b.ntick = b.npos + 3 < b.nlen ? 2 : 6; }
            else b.name = 0;
        }
    } else if (b.show) {
        b.show--;
        R_SHOWS(num('G', b.group + 1), 1);
    } else if (!b.n) R_SHOWS(t_enp, 1);
    else R_SHOWS(num(b.level ? 'P' : 'F', b.page + 1), 1);
    return 0;
}

static void b_tick(int ms) {
    int w = b.want, back = b.back, i;
    char *d, *s;
    (void)ms;
    if (!w) return;
    b.busy = 1;
    b.want = 0;
    unselect();
    b.show = 0;
    if (!b.pool) b.n = 0;
    else if (w == 2) {
        for (d = b.path, s = (char *)t_library; (*d = *s++) != 0; d++) ;
        *d++ = '/';
        for (s = b.item[back], i = 0; i < ENTRY - 12 && (*d++ = *s++) != 0; i++) ;
        *d = 0;
        b.level = 1; b.group = 0; b.page = 0;
        list(b.path, 1);
    } else {
        b.level = 0;
        if (list(t_library, 0) < 0) {
            R_LOCK(14);
            R_MKDIR(t_library);
            R_UNLOCK(14);
        }
        b.group = 0; b.page = 0;
        if (back >= 0 && back < b.n) {
            for (i = back; i >= GROUP; i -= GROUP) b.group++;
            for (; i >= 12; i -= 12) b.page++;
        }
    }
    b.leds = 1;
    b.busy = 0;
}

/* size and sum are filled in by src/tools/build.py */
__attribute__((section(".ext.header"), used)) const struct ext_hdr ext_header = {
    EXT_MAGIC, 0, 0, b_open, b_event, b_refresh, b_tick,
};
