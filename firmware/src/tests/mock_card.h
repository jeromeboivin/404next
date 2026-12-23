/* Host tests: a model of the Roland parts the settings and chop mode lean on (from test_chop.c): the PAD_INFO
   table and its pointers, the head buffers, the MARK command, the copy worker, Roland's PAD_INFO load and save,
   and a small card (8 files of up to 1,600 B). Then extra.c and ratio.c. A test may set card_busy (the card not
   ready), cr_fail (a path whose create fails) and on_close (called when a file written to is closed). The model
   is what the firmware does as traced in docs/DEV_NOTES.md; it is not the hardware. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static int prm[64], patt = 1200; static char shbuf[8]; static int shows;
static int mock_cur = 26, mock_bank = 2;
static int g(int id, int pad) { if (id == 52) return mock_cur; if (id == 53) return mock_bank; return prm[id]; }
static int dv(int a, int b) { return a / b; }
static int pt(void) { return patt * 10; }
static void sn(int n) {}
static void ss(const char *s, int f) { shows++; if ((unsigned long)s >= 0x0C080000 && (unsigned long)s < 0x0C140000) strcpy(shbuf, "OFF"); else strncpy(shbuf, s, 7); }
#define R_GET g
#define R_DIV dv
#define R_SHOWN sn
#define R_SHOWS ss
static short knobs[3];
#define KNOBPOS knobs
#define R_TEMPO pt
#define DEV
#define SECT(x)
#define CAVE
#define PERSIST
#define section(x) unused
/* ---- Roland's PAD_INFO table and its pointers */
static unsigned char padinfo[120 * 32] __attribute__((aligned(8)));
static unsigned char *padptr[120];
#define PADINFO ((const unsigned char *)padinfo)
#define PADPTR  padptr
#define PAD_E(pad) ((const unsigned char *)padptr[pad])
static void reset_entry(int pad) {                      /* Roland's 0x0C089BFC: the entry of an empty pad */
  unsigned *w = (unsigned *)(padinfo + pad * 32); unsigned char *e = padinfo + pad * 32;
  memset(e, 0, 32); w[0] = w[1] = w[2] = w[3] = 512; e[16] = 127; e[19] = 1; e[21] = 1; e[22] = 2;
}
static int resets[120];                                  /* entry resets that reached Roland's table */
static void orig_reset(int pad) { resets[pad]++; reset_entry(pad); }
/* ---- the card: our settings files, and the sample files (named after their pad) */
static char fname[8][40]; static unsigned char fdata[8][1600]; static int flen[8], fpos[8], fwrites, fw[8], fseq[8];
static int slot_of(const char *p) { for (int i = 0; i < 8; i++) if (!strcmp(fname[i], p)) return i; for (int i = 0; i < 8; i++) if (!fname[i][0]) { strcpy(fname[i], p); return i; } abort(); }
static void lk(int n) {}
static const char *cr_fail; static int card_busy; static void (*on_close)(int f); static int fwritten[8];
static int cr(const char *p) { if (cr_fail && !strcmp(p, cr_fail)) return -1; int s = slot_of(p); fwritten[s] = 1; flen[s] = 0; fpos[s] = 0; return s; }
static int op(const char *p, int m) { for (int i = 0; i < 8; i++) if (!strcmp(fname[i], p) && flen[i]) { fpos[i] = 0; return i; } return -1; }
/* a sample file (handle H(pad)): byte o is fbyte(pad, o); one file position per file (its buffers share the handle) */
static unsigned hpos[120]; static int creads, rd_fail;
static unsigned char fbyte(int pad, unsigned o) { return (unsigned char)(o * 7 + (o >> 11) + pad * 13); }
static int tseek(int f, int off, int a, int w) { if (f < 1000 || f >= 1120) abort(); hpos[f - 1000] = (unsigned)off; return 0; }
#define R_SEEK tseek
#define R_MEMCPY memcpy
static int opens[120];
/* Roland's reverse read 0x0C0D2AD8 (driver 0x0C0D845C, as traced): the n bytes ending one sector past the position,
   [pos + 512 - n, pos + 512), in file order; then pos -= n */
