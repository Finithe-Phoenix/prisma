# Reanudar Prisma Core y ParrotOS x86-64 en la SM-X910

## Checkpoint del 23 de diciembre de 2026

**Siguiente entrega [E1 del MVP](../MVP-PARROT-X86.md).** Integrar en el APK la
selección de la ISO, GRUB y COM1. En `bf27943f` el diagnóstico con
Prisma Core en la SM-X910 ya ejecuta el kernel desde el GRUB de
Parrot y enumera el dispositivo VirtIO. Sigue pendiente comprobar
la raíz Live. El APK 0.80 mantiene su consola de diagnóstico anterior.

## Almacenamiento y servicios · F3-SYS-003 en curso

El kernel de Parrot montó /dev/vda por VirtIO, escribió y desmontó ext4.
Otro proceso de Prisma arrancó el invitado y recuperó el archivo en la
SM-X910. Esta prueba de 3.6 se ejecutó fuera del APK 0.80.
Consultar la [prueba de systemd](CPU-SM-X910.md).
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
Conservar la [interfaz de bloques](../rfc/0024-system-cpu-probe.md),
el perfil de diagnóstico con el bus vacío y la traza verificada.

## Última prueba del APK · F3-SYS-002

El APK 0.80-lab en la SM-X910 completa la descompresión y entra al
kernel principal de Parrot amd64. Para abrir la consola usar **Kernel amd64** y luego
**Iniciar consola amd64** tras el resultado breve. Comprobar `uname -m`
y `cat /proc/version`. **Prueba extensa** ejecuta el control sin raíz. La [evidencia física](CPU-SM-X910.md) registra la
primera IRQ0 y el retorno IRETQ con RIP y RSP restaurados. Se completó
la calibración. Linux ejecutó FNINIT, FXSAVE, INT3 y LFENCE, y llegó
al montaje inicial de rootfs sobre nullfs. Linux ejecutó SHRD e inicializó
devtmpfs. Tras el sondeo PCI del bus vacío llegó a `vgaarb: loaded`.
Tras PAUSE se inicializaron las tablas TCP y UDP y se registró el RTC.
Para probar el ramdisk desde **Kernel amd64** pulsar **Probar con
initramfs** tras el resultado corto. Conservar la copia privada de
BusyBox amd64. Linux liberó el initrd tras el anuncio de extracción.
Ambos controles detectaron ttyS0, superaron el sondeo de las UART y
descartaron el i8042. Linux registró rtc0 y cargó el certificado del kernel.
Con el archivo de diagnóstico Linux escribió `Run /init as init process`.
La entrada ELF de /bin/busybox en 0x40b300 completó ENDBR64 en CPL 3.
Se observó el primer SYSCALL en 0x40d31e y el retorno a 0x40d320
por SYSRETQ. La entrada de la PLT en 0x401284 tomó el destino de
0x613ef8. BusyBox superó PCMPEQB, PMOVMSKB, PSHUFD, MOVLPD y MOVHPD.
Prisma superó PCMPEQD y RDSSPQ. Android mostró `PID=1` por COM1.
La consola respondió a órdenes desde Android.
El invitado usa el kernel amd64 de Parrot y BusyBox estático de Ubuntu.
El disco y GRUB se ensayaron por separado fuera del APK.
En el paso 3.5 se verificaron procesos, SIGTERM, SIGKILL, wait4,
memoria compartida y copia en escritura con Prisma Core en la SM-X910.
Antes del montaje revisar el inventario de módulos de la ISO en la
[prueba de 0.80](CPU-SM-X910.md). Conservar la ruta sin disco como control.
Sin disco ni ramdisk, esperar únicamente el error de VFS documentado
en [el control de 0.80](CPU-SM-X910.md).
La cobertura del perfil SSE/SSE2 es parcial.
Conservar las verificaciones de código modificado en ejecución.
Linux activó ttyS0, desactivó earlyser0 y siguió en modo PIC.
Linux anunció SLUB, el aislamiento de tablas, ftrace y RCU. Pasó la
consulta del i8254 por los puertos 0x43 y 0x40. Linux leyó las máscaras
del 8259A y anunció 32 IRQ. Leyó el reloj CMOS y anunció jiffies.
El kernel anunció 24 478 páginas y política DMA32.
Linux configuró CSTAR sin la excepción registrada en 0.43.
Linux llegó a `setup_percpu`. Faltan tablas ACPI válidas y APIC.
El kernel principal imprime su versión y mensajes de arranque por COM1.
El perfil admite la consulta de configuración de un bus PCI vacío.
La consola serie es temporal. No confundirla con **Abrir Bash** de ARM64.
Mantener la imagen verificada en el almacenamiento privado de la aplicación.

