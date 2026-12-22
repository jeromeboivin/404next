/* Entry stubs (in the free 1 KB at 0x0C080400). Roland's ABI keeps PR, MACH, MACL across calls;
   GCC treats MACH/MACL as scratch, so every entry from Roland code saves them. */
#ifndef CHOP_FULL
#define CHOP_FULL 1              /* 0: test build A of chop mode, the menu only (none of its hooks) */
#endif
        .section .entry,"ax"
        .global _start
_start:
/* ---- TIME/BPM display hook: trampoline at 0x0C0CB5D4 jumps here with r4 = page */
disp_stub:
        sts.l   pr,@-r15
        sts.l   mach,@-r15
        sts.l   macl,@-r15
        mov.l   r4,@-r15
        mov.l   .Lc_disp,r0
        jsr     @r0
        nop
        mov.l   @r15+,r4
        lds.l   @r15+,macl
        lds.l   @r15+,mach
        lds.l   @r15+,pr
        tst     r0,r0
        bt      1f
        rts
        nop
1:      sts.l   pr,@-r15          /* replay the 6 replaced instructions, continue at 0x0C0CB5E0 */
        mov.l   r10,@-r15
        mov.l   r9,@-r15
        mov     r4,r10
        mov.l   r8,@-r15
        mov     #7,r4
        mov.l   .Ldisp_back,r3
        jmp     @r3
        nop

/* ---- TIME/BPM event hook: CPageSmplEdit vtable entry, r4 = page, r5 = event */
ev_stub:
        sts.l   pr,@-r15
        sts.l   mach,@-r15
        sts.l   macl,@-r15
        mov.l   r4,@-r15
        mov.l   r5,@-r15
        mov.l   .Lc_ev,r0
        jsr     @r0
        nop
        mov.l   @r15+,r5
        mov.l   @r15+,r4
        lds.l   @r15+,macl
        lds.l   @r15+,mach
        lds.l   @r15+,pr
        tst     r0,r0
        bt      2f
        rts
        nop
2:      mov.l   .Lev_orig,r0
        jmp     @r0
        nop

/* ---- sample feeder fill(obj r4, L r5, R r6, flag r7, frames* @r15): forward and reverse classes.
   Calls vari_fill(obj, L, R, flag, frames, original_fill). */
fill_fwd:
        mov.l   .Lfill_fwd_orig,r0
        bra     3f
        nop
fill_rev:
        mov.l   .Lfill_rev_orig,r0
3:      mov.l   @r15,r1           /* 5th arg: frames* */
        sts.l   pr,@-r15
        sts.l   mach,@-r15
        sts.l   macl,@-r15
        mov.l   r0,@-r15          /* 6th arg for C: original fill */
        mov.l   r1,@-r15          /* 5th arg for C: frames*       */
        mov.l   .Lc_fill,r0
        jsr     @r0
        nop
        add     #8,r15
        lds.l   @r15+,macl
        lds.l   @r15+,mach
        lds.l   @r15+,pr
        rts
        nop

/* ---- replaces the hidden PAD_INFO debug dump (its code space is reused): report success */
dump_ok:
        rts
        mov     #1,r0

        .balign 4
.Lc_disp:        .long vari_display
.Lc_ev:          .long pan_event     /* the pan menu, then vari_ev */
.Lc_fill:        .long pan_fill      /* vari_fill, then the pad's pan */
.Ldisp_back:     .long 0x0C0CB5E0
.Lev_orig:       .long 0x0C0CC078
.Lfill_fwd_orig: .long 0x0C0914B8
.Lfill_rev_orig: .long 0x0C0921FC
        .global disp_stub, ev_stub, fill_fwd, fill_rev, dump_ok, stub_lits_end
stub_lits_end:

/* ---- persistence hooks (placed in the reclaimed unused OS routine) ---- */
        .section .text.cavestubs,"ax"
        .balign 2
