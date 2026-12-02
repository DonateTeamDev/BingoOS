use core::ptr;

use crate::ata;

static mut PARTITION_LBA: u32 = 0;
static mut ACTIVE_DRIVE: u32 = 0;

#[no_mangle]
pub unsafe extern "C" fn rust_fat12_mount_drive(index: u32) -> u32 {
    if ata::rust_ata_select_device(index) != 0 {
        return mount_error(20);
    }

    ACTIVE_DRIVE = index;

    rust_fat12_mount()
}

#[no_mangle]
pub unsafe extern "C" fn rust_fat12_get_active_drive() -> u32 {
    ACTIVE_DRIVE
}

#[no_mangle]
pub unsafe extern "C" fn rust_fat12_mount_letter(ordinal: u32) -> u32 {
    let mask = ata::rust_ata_get_detected_mask();
    let mut found = 0u32;

    for index in 0..4u32 {
        if mask & (1u32 << index) != 0 {
            if found == ordinal {
                return rust_fat12_mount_drive(index);
            }

            found += 1;
        }
    }

    mount_error(21)
}

// ============================================================
// FAT12 GEOMETRY
// ============================================================

const SECTOR_SIZE: usize = 512;
const ROOT_ENTRY_SIZE: usize = 32;

const EXPECTED_TOTAL_SECTORS: u32 = 2880;
const MAX_ROOT_ENTRIES: usize = 224;
const MAX_FAT_SECTORS: usize = 9;
const MAX_ROOT_SECTORS: usize = 14;

const FAT_EOC: u16 = 0x0FFF;
const FAT_BAD: u16 = 0x0FF7;
const FAT_EOC_MIN: u16 = 0x0FF8;

const VGA_MEMORY: *mut u16 = 0xB8000 as *mut u16;
const VGA_WIDTH: usize = 80;
const VGA_HEIGHT: usize = 25;

// ============================================================
// ALIGNED BUFFERS
// ============================================================

#[repr(align(2))]
struct Aligned512([u8; SECTOR_SIZE]);

#[repr(align(2))]
struct AlignedFat([u8; MAX_FAT_SECTORS * SECTOR_SIZE]);

#[repr(align(2))]
struct AlignedRoot([u8; MAX_ROOT_SECTORS * SECTOR_SIZE]);

static mut BOOT: Aligned512 = Aligned512([0; SECTOR_SIZE]);
static mut SECTOR: Aligned512 = Aligned512([0; SECTOR_SIZE]);
static mut FAT: AlignedFat =
    AlignedFat([0; MAX_FAT_SECTORS * SECTOR_SIZE]);
static mut ROOT: AlignedRoot =
    AlignedRoot([0; MAX_ROOT_SECTORS * SECTOR_SIZE]);

// ============================================================
// EDITOR VARIABLES PROVIDED BY ASM
// ============================================================

extern "C" {
    static mut editor_buffer: u8;
    static mut editor_length: u32;
    static mut editor_filename: u8;
	
	static mut vga_row: u8;
	static mut vga_col: u8;
}

// ============================================================
// MOUNTED VOLUME INFORMATION
// ============================================================

static mut MOUNTED: bool = false;

// 0 = корневой каталог, иначе номер кластера каталога.
static mut CURRENT_DIR_CLUSTER: u16 = 0;
static mut RESERVED_SECTORS: u32 = 0;
static mut FAT_COUNT: u32 = 0;
static mut SECTORS_PER_FAT: u32 = 0;
static mut ROOT_ENTRIES: u32 = 0;
static mut TOTAL_SECTORS: u32 = 0;
static mut SECTORS_PER_CLUSTER: u32 = 0;

static mut CURRENT_DIR_DEPTH: usize = 0;
static mut CURRENT_DIR_NAMES: [[u8; 128]; 16] = [[0; 128]; 16];

static mut FAT1_LBA: u32 = 0;
static mut ROOT_LBA: u32 = 0;
static mut DATA_LBA: u32 = 0;
static mut ROOT_SECTORS: u32 = 0;
static mut CLUSTER_COUNT: u32 = 0;

// ============================================================
// VGA OUTPUT
// ============================================================

static mut VGA_POSITION: usize = 0;

unsafe fn vga_update_cursor() {
    let pos = VGA_POSITION.min(VGA_WIDTH * VGA_HEIGHT - 1);

    asm_outb(0x3D4, 0x0F);
    asm_outb(0x3D5, pos as u8);
    asm_outb(0x3D4, 0x0E);
    asm_outb(0x3D5, (pos >> 8) as u8);
}

unsafe fn asm_outb(port: u16, value: u8) {
    core::arch::asm!(
        "out dx, al",
        in("dx") port,
        in("al") value,
        options(nomem, nostack, preserves_flags)
    );
}

unsafe fn vga_scroll() {
    let screen = VGA_MEMORY;

    for row in 1..VGA_HEIGHT {
        for col in 0..VGA_WIDTH {
            let from = row * VGA_WIDTH + col;
            let to = (row - 1) * VGA_WIDTH + col;

            ptr::write_volatile(
                screen.add(to),
                ptr::read_volatile(screen.add(from)),
            );
        }
    }

    for col in 0..VGA_WIDTH {
        ptr::write_volatile(
            screen.add((VGA_HEIGHT - 1) * VGA_WIDTH + col),
            0x0720,
        );
    }

    VGA_POSITION = (VGA_HEIGHT - 1) * VGA_WIDTH;
}

unsafe fn put_byte(byte: u8) {
    // Получаем актуальную позицию курсора из ASM.
    VGA_POSITION =
        (ptr::read_volatile(ptr::addr_of!(vga_row)) as usize)
        * VGA_WIDTH
        + ptr::read_volatile(ptr::addr_of!(vga_col)) as usize;

    if byte == b'\r' {
        return;
    }

    if byte == b'\n' {
        VGA_POSITION =
            (VGA_POSITION / VGA_WIDTH + 1) * VGA_WIDTH;
    } else {
        if VGA_POSITION >= VGA_WIDTH * VGA_HEIGHT {
            vga_scroll();
        }

        ptr::write_volatile(
            VGA_MEMORY.add(VGA_POSITION),
            0x0700 | byte as u16,
        );

        VGA_POSITION += 1;
    }

    if VGA_POSITION >= VGA_WIDTH * VGA_HEIGHT {
        vga_scroll();
    }

    // Возвращаем обновлённую позицию в ASM.
    ptr::write_volatile(
        ptr::addr_of_mut!(vga_row),
        (VGA_POSITION / VGA_WIDTH) as u8,
    );

    ptr::write_volatile(
        ptr::addr_of_mut!(vga_col),
        (VGA_POSITION % VGA_WIDTH) as u8,
    );

    vga_update_cursor();
}

unsafe fn print(text: &[u8]) {
    for &byte in text {
        put_byte(byte);
    }
}

unsafe fn print_cstr(text: *const u8) {
    if text.is_null() {
        return;
    }

    let mut i = 0usize;

    while i < 256 {
        let c = ptr::read(text.add(i));

        if c == 0 {
            break;
        }

        put_byte(c);
        i += 1;
    }
}

unsafe fn print_u32(mut value: u32) {
    let mut digits = [0u8; 10];
    let mut count = 0usize;

    if value == 0 {
        put_byte(b'0');
        return;
    }

    while value > 0 && count < digits.len() {
        digits[count] = b'0' + (value % 10) as u8;
        value /= 10;
        count += 1;
    }

    while count > 0 {
        count -= 1;
        put_byte(digits[count]);
    }
}

// ============================================================
// ATA HELPERS
// ============================================================

unsafe fn read_sector(lba: u32, buffer: *mut u8) -> Result<(), u32> {
    ata::read_sector(lba, buffer)
}

