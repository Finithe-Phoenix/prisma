# Prisma en Galaxy Tab S9 Ultra · 21 de diciembre de 2026

Se verificó una Samsung SM-X910 mediante ADB autorizado, Android 17, API 37,
ARM64 y páginas de 4096 bytes. La tableta ejecutó la traducción. Windows
controló las pruebas por USB y WSL compiló y revisó la evidencia.

## Dos rutas con distinto alcance

| Ruta | Qué se comprobó | Límite |
|---|---|---|
| [APK de diagnóstico](PRUEBA-android-arm64.md) | Tres arranques en frío y tres ciclos JNI por arranque. En cada ciclo, el PE de control salió con 42 y el invitado oficial llegó al punto anterior a CPUID. | Son 18 instrucciones del invitado. El botón todavía no inicia Wine. |
| [Consola de Android](../../tools/windows-apps/oh-my-posh/android/README.md) | Wine 11.14 ARM64 y el proveedor de Prisma ejecutaron el comando x64 completo en la tableta. | El usuario de ADB inició el proceso con glibc privada. Falta integrarlo con la identidad y los permisos del APK. |

El APK firmado para depuración tiene SHA-256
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

F3-WN-019 conserva el requisito de ejecución completa desde la app.
El siguiente paso es ofrecer desde el APK un proceso con bibliotecas
empaquetadas, directorio privado y control de cancelación. Se debe repetir
la prueba con el UID real de la app, recuperar ambos canales y verificar el
cierre sin depender de ADB para iniciar Wine. La ruta ADB queda como control.
