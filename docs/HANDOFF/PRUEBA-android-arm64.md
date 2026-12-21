# Prisma ARM64 en Android · diagnóstico de arranque

Actualización del 21 de diciembre de 2026 para F3-WN-019. El perfil de
diagnóstico instala `dev.prismaemu.app.probe` como **Prisma ARM64**. Usa la
biblioteca JNI local, carece del permiso de Internet y arranca directamente
en la pantalla de prueba. La aplicación habitual conserva su identificador.
Solo la demostración de depuración x86-64 puede usar el equipo de escritorio.

## Qué comprueba

Al pulsar **Ejecutar 3 ciclos**, cada ciclo abre un PE mínimo cuyo código de
salida debe ser 42. Después, el motor comprueba el tamaño y SHA-256 del archivo
oficial x64 de Oh My Posh 30.6.3. Parte del punto de entrada real y ejecuta
18 instrucciones hasta la primera CPUID, excluida. Exige los dos destinos de
salto, los registros finales y todas las escrituras previstas, incluidas las
zonas de guarda intactas. El primer fallo interrumpe la serie.

La pila se inicializa para esta prueba. No hay entorno de proceso de Windows,
Wine ni resolución de importaciones en este APK. El 42 corresponde al control.
El diagnóstico se identifica con `BOOTSTRAP` y `version_command=pending`.
El lanzador experimental con DLL sintéticas puede terminar después de un fallo
de traducción y devolver cero. Esta pantalla no usa ese lanzador.

## Repetir en Ubuntu 22.04 WSL2

Se usaron JDK 17, Gradle 8.9, SDK 35, Build Tools 34.0.0, NDK r29,
Rust estable con el destino `aarch64-linux-android` y QEMU de usuario.
El archivo oficial debe coincidir con
[fixture.lock.json](../../tools/windows-apps/oh-my-posh/fixture.lock.json).
La compilación copia también la licencia al APK. Las rutas siguientes
corresponden al entorno local preparado en este equipo.

```bash
cd ~/prisma
tool="$HOME/.local/opt/prisma-android"
export JAVA_HOME="$tool/java" ANDROID_HOME="$tool/sdk"
export PATH="$JAVA_HOME/bin:$tool/gradle-8.9/bin:$HOME/.cargo/bin:$PATH"
export QEMU_AARCH64="$tool/cross/usr/bin/qemu-aarch64-static"
scripts/prisma-local-run.sh apk-probe bash scripts/build-android-probe.sh \
  "$HOME/prisma-local-artifacts/oh-my-posh.exe"
scripts/prisma-local-run.sh bionic-probe bash scripts/test-android-bionic.sh
```

El segundo comando extrae el invitado del APK y lo ejecuta mediante una
versión de consola compilada para Android y enlazada estáticamente con
Bionic. QEMU ejecuta el código ARM64. La biblioteca compartida del APK, el
puente Java y la pantalla requieren validación aparte en Android. Se altera
un byte de una copia temporal para verificar el rechazo antes de la carga.

## Resultado local

- 166 pruebas Rust y seis pruebas unitarias JVM correctas. El APK debug
  habitual se volvió a compilar sin el ejecutable ni la biblioteca de prueba.
- Tres ciclos correctos en QEMU con glibc y tres con Bionic. El invitado
  alterado se rechazó con `FAILED|stage=fixture` y código 1.
- Firma de depuración, ABI arm64-v8a, activos, símbolos JNI y alineación
  de 16 KiB del APK y segmentos ELF comprobados. La SM-X910 usa páginas de 4 KiB. Falta probar hardware de 16 KiB.
- APK de WSL en `android/app/build/outputs/apk/probe/prisma-arm64-probe.apk`.
  Copia de Windows en la misma carpeta con nombre
  `prisma-arm64-probe-8f1df8ef.apk`. Tamaño de 33 179 549 bytes.
  SHA-256 de esta compilación
  `8f1df8efd6d401ee9311ee5a07f3a783d3df98dfc8b8060e2f68f111428a1f72`.
- Registros en `~/prisma-logs/F3-WN-019-20261221/`. Consultar `arm2.log`,
  `apk2.log`, `bionic3.log` y `regression1.log`, cada uno con su archivo
  `.exit`. Se conservaron los primeros intentos fallidos.

## Verificación en dispositivo

En Windows, comprobar el dispositivo con
`pwsh -NoProfile -File scripts/check-android-arm64.ps1`.
La [Galaxy Tab S9 Ultra](PRUEBA-SM-X910.md) completó nueve ciclos JNI y
ejecutó la versión completa por separado desde la consola de Android.
Para otro dispositivo
ARM64 autorizado con Android 10 o superior, instalar la copia de diagnóstico
y pulsar el botón. La aplicación muestra el resultado de la serie y escribe
un resumen privado. Verificar que la pantalla corresponda a la prueba recién
lanzada antes de consultar el último resumen con ADB.

```powershell
adb -s SERIAL exec-out run-as dev.prismaemu.app.probe cat files/probe-report.txt
```

Para cerrar el objetivo, integrar el cargador y wineserver en el proceso
Android con un prefijo privado. Verificar en el teléfono tres arranques
limpios de `oh-my-posh.exe version` con salida exacta `30.6.3\n`, stderr
capturado, código 0 y cierre completo de procesos, descriptores y mapeos.
El [kit Wine para Linux](PRUEBA-wine-arm64.md) depende de glibc. La prueba
de consola con Bionic cubre el traductor y deja pendiente el port de Wine.
