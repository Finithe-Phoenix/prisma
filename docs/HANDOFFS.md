# Continuidad de tareas parciales

## Checkpoint del 23 de diciembre de 2026

**Siguiente entrega [E1 del MVP](MVP-PARROT-X86.md).** Integrar en el APK la
selección de la ISO, GRUB y COM1. En `bf27943f` el diagnóstico con
Prisma Core en la SM-X910 ya ejecuta el kernel desde el GRUB de
Parrot y enumera el dispositivo VirtIO. Sigue pendiente comprobar
la raíz Live. El APK 0.80 mantiene su consola de diagnóstico anterior.

## F3-SYS-002 y F3-SYS-003 · Procesos, almacenamiento y servicios · 22 de diciembre de 2026

La [prueba física](HANDOFF/CPU-SM-X910.md) confirmó `PID=1` en el
puerto serie de la SM-X910. La consola respondió a órdenes desde Android.
El invitado usa el kernel amd64 de Parrot y BusyBox estático de Ubuntu.
En el paso 3.5 se verificaron procesos, SIGTERM, SIGKILL, wait4,
memoria compartida y copia en escritura con Prisma Core en la SM-X910.
El kernel de Parrot montó /dev/vda por VirtIO, escribió y desmontó ext4.
Otro proceso de Prisma arrancó el invitado y recuperó el archivo en la
SM-X910. Esta prueba de 3.6 se ejecutó fuera del APK 0.80.
En 3.7 se comprobó systemd amd64 como PID 1, el inicio y la parada de
servicios, el desmontaje y la detención de la CPU sin apagado por ACPI.
El paso 3.8 se verificó en la SM-X910 con el motor Rust fuera del APK.
El kernel de Parrot cambió a una raíz mínima de Debian amd64 en VirtIO.
Se recuperó y verificó en WSL el archivo creado por el invitado.
En 3.9 la shell del initramfs original de Parrot respondió por COM1
en la SM-X910 y confirmó x86_64, 7.2.11+parrot7.1-amd64 e init como
PID 1. La prueba en Rust tardó 872,30 s fuera del APK. Se detuvo
antes de montar el medio Live. En 3.10 Prisma ya lee el catálogo El Torito y
verifica BOOTX64.EFI y GRUBX64.EFI desde la ISO en WSL. El intérprete de
Prisma ejecutó la entrada de BOOTX64.EFI y su primera consulta
HandleProtocol. La SM-X910 ya leyó la ISO completa y ejecutó el cargador
con JIT ARM64 hasta 0x22794e en dos máquinas sucesivas con variables
compartidas. El APK no cambió. En 3.10, el propio shim leyó los 2 371 584 bytes
de GRUB en WSL y en la SM-X910. Se comprobó cada byte en la RAM invitada.
GRUB obtuvo el mapa EFI, reservó 32 MiB y calibró el reloj en `b8a7816a`.
En `3e07edaa` la SM-X910 mostró el menú original de la ISO en la consola
EFI de diagnóstico. GRUB inició el kernel amd64, que recibió los
238 509 386 bytes del initrd mediante LoadFile2. Se verificaron ambas
imágenes en la RAM del invitado. En `65982ab7` Linux salió de EFI y
ejecutó la primera instrucción del kernel principal. Falta comprobar
el montaje de la raíz Live. El APK 0.80 no incluye el menú.

## F3-SYS-002 · Comparación de cadenas y vista de COM1 · 22 de diciembre de 2026

La [prueba de 0.75](HANDOFF/CPU-SM-X910.md) alcanzó PCMPEQD en
0x4edd5c. La pantalla muestra la salida serie de Linux durante el
arranque. Falta confirmar el PID, el teclado y la salida de /init.

## F3-SYS-002 · Relleno de memoria y recepción por COM1 · 22 de diciembre de 2026

La [prueba de 0.74](HANDOFF/CPU-SM-X910.md) superó PSHUFD y llegó a
MOVLPD en 0x43037a. Se verificó IRQ4 en una CPU de prueba. Falta
probar el teclado y la salida de /init en el arranque de Linux.

## F3-SYS-002 · Cadenas de BusyBox · 22 de diciembre de 2026

La [prueba de 0.73](HANDOFF/CPU-SM-X910.md) superó la comparación de
bytes en 0x45437e. Retomar PSHUFD en 0x403653. El arranque de Linux
aún debe demostrar la salida del script /init por COM1.

## F3-SYS-002 · Saltos y copias de BusyBox · 22 de diciembre de 2026

La [prueba de 0.72](HANDOFF/CPU-SM-X910.md) superó la entrada de la
PLT y llegó a PCMPEQB en 0x45437e. Retomar la búsqueda del fin de
cadena de BusyBox. Sigue pendiente la salida de /init por COM1.

## F3-SYS-002 · Regreso a BusyBox · 22 de diciembre de 2026

La [prueba de 0.71](HANDOFF/CPU-SM-X910.md) registró la primera
llamada de BusyBox al kernel de Parrot y el retorno a 0x40d320.
Retomar BND JMP en 0x401284. La consola todavía no acepta órdenes.