static int rrd(int f, void *b, int n) {
  unsigned char *d = b; int p = f - 1000;
  if (f < 1000 || p >= 120 || !opens[p]) return -1;
  creads++;
  for (int i = 0; i < n; i++) d[i] = fbyte(p, hpos[p] + 512 - n + i);
  hpos[p] -= n; return n;
}
#define R_RREAD rrd
static int rd(int f, void *b, int n) {
  if (f >= 1000) {                                        /* the sample files: only while some buffer has it open */
    unsigned char *d = b; int p = f - 1000;
    if (p >= 120 || !opens[p]) return -1;
    creads++; if (rd_fail && !--rd_fail) return -1;
    for (int i = 0; i < n; i++) d[i] = fbyte(p, hpos[p] + i);
    hpos[p] += n; return n;
  }
  int k = flen[f] - fpos[f]; if (k > n) k = n; if (k < 0) k = 0; memcpy(b, fdata[f] + fpos[f], k); fpos[f] += k; return k; }
static int wr(int f, const void *b, int n) { if (fpos[f] + n > 1600) abort(); memcpy(fdata[f] + fpos[f], b, n); fpos[f] += n; if (fpos[f] > flen[f]) flen[f] = fpos[f]; fwrites++; fw[f]++; fseq[f] = fwrites; return n; }
static char made[40]; static int mkd(const char *p) { strncpy(made, p, 39); return 0; }
static int cardok(void) { return !card_busy; }
static unsigned char smp[120];                           /* a sample file exists for this pad number */
static int bad_close;                                    /* (opens: handles open on each pad's file, 2 per buffer) */
#define H(pad) (1000 + (pad))                            /* a handle on the file of `pad` */
static void cl(int f) { if (f >= 1000) { if (f >= 1120 || opens[f - 1000] <= 0) bad_close++; else opens[f - 1000]--; } else if (f < 0 || f >= 8) bad_close++; else if (fwritten[f]) { fwritten[f] = 0; if (on_close) on_close(f); } }
#define R_LOCK lk
#define R_UNLOCK lk
#define R_CREATE cr
#define R_MKDIR mkd
#define R_OPEN op
#define R_READ rd
#define R_WRITE wr
#define R_CLOSE cl
#define R_CARDOK cardok
/* ---- Roland's head buffers. Filled from the points of the pad in the buffer (through the pointer table); a region
   shorter than a block, or a failed read, closes the buffer, and the close resets that pad's PAD_INFO entry. */
static unsigned char heads[120][90684] __attribute__((aligned(8)));
#define HEADBUF(p) (heads[p])
struct ld { int file; unsigned start, end; };            /* what a buffer holds: whose file, from where to where */
static struct ld held[120];
static int loads[120], fills[120], load_calls;
static void chop_reset(int pad, void (*orig)(int));
static int bufno(unsigned char *buf) { return (int)((buf - heads[0]) / 90684); }
static void r_close(unsigned char *buf) {                /* Roland's 0x0C08A880 */
  int *h = (int *)(buf + 90152);
  cl(h[0]); h[0] = -1; cl(h[1]); h[1] = -1;
  held[bufno(buf)].file = -1;
  chop_reset(buf[90168], orig_reset);                    /* its reset literal -> reset_stub -> chop_reset */
}
static void r_fillhead(unsigned char *buf) {             /* Roland's 0x0C08A8CC */
  const unsigned char *e = padptr[buf[90168]]; const unsigned *w = (const unsigned *)e;
  int *h = (int *)(buf + 90152), b = bufno(buf);
  if (h[0] < 1000) abort();                              /* Roland would seek / read on a closed handle */
  fills[b]++;
  if (w[3] - w[2] < (e[22] == 2 ? 4096u : 2048u) || w[2] == w[3]) { r_close(buf); return; }
  held[b].file = h[0] - 1000; held[b].start = w[2]; held[b].end = w[3];
  /* the feeders' fields: the head's end in the file (+90144, feeder +68) and the 24 KB card pieces after it (+90164) */
  *(unsigned *)(buf + 90144) = w[2] + 65536;
  *(unsigned *)(buf + 90164) = w[3] - w[2] > 90112 ? (w[3] - w[2] - 90112) / 24576 : 0;
}
static int path_opens[120], refused;                     /* opens by path, and those the file system refused */
static unsigned dend[120];                               /* a pad file's exact data end (0: smp x 100000) */
/* the FAT driver's open (0x0C0D6B74) asks its open-file table for the file (0x0C0DB59C: 0 found, -1 not) through
   its own literal -> isopen_stub -> chop_isopen; anything but -1 and the open fails with -5 */
