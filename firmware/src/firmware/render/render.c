/* 404Next: the pattern render: a pattern onto an empty pad, as audio, silently and faster than it plays. A plugin
   (../plugin.h). See docs/plans/pattern-render-milestone.md for what it does and why, and docs/firmware/patterns.md for how
   1.07 plays a pattern and how its engine is stepped.

   The page, chosen in the host's menu (RND). The pads that hold a pattern blink: one chooses it. CTRL 1 sets the passes
   (1, 2, 4, 8), CTRL 2 the tempo, from the pattern's own, and STEREO goes to mono and back, as it does before 1.07
   samples: the average of the two sides. REC, then an empty pad of any bank that isn't protected, then
   REC: it renders, the percentage on the display. CANCEL goes back a step, or aborts the render: the pad stays empty.

   The render. 1.07 makes a block of 32 frames in the audio interrupt, from what its tasks have prepared: the sequencer's
   reader and player, and the sample task, which fills the voices' buffers from the card. All of them are above the 100 ms
   tick this runs in. So, meanwhile:
   - the audio interrupt gets a silent block (rd_mix), and 1.07's 1 ms sequencer interrupt is off;
   - a step moves the sequencer's clock on by a block's time and calls that interrupt's own routine, waits until the tasks
     above have nothing left to do, then calls 1.07's mixer once, into a block of ours, with interrupts out. The mixer
     itself, not the chain of hooks: the sidechain and the drums aren't in the render.
   One thing does need the interrupt. A pad struck again while it sounds has its old voice faded out first, and the sample
   task turns round and round until the mixer has done it: above everything but interrupts. So while voices are being let
   go of like that (RELEASING), the audio interrupt makes the block, at the pace it comes.

   Where it starts: with the block after the one in which the player deals with the pattern's first tick (SEQ_TICK moves):
   that is where its notes are heard from. 1.07 may take a MIDI clock more or less to get there, so nothing is counted from
   the start itself.

   Where it ends: the file is exactly passes x length long. The sequencer goes on into one more pass, until the voices that
   sounded at the end are over; they alone are heard meanwhile (carried), and are added to the file from its start: the
   pad loops as the pattern does.

   The file is written under another name, and takes the pad's once it is whole; then the pad's record is set as 1.07's
   import does. So whatever stops a render, the pad is empty still.

   Tasks: event and refresh in the UI task, which alone can choose a pattern and stop one (the reader answers on that
   task's flag); the render and the card in the tick. */
#include "../plugin.h"

#define FRAMES     32
#define PASS       384           /* ticks in a bar */

/* The sequencer: docs/firmware/patterns.md. */
#define R_SEQSET   ((void (*)(int what, int v, int next))0x0C0B9BD4)   /* 2: choose the pattern. UI task */
#define R_SEQGO    ((void (*)(void))0x0C0B9AC0)
#define R_SEQSTOP  ((void (*)(void))0x0C0B9AA4)                        /* UI task */
#define R_SETTEMPO ((void (*)(int bpm100))0x0C0B2A44)
#define R_TEMPO    ((int (*)(void))0x0C0BAF24)                         /* x 100 */
#define R_SETSYNC  ((void (*)(int mode))0x0C0BA62C)                    /* MIDI SYNC: 2 is off */
#define SYNC       (*(volatile unsigned short *)(SEQ_BLOCK + 52))
#define SYNC_OFF   2
#define R_CLOCK    ((void (*)(void))0x0C0B244C)            /* 1.07's 1 ms interrupt: moves the clock on by 24 */
#define CLOCK      ((volatile int *)0x0C1389D8)            /* the position, what of it is dealt with; word 4 the time, in 24ths of a ms */
#define TRANSPORT  (*(volatile int *)0x0CDAA508)           /* 0 stopped */
#define TSTR       (*(volatile unsigned char *)0xFFFE4280) /* MTU2's channels running: that interrupt's is bit 2 */
#define PTN_BARS   ((volatile unsigned short *)0x0CDAE36C) /* pattern n's bars at [4n]; 0 none */

/* The kernel. */
#define R_DELAY    ((void (*)(int ms))0x0C0ED4AC)
#define R_MASK     ((void (*)(void))0x0C0EE8B4)            /* interrupts out, and in; the second lets a task that is ready run */
#define R_UNMASK   ((void (*)(void))0x0C0EE8C0)
#define T_SAMPLE   1
#define T_SEQ      5
#define T_READER   7

