/* SP-404SX/A EXTRAfirmware: chromatic poly (POL banks): the card reads and fill breaks of POL notes, a POL bank's cache
   (one translation unit: included by extra.c) */
/* Built like the audio path (core/audio.c): plain -Os, as hardware-tested. */
#pragma GCC push_options
#pragma GCC optimize ("optimize-sibling-calls", "move-loop-invariants", "tree-ch", "code-hoisting", "if-conversion")
/* Forward feeders' card read (rd_stub, through their literal 0x0C091498; r8 = the feeder): two voices of one pad share
   its file handle, and Roland reads on from the handle's position, so a POL source's feeder first seeks to its own next
   chunk (+68 card part start, +12 chunks read, 24 KB each). Every other pad: Roland's read as it was. */
NOINLINE void chr_rseek(void *fd) {
    int b = chr_srcbank(OBJ_I(fd, O_PAD));
    if (b >= 0 && POL(b)) R_SEEK(OBJ_I(fd, O_HANDLE), OBJ_I(fd, O_CARD) + 24576 * OBJ_I(fd, O_CREAD), 0, 0);
}
#pragma GCC pop_options
/* rd_stub: the forward feeders' card read (Roland's 0x0C0D2A80(handle, buffer, bytes), f = the feeder). A POL
   source's note: its piece from the bank's cache if it holds it (chop.c, test build E2), else its own seek first. */
int pol_serve(int b, void *f, void *dst, u32 off, int n);
/* fill_stub, after each block Roland's block-fill drain 0x0C094DF4 makes (its loop runs until its queue is empty): 1 =
   leave the drain now, the rest of the queue for the next pass, event 2048 (blocks to make) raised for the sample task
   again as Roland's own queueing does (0x0C094B3C). When:
   - Called from the main loop (its return address, pr = 0x0C095238), which handles notes and releases only after it:
     after each POL note's block. The notes then get their turn after every POL block.
   - Called inside a voice's start (0x0C094E84, before the voice is made anew: none of its blocks may be left) or a
     feeder's card read (0x0C094E78): once the blocks that waited when it had made its first one are made. New ones come
     in meanwhile, and under heavy POL load faster than they are made: Roland's loop then never ended, no release was
     heard any more, and the notes played on for good (404Next 3.10; seen on the SP-404A). */
NOINLINE int chr_fillbrk(unsigned pr) {
    int f = chr_pblk, w = BLKQ[0] + 1, r = BLKQ[1] + 1;      /* + 1: 0 is "no limit yet" in chr_blim */
    chr_pblk = 0;
    if (pr != DRAIN_MAIN) {
        f = chr_blim;
        if (!f || w == r) chr_blim = f = w == r ? 0 : w;     /* the first block; or the last: the loop ends by itself */
        f = f == r;
        if (f) chr_blim = 0;
    }
    if (!f) { DIAG_BLOCK(0); return 0; }
    R_EVSET(1, 2048);
    DIAG_BLOCK(1);
    return 1;
}
NOINLINE int chr_rread(int fd, void *dst, int n, void *f) {
    int b = chr_srcbank(OBJ_I(f, O_PAD));
    if (b >= 0 && POL(b) && pol_serve(b, f, dst, OBJ_I(f, O_CARD) + 24576 * OBJ_I(f, O_CREAD), n)) return n;
    chr_rseek(f);
    return DIAG_RET(R_READ(fd, dst, n), 0, DC_RD_SHORT);   /* (a failure: short reads are a sample's end) */
}
/* Test build E3: the reverse classes' seek 0x0C0D2DD4(handle, offset, 0, 0) and reverse read 0x0C0D2AD8(handle,
   buffer, n), both through rvio_stub on their literals (f = the feeder; a seek comes as n = 0, its offset in dst).
   Roland's reverse read reads [pos + 512 - n, pos + 512) and moves the file's one position back by n, which a POL
   source's notes share. So a POL source's reverse note keeps its own position (chr_vpos, by voice): its seek only sets
   it; its read takes those bytes from the cache, or seeks the handle to its position first and reads. Any other pad:
   Roland's calls. */
