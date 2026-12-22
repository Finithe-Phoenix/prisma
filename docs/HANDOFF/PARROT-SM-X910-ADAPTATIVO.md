# Parrot adaptativo en la Galaxy Tab S9 Ultra

F3-LX-003, 21 de diciembre de 2026. Compilación local 0.4-lab instalada
en una SM-X910 con el mismo perfil y la misma firma de desarrollo.
SHA-256 verificado del APK de Linux

```text
undefined
```

## Resultados de la tableta

| Escenario | Resultado |
| --- | --- |
| Pantalla horizontal | 2960 × 1848 en Android y en RandR |
| Pantalla vertical | 1848 × 2960 con la misma sesión |
| Teclado Samsung dividido | 2960 × 1005 y vuelta a 2960 × 1848 |
| Geany con teclado | La ventana de 1800 × 1200 se ajustó a 2960 × 776 entre los paneles |
| Escritura real | Seis teclas de «prisma» y un Enter, segunda línea presente |
| Cambio de tarea | Se conservaron Xvfb y Geany al abrir NetSurf y regresar |
| Inicio de Android | Cinco accesos dinámicos registrados, sin fijar iconos por el usuario |
| Memoria con Geany y NetSurf | 670836 KiB de PSS en 23 procesos de la aplicación |
| Actualización | Misma huella del archivo de prueba PrismaTablet.txt |
| Paquetes nuevos | NetSurf GTK, xfce4-appfinder y wmctrl, dpkg sin pendientes |

En la compilación final fluidNative5 se arrastró Geany con un gesto de 4800 ms. X11 pasó de la posición
(243, 208) a (953, 444). Las 127 muestras recientes de la superficie
BLAST del visor con SurfaceFlinger dieron 60,0 cuadros/s, intervalo
mediano de 16,67 ms y percentil 95 de 16,67 ms. Es cadencia de presentación
durante esa prueba. El resultado depende de la carga de cada aplicación.
El servidor Xvfb sigue dibujando por software. El visor usa OpenGL ES.

Durante el ensayo se verificó la actividad de Android cada minuto.
Ambas ventanas solicitan mantener encendida la pantalla mientras están
visibles. El tiempo de suspensión del sistema se mantuvo en 600000 ms.
Se restauraron la rotación automática y la preferencia de giro originales.

En fluidNative5 se corrigió la actualización del selector de resolución
al finalizar la sesión. La compilación previa dejaba el control deshabilitado
al regresar al inicio antes de que Xvfb terminara de cerrar.
Se comprobó el selector habilitado, el botón de apertura y la recuperación
de 2960 × 1848 al abrir de nuevo.

El navegador probado fue NetSurf con contenido local y su página de inicio.
Firefox ESR continúa pendiente. Este avance cubre el entorno ARM64 y XFCE.
Los accesos de Android reutilizan ventanas dentro de la misma sesión de Linux.
El arranque de la ISO x86 y la aceleración 3D del invitado quedan fuera
de las capacidades verificadas.

## Verificación técnica

En Ubuntu 22.04 WSL2, desde el repositorio nativo, terminaron con código 0

- `ctest --test-dir core/build` con 1188 casos.
- `core/build/prisma_core_tests --reporter compact '~signal_handler*'`
  con 1181 casos y 7674 aserciones.
- `python3 -B -m unittest test_pack test_bridge` con 15 casos en
  `tools/android/parrot`. También pasaron `bash -n` para los dos scripts.
- `bash tools/android/parrot/build.sh "$p"` con firma y validación del APK.
- `adb install --no-incremental --user 0 -r` conservó el perfil.

Los registros locales de nativeBase, nativeCore, nativeTests, fluidNative4 y fluidNative5
están en `~/prisma-logs/F3-WN-019-20261221/`. Las muestras de
`verified-04-2960-stats.txt`, la actividad y las capturas residen en
`%LOCALAPPDATA%/Prisma/diagnostics/SM-X910-20261221/desktop/`.