/* The voices. */
#define VOICES     12
#define V_LEVEL    48                                      /* word offset in the voice table (sidechain.c) */
#define R_STOPPAD  ((void (*)(int pad))0x0C084B74)         /* stops a pad, whatever its GATE */
#define RELEASING  (*(volatile unsigned *)0x0CCB7B00)      /* voices faded out that the sample task waits for */
#define NOTES      (*(volatile unsigned short *)0x0C175310)    /* notes started, ever */
#define NOTE_OF(v) (*(volatile unsigned short *)(0x0CCB7B14 + 32 * (v) + 28))   /* a voice's: NOTES as it started, */
#define LET_GO     0xFFFF                                                       /* this once it fades out */
#define HOLDST     ((volatile int *)0x0CE327DC)            /* HOLD, for each pad: 3 is latched */

/* MIDI notes: the receiver asks this pointer's function whether they may play (the fork's gate_stub). */
#define GATE_PTR   ((void * volatile *)0x0C0F2784)

/* The card, and a pad's file and record, as 1.07's import leaves them. */
#define R_OPENRW   3             /* R_OPEN's mode: read and write */
#define R_SEEK     ((int (*)(int fd, unsigned off, int a, int whence))0x0C0D2DD4)
#define R_RENAME   ((int (*)(const char *from, const char *to))0x0C0D2CEC)
#define R_CARDFREE ((int (*)(unsigned *hi, unsigned *lo))0x0C0D2E44)
#define R_PADPATH  ((void (*)(char *to, int pad))0x0C0953FC)
#define R_PADCLOSE ((void (*)(void *buf))0x0C08A880)       /* its record as an empty pad's */
#define R_LOADPAD  ((int (*)(void *buf, int pad))0x0C08AAEC)
#define R_SAVEINFO ((int (*)(void))0x0C089DE4)             /* PAD_INFO.BIN; 0 done. Takes lock 14 itself */
#define HEADBUF(p) ((void *)(0x0C18B32C + (p) * 90684))

/* The fork's speeds (src/tools/build.py checks these): for each pad the speed and the fingerprint of its sample.
   A pad whose sample changed takes the speed of one that has the same fingerprint (core/store.c, resync), which two renders
   as long as each other have: so the new pad's entry is set here. */
#define VARI_TAB   ((signed char *)0x0CE343C8)             /* 4 + 2 n: the speed; then the fingerprint */
#define VARI_DIRTY (*(volatile int *)0x0CE343C4)

#define BTN_STEREO 38
#define LED_STEREO 12

#define HEAD       512           /* bytes before the audio */
#define CHUNK      8192          /* frames written at once: 32 KB in stereo */
#define TAILCHUNK  4096          /* and read, added to and written back */
#define SPARE      1024          /* the interrupt's blocks, over that */
#define BUFFER     ((CHUNK + SPARE) * 4)
#define ROOM       0x20000       /* left on the card */
#define FADE       32            /* blocks */

#define IRQS       1378          /* audio interrupts a second */
#define SLICE      (IRQS * 3 / 10)      /* stepping a tick at most, so the panel and the display stay alive */

static const char t_temp[] = "/ROLAND/SP-404SX/SMPL/RENDER.TMP";
static const char t_ful[] = "FUL", t_ejc[] = "EJC", t_err[] = "ERR", t_prt[] = "PRT", t_nop[] = "NOP", t_don[] = "DON";

enum { ST_PTN, ST_SET, ST_DEST, ST_RUN };                 /* the page */
enum { RN_OFF, RN_QUIET, RN_STEP, RN_STOP, RN_FADE, RN_END };   /* a render: RN_STOP and RN_END are the UI task's */

static const struct host *H;

static struct {
    /* the page */
    int stage, pbank, ptn, dbank, pad;       /* the bank of patterns shown, the pattern; the bank of pads, the pad or -1 */
    int passes, tempo, knob, mono;           /* passes as a power of 2; the tempo x 100; the last knob turned */
    reqfn req;
    const char *note; int nticks;
    char txt[4];
    unsigned char led[65];                   /* each LED's state + 1 as last set, 0 unknown: a blink set again restarts */
    /* a render */
    volatile int run, cancel;
    int quit;                                /* on to the menu once it has stopped */
    const char *err;
    int ptn0, tempo0, sync0;                 /* 1.07's own, to put back */
    void *gate;
    unsigned char *flag[3];
    volatile int off, live, owed;            /* the output is detached; blocks go to the file; blocks the interrupt made,
                                                whose time is still to pass */
    volatile unsigned irqs;
    unsigned * volatile voices;              /* what the interrupt gives the mixer */
    unsigned frac;                           /* of a clock unit, in 441ths */
    unsigned tick0;
    int waited;
    /* its frames: `pos` made so far, `base` the first in the buffer, `len` the file's */
    unsigned len, pass, base, limit;
    volatile unsigned pos;
    int channels, fd;
    int wrap;                                /* past the end: only the voices in `carried` are heard */
    unsigned carried, note0;
    short *buf;
    short block[512] __attribute__((aligned(16)));
    unsigned char head[HEAD];
    char path[64];
} rd;

