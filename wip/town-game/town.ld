/* Tiny Town runs from the screen's external flash (memory-mapped) in the GIF space. The real chip returns wrong bytes
   for byte/halfword DATA reads from it (word reads and instruction fetches are fine), so:
     .text    code (+ the header), executed in place
     .assets  pictures and packs, read only through word-reading helpers (rom8/rom32...)
     .rd      the GOT, tables, strings and writable data: copied into the screen's RAM by tg_setup at start; the
              game reaches it through r9 (-msingle-pic-base), and tools/build.py lists the pointers in it to adjust
     .bss     zeroed space after the copy */
MEMORY { XIP (rx) : ORIGIN = 0x70410000, LENGTH = 0x3C0000 }
SECTIONS
{
    .text : { KEEP(*(.head)) *(.text*) } > XIP
    .assets : ALIGN(4) { *(.assets*) } > XIP
    .rd : ALIGN(4) { __rd_start = .; __got_org = .; *(.got.plt) *(.igot.plt) *(.got) *(.data.rel.ro*) *(.rodata*) *(.data*) . = ALIGN(4); __rd_end = .; } > XIP
    .bss (NOLOAD) : ALIGN(4) { *(.bss*) *(COMMON) . = ALIGN(4); __bss_end = .; } > XIP
    /DISCARD/ : { *(.ARM.*) *(.comment) }
}
