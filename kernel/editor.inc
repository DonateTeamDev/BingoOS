
; ================================================
; BingoOS Text Editor — отрисовка экрана
; Строка 0  — заголовок
; Строки 1-23 — содержимое файла
; Строка 24 — статус
; ================================================

editor_render_cursor_pos dd 0

editor_title db 'BingoOS Text Editor | F2: Save | ESC: Exit', 0
editor_status db 'EDIT MODE', 0

editor_render:
    pushad
    cld

    ; Очистка экрана
    mov edi, VGA_MEM
    mov ecx, VGA_CELLS
    mov ax, 0x0720
    rep stosw

    ; Заголовок
    mov esi, editor_title
    mov edi, VGA_MEM
    mov ah, 0x0F

.title_loop:
    lodsb
    test al, al
    jz .draw_status
    stosw
    jmp .title_loop

.draw_status:
    ; Статусная строка
    mov esi, editor_status
    mov edi, VGA_MEM + (VGA_HEIGHT - 1) * VGA_WIDTH * 2
    mov ah, 0x70

.status_loop:
    lodsb
    test al, al
    jz .draw_text
    stosw
    jmp .status_loop

.draw_text:
    ; Начало текста — строка 1
    mov esi, editor_buffer
    mov edi, VGA_WIDTH
    xor ecx, ecx
    xor ebx, ebx

    mov dword [editor_render_cursor_pos], VGA_WIDTH

.text_loop:
    ; Проверяем позицию курсора
    cmp ecx, [editor_cursor]
    jne .check_end
    mov [editor_render_cursor_pos], edi

.check_end:
    cmp ecx, [editor_length]
    jae .text_done

    mov al, [esi]
    inc esi
    inc ecx

    ; Перевод строки
    cmp al, 10
    je .newline

    ; Не рисуем поверх статусной строки
    cmp edi, (VGA_HEIGHT - 1) * VGA_WIDTH
    jae .advance

    ; Вывод символа
    mov ah, 0x07
    push edi
    shl edi, 1
    add edi, VGA_MEM
    mov [edi], ax
    pop edi

.advance:
    inc edi
    inc ebx

    cmp ebx, VGA_WIDTH
    jb .text_loop

    xor ebx, ebx
    jmp .text_loop

.newline:
    mov eax, VGA_WIDTH
    sub eax, ebx
    add edi, eax
    xor ebx, ebx
    jmp .text_loop

.text_done:
    ; Если курсор стоит в конце файла
    cmp ecx, [editor_cursor]
    jne .cursor_ready
    mov [editor_render_cursor_pos], edi

.cursor_ready:
    ; Не позволяем курсору попасть на строку статуса
    mov eax, [editor_render_cursor_pos]
    cmp eax, (VGA_HEIGHT - 1) * VGA_WIDTH
    jb .cursor_valid

    mov eax, (VGA_HEIGHT - 1) * VGA_WIDTH - 1

.cursor_valid:
    mov [editor_render_cursor_pos], eax

    ; Переводим линейную позицию в row/col
    xor edx, edx
    mov ebx, VGA_WIDTH
    div ebx

    mov [vga_row], al
    mov [vga_col], dl

    ; Обновляем аппаратный курсор
    mov eax, [editor_render_cursor_pos]
    call vga_set_cursor_pos

    popad
    ret
