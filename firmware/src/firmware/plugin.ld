/* 404Next: a plugin (plugin.h), linked for its slot of the extension RAM: PLG_BASE, from src/tools/build.py. The file is
   .ext; the memory cleared after it (.bss) is the plugin's too. */
OUTPUT_FORMAT("elf32-shbig-linux")
ENTRY(ext_header)
SECTIONS {
  . = PLG_BASE;
  .ext : {
    KEEP(*(.ext.header))
    *(.text) *(.text.*)
    ext_text_end = .;               /* code above, data below (build.py's instruction check) */
    *(.rodata) *(.rodata.*) *(.data) *(.data.*)
    . = ALIGN(16);
  }
  .bss (NOLOAD) : { *(.bss) *(.bss.*) *(COMMON) . = ALIGN(4); }
  plg_end = .;
  /DISCARD/ : { *(.comment) *(.note*) *(.eh_frame*) }
}