## F3-SYS-002 · BusyBox en modo usuario · 22 de diciembre de 2026

La [prueba de 0.68](HANDOFF/CPU-SM-X910.md) completó la primera
instrucción de BusyBox en CPL 3 en la SM-X910. Continuar por el salto
indirecto en 0x4a2fd1. Falta observar salida de /init y aceptar órdenes.

## F3-SYS-002 · Registro de rtc0 · 22 de diciembre de 2026

La [prueba de 0.66](HANDOFF/CPU-SM-X910.md) superó el sondeo PS/2,
registró el reloj y cargó el certificado del kernel. Ambas rutas
llegaron a un salto relativo con prefijo CS en 0xffffffff81995326.

## F3-SYS-002 · Sondeo de PS/2 · 22 de diciembre de 2026

La [prueba de 0.65](HANDOFF/CPU-SM-X910.md) completó el sondeo de
los puertos serie con y sin initramfs. El siguiente paso es la consulta
directa de los puertos del i8042. Sigue pendiente PID 1.

## F3-SYS-002 · Detección de ttyS0 · 22 de diciembre de 2026

La [prueba de 0.64](HANDOFF/CPU-SM-X910.md) registró la liberación
del initrd. Ambas rutas detectaron ttyS0 y se detuvieron al leer 0x2F9.
Proseguir con las UART ausentes y conservar el estado de COM1.

## F3-SYS-002 · Initramfs de diagnóstico · 22 de diciembre de 2026

La [prueba de 0.63](HANDOFF/CPU-SM-X910.md) llegó al inicio de la
extracción del ramdisk y al sondeo serie en el control sin ramdisk.
Continuar por XADD con GS y el controlador Super I/O.

## F3-SYS-002 · PAUSE y registro del RTC · 22 de diciembre de 2026

La [prueba de 0.62](HANDOFF/CPU-SM-X910.md) llegó a registrar el RTC
tras pasar PAUSE y la inicialización de las tablas TCP y UDP. Retomar
la detección del controlador DMA en 0xffffffff83ae5ef9, puerto 0x87.

## F3-SYS-002 · Sondeo PCI en la SM-X910 · 22 de diciembre de 2026

En la [prueba de 0.61](HANDOFF/CPU-SM-X910.md), Linux terminó el sondeo
del bus vacío y escribió `vgaarb: loaded`. Seguir con PAUSE en
0xffffffff814d2a44. Faltan el puente y los dispositivos virtuales.
La prueba de arranque directo sigue sin initramfs ni disco.

## F3-SYS-001 · SHRD y devtmpfs en la SM-X910 · 22 de diciembre de 2026

En la [prueba de 0.60](HANDOFF/CPU-SM-X910.md), Linux superó SHRD,
inicializó devtmpfs y activó una CPU. Retomar F3-SYS-002 en el acceso
de byte a 0xCFB, durante la detección de PCI. F3-SYS-001 conserva
pendientes de cobertura de instrucciones y excepciones.

## F3-SYS-001 · Barreras y VFS en la SM-X910 · 22 de diciembre de 2026

La [prueba de 0.59](HANDOFF/CPU-SM-X910.md) ejecutó el LFENCE instalado
por Linux y el BTS con prefijo DS. El último mensaje de COM1 registra
el montaje de rootfs sobre nullfs. El siguiente paso es SHRD en
0xffffffff813ee115. Conservar la verificación de los perfiles anteriores.

## F3-SYS-001 · FPU e INT3 en la SM-X910 · 22 de diciembre de 2026

La [prueba de 0.58](HANDOFF/CPU-SM-X910.md) superó el bucle de espera.
El kernel eligió FXSAVE, entregó INT3 y volvió a la rutina que escribe
0x1234. Seguir con LFENCE en 0xffffffff81001d51. Conservar los ensayos
del perfil anterior, los de x87 y el control de interrupciones de 0.57.

## F3-SYS-002 · SM-X910 · 22 de diciembre de 2026

La [prueba extensa 0.57](HANDOFF/CPU-SM-X910.md) verificó IRQ0 e IRETQ
en Linux. La corrección de POP RSP resolvió el pánico de 0.56.
La calibración finalizó. El kernel queda en HLT por falta de x87.
Retomar F3-SYS-001. Mantener las verificaciones del control de CPU y
la consola. F3-SYS-002 sigue abierto para reinicio, dispositivos y MMU.

La [prueba extensa 0.55](HANDOFF/CPU-SM-X910.md) pasó de earlyser0 a
ttyS0 y Linux indicó que mantiene el modo PIC. BSR con memoria relativa
a RIP se incorporó en el ciclo de 0.56 y 0.57.

La [prueba extensa 0.54](HANDOFF/CPU-SM-X910.md) leyó el reloj CMOS.
Linux anunció `jiffies` y se detuvo en REP STOSW. La 0.55 cubrió el orden
66 F3 y el reintento tras un fallo de página.

La [prueba extensa 0.53](HANDOFF/CPU-SM-X910.md) superó la consulta
de las máscaras del 8259A. Linux anunció 32 IRQ y escribió al puerto
0x70. Pasó la prueba del manejador propio de IRQ0.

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