unsafe fn write_sector(lba: u32, buffer: *const u8) -> Result<(), u32> {
    ata::write_sector(lba, buffer)
}

unsafe fn flush_disk() -> Result<(), u32> {
    ata::flush_cache()
}

// ============================================================
// FAT12 ENTRY ACCESS
// ============================================================

unsafe fn fat_get(cluster: u16) -> u16 {
    let offset = cluster as usize + (cluster as usize / 2);
    let fat = ptr::addr_of!(FAT.0) as *const u8;

    let a = ptr::read(fat.add(offset)) as u16;
    let b = ptr::read(fat.add(offset + 1)) as u16;

    if cluster & 1 == 0 {
        (a | (b << 8)) & 0x0FFF
    } else {
        ((a >> 4) | (b << 4)) & 0x0FFF
    }
}

unsafe fn fat_set(cluster: u16, value: u16) {
    let offset = cluster as usize + (cluster as usize / 2);
    let fat = ptr::addr_of_mut!(FAT.0) as *mut u8;

    let a = ptr::read(fat.add(offset));
    let b = ptr::read(fat.add(offset + 1));

    let value = value & 0x0FFF;

    if cluster & 1 == 0 {
        ptr::write(fat.add(offset), value as u8);
        ptr::write(
            fat.add(offset + 1),
            (b & 0xF0) | ((value >> 8) as u8 & 0x0F),
        );
    } else {
        ptr::write(
            fat.add(offset),
            (a & 0x0F) | ((value << 4) as u8 & 0xF0),
        );
        ptr::write(fat.add(offset + 1), (value >> 4) as u8);
    }
}

unsafe fn valid_cluster(cluster: u16) -> bool {
    cluster >= 2 && (cluster as u32) <= CLUSTER_COUNT + 1
}

unsafe fn cluster_lba(cluster: u16) -> u32 {
    DATA_LBA
        + (cluster as u32 - 2) * SECTORS_PER_CLUSTER
}

// ============================================================
// SAVE FAT COPIES
// ============================================================

unsafe fn save_fat() -> Result<(), u32> {
    let fat_ptr = ptr::addr_of!(FAT.0) as *const u8;

    for sector in 0..SECTORS_PER_FAT {
        let buffer = fat_ptr.add(sector as usize * SECTOR_SIZE);

        write_sector(FAT1_LBA + sector, buffer)?;

        write_sector(
            FAT1_LBA + SECTORS_PER_FAT + sector,
            buffer,
        )?;
    }

    flush_disk()
}

// ============================================================
// SAVE ROOT DIRECTORY
// ============================================================

unsafe fn save_root() -> Result<(), u32> {
    let root_ptr = ptr::addr_of!(ROOT.0) as *const u8;

    for sector in 0..ROOT_SECTORS {
        write_sector(
            ROOT_LBA + sector,
            root_ptr.add(sector as usize * SECTOR_SIZE),
        )?;
    }

    flush_disk()
}

// ============================================================
// 8.3 FILENAME CONVERSION
// ============================================================

unsafe fn make_filename(
    input: *const u8,
    output: &mut [u8; 11],
) -> Result<(), u32> {
    if input.is_null() {
        return Err(10);
    }

    for i in 0..11 {
        output[i] = b' ';
    }

    let mut i = 0usize;
    let mut base_len = 0usize;
    let mut ext_len = 0usize;
    let mut extension = false;

    loop {
        if i >= 13 {
            return Err(10);
        }

        let c = ptr::read(input.add(i));

        if c == 0 {
            break;
        }

        i += 1;

        if c == b'.' {
            if extension || base_len == 0 {
                return Err(10);
            }

            extension = true;
            continue;
        }

        let c = if c.is_ascii_lowercase() {
            c.to_ascii_uppercase()
        } else {
            c
        };

        if !(c.is_ascii_alphanumeric()
            || c == b'_'
            || c == b'-')
        {
            return Err(10);
        }

        if extension {
            if ext_len >= 3 {
                return Err(10);
            }

            output[8 + ext_len] = c;
            ext_len += 1;
        } else {
            if base_len >= 8 {
                return Err(10);
            }

            output[base_len] = c;
            base_len += 1;
        }
    }

    if base_len == 0 {
        return Err(10);
    }

    Ok(())
}

unsafe fn filename_matches(entry: *const u8, name: &[u8; 11]) -> bool {
    for i in 0..11 {
        if ptr::read(entry.add(i)) != name[i] {
            return false;
        }
    }

    true
}

unsafe fn print_filename(entry: *const u8) {
    for i in 0..8 {
        let c = ptr::read(entry.add(i));

        if c == b' ' {
            break;
        }

        put_byte(c);
    }

    let mut has_ext = false;

    for i in 8..11 {
        if ptr::read(entry.add(i)) != b' ' {
            has_ext = true;
            break;
        }
    }

    if has_ext {
        put_byte(b'.');

        for i in 8..11 {
            let c = ptr::read(entry.add(i));

            if c == b' ' {
                break;
            }

            put_byte(c);
        }
    }
}

// ============================================================
// VFAT LONG FILE NAME - BASIC HELPERS
// ============================================================

const LFN_MAX_BYTES: usize = 127;
const LFN_ENTRY_ATTR: u8 = 0x0F;

// Читает и проверяет ASCII-имя из командной строки.
unsafe fn read_lfn_name(
    input: *const u8,
    output: &mut [u8; 128],
) -> Result<usize, u32> {
    if input.is_null() {
        return Err(10);
    }

    for i in 0..128 {
        output[i] = 0;
    }

    let mut len = 0usize;

    while len < LFN_MAX_BYTES {
        let c = ptr::read(input.add(len));

        if c == 0 {
            break;
        }

        // Пока поддерживаем ASCII.
        if !(0x20..=0x7E).contains(&c) {
            return Err(10);
        }

        // Символы, запрещённые в именах FAT.
        if c == b'"'
            || c == b'*'
            || c == b'/'
            || c == b':'
            || c == b'<'
            || c == b'>'
            || c == b'?'
            || c == b'\\'
            || c == b'|'
        {
            return Err(10);
        }

        output[len] = c;
        len += 1;
    }

    if len == 0 || len > LFN_MAX_BYTES {
        return Err(10);
    }

    // Если буфер закончился, проверяем, что имя не длиннее лимита.
    if len == LFN_MAX_BYTES && ptr::read(input.add(len)) != 0 {
        return Err(10);
    }

    // FAT не допускает точку или пробел в конце имени.
    if output[len - 1] == b'.' || output[len - 1] == b' ' {
        return Err(10);
    }

    Ok(len)
}

// Контрольная сумма короткого имени 8.3.
fn lfn_checksum(short_name: &[u8; 11]) -> u8 {
    let mut sum = 0u8;

    for &byte in short_name {
        sum = sum.rotate_right(1).wrapping_add(byte);
    }

    sum
}

