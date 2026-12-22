# Parrot ARM64 en la SM-X910 · Plasma e Internet

> **Histórico.** Para reanudar en `codex/real-execution`, leer la
> [guía actual](PRISMA-PARROT-X86-SM-X910.md) y el
> [plan de sistema x86-64](../PLAN-PRISMA-PARROT-X86.md).
> `F3-WN-019` se cerró en `f8261441`. Las prioridades de este informe
> corresponden a su fecha. Esperar la señal de Danny para `F3-SYS-000`.

Prueba local del 21 de diciembre de 2026. Paquete de laboratorio
`dev.prismaemu.linux` 0.5 instalado con actualización sobre el perfil
existente. Se verificó la huella de la APK instalada.

```text
1161f4e080333c1662604a4259735a00cfdd1f097737c462b220436c8535986d
```

## Reproducción y alcance

En el entorno anterior, al navegar con Firefox ESR apareció el informe de
fallo de pestaña. Durante la misma sesión con varias aplicaciones abiertas y
APT en curso, Android registró cierres de procesos secundarios, incluido el
servidor de pantalla, con el motivo `Trimming phantom processes`. Había
memoria disponible. Esta reproducción no determina la causa de cada cierre
anterior. En Parrot, curl llegó a google.com y www.google.com con HTTP 200
y verificación TLS satisfactoria.

**Internet** abre una vista de Android desde Prisma, KDE y XFCE. La vista
admite HTTPS en el puerto estándar. No comparte las pestañas, el perfil
ni las extensiones de Firefox. Firefox ESR sigue instalado y su fallo de
pestaña sigue abierto. No se cambiaron las protecciones de Firefox ni el
límite de procesos de Android.

## Verificación en la tableta

| Prueba | Resultado |
| --- | --- |
| Instalación | APT instaló 512 paquetes y después tres utilidades para los enlaces. `dpkg --audit` limpio |
| Plasma 6.3.6 | KWin X11, panel, Konsole, Dolphin y fondo Echo visibles |
| Resolución | 2960 × 1848 y 2960 × 1670 con el teclado en una prueba de ajuste |
| GPU opcional | EGL sobre X11 informó Adreno 740 mediante VirGL, OpenGL 2.1 y OpenGL ES 3.2 |
| Internet en KDE | Google visible, recarga y regreso a Dolphin con los mismos PID de Xvfb, Plasma y Dolphin |
| Presentación | Arrastre de Dolphin tras navegar, 127 muestras de SurfaceFlinger, 60 Hz, p95 16,67 ms |
| Recuperación | Al terminar Xvfb de prueba se liberaron los procesos y apareció la opción Abrir XFCE |
| Internet en XFCE | El icono del navegador abrió Google y conservó Xvfb y xfdesktop al volver |
| Persistencia | Misma huella SHA-256 de PrismaTablet.txt después de actualizar y recuperar |
| Cierre normal | Tras salir de XFCE quedó únicamente la actividad Android bajo el UID de Prisma |

La cadencia mide la superficie Android. No mide cuántos fotogramas nuevos
producen las aplicaciones Linux. En una prueba aislada glxgears informó
VirGL sobre Adreno, mientras que glxinfo falló con X_GetImage. La aplicación
valida EGL únicamente en X11 y conserva el modo software si falla. VirGL
puede iniciar procesos adicionales por cada cliente.

Parrot Core ARM64 usa el núcleo Android mediante PRoot. La selección de
KDE evita el gestor de inicio y usa D-Bus de sesión. Durante la instalación
se informó que el bus de sistema no estaba disponible. No se verificaron
todos los servicios, Vulkan, una transición de red ni el arranque de una
ISO x86. Una interrupción puede perder cambios sin guardar. Borrar los
datos o desinstalar elimina el perfil.

## Pruebas locales en Ubuntu 22.04 WSL2

- `ctest --test-dir core/build` terminó con 1188 casos correctos.
- `core/build/prisma_core_tests --reporter compact '~signal_handler*'`
  terminó con 1181 casos y 7674 comprobaciones.
- En `tools/android/parrot`, `bash -n desktop.sh`, `bash -n build.sh` y
  `python3 -B -m unittest test_bridge test_pack test_web test_graphics`
  terminaron correctamente con 20 pruebas de Python.
- `bash tools/android/parrot/build.sh "$p"` generó la APK con firma de
  desarrollo. Los registros y códigos de salida de plasmaBase, plasmaCore
  y fluidPlasma5 están en `~/prisma-logs/F3-WN-019-20261221/`.
- Evidencia local en `%LOCALAPPDATA%/Prisma/diagnostics/SM-X910-20261221/desktop/`.
  Se conservaron phantom05.txt, plasma55-stats.txt y capturas de la sesión.
