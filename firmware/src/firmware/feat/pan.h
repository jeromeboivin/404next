/* SP-404SX/A EXTRAfirmware: pan's state (one translation unit: included by extra.c) */
/* ------------------------------------------------------------------ pan (state) */
/* "PAN1" and per pad its pan, -50 (L50) .. 0 (centre) .. +50 (R50): saved verbatim as the start of PAN.BIN, the same
   shape as mute_st's start; unsaved-change timer. In Roland's heap RAM (.pandata, link.ld ram_lo .. ram_hi). */
struct pan { u32 magic; s8 v[120]; volatile int dirty; };
struct pan pan_tab SECT(".pandata");
#define MODE_PAN 10               /* TIME/BPM page: pan menu */
static void pan_open(struct page *p);
static void pan_show(void);
