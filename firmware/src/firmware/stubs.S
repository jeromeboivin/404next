/* Entry stubs (in the free 1 KB at 0x0C080400). Roland's ABI keeps PR, MACH, MACL across calls;
   GCC treats MACH/MACL as scratch, so every entry from Roland code saves them. */
/* Shapes that repeat (the odd stubs stay written out). Roland's callers keep PR, MACH and MACL across calls; GCC's
   code treats MACH / MACL as scratch, so every entry from Roland's code saves them. */
        .macro SAVE                     /* push PR, MACH, MACL */
        sts.l   pr,@-r15
        sts.l   mach,@-r15
        sts.l   macl,@-r15
        .endm
        .macro RESTORE                  /* pop them */
        lds.l   @r15+,macl
        lds.l   @r15+,mach
        lds.l   @r15+,pr
        .endm
        .macro CALL_R0                  /* the shared tail: call r0 with r4..r7 as they are, keep PR / MACH / MACL */
        SAVE
        jsr     @r0
        nop
        RESTORE
        rts
        nop
        .endm
        .macro BRA_FAR to, first        /* bra to a label of another section, at most 4 KB away (the linker's to fill in); */
        .reloc  ., R_SH_IND12W, \first + (\to - \first) - 4   /* first: that section's first label (gas adds a label's */
        .short  0xA000                  /* own offset twice, so count from one at 0) */
        .endm
        .macro ENTRY orig, reg, fn, tail   /* Roland's original into reg, our C function into r0, on to a tail */
        mov.l   \orig,\reg
        mov.l   \fn,r0
        bra     \tail
        nop
        .endm

        .section .entry,"ax"
        .global _start
_start:
/* ---- TIME/BPM display hook: trampoline at 0x0C0CB5D4 jumps here with r4 = page */
disp_stub:
        SAVE
        mov.l   r4,@-r15
        mov.l   .Lc_disp,r0
        jsr     @r0
        nop
        mov.l   @r15+,r4
        RESTORE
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
        SAVE
        mov.l   r4,@-r15
        mov.l   r5,@-r15
        mov.l   .Lc_ev,r0
        jsr     @r0
        nop
        mov.l   @r15+,r5
        mov.l   @r15+,r4
        RESTORE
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
        SAVE
        mov.l   r0,@-r15          /* 6th arg for C: original fill */
        mov.l   r1,@-r15          /* 5th arg for C: frames*       */
        mov.l   .Lc_fill,r0
        jsr     @r0
        nop
        add     #8,r15
        RESTORE
        rts
        nop

/* ---- replaces the hidden PAD_INFO debug dump (its code space is reused): report success */
dump_ok:
        rts
        mov     #1,r0

        .balign 4
.Lc_disp:        .long vari_display
.Lc_ev:          .long pan_event     /* the pan menu, then vari_ev */
.Lc_fill:        .long step_fill     /* pol_fill: vari_fill, then the pad's pan, then a POL note's velocity */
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
        mov     #2,r2            /* 2: Roland's own load (chop mode reads CHOP.BIN only after it); the start-up value is 1 */
        mov.l   r2,@r1
        lds.l   @r15+,pr
        rts
        nop
/* replaces the pointer to Roland's 100 ms PAD_INFO auto-save 0x0C08A700 (r4 = elapsed ms) */
tick_stub:
        SAVE
        mov.l   r4,@-r15
        mov.l   .Ltick_orig,r0
        jsr     @r0
        nop
        mov.l   @r15+,r5
        mov     r0,r4
        mov.l   .Lc_tick,r0
        jsr     @r0
        nop
        RESTORE
        rts
        nop
        .balign 4
persist_lits:
.Lload_orig:    .long 0x0C08A68C
.Lneed_load:    .long vari_need_load
.Ltick_orig:    .long 0x0C08A700
.Lc_tick:       .long ext_tick      /* the loader, around chop_tick: the UI guard and the heap RAM, around the settings tick (st_tick) */
        .global load_stub, tick_stub, persist_lits, persist_lits_end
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
5:      CALL_R0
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
        ENTRY   .Lpev_orig, r6, .Lc_pev, 6f
note_stub:                       /* note handler (event) */
        ENTRY   .Lnote_orig, r5, .Lc_note, 6f
gate_stub:                       /* MIDI receive gate (no arguments; the event is in Roland's r8) */
        mov     r8,r4
        ENTRY   .Lgate_orig, r5, .Lc_gate, 6f