// Генерирует уникальный короткий псевдоним вида REDMIN~1.
unsafe fn make_lfn_alias(
    dir_cluster: u16,
    name: &[u8],
    len: usize,
    output: &mut [u8; 11],
) -> Result<(), u32> {
    if len == 0 || len > LFN_MAX_BYTES {
        return Err(10);
    }

    for i in 0..11 {
        output[i] = b' ';
    }

    // Находим последнюю точку — начало расширения.
    let mut dot = len;

    for i in 0..len {
        if name[i] == b'.' {
            dot = i;
        }
    }

    let base_end = dot;

    if base_end == 0 {
        return Err(10);
    }

    // Формируем очищенную основу короткого имени.
    let mut base = [0u8; 128];
    let mut base_len = 0usize;

    for i in 0..base_end {
        let mut c = name[i];

        if c.is_ascii_lowercase() {
            c = c.to_ascii_uppercase();
        }

        if c.is_ascii_alphanumeric() || c == b'_' || c == b'-' {
            base[base_len] = c;
            base_len += 1;
        }
    }

    if base_len == 0 {
        base[0] = b'F';
        base[1] = b'I';
        base[2] = b'L';
        base[3] = b'E';
        base_len = 4;
    }

    // Короткое расширение — максимум три допустимых символа.
    let mut ext = [b' '; 3];
    let mut ext_len = 0usize;

    if dot < len {
        for i in (dot + 1)..len {
            let mut c = name[i];

            if c.is_ascii_lowercase() {
                c = c.to_ascii_uppercase();
            }

            if c.is_ascii_alphanumeric() || c == b'_' || c == b'-' {
                if ext_len < 3 {
                    ext[ext_len] = c;
                    ext_len += 1;
                }
            }
        }
    }

    // Перебираем номера, пока не найдём свободный псевдоним.
    for number in 1u32..100000 {
        let mut digits = [0u8; 5];
        let mut digit_count = 0usize;
        let mut value = number;

        while value > 0 {
            digits[digit_count] = b'0' + (value % 10) as u8;
            digit_count += 1;
            value /= 10;
        }

        let prefix_len = 7usize.saturating_sub(digit_count);

        for i in 0..11 {
            output[i] = b' ';
        }

        let copy_len = base_len.min(prefix_len);

        for i in 0..copy_len {
            output[i] = base[i];
        }

        output[copy_len] = b'~';

        for i in 0..digit_count {
            output[copy_len + 1 + i] =
                digits[digit_count - 1 - i];
        }

        for i in 0..ext_len {
            output[8 + i] = ext[i];
        }

        if find_dir_entry(dir_cluster, output).is_none() {
            return Ok(());
        }
    }

    Err(11)
}

// Создаёт одну LFN-запись.
// sequence: номер части, начиная с 1.
// total: общее количество частей.
fn make_lfn_entry(
    name: &[u8],
    len: usize,
    sequence: u8,
    total: u8,
    checksum: u8,
    output: &mut [u8; 32],
) -> Result<(), u32> {
    if sequence == 0 || sequence > total || len > LFN_MAX_BYTES {
        return Err(12);
    }

    for i in 0..32 {
        output[i] = 0xFF;
    }

    output[0] = sequence
        | if sequence == total { 0x40 } else { 0 };

    output[11] = LFN_ENTRY_ATTR;
    output[12] = 0;
    output[13] = checksum;
    output[26] = 0;
    output[27] = 0;

    let mut chars = [0xFFFFu16; 13];
    let start = (sequence as usize - 1) * 13;

    for i in 0..13 {
        let position = start + i;

        if position < len {
            chars[i] = name[position] as u16;
        } else if position == len {
            chars[i] = 0;
        }
    }

    let offsets = [
        1usize, 3, 5, 7, 9,
        14, 16, 18, 20, 22, 24,
        28, 30,
    ];

    for i in 0..13 {
        output[offsets[i]] = chars[i] as u8;
        output[offsets[i] + 1] = (chars[i] >> 8) as u8;
    }

    Ok(())
}


// ============================================================
// VFAT LONG FILE NAME - READING
// ============================================================

fn lfn_store_entry(
    entry: &[u8; 32],
    chars: &mut [u16; 130],
    expected_total: &mut u8,
    expected_sequence: &mut u8,
    checksum: &mut u8,
) -> bool {
    let sequence = entry[0] & 0x1F;

    if entry[0] & 0x40 != 0 {
        if sequence == 0 || sequence > 10 {
            return false;
        }

        for c in chars.iter_mut() {
            *c = 0xFFFF;
        }

        *expected_total = sequence;
        *expected_sequence = sequence;
        *checksum = entry[13];
    }

    if sequence == 0
        || sequence != *expected_sequence
        || entry[11] != LFN_ENTRY_ATTR
        || entry[12] != 0
        || entry[13] != *checksum
        || entry[26] != 0
        || entry[27] != 0
    {
        *expected_total = 0;
        *expected_sequence = 0;
        return false;
    }

    let offsets = [
        1usize, 3, 5, 7, 9,
        14, 16, 18, 20, 22, 24,
        28, 30,
    ];

    let start = (sequence as usize - 1) * 13;

    for i in 0..13 {
        chars[start + i] =
            u16::from_le_bytes([entry[offsets[i]], entry[offsets[i] + 1]]);
    }

    *expected_sequence -= 1;
    true
}

fn lfn_finish(
    short_entry: &[u8; 32],
    chars: &[u16; 130],
    expected_total: u8,
    expected_sequence: u8,
    checksum: u8,
    output: &mut [u8; 128],
) -> Option<usize> {
    if expected_total == 0 || expected_sequence != 0 {
        return None;
    }

    let mut short_name = [0u8; 11];

    for i in 0..11 {
        short_name[i] = short_entry[i];
    }

    if lfn_checksum(&short_name) != checksum {
        return None;
    }

    let mut len = 0usize;

    for &character in chars.iter() {
        if character == 0 {
            break;
        }

        if character == 0xFFFF {
            continue;
        }

        // Пока выводим только ASCII.
        if character < 0x20 || character > 0x7E {
            return None;
        }

        if len >= LFN_MAX_BYTES {
            return None;
        }

        output[len] = character as u8;
        len += 1;
    }

    if len == 0 {
        return None;
    }

    output[len] = 0;
    Some(len)
}

unsafe fn read_partition_sector(
    lba: u32,
    buffer: *mut u8,
) -> Result<(), u32> {
    read_sector(PARTITION_LBA + lba, buffer)
}

// ============================================================
// FIND ROOT DIRECTORY ENTRY
// ============================================================

unsafe fn find_root_entry(name: &[u8; 11]) -> Option<usize> {
    let root = ptr::addr_of!(ROOT.0) as *const u8;

    for index in 0..ROOT_ENTRIES as usize {
        let offset = index * ROOT_ENTRY_SIZE;
        let entry = root.add(offset);

        let first = ptr::read(entry);

        if first == 0 {
            break;
        }

        if first == 0xE5 {
            continue;
        }

        let attr = ptr::read(entry.add(11));

        if attr == 0x0F || attr & 0x08 != 0 {
            continue;
        }

        if filename_matches(entry, name) {
            return Some(offset);
        }
    }

    None
}

// ============================================================
// FIND FREE ROOT ENTRY
// ============================================================

unsafe fn find_free_root_entry() -> Option<usize> {
    let root = ptr::addr_of!(ROOT.0) as *const u8;

    for index in 0..ROOT_ENTRIES as usize {
        let offset = index * ROOT_ENTRY_SIZE;
        let first = ptr::read(root.add(offset));

        if first == 0 || first == 0xE5 {
            return Some(offset);
        }
    }

    None
}

// ============================================================
// FIND FREE CLUSTER
// ============================================================

unsafe fn find_free_cluster() -> Option<u16> {
    let mut cluster = 2u32;

    while cluster <= CLUSTER_COUNT + 1 {
        if fat_get(cluster as u16) == 0 {
            return Some(cluster as u16);
        }

        cluster += 1;
    }

    None
}


#[derive(Clone, Copy)]
struct DirLocation {
    lba: u32,
    offset: usize,
    root_offset: usize,
}

