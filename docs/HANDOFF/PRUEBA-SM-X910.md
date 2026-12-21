# Prisma en Galaxy Tab S9 Ultra · 21 de diciembre de 2026

Se verificó una Samsung SM-X910 mediante ADB autorizado, Android 17, API 37,
ARM64 y páginas de 4096 bytes. La tableta ejecutó la traducción. Windows
controló las pruebas por USB y WSL compiló y revisó la evidencia.

La [prueba gráfica posterior](VENTANAS-SM-X910.md) cubre el selector, los
controles táctiles y el cierre de una ventana Win32.

## Tres rutas con distinto alcance

| Ruta | Qué se comprobó | Límite |
|---|---|---|
| [APK de diagnóstico](PRUEBA-android-arm64.md) | Tres arranques en frío y tres ciclos JNI por arranque. En cada ciclo, el PE de control salió con 42 y el invitado oficial llegó al punto anterior a CPUID. | Son 18 instrucciones del invitado. El botón todavía no inicia Wine. |
| [Consola de Android](../../tools/windows-apps/oh-my-posh/android/README.md) | Wine 11.14 ARM64 y el proveedor de Prisma ejecutaron el comando x64 completo en la tableta. | El usuario de ADB inició el proceso con glibc privada. Esta ruta se conserva como control. |
| [Prisma Wine](../../tools/windows-apps/oh-my-posh/android/apk/README.md) | El APK ejecutó el comando completo bajo su UID de Android en tres prefijos nuevos. | Consola local sin red, con una CPU. El selector visual queda por verificar. |

El APK de diagnóstico firmado para depuración tiene SHA-256
`8f1df8efd6d401ee9311ee5a07f3a783d3df98dfc8b8060e2f68f111428a1f72`.
Android informó tiempos de inicio de 621, 464 y 420 ms. La memoria PSS
después de cada serie fue de 192380, 193073 y 192259 KiB. Son muestras
puntuales de la app. No representan la memoria máxima de Wine. Los registros
`post1.log`, `post2.log` y `post3.log` muestran tres PID diferentes.

## Consola de Windows x64

Cada ciclo recibe un prefijo nuevo. Se compara el ejecutable y el proveedor
antes de lanzar el invitado, se comprueba que Wine cargue la DLL nativa y
se exige exactamente `30.6.3` seguido de LF en stdout. Se guardan stdout y
stderr por separado. El proceso y el servidor deben salir con código cero.
El control final espera a que se libere el bloqueo y comprueba que no siga
visible ningún proceso de Wine de ese prefijo. El recuento de descriptores
y mapas en cero se deduce de la ausencia de procesos visibles de la sesión.
No constituye un análisis de fugas dentro de un proceso de larga duración.

| Serie | Ciclo 1 | Ciclo 2 | Ciclo 3 |
|---|---:|---:|---:|
| Primera serie completa, sin afinidad explícita | 40,29 s | 45,17 s | 42,48 s |
| Reconstrucción, CPU 4 | 42,04 s | 42,13 s | 41,59 s |

Los tiempos incluyen el arranque de la sesión de consola y su cierre. Se
excluye la inicialización previa del prefijo. Son mediciones de diagnóstico.

- Invitado oficial Oh My Posh 30.6.3 x64 con SHA-256
  `770c11d133ce635f2412aeb0c1cdd6dd679021eda68beb51213848d8a5c863f6`.
- Proveedor ARM64EC de Prisma con las 20 exportaciones verificadas y SHA-256
  `138a77938597b43e1c305de598a2b3ccbfe735c5c492bdd02b6a83d1c1b94e86`.
- [Kit v3](PRUEBA-wine-arm64.md) con SHA-256
  `d1a728b1ac28146fe36814b46f1f2c3ed619d98258bf8bcd34d7692dc44a6ad5`.
- Paquete adicional de la reconstrucción con SHA-256
  `e9f9fb67c5a5e49883698eaaacf672b92446bb185272243bf7c73b13e460777e`.
  Las rutas del intérprete ELF dependen del directorio temporal de la prueba.
  Los hashes efectivos de las bibliotecas están en `runtime.sha256`.

## Fallos y recuperación

1. El servidor convencional no pudo crear un socket de archivo desde ADB.
   La variante de prueba hereda un par de sockets privados y no expone
   un servicio de red. Para las secciones PE usa memoria privada durante
   la carga y conserva la asignación final de permisos. SELinux siguió activo.
2. El primer intento que imprimió la versión salió con 139. El registro
   indicó que faltaba libgcc_s para cerrar hilos. Se añadió esa biblioteca.
   Otro intento devolvió cero con un error de winebth en stderr y se rechazó.
   La configuración de consola omite el controlador Bluetooth de Wine.
3. La cancelación simultánea del servidor y el cliente dejó servicios
   auxiliares de Wine. Se confirmó la propiedad antes de cerrarlos. El
   supervisor ahora separa los grupos de procesos y solicita primero el
   cierre del cliente. El servidor dispone de tiempo para retirar los servicios.