gate2_stub:                      /* note handlers' MIDI gate (no arguments) */
        ENTRY   .Lgate_orig, r4, .Lc_gate2, 6f
hold_stub:                       /* HOLD's GATE lookup: R_GET(id, pad) */
        ENTRY   .Lhold_orig, r6, .Lc_hold, 6f
pen_stub:                        /* play page enter: Roland's enter, then C.ON due */
        ENTRY   .Lpen_orig, r5, .Lc_pen, 6f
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
6:      CALL_R0
        .balign 4
chr_lits2:
.Lc_pev:        .long ext_pev       /* then mute_page_event, chr_page_event */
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
.Lc_pref:       .long ext_pref      /* then mute_page_refresh: chr_page_refresh, then the mute menu */
.Lpref_orig:    .long 0x0C0C53F4
.Lc_xop:        .long chop_xop      /* not with a chopped bank's slices; then st_xop */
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
        ENTRY   .Lpan_enter_orig, r5, .Lc_pan_led, 7f
pan_refresh_stub:
        mov.l   .Lpan_refresh_orig,r5
        mov.l   .Lc_pan_led,r0
7:      CALL_R0
/* ---- voice start (Roland's 0x0C0963AC through its three literals): player r4, channels r5, pad r6, feeder r7,
   one more argument on the stack. r5 = step_start(r5, r6, r7, return address): chromatic poly's tag for a fresh start,
   then pan's channels (a panned mono pad: 2); everything else as it came, then Roland's start. */
        .balign 2
vstart_stub:
        SAVE
        mov.l   r4,@-r15
        mov.l   r6,@-r15
        mov.l   r7,@-r15
        mov     r5,r4
        mov     r6,r5
        mov     r7,r6
        sts     pr,r7             /* where Roland called the start from (0x0C094050: play_pad's fresh start) */
        mov.l   .Lc_pan_ch,r0
        jsr     @r0
        nop
        mov     r0,r5
        mov.l   @r15+,r7
        mov.l   @r15+,r6
        mov.l   @r15+,r4
        RESTORE
        mov.l   .Lvstart_orig,r0
        jmp     @r0
        nop
        .balign 4
pan_lits:
.Lc_pan_led:        .long pan_led
.Lpan_enter_orig:   .long 0x0C0CBF58
.Lpan_refresh_orig: .long 0x0C0CC0D8
.Lc_pan_ch:         .long step_start    /* chr_vstart, then: does the note start on its first block? */
.Lvstart_orig:      .long 0x0C0963AC
pan_lits_end:
        .global pan_enter_stub, pan_refresh_stub, vstart_stub, pan_lits, pan_lits_end

/* ---- chromatic poly (POL banks). playns_stub(kind, pad, vel), called from chr_pplay: Roland's play_pad 0x0C084974
   without its first part (stop the pad's playing voices; a loop pad pressed again only stops): the same prologue,
   r8 = the pad's PAD_INFO entry, r9 pad, r10 kind, r13 vel as there, then on at 0x0C0849E2, whose epilogue pops this
   frame. rd_stub: the forward feeders' card read (their literal 0x0C091498, Roland's 0x0C0D2A80(handle, buffer,
   bytes), r8 = the feeder at all three loads): chr_rread(handle, buffer, bytes, feeder), which serves a POL source's
   piece from its bank's cache or seeks and calls Roland's read; mach / macl kept for Roland's callers.
   rvio_stub (test build E3): the reverse classes' seek 0x0C0D2DD4(handle, offset, 0, 0) and reverse read
   0x0C0D2AD8(handle, buffer, bytes) through their own literals, r8 = the feeder at every load: chr_rvio(handle,
   buffer or offset, bytes (0: the seek, whose r6 is 0), feeder). Both stubs share rv_body. */
        .section .text.polstubs,"ax"
        .balign 2
playns_stub:
        sts.l   pr,@-r15
        sts.l   macl,@-r15
        mov.l   r13,@-r15
        mov.l   r12,@-r15
        mov.l   r11,@-r15
        mov.l   r10,@-r15
        mov.l   r9,@-r15
        mov     r6,r13
        mov     r4,r10
        mov     r5,r9
        mov.l   r8,@-r15
        mov.l   .Lpadptr,r8
        mov     r9,r0
        shll2   r0
        mov.l   @(r0,r8),r8
        mov.l   .Lplay_on,r0
        jmp     @r0
        nop
