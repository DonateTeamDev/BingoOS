; Режим текстового редактора
editor_active db 0
editor_buffer rb 32769
editor_length dd 0
editor_cursor dd 0
editor_filename rb 13

; Буфер ввода
input_buffer rb 128
input_len dd 0
input_pos dd 0
shift_pressed db 0
ctrl_pressed db 0
caps_locked db 0        ; <--- НОВОЕ: Для Caps Lock
extended_key db 0

; История команд
HISTORY_MAX equ 16
HISTORY_LEN equ 64
history_buffer rb HISTORY_MAX * HISTORY_LEN
history_count dd 0
history_index dd 0
draft_buffer rb 128

current_drive db 0

prompt_offset dd 0
prompt db '> ', 0

public editor_buffer
public editor_length
public editor_filename

; Таблицы скан-кодов
scan_code_to_ascii:
    db 0, 0, '1', '2', '3', '4', '5', '6', '7', '8', '9', '0', '-', '=', 8, 9
    db 'q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p', '[', ']', 13, 0
    db 'a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l', ';', 39, '`', 0
    db '\', 'z', 'x', 'c', 'v', 'b', 'n', 'm', ',', '.', '/', 0
    db '*', 0, ' '

scan_code_to_ascii_shift:
    db 0, 0, '!', '@', '#', '$', '%', '^', '&', '*', '(', ')', '_', '+', 8, 9
    db 'Q', 'W', 'E', 'R', 'T', 'Y', 'U', 'I', 'O', 'P', '{', '}', 13, 0
    db 'A', 'S', 'D', 'F', 'G', 'H', 'J', 'K', 'L', ':', '"', '~', 0
    db '|', 'Z', 'X', 'C', 'V', 'B', 'N', 'M', '<', '>', '?', 0
    db '*', 0, ' '

isr_keyboard:
    pusha
    cld
    in al, 0x60

    ; E0 — начало расширенного скан-кода
    cmp al, 0xE0
    je .set_extended

    cmp byte [extended_key], 1
    je .handle_extended

    ; --------------------------------
    ; Модификаторы
    ; --------------------------------

    cmp al, 0x2A
    je .shift_on
    cmp al, 0x36
    je .shift_on
    cmp al, 0xAA
    je .shift_off
    cmp al, 0xB6
    je .shift_off

    cmp al, 0x1D
    je .ctrl_on
    cmp al, 0x9D
    je .ctrl_off

    cmp al, 0x3A
    je .caps_toggle

    ; Игнорируем отпускание клавиш
    test al, 0x80
    jnz .done

    ; --------------------------------
    ; Если открыт редактор,
    ; клавиши идут только в редактор
    ; --------------------------------

    cmp byte [editor_active], 1
    je .editor_keys

    ; --------------------------------
    ; Горячие клавиши оболочки
    ; --------------------------------

    cmp byte [ctrl_pressed], 1
    jne .normal_keys

    cmp al, 0x10
    je .hotkey_cancel

    cmp al, 0x1E
    je .hotkey_end

    cmp al, 0x26
    je .hotkey_clear

.normal_keys:

    ; Пробел
    cmp al, 0x39
    je .space

    ; Enter
    cmp al, 0x1C
    je .enter

    ; Backspace
    cmp al, 0x0E
    je .backspace

    ; Проверяем диапазон скан-кодов
    cmp al, 0x02
    jb .done

    cmp al, 0x38
    ja .done

    ; --------------------------------
    ; Преобразование scan code в ASCII
    ; --------------------------------

    movzx ebx, al

    mov al, [scan_code_to_ascii + ebx]

    ; Для букв Shift и Caps Lock работают как XOR
    cmp al, 'a'
    jb .not_letter

    cmp al, 'z'
    ja .not_letter

    mov dl, [shift_pressed]
    xor dl, [caps_locked]

    test dl, dl
    jz .check_ascii

    sub al, 32
    jmp .check_ascii

.not_letter:

    ; Для цифр и символов учитываем только Shift
    cmp byte [shift_pressed], 1
    jne .check_ascii

    mov al, [scan_code_to_ascii_shift + ebx]

.check_ascii:

    test al, al
    jz .done

    jmp .print_char

.space:
    mov al, ' '
    jmp .print_char

; ================================================
; ОБОЛОЧКА: ВСТАВКА СИМВОЛА
; ================================================

.print_char:

    mov ecx, [input_len]
    cmp ecx, 127
    jge .done

    mov edi, ecx
    mov esi, ecx
    dec esi

