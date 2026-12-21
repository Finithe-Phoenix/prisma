# Prueba de Prisma Wine y Prisma Linux en la SM-X910

21 de diciembre de 2026, Android 17, ARM64, usuario propietario.
Este registro complementa el [plan](PLAN-aplicaciones-y-escritorios-SM-X910.md).
Las pruebas se hicieron con la tableta conectada por ADB.

## Uso

- En **Prisma Wine**, mantener pulsado el icono de Android para ver CMD
  y Prisma Pixels. Dentro de la aplicación, **Fijar en Inicio** solicita
  confirmación al lanzador para CMD, Pixels o el EXE seleccionado.
  Un segundo acceso durante una sesión conserva el programa activo.
- En **Prisma Linux**, esperar al indicador de Bash, pulsar **Escritorio XFCE**
  y abrir **Archivos**, **Editor** o **Terminal**. También se puede acceder
  desde **Abrir Parrot** en Prisma Wine. Guardar antes de cerrar el escritorio.
- Para intercambiar archivos, guardar en `~/Compartido` o `C:\Compartido`,
  cerrar los documentos y pulsar **Sincronizar documentos** en Prisma Wine.
  Se copian archivos de hasta 128 KiB, con un máximo de 128 entradas. Evitar
  subcarpetas, enlaces y nombres que solo difieran en el uso de mayúsculas.
  Se admiten letras, cifras, espacios, puntos, guion y guion bajo.
- Si ambos lados han cambiado, la aplicación omite ese archivo y muestra el
  nombre. Renombrar una versión antes de volver a sincronizar. Borrar de un
  solo lado provoca que reaparezca la otra copia. Este intercambio es manual,
  sin carpeta pública de Android ni sincronización en la nube.

## Artefactos locales

| APK depurable | SHA-256 comprobado en la tableta |
|---|---|
| prisma-linux-bc0bf954.apk | `bc0bf9547684644fa142d7b89fa596436d5399e74abc6e3f61905b4fe19938e3` |
| prisma-wine-shared-a9106ab5.apk | `a9106ab5af708306661d775a7d002dae7deecdc39d63e2e7acc19572ebe29c97` |

Las copias están en `android/app/build/outputs/apk/linux` y
`android/app/build/outputs/apk/wine` del equipo Windows. Conservar las claves
para futuras actualizaciones. La versión de Linux incluye Parrot Core 7.5 y
el motor. XFCE, Mousepad, Thunar, las fuentes y el idioma se instalan en
el perfil por APT. La versión de Wine sigue sin permiso de Internet.
Consultar [Linux](../../tools/android/parrot/README.md) y
[Wine](../../tools/windows-apps/oh-my-posh/android/apk/README.md).

## Resultados

1. Tras cerrar CMD con permiso, el supervisor devolvió código 0. Se exportó
   el perfil diario con ADB, se restauró en una carpeta privada nueva en WSL
   y se comprobaron los 902 archivos normales. El lector valida las dos
   unidades conocidas y omite los enlaces, que WineRunner vuelve a generar.
   No se sustituyó el perfil diario. Falta probar el arranque desde la copia.
2. Se comprobaron las órdenes de los accesos directos mediante intents
   dirigidos a la actividad con los identificadores registrados. La
   confirmación de fijar iconos en Inicio queda a cargo del usuario.
3. Se verificaron el manifiesto OCI ARM64, las dos capas y las dependencias
   nativas. Se instaló Parrot en un UID propio sin root de Android. Se
   comprobó el primer arranque automático de la base desde un APK de prueba
   con identidad independiente, luego se retiró ese paquete.
4. El primer intento de APT falló al crear un enlace duro. Se activó
   `--link2symlink`, se recuperó con `dpkg --configure -a`, se completó la
   instalación y `dpkg --audit` volvió al prompt sin informar problemas.
   XFCE se instaló por órdenes de Bash en la tableta. El botón que agrupa
   la instalación no se ensayó de principio a fin en un segundo perfil.
5. El panel incluido por Parrot requería complementos ausentes. Se aisló la
   configuración de XFCE y se usó su panel predeterminado. En el escritorio
   de 1280 × 800 se probaron Thunar, Mousepad y XFCE Terminal. Se generó
   la configuración regional es_MX.UTF-8.
6. Con el teclado de prueba de ADB se reprodujo que Enter accionaba un
   botón de Android. Tras corregir el foco, se escribió un documento de dos
   líneas en Mousepad y se guardó con Ctrl+S y Enter. El archivo pasó a CMD,
   donde se leyó y se copió de vuelta. Se comprobó en Bash y en XFCE Terminal.
   Ambos archivos tenían SHA-256
   `2bc143c3ab199ec5033c2e6f7deb3fefed10c71b4e6e6443e891dc0402081a24`.
   Una segunda prueba creó dos versiones distintas de un nombre nuevo.
   El sincronizador omitió el conflicto y conservó ambos contenidos.

