
; BingoOS Stage 1 — FAT12 Boot Sector
format binary
org 0x7C00

; FAT12 BPB
jmp short start
nop
db 'BINGOOS '       ; OEM name
dw 512              ; Bytes per sector
db 1                ; Sectors per cluster
dw 202    			; Reserved sectors
db 2                ; Number of FATs
dw 224              ; Root directory entries
dw 2880             ; Total sectors
db 0xF0             ; Media descriptor
dw 9                ; Sectors per FAT
dw 18               ; Sectors per track
dw 2                ; Number of heads
dd 0                ; Hidden sectors
dd 0                ; Total sectors (32-bit)

db 0                ; Drive number
db 0                ; Reserved
db 0x29             ; Extended boot signature
dd 0x20261124       ; Volume serial
db 'BINGOOS    '    ; Volume label (11 bytes)
db 'FAT12   '       ; Filesystem type (8 bytes)

start:
    cli
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov sp, 0x7C00
    sti
	
	mov ah, 0x0E
	mov al, '1'
	mov bh, 0
    int 0x10

    mov [0x7E00], dl

    ; Load stage2 from CHS sector 2
    mov ah, 0x02
    mov al, 1
    mov ch, 0
    mov cl, 2
    mov dh, 0
    mov dl, [0x7E00]
    mov bx, 0x8000
    int 0x13
    jc disk_error

    jmp 0x0000:0x8000

disk_error:
    mov si, msg_disk_error
    call print16
    hlt
    jmp $

print16:
    lodsb
    or al, al
    jz .done
    mov ah, 0x0E
    int 0x10
    jmp print16
.done:
    ret

boot_drive db 0
msg_disk_error db 'Disk error!', 0

times 510-($-$$) db 0
dw 0xAA55