/* ------------------------------------------------------------------ arithmetic */

static unsigned udiv(unsigned x, unsigned y) {
    unsigned q = 0, r = 0;
    int i;
    for (i = 31; i >= 0; i--) { r = r << 1 | (x >> i & 1); if (r >= y) { r -= y; q |= 1u << i; } }
    return q;
}
/* A pattern's frames: its ticks at 96 a quarter note, bpm in hundredths. To the nearest, and for a mono pad to the nearest
   even number: 1.07 keeps a pad's points in units of 4 bytes. */
static unsigned frames(unsigned ticks, unsigned bpm100, int channels) {
    unsigned y = channels == 1 ? bpm100 * 2 : bpm100, q = 0, r = 0, x;
    unsigned long long n = (unsigned long long)ticks * 2756250u + (y >> 1);
    int i, w;
    for (w = 1; w >= 0; w--)
        for (x = w ? (unsigned)(n >> 32) : (unsigned)n, i = 31; i >= 0; i--) {
            r = r << 1 | (x >> i & 1);
            q <<= 1;
            if (r >= y) { r -= y; q |= 1; }
        }
    return channels == 1 ? q * 2 : q;
}

/* ------------------------------------------------------------------ a block */

/* The voices carried over the end, before a call of the mixer: one that has started a note since is new. The others are
   silent for the block; the mixer reads a pad's level again after each. */
static void block(void) {
    unsigned char half = OUT[0];
    unsigned at = *(volatile unsigned *)(OUT + 4);
    unsigned keep[VOICES], *level = rd.voices + V_LEVEL, n;
    int v;
    if (rd.wrap)
        for (v = 0; v < VOICES; v++) {
            n = NOTE_OF(v);
            if (n != LET_GO && (short)(n - rd.note0) > 0) rd.carried &= ~(1u << v);
            keep[v] = level[v];
            if (!(rd.carried >> v & 1)) level[v] = 0;
        }
    OUT[0] = 0; *(volatile unsigned *)(OUT + 4) = (unsigned)rd.block;
    ((mixfn)MIXER)(rd.voices, FRAMES);
    OUT[0] = half; *(volatile unsigned *)(OUT + 4) = at;
    if (rd.wrap)
        for (v = 0; v < VOICES; v++) {
            if (!(rd.carried >> v & 1) && !level[v]) level[v] = keep[v];
            if (*(volatile unsigned char *)rd.voices[v] == 0xFF) rd.carried &= ~(1u << v);
        }
}

static short *at(unsigned frame) { return rd.buf + frame * (unsigned)rd.channels; }

/* The block as the dry output has it, into the buffer: the four buses added up, eight times (docs/hardware/wsp.md). */
static void emit(void) {
    const short *b = rd.block;
    short *to = at(rd.pos - rd.base);
    int i, k, v[2], g = 0x7FFFFFFF;
    if (rd.wrap && rd.limit - rd.pos < FADE * FRAMES) g = (int)(rd.limit - rd.pos);
    for (i = 0; i < FRAMES; i++, b++) {
        for (k = 0; k < 2; k++) {
            v[k] = (b[k * 32] + b[k * 32 + 64] + b[k * 32 + 128] + b[k * 32 + 192]) * 8;
            if (v[k] > 32767) v[k] = 32767; else if (v[k] < -32768) v[k] = -32768;
            if (g < FADE * FRAMES) v[k] = v[k] * g >> 10;
        }
        if (rd.channels == 1) v[0] = (v[0] + v[1]) >> 1;
        for (k = 0; k < rd.channels; k++) *to++ = (short)((v[k] & 0xFF) << 8 | (v[k] >> 8 & 0xFF));
    }
    rd.pos += FRAMES;
}

/* ------------------------------------------------------------------ the audio interrupt */

static void rd_mix(void *voices, int n);
ROM_STUB(rd_stub, rd_mix);
static struct mixhook rd_link = { (mixfn)rd_stub, (mixfn)MIXER };

__attribute__((used, noinline)) static void rd_mix(void *voices, int n) {
    unsigned *o = (unsigned *)(*(volatile unsigned *)(OUT + 4) + ((unsigned)OUT[0] << 10));
    int i;
    rd.irqs++;
    rd.voices = voices;
    if (!rd.off) { rd_link.next(voices, n); return; }
    for (i = 0; i < 256; i++) o[i] = 0;
    if (!RELEASING) return;
    if (!rd.live) block();
    else if (rd.pos - rd.base <= CHUNK + SPARE - FRAMES) { block(); emit(); rd.owed++; }
}

/* ------------------------------------------------------------------ a step */

