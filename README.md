@@ -1,2 +1,31 @@
# BingoOS-VIBECODED-
OS on Assembler. in future i can add an rust, and a shell
# BingoOS

**BingoOS** is an experimental 32-bit x86 hobby operating system built with Assembly and Rust.

## Current features

- BIOS-based boot process with a two-stage bootloader.
- 32-bit x86 kernel.
- VGA text-mode console and keyboard input.
- IDE/ATA device detection and disk I/O.
- Custom FAT12 filesystem implementation.
- File and directory operations, including listing, reading, editing, creating, and deleting entries.
- Interactive command shell.

## Project structure

- `boot/` — BIOS boot stages.
- `kernel/` — Assembly kernel, console, keyboard, and shell.
- `rust/src/ata.rs` — ATA disk access.
- `rust/src/fat12.rs` — FAT12 filesystem implementation.
- `build.bat` — build script.
- `run.bat` — QEMU launch script.
- `format.ps1` — FAT12 image formatter.

## Status

BingoOS is a pre-alpha hobby project. Filesystem and hardware support are experimental and may have limitations.

## Build and run

The supplied batch scripts are configured for the original Windows development environment. Toolchain paths and dependencies may need to be adjusted on another machine.