.shift_right_loop:

    cmp edi, [input_pos]
    jle .insert_now

    mov bl, [input_buffer + esi]
    mov [input_buffer + edi], bl

    dec edi
    dec esi

    jmp .shift_right_loop

.insert_now:

    mov ebx, [input_pos]
    mov [input_buffer + ebx], al

    inc dword [input_len]
    inc dword [input_pos]

    mov ebx, [input_len]
    mov byte [input_buffer + ebx], 0

    call redraw_line
    jmp .done

; ================================================
; ОБОЛОЧКА: BACKSPACE
; ================================================

.backspace:

    cmp dword [input_pos], 0
    je .done

    dec dword [input_pos]
    dec dword [input_len]

    mov ecx, [input_pos]
    mov edi, ecx
    mov esi, ecx
    inc esi

.shift_left_loop:

    cmp edi, [input_len]
    jge .finish_shift

    mov bl, [input_buffer + esi]
    mov [input_buffer + edi], bl

    inc edi
    inc esi

    jmp .shift_left_loop

.finish_shift:

    mov ebx, [input_len]
    mov byte [input_buffer + ebx], 0

    call redraw_line
    jmp .done

; ================================================
; ОБОЛОЧКА: ENTER
; ================================================

.enter:

    cmp dword [input_len], 0
    je .skip_save

    ; Сохраняем команду в историю
    mov eax, [history_count]
    mov ebx, HISTORY_MAX
    xor edx, edx
    div ebx

    imul edx, HISTORY_LEN

    lea edi, [history_buffer + edx]
    mov esi, input_buffer
    mov ecx, 64
    rep movsb

    inc dword [history_count]

.skip_save:

    mov eax, [history_count]
    mov [history_index], eax

    ; Переход на новую строку
    mov al, 13
    call vga_putc

    mov al, 10
    call vga_putc

    ; Выполняем команду
    call shell_execute

    ; Сбрасываем строку ввода
    mov dword [input_len], 0
    mov dword [input_pos], 0
    mov byte [input_buffer], 0

    ; Если редактор запущен — не выводим приглашение
    cmp byte [editor_active], 1
    je .done

    ; Сохраняем позицию нового приглашения
    movzx eax, byte [vga_row]
    imul eax, 160
    movzx edx, byte [vga_col]
    shl edx, 1
    add eax, edx
    mov [prompt_offset], eax

    call shell_print_prompt

    jmp .done

; ================================================
; МОДИФИКАТОРЫ
; ================================================

.shift_on:
    mov byte [shift_pressed], 1
    jmp .done

.shift_off:
    mov byte [shift_pressed], 0
    jmp .done

.ctrl_on:
    mov byte [ctrl_pressed], 1
    jmp .done

.ctrl_off:
    mov byte [ctrl_pressed], 0
    jmp .done

.caps_toggle:
    xor byte [caps_locked], 1
    jmp .done

; ================================================
; РАСШИРЕННЫЕ КЛАВИШИ
; ================================================

.set_extended:
    mov byte [extended_key], 1
    jmp .done

.handle_extended:

    mov byte [extended_key], 0

    ; Игнорируем отпускание расширенной клавиши
    test al, 0x80
    jnz .done

    ; В редакторе стрелки пока не используются.
    ; Главное — не передавать их истории оболочки.
    cmp byte [editor_active], 1
    je .done

    cmp al, 0x4B
    je .arrow_left

    cmp al, 0x4D
    je .arrow_right

    cmp al, 0x48
    je .arrow_up

    cmp al, 0x50
    je .arrow_down

    jmp .done

; ================================================
; ОБОЛОЧКА: СТРЕЛКА ВЛЕВО
; ================================================

.arrow_left:

    cmp dword [input_pos], 0
    je .done

    dec dword [input_pos]

    call redraw_line
    jmp .done

; ================================================
; ОБОЛОЧКА: СТРЕЛКА ВПРАВО
; ================================================

.arrow_right:

    mov eax, [input_pos]

    cmp eax, [input_len]
    jge .done

    inc dword [input_pos]

    call redraw_line
    jmp .done

; ================================================
; ОБОЛОЧКА: ИСТОРИЯ ВВЕРХ
; ================================================

.arrow_up:

    cmp dword [history_index], 0
    je .done

    mov eax, [history_count]

    cmp [history_index], eax
    jne .load_prev

    ; Сохраняем текущую строку как черновик
    mov esi, input_buffer
    mov edi, draft_buffer
    mov ecx, 128
    rep movsb

