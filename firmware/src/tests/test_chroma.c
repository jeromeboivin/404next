/* Host test: chromatic mode per bank (menu, MIDI channels, octaves, keys, MIDI notes, releases, loops, pages,
   saving, pitch). Roland functions are replaced by mocks (mock_chr.h); extra.c is compiled for the PC. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
static int prm[64], patt=1200; static const char *shs=0; static char shbuf[8];
static int mock_cur=26, mock_bank=2, mock_midich=0;
static int g(int id,int pad){ if(id==52) return mock_cur; if(id==53) return mock_bank; if(id==2) return mock_midich; return prm[id]; }
static int dv(int a,int b){return a/b;}
static int pt(void){ return patt*10; }
static void sn(int n){ shs=0; }
static void ss(const char*s,int f){ shs=s; if((unsigned long)s>=0x0C080000 && (unsigned long)s<0x0C140000) strcpy(shbuf,"(rol)"); else strncpy(shbuf,s,7); }   /* Roland's own strings: not on the PC */
#define R_GET g
#define R_DIV dv
#define R_SHOWN sn
#define R_SHOWS ss
static short knobs[3];
#define KNOBPOS knobs
#define R_TEMPO pt
#define DEV
#define SECT(x)
#define CAVE
#define PERSIST
#define section(x) unused
static unsigned char padinfo[120*32];
#define PADINFO ((const unsigned char*)padinfo)
/* a tiny card: one file per path */
static char fname[2][40]; static unsigned char fdata[2][256]; static int flen[2], fwrites;
static int slot_of(const char*p){ for(int i=0;i<2;i++) if(!strcmp(fname[i],p)) return i; for(int i=0;i<2;i++) if(!fname[i][0]){ strcpy(fname[i],p); return i; } return 0; }
static void lk(int n){}
static int cr(const char*p){ int s=slot_of(p); flen[s]=0; return s; }
static int op(const char*p,int m){ for(int i=0;i<2;i++) if(!strcmp(fname[i],p) && flen[i]) return i; return -1; }
static int rd(int f,void*b,int n){ int k=n<flen[f]?n:flen[f]; memcpy(b,fdata[f],k); return k; }
static int wr(int f,const void*b,int n){ memcpy(fdata[f],b,n); flen[f]=n; fwrites++; return n; }
static void cl(int f){} static int cardok(void){return 1;}
#define R_LOCK lk
#define R_UNLOCK lk
#define R_CREATE cr
#define R_OPEN op
#define R_READ rd
#define R_WRITE wr
#define R_CLOSE cl
#define R_CARDOK cardok
#include "mock_chr.h"
#include "extra.c"
#include "mock_erase.h"
#include "ratio.c"
static unsigned mock_ratio_now(int pad) { return chr_ratio(pad, pad_ratio(pad)); }

static int fails=0;
#define CHECK(c, what) do { int ok_=(c); printf("%s: %s\n", ok_?"ok  ":"FAIL", what); if(!ok_) fails++; } while(0)
static int near(unsigned r, int semis){ return r && fabs(1200*log2(r/(65536*pow(2,semis/12.0)))) < 0.1; }   /* within 0.1 cent */
static int note(int kind, int pad){ return chr_request(0, kind, pad, 100); }        /* note handler's play request */
static int orig_notes; static unsigned char orig_ev[4];
static int orig_note(unsigned char *ev){ orig_notes++; memcpy(orig_ev,ev,4); return 0; }   /* Roland's note handler */
static int midi(int ch, int n, int vel){ unsigned char ev[4]={(unsigned char)n,3,(unsigned char)ch,(unsigned char)vel}; return chr_note(ev,orig_note); }
static int pevs; static int pev_orig(void *page, struct event *e){ pevs++; return 0; }
static void play_btn(int id, int val){ struct event e={0,(unsigned char)id,(signed char)val}; mock_page[0]=VT_PLAY; chr_page_event(0,&e,pev_orig); }
static struct page tp;                                      /* the TIME/BPM page */
static int edit_ev(int type, int id, int val){ struct event e={type,(unsigned char)id,(signed char)val}; mock_page[0]=VT_EDIT; return vari_ev(&tp,&e); }
static void edit_draw(void){ mock_page[0]=VT_EDIT; shs=0; vari_display(&tp); }
/* SHIFT + TIME/BPM on the play page, then the TIME/BPM page Roland opens draws for the first time */
static void open_menu(int curpad){ mock_cur=curpad; mock_shift=1; play_btn(40,1); mock_shift=0; tp.mode=5; edit_draw(); }
static void setfp(int pad, unsigned end){ *(unsigned*)(padinfo+pad*32+4)=end; mock_loaded[pad]=end>512; }
static int pgcalls; static int mock_pg(void *page){ pgcalls++; return 5; }   /* Roland's enter / refresh */
static int gate_answer, gate_calls; static int mock_gate_fn(void){ gate_calls++; return gate_answer; }   /* Roland's MIDI note gate */
static int gate(int kind, int ch, int n){ unsigned char ev[4]={(unsigned char)n,(unsigned char)kind,(unsigned char)ch,100}; return chr_gate(ev,mock_gate_fn); }
static const char *CPATH = "/ROLAND/SP-404SX/SMPL/CHROMA.BIN";
static int asked=-1; static int g2(int id,int pad){ asked=pad; return id; }   /* Roland's R_GET, for the HOLD lookup */

