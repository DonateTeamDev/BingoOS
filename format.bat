
@echo off
setlocal

echo ========================================
echo       BingoOS FAT32 FORMATTER
echo ========================================
echo.
echo WARNING!
echo This will erase all data on:
echo build\bingo.img
echo.

if not exist "build\bingo.img" (
    echo ERROR: Disk image not found!
    echo Run build.bat first.
    pause
    exit /b 1
)

set /p CONFIRM=Format drive C: as FAT32? (Y/N): 

if /I not "%CONFIRM%"=="Y" (
    echo Formatting cancelled.
    pause
    exit /b 0
)

echo.
echo Formatting FAT32...

powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0format.ps1"

if errorlevel 1 (
    echo.
    echo FORMAT FAILED!
    pause
    exit /b 1
)

echo.
echo ========================================
echo FAT32 FORMAT COMPLETED!
echo Drive: C:
echo Filesystem: FAT32
echo ========================================
pause
