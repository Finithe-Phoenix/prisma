# Continuidad de tareas parciales

## F3-SYS-001 · SM-X910 · 21 de diciembre de 2026

La [prueba 0.17](HANDOFF/CPU-SM-X910.md) en la tableta verifica el primer
MiB del ELF a 16 777 216 instrucciones. F3-SYS-001 sigue en curso.
Continuar en Rust con la descompresión completa y la identificación del
salto al kernel. Conservar el control del primer MiB y el rechazo de
imágenes modificadas. No saltar instrucciones para avanzar.
Reproducir con PRISMA_LAB_VMLINUZ y **Kernel amd64**. El perfil ARM64
es independiente de esta prueba.

[Estado del dispositivo y archivos previos](HANDOFF/PRISMA-PARROT-X86-SM-X910.md).
