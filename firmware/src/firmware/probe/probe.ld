/* 404Next: the WSP probe, a debug extension loaded from the card in place of the browser, to EXT_BASE (see
   ../ext.h). The header comes first. */
OUTPUT_FORMAT("elf32-shbig-linux")
ENTRY(ext_header)
MEMORY {
  extram (rwx) : ORIGIN = 0x0CE34C54, LENGTH = 0x4000
}
SECTIONS {
  .ext : {
    KEEP(*(.ext.header))
    *(.text) *(.text.*)
    ext_text_end = .;               /* code above, data below (build.py's instruction check) */
    *(.rodata) *(.rodata.*) *(.data) *(.data.*)
    . = ALIGN(4);
    *(.bss) *(.bss.*) *(COMMON)
    . = ALIGN(4);
  } > extram
  /DISCARD/ : { *(.comment) *(.note*) *(.eh_frame*) }
}
