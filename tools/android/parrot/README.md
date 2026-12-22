# Prisma Linux · ARM64

Compilación local experimental para la Galaxy Tab S9 Ultra (SM-X910).
Consulta el [informe adaptativo](../../../docs/HANDOFF/PARROT-SM-X910-ADAPTATIVO.md),
el [ensayo de pantalla](../../../docs/HANDOFF/PARROT-SM-X910-UI.md),
el [registro de la prueba](../../../docs/HANDOFF/ESCRITORIOS-SM-X910.md)
y el [RFC de dependencias](../../../docs/rfc/0023-parrot-arm64-companion.md).

## Instalación y uso

Instalar la compilación firmada del paquete `dev.prismaemu.linux`. Al abrir
**Prisma Linux** se extrae la base ARM64 de Parrot Core en el almacenamiento
privado. La primera extracción debe terminar antes de abrir el escritorio.
El mensaje `bash-5.2#` indica que Bash espera una orden. La identidad root
es simulada dentro del entorno. Android mantiene el UID de la aplicación.

**Abrir escritorio** ofrece instalar los componentes cuando faltan. Aceptar
desde una consola en reposo, esperar el mensaje de finalización y pulsar de
nuevo el botón. Se requiere Internet para esa descarga. Si la instalación
se interrumpe, comprobar `dpkg --audit` y revisar el error antes de reintentar.
Al cambiar de red, volver a abrir Bash para renovar la configuración de DNS.
Con DNS privado activo, el prototipo mantiene el entorno en modo local.

## Pantalla y aplicaciones de Parrot

El inicio ofrece el escritorio, Bash y accesos a Archivos, Terminal,
NetSurf, Geany, Calc y Writer. En una instalación nueva, abrir primero el escritorio para instalar
XFCE. En una terminal en reposo, pulsar **Instalar o actualizar aplicaciones**
para obtener el tema Echo, sus iconos, los fondos de Parrot,
LibreOffice Writer, Calc e Impress, Geany, NetSurf, Git, Atril, Ristretto y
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
(cd "$d" && python3 -B -m unittest test_pack test_bridge)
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
