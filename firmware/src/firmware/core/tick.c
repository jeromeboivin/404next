/* SP-404SX/A EXTRAfirmware: the 100 ms tick (tick_stub): its head, chop_tick, with the UI guard and the
   heap RAM clear, then the settings tick (st_tick, core/store.c) (one translation unit: included by extra.c) */
/* Everything in Roland's heap RAM (link.ld ram_lo .. ram_hi: chop mode's slots, speeds, resampler state, pan, pan
   glide), garbage at power-on: cleared by the first tick past the UI guard (chop_tick). */
#ifndef RAM_CLEAR
extern u32 ram_lo[], ram_hi[];
#define RAM_CLEAR() do { u32 *w_ = ram_lo; while (w_ < ram_hi) *w_++ = 0; } while (0)
#endif

/* Every 100 ms (tick_stub), around the other tables' tick. After Roland (re)loaded PAD_INFO it has every pad on
   its own entry again: read CHOP.BIN and ask the sample task for its banks. Then: pass on what is to do, notice a
   source whose sample changed, and write the file about 1 s after the table last changed (slices edited with
   Roland's START/END/LEVEL, their speed / group / pan).
   Two guards. Until the first page is shown this is the other tables' tick and nothing else: the tick task runs
   from power-on, but the task that starts the UI first runs the card updater (0x0C0F127C), so every bit of chop
   mode, here and in the sample and UI tasks, only ever runs after the unit had its chance to take an update file.
   And CHOP.BIN waits for Roland's own PAD_INFO load (load_stub stores 2), not the first tick's start-up load: read
   against an empty table it would look like a bank whose source is gone.
   The first tick past the first guard clears the heap RAM (chop_tab and the speed and pan tables after it, outside
   the image: garbage at power-on); before it no pad starts (chr_play) and none of the other tables' tick runs. */
NOINLINE int chop_tick(int ret, int ms) {
    int load, s;
    u32 sum;
    if (vari_need_load == 2) chop_st.need = 1;
    if (!CURPAGE) return ret;
    if (!chop_st.init) {                            /* the heap RAM: chop_tab and the other tables after it */
        RAM_CLEAR();
        chop_st.init = chr_st.ram = 1;
    }
    DIAG_TICK(ms);
    load = chop_st.need;
    if (load) {
        chop_st.go = 0; chop_st.ready = 0;
        chop_st.todo[0] = chop_st.todo[1] = chop_st.todo[2] = chop_st.todo[3] = 0;
    }
    ret = st_tick(ret, ms);
    if (load) {
        int n = file_io(chop_path, 0, &chop_tab, sizeof chop_tab, &sum, 4);
        chop_st.need = 0;
        chop_st.dirty = 0;
        chop_valid(n, sum);
        chop_st.sum = chop_sum();
        return ret;
    }
    for (s = 0; s < CHOP_SLOTS; s++)
        if ((chop_st.ready >> s & 1) && !chop_st.go) {
            struct chop *t = &chop_tab.s[s];
            chop_tabs(0, t->cur, t->bank * 12, t->n);
            if (pad_fp(t->src) != t->fp) { chop_st.r_src = t->src; chop_st.r_mode = 0; chop_st.go = 1; }
        }
    if (chop_st.posted && ++chop_st.posted > 30) chop_st.posted = 0;      /* 3 s: lost, post again */
    if (!chop_st.posted && ((chop_st.go | chop_st.todo[0] | chop_st.todo[1] | chop_st.todo[2] | chop_st.todo[3]) || pol_step(0))) {
        chop_st.posted = 1;
        R_POSTMARK(0, CHOP_ARG);
    }
    /* A bank just chopped: CHOP.BIN goes to the card before the other files, which then hold the slices' speed /
       group / pan in place of the pads' own (kept in CHOP.BIN). Turned off: after them. */
    sum = chop_sum();
    if (sum != chop_st.sum) { chop_st.sum = sum; chop_st.dirty = chop_st.early ? 250 : 1; }
    if (due(&chop_st.dirty, ms)) { chop_st.early = 0; file_io(chop_path, 1, &chop_tab, sizeof chop_tab, &chop_st.sum, 4); }
    return ret;
}