rd_stub:
        mov.l   .Lc_rread,r0
        bra     rv_body
        mov     r8,r7
rvio_stub:
        mov.l   .Lc_rvio,r0
        mov     r8,r7
rv_body:
        CALL_R0
/* fill_stub (test build F): Roland's block-fill drain 0x0C094DF4 calls its block maker 0x0C096F2C(player) through
   its literal 0x0C09511C (loaded only at 0x0C094E18, in the drain's loop). The block is made as before; then
   chr_fillbrk(the drain's own return address: its frame is r8..r13, gbr, mach, macl, pr, r14 from r15, so pr at +36,
   +48 past our 3 words) says whether to leave the drain now: then our frame goes and we jump to the drain's epilogue
   0x0C094E5E with r15 as it called us (the queue keeps its blocks; chr_fillbrk raised the event again). mach / macl
   kept (the drain keeps its ring size in mach). */
        .section .text.fillstub,"ax"
        .balign 2
fill_stub:
        SAVE
        mov.l   .Lfill_orig,r0
        jsr     @r0
        nop
        mov.l   .Lc_fillbrk,r0
        jsr     @r0
        mov.l   @(48,r15),r4
        lds.l   @r15+,macl
        tst     r0,r0
        bt/s    1f
        lds.l   @r15+,mach
        add     #4,r15
        mov.l   .Ldrain_exit,r0
        jmp     @r0
        nop
1:      lds.l   @r15+,pr
        rts
        nop
        .balign 4
.Lfill_orig:    .long 0x0C096F2C
.Lc_fillbrk:    .long chr_fillbrk
.Ldrain_exit:   .long 0x0C094E5E
        .section .text.polstubs,"ax"
        .balign 4
pol_lits:
.Lpadptr:       .long 0x0C17B14C
.Lplay_on:      .long 0x0C0849E2
.Lc_rread:      .long chr_rread
.Lc_rvio:       .long chr_rvio
pol_lits_end:
        .global playns_stub, rd_stub, rvio_stub, fill_stub, pol_lits, pol_lits_end
        .global rv_body                 /* (build.py checks that each BRA_FAR reaches it) */

#ifdef POL_ASM
/* ---- chromatic poly: chr_vfind, chr_vstop, chr_vstart by hand, following their C versions in feat/ (the host tests
   run those). Called from C: r4..r7 arguments, r0 result, r8..r14 and pr kept, r1..r7, mach, macl free. */
        .section .text.polfind,"ax"
        .balign 2
/* int chr_vfind(int src r4, int pitch r5, int key r6): the voice of src playing now whose tag is src + 1 and pitch
   (key 0) or key; -1: none. Slots: +12 pad (s16), +15 list (3 playing), +23 voice; chr_pv: 3 B per voice. */
chr_vfind:
        mov.l   r8,@-r15
        mov.l   r9,@-r15
        mov.l   .Lslots,r1
        mov.l   .Lpv,r7
        mov     #12,r3
        mov     r4,r2
        add     #1,r2             /* src + 1 */
1:      mov.b   @(15,r1),r0
        cmp/eq  #3,r0
        bf      2f
        mov.w   @(12,r1),r0
        cmp/eq  r4,r0
        bf      2f
        mov     #23,r0
        mov.b   @(r0,r1),r0
        and     #15,r0
        mov     r0,r9             /* v */
        mov     r0,r8
        shll2   r8
        add     r7,r8             /* &chr_pv[v] (4 B each) */
        mov.b   @r8,r0
        extu.b  r0,r0
        cmp/eq  r2,r0             /* t->pad == src + 1 */
        bf      2f
        tst     r6,r6
        bt      3f
        mov.b   @(2,r8),r0        /* by key */
        extu.b  r0,r0
        cmp/eq  r6,r0
        bt      4f
        bra     2f
        nop
3:      mov.b   @(1,r8),r0        /* by pitch */
        extu.b  r0,r0
        cmp/eq  r5,r0
        bt      4f
2:      dt      r3
        bf/s    1b
        add     #32,r1
        mov     #-1,r9
4:      mov     r9,r0
        mov.l   @r15+,r9
        rts
        mov.l   @r15+,r8
        .balign 4
pf_lits:
.Lslots:        .long 0x0CCB7B14
.Lpv:           .long chr_pv
pf_lits_end:
        .section .text.polstop,"ax"
        .balign 2
