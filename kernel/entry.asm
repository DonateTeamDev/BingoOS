
; BingoOS ELF entry — 32-bit kernel
format ELF
use32

section '.text' executable

public _start

_start:
    cli
    cld

    ; Protected-mode data selectors from Stage2 GDT
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax
    mov ss, ax

    ; Kernel stack
    mov esp, 0x90000

    ; Enter kernel main
    call kmain

.halt:
    cli
    hlt
    jmp .halt

include 'kernel\main.asm'
