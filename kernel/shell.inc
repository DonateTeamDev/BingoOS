
shell_execute:
    cmp dword [input_len], 0
    je .ret

    ; Normalize command name to lowercase.
    ; Arguments and type() text remain unchanged.
    mov esi, input_buffer

.normalize_command:
    mov al, [esi]
    test al, al
    jz .command_normalized

    cmp al, ' '
    je .command_normalized
    cmp al, '('
    je .command_normalized

    cmp al, 'A'
    jb .normalize_next
    cmp al, 'Z'
    ja .normalize_next

    add byte [esi], 32

.normalize_next:
    inc esi
    jmp .normalize_command

.command_normalized:

    ; Drive switching: C:, D:, E:
    mov al, [input_buffer]
    cmp al, 'c'
    jne .check_drive_d
    cmp byte [input_buffer+1], ':'
    jne .check_drive_d
    cmp byte [input_buffer+2], 0
    jne .check_drive_d

    push 0
    call rust_fat12_mount_letter
    add esp, 4
    test eax, eax
    jnz .drive_failed

    mov byte [active_drive_letter], 'C'
    mov esi, msg_drive_c
    call vga_puts
    jmp .ret

.check_drive_d:
    mov al, [input_buffer]
    cmp al, 'd'
    jne .check_drive_e
    cmp byte [input_buffer+1], ':'
    jne .check_drive_e
    cmp byte [input_buffer+2], 0
    jne .check_drive_e

    push 1
    call rust_fat12_mount_letter
    add esp, 4
    test eax, eax
    jnz .drive_failed

    mov byte [active_drive_letter], 'D'
    mov esi, msg_drive_d
    call vga_puts
    jmp .ret

.check_drive_e:
    mov al, [input_buffer]
    cmp al, 'e'
    jne .check_help
    cmp byte [input_buffer+1], ':'
    jne .check_help
    cmp byte [input_buffer+2], 0
    jne .check_help

    push 2
    call rust_fat12_mount_letter
    add esp, 4
    test eax, eax
    jnz .drive_failed

    mov byte [active_drive_letter], 'E'
    mov esi, msg_drive_e
    call vga_puts
    jmp .ret

.drive_failed:
    mov esi, msg_drive_failed
    call vga_puts
    jmp .ret

    ; HELP
.check_help:
    mov esi, input_buffer
    mov edi, str_help
    call strcmp
    cmp eax, 1
    je .do_help

    ; TYPE
.check_type:
    cmp byte [input_buffer], 't'
    jne .check_fs
    cmp byte [input_buffer+1], 'y'
    jne .check_fs
    cmp byte [input_buffer+2], 'p'
    jne .check_fs
    cmp byte [input_buffer+3], 'e'
    jne .check_fs

    mov al, [input_buffer+4]
    test al, al
    jz .do_type
    cmp al, ' '
    je .do_type
    cmp al, '('
    je .do_type
    jmp .check_fs

.check_fs:
    ; LS / DIR
    mov esi, input_buffer
    mov edi, str_ls
    call strcmp
    cmp eax, 1
    je .do_ls

    mov esi, input_buffer
    mov edi, str_dir
    call strcmp
    cmp eax, 1
    je .do_ls

    ; MKDIR
    cmp byte [input_buffer], 'm'
    jne .check_cd
    cmp byte [input_buffer+1], 'k'
    jne .check_cd
    cmp byte [input_buffer+2], 'd'
    jne .check_cd
    cmp byte [input_buffer+3], 'i'
    jne .check_cd
    cmp byte [input_buffer+4], 'r'
    jne .check_cd
    cmp byte [input_buffer+5], 0
    je .mkdir_usage
    cmp byte [input_buffer+5], ' '
    je .do_mkdir
    jmp .check_cd

