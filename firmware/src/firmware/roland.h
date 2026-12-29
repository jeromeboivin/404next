/* SP-404SX/A EXTRAfirmware: Roland's side, once. Every address in Roland's official system 1.07 image (functions,
   variables, tables, page vtables), parameter id, button / LED id and object layout the code uses, and the two page
   structures. Included first by extra.c.
   The host tests replace whole groups with mocks: a group inside `#ifndef X` is skipped when the test defines X
   first (src/tests/mock_chr.h). Order matters in one place: PAD_E (pads and voices) picks its form by whether
   PADINFO is defined already, and PADINFO is defined further down (files), as it always was. */

/* ---- types (used below and throughout) */
typedef signed char s8;
typedef short s16;
typedef unsigned short u16;
typedef unsigned int u32;

/* ---- pages: the page object as the page methods get it, and the events handed to them */
struct page  { void *vt; int mode; int f8; int f12; };   /* f12 == 1: CTRL 2 shows the pattern tempo */
struct event { int type; unsigned char id; s8 val; };
#define VT_PLAY  0x0C12E044u   /* CPagePlay vtable     */
#define VT_EDIT  0x0C12F3F8u   /* CPageSmplEdit (TIME/BPM page) vtable */
#define VT_PTNREC 0x0C12EF24u  /* CPagePtnRec (pattern recording) vtable */
#define VT_RESMP 0x0C12F270u   /* CPageReSmpling vtable; page +8 = state: 1 choosing the destination pad, 2 chosen
                                  (another can still be), 3 REC pressed, 5 REC (pads ignored by the page); its
                                  display has a text for 4 (RDY) but the page never sets 4 */
#define PG_RESMP 5             /* page slots (R_SETPAGE): resampling, pattern select (CPagePtnSel, vtable 0x0C12EFE0) */
#define PG_PTNSEL 18
#define BTN_PTNSEL 22          /* PATTERN SELECT: play page -> slot 18, pattern page -> slot 1; ignored when resampling */
#define BTN_BANK 15            /* the bank buttons A/F .. E/J: 15..19 (Roland's bank select 0x0C0D04E4, id - 15) */
#define BTN_FX   25            /* the effect buttons: 25..29 (effect on / off: system setting 1); MFX: 30 (held: Roland's
                                  MFX select page, CPageMFXSelect, class 3; released: back to the page before) */
#ifndef R_INPUTON
#define R_INPUTON ((int  (*)(void))0x0C0F1A58)                         /* 1: the input is on (EXT SOURCE or sampling) */
#endif
#ifndef SMPSTATE               /* patterns while resampling (resmp.c; DEV_NOTES "Patterns while resampling") */
#define SMPSTATE  (*(volatile const int *)0x0CC1CB8C)                  /* the sampler: 0 idle, 1 armed, 3 recording */
#define RSMPAGE   ((u32 *)0x0CDAFC0C)                                  /* the resampling page object (+8 state)     */
#define R_RSMMSG  ((int  (*)(void *page, int msg))0x0C0CAFFC)          /* its sampler-message method                */
#define R_PTNSTOP ((void (*)(void))0x0C0B9AA4)                         /* stop the playing pattern                  */
#define R_PTNMODE ((void (*)(int on))0x0C0F1A3C)                       /* mode word 0x0CE327C8: 1 = pattern mode (the
                                                                          bank buttons choose pattern banks), 0 = not */
#endif
#ifndef R_SYS
#define R_SYS     ((int  (*)(int id))0x0C0A9E5C)                       /* system settings: 1 effect on, 11 on the input */
#endif
#ifndef R_SETN
#define R_SETN    ((void (*)(int id, int v, int n, int save))0x0C082B98)  /* parameters id .. id + n - 1 to v      */
#endif
#ifndef R_RSMBTN               /* the combined resample (resmp.c rsp_first, rsp_extok) */
#define R_RSMBTN  ((void (*)(void *page, int id, int val))0x0C0CA7C4)  /* its buttons                               */
#define R_KINDSEL ((int  (*)(int kind))0x0C0BDD28)                     /* may this kind switch EXT SOURCE on?       */
#define SMPFIRST  (*(volatile int *)0x0CC1CB9C)                        /* 1: an armed sampler starts at the next note */
#define R_UIWAIT  ((void (*)(int ms))0x0C0BDD00)                       /* the UI task sleeps                        */
#define R_PTNGET  ((int  (*)(int what, int n))0x0C0B9A8C)              /* 0: one plays; 4: > 0 if pattern n exists  */
#define R_PTNSET  ((int  (*)(int what, int n, int next))0x0C0B9BD4)    /* 2: choose pattern n                       */
#define R_PTNGO   ((void (*)(void))0x0C0B9AC0)                         /* start it                                  */
#endif

