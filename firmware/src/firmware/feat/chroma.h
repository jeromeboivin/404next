/* SP-404SX/A EXTRAfirmware: chromatic mode's state (one translation unit: included by extra.c) */
/* ------------------------------------------------------------------ chromatic mode (state) */
/* Settings per bank A..J, saved verbatim as CHROMA.BIN: "CHR1", then per bank: source pad + 1 (0 = off), MIDI
   channel 0..15, mode (bits 0..2 octave + 2, bit 3 poly) and a fingerprint of the source's sample. The source is
   one of the bank's own pads; while it is set, the bank's 12 pads are keys: pad 1 = the source's own pitch,
   + 1 semitone per pad, + 12 x octave. MIDI notes on the bank's channel play it too: note 60 = own pitch. */
struct cbank { unsigned char src, ch, mode, fp; };
struct ctab { u32 magic; struct cbank b[10]; };
struct ctab chr_tab SECT(".chrdata");
#define CHR_MAGIC 0x43485231u     /* "CHR1" */
#define KEYS(k)   (chr_tab.b[k].src != 0)   /* bank k is chromatic (on) */
/* Running state (not saved): per bank the key pad + 1 / MIDI note + 1 that sounds (for releases) and the
   pitch the source's voice plays (semitones + 64, 0 = its own pitch); the pitch of the start in progress; the
   menu (bank, source pad, last knob, open request); C.ON redraw request; ram: the tables in Roland's heap RAM are
   cleared (chop_tick); the tag for the source's next fresh voice start (pad + 1, pitch, key pad + 1; vstart: chr_pv);
   sub: SUB PAD's event is on its way through Roland's note handler (chr_note); rsp: resampling, the pattern page
   opened from it (bit 0) or pattern mode set for it (bit 1) (resmp.c; in the image, so 0 at power-on; one of the two
   bytes before dirty, nothing moves); unsaved-change timer; display text. In a POL bank cur is the newest note's pitch. */
struct chr { unsigned char key[10], mkey[10], cur[10], pend, mb, mpad, mk, want, show, menu, ram, tpad, tpitch, tkey,
             sub, rsp, polst; volatile int dirty; char txt[4]; };
struct chr chr_st SECT(".chrdata");
/* POL banks (mode bit 3; test build B): every key its own voice of the source. Per Roland voice: the source pad + 1
   it was started on (0: none, or another pad's), its pitch (semitones + 64), the key pad + 1 that started it (0:
   none; only a POL key's own start has one; KEY_MIDI: a MIDI note's). A note is its pitch, owned by its latest trigger.
   Set at each fresh voice start (chr_vstart), kept by restarts; in the heap RAM, cleared at power-on. 4 B each
   (stubs.S indexes by 4). vel: a POL note's velocity (1..127; 0: not a POL note): Roland keeps one velocity per pad,
   which its mixer applies to every voice of the pad, so POL notes start at 127 and pol_fill scales each by its own. */
#define POL(k) (!!(chr_tab.b[k].mode & 8))
struct pvoice { unsigned char pad, pitch, key, vel; };
#define KEY_MIDI 0x80             /* chr_pv key / chr_st.key: a MIDI note (pads + 1 are 1..120) */
#define KEY_SUB  0x81             /*   ... SUB PAD's note */
/* Per bank the pitch of the last note played from its pads (SUB PAD replays it); 0: none yet. Heap RAM, cleared. */
unsigned char chr_lastp[10] SECT(".vbss");
struct pvoice chr_pv[MAXV] SECT(".vbss");
/* Test build F: a block of a POL note (a voice with a key) was just made (pan_fill); read and cleared by chr_fillbrk. */
unsigned char chr_pblk SECT(".vbss");
/* Per bank the keys whose pads are lit for its notes (bit k: pad 12 b + k; chr_ledsync). Heap RAM, cleared; in a
   section of its own at the end of it, so no table the audio path addresses moves. */
