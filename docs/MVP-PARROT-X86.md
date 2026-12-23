# Prisma en la S9 Ultra · Entregas del MVP

**Checkpoint del 23 de diciembre de 2026** · [Plan completo](PLAN-PRISMA-PARROT-X86.md) · [Evidencia física](HANDOFF/CPU-SM-X910.md) · [Cola](BACKLOG.md#sistema-x86-64-en-android)

## Objetivo y próxima acción

El MVP se acepta cuando Danny pueda abrir un APK en la SM-X910 sin PC,
arrancar ParrotOS amd64 desde la ISO con Prisma Core, utilizar su escritorio,
abrir una terminal y el gestor de archivos, guardar un archivo y recuperarlo
en otra sesión. El objetivo completo conserva la instalación, la GPU, la
red, Firefox ESR de Parrot y las pruebas de estabilidad del plan maestro.

**Primero entregar E1 dentro de F3-SYS-003.** Aprovechar el recorrido
ya verificado hasta el kernel. Llevarlo al APK y probarlo en la tableta
antes de extender el laboratorio de arranque. Si el arranque Live llega
más lejos, conservar esa evidencia y reutilizar el mismo código.

## Punto de partida verificable

| Evidencia | Qué acredita | Qué sigue abierto |
| --- | --- | --- |
| APK 0.80-lab | Consola con kernel de Parrot y BusyBox de diagnóstico | Seleccionar la ISO desde Android y arrancar mediante GRUB |
| `65982ab7` en la SM-X910 | El menú Try / Install, initrd y primera instrucción del kernel principal en un invitado | Incorporar el recorrido a la interfaz y al ciclo de vida del APK |
| `6fca2273`, `faf30715` y `bf27943f` | El perfil serie de GRUB llegó a Linux, activó ttyS0 y enumeró el dispositivo PCI VirtIO | Comprobar que Linux lea la ISO, monte SquashFS y ejecute la raíz Live |
| Pasos 3.6 a 3.9 aislados | Ext4 persistente, systemd y terminal del initramfs en ensayos separados | Repetir lo necesario desde la misma sesión de la ISO |

Las pruebas por consola fuera del APK no cierran una entrega. El
escritorio ARM64 se conserva con sus datos. Cada sesión de aceptación
tiene un solo invitado amd64, una CPU Prisma y evidencia del ejecutable.
Quedan fuera los redireccionamientos a Android o WebView, QEMU como motor
y las máquinas anidadas. Wine, Windows y DeX continúan en pausa.

## Entregas en orden

| Entrega | Qué podrá hacer Danny | Prueba de salida en la SM-X910 |
| --- | --- | --- |
| E1 · APK de arranque | Elegir la ISO, iniciar Try / Install, ver la consola y detener el arranque | Sin USB, comprobar menú real, versión amd64 del kernel por COM1 y cierre. Repetir en una nueva sesión. Rechazar un medio inválido sin modificarlo. |
| E2 · Terminal Live | Escribir en la terminal del Parrot de la ISO | Comprobar x86_64, versión de Parrot, PID 1, raíz montada y acceso al medio de solo lectura en el mismo arranque. Una consola de rescate del initramfs no basta. |
| E3 · MVP de escritorio | Abrir el escritorio de la distribución y usar terminal y archivos con teclado y puntero táctil | Adaptar la imagen al área disponible, mover una ventana y editar un archivo en almacenamiento privado. Cerrar, abrir de nuevo sin PC, comprobar el contenido y medir latencia, arranque y memoria. |
| E4 · Instalación autónoma | Instalar con el instalador original y arrancar desde el disco privado sin ISO | Dos ciclos de instalación de prueba y reinicio sin pérdida de datos. Proteger el medio fuente y los datos ARM64. |
| E5 · Uso diario | Navegar con Firefox ESR amd64, guardar descargas y trabajar con fluidez | Verificar DNS, TLS, proceso y renderizador reales, red tras reanudar, persistencia tras reiniciar Android, gráficos, temperatura y pruebas prolongadas de F3-SYS-005 a 010. |

Cada entrega conserva lo verificado en la anterior. Adelantar la presentación
gráfica básica y el almacenamiento de usuario que necesita E3. La optimización
avanzada, el monitor de recursos y el acabado visual se planifican según
las mediciones. El cumplimiento del MVP deja abiertas las pruebas del plan
completo que aún no tengan evidencia.

## Trabajo inmediato de E1

- [ ] Reutilizar [LinuxActivity](../tools/android/parrot/LinuxActivity.java)
  y [KernelProbe](../tools/android/parrot/KernelProbe.java) para elegir un
  documento desde Android. Mostrar arquitectura, tamaño, avance y error
  recuperable. Comprobar espacio y permiso de lectura. No empaquetar la ISO
  ni exigir una ruta del PC.
- [ ] Exponer en Rust la ruta de [BootMedia](../shell/prisma-system/src/media.rs)
  por descriptor de archivo. Verificar tamaño, procedencia, firma y huella
  del medio. Si el proveedor no admite acceso aleatorio, ofrecer importación
  privada con progreso y cancelación. Separar la validación del tiempo de arranque.
- [ ] Conectar [el arranque EFI](../shell/prisma-system/src/media/shim.rs)
  a la sesión JNI. Mostrar la salida del invitado durante la ejecución.
  Dejar visible la última etapa real y el motivo de parada. Reutilizar el
  teclado de la consola y mantener la interfaz Android receptiva.
- [ ] Cancelar desde la interfaz, cerrar los descriptores, liberar RAM y JIT
  y repetir sin reutilizar el estado de la CPU. Conservar la consola 0.80
  como prueba de regresión claramente identificada.
- [ ] Generar un APK versionado en WSL, verificar firma, respaldar la
  instalación existente y ejecutar los casos de E1 en la tableta. Entregar
  la ruta del APK, SHA-256, pasos breves, tiempos y límites conocidos.

## Cómo mantener el foco

Un solo entregable activo. Antes de una nueva tarea, identificar la acción
del usuario que habilita y el criterio que impide aprobarla. Corregir en
Rust el bloqueo reproducido más próximo a esa acción. Aplazar las mejoras
de cobertura sin relación con la entrega. Mantener las reglas de recursos
y las pruebas de corrección del repositorio.

Al cerrar cada ciclo, registrar en el backlog el cambio visible, commit,
salida del ensayo y primera falla. Si dos ciclos seguidos no acercan al
criterio, revisar el diagnóstico y la división del trabajo. Comunicar lo
probado en la tableta y distinguirlo de lo disponible para instalar.
Conservar las evidencias locales sin publicar perfiles, llaves ni imágenes
del sistema. Publicar únicamente cuando Danny lo autorice.

## Recuperación

La rama activa es `codex/real-execution`. La etiqueta anotada
`checkpoint/parrot-x86-20261223` fija este corte. Para revisarlo sin alterar
el trabajo actual, ejecutar desde un clon con acceso a GitHub y elegir
un directorio nuevo.

```bash
git fetch origin refs/tags/checkpoint/parrot-x86-20261223:refs/tags/checkpoint/parrot-x86-20261223
git worktree add --detach ../prisma-checkpoint-20261223 checkpoint/parrot-x86-20261223
```

El [respaldo de borradores](https://github.com/Finithe-Phoenix/prisma/tree/7d34d742adda478ac7f21760ec278fede31eaeb3/docs/archive/2026-12-21)
preserva los dos parches previos. No se integran en la rama de producto.