// Читает запись каталога по порядковому номеру.
unsafe fn dir_entry_at(
    dir_cluster: u16,
    mut index: u32,
) -> Option<([u8; 32], DirLocation)> {
    let mut result = [0u8; 32];

    // Корневой каталог.
    if dir_cluster == 0 {
        if index >= ROOT_ENTRIES {
            return None;
        }

        let offset = index as usize * ROOT_ENTRY_SIZE;
        let root = ptr::addr_of!(ROOT.0) as *const u8;

        for i in 0..32 {
            result[i] = ptr::read(root.add(offset + i));
        }

        return Some((
            result,
            DirLocation {
                lba: 0,
                offset: 0,
                root_offset: offset,
            },
        ));
    }

    // Вложенный каталог.
    let entries_per_cluster = SECTORS_PER_CLUSTER * 16;
    let mut cluster = dir_cluster;
    let mut steps = 0u32;

    loop {
        if !valid_cluster(cluster) {
            return None;
        }

        if index < entries_per_cluster {
            let sector_index = index / 16;
            let entry_index = index % 16;

            if read_sector(
                cluster_lba(cluster) + sector_index,
                ptr::addr_of_mut!(SECTOR.0) as *mut u8,
            ).is_err() {
                return None;
            }

            let offset = (entry_index * 32) as usize;
            let sector = ptr::addr_of!(SECTOR.0) as *const u8;

            for i in 0..32 {
                result[i] = ptr::read(sector.add(offset + i));
            }

            return Some((
                result,
                DirLocation {
                    lba: cluster_lba(cluster) + sector_index,
                    offset,
                    root_offset: usize::MAX,
                },
            ));
        }

        index -= entries_per_cluster;

        let next = fat_get(cluster);

        if next >= FAT_EOC_MIN || next == FAT_BAD {
            return None;
        }

        if !valid_cluster(next) {
            return None;
        }

        cluster = next;
        steps += 1;

        if steps > CLUSTER_COUNT {
            return None;
        }
    }
}

// Ищет запись и возвращает её содержимое вместе с расположением.
unsafe fn find_dir_entry_record(
    dir_cluster: u16,
    name: &[u8; 11],
) -> Option<([u8; 32], DirLocation)> {
    let limit = if dir_cluster == 0 {
        ROOT_ENTRIES
    } else {
        CLUSTER_COUNT * SECTORS_PER_CLUSTER * 16
    };

    for index in 0..limit {
        let (entry, location) =
            match dir_entry_at(dir_cluster, index) {
                Some(value) => value,
                None => break,
            };

        if entry[0] == 0 {
            break;
        }

        if entry[0] == 0xE5 {
            continue;
        }

        let attr = entry[11];

        if attr == 0x0F || attr & 0x08 != 0 {
            continue;
        }

        if filename_matches(entry.as_ptr(), name) {
            return Some((entry, location));
        }
    }

    None
}

// Результат поиска по длинному имени или короткому псевдониму 8.3.
#[derive(Clone, Copy)]
struct FoundDirEntry {
    entry: [u8; 32],
    location: DirLocation,
    lfn_locations: [DirLocation; 10],
    lfn_count: usize,
}

fn ascii_name_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() { return false; }
    for i in 0..a.len() {
        if a[i].to_ascii_lowercase() != b[i].to_ascii_lowercase() {
            return false;
        }
    }
    true
}

// Ищет компонент пути. Сначала сравнивает отображаемое LFN,
// затем допускает ввод короткого псевдонима 8.3.
unsafe fn find_dir_entry_lfn(
    dir_cluster: u16,
    input: *const u8,
) -> Option<FoundDirEntry> {
    let mut requested = [0u8; 128];
    let requested_len = read_lfn_name(input, &mut requested).ok()?;
    let mut short_requested = [b' '; 11];
    let has_short = make_filename(input, &mut short_requested).is_ok();

    let empty = DirLocation { lba: 0, offset: 0, root_offset: usize::MAX };
    let mut lfn_locations = [empty; 10];
    let mut lfn_count = 0usize;
    let mut chars = [0xFFFFu16; 130];
    let mut total = 0u8;
    let mut sequence = 0u8;
    let mut checksum = 0u8;
    let limit = if dir_cluster == 0 { ROOT_ENTRIES } else {
        CLUSTER_COUNT * SECTORS_PER_CLUSTER * 16
    };

    for index in 0..limit {
        let (entry, location) = dir_entry_at(dir_cluster, index)?;
        if entry[0] == 0 { break; }
        if entry[0] == 0xE5 {
            lfn_count = 0; total = 0; sequence = 0;
            continue;
        }
        if entry[11] == LFN_ENTRY_ATTR {
            if lfn_count < 10 {
                lfn_locations[lfn_count] = location;
                lfn_count += 1;
            } else {
                lfn_count = 0;
            }
            let _ = lfn_store_entry(&entry, &mut chars, &mut total, &mut sequence, &mut checksum);
            continue;
        }
        if entry[11] & 0x08 != 0 {
            lfn_count = 0; total = 0; sequence = 0;
            continue;
        }

        let mut displayed = [0u8; 128];
        let displayed_len = lfn_finish(&entry, &chars, total, sequence, checksum, &mut displayed);
        let long_match = match displayed_len {
            Some(len) => ascii_name_eq(&displayed[..len], &requested[..requested_len]),
            None => false,
        };
        let short_match = has_short && filename_matches(entry.as_ptr(), &short_requested);

        if long_match || short_match {
            return Some(FoundDirEntry {
                entry, location,
                lfn_locations,
                lfn_count: if long_match { lfn_count } else { 0 },
            });
        }
        lfn_count = 0; total = 0; sequence = 0;
    }
    None
}

// Помечает LFN-записи, связанные с найденной короткой записью.
unsafe fn delete_lfn_records(found: &FoundDirEntry) -> Result<(), u32> {
    for i in 0..found.lfn_count {
        let location = found.lfn_locations[i];
        let mut record = [0u8; 32];
        if location.root_offset != usize::MAX {
            let root = ptr::addr_of!(ROOT.0) as *const u8;
            for j in 0..32 { record[j] = ptr::read(root.add(location.root_offset + j)); }
        } else {
            read_sector(location.lba, ptr::addr_of_mut!(SECTOR.0) as *mut u8)?;
            let sector = ptr::addr_of!(SECTOR.0) as *const u8;
            for j in 0..32 { record[j] = ptr::read(sector.add(location.offset + j)); }
        }
        record[0] = 0xE5;
        write_dir_entry(location, &record)?;
    }
    Ok(())
}

// Ищет запись по имени в указанном каталоге.
unsafe fn find_dir_entry(
    dir_cluster: u16,
    name: &[u8; 11],
) -> Option<DirLocation> {
    let limit = if dir_cluster == 0 {
        ROOT_ENTRIES
    } else {
        CLUSTER_COUNT * SECTORS_PER_CLUSTER * 16
    };

    for index in 0..limit {
        let (entry, location) =
            match dir_entry_at(dir_cluster, index) {
                Some(value) => value,
                None => break,
            };

        let first = entry[0];

        if first == 0 {
            break;
        }

        if first == 0xE5 {
            continue;
        }

        let attr = entry[11];

        if attr == 0x0F || attr & 0x08 != 0 {
            continue;
        }

        if filename_matches(entry.as_ptr(), name) {
            return Some(location);
        }
    }

    None
}

// Ищет свободную запись.
unsafe fn find_free_dir_entry(
    dir_cluster: u16,
) -> Option<DirLocation> {
    let limit = if dir_cluster == 0 {
        ROOT_ENTRIES
    } else {
        CLUSTER_COUNT * SECTORS_PER_CLUSTER * 16
    };

    for index in 0..limit {
        let (entry, location) =
            match dir_entry_at(dir_cluster, index) {
                Some(value) => value,
                None => break,
            };

        if entry[0] == 0 || entry[0] == 0xE5 {
            return Some(location);
        }
    }

    None
}

