/* 404Next: the sample browser, loaded from the card by the loader (../ext.c) the first time FUNC + SUB PAD
   is pressed on the Play page. See docs/plans/sample-browser-milestone.md and CONTEXT.md. Its file also holds the
   host of the plugins (host.c), which has the extension's entry points.

   B2, read-only: the library's folders, then a folder's WAV and AIFF files, 12 to a page on the pads, in the
   stock import's order. The bank buttons choose one of ten pages (a lit bank pressed again: its second page, the
   bank LED blinking); CTRL 1 chooses the page group of 120 (G 1 .. G99 on the display for a second). A pad
   scrolls its item's name once and blinks; a folder's pad pressed again opens the folder. CANCEL goes back to the
   folders, and from the folders goes back to the menu (host.c), as FUNC + SUB PAD does from anywhere. The
   display shows the page (F 1 .. F10 for folders, P 1 .. P10 for files), or ENP for an empty list; a card
   without /LIBRARY gets an empty one.

   B3, loading, as the stock import does it: a file's pad selects it and REC blinks; REC, then the destination
   bank and pad (the display shows it, A-- .. J12; as when sampling, the free pads blink, then the chosen one is
   lit and REC blinks); REC loads it. A pad that has a
   sample asks once more (rEP, REC blinking) before it is replaced. CANCEL steps back. A protected bank shows Prt.
   The load is Roland's own import job (host.c), queued to Roland's file task as the import page queues it: it converts
   the file, writes the pad and its settings (EXTRAfirmware resets its own settings as after any import).

   B5, preview: a file's pad also plays the file once, dry, as a pad at level 127 would (any WAV or AIFF the browser
   lists: 8, 16, 24 or 32-bit, mono or stereo, any rate, brought to 44.1 kHz by linear interpolation). The same pad
   again, CANCEL or a load stops it; another file's pad plays that file instead. Nothing of a pad is used: the
   background tick reads the file into a ring of frames, and the audio interrupt's mixer pointer (0xFFF80F94)
   points, while a preview plays, at pv_stub, which runs Roland's mixer and then adds the ring's next frames to
   the first stereo bus of the block the mixer just wrote.

   Tasks: event and refresh run in the UI task, open and tick in the background task that may use the card.
   Listing happens in the tick, with `busy` set so the UI task leaves the list alone meanwhile; LEDs are set from
   the refresh only. Names live in one block from Roland's malloc, taken on open and given back on close. */
#include "../ext.h"
#include "../plugin.h"

static int b_event(void *page, struct event *e);
static int b_refresh(void *page);
static void b_tick(int ms);
#include "host.c"

/* Preview: a ring the tick fills and the audio interrupt empties. */
#define RATE      44100
#define RING      16384          /* frames: 370 ms, more than a tick */
#define RAW       8192           /* bytes read from the file at a time */
#define GROUP      120           /* items in a page group: ten pages of 12 */
#define MAXGROUPS  99            /* G99: the display's limit */
#define POOL_MAX   0x40000u      /* the name block asked of malloc, halved until it is given */
#define POOL_MIN   0x4000u
#define ENTRY      520           /* a folder entry: attributes, size, then the name */
#define ATTR_DIR   0x10

#ifndef LIBRARY
#define LIBRARY "/LIBRARY"
#endif
static const char t_library[] = LIBRARY;
static const char t_enp[] = "ENP";
static const char t_rep[] = "REP";
static const char t_prt[] = "PRT";
static const char t_uns[] = "UNS";
static const char t_ful[] = "FUL";
static const char t_ejc[] = "EJC";

