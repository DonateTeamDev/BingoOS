
OUTPUT_FORMAT(elf32-i386)
OUTPUT_ARCH(i386)
ENTRY(_start)

SECTIONS
{
    . = 0x10000;

    .text ALIGN(16) : {
		KEEP(*entry.o(.text))
		*(.text)
		*(.text.*)
	}

    .rodata ALIGN(16) :
    {
        *(.rodata)
        *(.rodata.*)
    }

    .data ALIGN(16) :
    {
        *(.data)
        *(.data.*)
    }

    .got ALIGN(16) :
    {
        *(.got)
        *(.got.*)
        *(.got.plt)
    }

    .bss ALIGN(16) (NOLOAD) :
    {
        *(.bss)
        *(.bss.*)
        *(COMMON)
    }

    /DISCARD/ :
    {
        *(.comment)
        *(.note*)
        *(.eh_frame*)
        *(.dynamic)
        *(.dynsym)
        *(.dynstr)
        *(.interp)
    }
}