#[no_mangle]
pub unsafe extern "C" fn rust_fat12_mkdir(
    filename: *const u8,
) -> u32 {
    if !MOUNTED {
        return 1;
    }

    // Читаем длинное имя.
    let mut long_name = [0u8; 128];

    let name_len = match read_lfn_name(filename, &mut long_name) {
        Ok(value) => value,
        Err(_) => {
            print(b"Invalid directory name\n");
            return 2;
        }
    };

    let parent = CURRENT_DIR_CLUSTER;

    if find_dir_entry_lfn(parent, filename).is_some() {
        print(b"Name already exists\n");
        return 3;
    }

    // Генерируем короткий псевдоним 8.3.
    let mut short_name = [b' '; 11];

    if make_lfn_alias(
        parent,
        &long_name,
        name_len,
        &mut short_name,
    ).is_err() {
        print(b"Cannot create short filename\n");
        return 3;
    }

    // Количество LFN-записей.
    let lfn_count = (name_len + 12) / 13;

    // LFN-записи + короткая запись.
    let required = lfn_count + 1;

    let locations = match find_free_dir_run(
		parent,
		required,
	) {
        Some(value) => value,
        None => {
            print(b"Directory full\n");
            return 4;
        }
    };

    // Выделяем кластер для нового каталога.
    let cluster = match find_free_cluster() {
        Some(value) => value,
        None => {
            print(b"Disk full\n");
            return 5;
        }
    };

    if clear_directory_cluster(cluster).is_err() {
        return 6;
    }

    // Создаём ".".
    let mut dot = [0u8; 32];

    for i in 0..11 {
        dot[i] = b' ';
    }

    dot[0] = b'.';
    dot[11] = 0x10;

    ptr::write_unaligned(
        dot.as_mut_ptr().add(26) as *mut u16,
        cluster,
    );

    // Создаём "..".
    let mut dotdot = [0u8; 32];

    for i in 0..11 {
        dotdot[i] = b' ';
    }

    dotdot[0] = b'.';
    dotdot[1] = b'.';
    dotdot[11] = 0x10;

    ptr::write_unaligned(
        dotdot.as_mut_ptr().add(26) as *mut u16,
        parent,
    );

    // Записываем "." и "..".
    let sector = ptr::addr_of_mut!(SECTOR.0) as *mut u8;

    for i in 0..SECTOR_SIZE {
        ptr::write(sector.add(i), 0);
    }

    for i in 0..32 {
        ptr::write(sector.add(i), dot[i]);
        ptr::write(sector.add(32 + i), dotdot[i]);
    }

    if write_sector(cluster_lba(cluster), sector).is_err() {
        return 7;
    }

    // Резервируем кластер.
    fat_set(cluster, FAT_EOC);

    if save_fat().is_err() {
        return 8;
    }

    // Контрольная сумма короткого имени.
    let checksum = lfn_checksum(&short_name);

    // LFN-записи располагаются в обратном порядке:
    // N|0x40, N-1, ..., 2, 1.
    for i in 0..lfn_count {
        let sequence = (lfn_count - i) as u8;

        let mut lfn_entry = [0u8; 32];

        if make_lfn_entry(
            &long_name,
            name_len,
            sequence,
            lfn_count as u8,
            checksum,
            &mut lfn_entry,
        ).is_err() {
            return 9;
        }

        if write_dir_entry(locations[i], &lfn_entry).is_err() {
            return 10;
        }
    }

    // Создаём короткую запись каталога.
    let mut entry = [0u8; 32];

    for i in 0..11 {
        entry[i] = short_name[i];
    }

    entry[11] = 0x10;

    ptr::write_unaligned(
        entry.as_mut_ptr().add(26) as *mut u16,
        cluster,
    );

    if write_dir_entry(
        locations[lfn_count],
        &entry,
    ).is_err() {
        return 11;
    }

    print(b"Directory created\n");
    0
}

unsafe fn find_free_dir_run(
    dir_cluster: u16,
    required: usize,
) -> Option<[DirLocation; 11]> {
    if required == 0 || required > 11 {
        return None;
    }

    let empty = DirLocation {
        lba: 0,
        offset: 0,
        root_offset: usize::MAX,
    };

    let mut locations = [empty; 11];
    let mut count = 0usize;

    let limit = if dir_cluster == 0 {
        ROOT_ENTRIES
    } else {
        CLUSTER_COUNT * SECTORS_PER_CLUSTER * 16
    };

    let mut end_seen = false;

    for index in 0..limit {
        let (entry, location) =
            match dir_entry_at(dir_cluster, index) {
                Some(value) => value,
                None => break,
            };

        let first = entry[0];

        if first == 0 {
            end_seen = true;
        }

        if end_seen || first == 0xE5 {
            locations[count] = location;
            count += 1;

            if count == required {
                return Some(locations);
            }
        } else {
            count = 0;
        }
    }

    None
}

// Записывает запись каталога.
unsafe fn write_dir_entry(
    location: DirLocation,
    entry: &[u8; 32],
) -> Result<(), u32> {
    if location.root_offset != usize::MAX {
        let root = ptr::addr_of_mut!(ROOT.0) as *mut u8;

        for i in 0..32 {
            ptr::write(
                root.add(location.root_offset + i),
                entry[i],
            );
        }

        return save_root();
    }

    let sector = ptr::addr_of_mut!(SECTOR.0) as *mut u8;

    read_sector(location.lba, sector)?;

    for i in 0..32 {
        ptr::write(
            sector.add(location.offset + i),
            entry[i],
        );
    }

    write_sector(location.lba, sector)?;
    flush_disk()
}

// Создаёт нулевой кластер каталога.
unsafe fn clear_directory_cluster(
    cluster: u16,
) -> Result<(), u32> {
    let sector = ptr::addr_of_mut!(SECTOR.0) as *mut u8;

    for i in 0..SECTOR_SIZE {
        ptr::write(sector.add(i), 0);
    }

    for sector_index in 0..SECTORS_PER_CLUSTER {
        write_sector(
            cluster_lba(cluster) + sector_index,
            sector,
        )?;
    }

    Ok(())
}

// ============================================================
// CHANGE DIRECTORY
// ============================================================

#[no_mangle]
pub unsafe extern "C" fn rust_fat12_cd(path: *const u8) -> u32 {
    if !MOUNTED || path.is_null() { return 1; }

    let mut position = 0usize;
    let mut cluster = CURRENT_DIR_CLUSTER;
    let mut depth = CURRENT_DIR_DEPTH;
    let absolute = ptr::read(path) == b'/' || ptr::read(path) == b'\\';
    if absolute { cluster = 0; depth = 0; }

    loop {
        // Пропускаем повторяющиеся разделители.
        while ptr::read(path.add(position)) == b'/' || ptr::read(path.add(position)) == b'\\' {
            position += 1;
        }
        let mut component = [0u8; 128];
        let mut len = 0usize;
        while len < 127 {
            let c = ptr::read(path.add(position));
            if c == 0 || c == b'/' || c == b'\\' { break; }
            component[len] = c;
            len += 1;
            position += 1;
        }
        if len == 127 {
            let c = ptr::read(path.add(position));
            if c != 0 && c != b'/' && c != b'\\' { return 2; }
        }
        if len == 0 {
            if ptr::read(path.add(position)) == 0 { break; }
            continue;
        }
        let next = ptr::read(path.add(position));
        component[len] = 0;

        if len == 1 && component[0] == b'.' {
            // Текущий каталог.
        } else if len == 2 && component[0] == b'.' && component[1] == b'.' {
            if cluster != 0 {
                let (parent_entry, _) = match dir_entry_at(cluster, 1) { Some(v) => v, None => return 3 };
                let parent = ptr::read_unaligned(parent_entry.as_ptr().add(26) as *const u16);
                if parent != 0 && !valid_cluster(parent) { return 3; }
                cluster = parent;
                if depth > 0 { depth -= 1; }
            }
        } else {
            let found = match find_dir_entry_lfn(cluster, component.as_ptr()) {
                Some(v) => v, None => { print(b"Directory not found\n"); return 4; }
            };
            if found.entry[11] & 0x10 == 0 { print(b"Not a directory\n"); return 5; }
            let child = ptr::read_unaligned(found.entry.as_ptr().add(26) as *const u16);
            if !valid_cluster(child) { return 6; }
            if depth >= 16 { print(b"Directory depth limit\n"); return 7; }
            for i in 0..128 { CURRENT_DIR_NAMES[depth][i] = component[i]; }
            depth += 1;
            cluster = child;
        }

        if next == 0 { break; }
    }

    CURRENT_DIR_CLUSTER = cluster;
    CURRENT_DIR_DEPTH = depth;
    0
}

