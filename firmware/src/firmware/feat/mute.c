/* SP-404SX/A EXTRAfirmware: mute groups (one translation unit: included by extra.c) */
/* ------------------------------------------------------------------ mute groups */
/* A pad in a mute group 1..10 stops every other playing pad of its group, in any bank, when it starts (a choke).
   SHIFT + MARK on the play page opens a menu over it for the current pad (the last pad played): CTRL 1 sets its
   group, OFF fully left, then 1..10; the display shows OFF / M 1 .. M10 and MARK blinks. MARK closes it; the pad it
   edits plays and keeps it open; any other pad or button closes it and does what it does. Groups are saved in
   MUTEGRP.BIN (below). Roland's button -> LED table (0x0C138B74): MARK = button 36, LED 18. CTRL 2 / CTRL 3 in the
   menu are chop mode's (chop.c); REC confirms them (button 32, LED 64; on the play page it opens sampling, page 4). */
NOINLINE static void mute_close(void) {
    mute_st.open = 0;
    R_LED(LED_MARK, 0);
    R_LED(LED_REC, 0);
}
/* The menu's events (mute_page_event) and display (mute_show) are in chop.c, with chop mode's part of the menu. */
/* Play page refresh hook (pref_stub): Roland's refresh and C.ON, then the menu over them while it's open. */
NOINLINE int mute_page_refresh(void *page, pgfn orig) {
    int r = chr_page_refresh(page, orig);
    if (mute_st.open) mute_show();
    return r;
}
/* Pad `pad` starts: stop the other pads of its group that are playing, with Roland's stop sequence. */
NOINLINE static void mute_choke(int pad) {
    int g = mute_st.g[pad], p;
    if (!g) return;
    for (p = 0; p < 120; p++)
        if (p != pad && mute_st.g[p] == g && R_PLAYING(p)) chr_stop(p);
}
