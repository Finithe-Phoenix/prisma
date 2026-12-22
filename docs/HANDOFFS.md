# Continuidad de tareas parciales

## F3-SYS-001 · SM-X910 · 22 de diciembre de 2026

La [prueba extensa 0.43](HANDOFF/CPU-SM-X910.md) ejecutó el kernel
principal hasta 0xffffffff812e4588 en la tableta con salida temprana
por COM1. Continuar F3-SYS-001 en Rust con WRMSR a CSTAR y CMOVE relativo a GS.
Mantener el perfil actual de CPUID.
Conservar el control SHA-256 de los 64 253 108 bytes y la entrada al ELF.
Reproducir con PRISMA_LAB_VMLINUZ y **Kernel amd64**. El perfil ARM64
es independiente de esta prueba.

[Estado del dispositivo y archivos previos](HANDOFF/PRISMA-PARROT-X86-SM-X910.md).