// ============================================================
// GO TO PARENT DIRECTORY
// ============================================================

#[no_mangle]
pub unsafe extern "C" fn rust_fat12_cd_parent() -> u32 {
    if !MOUNTED {
        return 1;
    }

    if CURRENT_DIR_CLUSTER == 0 {
        return 0;
    }

    // ".." — вторая запись каталога.
    let (entry, _) = match dir_entry_at(CURRENT_DIR_CLUSTER, 1) {
        Some(value) => value,
        None => return 2,
    };

    let parent =
        ptr::read_unaligned(entry.as_ptr().add(26) as *const u16);

    if parent != 0 && !valid_cluster(parent) {
        return 3;
    }
	if CURRENT_DIR_DEPTH > 0 {
		CURRENT_DIR_DEPTH -= 1;
		CURRENT_DIR_NAMES[CURRENT_DIR_DEPTH] = [0; 128];
	}
    CURRENT_DIR_CLUSTER = parent;
    0
}

#[no_mangle]
pub unsafe extern "C" fn rust_fat12_print_path() {
    put_byte(b'\\');
    for depth in 0..CURRENT_DIR_DEPTH {
        if depth > 0 { put_byte(b'\\'); }
        let name = &CURRENT_DIR_NAMES[depth];
        for i in 0..128 {
            if name[i] == 0 { break; }
            put_byte(name[i]);
        }
    }
}

// ============================================================
// RELEASE OLD FILE CHAIN
// ============================================================

unsafe fn free_chain(mut cluster: u16) -> Result<(), u32> {
    let mut steps = 0u32;

    while valid_cluster(cluster) {
        let next = fat_get(cluster);

        fat_set(cluster, 0);

        steps += 1;

        if steps > CLUSTER_COUNT {
            return Err(20);
        }

        if next >= FAT_EOC_MIN {
            break;
        }

        if next == FAT_BAD || !valid_cluster(next) {
            return Err(21);
        }

        cluster = next;
    }

    Ok(())
}

// ============================================================
// LOAD A SECTOR OF A FILE
// ============================================================

unsafe fn read_file_sector(
    cluster: u16,
    sector_index: u32,
) -> Result<(), u32> {
    if !valid_cluster(cluster) {
        return Err(30);
    }

    if sector_index >= SECTORS_PER_CLUSTER {
        return Err(30);
    }

    read_sector(
        cluster_lba(cluster) + sector_index,
        ptr::addr_of_mut!(SECTOR.0) as *mut u8,
    )
}
// ============================================================
// MOUNT ERROR DIAGNOSTICS
// ============================================================

unsafe fn mount_error(code: u32) -> u32 {
    print(b"FAT12 mount error: ");
    print_u32(code);
    put_byte(b'\n');
    code
}

// ============================================================
// MOUNT FAT12
// ============================================================

#[no_mangle]
pub unsafe extern "C" fn rust_fat12_mount() -> u32 {
    MOUNTED = false;

    let boot = ptr::addr_of_mut!(BOOT.0) as *mut u8;

    if read_sector(0, boot).is_err() {
        return mount_error(1);
    }

    let bytes_per_sector =
        ptr::read_unaligned(boot.add(11) as *const u16) as u32;

    SECTORS_PER_CLUSTER = ptr::read(boot.add(13)) as u32;
    RESERVED_SECTORS =
        ptr::read_unaligned(boot.add(14) as *const u16) as u32;

    FAT_COUNT = ptr::read(boot.add(16)) as u32;

    ROOT_ENTRIES =
        ptr::read_unaligned(boot.add(17) as *const u16) as u32;

    let total16 =
        ptr::read_unaligned(boot.add(19) as *const u16) as u32;

    let total32 =
        ptr::read_unaligned(boot.add(32) as *const u32);

    TOTAL_SECTORS = if total16 != 0 {
        total16
    } else {
        total32
    };

    SECTORS_PER_FAT =
        ptr::read_unaligned(boot.add(22) as *const u16) as u32;

    if ptr::read(boot.add(510)) != 0x55
        || ptr::read(boot.add(511)) != 0xAA
        || bytes_per_sector != 512
        || SECTORS_PER_CLUSTER == 0
        || !SECTORS_PER_CLUSTER.is_power_of_two()
        || RESERVED_SECTORS == 0
        || FAT_COUNT != 2
        || ROOT_ENTRIES == 0
        || ROOT_ENTRIES as usize > MAX_ROOT_ENTRIES
        || TOTAL_SECTORS == 0
        || SECTORS_PER_FAT == 0
        || SECTORS_PER_FAT as usize > MAX_FAT_SECTORS
    {
        return mount_error(2);
    }

    ROOT_SECTORS =
        (ROOT_ENTRIES * ROOT_ENTRY_SIZE as u32 + 511) / 512;

    if ROOT_SECTORS as usize > MAX_ROOT_SECTORS {
        return mount_error(3);
    }

    FAT1_LBA = RESERVED_SECTORS;

    ROOT_LBA = RESERVED_SECTORS
        + FAT_COUNT * SECTORS_PER_FAT;

    DATA_LBA = ROOT_LBA + ROOT_SECTORS;

    if DATA_LBA >= TOTAL_SECTORS {
        return mount_error(4);
    }

    CLUSTER_COUNT =
        (TOTAL_SECTORS - DATA_LBA) / SECTORS_PER_CLUSTER;

    // FAT12 supports fewer than 4085 data clusters.
    if CLUSTER_COUNT == 0 || CLUSTER_COUNT >= 4085 {
        return mount_error(5);
    }

    // Read FAT1.
    let fat_ptr = ptr::addr_of_mut!(FAT.0) as *mut u8;

    for sector in 0..SECTORS_PER_FAT {
        if read_sector(
            FAT1_LBA + sector,
            fat_ptr.add(sector as usize * SECTOR_SIZE),
        )
        .is_err()
        {
            return mount_error(6);
        }
    }

    // Read root directory.
    let root_ptr = ptr::addr_of_mut!(ROOT.0) as *mut u8;

    for sector in 0..ROOT_SECTORS {
        if read_sector(
            ROOT_LBA + sector,
            root_ptr.add(sector as usize * SECTOR_SIZE),
        )
        .is_err()
        {
            return mount_error(7);
        }
    }

	print(b"Media: ");
	print_u32(ptr::read(boot.add(21) as *const u8) as u32);

	print(b" FAT0: ");
	print_u32(fat_get(0) as u32);

	print(b" FAT1: ");
	print_u32(fat_get(1) as u32);

	put_byte(b'\n');

    if fat_get(0) != 0x0FF0
		|| fat_get(1) < 0x0FF8
	{
		return mount_error(8);
	}

	CURRENT_DIR_CLUSTER = 0;
	CURRENT_DIR_DEPTH = 0;

	for i in 0..16 {
		CURRENT_DIR_NAMES[i] = [0; 128];
	}

	MOUNTED = true;

    0
}

// ============================================================
// LIST ROOT DIRECTORY
// ============================================================


