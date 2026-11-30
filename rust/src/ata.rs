
use core::ptr;

const ATA_PRIMARY: u16 = 0x1F0;
const ATA_SECONDARY: u16 = 0x170;

const REG_DATA: u16 = 0;
const REG_ERROR: u16 = 1;
const REG_SECCOUNT: u16 = 2;
const REG_LBA0: u16 = 3;
const REG_LBA1: u16 = 4;
const REG_LBA2: u16 = 5;
const REG_DRIVE: u16 = 6;
const REG_STATUS: u16 = 7;
const REG_COMMAND: u16 = 7;

const CMD_READ: u8 = 0x20;
const CMD_WRITE: u8 = 0x30;
const CMD_IDENTIFY: u8 = 0xEC;
const CMD_FLUSH: u8 = 0xE7;

const STATUS_ERR: u8 = 0x01;
const STATUS_DRQ: u8 = 0x08;
const STATUS_DF: u8 = 0x20;
const STATUS_BSY: u8 = 0x80;

const DEVICE_COUNT: usize = 4;
const LBA28_MAX: u32 = 0x0FFF_FFFF;

static mut SELECTED_DEVICE: usize = 0;
static mut DETECTED_MASK: u32 = 0;

#[derive(Clone, Copy)]
struct IdeDevice {
    base: u16,
    control: u16,
    slave: bool,
}

fn device_info(index: usize) -> Option<IdeDevice> {
    match index {
        0 => Some(IdeDevice {
            base: ATA_PRIMARY,
            control: 0x3F6,
            slave: false,
        }),
        1 => Some(IdeDevice {
            base: ATA_PRIMARY,
            control: 0x3F6,
            slave: true,
        }),
        2 => Some(IdeDevice {
            base: ATA_SECONDARY,
            control: 0x376,
            slave: false,
        }),
        3 => Some(IdeDevice {
            base: ATA_SECONDARY,
            control: 0x376,
            slave: true,
        }),
        _ => None,
    }
}

#[inline]
unsafe fn outb(port: u16, value: u8) {
    core::arch::asm!(
        "out dx, al",
        in("dx") port,
        in("al") value,
        options(nomem, nostack, preserves_flags)
    );
}

#[inline]
unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    core::arch::asm!(
        "in al, dx",
        in("dx") port,
        out("al") value,
        options(nomem, nostack, preserves_flags)
    );
    value
}

#[inline]
unsafe fn inw(port: u16) -> u16 {
    let value: u16;
    core::arch::asm!(
        "in ax, dx",
        in("dx") port,
        out("ax") value,
        options(nomem, nostack, preserves_flags)
    );
    value
}

#[inline]
unsafe fn outw(port: u16, value: u16) {
    core::arch::asm!(
        "out dx, ax",
        in("dx") port,
        in("ax") value,
        options(nomem, nostack, preserves_flags)
    );
}

unsafe fn io_delay(control: u16) {
    let _ = inb(control);
    let _ = inb(control);
    let _ = inb(control);
    let _ = inb(control);
}

unsafe fn wait_not_busy(control: u16, base: u16) -> Result<u8, u32> {
    let mut count = 1_000_000u32;

    while count != 0 {
        let status = inb(control);

        if status == 0 || status == 0xFF {
            return Err(1);
        }

        if status & STATUS_BSY == 0 {
            let status = inb(base + REG_STATUS);

            if status & (STATUS_ERR | STATUS_DF) != 0 {
                return Err(2);
            }

            return Ok(status);
        }

        count -= 1;
    }

    Err(3)
}

unsafe fn wait_drq(control: u16, base: u16) -> Result<(), u32> {
    let mut count = 1_000_000u32;

    while count != 0 {
        let status = inb(control);

        if status == 0 || status == 0xFF {
            return Err(4);
        }

        if status & STATUS_BSY == 0 {
            let status = inb(base + REG_STATUS);

            if status & (STATUS_ERR | STATUS_DF) != 0 {
                return Err(5);
            }

            if status & STATUS_DRQ != 0 {
                return Ok(());
            }
        }

        count -= 1;
    }

    Err(6)
}

unsafe fn select_device(index: usize, lba: u32) -> Result<IdeDevice, u32> {
    if lba > LBA28_MAX {
        return Err(7);
    }

    let dev = device_info(index).ok_or(8u32)?;

    let slave_bit = if dev.slave { 0x10 } else { 0x00 };

    outb(
        dev.base + REG_DRIVE,
        0xE0 | slave_bit | ((lba >> 24) as u8 & 0x0F),
    );

    io_delay(dev.control);
    wait_not_busy(dev.control, dev.base)?;

    Ok(dev)
}

unsafe fn identify(index: usize, buffer: *mut u16) -> Result<(), u32> {
    if buffer.is_null() {
        return Err(9);
    }

    let dev = device_info(index).ok_or(10u32)?;
    let slave_bit = if dev.slave { 0x10 } else { 0x00 };

    outb(dev.base + REG_DRIVE, 0xA0 | slave_bit);
    io_delay(dev.control);

    outb(dev.base + REG_SECCOUNT, 0);
    outb(dev.base + REG_LBA0, 0);
    outb(dev.base + REG_LBA1, 0);
    outb(dev.base + REG_LBA2, 0);
    outb(dev.base + REG_COMMAND, CMD_IDENTIFY);

    let status = inb(dev.base + REG_STATUS);

    if status == 0 || status == 0xFF {
        return Err(11);
    }

    wait_not_busy(dev.control, dev.base)?;
    
    let signature1 = inb(dev.base + REG_LBA1);
    let signature2 = inb(dev.base + REG_LBA2);

    // Non-zero signatures commonly indicate ATAPI or another device type.
    if signature1 != 0 || signature2 != 0 {
        return Err(12);
    }

    wait_drq(dev.control, dev.base)?;

    for i in 0..256usize {
        let word = inw(dev.base + REG_DATA);
        ptr::write_volatile(buffer.add(i), word);
    }

    Ok(())
}