/* void chr_vstop(int pad r4, int v r5, int how r6): Roland's per-slot stop steps for voice v of pad, the stopping
   lists' upkeep, and the pad's LED off only if nothing of it plays any more. */
chr_vstop:
        mov.l   r8,@-r15
        mov.l   r9,@-r15
        mov.l   r10,@-r15
        mov.l   r11,@-r15
        mov.l   r12,@-r15
        sts.l   pr,@-r15
        mov     r4,r9             /* pad */
        mov     r5,r10            /* v */
        mov     r6,r11            /* how */
        mov.l   .Lslots2,r8
        mov     #12,r12
1:      mov.b   @(15,r8),r0
        cmp/eq  #3,r0
        bf      2f
        mov.w   @(12,r8),r0
        cmp/eq  r9,r0
        bf      2f
        mov     #23,r0
        mov.b   @(r0,r8),r0
        cmp/eq  r10,r0
        bf      2f
        mov     #22,r0
        mov.b   @(r0,r8),r0
        tst     r0,r0
        bf      5f                /* a voice's second channel: no voice object stop */
        mov     r10,r4
        shll2   r4
        shll    r4                /* 8 v */
        mov     r4,r0
        shll    r4                /* 16 v */
        add     r0,r4             /* 24 v */
        mov.l   .Lvoices,r0
        add     r0,r4
        mov     r9,r5
        mov.l   .Lvstop_r,r0
        jsr     @r0
        mov     r11,r6
5:      mov.l   .Llmove,r0
        mov     r8,r4
        jsr     @r0
        mov     #7,r5
        mov.l   .Lsreset,r0
        jsr     @r0
        mov     r8,r4
        mov.l   .Lcurv,r1
        mov.b   @r1,r2
        mov.b   @(14,r8),r0
        cmp/eq  r2,r0
        bf      2f
        mov     #-1,r0
        mov.b   r0,@r1
2:      dt      r12
        bf/s    1b
        add     #32,r8
        mov.l   .Lvfree,r0
        jsr     @r0
        mov     #7,r4
        mov.l   .Lvfree2,r0
        jsr     @r0
        nop
        mov.l   .Lplaying,r0
        jsr     @r0
        mov     r9,r4
        tst     r0,r0
        bf      6f
        mov     r9,r4
        mov.l   .Lpadled,r0
        jsr     @r0
        mov     #0,r5
6:      lds.l   @r15+,pr
        mov.l   @r15+,r12
        mov.l   @r15+,r11
        mov.l   @r15+,r10
        mov.l   @r15+,r9
        rts
        mov.l   @r15+,r8
        .balign 4
ps_lits:
.Lslots2:       .long 0x0CCB7B14
.Lvoices:       .long 0x0CCAE0C8
.Lvstop_r:      .long 0x0C0940EC
.Llmove:        .long 0x0C0843CC
.Lsreset:       .long 0x0C0843E8
.Lcurv:         .long 0x0CCB7AAA
.Lvfree:        .long 0x0C0845AC
.Lvfree2:       .long 0x0C0845B8
.Lplaying:      .long 0x0C0842CC
.Lpadled:       .long 0x0C095348
ps_lits_end:
        .section .text.polstart,"ax"
        .balign 2
/* int chr_vstart(int ch r4, int pad r5, void *fd r6, u32 ret r7): a fresh start (ret 0x0C094050) of voice v (fd +24)
   takes chr_st's tag for its pad (pad + 1 at +38, pitch +39, key +40) and chr_tvel (a POL note's velocity), a key
   (not a MIDI note's 0x80) moving off every other voice, or none;
   then pan_channels(ch, pad), r4 / r5 untouched. chr_pv: 4 B per voice. */
chr_vstart:
        mov.l   .Lfresh,r0
        cmp/eq  r0,r7
        bf      9f
        mov.l   @(24,r6),r1       /* v */
        mov     #12,r0
        cmp/hs  r0,r1
        bt      9f
        mov.l   .Lpv3,r7
        mov     r1,r2
        shll2   r2
        add     r7,r2             /* t = &chr_pv[v] (4 B each) */
        mov     #0,r0
        mov.b   r0,@r2            /* t->pad = 0 */
        mov.b   r0,@(3,r2)        /* t->vel = 0 */
        mov.l   .Lchrst,r3
        mov     #38,r0
        mov.b   @(r0,r3),r0
        extu.b  r0,r0
        mov     r5,r6
        add     #1,r6
        cmp/eq  r6,r0             /* chr_st.tpad == pad + 1 */
        bf      9f
        mov     #40,r0
        mov.b   @(r0,r3),r1
        extu.b  r1,r1             /* tkey */
        mov     r1,r0
        tst     #0x80,r0          /* a MIDI note's (KEY_MIDI): no key to move */
        bf      4f
        mov     #12,r6
