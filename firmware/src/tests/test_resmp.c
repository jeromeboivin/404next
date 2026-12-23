/* Host test: patterns while resampling (feat/resmp.c, DEV_NOTES "Patterns while resampling"). Modelled: the page
   shown (mock_page: vtable, -, state) and Roland's page change (R_SETPAGE), the sampler's state (0 idle, 1 armed,
   3 recording), the resampling page object's state word, its sampler-message method, the pattern stop and Roland's
   "sampler idle" check, each as the hooks see them. Roland's pages themselves, the sequencer and the audio are not
   modelled: what only hardware shows is in the DEV_NOTES checklist. */
static int smp_state;                                   /* the sampler: 0 idle, 1 armed, 3 recording */
#define SMPSTATE smp_state
static unsigned rsm_obj[10] = { 0x0C12F270u, 0, 3 };    /* the resampling page object: +8 state (3 RDY, 5 REC; Roland
                                                           never sets 4) */
#define RSMPAGE rsm_obj
static int rsm_msgs, rsm_arg; static void *rsm_page;    /* its sampler-message method (Roland's 0x0C0CAFFC) */
static int rsm_msg(void *page, int msg) { rsm_msgs++; rsm_page = page; rsm_arg = msg; return 0; }
#define R_RSMMSG rsm_msg
static int ptn_stops; static void ptn_stop(void) { ptn_stops++; }   /* Roland's pattern stop 0x0C0B9AA4 */
#define R_PTNSTOP ptn_stop
static int input_on; static int inputon_fn(void) { return input_on; }   /* Roland's 0x0C0F1A58: the input is on */
#define R_INPUTON inputon_fn
static int ptn_mode = -1, ptn_modes;                    /* Roland's mode word 0x0CE327C8 (setter 0x0C0F1A3C): 1 = the
                                                           bank buttons act on the pattern bank, 0 = on the sample bank */
static void ptn_setmode(int on) { ptn_mode = on; ptn_modes++; }
#define R_PTNMODE ptn_setmode
#include "mock_card.h"
#define VT_PTNSEL_ 0x0C12EFE0u
static int evs; static int ev_orig(void *page, struct event *e) { evs++; return 0; }
/* a button (type 0) or knob (type 1) event to the resampling page's / pattern page's event hook */
static int rsm_ev(int type, int id, int val) { struct event e = { type, (unsigned char)id, (signed char)val }; evs = 0; mock_setpage_slot = -1;
  mock_page[0] = 0x0C12F270u; mock_page[2] = rsm_obj[2]; rsp_rsmev(mock_page, &e, ev_orig); return evs; }
static int ptn_ev(int type, int id, int val) { struct event e = { type, (unsigned char)id, (signed char)val }; evs = 0; mock_setpage_slot = -1;
  mock_page[0] = VT_PTNSEL_; mock_page[2] = 0; rsp_ptnev(mock_page, &e, ev_orig); return evs; }
static int msgs, msg_arg; static int msg_orig(void *page, int m) { msgs++; msg_arg = m; return 0; }
static int midis; static int midi_orig(void *page, const unsigned char *m) { midis++; return 0; }
static int idles, idle_ans; static int idle_orig(void) { idles++; return idle_ans; }   /* Roland's 0x0C08FD50 */
static int refs; static int ref_orig(void *page) { refs++; return 5; }  /* the resampling page's refresh 0x0C0CB158 */
static int pens, pen_mode; static int pen_orig(void *page) { pens++; pen_mode = ptn_mode; return 0; }
static int all_swallowed(void) {                         /* every button but pads, banks (15..19), effects and MFX
                                                           (25..30) and PATTERN SELECT */
  static const int ids[] = { 0, 13, 14, 20, 21, 23, 24, 31, 32, 33, 34, 35, 36, 39, 40, 41, 44, 45 };
  int ok = 1;
  for (int i = 0; i < (int)(sizeof ids / sizeof *ids); i++)
    ok &= !ptn_ev(0, ids[i], 1) && !ptn_ev(0, ids[i], 0) && mock_setpage_slot == -1;
  return ok;
}

