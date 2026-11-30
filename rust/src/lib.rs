#![no_std]

pub mod ata;
pub mod fat12;

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    loop {
        unsafe {
            core::arch::asm!("cli", "hlt");
        }
    }
}
