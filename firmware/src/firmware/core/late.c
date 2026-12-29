/* 404Next: a pattern's high notes on time (one translation unit: included by extra.c).
   Roland's voice start makes two blocks of 4096 frames, puts the voice on, then makes two more. A long sample played high
   (a step's pitch, varispeed) needs the card for the second one, several reads: 25 ms late, two octaves up in stereo.
   The first one comes from the RAM head and what the feeder's set-up read, and lasts 93 ms. So a pattern's hit puts such
   a voice on after its first block: step_fill refuses the second (to Roland the sample has ended, and it makes no more),
   and step_go makes the second and the third as soon as the voice is on. The rest goes through the sample task's queue,
   so that no more is made there in one go than before. Every other start is as it was: slower ones, a pad played by hand,
   the notes of a POL bank. */
int chr_vstart(int ch, int pad, void *fd, u32 ret);
/* vstart_stub: chr_vstart, then whether this start is such a step's: vari_fill's own test for a note that gets past the
   first card buffer in its start, five blocks at most. The second buffer's load waits with the second block, unless
   the first one alone gets that far. */
NOINLINE int step_start(int ch, int pad, void *fd, u32 ret) {
    u32 r, lim = EARLY_ST;
    ch = chr_vstart(ch, pad, fd, ret);
    if (ret != VS_FRESH || !chr_late.go || OBJ_I(fd, O_CHUNKS) <= 2) return ch;
    r = chr_vratio(pad, OBJ_I(fd, O_VOICE), pad_ratio(pad));
    if (PAD_E(pad)[22] != 2) lim *= 2;                      /* mono: twice the frames in the same room */
    if (r <= lim) return ch;
    chr_late.fd = fd;
    chr_late.n = 0;
    chr_late.load = 0;
    if (r <= 5 * lim) {
        chr_late.load = (unsigned char)OBJ_I(fd, O_LOAD1);
        OBJ_I(fd, O_LOAD1) = 0;
    }
    return ch;
}
/* Every voice's fill (fill_fwd / fill_rev): pol_fill, but for the second block of such a start. */
NOINLINE int step_fill(void *obj, s16 *L, s16 *R, int *flag, int *frames, fillfn orig) {
    if (obj == chr_late.fd && ++chr_late.n == 2) return 0;
    return pol_fill(obj, L, R, flag, frames, orig);
}
/* The blocks step_fill refused, now that the voice is on. */
NOINLINE static void step_rest(char *fd) {
    int v = OBJ_I(fd, O_VOICE), n;
    char *pl = *(char *const *)(VOICES + 24 * v + 8);
    OBJ_I(pl, P_READY) = 0;                                 /* Roland counted the second one before asking for it */
    OBJ_I(pl, P_ENDED) = 0;
    pl[P_NEXT] = 1;
    if (chr_late.load) R_REFILL(fd);
    R_MKBLOCK(pl);
    R_MKBLOCK(pl);
    for (n = OBJ_I(pl, P_RING) - 3; n > 0; n--) R_QBLOCK(v);
}
/* chr_play: Roland's play_pad, and the rest of such a start. (Where the sample ended in its first block, or Roland
   refused the note, there is none.) */
NOINLINE int step_go(int kind, int pad, int vel) {
    int ret;
    char *fd;
    chr_late.go = kind == K_PTN;
    chr_late.fd = 0;
    ret = R_PLAYPAD(kind, pad, vel);
    fd = chr_late.fd;
    chr_late.fd = 0;
    chr_late.go = 0;
    if (fd && chr_late.n == 2) step_rest(fd);
    return ret;
}