static int chop_isopen(void *vol, unsigned cl, void *out, int (*orig)(void *, unsigned, void *));
static int mock_lookup(void *vol, unsigned cl, void *out) { return opens[cl] ? 0 : -1; }
static int r_loadpad(unsigned char *buf, int pad) {      /* Roland's 0x0C08AAEC: the file named after `pad` */
  int *h = (int *)(buf + 90152), b = bufno(buf);
  load_calls++; loads[b]++;
  if (h[0] >= 0) abort();                                /* Roland doesn't close what the buffer had open */
  buf[90168] = (unsigned char)pad;
  if (!smp[pad]) { h[1] = -1; return 0; }
  path_opens[pad]++;
  if (chop_isopen(0, (unsigned)pad, 0, mock_lookup) != -1) { refused++; h[1] = -5; return 0; }   /* open already */
  h[1] = H(pad); opens[pad]++;
  h[0] = H(pad); opens[pad]++;
  if (*(const unsigned *)(padptr[pad] + 4) != (dend[pad] ? dend[pad] : smp[pad] * 100000u)) { r_close(buf); return 0; }   /* "header check" */
  r_fillhead(buf);
  return 1;
}
#define R_LOADPAD  r_loadpad
#define R_FILLHEAD r_fillhead
static int posts, queued;                                /* the MARK command, posted with our argument */
static void postmark(int unused, int arg) { posts++; if (arg == 0x4348) queued++; }
#define R_POSTMARK postmark
#include "mock_chr.h"
static unsigned char playing[120]; static int stopped[120];
static int multi_playing(int pad) { return pad >= 0 && pad < 120 && playing[pad]; }
static void multi_stop(int pad, int how) { if (pad >= 0 && pad < 120) { playing[pad] = 0; stopped[pad]++; } }
static int mock_ui = 1;                                  /* the first page has been shown */
static const void *mock_shown;                           /* another page object shown instead (0: mock_page) */
#undef CURPAGE
#define CURPAGE (mock_shown ? mock_shown : mock_ui ? (const void *)mock_page : (const void *)0)
#undef R_PLAYING
#undef R_STOPPAD
#define R_PLAYING multi_playing
#define R_STOPPAD multi_stop
#include "extra.c"
#include "ratio.c"
static unsigned mock_ratio_now(int pad) { return chr_ratio(pad, pad_ratio(pad)); }

