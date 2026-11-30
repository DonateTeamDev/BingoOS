; AxionOS stage2 — GDT, A20, protected mode
format binary
org 0x8000

start:
    cli

    ; Загрузка ядра блоками по 8 секторов
    xor ax, ax
    mov ds, ax

    mov ah, 0x0E
    mov al, '2'
    mov bh, 0
    int 0x10

    mov word [load_remaining], 111
    mov word [load_lba], 2
    mov word [load_segment], 0x1000

    ; Проверяем расширения BIOS
    mov dl, [0x7E00]
    mov ah, 0x41
    mov bx, 0x55AA
    int 0x13
    jc error_extensions

    cmp bx, 0xAA55
    jne error_signature

    test cx, 1
    jz error_no_lba

    ; Начинаем чтение
    mov word [load_remaining], 111
    mov word [load_lba], 2
    mov word [load_segment], 0x1000

.load_loop:
    mov ax, [load_remaining]
    cmp ax, 8
    jbe .chunk_ready
    mov ax, 8

.chunk_ready:
    mov [load_chunk], ax
    mov [dap+2], ax

    mov ax, [load_segment]
    mov [dap+6], ax

    mov ax, [load_lba]
    mov [dap+8], ax
    mov word [dap+10], 0
    mov dword [dap+12], 0

    mov si, dap
    mov dl, [0x7E00]
    mov ah, 0x42
    int 0x13
    jc disk_error

    mov ax, [load_chunk]
    sub [load_remaining], ax
    add [load_lba], ax

    shl ax, 5
    add [load_segment], ax

    cmp word [load_remaining], 0
    jne .load_loop
	jmp .load_done

.load_done:
    ; Включаем A20
    in al, 0x92
    or al, 2
    out 0x92, al

    ; Загружаем GDT
    lgdt [gdt_descriptor]

    ; Переходим в Protected Mode
    mov eax, cr0
    or eax, 1
    mov cr0, eax

    jmp 0x08:protected_mode

error_extensions:
    mov al, 'A'
    jmp show_stage_error

error_signature:
    mov al, 'B'
    jmp show_stage_error

error_no_lba:
    mov al, 'C'
    jmp show_stage_error

show_stage_error:
    mov ah, 0x0E
    mov bh, 0
    int 0x10

    mov al, '['
    int 0x10

    mov al, ah
    ; Код BIOS лучше сохранить до вывода символа
    cli
.halt:
    hlt
    jmp .halt


disk_error:
    ; BIOS вернул код ошибки в AH
    mov [bios_error_code], ah

    mov ah, 0x0E
    mov al, 'E'
    mov bh, 0
    int 0x10

    mov al, '['
    int 0x10

    mov al, [bios_error_code]
    mov cl, 4
    shr al, cl
    call print_hex

    mov al, [bios_error_code]
    and al, 0x0F
    call print_hex

    mov al, ']'
    mov ah, 0x0E
    int 0x10

    cli
.halt:
    hlt
    jmp .halt

print_hex:
    and al, 0x0F
    cmp al, 9
    jbe .digit
    add al, 7
.digit:
    add al, '0'
    mov ah, 0x0E
    mov bh, 0
    int 0x10
    ret

bios_error_code db 0

align 8
gdt_start:
    dq 0
gdt_code:
    dw 0xFFFF, 0x0000
    db 0x00, 10011010b, 11001111b, 0x00
gdt_data:
    dw 0xFFFF, 0x0000
    db 0x00, 10010010b, 11001111b, 0x00
gdt_end:

gdt_descriptor:
    dw gdt_end - gdt_start - 1
    dd gdt_start

; --- Protected mode ---
use32
protected_mode:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax
    mov ss, ax
    mov esp, 0x90000        ; стек

    jmp 0x10000             ; переход на entry ядра

    ; Проверка поддержки INT 13h Extensions
    mov dl, [0x7E00]
    mov ah, 0x41
    mov bx, 0x55AA
    int 0x13
    jc disk_error

    cmp bx, 0xAA55
    jne disk_error

    test cx, 1
    jz disk_error

align 4
dap:
    db 0x10, 0
    dw 8
    dw 0
    dw 0x1000
    dq 2

load_remaining dw 0
load_lba dw 0
load_segment dw 0
load_chunk dw 0

; Добиваем до 512 байт
times 512-($-$$) db 0
