/* SP-404SX/A EXTRAfirmware: the diagnostics recorder's state and hooks (one translation unit: included by extra.c).
   Built only with DIAG=1 (build.py: DIAG=1 python3 src/tools/build.py ...): test builds that write what they saw to
   /ROLAND/SP-404SX/DIAG.BIN (src/tools/diag.py decodes it; docs/DEV_NOTES.md "Diagnostics"). Without DIAG every hook
   below is empty and not one byte of the recorder is built. Collecting is plain reads and writes only: our own RAM,
   and reads of Roland's block queue indices and voice slots; the file is written by the tick, while nothing sounds. */
#if DIAG
#ifndef DIAG_ID
#define DIAG_ID "?"                     /* build.py: the commit */
#endif
#define DIAG_VERSION 3
#define DIAG_TR      22                /* (format 3) trace entries kept: the last ones (what the heap RAM block has room for) */
#define DIAG_RING    16
#define DIAG_QUIET   2000              /* ms of silence that close an interval (the pauses between a checklist's tests) */
/* the counters (src/tools/diag.py names them in this order) */
/* (MUTEGRP / PAN / CHOP.BIN found invalid, a chop slice's load failing and chop's command posted again were tried and
   left out: the code space of the diagnostics build; DEV_NOTES "Diagnostics") */
enum { DC_BRK, DC_POL_RESTART, DC_RD_SHORT, DC_RV_SHORT, DC_CACHE_SHORT, DC_SAVE_OK, DC_SAVE_FAIL, DC_LOAD,
       DC_BAD_VARI, DC_BAD_CHROMA, DC_DIAG_FAIL, DC_N };
/* One interval (or the totals): ticks with something sounding, blocks made, drain passes and those that found more
   than 1 / 4 / 16 blocks waiting, the most speed x channels (16.16: 12 mono voices at normal speed = 12.0), the
   deepest queue, the most channels playing; (format 2) the most slots at once on Roland's stopping / waiting lists
   (7 / 8), the longest any slot stayed there (ms), ticks with a lone channel (a playing slot whose voice's first
   channel isn't playing: half a stereo voice). 36 B. */
struct diag_iv { u32 ticks, blocks, passes, p1, p4, p16, smax; u16 qmax; unsigned char vmax, hang_n; u16 hang_ms, lone; };
/* (format 2) The first time since power-on that a slot stayed on list 7 / 8 for a second (why 1) or a channel played
   alone for a second (why 2): the tick, Roland's 12 voice slots as they were (32 B each: +12 pad, +14 channel, +15
   list, +17 state, +20 velocity, +22 channel in the voice, +23 voice, +28 note number), our POL tags (chr_pv: pad + 1,
   pitch, key, -). 440 B. */
struct diag_snap { u32 tick; unsigned char why, spare[3]; u32 slots[12 * 8]; unsigned char pv[12][4]; };
/* (format 3) What Roland's bank switch and effect-on read, as it was at a button press while resampling with
   patterns (resmp.c's hooks; v2.40 hardware test: the pattern page's bank buttons, effects after coming back).
   seq: the entry's number (low byte); where: 1 PATTERN SELECT taken on the resampling page, 2 / 3 before / after
   Roland's pattern page handler (a pad or bank press), 4 a press the pattern page hook swallows, 5 PATTERN SELECT
   back, 6 / 7 before / after Roland's resampling page handler (a press after the pattern page was opened), 8 the
   play page entered (the end); id: the button; mode: the pattern mode word 0x0CE327C8; Roland's system settings
   1, 11, 23 (0x0C0A9E5C); parameters 52 / 53 / 54 (the current pad, the sample bank, the pattern bank); the word
   0x0CDAFDCC (each its low byte, signed); sr: the sampler's state << 4 | the resampling page's; bit 0 / 1: the words
   0x0CDAF944 / 48 not zero; the low bytes of the three words at 0x0C138D2C. 16 B. */
struct diag_tr { unsigned char seq, where, id, mode; s8 sys1, sys11, sys23, p52, p53, p54, bankw;
                 unsigned char sr, pick, st[3]; };
