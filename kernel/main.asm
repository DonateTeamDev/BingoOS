include 'kernel\\vga.inc'
include 'kernel\\serial.inc'
include 'kernel\\pic.inc'
include 'kernel\\idt.inc'
include 'kernel\\keyboard.inc'
include 'kernel\\shell.inc'
include 'kernel\\editor.inc'

extrn rust_ata_read_sector
extrn rust_ata_write_sector
extrn rust_ata_flush_cache

extrn rust_fat12_mount
extrn rust_fat12_ls
extrn rust_fat12_cat
extrn rust_fat12_save_file
extrn rust_ata_detect_devices
extrn rust_ata_get_selected_device
extrn rust_fat12_mount_drive
extrn rust_fat12_mount_letter
extrn rust_fat12_load_file
extrn rust_fat12_mkdir
extrn rust_fat12_cd
extrn rust_fat12_cd_parent
extrn rust_fat12_print_path

extrn rust_fat12_delete_file
extrn rust_fat12_remove_dir

kmain:
    cli
    cld
    call serial_init
    call vga_init

    mov esi, msg_banner
    call vga_puts

    ; Detect all IDE devices.
    call rust_ata_detect_devices
    test eax,eax
    jz .fat12_failed

    ; Get the first detected IDE device.
    call rust_ata_get_selected_device

    ; Mount FAT12 on the selected device.
    push eax
    call rust_fat12_mount_drive
    add esp,4

    test eax,eax
    jnz .fat12_failed
    mov esi, msg_fat12_ready
    call vga_puts
    jmp .init_interrupts
.fat12_failed:
    mov esi, msg_fat12_failed
    call vga_puts

.init_interrupts:
    call pic_init
    call idt_init
    call pit_init

	mov esi, msg_type_help
	call vga_puts

    lea edi, [input_buffer]
    mov ecx, 128
    xor eax, eax
    rep stosb
    lea edi, [history_buffer]
    mov ecx, HISTORY_MAX * HISTORY_LEN
    xor eax, eax
    rep stosb

    call shell_print_prompt

    ; Save the prompt start position for redraw_line.
    movzx eax, byte [vga_row]
    imul eax, 80
    movzx edx, byte [vga_col]
    add eax, edx
    sub eax, 5
    shl eax, 1
    mov [prompt_offset], eax

    sti

halt_loop:
    hlt
    jmp halt_loop

msg_banner db 'BingoOS Console v1.1 - prealpha',13,10,0
msg_type_help db 'Type "help" for list of commands.',13,10,0
msg_fat12_ready db 'FAT12: mounted',13,10,0
msg_fat12_failed db 'FAT12: mount failed',13,10,0