/* A task's own flags, where it waits: byte 9 is the task waiting, word 1 the bits set. */
static unsigned char *flag_of(int task) {
    unsigned i = ((unsigned *)0x0CDB24D4)[task];
    unsigned id = *(unsigned *)(0x0C138E2C + 24 * i + 8);
    return ((unsigned char **)0x0CDB0898)[id];
}
/* Nothing to do: each waits for any of its work (the bits it waits for are word 6 of what its task block points to). One
   that has asked the card for something waits there too, for the answer alone, bit 15: it isn't done. Without that a note
   whose file is still being opened starts late, by the card's time: the 20 ms the render probe was late on an SP-404A. */
static int idle(void) {
    int i, t;
    for (i = 0; i < 3; i++) {
        t = *(volatile unsigned char *)(rd.flag[i] + 9);
        if (!t || *(volatile unsigned *)(rd.flag[i] + 4)) return 0;
        if ((*(volatile unsigned * volatile * volatile *)(0x0CDB0D28 + 4 * t))[0][6] == 0x8000) return 0;
    }
    return 1;
}
/* Until the sequencer and the sample task have done all there is to do. They run at once: this waits for the card. */
static int settle(void) {
    unsigned t0 = rd.irqs;
    while (!idle()) if (rd.irqs - t0 > 5 * IRQS) { rd.err = R_CARDOK() ? t_err : t_ejc; return 0; }
    return 1;
}
/* 32 frames' time on the sequencer's clock: 24 units a ms, 7680/441 a block. Its routine adds a ms itself. */
static void clock_on(void) {
    int n = 17;
    rd.frac += 183;
    if (rd.frac >= 441) { rd.frac -= 441; n = 18; }
    CLOCK[4] += n - 24;
    R_CLOCK();
}
static int quiet(void) {
    int v;
    for (v = 0; v < VOICES; v++) if (*(volatile unsigned char *)rd.voices[v] != 0xFF) return 0;
    return 1;
}

/* The next block's time, and what it brings. Before the last block that is all before the end, the voices sounding are
   noted: what starts from here on is the next pass. A tick is dealt with at the first block after its time, and its notes
   are heard from the next: so the next pass's first note starts up to two blocks before the end. */
static int pass_time(void) {
    int i;
    do {
        if (rd.live && !rd.wrap && rd.pos + 2 * FRAMES > rd.len) {
            rd.note0 = NOTES;
            rd.carried = (1u << VOICES) - 1;
            rd.wrap = 1;
        }
        clock_on();
        if (!settle()) return 0;
        /* Going back to the pattern's start takes the player a few of the interrupt's calls, 1 ms each as it plays: made
           now, or each pass's first notes would be two blocks later than the first pass's. */
        for (i = 0; i < 4 && rd.live && CLOCK[0] - CLOCK[1] > 0; i++) {
            CLOCK[4] -= 24;
            R_CLOCK();
            if (!settle()) return 0;
        }
    } while (rd.owed && rd.owed--);
    return 1;
}

/* ------------------------------------------------------------------ the file */

static void le(unsigned char *p, unsigned v, int n) { while (n--) { *p++ = (unsigned char)v; v >>= 8; } }
static void text(unsigned char *p, const char *s) { while (*s) *p++ = (unsigned char)*s++; }

static int put(const void *d, unsigned n) {
    if (R_WRITE(rd.fd, d, (int)n) == (int)n) return 1;
    rd.err = R_CARDOK() ? t_ful : t_ejc;
    return 0;
}
/* A pad's file, as 1.07 writes one, but for its length: known already. */
static void file_open(void) {
    unsigned a = (unsigned)rd.channels * 2, n = rd.len * a, hi = 0, lo = 0;
    unsigned char *h = rd.head;
    int i;
    rd.fd = -1;
    if (!R_CARDOK()) { rd.err = t_ejc; return; }
    for (i = 0; i < HEAD; i++) h[i] = 0;
    text(h, "RIFF"); le(h + 4, n + HEAD - 8, 4); text(h + 8, "WAVEfmt "); le(h + 16, 18, 4);
    le(h + 20, 1, 2); le(h + 22, (unsigned)rd.channels, 2); le(h + 24, 44100, 4); le(h + 28, 44100 * a, 4);
    le(h + 32, a, 2); le(h + 34, 16, 2); text(h + 38, "RLND"); le(h + 42, 458, 4); text(h + 46, "roifspsx");
    le(h + 54, 4, 4); le(h + 58, (unsigned)rd.pad, 4); text(h + 504, "data"); le(h + 508, n, 4);
    R_LOCK(14);
    R_DELETE(t_temp);
    if (R_CARDFREE(&hi, &lo) < 0) rd.err = t_err;
    else if (!hi && lo < n + ROOM) rd.err = t_ful;
    else if ((rd.fd = R_CREATE(t_temp)) < 0) rd.err = t_ful;
    else put(h, HEAD);
    R_UNLOCK(14);
}
static void file_close(void) {
    R_LOCK(14);
    if (rd.fd >= 0) R_CLOSE(rd.fd);
    rd.fd = -1;
    R_UNLOCK(14);
}

