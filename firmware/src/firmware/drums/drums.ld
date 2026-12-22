/* 404Next drums: as ../plugin.ld, but what plays in the audio interrupt runs in the CPU's own RAM, which takes one cycle
   where a line of the SDRAM takes 40 (docs/plans/drums-performance.md). 1.07 uses 0xFFF80000..0xFFF8293B of its 64 KB;
   the drums take the last three of its four pages of 16 KB. build.py puts that code after the rest of the file, at fast_image, and
   fast_load copies it.
   The voices' loop and what it changes are in different pages: code and data in one page wait for each other. */
OUTPUT_FORMAT("elf32-shbig-linux")
ENTRY(ext_header)
FAST = 0xFFF84000;
SECTIONS {
  .fast FAST : {
    fast_start = .;
    *(.text.dv_render*) *(.text.de_render*) *(.text.dr_mix*)
    *(.text.dv_*) *(.text.de_*)
    *(.text.ps_render*) *(.text.ps_eight*) *(.text.mt_render*) *(.text.mt_band*) *(.text.ps_loop*)
    *(.rodata.de_*) *(.rodata.ps_at*)
    . = ALIGN(16);
    fast_end = .;
  }
  .fastbss MAX(FAST + SIZEOF(.fast), FAST + 0x8000) (NOLOAD) : {
    fast_bss = .;
    *(.bss.dr_stack) *(.bss.E) *(.bss.mt_tab) *(.bss.buf) *(.bss.a) *(.bss.cmd)
    . = ALIGN(4);
    fast_bss_end = .;
  }
  ASSERT(fast_bss_end <= FAST + 0xC000, "drums: the on-chip RAM is full")
  .ext PLG_BASE : {
    KEEP(*(.ext.header))
    *(.text) *(.text.*)
    ext_text_end = .;               /* code above, data below */
    *(.rodata) *(.rodata.*) *(.data) *(.data.*)
    . = ALIGN(16);
    fast_image = .;
  }
  .bss PLG_BASE + SIZEOF(.ext) + SIZEOF(.fast) (NOLOAD) : { *(.bss) *(.bss.*) *(COMMON) . = ALIGN(4); }
  plg_end = .;
  /DISCARD/ : { *(.comment) *(.note*) *(.eh_frame*) }
}