.check_cd:
    ; CD
    cmp byte [input_buffer], 'c'
    jne .check_cat
    cmp byte [input_buffer+1], 'd'
    jne .check_cat
    cmp byte [input_buffer+2], 0
    je .cd_usage
    cmp byte [input_buffer+2], ' '
    jne .check_cat

    ; cd ..
    cmp byte [input_buffer+3], '.'
    jne .check_cd_root
    cmp byte [input_buffer+4], '.'
    jne .check_cat
    cmp byte [input_buffer+5], 0
    jne .check_cat
    jmp .do_cd_parent

.check_cd_root:
    cmp byte [input_buffer+3], '\'
    je .do_cd_root
    cmp byte [input_buffer+3], '/'
    je .do_cd_root
    cmp byte [input_buffer+3], 0
    je .cd_usage
    jmp .do_cd

.check_cat:
    ; CAT
    cmp byte [input_buffer], 'c'
    jne .check_edit
    cmp byte [input_buffer+1], 'a'
    jne .check_edit
    cmp byte [input_buffer+2], 't'
    jne .check_edit
    cmp byte [input_buffer+3], 0
    je .cat_usage
    cmp byte [input_buffer+3], ' '
    je .do_cat
    jmp .check_edit

.check_edit:
    ; EDIT
    cmp byte [input_buffer], 'e'
    jne .check_del
    cmp byte [input_buffer+1], 'd'
    jne .check_del
    cmp byte [input_buffer+2], 'i'
    jne .check_del
    cmp byte [input_buffer+3], 't'
    jne .check_del
    cmp byte [input_buffer+4], 0
    je .edit_usage
    cmp byte [input_buffer+4], ' '
    je .do_edit
    jmp .check_del

.check_del:
    ; DEL
    cmp byte [input_buffer], 'd'
    jne .check_rmdir
    cmp byte [input_buffer+1], 'e'
    jne .check_rmdir
    cmp byte [input_buffer+2], 'l'
    jne .check_rmdir
    cmp byte [input_buffer+3], 0
    je .del_usage
    cmp byte [input_buffer+3], ' '
    je .do_del
    jmp .check_rmdir

.check_rmdir:
    ; RMDIR
    cmp byte [input_buffer], 'r'
    jne .check_screencls
    cmp byte [input_buffer+1], 'm'
    jne .check_screencls
    cmp byte [input_buffer+2], 'd'
    jne .check_screencls
    cmp byte [input_buffer+3], 'i'
    jne .check_screencls
    cmp byte [input_buffer+4], 'r'
    jne .check_screencls
    cmp byte [input_buffer+5], 0
    je .rmdir_usage
    cmp byte [input_buffer+5], ' '
    je .do_rmdir
    jmp .check_screencls

.check_screencls:
    ; CTS
    mov esi, input_buffer
    mov edi, str_cts
    call strcmp
    cmp eax, 1
    je .do_screencls

    ; BOSVER
    mov esi, input_buffer
    mov edi, str_bosver
    call strcmp
    cmp eax, 1
    je .do_bosver

    ; ABOUTBOS
    mov esi, input_buffer
    mov edi, str_aboutbos
    call strcmp
    cmp eax, 1
    je .do_aboutbos

    ; /r, /t, /s
    cmp byte [input_buffer], '/'
    jne .unknown

    cmp byte [input_buffer+1], 'r'
    je .check_restart
    cmp byte [input_buffer+1], 't'
    je .check_time
    cmp byte [input_buffer+1], 's'
    je .check_shutdown
    jmp .unknown

.check_restart:
    mov al, [input_buffer+2]
    test al, al
    jz .do_restart
    cmp al, ' '
    je .do_restart
    jmp .unknown

.check_time:
    mov al, [input_buffer+2]
    test al, al
    jz .do_time
    cmp al, ' '
    je .do_time
    jmp .unknown

.check_shutdown:
    mov al, [input_buffer+2]
    test al, al
    jz .do_shutdown
    jmp .unknown

; ================================================
; COMMAND HANDLERS
; ================================================

.do_help:
    mov esi, msg_help
    call vga_puts
    jmp .ret