1:      mov.b   @(2,r7),r0
        extu.b  r0,r0
        cmp/eq  r1,r0
        bf      2f
        mov     #0,r0
        mov.b   r0,@(2,r7)
2:      dt      r6
        bf/s    1b
        add     #4,r7
4:      mov     #39,r0
        mov.b   @(r0,r3),r0
        mov.b   r0,@(1,r2)        /* t->pitch */
        mov     r1,r0
        mov.b   r0,@(2,r2)        /* t->key */
        mov.l   .Ltvel,r0
        mov.b   @r0,r0
        mov.b   r0,@(3,r2)        /* t->vel = chr_tvel */
        mov     r5,r0
        add     #1,r0
        mov.b   r0,@r2            /* t->pad */
        mov     #38,r0
        mov     #0,r1
        mov.b   r1,@(r0,r3)       /* chr_st.tpad = 0 */
9:      mov.l   .Lpanch,r0
        jmp     @r0
        nop
        .balign 4
pv_lits:
.Lfresh:        .long 0x0C094050
.Lpv3:          .long chr_pv
.Lchrst:        .long chr_st
.Lpanch:        .long pan_channels
.Ltvel:         .long chr_tvel
pv_lits_end:
        .global chr_vfind, chr_vstop, chr_vstart, pf_lits, pf_lits_end, ps_lits, ps_lits_end, pv_lits, pv_lits_end
#endif

/* ---- chop mode (placed in the factory test pages' vtable area). Roland's original function is passed as the next
   argument: PAD_INFO entry reset from the head buffer's close (pad, reset), delete's erase (pad, erase), the MARK
   command's handler (event, handler), the FAT open's open-file lookup (vol, cluster, out, lookup), the copy worker's file name (buf, pad, name). */
        .section .text.chopstubs,"ax"
        .balign 2
isopen_stub:                            /* the FAT open's "open already?" lookup (vol, cluster, out), orig in r7 */
        ENTRY   .Lisopen_orig, r7, .Lc_isopen, 8f
path_stub:                              /* the copy worker's file name (buf, pad), orig in r6 */
        ENTRY   .Lpath_orig, r6, .Lc_cpath, 8f
reset_stub:
        ENTRY   .Lreset_orig, r5, .Lc_reset, 8f
erase_stub:
        ENTRY   .Lerase_orig, r5, .Lc_erase, 8f
cmd_stub:
        mov.l   .Lcmd_orig,r5
        mov.l   .Lc_cmd,r0
8:      CALL_R0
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

/* ---- backups (feat/backup.c), the backup page, UI task. Roland's original is passed as the next argument: the backup
   name filter's strcmp (name, ref), Backup Save and Backup Load (slot, callback). */
        .section .text.bkstubs,"ax"
        .balign 2
bk_stub:                                /* the name filter's strcmp, orig in r6 */
        ENTRY   .Lbk_orig, r6, .Lc_bkname, 9f
bks_stub:                               /* Backup Save, orig in r6 */
        ENTRY   .Lbks_orig, r6, .Lc_bkjob, 9f
bkl_stub:                               /* Backup Load, orig in r6 */
        mov.l   .Lbkl_orig,r6
        mov.l   .Lc_bkjob,r0
9:      CALL_R0
        .balign 4
.Lc_bkname:     .long bk_name
.Lbk_orig:      .long 0x0C0F2F4C
.Lc_bkjob:      .long bk_job
.Lbks_orig:     .long 0x0C08135C
.Lbkl_orig:     .long 0x0C0821DC
        .global bk_stub, bks_stub, bkl_stub

/* ---- chromatic notes in patterns (feat/chroma.c). Roland's original is passed as the next argument: the pattern
   recorder's input (its event) and its filter's note -> pad map (channel, note); Roland's pad light (pad, on) as
   play_pad and the voice stop call it, and the playing pads' mask of the bank shown (no argument) as the pages ask
   it to draw the pad lights. */
        .section .text.ptnstubs,"ax"
        .balign 2
