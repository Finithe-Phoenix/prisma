# Prueba de consola de Prisma con Wine ARM64

Guía para repetir el diagnóstico de F3-WN-019. El paquete es para pruebas
locales en Linux ARM64 con glibc. La [ruta de producto](PLAN-entorno-windows-android.md)
describe por separado cómo llevar la ejecución al APK.

## Archivos preparados el 20 de diciembre

En Ubuntu-22.04, desde la cuenta que ejecutó las pruebas, usar estas rutas.

```bash
cd ~/prisma
art="$HOME/prisma-local-artifacts/wine-11.14-RbdcnRrH"
kit="$HOME/prisma-local-artifacts/posh-kit.3JHHWWUY"
logs="$HOME/prisma-logs/F3-WN-019-prep-20261220"
provider="$PWD/shell/target/f3-20261220/pin2/xtajit64.dll"
fixture="$HOME/prisma-local-artifacts/oh-my-posh.exe"
python3 -B scripts/wine_artifact.py "$art"
(cd "$kit" && sha256sum --strict -c kit.sha256)
```

El archivo `kit.tar.gz` ocupa aproximadamente 596 MiB. SHA-256
`d1a728b1ac28146fe36814b46f1f2c3ed619d98258bf8bcd34d7692dc44a6ad5`.
Conservarlo localmente. El archivo contiene el programa oficial, su licencia,
la DLL de Prisma, los archivos de ejecución de Wine y los validadores de
integridad. Conservar separado el archivo de sumas del equipo de origen.
El archivo comprimido y los binarios están fuera del repositorio.

## Exportación reproducible

`scripts/export-wine-arm64.sh` toma los archivos de Git y usa BuildKit local.
Requiere Docker Desktop con el motor Linux activo, integración con
`docker.exe`, GNU tar, Python y las herramientas LLVM disponibles en WSL.
El script usa `scripts/prisma-local-run.sh` para reservar el turno local.
La primera prueba con un límite de tamaño de archivo cambió las claves de
caché y falló antes de compilar (`cache1.log`). Se descartó el directorio
temporal. La exportación definitiva (`cache2.log`) confirmó las once
operaciones RUN en caché con los parámetros originales, incluida la auditoría
del código ARM64EC. La verificación se repitió sobre los archivos exportados.

```bash
bash scripts/export-wine-arm64.sh
```

Para generar otro paquete, usar la ruta `artifact=` que imprime el exportador.
Por defecto comprueba que existan las capas finales e interrumpe la operación
si BuildKit informa que empezó un RUN sin caché. El monitor observa eventos
después de iniciarse la operación. La caché debe existir en el motor local.
La opción `--build` permite una compilación nueva con un trabajo, únicamente
si se cumplen los límites de memoria. No se ejecutó esa opción en esta sesión.

El manifiesto v3 identifica el Wine base de Linux ARM64 y mantiene
`ready_for_x64_execution=false`. La DLL base se conserva intacta. Se comprueban
el commit de Wine 11.14, hashes de receta y parche, formato ELF, PE, lista
exacta de exportaciones y secuencia de despacho del hilo. Los archivos
`wine`, `wineserver`, `ntdll.so`, `ntdll.dll` y `kernel32.dll` coinciden con
la primera serie local. No se modificó ni se certificó la carpeta antigua
sin manifiesto.

## Preparar y ejecutar

```bash
scripts/prisma-local-run.sh posh-kit bash scripts/prepare-wine-kit.sh \
  "$art" "$provider" "$fixture"
```

Usar la ruta `kit=` que imprime la preparación si se genera un archivo nuevo.
Se comprueban los hashes y la arquitectura del invitado, el formato y las
20 exportaciones de la DLL, y que no sea el proveedor base de Wine.
Cada prefijo recibe una copia privada de la DLL de Prisma.

```bash
out="$HOME/prisma-logs/posh-replay-$(date +%s)-$$"
scripts/prisma-local-run.sh posh-replay bash scripts/test-wine-kit-local.sh \
  "$kit" "$out"
```

