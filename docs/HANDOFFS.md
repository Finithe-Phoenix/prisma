# Continuidad de tareas parciales

## F3-SYS-002 · SM-X910 · 22 de diciembre de 2026

La [prueba extensa 0.55](HANDOFF/CPU-SM-X910.md) pasó de earlyser0 a
ttyS0 y Linux indicó que mantiene el modo PIC. Falta BSR con memoria
relativa a RIP. Verificar la entrega de IRQ0 al kernel por separado.

La [prueba extensa 0.54](HANDOFF/CPU-SM-X910.md) leyó el reloj CMOS.
Linux anunció `jiffies` y se detuvo en REP STOSW. La 0.55 cubrió el orden
66 F3 y el reintento tras un fallo de página.

La [prueba extensa 0.53](HANDOFF/CPU-SM-X910.md) superó la consulta
de las máscaras del 8259A. Linux anunció 32 IRQ y escribió al puerto
0x70. Verificar por separado cuándo recibe
el kernel la primera IRQ0. La prueba del manejador propio ya pasa.

La [prueba extensa 0.52](HANDOFF/CPU-SM-X910.md) superó las lecturas
del temporizador con un reloj virtual determinista. Linux inició ftrace
y RCU. Se detuvo en OUT 0xA1,AL. Este acceso se cubrió en 0.53.
Conservar las verificaciones de la CPU, el ELF y la consola del kernel.

## F3-SYS-001 · SM-X910 · 22 de diciembre de 2026

La [prueba extensa 0.51](HANDOFF/CPU-SM-X910.md) ejecutó el kernel
principal hasta 0xffffffff82172007 en la tableta con salida temprana
por COM1. El siguiente acceso requería el i8254 en Rust. Conservar la
cobertura pendiente de la CPU al pasar a la máquina mínima.
El control de programa privilegiado ya pasa. F3-SYS-001 permanece abierto
para estado x87 y SIMD, excepciones, operandos y validación de atómicos.
Mantener el perfil actual de CPUID.
Conservar el control SHA-256 de los 64 253 108 bytes y la entrada al ELF.
Reproducir con PRISMA_LAB_VMLINUZ y **Kernel amd64**. El perfil ARM64
es independiente de esta prueba.

[Estado del dispositivo y archivos previos](HANDOFF/PRISMA-PARROT-X86-SM-X910.md).