ptnrec_stub:                            /* the recorder's input, orig in r5 */
        ENTRY   .Lptnrec_orig, r5, .Lc_ptnrec, 9f
ledmask_stub:                           /* the playing pads of the bank shown, orig in r4 */
        ENTRY   .Lledmask_orig, r4, .Lc_ledmask, 9f
padled_stub:                            /* the pad light, orig in r6 */
        ENTRY   .Lpadled_orig, r6, .Lc_padled, 9f
ptnmap_stub:                            /* the recorder filter's note -> pad map, orig in r6 */
        mov.l   .Lptnmap_orig,r6
        mov.l   .Lc_ptnmap,r0
9:      CALL_R0
        .balign 4
.Lc_ptnrec:     .long chr_ptnrec
.Lptnrec_orig:  .long 0x0C0B9248
.Lc_ptnmap:     .long chr_ptnmap
.Lptnmap_orig:  .long 0x0C0F1610
.Lc_padled:     .long chr_padled
.Lpadled_orig:  .long 0x0C095348
.Lc_ledmask:    .long chr_ledmask
.Lledmask_orig: .long 0x0C085220
        .global ptnrec_stub, ptnmap_stub, padled_stub, ledmask_stub

/* ---- patterns while resampling (feat/resmp.c). Roland's original is passed as the next argument: the resampling
   page's and the pattern page's event methods (page, event), the pattern page's MIDI start / stop method (page,
   message) and its message method (page, id), all UI task; Roland's "sampler idle" check (no argument) as the UI's
   pattern start and the MIDI sync start / continue callbacks ask it. */
        .section .text.rspstubs,"ax"
        .balign 2
rsmev_stub:                             /* the resampling page's event method, orig in r6 */
        ENTRY   .Lrsmev_orig, r6, .Lc_rsmev, 9f
ptnev_stub:                             /* the pattern page's event method, orig in r6 */
        ENTRY   .Lptnev_orig, r6, .Lc_ptnev, 9f
ptnmidi_stub:                           /* the pattern page's MIDI start / stop method, orig in r6 */
        ENTRY   .Lptnmidi_orig, r6, .Lc_ptnmidi, 9f
ptnmsg_stub:                            /* the pattern page's message method, orig in r6 */
        ENTRY   .Lptnmsg_orig, r6, .Lc_ptnmsg, 9f
idleui_stub:                            /* "sampler idle" for the UI's pattern start, orig in r4 */
        ENTRY   .Lidle_orig, r4, .Lc_start, 9f
idleseq_stub:                           /* "sampler idle" for the MIDI sync start / continue, orig in r4 */
        mov.l   .Lidle_orig,r4
        mov.l   .Lc_idle,r0
9:      CALL_R0
        .balign 4
.Lc_rsmev:      .long rsp_rsmev
.Lrsmev_orig:   .long 0x0C0CAF40
.Lc_ptnev:      .long rsp_ptnev
.Lptnev_orig:   .long 0x0C0C9C9C
.Lc_ptnmidi:    .long rsp_ptnmidi
.Lptnmidi_orig: .long 0x0C0C9CD0
.Lc_ptnmsg:     .long rsp_ptnmsg
.Lptnmsg_orig:  .long 0x0C0C9D18
.Lc_start:      .long rsp_idle
.Lc_idle:       .long rsp_idle
.Lidle_orig:    .long 0x0C08FD50
        .global rsmev_stub, ptnev_stub, ptnmidi_stub, ptnmsg_stub, idleui_stub, idleseq_stub

/* ---- chromatic poly while sampling (v2.40 test build C): play_pad's literal 0x0C084A44, Roland's getter
   0x0C08F4F4(r4 = the sampler mode word 0x0CC1CB6C), loaded at 0x0C084A20 (play_pad's busy-pad refusal while
   sampling) and 0x0C084940 (0x0C08492C, read only): chr_smpmode(word, orig). Both callers use only r0 and r8..r13
   after the call. */
        .section .text.smpstub,"ax"
        .balign 2
smpmode_stub:
        mov.l   .Lsmp_orig,r5
        mov.l   .Lc_smpmode,r0
        CALL_R0
        .balign 4
.Lc_smpmode:    .long chr_smpmode
.Lsmp_orig:     .long 0x0C08F4F4
        .global smpmode_stub