## Reproducibilidad y límites

Los registros de compilación y los códigos de salida están bajo
`~/prisma-logs/F3-WN-019-20261221` en Ubuntu 22.04. Los nombres siguientes
identifican los archivos `.log` y `.exit`. Se conservó la primera salida
fallida de cada ciclo de compilación.

| Comprobación | Registro | Resultado |
|---|---|---|
| `ctest --test-dir core/build` previo | deskBase | 1188 pruebas, código 0 |
| Gradle offline, assembleDebug, testDebugUnitTest y assembleDebugAndroidTest | desktopGradle3 | 16 pruebas JUnit, código 0 |
| Empaquetado y firma de Wine | desktopSign3 | Código 0 |
| Imagen Linux y firma | linuxPack1 y linuxCompanion10 | Código 0 |
| Primera extracción en perfil separado | linuxProvisionQA2 | Código 0 y Bash en la tableta |
| `core/build/prisma_core_tests --reporter compact '~signal_handler*'` | desktopCore | 1181 casos, 7674 aserciones, código 0 |
| Python de Wine y copia de seguridad | desktop/python-tests.log | 5 pruebas, código 0 |
| Python de capas OCI | desktop/linux-pack-tests.log | 4 pruebas, código 0 |

El primer Gradle falló por saltos de línea literales y el primer javac por
la ausencia de los stubs de lambdas. Se corrigieron ambos. El primer lector
de copias contaba dos bloques finales después de que tarfile leyera el
primero. Se corrigió y se verificó el rechazo de archivos truncados. AAPT
transformaba el nombre del archivo comprimido. Ahora se compara la imagen
empaquetada con la original antes de firmar. El APK de verificación se retiró.

Evidencia del dispositivo en
`%LOCALAPPDATA%\Prisma\diagnostics\SM-X910-20261221\desktop`.
Los modos instrumentados `persistent` y `window` devolvieron
`INSTRUMENTATION_CODE: -1` en el APK Wine final. Las ejecuciones de
`wine-cycles.txt` completaron 10 pruebas de CMD y 10 de Pixels. Cada
una reutilizó el perfil, confirmó el cierre y dejó solo la app Android.
No se midió el rendimiento de Wine con afinidad ampliada.

La primera medición de XFCE mostró 409521 KiB de PSS con el escritorio
activo en el ciclo 1 y 478380 KiB en el ciclo 10. Se sustituyó el búfer
directo por un arreglo gestionado y se liberó el bitmap explícitamente al
cerrar. Las lecturas suman los procesos del UID que devolvieron PSS en
`dumpsys meminfo`. No equivalen a una prueba de fugas.

En la compilación final, `xfce-final-cycles.txt` registra diez aperturas
y cierres, sin diálogos de complementos. Después de cada cierre quedaron
los cuatro procesos correspondientes a la app, el supervisor, la terminal
y Bash. Tras salir de Bash quedó solo el proceso Android. El estado térmico
informado al final fue 0.

| Ciclo | PSS con XFCE y Thunar, 18 procesos | PSS después de cerrar XFCE, 4 procesos |
|---|---|---|
| 1 | 225652 KiB | 104221 KiB |
| 5 | 242997 KiB | 102608 KiB |
| 10 | 244671 KiB | 102931 KiB |

La medición incluye el cambio a dibujo por software y la liberación explícita
del bitmap. No permite atribuir el resultado a un único cambio. La prueba
del editor, Ctrl+S, Enter y comandos en terminal gráfica precede a ese ajuste.
Se volvieron a verificar el escritorio, el explorador y la sincronización sin
cambios pendientes después de actualizar.

## Pendientes

- Confirmar anclaje con el lanzador Samsung, probar un EXE externo de
  escritorio, varias ventanas Windows, instalación y reversión por programa.
  La vista Wine mantiene una sola sesión activa.
- Probar una aplicación Linux con ventana propia desde Android y conservar
  el estado al pasar de esa ventana al escritorio. Actualmente Linux ofrece
  un acceso al escritorio completo y aplicaciones dentro de XFCE.
- Ampliar la entrada de texto, botones de ratón, S Pen y audio. El escritorio
  usa una superficie XWD fija y un intervalo mínimo de 85 ms. Sin GPU
  acelerada en el invitado ni validación de vídeo.
- Validar monitor y DeX con periféricos, desconexión física del cable,
  reinicio de Android y 30 minutos de uso térmico sostenido en batería.
- Extender el respaldo a Linux y verificar recuperación completa desde
  Android. Faltan integración con el selector de carpetas, clonación de
  entornos, Ubuntu, Debian y evaluación de VM con kernel propio.