El control privilegiado mínimo de F3-SYS-001 pasó. La cobertura de ISA
sigue incompleta. Continuar F3-SYS-002 y conservar las pruebas de CPU,
reloj e interrupciones. El escritorio ARM64 con PRoot conserva
sus datos. El borrador QEMU de 17 archivos quedó fuera del árbol de trabajo,
con copia local y respaldo en la rama de archivo. Quedan dos archivos previos
del diagnóstico de banderas en WSL. No incluirlos en commits ajenos.

## Inicio autorizado · F3-SYS-000

El 21 de diciembre de 2026 Danny dio el arranque. En `32df7e12` se retiraron
la actividad WebView y el lector de solicitudes en Android. El identificador
`prisma-web` se conserva para los enlaces, accesos fijados y asociaciones
existentes. Ahora ejecuta exclusivamente Firefox ESR de Linux. Los cambios
del laboratorio archivado quedaron separados en WSL.

- SM-X910, Android 17 ARM64, 11 454 080 KiB de RAM total, 3 870 876 KiB
  disponibles al inicio, 108 GiB libres en datos, 2960 × 1848 a 120 Hz.
- Se respaldaron el APK 0.5 y el directorio personal. Se restauraron en una
  copia 1 573 archivos regulares y se compararon sus bytes. El archivo testigo
  conservó su SHA-256 tras actualizar. La prueba no restaura un disco completo.
- APK 0.7 de la fase 0 verificado en el dispositivo. SHA-256
  `d12749417e43d21a076ac0eb238009743da86f1c1c5ea3bfe711d029948c9f8b`.
  El control muestra ARM64, PRoot y Software. Se mantuvo la instalación.
- En Plasma, arranque directo y reactivación desde los controles. En XFCE,
  acceso del panel y botón del APK. Se observó `Navigator.firefox-esr` con
  UID de Prisma, sin cambio de actividad Android. KDE y XFCE resuelven HTTPS
  a `prisma-web.desktop`. El lanzador rechazó una entrada inválida con
  xmessage y código 1. La revisión automática impidió inyectar una URL de
  prueba por ADB. No se acreditó navegación web.
- **Fallo abierto** en ambos escritorios. Firefox ESR ARM64 muestra una
  pestaña fallida. El navegador Android queda fuera de la ruta. La prueba
  de Firefox amd64 corresponderá a F3-SYS-007.
- CTest 1 188 casos. Suite compacta 1 181 casos y 7 674 comprobaciones.
  22 pruebas Python y verificación del APK. Resultados locales en
  `~/prisma-logs/F3-WN-019-20261221/` con prefijos
  `sys000` y `fluidSys000`. Códigos finales 0.

## Lectura de continuidad