#[no_mangle]
pub unsafe extern "C" fn rust_fat12_ls() -> u32 {
    if !MOUNTED {
        print(b"FAT12: not mounted\n");
        return 1;
    }

    print(b"Directory:\n");

    let limit = if CURRENT_DIR_CLUSTER == 0 {
        ROOT_ENTRIES
    } else {
        CLUSTER_COUNT * SECTORS_PER_CLUSTER * 16
    };

    let mut count = 0u32;

    let mut lfn_chars = [0xFFFFu16; 130];
    let mut lfn_total = 0u8;
    let mut lfn_sequence = 0u8;
    let mut lfn_sum = 0u8;

    for index in 0..limit {
        let (entry, _) = match dir_entry_at(
            CURRENT_DIR_CLUSTER,
            index,
        ) {
            Some(value) => value,
            None => break,
        };

        if entry[0] == 0 {
            break;
        }

        if entry[0] == 0xE5 {
            lfn_total = 0;
            lfn_sequence = 0;
            continue;
        }

        let attr = entry[11];

        if attr == LFN_ENTRY_ATTR {
            lfn_store_entry(
                &entry,
                &mut lfn_chars,
                &mut lfn_total,
                &mut lfn_sequence,
                &mut lfn_sum,
            );

            continue;
        }

        if attr & 0x08 != 0 {
            lfn_total = 0;
            lfn_sequence = 0;
            continue;
        }

        // Не показываем "." и "..".
        if entry[0] == b'.' {
            lfn_total = 0;
            lfn_sequence = 0;
            continue;
        }

        let mut long_name = [0u8; 128];

        let long_len = lfn_finish(
            &entry,
            &lfn_chars,
            lfn_total,
            lfn_sequence,
            lfn_sum,
            &mut long_name,
        );

        lfn_total = 0;
        lfn_sequence = 0;

        match long_len {
            Some(len) => print(&long_name[..len]),
            None => print_filename(entry.as_ptr()),
        }

        if attr & 0x10 != 0 {
            print(b" <DIR>");
        } else {
            let size = ptr::read_unaligned(
                entry.as_ptr().add(28) as *const u32
            );

            print(b"  ");
            print_u32(size);
            print(b" bytes");
        }

        put_byte(b'\n');
        count += 1;
    }

    print(b"Files: ");
    print_u32(count);
    put_byte(b'\n');

    0
}


// ============================================================
// CAT FILE
// ============================================================


#[no_mangle]
pub unsafe extern "C" fn rust_fat12_cat(
    filename: *const u8,
) -> u32 {
    if !MOUNTED {
        print(b"FAT12: not mounted\n");
        return 1;
    }

    let found = match find_dir_entry_lfn(CURRENT_DIR_CLUSTER, filename) {
        Some(value) => value,
        None => { print(b"File not found\n"); return 3; }
    };
    let entry = found.entry;

    if entry[11] & 0x10 != 0 {
        print(b"Is a directory\n");
        return 4;
    }

    let mut cluster =
        ptr::read_unaligned(entry.as_ptr().add(26) as *const u16);

    let file_size =
        ptr::read_unaligned(entry.as_ptr().add(28) as *const u32);

    let mut remaining = file_size;
    let mut steps = 0u32;

    while remaining > 0 {
        if !valid_cluster(cluster) {
            print(b"\nInvalid cluster\n");
            return 5;
        }

        for sector_index in 0..SECTORS_PER_CLUSTER {
            if remaining == 0 {
                break;
            }

            if read_file_sector(cluster, sector_index).is_err() {
                print(b"\nDisk read error\n");
                return 6;
            }

            let amount = remaining.min(SECTOR_SIZE as u32) as usize;
            let data = ptr::addr_of!(SECTOR.0) as *const u8;

            for i in 0..amount {
                put_byte(ptr::read(data.add(i)));
            }

            remaining -= amount as u32;
        }

        if remaining == 0 {
            break;
        }

        let next = fat_get(cluster);

        if next >= FAT_EOC_MIN || next == FAT_BAD
            || !valid_cluster(next)
        {
            print(b"\nInvalid file chain\n");
            return 7;
        }

        cluster = next;
        steps += 1;

        if steps > CLUSTER_COUNT {
            return 8;
        }
    }

    put_byte(b'\n');
    0
}


// ============================================================
// DELETE FILE FROM CURRENT DIRECTORY
// ============================================================

#[no_mangle]
pub unsafe extern "C" fn rust_fat12_delete_file(
    filename: *const u8,
) -> u32 {
    if !MOUNTED {
        return 1;
    }

    let found = match find_dir_entry_lfn(CURRENT_DIR_CLUSTER, filename) {
        Some(value) => value,
        None => return 3,
    };
    let mut entry = found.entry;
    let location = found.location;

    // Не разрешаем удалять каталоги.
    if entry[11] & 0x10 != 0 {
        return 4;
    }

    let cluster =
        ptr::read_unaligned(entry.as_ptr().add(26) as *const u16);

    // Проверяем цепочку до изменения записи каталога.
    if cluster != 0 && !valid_cluster(cluster) {
        return 5;
    }

    // Помечаем запись файла как удалённую.
    entry[0] = 0xE5;

    if write_dir_entry(location, &entry).is_err() {
        return 6;
    }
    if delete_lfn_records(&found).is_err() { return 6; }

    // Освобождаем занятые файлом кластеры.
    if cluster != 0 {
        if free_chain(cluster).is_err() {
            return 7;
        }

        if save_fat().is_err() {
            return 8;
        }
    }

    0
}


const MAX_RMDIR_DEPTH: u32 = 16;

// Рекурсивно удаляет содержимое каталога.
unsafe fn remove_directory_contents(
    dir_cluster: u16,
    depth: u32,
) -> Result<(), u32> {
    if depth >= MAX_RMDIR_DEPTH {
        return Err(20);
    }

    if !valid_cluster(dir_cluster) {
        return Err(21);
    }

    let limit = CLUSTER_COUNT * SECTORS_PER_CLUSTER * 16;

    for index in 0..limit {
        let (mut child, location) =
            match dir_entry_at(dir_cluster, index) {
                Some(value) => value,
                None => break,
            };

        // Конец записей каталога.
        if child[0] == 0 {
            break;
        }

        // Удалённая запись.
        if child[0] == 0xE5 {
            continue;
        }

        let attr = child[11];

        // Пропускаем LFN и метки тома.
        if attr == 0x0F || attr & 0x08 != 0 {
            continue;
        }

        // Пропускаем "." и "..".
        if child[0] == b'.' {
            continue;
        }

        let cluster = ptr::read_unaligned(
            child.as_ptr().add(26) as *const u16
        );

        if attr & 0x10 != 0 {
            // Вложенный каталог.
            if !valid_cluster(cluster) {
                return Err(22);
            }

            // Сначала удаляем его содержимое.
            remove_directory_contents(cluster, depth + 1)?;

            // Помечаем запись каталога удалённой.
            child[0] = 0xE5;

            write_dir_entry(location, &child)?;

            // Освобождаем цепочку самого каталога.
            free_chain(cluster)?;
        } else {
            // Обычный файл.
            if cluster != 0 {
                if !valid_cluster(cluster) {
                    return Err(23);
                }
            }

            // Помечаем запись файла удалённой.
            child[0] = 0xE5;

            write_dir_entry(location, &child)?;

            // Освобождаем цепочку файла.
            if cluster != 0 {
                free_chain(cluster)?;
            }
        }
    }

    Ok(())
}