static struct {
    reqfn req;                   /* the play request in REQ_PTR before opening */
    char *pool;                  /* malloc'd: names from the bottom, item pointers from the top */
    unsigned size;
    char **item;                 /* the list, sorted */
    int n, groups;
    volatile int busy, want;     /* want: 1 = list the folders, 2 = list the files of folder `back`, 3 = leave */
    int quit;                    /* the preview is closed: the refresh leaves */
    int level;                   /* 0 = folders, 1 = files */
    int group, page, sel;        /* sel: the pressed item, -1 none */
    int back;                    /* the folder last opened, -1 none */
    int show;                    /* refreshes left showing the group */
    int leds;                    /* the LEDs need setting */
    int step;                    /* 0 browsing, 1 choosing the destination, 2 confirming a replacement, 3 loading */
    int dbank, dpad;             /* the destination: bank 0..9, pad 0..11 or -1 */
    const char *note; int nticks;   /* a message shown for a while (Prt, UnS..) */
    char src[SRC_MAX];           /* the file to load */
    const char *name; int nlen, npos, ntick;   /* the name scrolling, 0 none */
    char txt[4];
    char pvpath[SRC_MAX];        /* the file to preview */
    char path[ENTRY];
    unsigned char entry[ENTRY] __attribute__((aligned(4)));
} b;

/* The preview. The UI task asks with `cmd` (1 play pvpath, -1 stop) and silences at once with `on`; the tick opens,
   reads and closes the file and hooks the mixer; the audio interrupt (pv_mix) takes frames from the ring. */
static struct {
    volatile int cmd, on;        /* on: the interrupt plays the ring */
    volatile unsigned rd, wr;    /* ring indexes: the interrupt reads, the tick writes */
    unsigned *ring;              /* malloc'd with raw: frames, left in the high half, at the level a pad plays */
    unsigned char *raw;
    int fd, idx;                 /* the open file (-1 none) and the item it plays (-1 none) */
    int bits, chans, little, sign8;   /* the file's sample format */
    int fb, hi, lo, k;           /* bytes a frame; where a sample's top 16 bits are; bytes a sample */
    unsigned left;               /* bytes of audio still in the file */
    int rlen, rpos;              /* what of raw is read, and used */
    unsigned step, phase;        /* source frames per output frame, Q16 */
    int pl, pr, cl, cr, cur, end;   /* the frames either side of the output (cur: cl/cr is real) */
} pv = { 0, 0, 0, 0, 0, 0, -1, -1 };

/* The audio interrupt's mixer while a preview plays: Roland's mixer, then the ring's next frames added to the first
   bus. pv_stub saves MACH and MACL around it, as Roland's code expects of a call. */
static void say(const char *t);
static struct mixhook pv_link;
__attribute__((used, noinline)) static void pv_mix(void *voices, int n) {
    short *out;
    unsigned r = pv.rd, f;
    int i, v;
    pv_link.next(voices, n);
    if (!pv.on) return;
    out = (short *)(*(volatile unsigned *)(OUT + 4) + ((unsigned)OUT[0] << 10));
    for (i = 0; i < n && r != pv.wr; i++, r = (r + 1) & (RING - 1)) {
        f = pv.ring[r];
        v = out[i] + (short)(f >> 16);
        out[i] = (short)(v > 32767 ? 32767 : v < -32768 ? -32768 : v);
        v = out[i + 32] + (short)f;
        out[i + 32] = (short)(v > 32767 ? 32767 : v < -32768 ? -32768 : v);
    }
    pv.rd = r;
}
ROM_STUB(pv_stub, pv_mix);
static struct mixhook pv_link = { (mixfn)pv_stub, (mixfn)MIXER };

/* The file, read RAW bytes at a time. Card access: the tick only, under lock 14. -1 at its end. */
static int pv_byte(void) {
    if (pv.rpos >= pv.rlen) {
        pv.rlen = R_READ(pv.fd, pv.raw, RAW);
        pv.rpos = 0;
        if (pv.rlen <= 0) { pv.rlen = 0; return -1; }
    }
    return pv.raw[pv.rpos++];
}
static int pv_skip(unsigned n) {
    for (; n; n--) if (pv_byte() < 0) return -1;
    return 0;
}
/* A number of k bytes, big- or little-endian. */
static unsigned pv_num(int k, int little) {
    unsigned v = 0, c;
    int i;
    for (i = 0; i < k; i++) {
        c = (unsigned)pv_byte() & 0xFF;
        v = little ? v | c << (8 * i) : v << 8 | c;
    }
    return v;
}
static int is(unsigned id, const char *t) {
    return id == ((unsigned)(unsigned char)t[0] << 24 | (unsigned)(unsigned char)t[1] << 16 |
                  (unsigned)(unsigned char)t[2] << 8 | (unsigned char)t[3]);
}