/* replaces the pointer to Roland's PAD_INFO load 0x0C08A68C (no arguments, returns 1 on success) */
load_stub:                       /* run Roland's load, THEN flag a reload for the next tick */
        sts.l   pr,@-r15
        mov.l   .Lload_orig,r0
        jsr     @r0
        nop
        mov.l   .Lneed_load,r1
#if CHOP_FULL
        mov     #2,r2            /* 2: Roland's own load (chop mode reads CHOP.BIN only after it); the start-up value is 1 */
#else
        mov     #1,r2
#endif
        mov.l   r2,@r1
        lds.l   @r15+,pr
        rts
        nop
/* replaces the pointer to Roland's 100 ms PAD_INFO auto-save 0x0C08A700 (r4 = elapsed ms) */
tick_stub:
        sts.l   pr,@-r15
        sts.l   mach,@-r15
        sts.l   macl,@-r15
        mov.l   r4,@-r15
        mov.l   .Ltick_orig,r0
        jsr     @r0
        nop
        mov.l   @r15+,r5
        mov     r0,r4
        mov.l   .Lc_tick,r0
        jsr     @r0
        nop
        lds.l   @r15+,macl
        lds.l   @r15+,mach
        lds.l   @r15+,pr
        rts
        nop
        .balign 4
.Lload_orig:    .long 0x0C08A68C
.Lneed_load:    .long vari_need_load
.Ltick_orig:    .long 0x0C08A700
#if CHOP_FULL
.Lc_tick:       .long ext_tick       /* chop_tick (around mute_tick, chr_tick, vari_tick), then the loader; once the
                                        extension is loaded, its host in front of it (browser/host.c) */
#else
.Lc_tick:       .long ext_tick       /* mute_tick (then chr_tick, vari_tick), then the loader */
#endif
        .global load_stub, tick_stub, persist_lits_end
persist_lits_end:

/* ---- chromatic mode hooks (placed in reclaimed factory test page methods). Arguments pass through unchanged:
   play request (req, kind, pad, vel), pad start (kind, pad, vel), pad release (pad). */
        .section .text.chrstubs,"ax"
        .balign 2
req_stub:
        mov.l   .Lc_req,r0
        bra     5f
        nop
play_stub:
        mov.l   .Lc_play,r0
        bra     5f
        nop
rel_stub:
        mov.l   .Lc_rel,r0
5:      sts.l   pr,@-r15
        sts.l   mach,@-r15
        sts.l   macl,@-r15
        jsr     @r0
        nop
        lds.l   @r15+,macl
        lds.l   @r15+,mach
        lds.l   @r15+,pr
        rts
        nop
        .balign 4
chr_lits:
.Lc_req:        .long chr_request
.Lc_play:       .long chr_play
.Lc_rel:        .long chr_release
chr_lits_end:

/* ---- page and note hooks: Roland's original function is passed as the next argument: play page event (page,
   event, handler), play page enter / refresh (page, method), MIDI note handler (event, handler), MIDI receive
   gate (event, gate). */
        .section .text.chrstubs2,"ax"
        .balign 2
pev_stub:                        /* play page event */
        mov.l   .Lpev_orig,r6
        mov.l   .Lc_pev,r0
        bra     6f
        nop
note_stub:                       /* note handler (event) */
        mov.l   .Lnote_orig,r5
        mov.l   .Lc_note,r0
        bra     6f
        nop
gate_stub:                       /* MIDI receive gate (no arguments; the event is in Roland's r8) */
        mov     r8,r4
        mov.l   .Lgate_orig,r5
        mov.l   .Lc_gate,r0
        bra     6f
        nop
gate2_stub:                      /* note handlers' MIDI gate (no arguments) */
        mov.l   .Lgate_orig,r4
        mov.l   .Lc_gate2,r0
        bra     6f
        nop
hold_stub:                       /* HOLD's GATE lookup: R_GET(id, pad) */
        mov.l   .Lhold_orig,r6
        mov.l   .Lc_hold,r0
        bra     6f
        nop