.load_prev:

    dec dword [history_index]

    mov eax, [history_index]
    mov ebx, HISTORY_MAX
    xor edx, edx
    div ebx

    imul edx, HISTORY_LEN

    lea esi, [history_buffer + edx]
    mov edi, input_buffer
    mov ecx, HISTORY_LEN
    rep movsb

    ; Очищаем остаток буфера
    mov edi, input_buffer
    add edi, HISTORY_LEN

    mov ecx, 64
    xor al, al
    rep stosb

    mov esi, input_buffer
    call strlen

    mov [input_len], eax
    mov [input_pos], eax

    call redraw_line
    jmp .done

; ================================================
; ОБОЛОЧКА: ИСТОРИЯ ВНИЗ
; ================================================

.arrow_down:

    mov eax, [history_count]

    cmp [history_index], eax
    jge .done

    inc dword [history_index]

    mov eax, [history_count]

    cmp [history_index], eax
    jne .load_next

    ; Возвращаем черновик
    mov esi, draft_buffer
    jmp .copy_next

.load_next:

    mov eax, [history_index]
    mov ebx, HISTORY_MAX
    xor edx, edx
    div ebx

    imul edx, HISTORY_LEN

    lea esi, [history_buffer + edx]

.copy_next:

    mov edi, input_buffer
    mov ecx, HISTORY_LEN
    rep movsb

    ; Очищаем остаток буфера
    mov edi, input_buffer
    add edi, HISTORY_LEN

    mov ecx, 64
    xor al, al
    rep stosb

    mov esi, input_buffer
    call strlen

    mov [input_len], eax
    mov [input_pos], eax

    call redraw_line
    jmp .done

; ================================================
; ГОРЯЧИЕ КЛАВИШИ ОБОЛОЧКИ
; ================================================

.hotkey_cancel:

    mov dword [input_len], 0
    mov dword [input_pos], 0
    mov byte [input_buffer], 0

    call redraw_line
    jmp .done

.hotkey_end:

    mov eax, [input_len]
    mov [input_pos], eax

    call redraw_line
    jmp .done

.hotkey_clear:

    mov edi, 0xB8000
    mov ecx, 80 * 25
    mov ax, 0x0720
    rep stosw

    mov byte [vga_row], 0
    mov byte [vga_col], 0

    mov dword [prompt_offset], 0

    call shell_print_prompt

    jmp .done

; ================================================
; РЕДАКТОР: ОБРАБОТКА КЛАВИШ
; ================================================

.editor_keys:

    ; ESC — выйти из редактора
    cmp al, 0x01
    je .editor_exit

    ; F2 — сохранить
    cmp al, 0x3C
    je .editor_save

    ; Enter — новая строка
    cmp al, 0x1C
    je .editor_enter

    ; Backspace — удалить последний символ
    cmp al, 0x0E
    je .editor_backspace

    ; Пробел
    cmp al, 0x39
    je .editor_space

    ; Остальные символы
    cmp al, 0x02
    jb .done

    cmp al, 0x38
    ja .done

    movzx ebx, al
    mov al, [scan_code_to_ascii + ebx]

    ; Буквы: Shift XOR Caps Lock
    cmp al, 'a'
    jb .editor_not_letter

    cmp al, 'z'
    ja .editor_not_letter

    mov dl, [shift_pressed]
    xor dl, [caps_locked]

    test dl, dl
    jz .editor_check_ascii

    sub al, 32
    jmp .editor_check_ascii

.editor_not_letter:

    ; Цифры и знаки: только Shift
    cmp byte [shift_pressed], 1
    jne .editor_check_ascii

    mov al, [scan_code_to_ascii_shift + ebx]

.editor_check_ascii:

    test al, al
    jz .done

    jmp .editor_insert

.editor_space:

    mov al, ' '
    jmp .editor_insert

.editor_insert:
    pushad
    mov dl, al

    cmp dword [editor_length], 32768
    jae .editor_full

    mov ecx, [editor_length]
    cmp ecx, [editor_cursor]
    jbe .append

    mov esi, editor_buffer
    add esi, ecx
    mov edi, esi
    inc edi

    mov ecx, [editor_length]
    sub ecx, [editor_cursor]
    std
    rep movsb
    cld

.append:
    mov eax, [editor_cursor]
    mov [editor_buffer + eax], dl
    inc dword [editor_cursor]
    inc dword [editor_length]

    mov eax, [editor_length]
    mov byte [editor_buffer + eax], 0

    popad
    call editor_render
    jmp .done

.editor_full:
    cld
    popad
    jmp .done

