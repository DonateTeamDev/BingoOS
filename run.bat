@echo off
set "ROOT=%~dp0"
cd /d "%ROOT%"
qemu-system-i386.exe -drive file="%ROOT%build\bingo.img",format=raw,if=ide,index=0 -boot c -serial stdio -display gtk