static void drop(unsigned n) {               /* the buffer's first n frames are dealt with */
    short *to = rd.buf, *from = at(n), *end = at(rd.pos - rd.base);
    while (from < end) *to++ = *from++;
    rd.base += n;
}
static int swap(unsigned short x) { return (short)(x << 8 | x >> 8); }

/* What is past the end, added to the file from its start. */
static int add_tail(unsigned n) {
    unsigned size = (unsigned)rd.channels * 2, where = rd.base - udiv(rd.base, rd.len) * rd.len, i;
    short *had = rd.buf + (TAILCHUNK + SPARE) * 2;
    int v;
    if (n > rd.len - where) n = rd.len - where;
    if (n > TAILCHUNK) n = TAILCHUNK;
    if (R_SEEK(rd.fd, HEAD + where * size, 0, 0) < 0 || R_READ(rd.fd, had, (int)(n * size)) != (int)(n * size)) {
        rd.err = t_err;
        return 0;
    }
    for (i = 0; i < n * (unsigned)rd.channels; i++) {
        v = swap((unsigned short)had[i]) + swap((unsigned short)rd.buf[i]);
        if (v > 32767) v = 32767; else if (v < -32768) v = -32768;
        had[i] = (short)((v & 0xFF) << 8 | (v >> 8 & 0xFF));
    }
    if (R_SEEK(rd.fd, HEAD + where * size, 0, 0) < 0) { rd.err = t_err; return 0; }
    if (!put(had, n * size)) return 0;
    drop(n);
    return 1;
}
/* Writes what the buffer has: whole chunks, or all of it. */
static int flush(int all) {
    unsigned n;
    int ok = 1;
    R_LOCK(14);
    while (ok && (n = rd.pos - rd.base) != 0) {
        if (rd.base < rd.len) {
            if (n > CHUNK) n = CHUNK;
            if (n > rd.len - rd.base) n = rd.len - rd.base;
            else if (n < CHUNK && !all) break;
            ok = put(rd.buf, n * (unsigned)rd.channels * 2);
            drop(n);
            if (ok && rd.base == rd.len) {   /* whole: from here on it is read too */
                R_CLOSE(rd.fd);
                rd.fd = R_OPEN(t_temp, R_OPENRW);
                if (rd.fd < 0) { rd.err = t_err; ok = 0; }
            }
        } else if (n < TAILCHUNK && !all) break;
        else ok = add_tail(n);
    }
    R_UNLOCK(14);
    return ok;
}

/* pad_fp, core/store.c. */
static int fingerprint(const unsigned char *e) {
    unsigned end = *(const unsigned *)(e + 4), h = end ^ end >> 8 ^ end >> 16 ^ end >> 24 ^ (unsigned)e[21] << 3 ^ (unsigned)e[22] << 5;
    return h & 0xFF ? (int)(h & 0xFF) : 1;
}

/* The file takes the pad's place, and the pad's record what 1.07's import would give it: a sample of this tempo, GATE and
   LOOP on. */
static void file_keep(void) {
    unsigned char *e = (unsigned char *)PADPTR[rd.pad];
    unsigned end = HEAD + rd.len * (unsigned)rd.channels * 2, bpm = udiv((unsigned)rd.tempo + 5, 10);
    int bad;
    R_PADPATH(rd.path, rd.pad);
    R_LOCK(14);
    R_DELETE(rd.path);
    bad = R_RENAME(t_temp, rd.path) < 0;
    R_UNLOCK(14);
    if (bad) { rd.err = R_CARDOK() ? t_err : t_ejc; return; }
    R_PADCLOSE(HEADBUF(rd.pad));
    *(unsigned *)e = HEAD; *(unsigned *)(e + 4) = end;
    *(unsigned *)(e + 8) = HEAD; *(unsigned *)(e + 12) = end;
    e[18] = e[19] = 1;
    e[21] = 1; e[22] = (unsigned char)rd.channels;
    *(unsigned *)(e + 24) = *(unsigned *)(e + 28) = bpm;
    if (R_SAVEINFO()) {
        R_PADCLOSE(HEADBUF(rd.pad));
        R_LOCK(14);
        R_DELETE(rd.path);
        R_UNLOCK(14);
        rd.err = R_CARDOK() ? t_err : t_ejc;
        return;
    }
    VARI_TAB[4 + 2 * rd.pad] = 0;
    VARI_TAB[5 + 2 * rd.pad] = (signed char)fingerprint(e);
    VARI_DIRTY = 1;
    R_LOADPAD(HEADBUF(rd.pad), rd.pad);
}