; ================================================
; РЕДАКТОР: ENTER
; ================================================

.editor_enter:

    mov al, 10
    jmp .editor_insert

; ================================================
; РЕДАКТОР: BACKSPACE
; ================================================

.editor_backspace:
    cmp dword [editor_cursor], 0
    je .done

    ; Переместить курсор назад
    dec dword [editor_cursor]

    ; Сдвинуть остаток текста влево
    mov esi, editor_buffer
    mov eax, [editor_cursor]
    add esi, eax

    mov edi, esi
    inc esi

    mov ecx, [editor_length]
    sub ecx, [editor_cursor]
    dec ecx

    jz .backspace_finish

    cld
    rep movsb

.backspace_finish:
    dec dword [editor_length]

    mov eax, [editor_length]
    mov byte [editor_buffer + eax], 0

    call editor_render
    jmp .done

; ================================================
; РЕДАКТОР: F2
; ================================================

.editor_save:
    call rust_fat12_save_file
    test eax, eax
    jnz .save_error

    mov esi, msg_fat12_saved
    call vga_puts
    call editor_render
    jmp .done

.save_error:
    mov esi, msg_editor_save_error
    call vga_puts
    call editor_render
    jmp .done

; ================================================
; РЕДАКТОР: ESC
; ================================================

.editor_exit:
    mov byte [editor_active], 0

    mov dword [editor_length], 0
    mov dword [editor_cursor], 0

    mov dword [input_len], 0
    mov dword [input_pos], 0
    mov byte [input_buffer], 0

    mov edi, editor_buffer
    mov ecx, 32769
    xor eax, eax
    cld
    rep stosb

    call vga_clear

    mov esi, msg_editor_exit
    call vga_puts

    ; Сохраняем позицию начала приглашения
    movzx eax, byte [vga_row]
    imul eax, 160
    movzx edx, byte [vga_col]
    shl edx, 1
    add eax, edx
    mov [prompt_offset], eax

    call shell_print_prompt
    jmp .done

; ================================================
; ЗАВЕРШЕНИЕ ISR
; ================================================

.done:

    mov al, 0x20
    out 0x20, al

    popa
    iretd


redraw_line:
    pusha
    cld

    ; Проверяем начало строки приглашения
    mov eax, [prompt_offset]
    shr eax, 1
    cmp eax, 80 * 25
    jb .valid_start

    xor eax, eax
    mov [prompt_offset], eax

.valid_start:
    mov ebp, eax

    ; Очищаем остаток экрана
    mov edi, 0xB8000
    lea edi, [edi + ebp * 2]

    mov ecx, 80 * 25
    sub ecx, ebp
    mov ax, 0x0720
    rep stosw

    ; Восстанавливаем позицию начала приглашения
    mov eax, ebp
    xor edx, edx
    mov ecx, 80
    div ecx

    mov [vga_row], al
    mov [vga_col], dl

    ; Рисуем настоящее приглашение, включая путь
    call shell_print_prompt

    ; Вычисляем позицию сразу после приглашения
    movzx eax, byte [vga_row]
    imul eax, 80
    movzx edx, byte [vga_col]
    add eax, edx
    mov ebx, eax

    ; Выводим введённую команду
    mov edi, 0xB8000
    lea edi, [edi + ebx * 2]

    mov esi, input_buffer
    mov ecx, [input_len]

    mov edx, 80 * 25
    sub edx, ebx
    cmp ecx, edx
    jbe .print_loop

    mov ecx, edx

.print_loop:
    test ecx, ecx
    jz .update_cursor

    lodsb
    mov ah, 0x07
    stosw

    dec ecx
    jmp .print_loop

.update_cursor:
    ; Позиция курсора после введённого текста
    mov eax, ebx
    add eax, [input_pos]

    cmp eax, (80 * 25) - 1
    jbe .cursor_valid

    mov eax, (80 * 25) - 1

.cursor_valid:
    xor edx, edx
    mov ecx, 80
    div ecx

    mov [vga_row], al
    mov [vga_col], dl

    popa
    ret

; ESI = адрес строки с нулевым завершением
; EAX = длина строки
strlen:
    push esi
    xor eax, eax

.loop:
    cmp byte [esi + eax], 0
    je .done
    inc eax
    jmp .loop

.done:
    pop esi
    ret

msg_fat12_saved db 'FAT12: file saved successfully', 13, 10, 0
msg_editor_save_error db 'Editor: failed to save file!', 13, 10, 0
msg_editor_exit db 'Editor closed.', 13, 10, 0