4. Una recuperación posterior sin afinidad salió con 139 incluso con libgcc_s
   presente. La causa de esa salida intermitente sigue abierta. Con el perfil
   de un núcleo, el archivo ausente devolvió 53, la cancelación devolvió 124
   y la ejecución siguiente en el mismo prefijo devolvió 0 con la versión
   esperada. Se verificó el cierre en cada paso. La afinidad es una medida
   experimental de esta consola, sin cambios globales en la tableta.

Los registros de inicialización de Wine contienen errores de funciones no
disponibles, entre ellas ventanas, Vulkan y OLE. Se conservan por separado.
El comando de versión debe superar el control de stderr sin líneas de error.
Las ventanas, los servicios de escritorio y la compatibilidad general con
otros programas todavía requieren pruebas.

## Evidencia y siguiente paso

Los resultados locales se encuentran en
`%LOCALAPPDATA%\Prisma\diagnostics\SM-X910-20261221`.
La primera serie está en `results.tAwdQQFK`, la reconstrucción en
`results.lPTiwhFk` y las recuperaciones en `results.aRKAwmAM` y `results.42zZGCBX`. Se conservaron
también los intentos fallidos. En WSL, consultar
`~/prisma-logs/F3-WN-019-20261221/` para la compilación y sus códigos.
El validador de host rechazó doce alteraciones de cada serie. Tras la
verificación se retiraron las dos carpetas temporales de la tableta y se
comprobó que el APK de diagnóstico siguiera instalado. El espacio disponible
volvió a 97 GiB según la lectura redondeada de Android.

## Ejecución desde el APK · F3-WN-019

Se instaló **Prisma Wine** en el perfil 0 de la misma SM-X910. El APK
de depuración dev.prismaemu.app.wine tiene 640647542 bytes y SHA-256
`d3ebdf85383a25eb3e64d4a92c93a00dafca9caccdf0cdb52c4c2d4829190e9b`.
El paquete incorpora Wine 11.14, glibc, el proveedor y el ejecutable
oficial anteriores. Se comprobó que la DLL conserva 20 exportaciones.
La imagen comprimida contiene 2143 entradas y ocupa 605596681 bytes.
Su SHA-256 es
`a808cdbde168871463f26b7d8b31f1f0c4af3853c42176c795654e407f3a2cdd`.

Se forzó una extracción nueva desde la aplicación. Android Instrumentation
llamó al mismo WineRunner de los botones. El supervisor, el servidor y el
invitado se observaron bajo el UID 10449 de la app. ADB instaló, activó la
prueba y recuperó los resultados. El perfil de ejecución no depende de
un servidor, directorio ni comando de Wine en el PC. La pantalla estaba
bloqueada. Queda por probar la interacción táctil con el selector y los
botones con el cable desconectado.

| Ciclo | Preparación de C en ms | Comando en ms | Comprobación de cierre en ms |
|---|---:|---:|---:|
| 1 | 12279 | 41587 | 110 |
| 2 | 11758 | 41571 | 106 |
| 3 | 11772 | 41572 | 107 |

Cada ciclo pasó el control JNI con salida 42, cargó xtajit64 nativo,
produjo exactamente 30.6.3 y LF, y terminó con códigos 0 del invitado,
servidor y espera del bloqueo. Se compararon las huellas del EXE y de la
DLL antes y después. El validador independiente de WSL confirmó la serie.
Al terminar no había prefijo ni procesos visibles con el UID de la app.

- Una cancelación durante wineboot devolvió 143 del invitado y 0 del
  servidor. El supervisor cerró en 8230 ms contando desde el lanzamiento.
- El lector de importación copió el Oh My Posh incluido y lo ejecutó como
  program.exe con el argumento version. Devolvió 30.6.3 y código 0.
- cmd.exe /c ver informó Microsoft Windows 10.0.19045 en 1013 ms tras
  preparar el prefijo. Es la versión que expone Wine.
- Un [EXE independiente](../../tools/windows-apps/oh-my-posh/android/apk/console.c)
  emitió PRISMA FAIL en stderr y terminó con código 7. El servidor salió
  con 0. La siguiente ejecución emitió PRISMA X64! en stdout y terminó
  con código 0 en 909 ms, más 11659 ms de inicialización.
- Se retiró el paquete de instrumentación y se verificó la huella del APK
  instalado. Se conservan Prisma Wine y el diagnóstico original.

El primer intento falló con SIGSYS en la llamada 99 de glibc. Una segunda
prueba produjo la versión correcta pero detectó errores al consultar
interfaces de red. El [perfil local](../../tools/windows-apps/oh-my-posh/android/apk/README.md)
adapta la biblioteca del APK y desactiva estas consultas. No se modificó
la política del dispositivo. Se mantienen los avisos de inicialización
por servicios sin soporte y la restricción experimental a una CPU.

La evidencia de dispositivos se conserva bajo la subcarpeta wine del
directorio de diagnósticos anterior. En WSL, apkg2.log y apks2.log guardan
la compilación, las nueve pruebas unitarias, el empaquetado y la firma.
La carpeta apk/cycles contiene el informe y los dos canales sin convertir.
