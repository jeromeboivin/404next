/* SP-404SX/A EXTRAfirmware: varispeed's state (one translation unit: included by extra.c) */
#define MODE_VARI 8
#define UNITY    0x10000u


extern const unsigned char vari_ratio_u8[128];

/* Persistent per-pad state, saved verbatim as VARISPD.BIN:
   "VSP1", then per pad: speed (knob position - 64, 0 = normal) and a fingerprint of the pad's sample. */
struct vtab { u32 magic; struct { s8 pos; unsigned char fp; } e[120]; };
struct vtab vari_tab SECT(".vbss");
volatile int vari_dirty_ms SECT(".vbss");      /* >0: unsaved change; counts ms since the last change */
/* Set by the PAD_INFO load hook; the next tick reads our file. Starts at 1 (stored in the image, not zeroed RAM)
   so the very first tick loads the file before anything could be written. */
volatile int vari_need_load __attribute__((section(".cavedata"))) = 1;
#define vari_pos_of(pad) (vari_tab.e[pad].pos)

struct vstate { s16 aL, aR, bL, bR; u32 ph; int nxt; };   /* nxt = expected cursor + 1; 0 = not running (cleared at the start) */
/* .vbss: vari_tab, vari_dirty_ms, vari_vs, vari_snap, in Roland's heap RAM with pan_tab and pan_gl (link.ld ram_lo ..
   ram_hi), cleared by the first tick past the UI guard (chop_tick); no voice starts before it (chr_play). */
struct vstate vari_vs[MAXV] SECT(".vbss");