.do_type:
    lea esi, [input_buffer+4]

.type_skip:
    mov al, [esi]
    test al, al
    jz .ret
    cmp al, ' '
    je .type_next
    cmp al, '('
    je .type_next
    cmp al, '"'
    je .type_next
    jmp .type_find_end

.type_next:
    inc esi
    jmp .type_skip

.type_find_end:
    mov edi, esi

.type_scan:
    mov al, [edi]
    test al, al
    jz .type_print
    cmp al, ')'
    je .type_cut
    cmp al, '"'
    je .type_cut
    inc edi
    jmp .type_scan

.type_cut:
    mov byte [edi], 0

.type_print:
    call vga_puts
    mov al, 13
    call vga_putc
    mov al, 10
    call vga_putc
    jmp .ret

.do_ls:
    call rust_fat12_ls
    jmp .ret

.do_mkdir:
    lea eax, [input_buffer+6]
    push eax
    call rust_fat12_mkdir
    add esp, 4
    jmp .ret

.do_cd:
    lea eax, [input_buffer+3]
    push eax
    call rust_fat12_cd
    add esp, 4
    test eax, eax
    jnz .ret
    mov esi, msg_cd_ok
    call vga_puts
    jmp .ret

.do_cd_parent:
    call rust_fat12_cd_parent
    test eax, eax
    jnz .ret
    mov esi, msg_cd_ok
    call vga_puts
    jmp .ret

.do_cd_root:
    push input_buffer+3
    call rust_fat12_cd
    add esp, 4
    test eax, eax
    jnz .ret
    mov esi, msg_cd_ok
    call vga_puts
    jmp .ret

.do_cat:
    lea eax, [input_buffer+4]
    push eax
    call rust_fat12_cat
    add esp, 4
    jmp .ret

.do_del:
    cmp byte [input_buffer+4], 0
    je .del_usage

    lea eax, [input_buffer+4]
    push eax
    call rust_fat12_delete_file
    add esp, 4

    test eax, eax
    jnz .del_error

    mov esi, msg_del_ok
    call vga_puts
    jmp .ret

.del_usage:
    mov esi, msg_usage_del
    call vga_puts
    jmp .ret

.del_error:
    cmp eax, 3
    je .del_not_found
    cmp eax, 4
    je .del_is_directory

    mov esi, msg_del_error
    call vga_puts
    jmp .ret

.del_not_found:
    mov esi, msg_del_not_found
    call vga_puts
    jmp .ret

.del_is_directory:
    mov esi, msg_del_is_directory
    call vga_puts
    jmp .ret

.do_rmdir:
    cmp byte [input_buffer+6], 0
    je .rmdir_usage

    lea eax, [input_buffer+6]
    push eax
    call rust_fat12_remove_dir
    add esp, 4

    test eax, eax
    jz .rmdir_ok

    cmp eax, 3
    je .rmdir_not_found

    mov esi, msg_rmdir_error
    call vga_puts
    jmp .ret

.rmdir_usage:
    mov esi, msg_usage_rmdir
    call vga_puts
    jmp .ret

.rmdir_ok:
    mov esi, msg_rmdir_ok
    call vga_puts
    jmp .ret

.rmdir_not_found:
    mov esi, msg_rmdir_not_found
    call vga_puts
    jmp .ret

.do_edit:
    lea esi, [input_buffer+5]
    cmp byte [esi], 0
    je .edit_usage

    ; Clear filename buffer.
    mov edi, editor_filename
    mov ecx, 128
    xor eax, eax
    rep stosb

    ; Copy filename (maximum 127 characters).
    lea esi, [input_buffer+5]
    mov edi, editor_filename
    mov ecx, 127

.edit_copy_name:
    lodsb
    test al, al
    jz .edit_name_done

    stosb
    loop .edit_copy_name

    ; Reject names that exceed the buffer.
    cmp byte [esi], 0
    jne .edit_usage