/* Reads the header up to the audio: WAV (kind 1) or AIFF (kind 2), PCM, 8 to 32 bits, 1 or 2 channels. The rate
   in Hz, 0 if the file is not one the preview plays. */
static unsigned pv_header(int kind) {
    unsigned id, size, rate = 0, e, m, tag;
    int fmt = 0, wav = kind == 1;
    id = pv_num(4, 0); pv_num(4, wav); tag = pv_num(4, 0);
    if (wav ? !is(id, "RIFF") || !is(tag, "WAVE") : !is(id, "FORM") || (!is(tag, "AIFF") && !is(tag, "AIFC")))
        return 0;
    pv.little = wav; pv.sign8 = !wav;
    for (;;) {
        id = pv_num(4, 0); size = pv_num(4, wav);
        if (pv.rlen == 0) return 0;
        if (wav && is(id, "fmt ") && size >= 16) {
            tag = pv_num(2, 1); pv.chans = (int)pv_num(2, 1); rate = pv_num(4, 1); pv_num(6, 1);
            pv.bits = (int)pv_num(2, 1);
            size -= 16;
            if (tag == 0xFFFE && size >= 10) { pv_num(8, 1); tag = pv_num(2, 1); size -= 10; }
            fmt = tag == 1;
        } else if (!wav && is(id, "COMM") && size >= 18) {
            pv.chans = (int)pv_num(2, 0); pv_num(4, 0); pv.bits = (int)pv_num(2, 0);
            e = pv_num(2, 0) & 0x7FFF; m = pv_num(4, 0); pv_num(4, 0);      /* 80-bit float: the top of it */
            rate = e >= 16383 && e <= 16383 + 31 ? m >> (31 - (e - 16383)) : 0;
            size -= 18;
            fmt = 1;
            if (is(tag, "AIFC")) {
                if (size < 4) return 0;
                id = pv_num(4, 0); size -= 4;
                if (is(id, "sowt")) pv.little = 1;
                else if (!is(id, "NONE")) fmt = 0;
            }
        } else if (wav ? is(id, "data") : is(id, "SSND")) {
            if (!wav) { m = pv_num(4, 0); pv_num(4, 0); size -= 8; if (pv_skip(m)) return 0; size -= m; }
            pv.left = size;
            if (!fmt || (pv.chans != 1 && pv.chans != 2) || (pv.bits != 8 && pv.bits != 16 && pv.bits != 24 &&
                pv.bits != 32) || rate < 1000 || rate > 192000) return 0;
            pv.k = pv.bits >> 3; pv.fb = pv.k * pv.chans;
            pv.hi = pv.little ? pv.k - 1 : 0; pv.lo = pv.little ? pv.k - 2 : 1;
            return rate;
        }
        if (pv_skip(size + (size & 1))) return 0;
    }
}

/* Keeps a whole frame in raw: moves what is left to the front and reads more. 0 if the file has no more. */
static int pv_more(void) {
    int rem = pv.rlen - pv.rpos, i, n;
    for (i = 0; i < rem; i++) pv.raw[i] = pv.raw[pv.rpos + i];
    n = R_READ(pv.fd, pv.raw + rem, RAW - rem);
    pv.rlen = rem + (n > 0 ? n : 0);
    pv.rpos = 0;
    return pv.rlen >= pv.fb;
}

/* A sample's top 16 bits. */
static inline __attribute__((always_inline)) int pv_sample(const unsigned char *p) {
    if (pv.k == 1) return pv.sign8 ? (s8)p[0] << 8 : (p[0] - 128) << 8;
    return (short)(p[pv.hi] << 8 | p[pv.lo]);
}