/* EXT SOURCE while resampling (v2.40 test build F): Roland's EXT SOURCE handler 0x0C0F194C refuses a press when
   0x0C08FD60 says the sampler's source is resampling (0x0CC1CB90 == 1); its own literal 0x0C0F1ABC, loaded at
   0x0C0F1996 only, comes here: "no", always (the input turns on and off as outside resampling). No RAM read. */
extok_stub:
        rts
        mov     #0,r0
/* (test build G) The resampling page's refresh: its vtable slot 0x0C12F2A4 (Roland's 0x0C0CB158(page)):
   rsp_refresh(page, orig), UI task. */
rsmref_stub:
        mov.l   .Lrsmref_orig,r5
        mov.l   .Lc_rsmref,r0
        CALL_R0
        .balign 4
.Lc_rsmref:     .long rsp_refresh
.Lrsmref_orig:  .long 0x0C0CB158
        .global extok_stub, rsmref_stub
/* ---- a pattern's stop (v2.41): the sample task's command 8 handler 0x0C088D40 calls Roland's stop of the pads of
   one kind 0x0C083F3C(kind) through its own literal 0x0C088D70 (loaded at 0x0C088D4A only; nothing used after the
   call): chr_kstop(kind, orig). */
        .section .text.kstopstub,"ax"
        .balign 2
kstop_stub:
        mov.l   .Lkstop_orig,r5
        mov.l   .Lc_kstop,r0
        CALL_R0
        .balign 4
.Lc_kstop:      .long chr_kstop
.Lkstop_orig:   .long 0x0C083F3C
        .global kstop_stub

/* ---- erasing a pattern's notes (feat/chroma.c): the record page (UI task) turns a held pad into the channel and note
   to erase through its own literal to Roland's 0x0C0F1658(bank, pad 0..11, &channel, &note); chr_ptnera calls that
   itself (all four argument registers are taken). (404Next: this and the next have no tail of their own: polstubs' one,
   in the same block.) */
        .section .text.ptnerastub,"ax"
        .balign 2
ptnera_stub:
        mov.l   .Lc_ptnera,r0
        BRA_FAR rv_body, playns_stub
        nop
        .balign 4
.Lc_ptnera:     .long chr_ptnera
        .global ptnera_stub

/* ---- the octave on the pattern record page (feat/chroma.c): the page's event and refresh methods, each reached only
   through its vtable slot (0x0C12EF40, 0x0C12EF58); UI task: chr_rec(page, event, orig), chr_recref(page, orig).
   Its message method (0x0C12EF50): chr_rec_msg(page, message, orig). */
#ifndef DIAG                            /* (diagnostics builds: no room for it) */
        .section .text.recstubs,"ax"
        .balign 2
recref_stub:
        mov.l   .Lrecref_orig,r5
        bra     9f
        mov.l   .Lc_recref,r0
rec_stub:
        mov.l   .Lrec_orig,r6
        mov.l   .Lc_rec,r0
9:      BRA_FAR rv_body, playns_stub
        nop
recmsg_stub:
        mov.l   .Lrecmsg_orig,r6
        bra     9b
        mov.l   .Lc_recmsg,r0
        .balign 4
.Lc_recmsg:     .long chr_rec_msg
.Lrecmsg_orig:  .long 0x0C0C90E0
.Lc_rec:        .long chr_rec
.Lc_recref:     .long chr_recref
.Lrec_orig:     .long 0x0C0C9064
.Lrecref_orig:  .long 0x0C0C91C4
        .global rec_stub, recref_stub, recmsg_stub
#endif

/* ---- chop mode: Roland's PAD_INFO save (0x0C089DE4) first runs its table check 0x0C089C44 (no arguments), which
   points every pad back at its own entry; its bsr at 0x0C089E1A comes here instead (the dead filename helper, in
   bsr range): the check, then chop_repoint() puts the slices' pads back on their entries. */
        .section .text.helper,"ax"
        .balign 2
reval_stub:
        SAVE
        mov.l   .Lreval_orig,r0
        jsr     @r0
        nop
        mov.l   r0,@-r15
        mov.l   .Lc_repoint,r0
        jsr     @r0
        nop
        mov.l   @r15+,r0
        RESTORE
        rts
        nop
        .balign 4
.Lreval_orig:   .long 0x0C089C44
.Lc_repoint:    .long chop_repoint
        .global reval_stub