/* the file a pad's buffer plays (-1: nothing loaded) */
static int hf(int p) { return ((int *)(heads[p] + 90152))[0] >= 0 ? held[p].file : -1; }
static int fails = 0;
#define CHECK(c, what) do { int ok_ = (c); printf("%s: %s\n", ok_ ? "ok  " : "FAIL", what); if (!ok_) fails++; } while (0)
static const char *CPATH = "/ROLAND/SP-404SX/SMPL/CHOP.BIN";
static int file_of(const char *p) { for (int i = 0; i < 8; i++) if (!strcmp(fname[i], p) && flen[i]) return i; return -1; }
/* ---- the play page */
static int pevs; static struct event last; static int pev_orig(void *page, struct event *e) { pevs++; last = *e; return 0; }
static int ev(int type, int id, int val) { struct event e = { type, (unsigned char)id, (signed char)val }; int n = pevs; mock_page[0] = VT_PLAY; mute_page_event(0, &e, pev_orig); return pevs > n; }
static int btn(int id, int val) { if (id == BTN_MARK) mock_mark = val; return ev(0, id, val); }
static int knob(int id, int val) { return ev(1, id, val); }
static void open_menu(int pad) { mock_cur = pad; mock_bank = pad / 12; mock_shift = 1; btn(BTN_MARK, 1); mock_shift = 0; btn(BTN_MARK, 0); }
static void confirm(void) { btn(BTN_REC, 1); btn(BTN_REC, 0); }
static int pg_none(void *page) { return 0; }
static void refresh(void) { mute_page_refresh(0, pg_none); }
/* the note handler's play request for a pad (kind 6 panel, 3 MIDI, 2 pattern): 1 if it reached Roland's request */
static int req(int kind, int pad) { int n = mock_reqs; chr_request(0, kind, pad, 100); return mock_reqs > n; }
/* ---- the sample task: Roland's MARK command handler, and one background tick */
static int marks; static int orig_mark(unsigned char *e) { marks++; return 7; }
static int cmds;
static void run_cmds(void) { while (queued) { unsigned char e[16] = { 0xA4, 6, 0, 13, 0, 0, 0x43, 0x48 }; queued--; cmds++; chop_cmd(e, orig_mark); } }
static int ticks_run;                                    /* ticks so far (a test's log counts by it) */
static void tick(void) { ticks_run++; chop_tick(0, 100); }
static void work(int n) { while (n--) { tick(); run_cmds(); } }             /* n ticks, each followed by its command */
/* ---- a card with samples: pad p of length len * 100000 bytes (+ header), stereo WAV, its own points */
static unsigned char snap[120 * 32];
static void sample(int pad, int len, unsigned start, unsigned end, int ch) {
  unsigned *w = (unsigned *)(padinfo + pad * 32); unsigned char *e = padinfo + pad * 32;
  reset_entry(pad); smp[pad] = (unsigned char)len;
  w[1] = len * 100000u; w[2] = start ? start : 512; w[3] = end ? end : w[1]; e[22] = (unsigned char)ch; e[18] = 1; e[19] = 0; e[16] = 100;
  ((unsigned *)e)[6] = 1200 + pad;
}
/* Roland's PAD_INFO load (command 18): every pointer back on the table, every buffer loaded from its own file */
static void roland_load(void) {                         /* (the card (re)mounted: every handle is gone first) */
  for (int p = 0; p < 120; p++) {
    int *h = (int *)(heads[p] + 90152);
    padptr[p] = padinfo + p * 32;
    if (h[0] >= 0) { cl(h[0]); cl(h[1]); } h[0] = h[1] = -1; held[p].file = -1;
  }
  for (int p = 0; p < 120; p++) if (!r_loadpad(heads[p], p)) reset_entry(p);
  vari_need_load = 2;                                    /* load_stub */
}
static void new_card(void) {
  memset(fname, 0, sizeof fname); memset(flen, 0, sizeof flen); memset(smp, 0, sizeof smp); memset(opens, 0, sizeof opens);
  memset(heads, 0, sizeof heads);
  for (int p = 0; p < 120; p++) { reset_entry(p); padptr[p] = padinfo + p * 32; ((int *)(heads[p] + 90152))[0] = ((int *)(heads[p] + 90152))[1] = -1; held[p].file = -1; }
  /* bank C (pads 24..35): 24, 26, 27, 29, 31 hold samples; 26 is the source in most cases */
  sample(24, 3, 0, 0, 2); sample(26, 20, 4096 + 512, 1600512, 2); sample(27, 5, 0, 0, 1); sample(29, 7, 0, 0, 2); sample(31, 9, 0, 0, 2);
  sample(2, 4, 0, 0, 2); sample(50, 12, 0, 0, 2); sample(55, 6, 0, 0, 2); sample(84, 5, 0, 0, 2);
  roland_load(); work(3);
  memcpy(snap, padinfo, sizeof snap);
  memset(resets, 0, sizeof resets); memset(stopped, 0, sizeof stopped); bad_close = 0;
}
static int table_same(void) { return !memcmp(snap, padinfo, sizeof snap); }
static int no_resets(void) { for (int p = 0; p < 120; p++) if (resets[p]) return 0; return 1; }
/* every handle is one a loaded buffer holds: 2 per buffer, on the file the buffer plays */
static int handles_ok(void) {
  int want[120] = { 0 };
  for (int p = 0; p < 120; p++) { int *h = (int *)(heads[p] + 90152); if (h[0] >= 0) { if (h[0] != h[1] || hf(p) != h[0] - 1000) return 0; want[h[0] - 1000] += 2; } }
  return !memcmp(want, opens, sizeof want) && !bad_close;
}
static int own(int p) {                                  /* pad p is its own pad again: pointer, buffer */
  const unsigned *w = (const unsigned *)(padinfo + p * 32);
  if (padptr[p] != padinfo + p * 32) return 0;
  if (!smp[p]) return hf(p) < 0;
  return hf(p) == p && held[p].start == w[2] && held[p].end == w[3] && heads[p][90168] == p;
}
/* the slot of a chopped bank, in our table or in a copy of CHOP.BIN (0: not chopped) */
static struct chop *slot_in(struct chopf *f, int bank) { for (int s = 0; s < CHOP_SLOTS; s++) if (f->s[s].on && f->s[s].bank == bank) return &f->s[s]; return 0; }
static struct chop *cb(int bank) { return slot_in(&chop_tab, bank); }
static int nchopped(void) { int k = 0; for (int s = 0; s < CHOP_SLOTS; s++) k += chop_tab.s[s].on != 0; return k; }
static int todo_left(void) { return (chop_st.todo[0] | chop_st.todo[1] | chop_st.todo[2] | chop_st.todo[3]) != 0; }
static struct chopf cfile;
static struct chopf *card_chop(void) { memcpy(&cfile, fdata[file_of(CPATH)], sizeof cfile); return &cfile; }
/* pads first..first+n-1 are the n equal slices of src's region; the pads above are their own */
static int sliced(int src, int n) {
  const unsigned *sw = (const unsigned *)(snap + src * 32); const unsigned char *se = snap + src * 32;
  int first = src / 12 * 12; unsigned a = sw[2], len = (sw[3] - sw[2]) / n; struct chop *t = cb(src / 12);
  if (!t || !(chop_st.ready >> (t - chop_tab.s) & 1) || t->src != src || t->n != n) return 0;
  for (int i = 0; i < n; i++) {
    int p = first + i; const unsigned char *e = padptr[p]; const unsigned *w = (const unsigned *)e;
    if (e != t->sh[i]) return 0;
    if (w[0] != sw[0] || w[1] != sw[1] || w[2] != a || (i == n - 1 ? w[3] != sw[3] : (w[3] - a > len + 4 || w[3] - a + 4 < len)) || (w[2] - sw[2]) % 4) return 0;
    if (e[16] != se[16] || e[17] != se[17] || e[18] != 0 || e[19] != se[19] || e[20] != se[20] || e[21] != se[21] || e[22] != se[22] || e[23] != se[23] || w[6] != sw[6] || w[7] != sw[7]) return 0;
    if (hf(p) != src || held[p].start != w[2] || held[p].end != w[3] || heads[p][90168] != p) return 0;
    a = w[3];
  }
  for (int p = first + n; p < first + 12; p++) if (!own(p)) return 0;
  return 1;
}
static void chop(int pad, int n) { open_menu(pad); knob(1, 64); knob(2, (n - 2) * 127 / 10); confirm(); }
static void copy_roland_save(void) {                     /* Roland's PAD_INFO save: its table check, then the write */
  for (int p = 0; p < 120; p++) padptr[p] = padinfo + p * 32;   /* 0x0C089C44 */
  chop_repoint();                                              /* reval_stub */
}
static int job_calls; static int job_ok(void) { job_calls++; return 0; }
/* Roland's copy worker (0x0C087A64), as traced: the pads from params 60 / 61; the file names from the pad numbers
   (0x0C0953FC, through the worker's own literal -> path_stub -> chop_cpath); the source's entry read through the
   pointer table; both head buffers closed (each close resets its pad's entry by number); both entries = the
   source's; the source's file opened by name (refused while anything has it open), copied; PAD_INFO saved; both
   pads loaded again. 0 = done. */