1. Leer [AGENTS.md](../../AGENTS.md), el [plan maestro](../PLAN-PRISMA-PARROT-X86.md)
   y la [cola del sistema x86-64](../BACKLOG.md#sistema-x86-64-en-android).
2. Reanudar en `codex/real-execution`. Consultar el estado de
   `F3-SYS-001` antes de tocar el motor.
3. Mantener en pausa Wine, Windows, DeX y otros entornos. El registro
   `F3-WN-019` se cerró en `f8261441` con [evidencia en la tableta](PRUEBA-SM-X910.md).
   Los documentos antiguos de migración aportan contexto histórico.

## Historial anterior a F3-SYS-000

| Pieza | Evidencia y límite |
| --- | --- |
| Rama | Windows estaba en `ec2815c5`. WSL añadió la reserva `b196bbaf` para `F3-LX-005`. Esta guía sustituye esa prioridad y conserva el historial. |
| APK | Último APK verificado en la tableta, `dev.prismaemu.linux` 0.5. El borrador posterior de laboratorio no se instaló. Revalidar antes de actuar. |
| Parrot ARM64 | Parrot 7.5 con PRoot, kernel de Android y Xvfb. Plasma y XFCE disponibles. Revisar [Plasma e Internet](PARROT-SM-X910-PLASMA.md) y [resolución adaptativa](PARROT-SM-X910-ADAPTATIVO.md). |
| Escritorio | La ISO 7.5 usa Plasma. La captura solicitada corresponde a la estética clásica de MATE. El fondo `/usr/share/backgrounds/debri.jpg` existía en ARM64. El monitor del borrador necesita validación física. |
| Firefox ESR ARM64 | La versión `153.9.0esr-1~deb13u1` terminó con señal 11 incluso con archivo local y perfiles temporales. Apareció `[GFX1]: no fonts`. La causa sigue sin aislar. No atribuirla únicamente a DNS ni debilitar el sandbox. |
| Navegación Android | La vista Android y Firefox Android se probaron como rutas externas. Danny rechazó esa sustitución. No cuentan para Firefox Linux. |
| GPU | Dos cargas aisladas informaron `virgl (Adreno (TM) 740)` en ARM64. Los resultados fuera de pantalla no miden la fluidez del escritorio. La prueba de arrastre midió eventos de entrada, no cuadros presentados. |
| ISO x86 | Una prueba con QEMU bajo el entorno ARM64 alcanzó el escritorio Live en unos 28 minutos. Se detuvo sin validar Firefox. La red estaba aislada. No hay evidencia de arranque del kernel x86 con Prisma Core. |
| Datos | No se ha dado por borrada la copia local de la ISO ni los archivos de laboratorio en la tableta. Verificar espacio y propietario antes de proponer limpieza. Conservar el medio original y los perfiles. |

La imagen revisada fue `Parrot-security-7.5_amd64.iso`. Se verificó su
huella con la lista firmada de Parrot. Verificarla de nuevo si cambia la
copia utilizada. Mantener fuera de Git la ISO, los discos, perfiles, claves,
APK, capturas y registros privados.

```text
SHA-256  37336807e077fa709fb4d8db75ada9dce0316b64e0badb046d21e0e99c369f97
Firma    B711822346552E4D92DA02DF7A8286AF0E81EE4A
```

## Punto de recuperación

El [respaldo separado](https://github.com/Finithe-Phoenix/prisma/tree/7d34d742adda478ac7f21760ec278fede31eaeb3/docs/archive/2026-12-21)
está en `codex/archive-prisma-20261221`. Contiene dos parches recuperables
sobre `b196bbaf` y su procedimiento de verificación. Los 17 archivos del
laboratorio incluyen optimizaciones de pantalla, monitor, pruebas y las rutas
descartadas de QEMU y Firefox Android. Los otros dos archivos contienen una
prueba previa de banderas y notas del traductor. Conservar la autoría y revisar
su estado antes de retomar. No instalar el borrador ni fusionar el respaldo.

La copia WSL contenía estos cambios sin confirmar. La sincronización de
commits no implica que los directorios de trabajo locales estén limpios.
Comprobar si los archivos están presentes antes de recuperar un parche.
Usar un directorio nuevo para cualquier restauración. Nunca aplicar el mismo
parche dos veces ni limpiar el árbol con un restablecimiento destructivo.

## Procedimiento histórico del primer ciclo y de regresión

Para el próximo ciclo aplicar los controles de estado y recursos. Los
pasos de auditoría ARM64 y cobertura general se repiten solo si el cambio
los afecta. Continuar directamente con [E1](../MVP-PARROT-X86.md).

1. Comparar el SHA de GitHub, Windows y WSL, inspeccionar `git status -sb`
   y `git diff --stat` en ambas copias y revisar los archivos sin seguimiento.
   Si hay divergencia, preservarla. Trabajar desde una copia limpia de la
   rama activa en el sistema de archivos nativo de Ubuntu 22.04 WSL2.
2. Confirmar la reserva de la tarea activa en el backlog antes de modificar
   código. Usar una tarea pesada a la vez, sin Actions, sin compilación en
   Windows o `/mnt/c` y sin iniciar trabajo pesado con memoria comprometida
   superior al 85 %. Conservar el primer fallo, comando, versión y código de salida.
3. Inventariar el dispositivo y respaldar los datos antes de modificar la
   instalación. Verificar que el paquete de prueba no contiene la máquina
   QEMU del borrador. Separar la ruta de diagnóstico del traductor.
4. Revisar [desktop.sh](../../tools/android/parrot/desktop.sh),
   [Launch.java](../../tools/android/parrot/Launch.java),
   [DesktopActivity.java](../../tools/android/parrot/DesktopActivity.java) y
   [test_web.py](../../tools/android/parrot/test_web.py). Probar el
   menú, enlaces, terminal, asociaciones persistentes y accesos del lanzador.
   Comprobar error local si Firefox falla. Una salida a Android invalida el caso.
5. Ampliar la [matriz de F3-SYS-001](CPU-SM-X910.md). Conservar la
   separación del modo usuario y repetir en la tableta las pruebas de
   [CPU en Rust](../../shell/prisma-system/src/cpu.rs).
6. Antes de cerrar cada tarea, verificar cambios, pruebas y liberación de
   recursos. Actualizar el backlog con SHA y el informe correspondiente.
   Conservar los errores pendientes. Una nueva publicación requiere una
   solicitud de Danny. No avanzar a otra prioridad por un resultado parcial.

## Registro mínimo para el próximo informe

| Campo | Valor que debe registrar quien ejecuta |
| --- | --- |
| Identificación | Fecha, tarea, commit, versión del APK y hash del medio |
| Plataforma | Modelo, Android, RAM, pantalla, frecuencia, perfil térmico |
| Ruta | Motor, arquitectura, modo de arranque, renderizador y procesos |
| Prueba | Procedimiento reproducible, resultado esperado y resultado observado |
| Medición | Duración, muestras, percentiles, referencia y limitaciones |
| Evidencia | Código de salida, ubicación local de registros depurados y primer error |
| Cierre | Datos intactos, recursos liberados, comprobación tras reinicio y siguiente paso |

Se verificó el primer resultado interactivo con BusyBox x86-64 y el
kernel de Parrot ejecutados por Prisma en la tableta. Las pruebas del escritorio y su rendimiento siguen pendientes.