int main(void) {
  /* ---- the way in: PATTERN SELECT on the resampling page */
  chr_st.rsp = 0; smp_state = 1; rsm_obj[2] = 3;
  CHECK(!rsm_ev(0, 22, 1) && chr_st.rsp == 1 && mock_setpage_slot == 18, "RDY: PATTERN SELECT opens the pattern page (slot 18), the flag is set, Roland doesn't see it");
  CHECK(ptn_mode == 1, "  pattern mode on (the bank buttons choose pattern banks there, as in stock pattern mode)");
  CHECK(rsm_ev(0, 22, 0) && mock_setpage_slot == -1, "  its release: Roland's (which ignores it)");
  chr_st.rsp = 0; smp_state = 3; rsm_obj[2] = 5;
  CHECK(!rsm_ev(0, 22, 1) && chr_st.rsp == 1 && mock_setpage_slot == 18, "REC: the same");
  { int ok = 1;
    ptn_modes = 0;
    for (int s = 0; s <= 2; s++) { chr_st.rsp = 0; rsm_obj[2] = s; ok &= rsm_ev(0, 22, 1) && !chr_st.rsp && mock_setpage_slot == -1; }
    ok &= !ptn_modes;
    CHECK(ok, "choosing the destination (states 0..2): PATTERN SELECT is Roland's (ignored), no flag"); }
  { int ok = 1; rsm_obj[2] = 3;
    for (int id = 0; id < 46; id++) if (id != 22) { chr_st.rsp = 0; ok &= rsm_ev(0, id, 1) && rsm_ev(0, id, 0) && !chr_st.rsp; }
    ok &= rsm_ev(1, 2, 64) && !chr_st.rsp;
    CHECK(ok, "every other button and the knobs on the resampling page: Roland's"); }

  /* ---- the pattern page without the flag: all Roland's */
  chr_st.rsp = 0;
  { int ok = 1;
    for (int id = 0; id < 46; id++) ok &= ptn_ev(0, id, 1) && ptn_ev(0, id, 0);
    mock_shift = 1; ok &= ptn_ev(0, 7, 1); mock_shift = 0;
    ok &= ptn_ev(1, 0, 10);
    msgs = 0; rsp_ptnmsg(mock_page, 0, msg_orig); ok &= msgs == 1 && !rsm_msgs;
    midis = 0; rsp_ptnmidi(mock_page, (const unsigned char *)"\xa4\x00\x00\x13", midi_orig); ok &= midis == 1;
    CHECK(ok && mock_setpage_slot == -1, "pattern page, not resampling: every button, knob, message and MIDI stop is Roland's"); }
  smp_state = 3; idle_ans = 0; idles = 0; mock_kicks = 0;
  CHECK(rsp_start(idle_orig) == 0 && rsp_idle(idle_orig) == 0 && idles == 2 && !mock_kicks, "  sampler busy, not ours: Roland's \"not idle\" (no pattern starts), nothing kicked");
  smp_state = 0; idle_ans = 1;
  CHECK(rsp_start(idle_orig) == 1 && rsp_idle(idle_orig) == 1 && !mock_kicks, "  sampler idle: Roland's yes");

  /* ---- the pattern page while resampling */
  chr_st.rsp = 1; smp_state = 1; rsm_obj[2] = 3;
  { int ok = 1;
    for (int id = 1; id <= 12; id++) ok &= ptn_ev(0, id, 1) && ptn_ev(0, id, 0);
    CHECK(ok, "resampling: pads choose, start and stop patterns (Roland's)"); }
  { int ok = 1;
    for (int id = 15; id <= 19; id++) ok &= ptn_ev(0, id, 1) && ptn_ev(0, id, 0);
    CHECK(ok, "  bank buttons A/F..E/J (15..19): Roland's (its bank select acts on the pattern bank on this page)"); }
  { int ok = 1;
    for (int id = 25; id <= 29; id++) ok &= ptn_ev(0, id, 1) && ptn_ev(0, id, 0);
    CHECK(ok, "  the effect buttons (25..29): Roland's"); }
  CHECK(ptn_ev(0, 30, 1) && ptn_ev(0, 30, 0) && chr_st.rsp == 1, "  MFX (30): Roland's (held: its MFX select page, class 3; released: back here), still resampling");
  CHECK(ptn_ev(1, 0, 10) && ptn_ev(1, 2, 120), "  the knobs: Roland's");
  CHECK(all_swallowed(), "  every other button (REC, CANCEL, REMAIN, the effects, ...): ignored, no page change");
  mock_shift = 1;
  { int ok = 1;
    for (int id = 1; id <= 12; id++) ok &= !ptn_ev(0, id, 1);
    ok &= !ptn_ev(0, 25, 1) && !ptn_ev(0, 22, 1) && mock_setpage_slot == -1;
    CHECK(ok, "  anything with SHIFT held (the settings pages): ignored"); }
  mock_shift = 0;
  ptn_mode = 1;
  CHECK(!ptn_ev(0, 22, 1) && mock_setpage_slot == 5 && chr_st.rsp == 1 && rsm_obj[2] == 3,
        "  PATTERN SELECT, armed: back to the resampling page (slot 5) at RDY, still resampling");
  CHECK(ptn_mode == 1, "  pattern mode stays on: the effects keep acting on the pattern until a pad is played");
  ptn_modes = 0;
  CHECK(!ptn_ev(0, 22, 0) && !ptn_modes, "  its release: the mode untouched");
  ptn_mode = 1;
  CHECK(!ptn_ev(0, 22, 0) && mock_setpage_slot == -1, "  its release: ignored");
  smp_state = 3;
  CHECK(!ptn_ev(0, 22, 1) && mock_setpage_slot == 5 && rsm_obj[2] == 5, "  recording (started meanwhile): back at REC");

  /* ---- the start */
  smp_state = 1; idle_ans = 0; idles = 0; mock_kicks = 0;
  CHECK(rsp_start(idle_orig) == 1 && mock_kicks == 1 && !idles, "a pattern's start while armed: the recording starts first (kick), then the pattern (\"idle\")");
  CHECK(rsp_idle(idle_orig) == 1 && mock_kicks == 1 && !idles, "  the sequencer's own check: yes, no second kick");

  /* ---- the sampler's messages on the pattern page */
  msgs = 0; rsm_msgs = 0; smp_state = 3;
  rsp_ptnmsg(mock_page, 0, msg_orig);
  CHECK(!msgs && !rsm_msgs, "recording started (message 0, sampler recording): nothing drawn on the pattern page");
  smp_state = 0;
  rsp_ptnmsg(mock_page, 0, msg_orig);
  CHECK(!msgs && rsm_msgs == 1 && rsm_page == (void *)rsm_obj && rsm_arg == 0,
        "recording ended by itself (sampler idle): the resampling page's own method ends it (it goes to the play page)");
  rsm_msgs = 0;
  rsp_ptnmsg(mock_page, 4, msg_orig);
  CHECK(msgs == 1 && msg_arg == 4 && !rsm_msgs, "  the pattern page's own messages (3..5): Roland's");
  midis = 0; rsp_ptnmidi(mock_page, (const unsigned char *)"\xa4\x00\x00\x13", midi_orig);
  CHECK(!midis && chr_st.rsp == 1, "a MIDI stop on the pattern page: the page stays (Roland's would go to the play page)");

  /* ---- the EXT SOURCE light (v2.40 test build G): the resampling page's refresh (rsmref_stub, UI task, periodic)
     draws LED 61 from the input state after Roland's, as the play page's does (0x0C0D1098) */
  { mock_led[61] = 7; refs = 0; input_on = 1;
    CHECK(rsp_refresh(rsm_obj, ref_orig) == 5 && refs == 1 && mock_led[61] == 1, "resampling page refresh, input on: Roland's refresh (its answer), then EXT SOURCE lit");
    input_on = 0; rsp_refresh(rsm_obj, ref_orig);
    CHECK(refs == 2 && mock_led[61] == 0, "  input off: dark");
    input_on = 2; rsp_refresh(rsm_obj, ref_orig);
    CHECK(mock_led[61] == 0, "  any other answer: dark (as Roland's draw: lit only for 1)"); input_on = 0; }

  /* ---- the end: the play page */
  pens = 0; ptn_stops = 0; chr_st.rsp = 1; mock_page[0] = 0x0C12E044u; ptn_mode = 1; pen_mode = -2;
  chr_page_enter(mock_page, pen_orig);
  CHECK(pens == 1 && !ptn_stops && !chr_st.rsp, "the play page after resampling: the pattern plays on (404Next), the flag goes");
  CHECK(pen_mode == 0, "  pattern mode off before the play page's enter (which sets its own), as resampling left it");
  ptn_modes = 0;
  chr_page_enter(mock_page, pen_orig);
  CHECK(pens == 2 && !ptn_stops && !ptn_modes, "  any other time: no pattern stopped, the mode untouched");
  chr_st.rsp = 0; smp_state = 3; idle_ans = 0;
  CHECK(rsp_idle(idle_orig) == 0, "  after it, a busy sampler blocks patterns again (Roland's)");
  printf("%d failures\n", fails);
  return fails != 0;
}
