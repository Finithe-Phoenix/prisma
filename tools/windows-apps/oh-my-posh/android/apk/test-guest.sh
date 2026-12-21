#!/usr/bin/env bash
set -euo pipefail
dir=$(dirname "$(realpath "$0")")
mkdir -p "$1/testAssets"
out=$(realpath "$1/testAssets")
work=$(mktemp -d)
trap 'rm -f -- "$work"/{kernel32.def,kernel32.lib,console.obj}; rmdir "$work"' EXIT
cd "$work"
printf '%s\n' 'LIBRARY kernel32.dll' EXPORTS GetStdHandle GetCommandLineA WriteFile ExitProcess > kernel32.def
llvm-dlltool-17 -m i386:x86-64 -d kernel32.def -l kernel32.lib
clang-17 --target=x86_64-pc-windows-msvc -Wall -Wextra -Werror -O1 -fno-vectorize -fno-slp-vectorize \
    -ffreestanding -c "$dir/console.c" -o console.obj
lld-link-17 /machine:x64 /nodefaultlib /subsystem:console /timestamp:0 /entry:mainCRTStartup \
    console.obj kernel32.lib "/out:$out/console.exe"
sha256sum "$out/console.exe"