#ifndef R_SYS
#define R_SYS    ((int (*)(int id))0x0C0A9E5C)          /* Roland's system settings, by id */
#define PTNMODEW (*(volatile const int *)0x0CE327C8)
#define BANKW    (*(volatile const int *)0x0CDAFDCC)
#define PICKW    ((volatile const int *)0x0CDAF944)
#define BANKST   ((volatile const int *)0x0C138D2C)
#endif
/* The file, written verbatim (header first; byte order: bom as written). 1492 B. */
struct diag_file {
    char magic[4];                      /* "DIAG" */
    u16 bom, version, size, ncnt;       /* 0x0102, DIAG_VERSION, sizeof, DC_N */
    char id[16];                        /* the build: its commit (build.py) */
    u32 ticks, writes, closed;          /* ticks since power-on (from the first past the UI guard), writes, intervals */
    struct diag_iv total;
    u32 cnt[DC_N];
    struct diag_iv ring[DIAG_RING];     /* interval k (1, 2, ...) at ring[(k - 1) % 16] */
    struct diag_snap snap;              /* (format 2) */
    struct diag_tr tr[DIAG_TR];         /* (format 3) entry k (0, 1, ...) at tr[k % 22] */
    u16 ntr, pos;                       /* entries taken since power-on; where the next one goes */
};
/* In Roland's heap RAM (.vbss), cleared with the rest by the first tick past the UI guard. vr: each voice's last
   speed (16.16, vari_fill). open: an interval is running (cur); inpass: the drain is in a pass; due: while open, ms
   of silence, then ms since the interval closed (0: no write pending); writing: our own write (not a settings save). */
/* (the small fields first: SH's short displacements reach them without a literal; the file image last) */
struct diag_ram { struct diag_iv cur; int due; unsigned char open, inpass, writing, spare; u16 lone_ms, age[12];
                  u32 vr[16]; struct diag_file f; };   /* age: ms each slot has been on list 7 / 8; lone_ms: a lone channel's */
extern struct diag_ram diag;
void diag_block(int brk);
void diag_tick(int ms);
int diag_ret(int k, int n, int i);
void diag_n(int i);
void diag_save(int ok);
u32 diag_vret(u32 r, int v);
void diag_trace(int where, int id);
/* (each a call: the hooks grow by a few instructions, not by an inline counter's address and arithmetic) */
#define DIAG_N(i)         diag_n(i)
#define DIAG_IF(c, i)     do { if (c) diag_n(i); } while (0)
#define DIAG_VRET(r, v)   diag_vret((r), (v))          /* r, kept as voice v's speed */
#define DIAG_BLOCK(brk)   diag_block(brk)
#define DIAG_TICK(ms)     diag_tick(ms)
#define DIAG_RET(x, n, i) diag_ret((x), (n), (i))     /* x, counted as i when below n (n = 0: a failure only) */
#define DIAG_TRACE(w, id) diag_trace((w), (id))
/* The settings counters (saves done / failed, loads, VARISPD / CHROMA.BIN invalid): only with DIAG_SETTINGS=1. Off in
   the diagnostics builds since format 2 (code space for the slot watch; they showed nothing wrong in two hardware
   runs): their places stay in the file, at 0. */
#ifndef DIAG_SETTINGS
#define DIAG_SETTINGS 0
#endif
#if DIAG_SETTINGS
#define DIAG_SAVE(w, ok)  do { if (w) diag_save(ok); } while (0)
#define DIAG_SET(i)       diag_n(i)
#else
#define DIAG_SAVE(w, ok)  ((void)0)
#define DIAG_SET(i)       ((void)0)
#endif
#else
#define DIAG_N(i)         ((void)0)
#define DIAG_IF(c, i)     ((void)0)
#define DIAG_VRET(r, v)   (r)
#define DIAG_BLOCK(brk)   ((void)0)
#define DIAG_TICK(ms)     ((void)0)
#define DIAG_SAVE(w, ok)  ((void)0)
#define DIAG_RET(x, n, i) (x)
#define DIAG_SET(i)       ((void)0)
#define DIAG_TRACE(w, id) ((void)0)
#endif