#[no_mangle]
pub unsafe extern "C" fn rust_fat12_remove_dir(
    dirname: *const u8,
) -> u32 {
    if !MOUNTED {
        return 1;
    }

    let found = match find_dir_entry_lfn(CURRENT_DIR_CLUSTER, dirname) {
        Some(value) => value,
        None => return 3,
    };
    let entry = found.entry;
    let location = found.location;

    // Проверяем, что это каталог.
    if entry[11] & 0x10 == 0 {
        return 4;
    }

    let cluster = ptr::read_unaligned(
        entry.as_ptr().add(26) as *const u16
    );

    if !valid_cluster(cluster) {
        return 5;
    }

    // Рекурсивно удаляем всё содержимое.
    if remove_directory_contents(cluster, 0).is_err() {
        return 8;
    }

    // Удаляем запись каталога из родительской директории.
    let mut deleted_entry = entry;
    deleted_entry[0] = 0xE5;

    if write_dir_entry(location, &deleted_entry).is_err() {
        return 7;
    }
    if delete_lfn_records(&found).is_err() { return 7; }

    // Освобождаем цепочку самого каталога.
    if free_chain(cluster).is_err() {
        return 8;
    }

    // Сохраняем изменения FAT.
    if save_fat().is_err() {
        return 9;
    }

    print(b"Directory deleted\n");

    0
}

// ============================================================
// LOAD FILE INTO EDITOR BUFFER
// ============================================================

#[no_mangle]
pub unsafe extern "C" fn rust_fat12_load_file(
    filename: *const u8,
) -> u32 {
    if !MOUNTED {
        return 1;
    }

    let found = match find_dir_entry_lfn(CURRENT_DIR_CLUSTER, filename) {
        Some(value) => value,
        None => return 3,
    };
    let entry = found.entry;

    let attr = entry[11];

    if attr & 0x10 != 0 {
        return 4;
    }

    let file_size =
        ptr::read_unaligned(entry.as_ptr().add(28) as *const u32);

    if file_size > 32768 {
        return 5;
    }

    let buffer =
        ptr::addr_of_mut!(editor_buffer) as *mut u8;

    let mut remaining = file_size;
    let mut written = 0usize;

    let mut cluster =
        ptr::read_unaligned(entry.as_ptr().add(26) as *const u16);

    let mut steps = 0u32;

    while remaining > 0 {
        if !valid_cluster(cluster) {
            return 6;
        }

        for sector_index in 0..SECTORS_PER_CLUSTER {
            if remaining == 0 {
                break;
            }

            if read_file_sector(cluster, sector_index).is_err() {
                return 7;
            }

            let amount =
                remaining.min(SECTOR_SIZE as u32) as usize;

            let data =
                ptr::addr_of!(SECTOR.0) as *const u8;

            for i in 0..amount {
                ptr::write(
                    buffer.add(written + i),
                    ptr::read(data.add(i)),
                );
            }

            written += amount;
            remaining -= amount as u32;
        }

        if remaining > 0 {
            let next = fat_get(cluster);

            if next >= FAT_EOC_MIN
                || next == FAT_BAD
                || !valid_cluster(next)
            {
                return 8;
            }

            cluster = next;
            steps += 1;

            if steps > CLUSTER_COUNT {
                return 9;
            }
        }
    }

    ptr::write(buffer.add(written), 0);

    ptr::write_volatile(
        ptr::addr_of_mut!(editor_length),
        file_size,
    );

    0
}

// ============================================================
// SAVE EDITOR BUFFER AS FAT12 FILE
// ============================================================

#[no_mangle]
pub unsafe extern "C" fn rust_fat12_save_file() -> u32 {
    if !MOUNTED { return 1; }

    let filename_ptr = ptr::addr_of!(editor_filename) as *const u8;
    let mut long_name = [0u8; 128];
    let name_len = match read_lfn_name(filename_ptr, &mut long_name) {
        Ok(value) => value,
        Err(_) => return 2,
    };

    let data_ptr = ptr::addr_of!(editor_buffer) as *const u8;
    let file_size = ptr::read_volatile(ptr::addr_of!(editor_length));
    if file_size > 32768 { return 3; }

    let empty = DirLocation { lba: 0, offset: 0, root_offset: usize::MAX };
    let mut locations = [empty; 11];
    let mut entry = [0u8; 32];
    let mut location = empty;
    let mut short_name = [b' '; 11];
    let mut is_new = false;

    if let Some(found) = find_dir_entry_lfn(CURRENT_DIR_CLUSTER, filename_ptr) {
        if found.entry[11] & 0x10 != 0 { return 5; }
        entry = found.entry;
        location = found.location;
        for i in 0..11 { short_name[i] = entry[i]; }
    } else {
        if make_lfn_alias(CURRENT_DIR_CLUSTER, &long_name, name_len, &mut short_name).is_err() {
            return 4;
        }
        let lfn_count = (name_len + 12) / 13;
        locations = match find_free_dir_run(CURRENT_DIR_CLUSTER, lfn_count + 1) {
            Some(value) => value,
            None => return 4,
        };
        location = locations[lfn_count];
        is_new = true;
    }

    let old_cluster = ptr::read_unaligned(entry.as_ptr().add(26) as *const u16);
    let cluster_size = SECTOR_SIZE as u32 * SECTORS_PER_CLUSTER;
    let clusters_needed = (file_size + cluster_size - 1) / cluster_size;

    let mut first_cluster = 0u16;
    let mut previous_cluster = 0u16;
    for _ in 0..clusters_needed {
        let cluster = match find_free_cluster() {
            Some(value) => value,
            None => {
                if first_cluster != 0 { let _ = free_chain(first_cluster); }
                return 6;
            }
        };
        fat_set(cluster, FAT_EOC);
        if first_cluster == 0 { first_cluster = cluster; }
        if previous_cluster != 0 { fat_set(previous_cluster, cluster); }
        previous_cluster = cluster;
    }

    let mut cluster = first_cluster;
    let mut offset = 0u32;
    let sector_buffer = ptr::addr_of_mut!(SECTOR.0) as *mut u8;
    for _ in 0..clusters_needed {
        if !valid_cluster(cluster) {
            if first_cluster != 0 { let _ = free_chain(first_cluster); }
            return 7;
        }
        for sector_index in 0..SECTORS_PER_CLUSTER {
            if offset >= file_size { break; }
            for i in 0..SECTOR_SIZE { ptr::write(sector_buffer.add(i), 0); }
            let amount = (file_size - offset).min(SECTOR_SIZE as u32) as usize;
            for i in 0..amount {
                ptr::write(sector_buffer.add(i), ptr::read(data_ptr.add(offset as usize + i)));
            }
            if write_sector(cluster_lba(cluster) + sector_index, sector_buffer).is_err() {
                if first_cluster != 0 { let _ = free_chain(first_cluster); let _ = save_fat(); }
                return 8;
            }
            offset += amount as u32;
        }
        if offset < file_size { cluster = fat_get(cluster); }
    }

    if old_cluster >= 2 && valid_cluster(old_cluster) {
        if free_chain(old_cluster).is_err() { return 9; }
    }
    if save_fat().is_err() { return 10; }

    for i in 0..11 { entry[i] = short_name[i]; }
    entry[11] = 0x20;
    ptr::write_unaligned(entry.as_mut_ptr().add(26) as *mut u16, first_cluster);
    ptr::write_unaligned(entry.as_mut_ptr().add(28) as *mut u32, file_size);

    if is_new {
        let lfn_count = (name_len + 12) / 13;
        let checksum = lfn_checksum(&short_name);
        for i in 0..lfn_count {
            let sequence = (lfn_count - i) as u8;
            let mut lfn_entry = [0u8; 32];
            if make_lfn_entry(&long_name, name_len, sequence, lfn_count as u8, checksum, &mut lfn_entry).is_err() {
                return 11;
            }
            if write_dir_entry(locations[i], &lfn_entry).is_err() { return 11; }
        }
    }

    if write_dir_entry(location, &entry).is_err() { return 12; }
    if flush_disk().is_err() { return 13; }

    print(b"Saved: ");
    print(&long_name[..name_len]);
    put_byte(b'\n');
    0
}