pen_stub:                        /* play page enter: Roland's enter, then C.ON due */
        mov.l   .Lpen_orig,r5
        mov.l   .Lc_pen,r0
        bra     6f
        nop
xcopy_stub:                      /* pad copy worker (no arguments; pads in params 60 / 61) */
        mov.l   .Lxcopy_orig,r4
        mov     #0,r5
        mov.l   .Lc_xop,r0
        bra     6f
        nop
xexch_stub:                      /* pad exchange worker (no arguments; pads in params 60 / 61) */
        mov.l   .Lxexch_orig,r4
        mov     #1,r5
        mov.l   .Lc_xop,r0
        bra     6f
        nop
pref_stub:                       /* play page refresh: Roland's refresh, then C.ON if due */
        mov.l   .Lpref_orig,r5
        mov.l   .Lc_pref,r0
6:      sts.l   pr,@-r15
        sts.l   mach,@-r15
        sts.l   macl,@-r15
        jsr     @r0
        nop
        lds.l   @r15+,macl
        lds.l   @r15+,mach
        lds.l   @r15+,pr
        rts
        nop
        .balign 4
chr_lits2:
.Lc_pev:        .long ext_pev                   /* the loader, then mute_page_event, chr_page_event */
.Lpev_orig:     .long 0x0C0C5384
.Lc_note:       .long chr_note
.Lnote_orig:    .long 0x0C089330
.Lc_gate:       .long chr_gate
.Lgate_orig:    .long 0x0C08FD70
.Lc_gate2:      .long chr_gate2
.Lc_hold:       .long chr_holdget
.Lhold_orig:    .long 0x0C082B34
.Lc_pen:        .long chr_page_enter
.Lpen_orig:     .long 0x0C0C5250
.Lc_pref:       .long ext_pref                   /* the extension while open, else mute_page_refresh (chr_page_refresh, the menu) */
.Lpref_orig:    .long 0x0C0C53F4
#if CHOP_FULL
.Lc_xop:        .long chop_xop      /* not with a chopped bank's slices; then vari_xop */
#else
.Lc_xop:        .long vari_xop      /* speed, mute group and pan follow the sample */
#endif
.Lxcopy_orig:   .long 0x0C087A64
.Lxexch_orig:   .long 0x0C087DEC
chr_lits2_end:
        .global req_stub, play_stub, rel_stub, pev_stub, note_stub, gate_stub, gate2_stub, hold_stub, pen_stub, pref_stub
        .global xcopy_stub, xexch_stub
        .global chr_lits, chr_lits_end, chr_lits2, chr_lits2_end

/* ---- pan: TIME/BPM page (CPageSmplEdit) enter and refresh, page in r4: Roland's method, which draws the display and
   then the LEDs, then pan_led(page, method) fixes the LEDs in the pan menu */
        .section .text.panstubs,"ax"
        .balign 2
pan_enter_stub:
        mov.l   .Lpan_enter_orig,r5
        mov.l   .Lc_pan_led,r0
        bra     7f
        nop
pan_refresh_stub:
        mov.l   .Lpan_refresh_orig,r5
        mov.l   .Lc_pan_led,r0
7:      sts.l   pr,@-r15
        sts.l   mach,@-r15
        sts.l   macl,@-r15
        jsr     @r0
        nop
        lds.l   @r15+,macl
        lds.l   @r15+,mach
        lds.l   @r15+,pr
        rts
        nop
/* ---- pan: voice start (Roland's 0x0C0963AC through its three literals): player r4, channels r5, pad r6, feeder r7,
   one more argument on the stack. r5 = pan_channels(r5, r6) (a panned mono pad: 2), everything else as it came, then
   Roland's start. */
        .balign 2