static int mock_pathfn(char *buf, int pad) { *(int *)buf = pad; return 0; }
static void roland_close(int pad) { if (hf(pad) >= 0 || ((int *)(heads[pad] + 90152))[0] >= 0) r_close(heads[pad]); else chop_reset(heads[pad][90168], orig_reset); }
static int job_copy_roland(void);
static int probe_pad = -1, probe_seen = 7;                /* the driver's answer for a file open already, mid-copy */
static int job_probe(void) { probe_seen = chop_isopen(0, (unsigned)probe_pad, 0, mock_lookup); return job_copy_roland(); }
static int job_copy_roland(void) {
  int a = prm[60], b = prm[61], fa; char pa[8]; unsigned char ea[32];
  chop_cpath(pa, a, mock_pathfn); fa = *(int *)pa;
  memcpy(ea, padptr[a], 32);
  heads[a][90168] = (unsigned char)a; heads[b][90168] = (unsigned char)b;
  roland_close(a); roland_close(b);
  memcpy(padptr[a], ea, 32); memcpy(padptr[b], ea, 32);
  if (!smp[fa] || opens[fa]) return 1;
  smp[b] = smp[fa];
  copy_roland_save();
  r_loadpad(heads[a], a); r_loadpad(heads[b], b);
  return 0;
}
static int erased = -1; static void orig_erase(int pad) { erased = pad; }