/* ---- parameters (R_GET ids), display, tempo */
#ifndef R_GET
#define R_GET    ((int  (*)(int id, int pad))0x0C082B34)
#define R_DIV    ((int  (*)(int a, int b))0x0C0F48AC)
#define R_SHOWN  ((void (*)(int n))0x0C0CFFF8)
#define R_SHOWS  ((void (*)(const char *s, int f))0x0C0CFF84)
#endif
#define P_CURPAD 52
#define P_ORIG   42
#define P_SYNC   43
#define P_MOD    44
#define P_NOTM   40                 /* 1: Time Modify not available on this pad (stock shows "---") */
#define P_BANK   53            /* current bank 0..9: panel pad n of the bank is pad bank * 12 + n */
#define P_PTNBANK 54           /* current pattern bank 0..9 */
#define P_RSMDST 61            /* a resample's destination, 0..119 */
#define P_FXPAD  62            /* + pad 0..119: 1 = the effect is on this pad */
#define P_MIDICH 2             /* the SP-404SX's MIDI channel (< 0: off); pads 60..119 use the next channel */
#define K_PTN    2             /* note event source: the sequencer playing a pattern */
#define K_MIDI   3             /* note event sources that are someone playing: MIDI in, panel pads */
#define K_PANEL  6
#ifndef R_TEMPO
#define R_TEMPO  ((int  (*)(void))0x0C0BAF24)   /* pattern tempo x100 (102.00 BPM = 10200); what stock PTN uses */
#endif
#define STR_DASH ((const char *)0x0C12F3E8)    /* Roland's "---" */
#define STR_OFF  ((const char *)0x0C12F3EC)    /* Roland's "OFF" */
#define STR_PTN  ((const char *)0x0C12F3F0)    /* Roland's "PTN" */

/* ---- buttons, LEDs, knobs (Roland's button -> LED table 0x0C138B74) */
#define BTN_DEL  31
#define BTN_BPM  40   /* TIME/BPM button: chromatic gesture; the only button whose stock handling differs between modes 7 and 8 */
#define BTN_SUBNOTE 45            /* SUB PAD: Roland's note handler takes panel note 45 as "the last pad again" */
#define BTN_SHIFT 20
#define BTN_CANCEL 34
#define BTN_SEL  39               /* START/END/LEVEL button */
#define LED_BPM  21               /* TIME/BPM LED (Roland's button -> LED table 0x0C138B74: button 40) */
#define LED_SEL  22               /* START/END/LEVEL LED (button 39) */
#define LED_EXT  61               /* EXT SOURCE LED (button 13; pages draw it from the input state: 0x0C0D1098) */
#define EXT_NOTE 46               /* EXT SOURCE as a note (MIDI on the unit's channel, patterns) */
#define BTN_MARK 36
#define LED_MARK 18
#define BTN_REC  32
#define LED_REC  64
#ifndef R_LED
#define R_LED ((void (*)(int led, int v))0x0C0AD8F4)   /* LED: 0 off, 1 on, 2 blink */
#endif
#ifndef KNOBPOS
#define KNOBPOS  ((volatile const s16 *)0x0CDAA428)   /* Roland's current knob positions (0..127), by knob id */
#endif

/* ---- pads and voices */
#define MAXV     12   /* SP-404SX polyphony; a voice numbered above this just plays at normal speed */
#ifndef R_PLAYPAD
#define R_PLAYREQ ((int  (*)(void *q, int kind, int pad, int vel))0x0C093D28) /* play request: drops pads with no
                                                                         sample loaded, then starts the pad      */
