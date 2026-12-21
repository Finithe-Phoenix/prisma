# Parrot en la Galaxy Tab S9 Ultra

Ensayo local F3-LX-002 del 21 de diciembre de 2026. El paquete de desarrollo
`dev.prismaemu.linux` 0.2-lab se actualizó sin desinstalar el perfil anterior.
El SHA-256 del APK instalado y del archivo local coincide.

```text
56f082dfa109ea54a99bbbe2d4a393398699b2326217cf97ad5f8eabd4929c1a
```

## Alcance

Parrot 7.5 ARM64 comparte el kernel de Android mediante PRoot. XFCE usa
el tema Echo y el fondo de Parrot. Se eligió este escritorio para limitar
el trabajo gráfico por cuadro. La ISO de escritorio x86 usa otra arquitectura.
La configuración ensayada no incluye el arranque de la ISO, Plasma, los
servicios de un sistema con kernel propio ni el catálogo completo de la ISO.

## Resultados

| Prueba | Resultado |
| --- | --- |
| CTest de referencia | 1188 casos correctos |
| Core con filtro de señales | 1181 casos y 7674 aserciones correctas |
| Empaquetado y protocolo | 8 casos correctos |
| Actualización del APK | Perfil conservado, archivo PrismaTablet.txt presente |
| APT en el dispositivo | 238 paquetes instalados, auditoría dpkg limpia |
| Ventanas de escritorio | Thunar, Geany, Writer, Calc, Impress y Terminal |
| Entrada por el puente | Texto, un Return y lectura de la marca esperada en disco |
| Ciclos del APK instrumentado | Dos aperturas y cierres, segunda con Geany |
| Cierre de las pruebas | Cero procesos del UID de la aplicación |

La terminal se probó a 1920 × 1200. Se verificaron las ventanas de las
aplicaciones con X11 a 1280 × 800. El lanzamiento de Office usa soffice.bin
y admite un reinicio del perfil con código 81. El instalador Debian intenta
consultar entradas de procfs que Android restringe. Al cerrar la prueba
conjunta de Calc e Impress hubo un diagnóstico de desconexión de X11.
Queda pendiente comprobar el guardado y la reapertura de documentos de
Office. La aparición de una ventana no prueba ese flujo.

## Rendimiento

El visor anterior presentó 11,12 cuadros/s en 126 muestras de SurfaceFlinger.
En una pantalla X11 de prueba se enviaron 15 movimientos con el cliente
anterior y 150 con el puente persistente. El promedio por movimiento fue
40,010 ms y 0,741 ms respectivamente, con XSync al final de cada lote y
verificación de la posición final. Son tiempos de procesamiento del puntero.

La prueba de la Adreno 740 usó el visor real, un archivo XWD por resolución
y una superficie EGL fuera de pantalla a 2960 × 1848. Tras 10 cuadros de
calentamiento se midieron 100 lecturas, cargas, dibujos y esperas glFinish
por modo. Se leyó una línea de píxeles y se comprobó que contenía color.

| Entrada | Mediana | Percentil 95 |
| --- | ---: | ---: |
| 1280 × 800 | 7,64 ms | 11,68 ms |
| 1920 × 1200 | 9,53 ms | 16,52 ms |

El ensayo excluye la composición de Android y el tiempo que tarda una
aplicación de Linux en generar contenido nuevo. El bloqueo de la tableta
impidió medir los cuadros presentados después de actualizar. Con la pantalla
desbloqueada falta medir SurfaceFlinger durante un arrastre sostenido,
probar el teclado virtual, el lápiz y el desplazamiento con dos dedos.

## Límites y registros

Firefox ESR abrió una ventana tras habilitar memoria compartida privada.
El contenido de la pestaña falló dos veces. Se mantuvieron las protecciones
del navegador y se eligió Geany para el acceso directo. La instalación
adicional de NetSurf y xfce4-appfinder falló por resolución DNS en la
tableta. El perfil dispone del menú Whisker. La instalación inicial se hizo
por APT. Falta probar el botón de instalación en un perfil vacío.
Para recuperar la configuración regional en este perfil se usó
`localedef --no-archive -i es_MX -f UTF-8 es_MX.UTF-8` tras un fallo de
localedef con el archivo de idiomas compartido.

Los registros locales están en `~/prisma-logs/F3-WN-019-20261221/`.
Los pasos fluidBase, fluidCore, fluid4, fluidUi2 y fluidUi3 terminaron
con código 0. La primera compilación de la instrumentación fluidUi terminó
con 1 por un nombre ambiguo de Process. El directorio desktop/qa-ui
conserva el ensayo auxiliar. Las capturas y registros del dispositivo se
guardaron en `%LOCALAPPDATA%/Prisma/diagnostics/SM-X910-20261221/desktop`.
El paquete de instrumentación se retiró después de las pruebas.