.edit_name_done:
    ; Clear editor buffer.
    mov edi, editor_buffer
    mov ecx, 32769
    xor eax, eax
    rep stosb

    mov dword [editor_length], 0
    mov dword [editor_cursor], 0

    push editor_filename
    call rust_fat12_load_file
    add esp, 4

    test eax, eax
    jz .edit_open

    cmp eax, 3
    je .edit_open

    mov esi, msg_edit_load_error
    call vga_puts
    jmp .ret

.edit_open:
    mov eax, [editor_length]
    mov [editor_cursor], eax

    mov byte [editor_active], 1
    call editor_render
    jmp .ret

.edit_usage:
    mov esi, msg_edit_usage
    call vga_puts
    jmp .ret

.mkdir_usage:
    mov esi, msg_usage_mkdir
    call vga_puts
    jmp .ret

.cat_usage:
    mov esi, msg_usage_cat
    call vga_puts
    jmp .ret

.cd_usage:
    mov esi, msg_usage_cd
    call vga_puts
    jmp .ret

.do_restart:
    mov al, 0xFE
    out 0x64, al
    jmp .ret

.do_time:
    call print_time
    jmp .ret

.do_screencls:
    call vga_clear
    jmp .ret

.do_bosver:
    mov esi, msg_bosver
    call vga_puts
    jmp .ret

.do_aboutbos:
    mov esi, msg_aboutbos
    call vga_puts
    jmp .ret

.do_shutdown:
    mov dx, 0x0604
    mov ax, 0x2000
    out dx, ax
    jmp $

.unknown:
    mov esi, msg_unknown
    call vga_puts
    jmp .ret

.ret:
    ret

print_time:
    pushad
.wait_uip:
    mov al, 0x0A
    out 0x70, al
    in al, 0x71
    test al, 0x80
    jnz .wait_uip
    mov al, 0
    out 0x70, al
    in al, 0x71
    mov [rtc_seconds], al
    mov al, 2
    out 0x70, al
    in al, 0x71
    mov [rtc_minutes], al
    mov al, 4
    out 0x70, al
    in al, 0x71
    mov [rtc_hours], al
    mov al, 0x0B
    out 0x70, al
    in al, 0x71
    mov [rtc_status_b], al
    mov al, [rtc_hours]
    mov byte [rtc_pm], 0
    test al, 0x80
    jz .hour_flag_done
    and al, 0x7F
    mov [rtc_hours], al
    mov byte [rtc_pm], 1
.hour_flag_done:
    test byte [rtc_status_b], 4
    jnz .binary_mode
    mov al, [rtc_seconds]
    call bcd_to_binary
    mov [rtc_seconds], al
    mov al, [rtc_minutes]
    call bcd_to_binary
    mov [rtc_minutes], al
    mov al, [rtc_hours]
    call bcd_to_binary
    mov [rtc_hours], al
.binary_mode:
    test byte [rtc_status_b], 2
    jnz .print_values
    cmp byte [rtc_pm], 0
    je .am
    cmp byte [rtc_hours], 12
    je .print_values
    add byte [rtc_hours], 12
    jmp .print_values
.am:
    cmp byte [rtc_hours], 12
    jne .print_values
    mov byte [rtc_hours], 0
.print_values:
    mov al, [rtc_hours]
    call print_two_digits
    mov al, ':'
    call vga_putc
    mov al, [rtc_minutes]
    call print_two_digits
    mov al, ':'
    call vga_putc
    mov al, [rtc_seconds]
    call print_two_digits
    mov al, 13
    call vga_putc
    mov al, 10
    call vga_putc
    popad
    ret

bcd_to_binary:
    push ebx
    mov bl, al
    and al, 0x0F
    mov bh, al
    mov al, bl
    shr al, 4
    and al, 0x0F
    mov bl, 10
    mul bl
    add al, bh
    pop ebx
    ret