#define R_PLAYPAD ((int  (*)(int kind, int pad, int vel))0x0C084974)  /* start a pad (stops its old voice first) */
#define R_PLAYING ((int  (*)(int pad))0x0C0842CC)                     /* 1 while the pad is playing              */
#define R_STOPPAD ((void (*)(int pad, int how))0x0C084400)            /* stop the pad's voices                   */
#define R_VFREE   ((void (*)(int n))0x0C0845AC)                       /* voice list upkeep after a stop (with    */
#define R_VFREE2  ((void (*)(void))0x0C0845B8)                        /* R_VFREE2), as play_pad does             */
#define R_RELPAD  ((void (*)(int pad))0x0C084B48)                     /* pad released (gate: stop it)            */
#define R_HELD    ((int  (*)(int id))0x0C0BEA7C)                      /* 1 while panel button `id` is held       */
#define R_MSG     ((void (*)(const char *s))0x0C0D0150)               /* play page text, as Roland's P.ON / P.OF  */
#define CURPAGE   (*(void *const volatile *)0x0CDAF934)               /* page manager: page shown now             */
#define FWDMODE   (*(volatile const int *)0x0C138F5C)                 /* Roland: SHIFT + TIME/BPM = FWD while set */
#define REQOBJ    ((void *)0x0CCAE0C4)                                /* the note handler's play request object   */
#define R_SMPKICK ((int  (*)(void))0x0C08FDDC)                        /* sampler armed (resample RDY): start it   */
#define R_SETPAGE ((void (*)(void *mgr, int slot))0x0C0BE884)         /* show page `slot` (1 = play page)         */
#define R_KINDOK  ((int  (*)(int kind))0x0C0BDD1C)                    /* may a note of this kind play on this page? */
#define HOLDST    ((volatile int *)0x0CE327DC)                        /* HOLD state per pressed pad, 3 = latched    */
#define R_PMASK   ((unsigned (*)(int bank))0x0C085074)                /* bit n: pad n of the bank has a voice playing */
#define R_PADNOTE ((int  (*)(int bank, int idx, unsigned char *ch, unsigned char *note))0x0C0F1658)   /* a pad's channel
                                                                         (0 / 1) and note (47..106)                */
#define R_ERAREL  ((void (*)(void *page, int bank))0x0C0C82D4)        /* pattern record page: let go of the pads held
                                                                         to erase, as its bank buttons do          */
#endif
/* POL banks: Roland's voice slots and the per-slot steps of its stop 0x0C084400 (DEV_NOTES "Chromatic poly") */
#ifndef R_VSTOP
#define R_VSTOP   ((void (*)(void *voice, int pad, int how))0x0C0940EC) /* stop a voice object                      */
#define R_LMOVE   ((void (*)(void *slot, int list))0x0C0843CC)          /* move a slot to a list (7: stopping)      */
#define R_SRESET  ((void (*)(void *slot))0x0C0843E8)                    /* slot: no pad                             */
#define R_PADLED  ((void (*)(int pad, int on))0x0C095348)               /* pad LED; off also ends MARK's pad        */
#define R_SEEK    ((int  (*)(int fd, int off, int a, int whence))0x0C0D2DD4)
#define SLOTS     ((unsigned char *)0x0CCB7B14)                       /* 12 x 32 B: +12 pad (s16), +14 index, +15
                                                                         list (3 playing), +22 channel, +23 voice */
#define CURV      ((volatile signed char *)0x0CCB7AAA)                /* Roland's current voice                   */
#endif
/* A pad's PAD_INFO entry as Roland reaches it, through its pointer table: the pad's own entry in the table, or a
   slice's while its bank is chopped (chop.c). Host tests without a pointer table: the table's entry. */
