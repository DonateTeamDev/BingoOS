
@echo off
setlocal
set "ROOT=%~dp0"
cd /d "%ROOT%"

rem ================================================
rem BINGO BUILD CONFIGURATION
rem ================================================

set "FASM=C:\Users\lucky\Desktop\axionos\half-prealpha\fasm\FASM.EXE"
set "OUT=build"

set "RUST_LLD=C:\Users\lucky\.rustup\toolchains\stable-x86_64-pc-windows-msvc\lib\rustlib\x86_64-pc-windows-msvc\bin\rust-lld.exe"
set "RUST_OBJCOPY=C:\Users\lucky\.rustup\toolchains\stable-x86_64-pc-windows-msvc\lib\rustlib\x86_64-pc-windows-msvc\bin\rust-objcopy.exe"

if not exist "%OUT%" mkdir "%OUT%"

rem ================================================
rem 1. BUILD RUST
rem ================================================

echo.
echo [1/6] Building Rust...

cd /d "%ROOT%rust"

cargo +nightly build -Z build-std=core --release --target i686-unknown-none
if errorlevel 1 goto :error

cd /d "%ROOT%"

rem ================================================
rem 2. ASSEMBLE KERNEL ENTRY
rem ================================================

echo.
echo [2/6] Assembling kernel entry...

"%FASM%" kernel\entry.asm kernel\entry.o
if errorlevel 1 goto :error

rem ================================================
rem 3. LINK KERNEL
rem ================================================

echo.
echo [3/6] Linking kernel...

"%RUST_LLD%" -flavor gnu -m elf_i386 -no-pie --gc-sections --icf=all -Map=kernel.map -T linker.ld -o kernel.elf kernel\entry.o rust\target\i686-unknown-none\release\libbingoos_fs.a
if errorlevel 1 goto :error

rem ================================================
rem 4. CONVERT KERNEL TO BINARY
rem ================================================

echo.
echo [4/6] Creating kernel.bin...

"%RUST_OBJCOPY%" -O binary kernel.elf kernel.bin
if errorlevel 1 goto :error

rem ================================================
rem 5. BUILD BOOTLOADER
rem ================================================

echo.
echo [5/6] Building bootloader...

echo Stage1...
"%FASM%" boot\stage1.asm "%OUT%\stage1.bin"
if errorlevel 1 goto :error

echo Stage2...
"%FASM%" boot\stage2.asm "%OUT%\stage2.bin"
if errorlevel 1 goto :error

copy /y kernel.bin "%OUT%\kernel.bin" >nul
if errorlevel 1 goto :error

rem ================================================
rem SIZE CHECKS
rem ================================================

echo.
echo [check] Checking sizes...

powershell -NoProfile -Command ^
  "$s1=(Get-Item '%OUT%\stage1.bin').Length;" ^
  "$s2=(Get-Item '%OUT%\stage2.bin').Length;" ^
  "$k=(Get-Item '%OUT%\kernel.bin').Length;" ^
  "Write-Host ('Stage1: ' + $s1 + ' bytes');" ^
  "Write-Host ('Stage2: ' + $s2 + ' bytes');" ^
  "Write-Host ('Kernel: ' + $k + ' bytes');" ^
  "if ($s1 -ne 512) { throw 'Stage1 must be 512 bytes' };" ^
  "if ($s2 -gt 512) { throw 'Stage2 exceeds 512 bytes' };" ^
  "if ($k -gt 102400) { throw 'Kernel exceeds 200 sectors' }"
if errorlevel 1 goto :error

rem ================================================
rem 6. CREATE DISK IMAGE
rem ================================================

echo.
echo [6/6] Creating FAT12 image...

powershell -NoProfile -Command ^
  "$img = New-Object byte[] 1474560;" ^
  "$s1 = [IO.File]::ReadAllBytes('%OUT%\stage1.bin');" ^
  "$s2 = [IO.File]::ReadAllBytes('%OUT%\stage2.bin');" ^
  "$k = [IO.File]::ReadAllBytes('%OUT%\kernel.bin');" ^
  "[Array]::Copy($s1,0,$img,0,$s1.Length);" ^
  "[Array]::Copy($s2,0,$img,512,$s2.Length);" ^
  "[Array]::Copy($k,0,$img,1024,$k.Length);" ^
  "$img[202*512]=0xF0;" ^
  "$img[202*512+1]=0xFF;" ^
  "$img[202*512+2]=0xFF;" ^
  "$img[211*512]=0xF0;" ^
  "$img[211*512+1]=0xFF;" ^
  "$img[211*512+2]=0xFF;" ^
  "[IO.File]::WriteAllBytes('%OUT%\bingo.img',$img)"

if errorlevel 1 goto :error

echo.
echo ================================================
echo BUILD SUCCESS!
echo ================================================
echo Image: %OUT%\bingo.img
echo.

goto :eof

:error
echo.
echo ================================================
echo BUILD FAILED!
echo ================================================
echo.
cd /d "%ROOT%"
exit /b 1