u32 chr_vpos[MAXV] SECT(".vbss");
NOINLINE int chr_rvio(int fd, void *dst, int n, void *f) {
    int b = chr_srcbank(OBJ_I(f, O_PAD)), v = OBJ_I(f, O_VOICE);
    u32 q;
    if (b < 0 || !POL(b) || (unsigned)v >= MAXV) return n ? DIAG_RET(R_RREAD(fd, dst, n), 0, DC_RV_SHORT) : R_SEEK(fd, (int)dst, 0, 0);
    q = chr_vpos[v];
    if (!n) { chr_vpos[v] = (u32)dst; return 0; }
    chr_vpos[v] = q - n;
    if (pol_serve(b, f, dst, q + 512 - n, n)) return n;
    R_SEEK(fd, (int)q, 0, 0);
    return DIAG_RET(R_RREAD(fd, dst, n), n, DC_RV_SHORT);
}
/* ---- a POL bank's cache (chromatic poly, test build E1). A note of a long sample at a high pitch reads several
   24 KB card pieces at once (the feeders' card buffers, DEV_NOTES "Issue #1"); a chord of them is more than the card
   can deliver. So in a POL bank the source's pieces after its head (from the file offset +90144 holds, feeder +68)
   are kept in the bank's other 11 head buffers, which a POL bank doesn't play anyway: 3 pieces each, in the 64 KB head
   area (+4, +24580) and the 24 KB tail area (+65548); Roland's fields around them stay as they are. At most 33 pieces
   (811,008 bytes: ~9 s mono, ~4.5 s stereo after the head). The 11 pads are unloaded as chop mode unloads a slice's
   pad (their entries and files untouched) and loaded again by chop mode's steps when the bank gives them back.
   Everything runs in the sample task, one step per command: take the pads, then one pad's 3 pieces per step (one
   seek, 3 reads on the source's handle; POL notes seek before each read of theirs, chr_rseek). */
#define POL_MAX 33
#define PIECE   24576
static const int pol_off[3] SECT(".rodata.chop") = { 4, 24580, 65548 };
/* Where piece k of bank b's cache is: pad k / 3 of the bank ((k * 43) >> 7 for k < 33), skipping the source. 0 while
   Roland has that pad loaded (it may have written the buffer: sampling, a copy, a card load), until the step takes it
   back and refills. */
NOINLINE unsigned char *pol_piece(int b, int k) {
    int j = (k * 43) >> 7;
    unsigned char *h = HEADBUF(b * 12 + j + (j >= pol_c[b].src - 1 - b * 12));
    return *(const int *)(h + HB_FILE) >= 0 ? 0 : h + pol_off[k - 3 * j];
}
/* One of a POL bank's 11 pads whose buffers hold its cache. */
NOINLINE static int pol_kept(int pad) {
    const struct pcache *c;
    if ((unsigned)pad >= 120) return 0;
    c = &pol_c[chr_bankof(pad)];
    return c->taken && pad + 1 != c->src;
}
/* take: the bank's pads but the source's (src = pad + 1) unloaded for the cache; else unloaded and queued for loading
   (given back; an unloaded one only queued). Nothing cached yet either way. */
NOINLINE static void pol_set(int b, int src, int take) {
    struct pcache *c = &pol_c[b];
    int p;
    for (p = b * 12; p < b * 12 + 12; p++)
        if (p + 1 != src) {
            chop_unload(p);
            if (take) TODO(p) &= ~TBIT(p);
        }
    c->taken = (unsigned char)take; c->src = (unsigned char)src; c->n = 0;
}
/* 1: some bank's cache has work to do; act (the sample task): do one step of it. A bank wants a cache while it is
   chromatic, POL, not chopped, and its source is loaded with card pieces. A taken bank gives its pads back when it
   no longer wants one (or for another source), and takes them anew when Roland loaded one of them (sampling, a card
   load). The cache starts over when the source's handle, head end or piece count changed (points edited, another
   sample); a failed read ends it where it is. Without act nothing is changed (the tick asks from another task). */