#ifndef PADPTR
#define PADPTR     ((unsigned char **)0x0C17B14C)       /* Roland: pad -> its PAD_INFO entry (chop.c uses it too) */
#endif
#ifndef PAD_E
#ifdef PADINFO
#define PAD_E(pad) (PADINFO + (pad) * 32)
#else
#define PAD_E(pad) ((const unsigned char *)PADPTR[pad])
#endif
#endif
#ifndef VOICES
#define VOICES   ((const unsigned char *)0x0CCAE0C8)   /* Roland's voice objects, 24 B each: +8 player (+4 channels) */
#endif
#define VS_FRESH 0x0C094050u
#ifndef HEADBUF                   /* (PADPTR, Roland's pad -> PAD_INFO entry pointers: above) */
#define HEADBUF(p) ((unsigned char *)0x0C18B32C + (p) * 90684)          /* Roland: the pad's head buffer          */
#define R_LOADPAD  ((int  (*)(unsigned char *buf, int pad))0x0C08AAEC)  /* open the pad's file, fill the buffer   */
#define R_FILLHEAD ((void (*)(unsigned char *buf))0x0C08A8CC)           /* fill it again from the pad's points    */
#define R_POSTMARK ((void (*)(int unused, int arg))0x0C0960C4)          /* post the MARK command (arg: 1 / 0)     */
#endif
#define HB_FILE  90152            /* head buffer: two file handles (< 0: nothing loaded) */
#define HB_PAD   90168            /* head buffer: the pad whose PAD_INFO entry it is filled from */
#define HB_BASE 90144             /* head buffer: the head's end in the file (feeder +68) */
#define HB_CNT  90164             /* head buffer: card pieces after the head (feeder +8) */

/* ---- audio objects: feeders, the sample task */
#define OBJ_I(o, off) (*(int *)((char *)(o) + (off)))
#define O_VOICE  24
#define O_PAD    28
#define O_CURSOR 16
#ifndef R_REFILL
#define R_REFILL ((int (*)(void *feeder))0x0C0911B4)   /* refill the buffer the last fill finished (synchronous) */
#endif
#ifndef R_MKBLOCK
#define R_MKBLOCK ((void (*)(void *player))0x0C096F2C) /* make the voice's next block (player +125), as its queue does */
#define R_QBLOCK  ((void (*)(int voice))0x0C094B3C)    /* queue that for the sample task */
#endif
#define P_ENDED  12    /* player: the sample ended */
#define P_READY  120   /* player: blocks made after the one it plays */
#define P_NEXT   125   /* player: the block to make next */
#define P_RING   82116 /* player: blocks in its ring, 4 (5 while sampling) */
#define O_CHUNKS 8     /* feeder: card chunks after the head (refills only exist above 2)                    */
#define O_LOAD1  48    /* feeder (forward): second buffer's first load still to be queued and run            */
#define O_HANDLE 60
#define O_CARD   68
#define O_CREAD  12
#ifndef BLKQ                      /* the sample task's block queue: [0] write, [1] read index (s16; ring 0x0CCAF8F4,
                                     256 player pointers; posted by 0x0C094B3C, drained by 0x0C094DF4) */
#define BLKQ     ((volatile const s16 *)0x0C137930)
#endif
#ifndef R_EVSET
#define R_EVSET ((void (*)(int task, int bits))0x0C0EE780)
#endif
#define DRAIN_MAIN 0x0C095238u
#ifndef R_RREAD
#define R_RREAD  ((int  (*)(int, void *, int))0x0C0D2AD8)
#endif

/* ---- files: PAD_INFO, the card, memory */
#ifndef PADINFO
#define PADINFO  ((const unsigned char *)0x0C179344)
#endif
#ifndef R_OPEN
#define R_LOCK   ((void (*)(int))0x0C0EE838)
#define R_UNLOCK ((void (*)(int))0x0C0EE844)
#define R_CREATE ((int  (*)(const char *))0x0C0D2A04)
#define R_OPEN   ((int  (*)(const char *, int))0x0C0D2940)
#define R_READ   ((int  (*)(int, void *, int))0x0C0D2A80)
#define R_WRITE  ((int  (*)(int, const void *, int))0x0C0D2B30)
#define R_CLOSE  ((void (*)(int))0x0C0D2B8C)
#define R_CARDOK ((int  (*)(void))0x0C0EF484)
#define PADINFO  ((const unsigned char *)0x0C179344)
#endif
#ifndef R_MKDIR
#define R_MKDIR  ((int  (*)(const char *))0x0C0D28A8)
#endif
#ifndef R_MEMCPY
#define R_MEMCPY ((void *(*)(void *d, const void *s, int n))0x0C0F4004)   /* Roland's memcpy */
#endif