unsigned short chr_lit[10] SECT(".ledram");
/* Where a drain inside a note's start ends: the queue's write index + 1 after its first block; 0: none yet (chr_fillbrk).
   Beside chr_lit, for the same reason. */
short chr_blim SECT(".ledram");
/* Step pitch: the pitch of the pattern's hit on its way through Roland's note handler (chr_note), on an ordinary pad, a
   slice, or a bank's source as a pad: STEP + S0 + its semitones; 0: none. chr_play leaves it as the voice's tag's vel,
   where no velocity is (1..127), so that chr_vratio knows it from a note's of a bank that was turned off since.
   In the byte that was free between chr_tvel and chr_blim (GCC lays them out last first), so nothing moves. */
#define STEP 128
unsigned char chr_step SECT(".ledram");
/* A pattern's hit that puts its voice on after one block (core/late.c): its feeder (0: none), how many blocks were asked
   for, whether the second card buffer is still to load, and whether a pattern's hit is being started. After all other
   RAM, so nothing moves. */
struct late { void *fd; unsigned char n, load, go; };
struct late chr_late SECT(".lateram");
int step_go(int kind, int pad, int vel);            /* (core/late.c) */
/* The velocity of the POL note chr_play is starting (0: not a POL note), taken by chr_vstart into chr_pv[v].vel with
   the rest of the tag. Here, at the end of the heap RAM block, so chr_st (image data, 52 B, no spare byte) and every
   table the audio path addresses stay where they are. */
unsigned char chr_tvel SECT(".ledram");
/* A POL bank's cache (chop.c, test build E1): the source's card pieces in the bank's other 11 head buffers. Per bank:
   pieces filled, how many to fill, the source pad + 1 whose bank it took, taken (the 11 pads unloaded); what was
   cached: the source's file handle, its head's end in the file, its number of card pieces; the first piece cached (0,
   or with REVERSE on the source the last 33 before its tail: what its notes play first; test build E3b). Heap RAM,
   cleared. */
struct pcache { unsigned char n, lim, src, taken; int fd; u32 base, cnt; unsigned short first, spare; };
struct pcache pol_c[10] SECT(".vbss");
static int pol_step(int act);                       /* (feat/poly.c) */
static int pol_kept(int pad);
/* Roland's copy / exchange of a pad of a bank with a cache (either side): its cache emptied first (Roland loads the
   pads it touched afterwards; the steps take them back and fill it again). */
#define pol_drop(pad) do { if ((unsigned)(pad) < 120) pol_c[chr_bankof(pad)].n = 0; } while (0)
static int chop_find(int b);
#define S0       64               /* semitone offset in pend / cur */
#define S_MAX    35               /* highest semitone (just under 8x) */
#define MODE_CHR 9                /* TIME/BPM page: chromatic menu */
/* 2^(k/12) - 1 in Q16 for k = 0..11 */
static const u16 chr_semi[12] SECT(".rodata.chr") = { 0, 3897, 8026, 12400, 17034, 21944, 27146, 32657, 38496, 44682, 51236, 58179 };
static const char chr_on_s[] SECT(".rodata.chr") = "C.ON";
static const char chop_on_s[] SECT(".rodata.chr") = "X.ON";      /* chop mode's, shown the same way */
static int chop_at(int pad);
static int chop_slot(int pad);         /* chop.c: the slice on this pad, or -1 */
static const char chr_mon_s[] SECT(".rodata.chr") = "MON";
static const char chr_pol_s[] SECT(".rodata.chr") = "POL";
static int chr_menu(struct page *p);
static int chr_padkey(struct event *e);
static void chr_stop(int pad);
#ifdef POL_ASM                                      /* POL's voice slot glue (stubs.S / the C reference below) */
int chr_vfind(int src, int pitch, int key);
void chr_vstop(int pad, int v, int how);
#else
static int chr_vfind(int src, int pitch, int key);
static void chr_vstop(int pad, int v, int how);
#endif
static unsigned char pad_fp(int pad);
