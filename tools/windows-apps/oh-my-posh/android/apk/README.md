# Prisma Wine para Android ARM64

La app de depuración se instala como dev.prismaemu.app.wine y usa los permisos de Android
de esa aplicación. Incluye el invitado de prueba y funciona sin servicio
de escritorio, descarga de componentes ni permiso de Internet. El APK de
pruebas es opcional. Ver [resultados de la tableta](../../../../../docs/HANDOFF/PRUEBA-SM-X910.md).

## Compilación local

Se necesita la compilación privada de [Wine para la consola](../README.md).
Se reutilizan su directorio `work=` y el kit Wine v3. Al preparar el directorio
con [build.sh](../build.sh) para uso exclusivo del APK se puede usar
`/data/local/tmp/prisma.APKbuild` como argumento de construcción. El APK
ignora los intérpretes ELF de la prueba ADB y nunca accede a esa ruta.

Usar Ubuntu 22.04 en el árbol nativo WSL, JDK 17, Gradle 8.9, SDK 35,
Build Tools 34.0.0, NDK 29.0.14206865, el entorno cruzado del README
anterior y la biblioteca JNI del diagnóstico ARM64. La caché local incluye
AndroidX Collection 1.4.4. [offline.gradle](offline.gradle) la selecciona
solo al resolver las pruebas instrumentadas. Ejecutar en serie.

```bash
cd ~/prisma
d=tools/windows-apps/oh-my-posh/android/apk
tool="$HOME/.local/opt/prisma-android"
export JAVA_HOME="$tool/java" ANDROID_HOME="$tool/sdk"
export PATH="$JAVA_HOME/bin:$tool/gradle-8.9/bin:$PATH"
scripts/prisma-local-run.sh wine-apk bash "$d/build-apk.sh" \
  shell/target/tablet-wine.3tu7heTS \
  "$HOME/prisma-local-artifacts/wine-11.14-RbdcnRrH" \
  "$HOME/prisma-local-artifacts/oh-my-posh.exe" \
  shell/target/f3-20261220/pin2/xtajit64.dll \
  shell/target/aarch64-linux-android/debug/libprisma_android.so \
  "$HOME/prisma-logs/wine-apk"
```

El archivo instalable es **prisma-wine.apk**. Gradle genera un APK intermedio
sin la imagen Windows. [assemble.sh](assemble.sh) incorpora la imagen en
flujo, alinea, firma con la clave de depuración y verifica el resultado.
Usar un directorio de salida nuevo por compilación.

## Perfil de compatibilidad

- [native.sh](native.sh) recompila las piezas Unix específicas. Android
  instala los ELF junto a la biblioteca JNI. Los enlaces privados se
  regeneran tras cada actualización. Las DLL de Windows, NLS y licencias se
  extraen en bloques. Un sello identifica el contenido extraído.
- [android_libc.py](android_libc.py) trabaja exclusivamente sobre dos copias
  de Ubuntu libc6-arm64-cross 2.39-0ubuntu8cross1. El paquete de origen tiene
  SHA-256 76547cb8a4d7f057e23dcade45a17fc0f3d5c2fa0d3ff125bca56f7c4ecd7a07.
  Verifica ambas huellas ELF y las instrucciones antes de deshabilitar
  solicitudes opcionales de lista robusta, rseq y clone3 en esas copias.
  El cargador inicial recibió SIGSYS en set_robust_list. La adaptación
  devuelve ENOSYS localmente y conserva la política de Android. No contar
  con recuperación de mutex robustos entre procesos. Una versión diferente
  de glibc requiere revisar el perfil y sus pruebas.
- [runtime.patch](runtime.patch) resuelve las rutas de instalación privadas.
  El perfil sin red no enumera interfaces ni se suscribe a cambios de ruta.
  Una CPU por sesión, un prefijo nuevo por ciclo y un canal Unix privado
  por arranque. El supervisor espera al invitado y al servidor.
- Solo para pruebas locales con ejecutables de confianza. Wine comparte
  los derechos de la app. La unidad C se descarta y no hay escritorio,
  instaladores gráficos, entradas interactivas ni soporte de programas de
  32 bits. Revisar licencias, fuentes correspondientes, firma y distribución
  antes de entregar compilaciones a terceros.

## Validación instrumentada

Con el propietario de la tableta activo, instalar también tests.apk
firmado con la misma clave. Desde PowerShell usar la serie autorizada.

```powershell
$target = 'dev.prismaemu.app.wine.test/dev.prismaemu.app.WineTest'
& $adb -s $serial shell am instrument -w --user 0 -e mode cycles $target
```

La prueba llama a WineRunner dentro del proceso de la app. Exigir
INSTRUMENTATION_CODE igual a -1. Guardar en binario el archivo report.txt
y las salidas de cada ciclo en files, antes de otra prueba. En WSL ejecutar
`python3 -B verify.py DIRECTORIO`. Comprobar también la ausencia de prefijo
y procesos residuales con el UID de la app. Los otros modos son cmd,
cancel y file. Este último vuelve a importar el ejecutable de prueba por
el mismo lector que usa el selector y pasa version como argumento literal.

El APK de pruebas incorpora un [invitado x64 independiente](console.c)
compilado con Clang, llvm-dlltool y lld-link 17. El modo failure comprueba
el mensaje de error y el código 7. El modo console exige la salida
PRISMA X64! y código 0. Ambos usan el lector de importación de la app.

## Ventana GDI experimental

[Prueba de pantalla y límites](../../../../../docs/HANDOFF/VENTANAS-SM-X910.md).
[window-guest.sh](window-guest.sh) compila un invitado GUI x64 en assets.
El selector clasifica el subsistema del PE. Solo una ejecución gráfica
activa la ruta de presentación de [win32u](display.patch).
El [puente](prisma_display.h) entrega la superficie DIB de 32 bits al proceso
Android con una sustitución atómica en el prefijo. La cabecera GDI1 contiene
el HWND, las dimensiones y el desplazamiento del cliente. WineDisplay valida
el tamaño, convierte BGRX a ARGB y acota la cola de entrada a 16 eventos.
El hilo propietario de la ventana recibe el clic o WM_CLOSE. El modo window
de WineTest comprueba el recorrido de ida y vuelta y la eliminación del
prefijo. Este perfil no requiere servidor X externo.