NOINLINE static int pol_step(int act) {
    int b, p, k;
    for (b = 0; b < 10; b++) {
        struct pcache *c = &pol_c[b];
        int s = chr_tab.b[b].src, bad = 0, fd = -1, want = 0;
        u32 base = 0, cnt = 0, first = 0;
        if (s && POL(b) && chop_find(b) < 0) {
            const unsigned char *h = HEADBUF(s - 1);
            fd = *(const int *)(h + HB_FILE);
            base = *(const u32 *)(h + HB_BASE); cnt = *(const u32 *)(h + HB_CNT);
            want = fd >= 0 && cnt;
            if (PAD_E(s - 1)[20] && cnt > POL_MAX) first = cnt - POL_MAX;   /* REVERSE: the pieces before the tail */
        }
        if (c->taken) {
            for (p = b * 12; p < b * 12 + 12; p++)
                if (p + 1 != c->src && *(const int *)(HEADBUF(p) + HB_FILE) >= 0) bad = 1;
            if (bad || !want || c->src != s) {
                if (act) pol_set(b, want ? s : c->src, want);
                return 1;
            }
        } else {
            if (!want) continue;
            if (act) pol_set(b, s, 1);
            return 1;
        }
        if (c->fd != fd || c->base != base || c->cnt != cnt || c->first != first) {
            if (!act) return 1;
            c->fd = fd; c->base = base; c->cnt = cnt; c->first = (unsigned short)first; c->n = 0;
            c->lim = (unsigned char)(cnt < POL_MAX ? cnt : POL_MAX);
        }
        if (c->n < c->lim) {
            if (!act) return 1;
            k = c->n;
            R_SEEK(fd, base + PIECE * (first + k), 0, 0);
            for (p = 0; p < 3 && k < c->lim; p++, k++) {
                unsigned char *d = pol_piece(b, k);
                if (!d || R_READ(fd, d, PIECE) != PIECE) { DIAG_IF(d, DC_CACHE_SHORT); c->lim = (unsigned char)k; break; }
            }
            c->n = (unsigned char)k;
            return 1;
        }
    }
    return 0;
}
/* A POL source's note reads n bytes of its file from offset off (chr_rread: forward, a whole piece; chr_rvread:
   reverse, a piece or part of one): copied from the cache instead, if they lie inside one filled piece, the note
   reads with the cache's file handle and head end (a note started before the source's points were edited keeps
   reading the old points' data, the cache only until it starts over), and the piece's pad isn't Roland's again.
   The piece: r / 24576 = (r >> 13) / 3 = ((r >> 13) * 171) >> 9 for r < 33 pieces. 1: served. */
NOINLINE int pol_serve(int b, void *f, void *dst, u32 off, int n) {
    const struct pcache *c = &pol_c[b];
    u32 r = off - c->base - (u32)PIECE * c->first;
    int j;
    unsigned char *s;
    if (!c->taken || OBJ_I(f, O_HANDLE) != c->fd || (u32)OBJ_I(f, O_CARD) != c->base || r >= (u32)PIECE * c->n) return 0;
    j = (int)(((r >> 13) * 171) >> 9);
    r -= (u32)PIECE * j;
    if (r + n > PIECE || !(s = pol_piece(b, j))) return 0;
    R_MEMCPY(dst, s + r, n);
    return 1;
}
/* ---- POL banks: the source's voices, one per note (Roland's slots; DEV_NOTES "Chromatic poly") */
/* chr_vfind, chr_vstop, chr_vstart: in stubs.S by hand on the unit (POL_ASM: GCC's code for them didn't fit); these C
   versions are the reference the host tests run, and the hand-written ones follow them line for line. */
#ifdef POL_ASM
int chr_vfind(int src, int pitch, int key);
void chr_vstop(int pad, int v, int how);
_Static_assert(__builtin_offsetof(struct chr, tpad) == 38 && __builtin_offsetof(struct chr, tpitch) == 39 &&
               __builtin_offsetof(struct chr, tkey) == 40 && __builtin_offsetof(struct pvoice, vel) == 3 &&
               sizeof(struct pvoice) == 4, "stubs.S: chr_st / chr_pv layout");
_Static_assert(sizeof(struct chr) == 52, "chr_st is image data before chr_tab, which the audio path addresses: no growth");
#else
/* The voice of source pad src playing now (a slot of Roland's playing list with the pad) whose note is `pitch`
   (key 0), or that key pad + 1 `key` started; -1: none. */
NOINLINE static int chr_vfind(int src, int pitch, int key) {
    const unsigned char *s = SLOTS, *e = s + 32 * MAXV;
    const struct pvoice *t;
    for (; s < e; s += 32) {
        if (s[15] != 3 || *(const s16 *)(s + 12) != src) continue;
        t = &chr_pv[s[23] & 15];
        if (t->pad == src + 1 && (key ? t->key == key : t->pitch == pitch)) return s[23];
    }
    return -1;
}
/* Stop voice v of pad: Roland's stop (0x0C084400) for that voice only (its per-slot steps, then the stopping lists'
   upkeep); the pad's LED (and MARK's pad) only goes off with its last voice. */
NOINLINE static void chr_vstop(int pad, int v, int how) {
    unsigned char *s = SLOTS, *e = s + 32 * MAXV;
    for (; s < e; s += 32)
        if (s[15] == 3 && *(s16 *)(s + 12) == pad && s[23] == v) {
            if (!s[22]) R_VSTOP((void *)(VOICES + 24 * v), pad, how);
            R_LMOVE(s, 7);
            R_SRESET(s);
            if (*CURV == (signed char)s[14]) *CURV = -1;
        }
    R_VFREE(7);
    R_VFREE2();
    if (!R_PLAYING(pad)) R_PADLED(pad, 0);
}
#endif
