# Prisma Linux · ARM64

Compilación local experimental para la Galaxy Tab S9 Ultra (SM-X910).
Consulta el [registro de la prueba](../../../docs/HANDOFF/ESCRITORIOS-SM-X910.md)
y el [RFC de dependencias](../../../docs/rfc/0023-parrot-arm64-companion.md).

## Instalación y uso

Instalar la compilación firmada del paquete `dev.prismaemu.linux`. Al abrir
**Prisma Linux** se extrae la base ARM64 de Parrot Core en el almacenamiento
privado. La primera extracción debe terminar antes de abrir el escritorio.
El mensaje `bash-5.2#` indica que Bash espera una orden. La identidad root
es simulada dentro del entorno. Android mantiene el UID de la aplicación.

**Escritorio XFCE** ofrece instalar los componentes cuando faltan. Aceptar
desde una consola en reposo, esperar el mensaje de finalización y pulsar de
nuevo el botón. Se requiere Internet para esa descarga. Si la instalación
se interrumpe, comprobar `dpkg --audit` y revisar el error antes de reintentar.
Al cambiar de red, volver a abrir Bash para renovar la configuración de DNS.
Con DNS privado activo, el prototipo mantiene el entorno en modo local.

La barra superior abre Thunar, Mousepad y la terminal. Una pulsación larga
solicita el menú contextual. Un arrastre envía las coordenadas inicial y
final. El escritorio está pensado para teclado físico. Guardar los archivos
antes de cerrar el escritorio. El botón de cierre finaliza la sesión gráfica,
incluidos los procesos que tengan cambios sin guardar.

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
python3 -B "$d/test_pack.py"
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