pub fn read_sector(lba: u32, buffer: *mut u8) -> Result<(), u32> {
    unsafe {
        if buffer.is_null() {
            return Err(13);
        }

        if lba > LBA28_MAX {
            return Err(14);
        }

        let index = SELECTED_DEVICE;
        let dev = select_device(index, lba)?;

        outb(dev.base + REG_SECCOUNT, 1);
        outb(dev.base + REG_LBA0, lba as u8);
        outb(dev.base + REG_LBA1, (lba >> 8) as u8);
        outb(dev.base + REG_LBA2, (lba >> 16) as u8);
        outb(
            dev.base + REG_COMMAND,
            CMD_READ,
        );

        wait_drq(dev.control, dev.base)?;

        let output = buffer as *mut u16;

        for i in 0..256usize {
            let word = inw(dev.base + REG_DATA);
            ptr::write_volatile(output.add(i), word);
        }

        let _ = inb(dev.base + REG_STATUS);
        Ok(())
    }
}

pub fn write_sector(lba: u32, buffer: *const u8) -> Result<(), u32> {
    unsafe {
        if buffer.is_null() {
            return Err(15);
        }

        if lba > LBA28_MAX {
            return Err(16);
        }

        let index = SELECTED_DEVICE;
        let dev = select_device(index, lba)?;

        outb(dev.base + REG_SECCOUNT, 1);
        outb(dev.base + REG_LBA0, lba as u8);
        outb(dev.base + REG_LBA1, (lba >> 8) as u8);
        outb(dev.base + REG_LBA2, (lba >> 16) as u8);
        outb(dev.base + REG_COMMAND, CMD_WRITE);

        wait_drq(dev.control, dev.base)?;

        let input = buffer as *const u16;

        for i in 0..256usize {
            let word = ptr::read_volatile(input.add(i));
            outw(dev.base + REG_DATA, word);
        }

        io_delay(dev.control);
        wait_not_busy(dev.control, dev.base)?;

        Ok(())
    }
}

pub fn flush_cache() -> Result<(), u32> {
    unsafe {
        let dev = device_info(SELECTED_DEVICE).ok_or(17u32)?;

        outb(dev.base + REG_COMMAND, CMD_FLUSH);
        wait_not_busy(dev.control, dev.base)?;

        Ok(())
    }
}

// Detects ATA disks on all four IDE positions.
// Return value is a bitmask:
// bit 0 = Primary Master
// bit 1 = Primary Slave
// bit 2 = Secondary Master
// bit 3 = Secondary Slave
#[no_mangle]
pub extern "C" fn rust_ata_detect_devices() -> u32 {
    unsafe {
        let mut mask = 0u32;
        let mut identify_buffer = [0u16; 256];

        for index in 0..DEVICE_COUNT {
            if identify(index, identify_buffer.as_mut_ptr()).is_ok() {
                mask |= 1u32 << index;
            }
        }

        DETECTED_MASK = mask;

        // Select the first detected IDE device.
        if mask != 0 {
            SELECTED_DEVICE = mask.trailing_zeros() as usize;
        } else {
            SELECTED_DEVICE = 0;
        }

        mask
    }
}

// Selects an IDE device by index (0..3).
// Returns 0 on success.
#[no_mangle]
pub extern "C" fn rust_ata_select_device(index: u32) -> u32 {
    unsafe {
        if index as usize >= DEVICE_COUNT {
            return 1;
        }

        if DETECTED_MASK & (1u32 << index) == 0 {
            return 2;
        }

        SELECTED_DEVICE = index as usize;
        0
    }
}

#[no_mangle]
pub extern "C" fn rust_ata_get_selected_device() -> u32 {
    unsafe {
        SELECTED_DEVICE as u32
    }
}

#[no_mangle]
pub extern "C" fn rust_ata_get_detected_mask() -> u32 {
    unsafe {
        DETECTED_MASK
    }
}

// Reads the 256-word ATA IDENTIFY block into the supplied buffer.
// Returns 0 on success.
#[no_mangle]
pub extern "C" fn rust_ata_identify_device(
    index: u32,
    buffer: *mut u16,
) -> u32 {
    unsafe {
        match identify(index as usize, buffer) {
            Ok(()) => 0,
            Err(error) => error,
        }
    }
}

// Existing C ABI wrappers retained for compatibility.
#[no_mangle]
pub extern "C" fn rust_ata_read_sector(
    lba: u32,
    buffer: *mut u8,
) -> u32 {
    match read_sector(lba, buffer) {
        Ok(()) => 0,
        Err(error) => error,
    }
}

#[no_mangle]
pub extern "C" fn rust_ata_write_sector(
    lba: u32,
    buffer: *const u8,
) -> u32 {
    match write_sector(lba, buffer) {
        Ok(()) => 0,
        Err(error) => error,
    }
}

#[no_mangle]
pub extern "C" fn rust_ata_flush_cache() -> u32 {
    match flush_cache() {
        Ok(()) => 0,
        Err(error) => error,
    }
}