static int map_calls; static int map_orig(int ch,int n){ map_calls++; return ch==0&&n>=47&&n<107 ? n-47 : ch==1&&n>=47&&n<107 ? n+13 : -1; }   /* Roland's 0x0C0F1610 */
static void ptnm(int ch,int n,int vel){ unsigned char ev[8]={(unsigned char)n,2,(unsigned char)ch,(unsigned char)vel}; chr_note(ev,orig_note); }
/* Roland's recorder input 0x0C0B9248, and an event as the tap gives it */
static unsigned char rec_ev[8]; static int rec_calls; static int rec_orig(unsigned char *ev){ rec_calls++; memcpy(rec_ev,ev,8); return 5; }
static void rec(int n,int ch,int v){ unsigned char ev[8]={0,(unsigned char)n,(unsigned char)ch,0,(unsigned char)v,64,0,0}; rec_calls=0; chr_ptnrec(ev,rec_orig); }
/* ---- erasing a pattern's chromatic notes (DEL + a held key; mock_erase.h). Bank C (source pad 26, MIDI channel 6) and bank D. */
static void ch_bank(int b,int src,int mode){ chr_tab.b[b].src=(unsigned char)(src+1); chr_tab.b[b].ch=(unsigned char)(b+3); chr_tab.b[b].mode=(unsigned char)mode; }
static void erase_tests(void){
  struct cbank c2=chr_tab.b[2], c3=chr_tab.b[3]; int k,j,o,m,bad;
  mock_page[0]=VT_PTNREC;
  ch_bank(3,40,2);
  for(m=0;m<=8;m+=8){                                       /* MON, POL */
    bad=0;
    for(o=0;o<5;o++) for(k=0;k<12;k++){
      er_clear(); ch_bank(2,26,m|o);
      for(j=0;j<12;j++) er_rec(2,j);                        /* the 12 keys as recorded at this octave */
      for(j=0;j<128;j++) er_add(j,4);                       /* every pitch on the bank's channel (as MIDI records them) */
      er_add(60+k+12*(o-2),5);                              /* the same pitch in bank D */
      er_erase(2,k);
      for(j=0;j<er_len;j++) if(er_tr[j].there != !(er_tr[j].ch==4 && er_tr[j].note==60+k+12*(o-2))) bad++;
      if(er_mode) bad++;
    }
    CHECK(!bad, m ? "POL: erase, all 12 keys at every octave: the held key's pitch goes (keys' and MIDI notes), nothing else; nothing stays held"
                  : "MON: erase, all 12 keys at every octave: the held key's pitch goes (keys' and MIDI notes), nothing else; nothing stays held"); }
  ch_bank(2,26,8|2); er_clear(); er_rec(2,0); er_rec(2,4); er_rec(2,7); er_erase(2,4);
  CHECK(er_tr[0].there && !er_tr[1].there && er_tr[2].there, "a chord loses only the held key's note");
  er_clear(); er_rec(2,0); er_rec(2,4); er_rec(2,7); er_press(2,0); er_press(2,7); er_pass();
  CHECK(!er_tr[0].there && er_tr[1].there && !er_tr[2].there, "two keys held: both notes go, the third stays");
  er_release(2,0); er_clear(); er_press(2,7); er_press(2,0); er_release(2,7); er_rec(2,0); er_rec(2,7); er_pass();
  CHECK(!er_tr[0].there && er_tr[1].there, "  one let go: only the key still held erases");
  er_clear(); for(k=0;k<12;k++) er_rec(2,k); er_erase(2,2);
  CHECK(er_left()==11 && !er_tr[2].there, "the source's own pad held: its pitch, not the whole bank");
  er_clear(); er_rec(2,5); er_press(2,5); er_release(2,5); er_pass(); CHECK(er_left()==1, "a key let go before the note comes by: it stays");
  er_clear(); er_rec(3,5); er_rec(2,5); er_erase(3,5); CHECK(!er_tr[0].there && er_tr[1].there, "the same key in the other chromatic bank: that bank's note only");
  /* plain pad notes under a key (an old pattern): left alone while the mode is on (owner, 2026-12-23) */
  er_clear(); er_add(47+29,0); er_rec(2,5); er_erase(2,5); CHECK(er_tr[0].there && !er_tr[1].there, "an old pattern's plain pad note under a key: stays while the bank is chromatic");
  chr_tab.b[2].src=0; er_erase(2,5); CHECK(!er_tr[0].there, "  the mode off: the pad erases it, as on stock");
  er_clear(); er_add(65,4); er_erase(2,5); CHECK(er_left()==1, "  and the bank's (silent) chromatic notes stay");
  ch_bank(2,26,2); er_clear(); for(j=0;j<128;j+=5){ er_add(j,4); er_add(j,12); er_add(j,0); } er_hold(1); er_pass(); er_hold(0);
  CHECK(er_left()==0 && er_mode==0, "HOLD: everything goes");
  /* no chromatic bank: every pad converts as Roland's; and other banks while one is on */
  { int c,n,rc,rn,b; bad=0;
    for(j=0;j<2;j++){ if(j) chr_tab.b[2].src=chr_tab.b[3].src=0;
      for(b=0;b<10;b++) for(k=0;k<12;k++){ if(!j && (b==2||b==3)) continue;
        er_stock=0; er_conv(b,k,&c,&n); er_stock=1; er_conv(b,k,&rc,&rn); er_stock=0; if(c!=rc||n!=rn) bad++; } }
    CHECK(!bad, "pads of normal banks, and all 120 with no chromatic bank: Roland's channel and note"); }
  /* a key's note is what it records, for every channel value the recorder gives; recording is untouched */
  ch_bank(2,26,8|4); { int c,n; bad=0; for(k=0;k<12;k++){ er_clear(); er_rec(2,k); er_conv(2,k,&c,&n); if(c!=er_tr[0].ch||n!=er_tr[0].note) bad++; } CHECK(!bad, "a held key asks for exactly the note it would record"); }
  /* a note already sounding when it is erased: its note off still reaches chr_note (0x0C0B8BF0), which ends it */
  mock_midich=0; ch_bank(2,26,2); padinfo[26*32+19]=1; kind_ok=1; ptnm(4,65,100); mock_relpad=-2; ptnm(4,65,255);
  CHECK(mock_relpad==26, "a sounding note that is erased: its note off releases the source"); padinfo[26*32+19]=0;
  chr_tab.b[2]=c2; chr_tab.b[3]=c3; mock_page[0]=VT_PLAY; er_clear();
}
/* ---- the octave on the pattern record page: SHIFT + TIME/BPM, CTRL 3. Roland's page: [10] its view, [11] its state (1
   waiting, 2 recording, 3 ErS, 4 rehearsal; 0 before a pad is chosen, and once left); its redraw shows REC and turns the light off */