/* ------------------------------------------------------------------ the render, in the tick */

static void begin(void) {
    rd.pass = 0;
    rd.len = frames((unsigned)PTN_BARS[4 * rd.ptn] * PASS << rd.passes, (unsigned)rd.tempo, rd.channels);
    rd.limit = rd.len + (rd.len >> rd.passes) * 8;
    rd.limit = (rd.limit + FRAMES - 1) & ~(FRAMES - 1u);
    rd.pos = rd.base = rd.frac = rd.carried = 0;
    rd.live = rd.owed = rd.wrap = rd.waited = 0;
    file_open();
    if (rd.err) return;
    rd.off = 1;                  /* from here the output is silent, and time is ours */
    TSTR &= (unsigned char)~4;
    R_DELAY(20);
    if (!settle()) return;
    rd.tick0 = SEQ_TICK;
    R_SEQGO();
    settle();
}

/* One block. 0 when the render is over, or went wrong. */
static int step(void) {
    if (!pass_time()) return 0;
    if (!rd.live) {              /* not begun: the player hasn't dealt with the first tick */
        if (SEQ_TICK == rd.tick0) {
            if (++rd.waited > 2 * IRQS) { rd.err = t_err; return 0; }
            return 1;
        }
        R_MASK();                /* and a voice is heard from the block after the one it starts in */
        block();
        rd.live = 1;
        R_UNMASK();
        return 1;
    }
    R_MASK();
    block();
    emit();
    R_UNMASK();                  /* the sample task fills what the mixer has emptied at once */
    if (rd.pos - rd.base >= (rd.base < rd.len ? CHUNK : TAILCHUNK) || (rd.base < rd.len && rd.pos >= rd.len))
        if (!flush(0)) return 0;
    if (rd.pos < rd.len || (rd.carried && rd.pos < rd.limit)) return 1;
    flush(1);
    return 0;
}

static void silence(void) {
    int v, pad;
    for (v = 0; v < VOICES; v++) {
        pad = *(volatile unsigned char *)rd.voices[v];
        if (pad < 120) R_STOPPAD(pad);
    }
}
static void attach(void) {
    if (!rd.off) return;
    rd.off = 0;
    TSTR |= 4;
}

static void rd_tick(int ms) {
    unsigned t0;
    int i;
    (void)ms;
    if (rd.run == RN_QUIET) {    /* a pattern that played stops at its next clock, and what sounded fades out */
        for (i = 0; i < 40 && (TRANSPORT || !quiet()); i++) { R_DELAY(50); silence(); }
        if (TRANSPORT || !quiet()) rd.err = t_err;
        if (!rd.err && !rd.cancel) begin();
        rd.run = rd.err || rd.cancel ? RN_STOP : RN_STEP;
    } else if (rd.run == RN_STEP) {
        t0 = rd.irqs;
        while (!rd.cancel && rd.irqs - t0 < SLICE)
            if (!step()) { rd.run = RN_STOP; break; }
        if (rd.cancel) rd.run = RN_STOP;
        R_DELAY(20);             /* the panel's and the display's turn */
    } else if (rd.run == RN_FADE) {          /* the sequencer and the voices end, unheard */
        rd.live = 0;
        if (rd.off) {            /* it stops at its next clock, and a note due by then starts still */
            for (i = 0; i < 400 && (TRANSPORT || i < 4) && pass_time(); i++) { R_MASK(); block(); R_UNMASK(); }
            silence();
            for (i = 0; i < 4000 && settle() && !quiet(); i++) { R_MASK(); block(); R_UNMASK(); }
            attach();
        }
        file_close();
        if (!rd.err && !rd.cancel) file_keep();
        if (rd.err || rd.cancel) { R_LOCK(14); R_DELETE(t_temp); R_UNLOCK(14); }
        rd.run = RN_END;
    }
}

/* ------------------------------------------------------------------ and in the UI task */

static int no_notes(void) { return 0; }

