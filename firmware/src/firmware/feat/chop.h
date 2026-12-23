/* SP-404SX/A EXTRAfirmware: chop mode's state (one translation unit: included by extra.c) */
#define CHOP_MAGIC 0x43485031u    /* "CHP1" */
#define CHOP_ARG   0x4348         /* our MARK command argument; Roland's are 1 (pressed) and 0 (released) */
#define CHOP_MIN   2048           /* shortest slice, in 4-byte units (46 ms stereo, 93 ms mono) */

/* One chopped bank (on = 0: a free slot): the bank, the source pad and its sample's fingerprint, the number of
   slices; the slices' pads' own speed / mute group / pan, the slices' ones, and the slices' entries. */
#define CHOP_SLOTS 3
struct chop {
    unsigned char on, bank, src, n;
    unsigned char fp, r[3];
    s8 real[3][12], cur[3][12];
    unsigned char sh[12][32];
};
/* Saved verbatim as CHOP.BIN, with a checksum behind it. */
struct chopf {
    u32 magic;
    struct chop s[CHOP_SLOTS];
};
struct chopf chop_tab SECT(".chopram");
/* Not saved (in the image: all 0 at power-on). The menu: the knob last turned (0 the mute group, 1 CTRL 2, 2
   CTRL 3), what CTRL 2 / CTRL 3 are set to, and whether either was turned since it opened. The request (go: 1 =
   r_mode / r_n / r_src from the menu, 2 = the table read from the card). ready: the slots whose slices' entries are in
   place (bit s). posted: ticks since the command was posted (0: none on its way). guard: a slice's head buffer is
   being loaded. init: chop_tab cleared. todo: pads whose head buffers are still to load (bit p & 31 of todo[p >> 5]).
   early: a bank was just chopped (CHOP.BIN goes to the card before the other files). */
struct chops {
    unsigned char mk, m_mode, m_n, go, r_mode, r_n, r_src, ready, posted, guard, init, turned;
    unsigned char need, early;          /* need: Roland (re)loaded PAD_INFO, CHOP.BIN is to be read */
    unsigned char cfrom, cto;           /* a slice being copied: its pad + 1 (0: none), its source's pad */
    u32 todo[4], sum;
    volatile int dirty;
};
struct chops chop_st SECT(".chopdata");
#define TODO(p) chop_st.todo[(p) >> 5]
#define TBIT(p) (1u << ((p) & 31))