/* The next source frame, as 16-bit samples; 0 at the end of the audio. Taken straight from raw, a frame at a time:
   a byte at a time costs the emulator more than it can spare (and the SP-404 a twentieth of its time). */
static inline __attribute__((always_inline)) int pv_frame(int *l, int *r) {
    const unsigned char *p;
    if (pv.left < (unsigned)pv.fb) return 0;
    if (pv.rlen - pv.rpos < pv.fb && !pv_more()) return 0;
    p = pv.raw + pv.rpos;
    pv.rpos += pv.fb;
    pv.left -= (unsigned)pv.fb;
    *l = pv_sample(p);
    *r = pv.chans == 2 ? pv_sample(p + pv.k) : *l;
    return 1;
}

static void pv_hook(int on) {
    if (on) mix_link(&pv_link);
    else mix_unlink(&pv_link);
}

/* Stops the preview and closes its file. The tick, under lock 14. */
static void pv_close(void) {
    pv.on = 0;
    pv_hook(0);
    if (pv.fd >= 0) R_CLOSE(pv.fd);
    pv.fd = -1; pv.idx = -1;
}

/* Opens pvpath and reads up to its audio. The tick, under lock 14. */
static void pv_open(int kind) {
    unsigned rate;
    if (!pv.ring) {
        pv.ring = R_MALLOC(RING * 4 + RAW);
        if (!pv.ring) { say(t_ful); return; }
        pv.raw = (unsigned char *)(pv.ring + RING);
    }
    pv.fd = R_OPEN(b.pvpath, 1);
    if (pv.fd < 0) { say(t_ejc); return; }
    pv.rlen = pv.rpos = 0;
    rate = pv_header(kind);
    if (!rate || !pv_frame(&pv.pl, &pv.pr)) { pv_close(); say(t_uns); return; }
    pv.cur = pv_frame(&pv.cl, &pv.cr);
    if (!pv.cur) { pv.cl = pv.pl; pv.cr = pv.pr; }
    pv.step = (rate << 14) / (RATE / 4);           /* rate × 65536 / 44100, without overflow */
    pv.phase = 0; pv.end = 0;
    pv.rd = pv.wr = 0;
}

/* Fills the ring, at the level a pad plays (127 of 1024). The tick, under lock 14. The frames either side of the
   output stay in locals: this loop runs 44,100 times a second. */
static void pv_fill(void) {
    unsigned w = pv.wr, d, phase = pv.phase, step = pv.step;
    int l, r, pl = pv.pl, pr = pv.pr, cl = pv.cl, cr = pv.cr, cur = pv.cur;
    while (!pv.end && ((w + 1) & (RING - 1)) != pv.rd) {
        if (step == 0x10000) { l = pl; r = pr; }             /* 44.1 kHz: the samples as they are */
        else {
            d = phase >> 1;                                  /* Q15, so the products fit */
            l = pl + (((cl - pl) * (int)d) >> 15);
            r = pr + (((cr - pr) * (int)d) >> 15);
        }
        pv.ring[w] = (unsigned)((l * 127) >> 10) << 16 | ((unsigned)((r * 127) >> 10) & 0xFFFF);
        w = (w + 1) & (RING - 1);
        for (phase += step; phase >= 0x10000; phase -= 0x10000) {
            if (!cur) { pv.end = 1; break; }
            pl = cl; pr = cr;
            cur = pv_frame(&cl, &cr);
            if (!cur) { cl = pl; cr = pr; }
        }
        pv.wr = w;
    }
    pv.phase = phase; pv.pl = pl; pv.pr = pr; pv.cl = cl; pv.cr = cr; pv.cur = cur;
}

/* The preview's part of the tick: a request, then the ring, then the end of the file. */
static void pv_tick(void) {
    int cmd = pv.cmd;
    if (!cmd && pv.fd < 0) return;
    R_LOCK(14);
    if (cmd) {
        pv.cmd = 0;
        pv_close();
        if (cmd > 0) {
            pv_open(audio(b.pvpath));
            if (pv.fd >= 0) { pv.idx = cmd - 1; pv_fill(); pv.on = 1; pv_hook(1); }
        }
    } else if (!pv.on) pv_close();
    else {
        pv_fill();
        if (pv.end && pv.rd == pv.wr) pv_close();
    }
    R_UNLOCK(14);
}