El lanzador local usa la imagen Debian ARM64 ya instalada por digest, sin
red, con dos CPU virtuales y límite de 768 MiB. Nunca descarga una imagen
nueva. Cada prueba usa un contenedor privado y un prefijo nuevo por ciclo.
Los límites del comando son 150 s para iniciar y 900 s para la versión.
El cierre tiene plazos independientes para pedir la parada y esperar al
servidor. El contenedor tiene además una vida máxima de 5 100 s.

Para un diagnóstico fuera de Docker, verificar la suma del archivo antes de
extraerlo. Usar una carpeta privada nueva con permiso de ejecución en un
entorno ARM64 con Bash, glibc, `/lib/ld-linux-aarch64.so.1`, `/proc`, `/tmp`
escribible y utilidades GNU. Reservar espacio para la extracción y un prefijo
de Wine. Desde esa carpeta ejecutar `bash run.sh` y conservar el directorio
`results.*`. El script comprueba 2 194 archivos al arrancar este paquete.
Un shell ADB con Bionic por sí solo no satisface estos requisitos.

## Prueba en Android

Ejecutar en PowerShell los siguientes controles de solo lectura.

```powershell
./scripts/test-android-arm64.ps1
./scripts/check-android-arm64.ps1
```

Si hay varios destinos, especificar `-Serial`. El código 75 indica ausencia
de candidato único o dispositivo no apto. El código 0 indica que se detectó
un candidato ARM64. El script consulta ABI, arquitectura, API mínima 29,
indicadores de emulador, tamaño de página y presencia del APK. No instala
software, no cambia permisos y cierra el servidor ADB que haya iniciado.
Confirmar por separado que se trata de hardware físico.

La aceptación necesita una ejecución desde el APK ARM64, identificación
del dispositivo y del APK, ambas salidas y tres ciclos limpios. Comprobar
además que un cierre forzado y una excepción no dejan procesos, descriptores
o mapas de la sesión. Las mediciones del script solo cuentan procesos
visibles de Wine y EXE que conservan la variable del prefijo. No demuestran
la ausencia de fugas internas de la app ni miden la temperatura del teléfono.

## Resultados de la segunda serie local

Se probó el paquete completo después de extraerlo en un contenedor ARM64
nuevo. El lanzador conservó la DLL de referencia y copió la de Prisma al
prefijo de cada ejecución. Los hashes de `cycles.sh` y `run.sh` coinciden
con los archivos versionados. El lanzador de Docker se guardó inicialmente
en `verify-kit.sh` fuera del repositorio. La versión en `scripts/` agrega
validación de argumentos, señales y comprobación posterior de resultados.
Se probó esa envoltura con los registros reales y con un fallo simulado.

| Ciclo | Duración de la orden | Salida | Bytes en stderr | Cierre y espera |
|---|---:|---:|---:|---|
| 1 | 281,79 s | 0 | 2 377 | 0 y 0 |
| 2 | 270,95 s | 0 | 2 377 | 0 y 0 |
| 3 | 267,85 s | 0 | 2 377 | 0 y 0 |

En cada caso se compararon los siete bytes de `30.6.3\n`. Wine confirmó
la carga nativa y no apareció un marcador de error de Prisma. Los recuentos
visibles de procesos, descriptores y mapas dieron cero antes y después.
El kernel registró presión de memoria y cero eventos OOM. Los tiempos son
de diagnóstico en QEMU. Las dos series usaron entornos distintos.

```bash
bash scripts/check-wine-results.sh "$kit" "$logs/real1/results.jG2bbPgL"
cat "$logs/real1/memory.events"
python3 -B scripts/test_wine_artifact.py
bash scripts/test-oh-my-posh-cycles.sh
```

Los controles anteriores devolvieron 0. El verificador de manifiestos,
exportaciones, caché y arranque pasó cinco pruebas. La prueba del lanzador
incluye 15 casos, tres ensayos de conservación de evidencia y ocho archivos
alterados que deben rechazarse. La repetición local de los eventos de Docker
rechazó diez operaciones en caché de once requeridas. Ver `replay.log`.
Las siete pruebas de clasificación Android devolvieron 0. El sondeo ADB
devolvió 75 y `no-authorized-device`. Los informes quedan en `ps-android.log`,
`preflight.log` y `preflight.exit`. El servidor ADB privado y el contenedor
de la prueba se cerraron.