static void start(void) {
    int i;
    rd.err = 0; rd.cancel = rd.quit = 0;
    if (!R_CARDOK()) rd.err = t_ejc;
    else if (!(rd.buf = R_MALLOC(BUFFER))) rd.err = t_err;
    if (rd.err) return;
    rd.channels = 2 - rd.mono;
    rd.flag[0] = flag_of(T_SAMPLE); rd.flag[1] = flag_of(T_SEQ); rd.flag[2] = flag_of(T_READER);
    rd.gate = *GATE_PTR;
    *GATE_PTR = (void *)no_notes;
    rd.voices = 0;
    H->mix_link(&rd_link);
    while (!rd.voices) ;
    rd.ptn0 = R_SEQGET(2, 0);
    rd.tempo0 = R_TEMPO();
    rd.sync0 = SYNC;
    R_SEQSTOP();
    for (i = 0; i < 120; i++) if (HOLDST[i] == 3) HOLDST[i] = 0;
    R_SETSYNC(SYNC_OFF);         /* the clock is 1.07's own meanwhile; the setting stays as it is */
    SYNC = (unsigned short)rd.sync0;
    R_SEQSET(2, rd.ptn, 0);
    R_SETTEMPO(rd.tempo);
    rd.stage = ST_RUN;
    rd.run = RN_QUIET;
}
static void finish(void) {
    H->mix_unlink(&rd_link);
    *GATE_PTR = rd.gate;
    if (rd.ptn0 >= 0) R_SEQSET(2, rd.ptn0, 0);
    R_SETTEMPO(rd.tempo0);
    R_SETSYNC(rd.sync0);
    R_FREE(rd.buf);
    rd.buf = 0;
    rd.run = RN_OFF;
}

/* ------------------------------------------------------------------ the page */

static int has(int n) { return PTN_BARS[4 * n] != 0; }
static void say(const char *t) { rd.note = t; rd.nticks = 10; }
static void led(int id, int v) {             /* on and off are set again every time: 1.07 lights a pad that plays */
    if (v != 2 || rd.led[id] != v + 1) { rd.led[id] = (unsigned char)(v + 1); R_LED(id, v); }
}
/* Letter c, then n in two places ("P 4", "A12"), or n in three (c 0). */
static const char *num(int c, unsigned n) {
    unsigned t = udiv(n, 10), h = udiv(n, 100);
    rd.txt[0] = (char)(c ? c : h ? '0' + (int)h : ' ');
    rd.txt[1] = (char)(t ? '0' + (int)(t - h * 10) : ' ');
    rd.txt[2] = (char)('0' + (int)(n - t * 10));
    rd.txt[3] = 0;
    return rd.txt;
}

static int rd_request(void *q, int kind, int pad, int vel) {
    if (kind == K_PANEL || (rd.run && kind != 2)) return 0;     /* 2: a pattern's note */
    return rd.req(q, kind, pad, vel);
}

static void leds_off(void) {
    int i;
    for (i = 0; i < 65; i++) rd.led[i] = 0;
    for (i = 0; i < 12; i++) R_LED(LED_PAD + i, 0);
    for (i = 0; i < 5; i++) R_LED(LED_BANK + i, 0);
    R_LED(LED_REC, 0); R_LED(LED_STEREO, 0);
}

/* The page's first screen: the patterns of the current one's bank, or of the next that has any. */
static void rd_open(void) {
    int p = R_SEQGET(2, 0), b = p >= 0 && p < 120 ? (int)udiv((unsigned)p, 12) : 0, i, k;
    leds_off();
    rd.stage = ST_PTN;
    rd.pbank = b;
    for (i = 0; i < 120; i++) {
        k = b * 12 + i;
        if (k >= 120) k -= 120;
        if (has(k)) { rd.pbank = (int)udiv((unsigned)k, 12); break; }
    }
    rd.nticks = 0;
    if (i == 120) say(t_nop);
    rd.dbank = R_PGET(P_BANK, 0);
    rd.pad = -1;
    rd.passes = rd.mono = 0;
    rd.tempo = R_TEMPO();
    rd.run = RN_OFF;
    rd.req = *REQ_PTR;
    *REQ_PTR = rd_request;
}
static void rd_close(void) {
    leds_off();
    *REQ_PTR = rd.req;
    H->menu();
}

/* CTRL 2's 128 places: every BPM from 60 to 176, and every fourth from 40 and to 200. */
static int tempo_of(int v) { return v < 6 ? 40 + 4 * v : v < 121 ? 55 + v : v < 127 ? 176 + 4 * (v - 121) : 200; }