static int join(char *d, const char *dir, const char *name);
/* Asks for a preview of item idx, or (idx < 0) for silence. UI task. */
static void preview(int idx) {
    pv.on = 0;
    if (idx < 0) { pv.cmd = -1; return; }
    pv.cmd = join(b.pvpath, b.path, b.item[idx]) ? idx + 1 : -1;
}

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

/* Browsing: the page's items lit, the selected one blinking, the page's bank; REC blinks with a file selected.
   Choosing the destination, as the stock sampling screen shows it: its bank; until a pad is chosen, the free
   pads blink (none in a protected bank) and REC is lit; then the chosen pad is lit, the others dark, and REC
   blinks. Loading: the destination blinks. */
static void set_leds(void) {
    int i, idx = b.group * GROUP + b.page * 12, k = b.step ? b.dbank : b.page, v;
    int open = b.step == 1 && b.dpad < 0 && !R_PGET(P_PROTECT + b.dbank, -1);   /* free pads may be chosen */
    b.leds = 0;
    for (i = 0; i < 12; i++, idx++) {
        if (b.step == 3) v = i == b.dpad ? 2 : 0;
        else if (b.step) v = i == b.dpad ? 1 : open && !R_HAS(b.dbank * 12 + i) ? 2 : 0;
        else v = b.busy || idx >= b.n ? 0 : idx == b.sel ? 2 : 1;
        R_LED(LED_PAD + i, v);
    }
    for (i = 0; i < 5; i++) R_LED(LED_BANK + i, k == i ? 1 : k == i + 5 ? 2 : 0);
    R_LED(LED_REC, b.step == 3 ? 0 : b.step == 2 || (b.step == 1 && b.dpad >= 0) ? 2 : b.step ? 1 :
                   b.level && b.sel >= 0 ? 2 : 0);
}

static void say(const char *t) { b.note = t; b.nticks = 12; b.name = 0; }

/* Dir + '/' + name into d (SRC_MAX); 0 if it is longer than that. */
static int join(char *d, const char *dir, const char *name) {
    int i = 0;
    while (*dir && i < SRC_MAX - 2) d[i++] = *dir++;
    d[i++] = '/';
    while (*name && i < SRC_MAX - 1) d[i++] = *name++;
    d[i] = 0;
    return !*name && !*dir;
}

/* 1.07's import job for the selected file onto the destination (host.c); loaded() takes its result. UI task. */
static void load(void) {
    if (!join(b.src, b.path, b.item[b.sel])) { say(t_uns); return; }      /* longer than the job's path */
    preview(-1);
    if (h_import(b.src, b.dbank * 12 + b.dpad, 1)) { say(t_uns); return; }
    b.step = 3; b.leds = 1; b.name = 0;
}
static void loaded(int r) {
    b.step = 0; b.leds = 1;
    unselect();
    if (r) say(r == IMP_UNSUPPORTED ? t_uns : r == IMP_NOCARD ? t_ejc : r == IMP_PROTECTED ? t_prt : t_ful);
}

/* Play requests while open: panel pads only choose items; MIDI notes still play. Called by Roland's note handler,
   in place of the fork's req_stub, which it hands everything else to. */
static int b_request(void *q, int kind, int pad, int vel) {
    if (kind == K_PANEL || b.step == 3) return 0;          /* and nothing plays while a pad is written */
    return b.req(q, kind, pad, vel);
}

static void b_open(void) {
    unsigned size = POOL_MAX;
    b.req = *REQ_PTR;
    *REQ_PTR = b_request;
    b.step = 0; b.note = 0; b.nticks = 0; b.quit = 0;
    b.busy = 1;
    b.n = 0; b.level = 0; b.group = 0; b.page = 0; b.back = -1; b.show = 0; b.want = 0;
    unselect();
    while (!(b.pool = R_MALLOC(size)) && size > POOL_MIN) size >>= 1;
    b.size = b.pool ? size : 0;
    b.want = 1;
    b.busy = 0;
}

