OUTPUT_FORMAT("elf32-shbig-linux")
ENTRY(_start)
MEMORY {
  cave (rwx) : ORIGIN = 0x0C080400, LENGTH = 1024   /* free: above vector 255                     */
  dump (rx)  : ORIGIN = 0x0C089EF4, LENGTH = 0x46C  /* reclaimed hidden PAD_INFO debug dump        */
  os   (rx)  : ORIGIN = 0x0C0EB5A0, LENGTH = 0x1B8  /* reclaimed unreferenced OS service routine   */
  wsp  (r)   : ORIGIN = 0x0C0A9558, LENGTH = 0xAC   /* reclaimed unreferenced effects method       */
  helper (rx): ORIGIN = 0x0C089EA4, LENGTH = 0x50   /* rest of the dead filename helper            */
  midi (rx)  : ORIGIN = 0x0C0CDDDC, LENGTH = 0xE0   /* reclaimed factory test page (CPageTestMidi) method */
  led  (rx)  : ORIGIN = 0x0C0CD768, LENGTH = 0x194  /* reclaimed factory test page (CPageTestLED) methods 0..5 */
  dev  (rx)  : ORIGIN = 0x0C0CF620, LENGTH = 0x194  /* reclaimed factory test page (CPageTestDevice) method */
  /* chromatic mode: more reclaimed factory test page methods (see EXTRA in src/tools/build.py) */
  chra (rx)  : ORIGIN = 0x0C0CEE04, LENGTH = 0x140  /* CPageTestVer methods 4..5   */
  chrb (rx)  : ORIGIN = 0x0C0CD4D0, LENGTH = 0x8C   /* CPageTestExtract method 2   */
  chrd (rx)  : ORIGIN = 0x0C0CE0A0, LENGTH = 0x300  /* CPageTestMute methods 0..5  */
  chrf (rx)  : ORIGIN = 0x0C0CD17C, LENGTH = 0x14C  /* CPageTestBattery methods 0..6 */
  chrg (rw)  : ORIGIN = 0x0C0CE3F8, LENGTH = 0xE8   /* CPageTestPhones methods 0..6: data only */
  chri (rx)  : ORIGIN = 0x0C0CDADC, LENGTH = 0xE0   /* CPageTestMicExt methods 0..6 */
  chrk (rw)  : ORIGIN = 0x0C0CD398, LENGTH = 0x64   /* CPageTestCompleted method 2: data only */
  chrl (rx)  : ORIGIN = 0x0C0CEC38, LENGTH = 0xB4   /* CPageTestVer methods 0..1   */
  chrm (rx)  : ORIGIN = 0x0C0CF49C, LENGTH = 0xCC   /* CPageTestDevice methods 0..4 */
  chrp (rx)  : ORIGIN = 0x0C0CE720, LENGTH = 0x48   /* CPageTestSw method 0        */
  chrq (rx)  : ORIGIN = 0x0C0CD358, LENGTH = 0x3C   /* CPageTestCompleted method 0 */
  chrs (rx)  : ORIGIN = 0x0C0CD474, LENGTH = 0x48   /* CPageTestExtract method 0   */
  chru (rx)  : ORIGIN = 0x0C0CDC20, LENGTH = 0x104  /* CPageTestMicInt methods 0..6 */
  chrv (rx)  : ORIGIN = 0x0C0CD974, LENGTH = 0xF8   /* CPageTestLine methods 0..6  */
  chrx (rx)  : ORIGIN = 0x0C0CD56C, LENGTH = 0x1D0  /* CPageTestExtract method 5   */
  chry (rx)  : ORIGIN = 0x0C0CDEE4, LENGTH = 0x18C  /* CPageTestMidi method 5      */
  chrw (rx)  : ORIGIN = 0x0C0CE860, LENGTH = 0x3D4  /* helpers after the CPageTestSw constructor */
  /* mute groups: whole runs of test page methods (see EXTRA in src/tools/build.py) */
  mutea (rx) : ORIGIN = 0x0C0CF1BC, LENGTH = 0x148  /* CPageTestVolume methods 0..6 */
  muteb (rx) : ORIGIN = 0x0C0CE768, LENGTH = 0xCC   /* CPageTestSw methods 1..6     */
  muted (rx) : ORIGIN = 0x0C0CEFAC, LENGTH = 0x210  /* helpers of the CPageTestVolume methods */
  mutee (rx) : ORIGIN = 0x0C0CE548, LENGTH = 0x1D8  /* helpers of the CPageTestSw methods */
  pand (rx)  : ORIGIN = 0x0C0CF34C, LENGTH = 0x150  /* helpers of CPageTestDevice method 5 (dev) */
  chopv (rx) : ORIGIN = 0x0C0CECEC, LENGTH = 0x118  /* CPageTestVer methods 2..3 */
  chopw (rx) : ORIGIN = 0x0C0C01CC, LENGTH = 0xDC   /* helpers of CPageTestDevice methods 0..5 (chrm, dev) */
  chopm (rx) : ORIGIN = 0x0C0CDD88, LENGTH = 0x54   /* CPageTestMidi methods 0..1 */
  chopy (rx) : ORIGIN = 0x0C0BDAA8, LENGTH = 0x120  /* helpers called only from chrx / chry / midi / chopz code */
  chopz (rx) : ORIGIN = 0x0C0BDC4C, LENGTH = 0x54   /* helpers called only from chrx / chry code */
  /* chop mode: the vtables, type information and texts of the 14 factory test pages (see VT in src/tools/build.py) */
  vt (rwx)   : ORIGIN = 0x0C12F6B0, LENGTH = 0xD0C
  /* chop mode's slots and pan's glide state: RAM taken from the bottom of Roland's heap (CHOPRAM in build.py) */
  chopram (rw) : ORIGIN = 0x0CE33C54, LENGTH = 0x1000
}
SECTIONS {
  .entry : { *(.entry) *(.text.cavestubs) *(.text.cave) *(.text.chrok) *(.rodata.cave) . = ALIGN(4); *(.cavedata) . = ALIGN(4); } > cave
  .text : { *(.text.fp) *(.text) *(.text.unlikely*) *(.text.startup*) *(.text.hot*) *(.rodata) *(.rodata.str*) . = ALIGN(4); } > dump
  .persist : { *(.text.persist) . = ALIGN(4); } > os
  .wsp : { *(.rodata.wsp) . = ALIGN(4); } > wsp
  .helper : { *(.text.helper) *(.text.choplive) . = ALIGN(4); } > helper
  .midi : { *(.text.midi) . = ALIGN(4); } > midi
  .led : { *(.text.chrpagerefres) *(.text.led) *(.text.chopreset) *(.text.chopisopen) . = ALIGN(4); } > led
  .dev : { *(.text.dev) . = ALIGN(4); } > dev
  .chra : { *(.text.panfill) . = ALIGN(4); } > chra
  .chrb : { *(.text.chrratio) . = ALIGN(4); } > chrb
  .chrd : { *(.text.chopknob) *(.text.chrkeyof) *(.text.chrstop) *(.text.chrsave) *(.text.chrknob) *(.text.chrholdclr) *(.text.chrmenuev) *(.text.chrgate) . = ALIGN(4); } > chrd
  .chrf : { *(.text.chrpageevent) *(.text.chrtick) *(.text.panstubs) . = ALIGN(4); } > chrf
  .chri : { *(.text.chrrequest) *(.text.mutenum) *(.text.choperase) . = ALIGN(4); } > chri
  .chrl : { *(.text.chrkeydown) *(.text.chrpage) *(.text.panvch) . = ALIGN(4); } > chrl
  .chrm : { *(.text.vshow) *(.text.panled) . = ALIGN(4); } > chrm
  .chrp : { *(.text.panpos) . = ALIGN(4); } > chrp
  .chrq : { *(.text.chrsrcbank) . = ALIGN(4); } > chrq
  .chrs : { *(.text.chrrelease) . = ALIGN(4); } > chrs
  .chru : { *(.text.chrfree) *(.text.chrstubs) *(.text.chrplaymask) *(.text.panshow) . = ALIGN(4); } > chru
  .chrv : { *(.text.chrpageenter) *(.text.chrused) *(.text.chrmenu) . = ALIGN(4); } > chrv
  .chrx : { *(.text.chropen) *(.text.chrload) *(.text.chrcancel) *(.text.chroff) *(.text.chopsum) *(.text.chrbankof) . = ALIGN(4); } > chrx
  .chry : { *(.text.chrnote) *(.text.chrcheck) . = ALIGN(4); } > chry
  .chrw : { *(.text.chrxop) *(.text.chrxset) *(.text.chrshow) *(.text.chrstubs2) *(.text.chrpadkey) *(.text.chrplay) . = ALIGN(4); } > chrw
  .chrg : { *(.rodata.chr) . = ALIGN(4); *(.mutedata) . = ALIGN(4); } > chrg
  .mutea : { *(.text.mutechoke) *(.text.muteclose) *(.text.mutefile) . = ALIGN(4); } > mutea
  .muteb : { *(.pandata) *(.text.panopen) . = ALIGN(4); } > muteb
  .muted : { *(.text.muteload) *(.text.mutetick) . = ALIGN(4); } > muted
  .mutee : { *(.text.mutesave) *(.text.panev) *(.rodata.mute) . = ALIGN(4); } > mutee
  .pand : { *(.text.chopshow) *(.text.chopopen) *(.text.chopfits) . = ALIGN(4); } > pand
  .chopv : { *(.text.chopconfirm) *(.text.chopcount) . = ALIGN(4); } > chopv
  .chopm : { *(.text.chopat) . = ALIGN(4); } > chopm
  .chopy : { *(.text.mutedue) *(.text.choppend) *(.text.chopslot) . = ALIGN(4); } > chopy
  .chopz : { *(.text.muterefresh) *(.text.chopcpath) . = ALIGN(4); } > chopz
  .chopw : { *(.text.chopvalid) *(.text.chopliveA) . = ALIGN(4); } > chopw     /* B: chop_valid; A: chop_live */
  .vt : { *(.text.chop*) . = ALIGN(4); } > vt
  .vtdata : { vtdata_start = .; *(.rodata.chop) . = ALIGN(4); *(.chopdata) . = ALIGN(4); vtdata_end = .; } > vt
  .chrk : { *(.chrdata) . = ALIGN(4); } > chrk
  /* SP-404SX Plus: the fork's RAM (.vbss) moved here from the cave to make room for the loader (ext.c); heap RAM is
     garbage at power-on, so the loader's first tick clears vbss_start..vbss_end */
  .chopram (NOLOAD) : { *(.chopram) . = ALIGN(4); *(.panram) . = ALIGN(4);
                        vbss_start = .; *(.vbss) . = ALIGN(4); vbss_end = .; } > chopram
  /DISCARD/ : { *(.comment) *(.note*) *(.eh_frame*) *(.data*) *(.bss*) }
}