static int rp[12], rp_ev, rp_leave, rp_view; static struct event rp_last;
static int rp_draw(void *p, struct event *e){ strcpy(shbuf,"REC"); mock_led[LED_BPM]=((int*)p)[10]==4; return 7; }
static int rp_orig(void *p, struct event *e){ rp_ev++; rp_last=*e; if(e->type==0&&e->id==40&&e->val) rp[10]=rp[10]==4?0:4; if(rp_view) rp[10]=3; if(rp_leave) rp[11]=0; return 9; }
static int rpe(int t,int id,int v){ struct event e={t,(unsigned char)id,(s8)v}; rp_ev=0; return chr_rec(rp,&e,rp_orig); }
static int rp_redraw(void *p){ return rp_draw(p,0); }
static int rpr(void){ return chr_recref(rp,rp_redraw); }
static int rp_on(const char *s){ return !strcmp(shbuf,s) && mock_led[LED_BPM]==2; }
static int rp_off(void){ return !strcmp(shbuf,"REC") && mock_led[LED_BPM]!=2; }
static int rp_msgs; static int rp_msg(void *p, int m){ rp_msgs++; if(m==5) rp_draw(p,0); return 6; }   /* its message method: 5, a step of the sequencer */
static int rpm(int m){ rp_msgs=0; return chr_rec_msg(rp,m,rp_msg); }
static void rec_octave_tests(void){
  static const char *txt[5]={"o-2","o-1","o 0","o 1","o 2"};
  struct cbank c2=chr_tab.b[2], c3=chr_tab.b[3]; int i,k,v,o,bad,sb=mock_bank;
  mock_page[0]=VT_PTNREC; mock_bank=2; ch_bank(2,26,8|2); ch_bank(3,40,1); chr_st.menu=0; memset(rp,0,sizeof rp); memset(mock_holdst,0,sizeof mock_holdst); mock_shift=0; mock_pads=0;
  for(bad=0,i=1;i<=4;i++){ rp[11]=i; rp[10]=4; mock_shift=1; rpe(0,40,1); if(rp_ev||!rp_on("o 0")||rp[10]) bad++; mock_shift=0; rpe(0,40,0); rpr(); if(!rp_on("o 0")) bad++;
    rpe(0,40,1); if(rp_ev) bad++; rpr(); if(!rp_off()||rp[10]) bad++; }
  CHECK(!bad, "record page: SHIFT + TIME/BPM shows the octave (waiting, REC, ErS, REH), TIME/BPM blinks; it stays through the redraws; TIME/BPM closes it, the light goes out");
  for(bad=0,i=1;i<=4;i++){ rp[11]=i; mock_shift=1; rpe(0,40,1); mock_shift=0; for(k=0;k<8;k++){ rpm(k); if(rp_msgs!=(k!=5)||!rp_on("o 0")) bad++; }
    rpe(0,40,1); for(k=0;k<8;k++) if(rpm(k)!=6||rp_msgs!=1) bad++; if(!rp_off()) bad++; }
  CHECK(!bad, "  the sequencer's steps don't draw over it (each state); every other message, and all once it is closed, are Roland's");
  rpe(0,40,1); CHECK(rp_ev==1 && rp[10]==4, "  closed: TIME/BPM is Roland's tempo view"); rp[10]=0;
  rp[11]=2; mock_shift=1; rpe(0,40,1); rpe(0,40,1); mock_shift=0; CHECK(rp_on("o 0"), "  SHIFT + TIME/BPM again: it stays");
  for(bad=0,v=0;v<128;v++){ rpe(1,2,v); o=(v*5)>>7; if(rp_ev||chr_tab.b[2].mode!=(8|o)||!rp_on(txt[o])) bad++; }
  CHECK(!bad && chr_tab.b[2].src==27 && chr_tab.b[2].ch==5, "CTRL 3 over all 128 positions: -2..+2, shown; POL, source and channel stay; Roland doesn't get it");
  rpe(1,1,0); CHECK(rp_ev==1 && chr_tab.b[2].src==27 && chr_tab.b[2].mode==(8|4), "CTRL 2 is Roland's: the bank stays on");
  rpe(1,2,60);
  for(bad=0,k=0;k<12;k++){ mock_pads=1u<<k; rpe(1,2,127); if(rp_ev||(chr_tab.b[2].mode&7)!=2||!rp_on("o 0")) bad++; mock_pads=0; mock_holdst[24+k]=3; rpe(1,2,127); if((chr_tab.b[2].mode&7)!=2) bad++; mock_holdst[24+k]=0; }
  CHECK(!bad, "a key held or latched (each of the 12): the octave stays");
  mock_holdst[36]=3; rpe(1,2,127); CHECK((chr_tab.b[2].mode&7)==4, "  a pad latched in another bank: no matter"); mock_holdst[36]=0; rpe(1,2,60);
  /* the pads' events are Roland's; recording and erasing follow */
  rpe(0,5,1); CHECK(rp_ev==1 && rp_last.id==5 && rp_on("o 0"), "a pad: Roland's, the octave stays shown");
  er_clear(); er_rec(2,4); rpe(1,2,127); er_rec(2,4); CHECK(er_tr[0].note==64 && er_tr[1].note==88, "recorded before and after a change: each at its octave");
  er_erase(2,4); CHECK(er_tr[0].there && !er_tr[1].there, "erasing: the octave set now"); rpe(1,2,60); er_erase(2,4); CHECK(!er_tr[0].there, "  changed back: the other one");
  /* the bank shown */
  mock_bank=3; rpr(); CHECK(rp_on("o-1"), "bank D (chromatic): its octave"); rpe(1,2,127); CHECK((chr_tab.b[3].mode&7)==4 && (chr_tab.b[2].mode&7)==2, "  CTRL 3 sets bank D's, not C's");
  mock_bank=0; rpr(); CHECK(rp_off(), "a normal bank: it closes"); mock_bank=2; rpr(); CHECK(rp_off(), "  and stays closed back in bank C");
  /* other views of the page don't open under it; leaving the page closes it */
  { static const int id[3]={23,24,39}; for(bad=0,i=0;i<3;i++){ mock_shift=1; rpe(0,40,1); mock_shift=0; rp_view=1; rpe(0,id[i],1); rp_view=0; if(rp_ev!=1||rp[10]||!rp_on("o 0")) bad++; } CHECK(!bad, "the page's other views (buttons 23, 24, START/END/LEVEL) don't open under it: no knob sets something not shown"); }
  mock_shift=1; rpe(0,40,1); mock_shift=0; strcpy(shbuf,"PLY"); mock_led[LED_BPM]=0; rp_leave=1; rpe(0,34,1); rp_leave=0;
  CHECK(rp_ev==1 && rp_last.id==34 && !strcmp(shbuf,"PLY") && !mock_led[LED_BPM], "CANCEL: Roland's; nothing drawn over the page it goes to");
  rpr(); rp[11]=1; rpr(); CHECK(rp_off(), "  back on the record page: closed");
  /* DEL with a pad held to erase */
  mock_erarels=0; rp[11]=3; rpe(0,31,1); CHECK(mock_erarels==1 && mock_erarel_bank==2 && rp_ev==1, "DEL in ErS, a chromatic bank: the pads held are let go first");
  rpe(0,31,0); mock_bank=0; rpe(0,31,1); CHECK(mock_erarels==1, "  not at DEL's release, or in a normal bank");
  /* the settings file waits */
  mock_bank=2; rp[11]=2; chr_st.dirty=900; rpr(); CHECK(chr_st.dirty==1, "a change waits for its save until the page is left"); chr_st.dirty=0; rpr(); CHECK(chr_st.dirty==0, "  nothing to save: nothing");
  /* no chromatic bank, or none shown: Roland's page as it is */
  for(bad=0,i=0;i<2;i++){ mock_bank=i?2:0; if(i) chr_tab.b[2].src=chr_tab.b[3].src=0;
    for(mock_shift=0;mock_shift<2;mock_shift++) for(rp[11]=0;rp[11]<5;rp[11]++) for(k=0;k<128;k++) for(v=0;v<2;v++){ int s=rp[11]; rp[10]=0; if(rpe(v,k,1)!=9||rp_ev!=1||rp_last.id!=k||rp[11]!=s||rpr()!=7||!rp_off()||mock_erarels!=1) bad++; } }
  CHECK(!bad, "a normal bank, and no chromatic bank at all: every button and knob, with and without SHIFT, is Roland's");
  mock_bank=2; chr_tab.b[2]=c2; rp[11]=0; mock_shift=1; rpe(0,40,1); mock_shift=0; CHECK(rp_ev==1, "before a pattern's pad is chosen: Roland's");
  chr_tab.b[2]=c2; chr_tab.b[3]=c3; mock_bank=sb; mock_page[0]=VT_PLAY; chr_st.menu=0; chr_st.dirty=0; memset(mock_led,0,sizeof mock_led); er_clear();
}
int main(){
  chr_st.ram = 1;                                /* (the first tick past the UI guard has run: pads play; test_boot covers before) */
  setfp(26,40000); setfp(30,50000); setfp(13,60000); setfp(70,30000);     /* C3, C7, B2, F11 have samples */
  st_tick(0,100);                                          /* boot: loads (no CHROMA.BIN yet) */
  CHECK(chr_tab.magic==CHR_MAGIC && !chr_tab.b[2].src, "boot without CHROMA.BIN: every bank off");
  /* off: everything stock */
  mock_page[0]=VT_PLAY; note(6,30); CHECK(mock_play_pad==30 && mock_attack==UNITY, "off: C7 plays itself");
  note(6,25); CHECK(mock_play_pad==-2, "off: an empty pad plays nothing");
  CHECK(midi(5,60,100)==0 && orig_notes==1, "off: MIDI notes go to Roland");
  /* opening the menu */
  mock_shift=0; play_btn(40,1); CHECK(chr_st.want==0, "TIME/BPM alone: no menu");
  mock_shift=1; mock_fwdmode=1; play_btn(40,1); CHECK(chr_st.want==0, "FWD mode: Roland's SHIFT + TIME/BPM untouched");
  mock_fwdmode=0; pevs=0; play_btn(40,1); CHECK(chr_st.want==1 && pevs==1, "SHIFT + TIME/BPM: menu asked, Roland still opens the TIME/BPM page");
  play_btn(5,1); CHECK(chr_st.want==0, "any other button press cancels the request (page didn't open)");
  mock_shift=0; mock_midich=0; open_menu(26);
  CHECK(tp.mode==MODE_CHR && chr_tab.b[2].src==27 && chr_tab.b[2].ch==2 && chr_tab.b[2].mode==2 && chr_st.dirty,
        "menu for C3: bank C on, source C3, MIDI channel 3 (SP uses 1 and 2), mono, octave 0");
  CHECK(!strcmp(shbuf,"C 3"), "display: C 3");
  { mock_shift=1; mock_held=0; struct page q={0,7,0,0}; struct event e={0,40,1}; mock_cur=26; mock_page[0]=VT_EDIT;
    CHECK(vari_ev(&q,&e)==1 && q.mode==MODE_CHR, "SHIFT + TIME/BPM while already on the TIME/BPM page: menu"); mock_shift=0; }
  /* knobs: CTRL 1 the MIDI channel (never on / off), CTRL 2 OFF / MON / POL in thirds, CTRL 3 the octave; at once */
  edit_ev(1,1,127); CHECK(chr_tab.b[2].src==27 && (chr_tab.b[2].mode&8) && !strcmp(shbuf,"POL"), "CTRL 2 fully right: POL, the bank on");
  edit_ev(1,1,64); CHECK(chr_tab.b[2].src==27 && !(chr_tab.b[2].mode&8) && !strcmp(shbuf,"MON"), "CTRL 2 centre: MON");
  { int bad=0; for(int pass=0;pass<2;pass++) for(int i=0;i<128;i++){ int v=pass?127-i:i; edit_ev(1,1,v);
      const char *want = v<43 ? "(off)" : v<85 ? "MON" : "POL";
      int on=chr_tab.b[2].src==27, pol=(chr_tab.b[2].mode&8)!=0;
      if(v<43 ? (on || shs!=STR_OFF) : (!on || pol!=(v>=85) || strcmp(shbuf,want))) bad=1; }
    CHECK(!bad, "CTRL 2 over all 128 positions, both ways: OFF below 43, MON 43..84, POL 85 and up, its text shown"); }
  CHECK((chr_tab.b[2].mode&7)==2 && chr_tab.b[2].ch==2, "  channel and octave untouched by CTRL 2");
  edit_ev(1,1,64); chr_st.dirty=0; edit_ev(1,1,100);
  CHECK((chr_tab.b[2].mode&8) && chr_st.dirty, "MON -> POL: marked to save");
  chr_st.dirty=0; edit_ev(1,1,120); CHECK(!chr_st.dirty, "  turning within POL: nothing to save");
  edit_ev(1,2,0); CHECK((chr_tab.b[2].mode&8) && (chr_tab.b[2].mode&7)==0, "  CTRL 3 keeps POL");
  edit_ev(1,2,64); edit_ev(1,1,0); edit_ev(1,1,127);
  CHECK(chr_tab.b[2].src==27 && (chr_tab.b[2].mode&8) && (chr_tab.b[2].mode&7)==2, "OFF -> POL: the bank on in POL, octave kept");
  edit_ev(1,1,64);
  edit_ev(1,2,0); CHECK((chr_tab.b[2].mode&7)==0 && !strcmp(shbuf,"o-2"), "CTRL 3 left: o-2");
  edit_ev(1,2,127); CHECK((chr_tab.b[2].mode&7)==4 && !strcmp(shbuf,"o 2"), "CTRL 3 right: o 2");
  edit_ev(1,2,64); CHECK((chr_tab.b[2].mode&7)==2 && !strcmp(shbuf,"o 0"), "CTRL 3 centre: o 0");
  mock_relpad=-2; edit_ev(1,1,0); CHECK(!chr_tab.b[2].src && shs==STR_OFF && mock_relpad==26, "CTRL 2 fully left: OFF at once, the note sounding is released (a HOLD latch on a key would keep it)");
  mock_relpad=-2; edit_ev(1,1,42); CHECK(!chr_tab.b[2].src && shs==STR_OFF && mock_relpad==-2, "CTRL 2 anywhere in its left third: OFF, nothing more released");
  CHECK(edit_ev(0,5,1)==0 && tp.mode==MODE_CHR, "menu with the bank OFF: a pad press goes to Roland (which leaves the page for another pad)");
  CHECK(edit_ev(0,5,0)==0, "and its release too");
  mock_page[0]=VT_PLAY; note(6,25); CHECK(mock_play_pad==-2, "OFF: bank C pads are plain pads again");
  edit_ev(1,0,127); CHECK(!chr_tab.b[2].src && chr_tab.b[2].ch==15 && !strcmp(shbuf,"C16"), "bank OFF, CTRL 1 fully right: C16 picked, the bank stays off");
  mock_page[0]=VT_PLAY; note(6,25); CHECK(mock_play_pad==-2, "  (bank C pads still plain pads)");
  edit_ev(1,1,64); CHECK(chr_tab.b[2].src==27 && chr_tab.b[2].ch==15 && !strcmp(shbuf,"MON") && chr_st.dirty, "CTRL 2 to MON: the bank on again, on CTRL 1's channel");
  edit_ev(1,0,0); CHECK(chr_tab.b[2].src==27 && chr_tab.b[2].ch==2 && !strcmp(shbuf,"C 3"), "CTRL 1 fully left: the first free channel (no OFF there any more), the bank stays on");
  { int seen=0, bad=0, last=-2; for(int v=0;v<128;v++){ edit_ev(1,0,v); int c=chr_tab.b[2].ch;
      if(!chr_tab.b[2].src || c==0||c==1) bad=1; if(c!=last){ seen++; last=c; } }
    CHECK(!bad && seen==14, "CTRL 1 sweep: the 14 free channels, never the SP's own, never OFF"); }
  edit_ev(1,0,0);
  mock_midich=-1; { int ok=0; for(int v=0;v<128;v++){ edit_ev(1,0,v); if(chr_tab.b[2].src && chr_tab.b[2].ch==0) ok=1; }
    CHECK(ok, "SP's MIDI off: channel 1 is free too"); } mock_midich=0; edit_ev(1,0,0);
  edit_ev(1,1,0); mock_midich=2; edit_ev(1,1,64);
  CHECK(chr_tab.b[2].src==27 && chr_tab.b[2].ch==0 && !strcmp(shbuf,"MON"), "CTRL 2 to MON when the channel picked has been taken meanwhile: the first free one");
  mock_midich=0; edit_ev(1,0,0); CHECK(chr_tab.b[2].ch==2, "(back on C 3)");
  CHECK(edit_ev(0,5,1)==1, "menu with the bank chromatic: a pad press doesn't leave the page (the key plays)");
  mock_setpage_slot=-1; CHECK(edit_ev(0,40,1)==1 && !chr_st.menu && mock_setpage_slot==1, "menu: TIME/BPM leaves for the main screen");
  open_menu(26); mock_setpage_slot=-1; mock_shift=1;
  CHECK(edit_ev(0,40,1)==1 && chr_st.menu && tp.mode==MODE_CHR && mock_setpage_slot==-1 && chr_tab.b[2].src==27,
        "menu: SHIFT + TIME/BPM stays in the menu, bank stays on (not taken by Roland)");
  mock_fwdmode=1; CHECK(edit_ev(0,40,1)==1 && !chr_st.menu && mock_setpage_slot==1, "menu, FWD mode: SHIFT + TIME/BPM leaves");
  mock_fwdmode=0; mock_shift=0;
  mock_setpage_slot=-1; CHECK(edit_ev(0,40,0)==0 && mock_setpage_slot==-1, "TIME/BPM release: nothing");
  /* SHIFT + TIME/BPM held, CANCEL: the bank turns off (issue #2) */
  open_menu(26);
  CHECK(edit_ev(0,34,1)==0 && chr_tab.b[2].src==27, "menu: CANCEL alone goes to Roland, bank stays");
  mock_shift=1; CHECK(edit_ev(0,34,1)==0 && chr_tab.b[2].src==27, "menu: SHIFT + CANCEL without TIME/BPM held goes to Roland");
  mock_held=1; CHECK(edit_ev(0,34,0)==0 && chr_tab.b[2].src==27, "CANCEL release: nothing");
  mock_held=0; edit_ev(1,1,0); CHECK(!chr_tab.b[2].src && chr_st.menu, "(CTRL 2 fully left: OFF, menu open)");
  mock_setpage_slot=-1; chr_st.dirty=0;
  CHECK(edit_ev(0,40,1)==1 && chr_tab.b[2].src==27 && chr_st.dirty && chr_st.menu && mock_setpage_slot==-1,
        "menu, bank OFF: SHIFT + TIME/BPM turns it on again and stays in the menu");
  edit_draw(); CHECK(tp.mode==MODE_CHR && !strcmp(shbuf,"C 3"), "and the menu shows its channel again");
  CHECK(edit_ev(0,34,1)==0 && chr_st.menu, "CANCEL with TIME/BPM no longer held goes to Roland");
  mock_held=1; mock_setpage_slot=-1; chr_st.dirty=0; mock_relpad=-2;
  CHECK(edit_ev(0,34,1)==1 && !chr_tab.b[2].src && chr_st.dirty && !chr_st.menu && mock_setpage_slot==1 && mock_relpad==26,
        "SHIFT + TIME/BPM held + CANCEL: bank off, its note released, and the menu closes for the main screen");
  mock_shift=0; mock_held=0;
  { int keys=0; for(int k=0;k<12;k++) if(chr_keyof(24+k)>=0) keys++; CHECK(!keys, "after CANCEL: bank C pads are normal pads"); }
  open_menu(26); CHECK(chr_tab.b[2].src==27, "SHIFT + TIME/BPM on the source pad turns it on again");
  edit_ev(0,40,1);
  tp.mode=MODE_CHR; edit_draw(); CHECK(tp.mode==7, "a left-over mode 9 later falls back to the CTRL 1 view");
  /* keys */
  mock_page[0]=VT_PLAY;
  { int all=1; for(int k=0;k<12;k++){ note(6,24+k); if(mock_play_pad!=26 || !near(mock_attack,k) || chr_st.key[2]!=25+k) all=0; }
    CHECK(all, "bank C pads 1..12 play C3 at 0..+11 (empty pads too), from the first block on"); }
  note(6,24); CHECK(mock_attack==UNITY, "pad 1 = the sample's own pitch, exactly");
  open_menu(26); edit_ev(1,2,127); edit_ev(0,40,1);
  mock_page[0]=VT_PLAY; note(6,24); CHECK(mock_attack==UNITY*4, "octave +2: pad 1 = +24 (4x)");
  note(6,35); CHECK(near(mock_attack,35), "octave +2: pad 12 = +35");
  open_menu(26); edit_ev(1,2,0); edit_ev(0,40,1);
  mock_page[0]=VT_PLAY; note(6,24); CHECK(mock_attack==UNITY/4, "octave -2: pad 1 = -24 (1/4)");
  open_menu(26); edit_ev(1,2,64); edit_ev(0,40,1);
  mock_page[0]=VT_PLAY;
  note(6,30); CHECK(mock_play_pad==26 && near(mock_attack,6), "C7 (with its own sample) is a key too: +6");
  note(6,70); CHECK(mock_play_pad==70 && mock_attack==UNITY, "other banks play as stock");
  note(1,30); CHECK(mock_play_pad==30, "pattern playback is never remapped");
  note(6,31); chr_play(6,26,100); CHECK(mock_play_pad==26 && near(mock_attack,7), "Roland restarting the source (MARK, panel kind, no key): keeps the note (+7)");
  chr_play(2,26,100); CHECK(mock_attack==UNITY, "pattern playback of the source: its own pitch");
  note(6,31); chr_play(1,26,100); CHECK(mock_attack==UNITY, "any other kind of start: its own pitch");
  note(6,31); mock_page[0]=0x0C12EF24u; chr_play(6,26,100); CHECK(mock_attack==UNITY, "a panel start of the source on another page: its own pitch");
  mock_page[0]=VT_PLAY;
  note(3,28); CHECK(mock_play_pad==26 && near(mock_attack,4), "MIDI on the SP's own channel hitting a key: +4");
  /* TIME/BPM and START/END/LEVEL views: keys keep the page; other banks as stock */
  mock_bank=2; tp.mode=7; CHECK(edit_ev(0,5,1)==1, "TIME/BPM view: a key of the chromatic bank keeps the page");
  tp.mode=1; CHECK(edit_ev(0,9,1)==1, "START/END/LEVEL view: a key keeps the page");
  CHECK(edit_ev(0,9,0)==0, "its release goes to Roland");
  mock_bank=5; tp.mode=7; CHECK(edit_ev(0,5,1)==0, "a pad of a normal bank: to Roland (stock: leaves for that pad)");
  mock_bank=2; mock_page[0]=VT_PLAY;
  /* HOLD: GATE is asked for the pressed pad; keys answer with the source's */
  { mock_page[0]=VT_PLAY; chr_holdget(38,29,g2); CHECK(asked==26, "HOLD's GATE lookup for a key: the source's (C3)");
    chr_holdget(38,70,g2); CHECK(asked==70, "for a normal pad: its own");
    mock_page[0]=0x0C12EFE0u; chr_holdget(38,29,g2); CHECK(asked==29, "pattern mode: its own (stock)");
    mock_page[0]=VT_PLAY; }
  /* HOLD on one voice: a new note drops the latch of keys latched earlier; held keys and other banks keep theirs */
  mock_holdst[28]=3; mock_holdst[29]=2; mock_holdst[30]=1; mock_holdst[70]=3;
  note(6,31); CHECK(!mock_holdst[28] && mock_holdst[29]==2 && mock_holdst[30]==1 && mock_holdst[70]==3,
                    "a key plays: the bank's latched keys are unlatched, held keys and other banks untouched");
  mock_holdst[28]=3; midi(2,64,100); CHECK(!mock_holdst[28], "a MIDI note on the bank's channel: unlatched too");
  mock_holdst[28]=3; chr_play(6,26,100); CHECK(mock_holdst[28]==3, "Roland restarting the source (no key): latch kept");
  chr_play(1,26,100); CHECK(mock_holdst[28]==3, "pattern playback of the source: latch kept");
  memset(mock_holdst,0,sizeof mock_holdst);
  /* HOLD release-all keeps latched pads that play; the source (C3, bit 2) plays the bank's keys */
  { mock_pmask[2]=1u<<2; CHECK(chr_playmask(2)==0xFFF, "release-all: while the source plays, every key of the bank counts as playing");
    mock_pmask[2]=0; CHECK(chr_playmask(2)==0, "nothing playing: the keys neither");
    mock_pmask[5]=1u<<3; CHECK(chr_playmask(5)==1u<<3, "a normal bank: Roland's answer");
    mock_pmask[2]=1u<<2; chr_tab.b[2].src=0; CHECK(chr_playmask(2)==1u<<2, "bank turned off: Roland's answer");
    chr_tab.b[2].src=27; mock_pmask[2]=mock_pmask[5]=0; }
  /* pages */
  mock_page[0]=0x0C12EFE0u; note(6,30); CHECK(mock_play_pad==30, "pattern mode (pattern select page): stock pads");
  mock_page[0]=VT_RESMP; mock_page[2]=1; note(6,30); CHECK(mock_play_pad==30, "resample, choosing destination: stock pads");
  mock_page[2]=5; note(6,30); CHECK(mock_play_pad==26, "resample REC: keys play");
  mock_page[0]=VT_EDIT; note(6,31); CHECK(mock_play_pad==26 && near(mock_attack,7), "TIME/BPM page: keys play");
  mock_page[0]=VT_PLAY; mock_page[2]=0;
  /* releases (gate) */
  note(6,31); mock_relpad=-2;
  chr_release(28); CHECK(mock_relpad==-2, "releasing another key does nothing");
  chr_release(31); CHECK(mock_relpad==26, "releasing the sounding key releases the source");
  chr_release(70); CHECK(mock_relpad==70, "other bank: stock release");
  /* MIDI on the bank's channel */
  orig_notes=0;
  midi(2,60,100); CHECK(mock_play_pad==26 && mock_attack==UNITY && orig_notes==0, "MIDI ch 3 note 60 (middle C): own pitch");
  CHECK(mock_req_kind==K_MIDI && mock_play_kind==K_MIDI, "  started as a MIDI note (kind 3): a pattern's stop leaves it playing");
  midi(2,72,100); CHECK(near(mock_attack,12), "note 72: +12");
  midi(2,95,100); CHECK(near(mock_attack,35), "note 95 (B6): +35");
  mock_play_pad=-9; midi(2,96,100); CHECK(mock_play_pad==-9 && orig_notes==0, "note 96 and above: silent");
  midi(2,127,100); CHECK(mock_play_pad==-9, "note 127: silent");
  midi(2,0,100); CHECK(near(mock_attack,-60), "note 0: -60 (1/32 speed)");
  midi(2,48,100); mock_relpad=-2;
  midi(2,50,0); CHECK(mock_relpad==-2, "note off of another note: nothing");
  midi(2,48,0); CHECK(mock_relpad==26, "note off of the sounding note: release");
  midi(2,48,100); mock_relpad=-2; { unsigned char ev[4]={48,3,2,255}; chr_note(ev,orig_note); } CHECK(mock_relpad==26, "release marker 255 = note off");
  midi(2,48,100); mock_relpad=-2; chr_release(24); CHECK(mock_relpad==-2, "a pad release doesn't stop a MIDI note");
  midi(4,60,100); CHECK(orig_notes==1 && orig_ev[2]==4, "MIDI on another channel: to Roland");
  { unsigned char ev[4]={60,6,2,100}; orig_notes=0; chr_note(ev,orig_note); CHECK(orig_notes==1, "panel events: to Roland"); }
  mock_page[0]=0x0C12EFE0u; midi(2,62,100); CHECK(mock_play_pad==26 && near(mock_attack,2), "MIDI chromatic works on any page");
  mock_page[0]=VT_PLAY;
  /* MIDI while resampling: Roland's gate drops every MIDI note while the sampler records */
  gate_answer=0; mock_page[0]=VT_RESMP; mock_page[2]=5;
  CHECK(gate(3,2,60)==1, "resample REC: a note on bank C's channel gets through Roland's gate");
  mock_page[2]=4; CHECK(gate(3,2,60)==1, "resample RDY: gets through");
  gate_calls=0; CHECK(gate(3,4,60)==1 && gate(3,0,60)==1 && gate_calls==0, "resample REC: any MIDI note gets through (other channels, the SP's own)");
  mock_page[2]=1; CHECK(gate(3,2,60)==0, "choosing the resample destination: Roland's answer (dropped)");
  mock_page[0]=0x0C12F4F4u; mock_page[2]=5; CHECK(gate(3,2,60)==0, "sampling (not resampling): Roland's answer");
  mock_page[0]=VT_PLAY; gate_answer=1; CHECK(gate(3,2,60)==1 && gate(3,4,60)==1, "not sampling: Roland's answer (allowed)");
  gate_answer=0; CHECK(gate(3,2,60)==0, "main screen: never forced open");
  chr_tab.b[2].src=0; mock_page[0]=VT_RESMP; mock_page[2]=5; CHECK(gate(3,2,60)==1, "resample REC: notes pass even with no chromatic bank");
  CHECK(gate(6,2,60)==0, "resample REC: panel events never come this way (Roland's answer)");
  mock_page[2]=4; gate_calls=0; CHECK(chr_gate2(mock_gate_fn)==1 && gate_calls==0, "note handlers' gate at RDY: open (the note plays and starts the recording)");
  mock_page[2]=5; CHECK(chr_gate2(mock_gate_fn)==1, "note handlers' gate at REC: open");
  mock_page[2]=1; gate_calls=0; CHECK(chr_gate2(mock_gate_fn)==0 && gate_calls==1, "note handlers' gate choosing the destination: Roland's answer");
  mock_page[0]=0x0C12F4F4u; mock_page[2]=5; CHECK(chr_gate2(mock_gate_fn)==0, "note handlers' gate while sampling: Roland's answer");
  mock_page[0]=VT_PLAY; gate_answer=1; CHECK(chr_gate2(mock_gate_fn)==1, "note handlers' gate elsewhere: Roland's answer");
  gate_answer=0;
  chr_tab.b[2].src=27; mock_page[0]=VT_RESMP; mock_page[2]=5;
  midi(2,64,100); CHECK(mock_play_pad==26 && near(mock_attack,4), "resample REC: the MIDI note then plays the source at +4");
  mock_page[2]=4; mock_kicks=0; midi(2,60,100); CHECK(mock_kicks==1 && mock_play_pad==26, "resample RDY: a chromatic MIDI note first lets the armed sampler start (as a pad does)");
  mock_kicks=0; midi(2,60,0); CHECK(mock_kicks==1, "every chromatic MIDI event does (like Roland's handler)");
  mock_kicks=0; midi(4,60,100); CHECK(mock_kicks==0 && orig_notes>0, "other channels: Roland's own handler does it");

  /* MIDI EXT SOURCE (note 46 on the unit's channel; v2.40 test build G): Roland's MIDI path turns the input on itself;
     the note handler would only kick an armed sampler, which must not start the recording */
  mock_midich=0; mock_page[2]=3;                              /* RDY (Roland arms at 3) */
  orig_notes=0; mock_kicks=0; midi(0,46,100);
  CHECK(orig_notes==0 && mock_kicks==0, "resampling RDY: MIDI EXT SOURCE (note 46, unit's channel): no note handler, no kick (the recording doesn't start)");
  midi(0,46,0); CHECK(orig_notes==0 && mock_kicks==0, "  its note off: nothing either");
  mock_page[2]=5; midi(0,46,100); CHECK(orig_notes==0, "  at REC: the same");
  mock_page[0]=0x0C12EFE0u; chr_st.rsp=1; midi(0,46,100); CHECK(orig_notes==0, "  on the pattern page while resampling: the same");
  chr_st.rsp=0; mock_page[0]=VT_RESMP; mock_page[2]=3;
  midi(1,46,100); CHECK(orig_notes==1, "  note 46 on another channel: Roland's");
  midi(0,47,100); CHECK(orig_notes==2, "  another note on the unit's channel: Roland's (it starts the recording, as before)");
  mock_page[0]=VT_PLAY; mock_page[2]=0; orig_notes=0;
  midi(0,46,100); CHECK(orig_notes==1, "  not resampling: MIDI EXT SOURCE is Roland's");
  mock_page[0]=VT_RESMP; mock_page[2]=1; midi(0,46,100); CHECK(orig_notes==2, "  choosing the destination (not armed): Roland's");
  mock_page[0]=VT_PLAY; mock_page[2]=0;
  /* a second chromatic bank */
  open_menu(13); edit_ev(0,40,1);
  CHECK(chr_tab.b[1].src==14 && chr_tab.b[1].ch==3 && chr_tab.b[2].ch==2, "menu for B2: bank B on, next free channel (4)");
  mock_page[0]=VT_PLAY;
  note(6,17); CHECK(mock_play_pad==13 && near(mock_attack,5), "bank B keys play B2");
  note(6,27); CHECK(mock_play_pad==26 && near(mock_attack,3), "bank C keys still play C3");
  CHECK(near(chr_ratio(13,UNITY),5) && near(chr_ratio(26,UNITY),3), "each source keeps its own pitch");
  midi(3,67,100); CHECK(mock_play_pad==13 && near(mock_attack,7), "MIDI ch 4 plays bank B");
  open_menu(13); { int bad=0; for(int v=0;v<128;v++){ edit_ev(1,0,v); if(chr_tab.b[1].src && chr_tab.b[1].ch==2) bad=1; }
    CHECK(!bad, "bank B's CTRL 1 never offers bank C's channel"); edit_ev(1,0,0); CHECK(chr_tab.b[1].ch==3, "  (fully left: its first free one)"); edit_ev(0,40,1); }
  open_menu(26); CHECK(chr_tab.b[2].src==27 && chr_tab.b[2].ch==2, "reopening bank C's menu keeps its settings"); edit_ev(0,40,1);
  open_menu(30); CHECK(chr_tab.b[2].src==31, "menu opened on C7: C7 is bank C's new source"); edit_ev(0,40,1);
  open_menu(26); edit_ev(0,40,1);
  /* loops (mono): another key switches note, the sounding one stops it */
  mock_loop=1; mock_gate=0; mock_playing=-1; mock_page[0]=VT_PLAY; note(6,24);
  mock_stops=0; mock_vfree=0; note(6,29); CHECK(mock_playing==26 && near(mock_attack,5) && mock_stops==1 && mock_vfree==11, "loop: another key switches note");
  mock_stops=0; note(6,29); CHECK(mock_play_pad==-3 && mock_playing==-1 && mock_stops==0, "loop: same key again stops it");
  mock_loop=0; mock_playing=-1;
  /* pitch: every semitone, any speed, clamps */
  { int ok=1; for(int k=4;k<=S0+S_MAX;k++){ chr_st.cur[2]=(unsigned char)k; for(u32 r=0x4000;r<=R_MAX;r+=0x1357){ u32 x=chr_ratio(26,r);
      double w=r*pow(2,(k-S0)/12.0); if(w>V_MAX) w=V_MAX; if(x==0||x>V_MAX||fabs(x-w)>w/4000+2) ok=0; } }
    CHECK(ok, "every pitch x every speed: right ratio, never 0, never 8x or more"); }
  { int ok=1; for(int k=0;k<256;k++){ chr_st.cur[2]=(unsigned char)k; u32 x=chr_ratio(26,UNITY); if(x==0||x>V_MAX) ok=0; }
    CHECK(ok, "any stored byte: a safe speed"); }
  chr_st.cur[2]=0;
  /* saving */
  fwrites=0; chr_st.dirty=1; st_tick(0,600); CHECK(fwrites==0, "not written within a second of the change");
  st_tick(0,600); CHECK(fwrites==1 && flen[slot_of(CPATH)]==(int)sizeof chr_tab, "written 1 s after the change");
  struct ctab saved=chr_tab;
  memset(&chr_tab,0,sizeof chr_tab); vari_need_load=1; st_tick(0,100);
  CHECK(!memcmp(&chr_tab,&saved,sizeof saved), "power-on: settings come back from CHROMA.BIN");
  CHECK(chr_st.cur[2]==0, "and every source starts at its own pitch");
  chr_tab.b[2].mode|=8; chr_st.dirty=1; st_tick(0,600); st_tick(0,600);
  CHECK(fdata[slot_of(CPATH)][4+4*2+2]==(2|8), "POL saved: mode bit 3 in CHROMA.BIN, same layout");
  memset(&chr_tab,0,sizeof chr_tab); vari_need_load=1; st_tick(0,100);
  CHECK(chr_tab.b[2].src==27 && chr_tab.b[2].mode==(2|8), "  and back after power-on");
  { unsigned m; memcpy(&m,fdata[slot_of(CPATH)],4); CHECK(m==CHR_MAGIC && flen[slot_of(CPATH)]==(int)sizeof chr_tab, "  magic still CHR1, size unchanged"); }
  mock_cur=27; open_menu(27); CHECK(chr_tab.b[2].src==28 && !(chr_tab.b[2].mode&8), "another pad made the source: it starts at MON");
  edit_ev(0,40,1); chr_tab.b[2].src=27; chr_tab.b[2].fp=pad_fp(26);
  chr_tab.b[2].mode=2; chr_st.dirty=1; st_tick(0,600); st_tick(0,600); saved=chr_tab;
  setfp(13,61000); st_tick(0,100); CHECK(!chr_tab.b[1].src && chr_st.dirty, "B2's sample replaced: bank B turns off (saved later)");
  setfp(13,60000);
  fdata[slot_of(CPATH)][4+4*0]=200; vari_need_load=1; st_tick(0,100);
  CHECK(!chr_tab.b[0].src, "invalid entry in the file: that bank off");
  { int ok=1; srand(7); for(int i=0;i<300;i++){ unsigned char *f=fdata[slot_of(CPATH)]; for(int j=4;j<44;j++) f[j]=(unsigned char)rand();
      vari_need_load=1; st_tick(0,100);
      for(int b=0;b<10;b++){ struct cbank *c=&chr_tab.b[b]; if(c->src && (c->src>120 || (c->src-1)/12!=b || c->ch>15 || ((c->mode&7)>4 || c->mode>15))) ok=0; } }
    CHECK(ok, "random file contents: only valid banks survive"); }
  memcpy(&chr_tab,&saved,sizeof saved); chr_tab.b[1].src=0;
  /* C.ON on the play page */
  mock_bank=2; mock_msgs=0; pgcalls=0; chr_page_enter(0,mock_pg); chr_page_refresh(0,mock_pg);
  CHECK(mock_msgs==1 && mock_msg==chr_on_s && pgcalls==2, "main screen on a chromatic bank: C.ON (after Roland's enter and refresh)");
  chr_page_refresh(0,mock_pg); CHECK(mock_msgs==1, "drawn once, not every refresh");
  note(6,25); chr_page_refresh(0,mock_pg); CHECK(mock_msgs==2, "after a chromatic note: C.ON again");
  mock_bank=5; chr_page_enter(0,mock_pg); mock_msgs=0; chr_page_refresh(0,mock_pg); CHECK(mock_msgs==0, "on a normal bank: nothing drawn");
  /* ---- chromatic notes in patterns (build B). The recorder gets each note as its own 8-byte event: [1] the note,
     [2] the channel (pads: 0 / 1, notes 47..106; a MIDI note: its channel less the SP's) with bit 6 (panel) or 7
     (MIDI), [4] 255 at a note off. chr_ptnrec rewrites a chromatic note to (60 + its semitones, channel 2 + bank)
     before Roland's recorder; played back it comes through the note handler as kind 2 with that channel. */
  memset(&chr_tab.b[2],0,4); chr_tab.b[2].src=27; chr_tab.b[2].ch=6; chr_tab.b[2].mode=2; chr_tab.b[2].fp=pad_fp(26);
  mock_loaded[26]=1; mock_loaded[29]=1; mock_loaded[25]=0; mock_loaded[50]=1; mock_playing=-1; mock_midich=1;
  mock_page[0]=VT_PTNREC; mock_playing=-1; note(6,31);
  CHECK(mock_play_pad==26 && near(mock_attack,7), "pattern record page: a key plays the source at its pitch");
  rec(47+29,0x40,100); CHECK(rec_ev[1]==65 && rec_ev[2]==(0x40|4) && rec_calls==1, "recording a key: stored as its pitch (60 + 5) on channel 2 + bank");
  rec(47+29,0x40,255); CHECK(rec_ev[1]==65 && rec_ev[2]==(0x40|4) && rec_ev[4]==255, "  its note off: the same note and channel");
  chr_tab.b[2].mode=4; rec(47+24,0x40,100); CHECK(rec_ev[1]==84, "  at octave +2: the first key is 60 + 24"); chr_tab.b[2].mode=2;
  rec(47+25,0x40,100); CHECK(rec_ev[1]==61 && rec_ev[2]==(0x40|4), "  a key on an empty pad: recorded all the same");
  rec(72,0x80|5,100); CHECK(rec_ev[1]==72 && rec_ev[2]==(0x80|4), "recording a MIDI note on the bank's channel (6 = the SP's + 5): its note, channel 2 + bank");
  rec(20,0x80|5,100); CHECK(rec_ev[1]==20 && rec_ev[2]==(0x80|4), "  any pitch");
  rec(72,0x80|4,100); CHECK(!rec_calls, "  a MIDI note on another channel (the SP's + 4, the value bank C's notes are stored with): not recorded, as stock");
  rec(72,0x80|9,100); CHECK(!rec_calls, "  nor on any other foreign channel");
  rec(60,0x80|0,100); CHECK(rec_calls==1 && rec_ev[1]==60 && rec_ev[2]==0x80, "  a MIDI note on the SP's own channel (a pad): untouched");
  rec(47+50,0x40,100); CHECK(rec_ev[1]==47+50 && rec_ev[2]==0x40, "recording a pad of a normal bank: untouched");
  rec(47+3,0x41,100); CHECK(rec_ev[1]==50 && rec_ev[2]==0x41, "  and one of banks F..J (channel 1)");
  rec(46,0x40,100); CHECK(rec_ev[1]==46, "  SUB PAD's note 46: untouched");
  mock_page[0]=VT_PLAY; rec(47+29,0x40,100); CHECK(rec_ev[1]==65, "  (recording is asked on any page keys play on)");
  CHECK(chr_ptnmap(4,65,map_orig)==26 && chr_ptnmap(4,0,map_orig)==26, "recorder's filter: channel 2 + bank counts as the bank's source pad");
  CHECK(chr_ptnmap(5,65,map_orig)==-1 && chr_ptnmap(14,65,map_orig)==-1 && chr_ptnmap(0,20,map_orig)==-1, "  no chromatic bank there, or no pad: none, as stock");
  CHECK(chr_ptnmap(12,65,map_orig)==18 && chr_ptnmap(13,65,map_orig)==78 && chr_ptnmap(12,20,map_orig)==-1, "  channel 12 / 13 (a chop slice's note, test_chop): the pad of its note");
  CHECK(chr_ptnmap(0,50,map_orig)==3 && chr_ptnmap(1,50,map_orig)==63, "  Roland's own notes: Roland's pads");
  mock_page[0]=0x0C12EFE0u; mock_playing=-1; orig_notes=0;       /* the pattern select page */
  ptnm(4,67,100); CHECK(mock_play_pad==26 && near(mock_attack,7) && !orig_notes, "a pattern's chromatic note: the source at its pitch, on any page");
  CHECK(mock_req_kind==K_PTN && mock_play_kind==K_PTN, "  started as a pattern's (kind 2): Roland's pattern stop (sample task command 8) stops it, GATE off too");
  mock_relpad=-2; ptnm(4,66,255); CHECK(mock_relpad==-2, "  another note's off: nothing released");
  ptnm(4,67,255); CHECK(mock_relpad==26, "  its note off: the source released");
  mock_playing=-1; ptnm(4,36,100); CHECK(mock_play_pad==26 && near(mock_attack,-24), "  two octaves down: any pitch");
  ptnm(4,36,0);
  orig_notes=0; ptnm(5,67,100); CHECK(orig_notes==1, "a pattern's note for a bank that isn't chromatic: Roland's (which drops it)");
  orig_notes=0; mock_playing=-1; ptnm(0,47+29,100); CHECK(orig_notes==1, "a pattern's pad note: Roland's, untouched (the pad itself, as stock)");
  kind_ok=0; mock_playing=-1; mock_play_pad=-2; ptnm(4,67,100); CHECK(mock_play_pad==-2 && kind_asked==2, "a page that takes no pattern notes (Roland's check): not played");
  kind_ok=1;
  { unsigned char m=chr_tab.b[2].src; chr_tab.b[2].src=0; orig_notes=0; ptnm(4,67,100); CHECK(orig_notes==1, "the bank off: its pattern notes are Roland's (dropped): chromatic mode must be on"); chr_tab.b[2].src=m; }
  mock_midich=0; chr_tab.b[2].ch=5;
  mock_page[0]=VT_PLAY;
  erase_tests();
  rec_octave_tests();
  printf(fails?"%d FAILED\n":"all ok\n",fails); return fails!=0;
}