static int rd_event(void *page, struct event *e) {
    int id = e->id, v = e->val, k;
    (void)page;
    if (rd.stage == ST_RUN) {
        if (e->type || !v) return 0;
        if (id == BTN_SUBPAD && R_HELD(BTN_FUNC)) rd.cancel = rd.quit = 1;
        else if (id == BTN_CANCEL) rd.cancel = 1;
        return 0;
    }
    if (e->type == 1) {
        if (rd.stage != ST_SET) return 0;
        if (id == KNOB_CTRL1) { rd.passes = v >> 5; rd.knob = 0; }
        else if (id == KNOB_CTRL2) { rd.tempo = tempo_of(v) * 100; rd.knob = 1; }
        return 0;
    }
    if (!v) return 0;
    if (id == BTN_SUBPAD && R_HELD(BTN_FUNC)) { rd_close(); return 0; }
    if (id == BTN_CANCEL) {
        rd.nticks = 0;
        if (rd.stage == ST_PTN) rd_close();
        else if (rd.stage == ST_DEST && rd.pad >= 0) rd.pad = -1;
        else rd.stage--;
        return 0;
    }
    if (id >= BTN_BANK && id < BTN_BANK + 5) {
        k = id - BTN_BANK;
        if (rd.stage == ST_DEST) { rd.dbank = rd.dbank == k ? k + 5 : k; rd.pad = -1; }
        else { rd.pbank = rd.pbank == k ? k + 5 : k; rd.stage = ST_PTN; }
        rd.nticks = 0;
    } else if (id >= 1 && id <= 12) {
        if (rd.stage == ST_DEST) {
            k = rd.dbank * 12 + id - 1;
            if (R_PGET(P_PROTECT + rd.dbank, -1)) say(t_prt);
            else if (!R_HAS(k)) { rd.pad = k; rd.nticks = 0; }
        } else {
            k = rd.pbank * 12 + id - 1;
            if (!has(k)) return 0;
            rd.ptn = k;
            if (rd.stage == ST_PTN) { rd.stage = ST_SET; rd.knob = 0; }
            rd.nticks = 0;
        }
    } else if (id == BTN_STEREO) rd.mono ^= 1;
    else if (id == BTN_REC) {
        if (rd.stage == ST_SET) { rd.stage = ST_DEST; rd.pad = -1; }
        else if (rd.stage == ST_DEST && rd.pad >= 0) {
            start();
            if (rd.err) say(rd.err);
        }
    }
    return 0;
}

static void rd_leds(void) {
    int i, bank = rd.stage < ST_DEST ? rd.pbank : rd.dbank, open = !R_PGET(P_PROTECT + rd.dbank, -1), n, v;
    for (i = 0; i < 12; i++) {
        n = bank * 12 + i;
        if (rd.stage < ST_DEST) v = rd.stage == ST_SET && n == rd.ptn ? 1 : has(n) ? 2 : 0;
        else v = n == rd.pad ? 1 : rd.stage == ST_DEST && rd.pad < 0 && open && !R_HAS(n) ? 2 : 0;
        led(LED_PAD + i, v);
    }
    for (i = 0; i < 5; i++) led(LED_BANK + i, bank == i ? 1 : bank == i + 5 ? 2 : 0);
    led(LED_STEREO, !rd.mono);
    led(LED_REC, rd.stage == ST_RUN ? 1 : rd.stage == ST_SET || (rd.stage == ST_DEST && rd.pad >= 0) ? 2 : 0);
}

static int rd_refresh(void *page) {
    unsigned p;
    (void)page;
    if (rd.run == RN_STOP) {     /* it is over, one way or the other */
        R_SEQSTOP();
        rd.run = RN_FADE;
    } else if (rd.run == RN_END) {
        finish();
        if (rd.err && !R_CARDOK()) rd.err = t_ejc;      /* known at last: it went during a write */
        rd.stage = rd.err || rd.cancel ? ST_DEST : ST_PTN;
        if (rd.quit) { rd_close(); return 0; }
        if (rd.err) say(rd.err);
        else if (!rd.cancel) { say(t_don); rd.pad = -1; }
    }
    rd_leds();
    if (rd.nticks) { rd.nticks--; R_SHOWS(rd.note, 1); }
    else if (rd.stage == ST_RUN) {
        p = rd.len ? udiv(rd.pos, udiv(rd.len, 100)) : 0;
        R_SHOWS(num(0, p > 99 ? 99 : p), 1);
    } else if (rd.stage == ST_SET) R_SHOWS(rd.knob ? num(0, udiv((unsigned)rd.tempo + 50, 100)) : num('P', 1u << rd.passes), 1);
    else if (rd.stage == ST_DEST && rd.pad >= 0) R_SHOWS(num('A' + rd.dbank, (unsigned)(rd.pad - rd.dbank * 12) + 1), 1);
    else {                       /* the bank, as the browser asks for a destination */
        num('A' + (rd.stage == ST_PTN ? rd.pbank : rd.dbank), 0);
        rd.txt[1] = rd.txt[2] = '-';
        R_SHOWS(rd.txt, 1);
    }
    return 0;
}

/* A render cut short by the power leaves its file. */
static int rd_init(const struct host *h) {
    H = h;
    if (R_CARDOK()) { R_LOCK(14); R_DELETE(t_temp); R_UNLOCK(14); }
    return 0;
}

PLUGIN(rd_init, rd_open, rd_event, rd_refresh, rd_tick);
