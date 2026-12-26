/* Patch code goes right after the stock image, below the settings sector (0x7F000). */
MEMORY { PATCH (rx) : ORIGIN = 0x56000, LENGTH = 0x28000 }
SECTIONS
{
    .text : { KEEP(*(.text.stub)) KEEP(*(.text.stub3a)) KEEP(*(.text.stub3d)) *(.text*) *(.rodata*) } > PATCH   /* command hooks first: the 16-bit jump table (0x41066) reaches only 128 KB */
    /DISCARD/ : { *(.data*) *(.bss*) *(.ARM.*) *(.comment) }
}
