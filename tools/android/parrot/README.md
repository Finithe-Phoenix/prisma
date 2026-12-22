# Prisma Linux · Referencia ARM64 y diagnóstico amd64

> **Referencia ARM64 de laboratorio.** Conservar sus datos. Firefox ESR
> se ejecuta en Linux. El experimento QEMU queda fuera del producto.
>
> [Plan maestro](../../../docs/PLAN-PRISMA-PARROT-X86.md) · [Cómo reanudar](../../../docs/HANDOFF/PRISMA-PARROT-X86-SM-X910.md) · [Tareas](../../../docs/BACKLOG.md#sistema-x86-64-en-android)

Compilación local experimental para la Galaxy Tab S9 Ultra (SM-X910).
Consulta la [prueba de Plasma e Internet](../../../docs/HANDOFF/PARROT-SM-X910-PLASMA.md),
el [informe adaptativo](../../../docs/HANDOFF/PARROT-SM-X910-ADAPTATIVO.md),
el [ensayo de pantalla](../../../docs/HANDOFF/PARROT-SM-X910-UI.md),
el [registro de la prueba](../../../docs/HANDOFF/ESCRITORIOS-SM-X910.md)
y el [RFC de dependencias](../../../docs/rfc/0023-parrot-arm64-companion.md).

## Diagnóstico de CPU

En la cabecera, **CPU x86-64** ejecuta un programa fijo con el JIT ARM64 de
Prisma y una CPU de prueba. Se puede ejecutar con el escritorio cerrado.
El diálogo muestra controles negativos, la reanudación de HLT, la protección
de CR2 y el retorno de una llamada al servicio invitado. Son ejemplos
integrados en Rust con memoria acotada. No ejecutan la ISO.
Consultar el [diseño](../../../docs/rfc/0024-system-cpu-probe.md) y la
[prueba en SM-X910](../../../docs/HANDOFF/CPU-SM-X910.md).

Para compilar se requiere Cargo estable en PATH, el destino
`aarch64-linux-android` para ese toolchain y el NDK 29.0.14206865 instalado
bajo `$ANDROID_HOME/ndk`. El script genera la biblioteca JNI del workspace
con el archivo de bloqueo y la empaqueta en el APK de laboratorio.

## Kernel amd64 de laboratorio

Con la sesión de escritorio cerrada, **Kernel amd64** abre un ensayo
de Prisma Core independiente de PRoot. El botón solo aparece si ya
existe `no_backup/parrot-7.5-amd64.vmlinuz` en el almacenamiento
privado del paquete. El APK no incluye el kernel. El cargador en Rust
verifica el tamaño y la huella del vmlinuz de la ISO 7.5 aprobada antes
de ejecutarlo. Se usa el protocolo directo de 64 bits y 96 MiB de RAM
invitada. El panel de la prueba extensa muestra las últimas líneas de
COM1. El informe conserva la salida del puerto hasta el límite de 64 KiB
e indica cuántos bytes se omitieron. Las pruebas usan una máquina virtual
por ejecución y aún carecen de disco.

1. Pulsar **Kernel amd64**. La prueba breve tiene un límite de 16 777 216
   instrucciones. El informe da el recorrido y el SHA-256 del primer MiB.
2. Para probar el inicio de procesos, elegir **Probar con initramfs**.
   Esta opción aparece cuando existe `no_backup/busybox-amd64`. Rust
   verifica la huella del ejecutable y construye un archivo CPIO en RAM
   con BusyBox y el script `/init`. La prueba arranca desde cero.
3. Para el control sin sistema de archivos raíz, elegir **Prueba extensa**.
   En esta ruta se espera un pánico de VFS al intentar montar la raíz.
   Ambos ensayos muestran el número de instrucciones, el uso del JIT,
   RIP, el tiempo y el tamaño de la última muestra de RAM.
4. Para usar la consola, pulsar **Iniciar consola amd64** al terminar
   la prueba breve. Arranca de nuevo el kernel con el mismo initramfs.
   Tras aparecer el campo, escribir `uname -m`, pulsar **Enviar** o
   Enter y comprobar que se obtiene `x86_64`. Probar `cat /proc/version`
   para consultar el kernel. El campo admite una orden de hasta 256
   unidades UTF-16. Esta vista de texto aún no emula una terminal gráfica.
   Probar `sleep 1` y `echo $?` en líneas separadas. El resultado
   esperado es 0. Ver la [prueba de procesos y memoria](../../../docs/HANDOFF/CPU-SM-X910.md) para comprobar las señales y la memoria compartida.
5. Mantener el panel visible. **Detener** solicita el cierre al motor.
   El informe de cancelación aparece tras salir del bucle. **Cerrar**
   vuelve al panel de Linux. Si la actividad deja de estar visible se
   cancela el ensayo. La prueba no guarda estado del invitado.
6. Comparar el informe con la [evidencia por versión](../../../docs/HANDOFF/CPU-SM-X910.md).
   Solo la huella completa del intervalo permite validar sus bytes.

El mensaje `Run /init as init process` procede del kernel. La comprobación
de la shell requiere que el propio script imprima `PID=1` y que la shell
interactiva escriba su indicador. El campo de entrada de COM1 permanece
oculto hasta recibir ambos mensajes. La primera sesión verificada en
0.78 devolvió resultados de cinco órdenes y continuó tras el límite de
4 294 967 295 pasos del diagnóstico. La sesión admite hasta 17 179 869 180
pasos y su almacenamiento es temporal. **Abrir Bash** de la pantalla
principal pertenece al entorno ARM64. El invitado usa el kernel de
Parrot 7.5 y BusyBox estático de Ubuntu. Aún falta montar el sistema
de archivos de la ISO y disponer de un disco persistente.

## Instalación y uso de la referencia ARM64

Instalar la compilación firmada del paquete `dev.prismaemu.linux`. Al abrir
**Prisma Linux** se extrae la base ARM64 de Parrot Core en el almacenamiento
privado. La primera extracción debe terminar antes de abrir el escritorio.
El mensaje `bash-5.2#` indica que Bash espera una orden. La identidad root
es simulada dentro del entorno. Android mantiene el UID de la aplicación.

**Abrir escritorio** ofrece instalar los componentes cuando faltan. Aceptar
desde una consola en reposo, esperar el mensaje de finalización y pulsar de
nuevo el botón. Se requiere Internet para esa descarga. Si la instalación
se interrumpe, comprobar `dpkg --audit` y revisar el error antes de reintentar.
El escritorio y Bash actualizan los servidores DNS cuando Android cambia
de red. Si se usa DNS privado, el entorno Linux queda sin servidores DNS
directos. Comprobar la conectividad de Linux antes de navegar.

## Internet y perfiles

**Firefox ESR** abre el navegador de Parrot. Los accesos anteriores y
`prisma-web` en la terminal gráfica conservan el mismo identificador local.
Un fallo al lanzar Firefox produce un aviso en Linux. Si falta el binario,
instalar las aplicaciones de Parrot desde la consola en reposo. En la SM-X910
se verificó el proceso en Plasma y XFCE, pero las pestañas siguen fallando.

Tras instalar XFCE, cierra el escritorio para cambiar de perfil. En el
selector **XFCE** elige **KDE Plasma**. Si faltan paquetes, acepta la
instalación y vuelve a elegir Plasma cuando termine. Ambos escritorios
comparten tu carpeta personal. Plasma usa Dolphin y Konsole. El botón
**Abrir Bash** inicia una consola separada cuando la necesitas.

En **Gráficos 3D de Linux**, VirGL es experimental. Los controles del
escritorio indican si se activó. Se necesita mesa-utils en el perfil.
Si la prueba EGL falla, Prisma vuelve al modo de software. Para reducir
procesos, elige **XFCE · ligero** y **Software** antes de abrir la sesión.

## Pantalla y aplicaciones de Parrot

El inicio ofrece el escritorio, Bash y accesos a Archivos, Terminal,
Firefox ESR, Geany, Calc y Writer. En una instalación nueva, abrir primero el escritorio para instalar
XFCE. En una terminal en reposo, pulsar **Instalar o actualizar aplicaciones**
para obtener el tema Echo, sus iconos, los fondos de Parrot,
LibreOffice Writer, Calc e Impress, Geany, Firefox ESR, NetSurf, Git, Atril, Ristretto y
utilidades de XFCE. La instalación usa los repositorios configurados del
perfil y necesita espacio adicional. Esperar la confirmación de la terminal.
Los paquetes de escritorio se guardan en el perfil privado de la aplicación.

- **Automática** usa los píxeles del área disponible en la tableta.
  Al girar la pantalla o abrir el teclado se conserva el servidor X.
  El límite por eje es de 4096 píxeles. Se necesita xrandr. Un perfil
  anterior que carece de esa utilidad usa 1920 × 1200 hasta actualizar
  las aplicaciones. Los modos **Alta** y **Fluido** mantienen dimensiones
  fijas de 1920 × 1200 y 1280 × 800. Elegir el modo antes de abrir la sesión.
- Mantener pulsado el botón de una aplicación en la vista ancha solicita
  a Android fijar un acceso en Inicio. Se necesita confirmación en Android.
  El lanzador de Android decide cuántos accesos rápidos mostrar.
- La pantalla permanece encendida mientras se ve la aplicación.
  Al cambiar a otra aplicación rige la política de suspensión de Android.
  Prisma Linux y Parrot OS tienen entradas distintas en Recientes.
  Las aplicaciones Linux comparten un único escritorio y una sesión X11.
  **Inicio** en los controles vuelve al panel de Prisma. **Ajustar**
  maximiza o restaura la ventana activa cuando está instalado wmctrl.
- La pestaña del borde derecho muestra los controles y el teclado.
  Arrastrar con un dedo mueve una ventana. Deslizar dos dedos desplaza
  el contenido. Una pulsación larga abre el menú contextual.
- Para salir, guardar los archivos y pulsar **Cerrar escritorio** y
  **Cerrar sesión**. La sesión finaliza las aplicaciones abiertas.
  El almacenamiento persiste al actualizar con la misma firma.
- El perfil ejecuta aplicaciones ARM64 con el kernel Android. La imagen de
  escritorio x86 y sus controladores de kernel no se arrancan en este modo.
  OpenGL ES presenta la imagen de Xvfb. La aceleración 3D de las aplicaciones
  Linux requiere un backend adicional.

La carpeta `~/Compartido` se sincroniza bajo demanda desde la variante Wine
firmada con la misma clave. El proveedor comprueba paquete y firma.
Los datos de usuario se pierden al desinstalar o borrar el almacenamiento
de la aplicación. La aplicación de Linux tiene permiso de Internet. Instalar
solo software de confianza.

## Reconstrucción local

Ejecutar en Ubuntu 22.04 WSL2 desde `~/prisma`. Usar JDK 17 y el SDK de
Android con API 35 y Build Tools 34.0.0. La clave de depuración local debe
coincidir con la de Wine. Los artefactos de este ensayo emplearon
`~/.android/debug.keystore`.

```bash
set -euo pipefail
umask 077
d=tools/android/parrot
out="$HOME/prisma-local-artifacts/parrot-lab"
export JAVA_HOME="$HOME/.local/opt/prisma-android/java"
export ANDROID_HOME="$HOME/.local/opt/prisma-android/sdk"
export PATH="$JAVA_HOME/bin:$PATH"
(cd "$d" && python3 -B -m unittest test_pack test_bridge test_web test_graphics)
python3 -B "$d/fetch.py" "$out"
scripts/prisma-local-run.sh parrot-image python3 -B "$d/pack.py" "$out" "$out/parrot.tar.gz"
scripts/prisma-local-run.sh parrot-app bash "$d/build.sh" "$out"
```

La salida es `linux.apk`. El instalador no reemplaza un perfil existente.
Las versiones de los paquetes de Termux están fijadas por huella. Si un
servidor retira una versión, usar el paquete verificado conservado o revisar
el índice firmado antes de cambiar la versión. El escritorio se instala
con los paquetes disponibles en Parrot al momento de la instalación.
El código de empaquetado no es un lector general de imágenes de terceros.
