# Wine ARM64 y Prisma en la consola de Android

Este diagnóstico local usa el usuario de pruebas de ADB en un equipo propio.
Solo ejecuta la copia fijada de Oh My Posh. Para el estado y las limitaciones,
ver [la prueba de la Tab S9 Ultra](../../../../docs/HANDOFF/PRUEBA-SM-X910.md).
El usuario de ADB y la aplicación tienen identidades, directorios y permisos
distintos. La prueba no concede permisos adicionales a la app.

## Componentes

- [build.sh](build.sh) comprueba el [Wine v3](../../../../scripts/wine_artifact.py)
  y la revisión de Wine 11.14. Compila las piezas Unix del servidor y de
  ntdll en WSL con un trabajo. Aplica [private.patch](private.patch) sobre
  copias de cuatro fuentes. El submódulo, el kit y los PE quedan intactos.
- [launch.c](launch.c) crea dos hijos por operación. Entrega un extremo de
  un socket Unix anónimo a cada uno. El servidor valida la identidad del
  padre, el UID y el tipo del canal, y toma el bloqueo del prefijo. El cliente
  usa el mecanismo de Wine para heredar el descriptor. El supervisor espera
  a ambos. Al cancelar, interrumpe al invitado y permite que el servidor
  cierre sus servicios. El cargador usa páginas privadas para preparar las
  secciones del PE y conserva la aplicación final de permisos de Wine.
- [stage.sh](stage.sh) coteja los dos paquetes con los hashes del host.
  La copia de consola omite la instalación del controlador Bluetooth de Wine
  porque esta prueba carece de BlueZ. No toca los ajustes de Android.
- [cycles.sh](cycles.sh) prepara tres prefijos. Cada ronda ejecuta
  `wineboot.exe --init` y `C:\oh-my-posh.exe version` con el proveedor
  ARM64EC de Prisma. Registra canales, códigos, tiempos y comprobaciones
  de cierre. [recovery.sh](recovery.sh) prueba un archivo ausente, un
  límite de cuatro segundos y la reutilización del mismo prefijo.
- [check.sh](check.sh) valida la evidencia en WSL. [test-check.sh](test-check.sh)
  altera copias de doce resultados para detectar regresiones del verificador.

## Repetición local

En PowerShell, elegir el identificador del dispositivo autorizado y mantener
el mismo perfil durante la sesión. Usar un directorio nuevo. Los archivos
temporales del kit y los prefijos pueden ocupar varios GiB.

```powershell
$adb = "$env:LOCALAPPDATA\Android\Sdk\platform-tools\adb.exe"
& $adb devices -l
$serial = Read-Host 'Serie de la tableta de prueba'
$remote = (& $adb -s $serial shell 'umask 077; mktemp -d /data/local/tmp/prisma.XXXXXXXX').Trim()
if ($remote -cnotmatch '^/data/local/tmp/prisma\.[a-zA-Z0-9]{8}$') {throw 'Ruta no válida'}
$remote
```

En Ubuntu 22.04 WSL2, disponer de GCC AArch64 con sysroot, GCC nativo,
Flex, Bison, M4, Clang y LLD 17, Make, patch, patchelf y herramientas ELF.
El compilador cruzado puede indicarse con `CC_ARM64`. Hace falta un directorio
de bibliotecas glibc ARM64 con el cargador, libc, libm, libdl, libpthread y
libresolv. El equipo de prueba usó glibc 2.39 de Ubuntu y libgcc_s ARM64.
La ruta de destino queda incorporada en los intérpretes ELF de la copia
de diagnóstico, por lo que cada directorio nuevo necesita su propio paquete.

```bash
cd ~/prisma
dir=tools/windows-apps/oh-my-posh/android
read -r -p 'Directorio remoto generado para esta prueba: ' remote
art="$HOME/prisma-local-artifacts/wine-11.14-RbdcnRrH"
kit="$HOME/prisma-local-artifacts/posh-kit.3JHHWWUY"
sd="$HOME/prisma-logs/F3-WN-019-20261221/tablet"
export cross="$HOME/.local/opt/prisma-android/cross"
export PATH="$sd/tool/usr/bin:$cross/usr/bin:/usr/lib/llvm-17/bin:$PATH"
export LD_LIBRARY_PATH="$cross/usr/lib/x86_64-linux-gnu"
export BISON_PKGDATADIR="$sd/tool/usr/share/bison" M4="$sd/tool/usr/bin/m4"
export CC_ARM64="$sd/../cc" LIBGCC_ARM64="$cross/usr/aarch64-linux-gnu/lib/libgcc_s.so.1"
scripts/prisma-local-run.sh tablet-wine bash "$dir/build.sh" "$remote" "$art" "$sd/tool/usr/aarch64-linux-gnu/lib"
(cd "$kit" && sha256sum -c kit.sha256)
```

En PowerShell desde la raíz de Prisma, usar la carpeta impresa como `work=`.
Comparar la suma de `overlay.tar` con la que imprimió la compilación.
Las rutas del ejemplo corresponden al equipo de pruebas. El perfil usado
para la repetición pide la CPU 4 mediante la máscara hexadecimal 10. La
afinidad se aplica solo a este árbol de prueba.

```powershell
$homeWSL = '\\wsl.localhost\Ubuntu-22.04\home\daedg'
$work = Read-Host 'Nombre de carpeta tablet-wine generado en shell/target'
$overlay = "$homeWSL\prisma\shell\target\$work\overlay.tar"
$base = "$homeWSL\prisma-local-artifacts\posh-kit.3JHHWWUY\kit.tar.gz"
$baseHash = 'd1a728b1ac28146fe36814b46f1f2c3ed619d98258bf8bcd34d7692dc44a6ad5'
$overlayHash = (Get-FileHash $overlay).Hash.ToLowerInvariant()
$overlayHash
& $adb -s $serial push -Z $base "$remote/kit.tar.gz"
& $adb -s $serial push -Z $overlay "$remote/overlay.tar"
& $adb -s $serial push "$homeWSL\prisma\tools\windows-apps\oh-my-posh\android\stage.sh" "$remote/stage.sh"
& $adb -s $serial shell "cd $remote && sh stage.sh $baseHash $overlayHash"
if ($LASTEXITCODE) {throw 'Preparación fallida'}
& $adb -s $serial shell "cd $remote && taskset 10 sh android-cycles.sh"
if ($LASTEXITCODE) {throw 'Conservar la primera evidencia fallida'}
& $adb -s $serial shell "cd $remote && taskset 10 sh recovery.sh"
```

Conservar los dos directorios impresos como `evidence=` mediante
`adb -s SERIAL pull RUTA_REMOTA DESTINO_LOCAL`. Para el primero, ejecutar
`bash "$dir/test-check.sh" "$kit" RUTA_LOCAL` en WSL. En el segundo,
comprobar `result.exit`, `missing.exit`, `cancel.exit`, `recovery.exit`,
los canales de cada prueba y los registros de cierre. Las referencias de
`runtime.sha256` corresponden a las copias específicas para Android.

Comprobar que no queden procesos de la sesión antes de retirar exclusivamente
el directorio temporal creado al comienzo. Ante fallos, conservar los logs
fuera del dispositivo antes de limpiar. El kit, los binarios, los registros de
Wine y los APK permanecen fuera de Git.
