#!/usr/bin/env bash
set -euo pipefail
dir=$(dirname "$(realpath "$0")")
mkdir -p "$1/assets"
out=$(realpath "$1/assets")
work=$(mktemp -d)
trap 'rm -f -- "$work"/{kernel32,user32,gdi32}.{def,lib} "$work/pixels.obj"; rmdir "$work"' EXIT
cd "$work"
imports() {
    local name=$1
    shift
    printf '%s\n' "LIBRARY $name.dll" EXPORTS "$@" > "$name.def"
    llvm-dlltool-17 -m i386:x86-64 -d "$name.def" -l "$name.lib"
}
imports kernel32 GetModuleHandleA ExitProcess CreateFileA ReadFile WriteFile CloseHandle MoveFileExA DeleteFileA
imports user32 RegisterClassA CreateWindowExA DefWindowProcA GetMessageA DispatchMessageA \
    PostQuitMessage InvalidateRect BeginPaint EndPaint FillRect
imports gdi32 CreateSolidBrush DeleteObject
clang-17 --target=x86_64-pc-windows-msvc -Wall -Wextra -Werror -O1 -fno-vectorize \
    -fno-slp-vectorize -ffreestanding -c "$dir/pixels.c" -o pixels.obj
lld-link-17 /machine:x64 /nodefaultlib /subsystem:windows /timestamp:0 /entry:mainCRTStartup \
    pixels.obj kernel32.lib user32.lib gdi32.lib "/out:$out/pixels.exe"
sha256sum "$out/pixels.exe"
