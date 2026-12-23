/* SP-404SX/A EXTRAfirmware: the voice start's C side (one translation unit: included by extra.c) */
/* Built like the audio path (core/audio.c): plain -Os, as hardware-tested. */
#pragma GCC push_options
#pragma GCC optimize ("optimize-sibling-calls", "move-loop-invariants", "tree-ch", "code-hoisting", "if-conversion")
/* Voice start (vstart_stub, Roland's 0x0C0963AC with r5 = the pad's channels): the channels to start it with. */
NOINLINE int pan_channels(int ch, int pad) {
    return ch == 1 && (unsigned)pad < 120 && pan_tab.v[pad] ? 2 : ch;
}
/* Every voice start (vstart_stub: channels, pad, feeder, Roland's return address), before its first blocks are made: a
   fresh start (from play_pad, 0x0C093FB8) takes the tag chr_play left for its pad (the note's pitch, its key) or none;
   restarts (loops, MARK's point edits, FWD / BWD) keep the voice's tag (a POL note's velocity with it). Then pan's
   channel count. */
#ifndef POL_ASM
NOINLINE int chr_vstart(int ch, int pad, void *fd, u32 ret) {
    int v = OBJ_I(fd, O_VOICE);
    struct pvoice *t, *w;
    if (ret == VS_FRESH && (unsigned)v < MAXV) {
        t = &chr_pv[v];
        t->pad = 0; t->vel = 0;
        if (chr_st.tpad == pad + 1) {               /* a key moves to this note (its release stops this one) */
            if (chr_st.tkey < KEY_MIDI) for (w = chr_pv; w < chr_pv + MAXV; w++) if (w->key == chr_st.tkey) w->key = 0;
            t->pad = chr_st.tpad; t->pitch = chr_st.tpitch; t->key = chr_st.tkey; t->vel = chr_tvel; chr_st.tpad = 0;
        }
    }
    return pan_channels(ch, pad);
}
#endif
#pragma GCC pop_options