vstart_stub:
        sts.l   pr,@-r15
        sts.l   mach,@-r15
        sts.l   macl,@-r15
        mov.l   r4,@-r15
        mov.l   r6,@-r15
        mov.l   r7,@-r15
        mov     r5,r4
        mov.l   .Lc_pan_ch,r0
        jsr     @r0
        mov     r6,r5
        mov     r0,r5
        mov.l   @r15+,r7
        mov.l   @r15+,r6
        mov.l   @r15+,r4
        lds.l   @r15+,macl
        lds.l   @r15+,mach
        lds.l   @r15+,pr
        mov.l   .Lvstart_orig,r0
        jmp     @r0
        nop
        .balign 4
pan_lits:
.Lc_pan_led:        .long pan_led
.Lpan_enter_orig:   .long 0x0C0CBF58
.Lpan_refresh_orig: .long 0x0C0CC0D8
.Lc_pan_ch:         .long pan_channels
.Lvstart_orig:      .long 0x0C0963AC
pan_lits_end:
        .global pan_enter_stub, pan_refresh_stub, vstart_stub, pan_lits, pan_lits_end

#if CHOP_FULL
/* ---- chop mode (placed in the factory test pages' vtable area). Roland's original function is passed as the next
   argument: PAD_INFO entry reset from the head buffer's close (pad, reset), delete's erase (pad, erase), the MARK
   command's handler (event, handler), the FAT open's open-file lookup (vol, cluster, out, lookup), the copy worker's file name (buf, pad, name). */
        .section .text.chopstubs,"ax"
        .balign 2
isopen_stub:                            /* the FAT open's "open already?" lookup (vol, cluster, out), orig in r7 */
        mov.l   .Lisopen_orig,r7
        mov.l   .Lc_isopen,r0
        bra     8f
        nop
path_stub:                              /* the copy worker's file name (buf, pad), orig in r6 */
        mov.l   .Lpath_orig,r6
        mov.l   .Lc_cpath,r0
        bra     8f
        nop
reset_stub:
        mov.l   .Lreset_orig,r5
        mov.l   .Lc_reset,r0
        bra     8f
        nop
erase_stub:
        mov.l   .Lerase_orig,r5
        mov.l   .Lc_erase,r0
        bra     8f
        nop
cmd_stub:
        mov.l   .Lcmd_orig,r5
        mov.l   .Lc_cmd,r0
8:      sts.l   pr,@-r15
        sts.l   mach,@-r15
        sts.l   macl,@-r15
        jsr     @r0
        nop
        lds.l   @r15+,macl
        lds.l   @r15+,mach
        lds.l   @r15+,pr
        rts
        nop
        .balign 4
.Lc_reset:      .long chop_reset
.Lreset_orig:   .long 0x0C089BFC
.Lc_erase:      .long chop_erase
.Lerase_orig:   .long 0x0C0954A0
.Lc_cmd:        .long chop_cmd
.Lcmd_orig:     .long 0x0C088D78
.Lc_isopen:     .long chop_isopen
.Lisopen_orig:  .long 0x0C0DB59C
.Lc_cpath:      .long chop_cpath
.Lpath_orig:    .long 0x0C0953FC
        .global reset_stub, erase_stub, cmd_stub, isopen_stub, path_stub

/* ---- chop mode: Roland's PAD_INFO save (0x0C089DE4) first runs its table check 0x0C089C44 (no arguments), which
   points every pad back at its own entry; its bsr at 0x0C089E1A comes here instead (the dead filename helper, in
   bsr range): the check, then chop_repoint() puts the slices' pads back on their entries. */
        .section .text.helper,"ax"
        .balign 2
reval_stub:
        sts.l   pr,@-r15
        sts.l   mach,@-r15
        sts.l   macl,@-r15
        mov.l   .Lreval_orig,r0
        jsr     @r0
        nop
        mov.l   r0,@-r15
        mov.l   .Lc_repoint,r0
        jsr     @r0
        nop
        mov.l   @r15+,r0
        lds.l   @r15+,macl
        lds.l   @r15+,mach
        lds.l   @r15+,pr
        rts
        nop
        .balign 4
.Lreval_orig:   .long 0x0C089C44
.Lc_repoint:    .long chop_repoint
        .global reval_stub
#endif