print_two_digits:
    push eax
    push ebx
    xor ah, ah
    mov bl, 10
    div bl
    add al, '0'
    mov [time_digit_tens], al
    mov al, ah
    add al, '0'
    mov [time_digit_ones], al
    mov al, [time_digit_tens]
    call vga_putc
    mov al, [time_digit_ones]
    call vga_putc
    pop ebx
    pop eax
    ret

strcmp:
.loop:
    mov al, [esi]
    mov bl, [edi]
    cmp al, bl
    jne .no
    test al, al
    jz .yes
    inc esi
    inc edi
    jmp .loop
.yes:
    mov eax, 1
    ret
.no:
    xor eax, eax
    ret

; ================================================
; ACTIVE DRIVE PROMPT
; ================================================

active_drive_letter db 'C'
drive_prefix db 'C:', 0
prompt_suffix db '>', 0

shell_print_prompt:
    mov al, [active_drive_letter]
    mov [drive_prefix], al

    mov esi, drive_prefix
    call vga_puts

    call rust_fat12_print_path

    mov esi, prompt_suffix
    call vga_puts

    ; Сохраняем начало ввода после приглашения
    movzx eax, byte [vga_row]
    imul eax, 160
    movzx edx, byte [vga_col]
    shl edx, 1
    add eax, edx
    mov [prompt_offset], eax

    ret

str_help db 'help',0
str_ls db 'ls',0
str_dir db 'dir',0
str_cts db 'cts',0
msg_usage_mkdir db 'Usage: mkdir directory',13,10,0
msg_usage_cat   db 'Usage: cat file.txt',13,10,0
msg_usage_cd    db 'Usage: cd directory',13,10,0
str_bosver db 'bosver',0
str_aboutbos db 'aboutbos',0
msg_bosver db 'BingoOS Pre-Alpha',13,10,'Build 01-1.1',13,10,'32-bit Operating System',13,10,0
msg_aboutbos db 'BingoOS - Hobby Operating System',13,10,'Assembler: FASM 1.73.35',13,10,0
msg_help db 'Commands:',13,10,'help - command list',13,10,'ls / dir - list current directory',13,10,'mkdir NAME - create directory',13,10,'cd NAME - change directory',13,10,'cd .. - parent directory',13,10,'cd \ - root directory',13,10,'cat NAME.EXT - display a file',13,10,'edit NAME.EXT - edit a file',13,10,'type("text") - print text',13,10,'/r - reboot',13,10,'/t - show time',13,10,'cts - clear screen',13,10,'bosver - version',13,10,'aboutbos - about BingoOS',13,10,'/s - shutdown',13,10,'del name.txt - Delete file',13,10,'rmdir directory - Remove directory',13,10,0
msg_unknown db 'Unknown command.',13,10,0
msg_edit_usage db 'Usage: edit File.TXT (8.3 format, 8 - name symbols, 3 - extension)',13,10,0
msg_drive_c db 'Drive C: selected',13,10,0
msg_drive_d db 'Drive D: selected',13,10,0
msg_drive_e db 'Drive E: selected',13,10,0
msg_drive_failed db 'Drive not found or mount failed',13,10,0
msg_edit_load_error db 'Editor: failed to load file!',13,10,0
msg_cd_ok db 'Directory changed',13,10,0
msg_del_ok db 'File deleted',13,10,0
msg_del_error db 'Delete failed',13,10,0
msg_del_not_found db 'File not found',13,10,0
msg_del_is_directory db 'Cannot delete directory',13,10,0
msg_rmdir_ok db 'Directory deleted',13,10,0
msg_rmdir_not_found db 'Directory not found',13,10,0
msg_rmdir_error db 'Directory delete failed',13,10,0
msg_usage_del   db 'Usage: del file.txt',13,10,0
msg_usage_rmdir db 'Usage: rmdir directory',13,10,0
time_digit_tens db 0
time_digit_ones db 0
rtc_seconds db 0
rtc_minutes db 0
rtc_hours db 0
rtc_status_b db 0
rtc_pm db 0
