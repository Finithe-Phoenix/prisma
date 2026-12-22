# Continuidad de tareas parciales

## F3-SYS-001 · SM-X910 · 21 de diciembre de 2026

La [prueba 0.16](HANDOFF/CPU-SM-X910.md) de `8a62ff7f` llegó a la salida
serie del descompresor en la tableta. F3-SYS-001 sigue en curso. Continuar en
Rust con CDQE en 0x4da7793. Comparar la huella del recorrido de registros
a 533 079 instrucciones, añadir una regresión y conservar la validación
negativa del kernel modificado. No saltar instrucciones para avanzar.
Reproducir con PRISMA_LAB_VMLINUZ y **Kernel amd64**. El perfil ARM64
es independiente de esta prueba.

[Estado del dispositivo y archivos previos](HANDOFF/PRISMA-PARROT-X86-SM-X910.md).
