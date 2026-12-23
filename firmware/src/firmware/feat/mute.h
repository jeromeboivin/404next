/* SP-404SX/A EXTRAfirmware: mute groups' state (one translation unit: included by extra.c) */
/* ------------------------------------------------------------------ mute groups (state) */
/* "MUT1" and per pad its mute group (0 = none, 1..10): saved verbatim as the start of MUTEGRP.BIN; the SHIFT + MARK
   menu: open, the pad it edits, a MARK release to take, display text; unsaved-change timer. */
struct mute { u32 magic; unsigned char g[120], open, pad, eat; char txt[4]; volatile int dirty; };
struct mute mute_st SECT(".mutedata");
static void mute_choke(int pad);
static void mute_show(void);
