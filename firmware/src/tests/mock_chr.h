/* Mocks for the Roland functions and RAM used by chromatic mode (include before extra.c).
   They model what matters on hardware: Roland's play request drops pads with no sample loaded before starting
   anything, starting a voice already renders its first audio blocks (at the pitch vari_fill computes then), and a
   playing loop pad (gate off) only stops when it is pressed again. */
struct event;
static unsigned mock_page[3] = { 0x0C12E044u, 0, 0 };        /* page shown: vtable, -, state */
static int mock_fwdmode, mock_held, mock_shift, mock_relpad = -2, mock_msgs;
static unsigned char mock_loaded[120];                       /* pads with a sample (play request check) */
static int mock_play_kind, mock_play_pad = -2, mock_reqs, mock_req_kind;
static unsigned mock_attack = 0;                             /* speed of the first block of the last voice */
static const char *mock_msg;
static unsigned mock_ratio_now(int pad);                     /* vari_fill's speed for a new voice of `pad` */
static int chr_play(int kind, int pad, int vel);
static int mock_playing = -1, mock_loop, mock_gate, mock_stops, mock_vfree; /* the pad sounding; source loop/gate */
static int mock_playpad(int kind, int pad, int vel) {        /* Roland: stop the pad if playing (a loop pad with gate
                                                                off only stops), else start it and fill it */
  mock_play_kind = kind;
  if (mock_playing == pad) { mock_playing = -1; if (mock_loop && !mock_gate) { mock_play_pad = -3; return 1; } }
  mock_play_pad = pad; mock_playing = pad; mock_attack = mock_ratio_now(pad); return 1;
}
static int mock_isplaying(int pad) { return mock_playing == pad; }
static void mock_stoppad(int pad, int how) { if (mock_playing == pad) mock_playing = -1; mock_stops++; }
static void mock_vfree_fn(int n) { mock_vfree += n == 7; }
static void mock_vfree2_fn(void) { mock_vfree += 10; }
static int mock_playreq(void *q, int kind, int pad, int vel) {   /* Roland: loaded check, then start via its pointer */
  mock_reqs++; mock_req_kind = kind; mock_play_pad = -2;
  if (pad < 0 || pad >= 120 || !mock_loaded[pad]) return 0;
  return chr_play(kind, pad, vel);
}
static void mock_rel(int pad) { mock_relpad = pad; }
static int mock_mark;                                        /* MARK held */
static unsigned mock_pads;                                   /* panel pads held: bit n: button n + 1 */
static int mock_held_fn(int id) { return id == 40 ? mock_held : id == 20 ? mock_shift : id == 36 ? mock_mark : id >= 1 && id <= 12 ? (int)(mock_pads >> (id - 1) & 1) : 0; }   /* TIME/BPM, SHIFT, MARK */
static void mock_msg_fn(const char *s) { mock_msg = s; mock_msgs++; }
#define R_PLAYREQ mock_playreq
#define R_PLAYPAD mock_playpad
#define R_PLAYING mock_isplaying
#define R_STOPPAD mock_stoppad
#define R_VFREE   mock_vfree_fn
#define R_VFREE2  mock_vfree2_fn
#define R_RELPAD  mock_rel
#define R_HELD    mock_held_fn
#define R_MSG     mock_msg_fn
#define CURPAGE   ((const void *)mock_page)
#define FWDMODE   mock_fwdmode
#define REQOBJ    ((void *)0)
static int mock_kicks; static int mock_kick(void) { mock_kicks++; return 0; }   /* Roland: armed sampler starts */
#define R_SMPKICK mock_kick
static int kind_ok = 1, kind_asked;                         /* Roland: may a note of this kind play on this page? */
static int mock_kindok(int kind) { kind_asked = kind; return kind_ok; }
#define R_KINDOK mock_kindok
static int mock_setpage_slot = -1; static void mock_setpage(void *mgr, int slot) { mock_setpage_slot = slot; }
#define R_SETPAGE mock_setpage
static int mock_holdst[120];                                 /* Roland's HOLD state per pressed pad (3 = latched) */
#define HOLDST    mock_holdst
static unsigned mock_pmask[10];                              /* Roland: per bank, pads with a voice playing */
static unsigned mock_pmask_fn(int b) { return mock_pmask[b]; }
#define R_PMASK   mock_pmask_fn
static int er_padnote(int bank, int idx, unsigned char *ch, unsigned char *note) {   /* Roland's 0x0C0F1658 */
  int pad = 12 * bank + idx;
  *ch = pad >= 60; *note = (unsigned char)(pad < 60 ? pad + 47 : pad - 13);
  return 0;
}
#define R_PADNOTE er_padnote
static int mock_erarels, mock_erarel_bank;                   /* Roland's 0x0C0C82D4: the record page lets go of its pads */
static void mock_erarel(void *page, int bank) { mock_erarels++; mock_erarel_bank = bank; }
#define R_ERAREL  mock_erarel
#define CHR(n)    __attribute__((noinline))
#define MUTE(n)   __attribute__((noinline))
static int mock_led[70];                                     /* Roland's LEDs: 0 off, 1 on, 2 blink */
static void mock_led_fn(int led, int v) { if (led >= 0 && led < 70) mock_led[led] = v; }
#define R_LED     mock_led_fn
#ifndef MOCK_VOICES                                          /* POL's view of Roland's voice slots: none playing here */
static unsigned char mock_slots[12 * 32]; static signed char mock_curv = -1;   /* (test_poly models them) */
static void mock_vstop(void *vo, int pad, int how) {}
static void mock_lmove(void *s, int list) {}
static void mock_sreset(void *s) {}
static void mock_padled(int pad, int on) {}
#ifndef R_SEEK                                               /* (test_chop models the files) */
static int mock_seek(int h, int off, int a, int w) { return 0; }
#define R_SEEK    mock_seek
#endif
#define R_PLAYNS  mock_playpad
#define R_VSTOP   mock_vstop
#define R_LMOVE   mock_lmove
#define R_SRESET  mock_sreset
#define R_PADLED  mock_padled
#define SLOTS     mock_slots
#define CURV      (&mock_curv)
#endif
/* Roland's heap RAM: one range on the unit (link.ld ram_lo .. ram_hi), separate objects here */
#define RAM_CLEAR() (memset(&chop_tab, 0, sizeof chop_tab), memset(&vari_tab, 0, sizeof vari_tab), memset(vari_vs, 0, sizeof vari_vs), \
                     memset(vari_snap, 0, sizeof vari_snap), vari_dirty_ms = 0, memset((void *)&pan_tab, 0, sizeof pan_tab), \
                     memset(pan_gl, 0, sizeof pan_gl), memset(pol_c, 0, sizeof pol_c))
#ifndef R_REFILL                                            /* Roland's card refill: nothing streams here */
static int mock_refill(void *feeder) { return 1; }           /* (test_stream models it) */
#define R_REFILL mock_refill
#endif
