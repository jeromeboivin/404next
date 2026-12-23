/* SP-404SX/A EXTRAfirmware: shared UI parts: the current pad, number display (one translation unit: included by extra.c) */

static int cur_pad(void) {
    int pad = R_GET(P_CURPAD, -1);
    return (pad >= 0 && pad < 120) ? pad : -1;
}

/* Display text: letter c, then n (1..59) in two places ("M 1", "M10", "L50"), in mute_st.txt (the mute menu and the
   pan menu, on different pages, are never shown at once). */
NOINLINE static char *show_num(int c, int n) {
    char *t = mute_st.txt;
    int d = 0;
    while (n >= 10) { n -= 10; d++; }
    t[0] = (char)c; t[1] = d ? (char)('0' + d) : ' '; t[2] = (char)('0' + n); t[3] = 0;
    return t;
}