/* Leaves the browser for the menu; the preview must be closed (its ring is freed here). UI task. */
static void b_leave(void) {
    int i;
    for (i = 0; i < 12; i++) R_LED(LED_PAD + i, 0);
    R_LED(LED_REC, 0);
    *REQ_PTR = b.req;
    if (b.pool) R_FREE(b.pool);
    b.pool = 0; b.n = 0;
    if (pv.ring) R_FREE(pv.ring);      /* the preview's file is closed: it plays only from a folder's files */
    pv.ring = 0;
}

/* Buttons while choosing the destination (step 1) or confirming a replacement (step 2). */
static int destination(int id) {
    int pad;
    if (id == BTN_CANCEL) {
        preview(-1);
        b.step--;
        if (!b.step) select(b.sel);
        b.leds = 1;
    } else if (id >= BTN_BANK && id < BTN_BANK + 5) {
        id -= BTN_BANK;
        b.dbank = b.dbank == id ? id + 5 : id;
        b.dpad = -1; b.step = 1; b.leds = 1;
    } else if (id >= 1 && id <= 12) {
        if (R_PGET(P_PROTECT + b.dbank, -1)) { say(t_prt); return 0; }
        b.dpad = id - 1; b.step = 1; b.leds = 1;
    } else if (id == BTN_REC && b.dpad >= 0) {
        pad = b.dbank * 12 + b.dpad;
        if (b.step == 1 && R_HAS(pad)) { b.step = 2; b.leds = 1; }
        else load();
    }
    return 0;
}

static int b_event(void *page, struct event *e) {
    int id = e->id, idx, g;
    (void)page;
    if (b.busy || b.want || b.quit || b.step == 3) return 0;   /* listing, leaving or loading: everything waits */
    if (e->type == 1) {
        if (b.step) return 0;
        if (id == KNOB_CTRL1) {
            g = (e->val * b.groups) >> 7;
            if (g >= b.groups) g = b.groups - 1;
            if (g != b.group) { b.group = g; b.page = 0; b.show = 10; unselect(); }
        }
        return 0;
    }
    if (!e->val) return 0;
    if (id == BTN_SUBPAD && R_HELD(BTN_FUNC)) { preview(-1); b.want = 3; return 0; }
    b.nticks = 0;
    if (b.step) return destination(id);
    if (id == BTN_REC) {
        if (b.level && b.sel >= 0) {
            b.step = 1; b.dpad = -1; b.name = 0; b.leds = 1;
            b.dbank = R_PGET(P_BANK, 0);
        }
        return 0;
    }
    if (id == BTN_CANCEL) {
        if (b.level) { preview(-1); b.want = 1; return 0; }
        b_leave();
        h_menu();
        return 0;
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
        if (b.level) preview((pv.cmd ? pv.cmd == idx + 1 : pv.on && pv.idx == idx) ? -1 : idx);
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
    if (b.quit) { b_leave(); h_menu(); return 0; }
    if (b.step == 3 && !im.busy) loaded(im.result);
    if (b.leds) set_leds();
    if (b.nticks) {
        b.nticks--;
        R_SHOWS(b.note, 1);
    } else if (b.step == 2) R_SHOWS(t_rep, 1);
    else if (b.step) {
        b.txt[0] = (char)('A' + b.dbank);
        if (b.dpad < 0) { b.txt[1] = b.txt[2] = '-'; b.txt[3] = 0; }
        else num(b.txt[0], b.dpad + 1);
        R_SHOWS(b.txt, 1);
    } else if (b.name) {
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
    if (w) preview(-1);
    pv_tick();
    if (!w) return;
    if (w == 3) { b.quit = 1; b.want = 0; return; }        /* pv_tick has closed the preview's file */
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
