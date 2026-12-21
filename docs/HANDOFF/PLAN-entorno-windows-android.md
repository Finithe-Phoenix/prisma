# Prisma · Un entorno de aplicaciones Windows en Android

Propuesta del 20 de diciembre de 2026. La referencia de producto es la facilidad
de abrir una aplicación desde un espacio administrado, como plantea Danny al
mencionar GBox. El motor seguirá siendo Prisma con Wine. La primera entrega
debe funcionar localmente y sin que el usuario configure Wine a mano.

## La experiencia que queremos demostrar

Una persona abre Prisma, crea el espacio «Trabajo» e importa un programa. Ve
qué arquitectura requiere, cuánto espacio necesita y qué carpetas podrá usar.
Cuando termina la instalación aparece el icono de la aplicación. Puede abrirla
desde Prisma o desde un acceso directo de Android, guardar un documento, salir,
reiniciar el teléfono y encontrarlo de nuevo. Si una actualización falla, puede
volver a la versión que funcionaba conservando sus documentos.

Dos formas de uso comparten los mismos datos y programas.

- **Aplicación directa** abre una ventana a pantalla completa. Es la vista
  inicial para teléfonos. Incluye teclado, ratón táctil y volver a Android.
- **Escritorio** reúne lanzador, archivos, barra de tareas y varias ventanas.
  Se habilita después de probar dos aplicaciones gráficas y medir la memoria
  en hardware. En tableta o monitor externo admite ratón y teclado físicos.

El primer objetivo técnico es compatibilidad Win32 x64 en Android ARM64.
El alcance no incluye arrancar el kernel de Windows ni prometer compatibilidad
universal. Si se requiere instalar y arrancar una imagen de Windows con su
kernel, hay que evaluar una máquina virtual como proyecto separado. Esa decisión
cambiaría el consumo de memoria, la distribución y los criterios de prueba.

## Punto de partida comprobado

La [Galaxy Tab S9 Ultra](PRUEBA-SM-X910.md) ya ejecutó el arranque parcial
desde el APK y el comando completo vía Wine en la consola de Android.
Falta unir ambos recorridos en la app y resolver el fallo intermitente al
salir después de una cancelación sin afinidad de CPU.

| Área | Evidencia actual | Trabajo pendiente |
|---|---|---|
| Motor | [Tres ciclos de Oh My Posh](PLAN-cierre-2026-12-19.md#tres-ciclos-locales-verificados) con código 0 en QEMU ARM64. Wine 11.14 tiene ahora un artefacto local v3 verificado. | Probar la integración real del APK y medirla en dispositivo. |
| Lanzamiento | [El puente JNI](../../shell/orchestrator/src/jni_bridge.rs) carga un PE y crea módulos sintéticos. [ConsoleSession](../../shell/orchestrator/src/console_session.rs) ya administra procesos y tuberías. | Conectar una sesión de Wine real al ciclo de vida de Android y gestionar todo el árbol de procesos. |
| Espacios | [ContainerStore](../../android/app/src/main/java/dev/prismaemu/app/ContainerStore.kt) contiene ejemplos en memoria. [Container](../../shell/orchestrator/src/container.rs) crea directorios y guarda configuración. | Reemplazar la instalación simulada y los métodos de arranque y parada pendientes. |
| Archivos | [El importador](../../android/app/src/main/java/dev/prismaemu/app/PrismaDashboard.kt) copia el archivo elegido a `drive_c/program.exe` y pide ejecutarlo. | Evitar que una segunda importación sobrescriba la primera. Separar importar, instalar y abrir. |
| Ventanas | [DemoHub](../../android/app/src/main/java/dev/prismaemu/app/DemoHub.kt) distingue las simulaciones de la prueba del traductor. El [Dockerfile de Wine](../../docker/Dockerfile.wine-arm64) deshabilita X, Wayland, OpenGL, Vulkan y las principales salidas de audio. | Crear un perfil gráfico verificable conservando la variante de consola para diagnóstico. |

Estas evidencias tienen prioridad sobre las casillas históricas de ROADMAP.
El plan conserva el orden de [BACKLOG](../BACKLOG.md). Hasta cerrar
`F3-WN-019`, las etapas siguientes se mantienen como propuestas.

## Orden de implementación y criterios de salida

### 1. Ejecutar en el teléfono · F3-WN-019

1. Verificar arquitectura del dispositivo y del APK, tamaño de página, espacio,
   memoria y versión de Android. Conservar hashes de Wine, DLL, APK y programa.
2. Resolver la diferencia de entorno. El ELF actual pide
   `/lib/ld-linux-aarch64.so.1` y Wine usa `/tmp` para sockets. Probar el
   paquete en un entorno ARM64 glibc disponible como diagnóstico. Para la
   app, validar un proceso Android que pueda cargar el runtime desde el APK
   y usar rutas privadas. Comparar el coste de integrar glibc con el de
   portar el cargador y las dependencias necesarias a Bionic. Documentar la
   elección con un ejecutable mínimo, arranque de servidor y limpieza.
3. En el APK, hacer que la misma acción del usuario ejecute primero la carga
   mínima, después `oh-my-posh.exe version`. La ruta de prueba debe identificar
   el motor local y rechazar resultados de ejemplos o del worker de escritorio.
4. Exigir tres prefijos nuevos, `30.6.3` con salto de línea, salida 0,
   ambos canales, DLL nativa, 20 exportaciones y ninguna sesión residual.
   Medir también cancelación, fallo del invitado y recuperación.

**Salida** — evidencia en Android ARM64 físico siguiendo los
[niveles de compatibilidad](../COMPATIBILITY_TARGETS.md). Un ensayo externo
al APK ayuda a aislar fallos. Por sí solo no demuestra la integración JNI.

### 2. Conectar la terminal · F3-WN-020 y F3-ND-014/015

- Integrar el dueño de sesión de Rust con Compose mediante un identificador
  de sesión, eventos de salida y acciones de escribir, redimensionar y parar.
- Separar la interfaz del proceso. Una rotación no debe lanzar otra copia.
  Tras un cierre forzado, reconciliar las sesiones y recuperar los registros.
- Comparar UTF-8 y ANSI byte a byte con la configuración local de Oh My Posh.
  Probar entrada, salida abundante, cancelación y reapertura.

**Salida** — desde el teléfono se ve el prompt real y se ejecuta una orden.
La segunda apertura no hereda procesos, tuberías ni salida de la primera.

### 3. Hacer persistentes los espacios y la biblioteca · F3-SH-004/008 y F3-ND

- Una versión de Wine compartida de solo lectura. Por espacio, un identificador
  estable, prefijo, unidad C, registro, directorio temporal, versión de runtime,
  límites y permisos. El nombre visible puede cambiar sin mover los datos.
- Guardar por aplicación el identificador del espacio, ruta relativa del
  ejecutable, argumentos, directorio de trabajo, icono, versión, arquitectura
  y resultado de la última apertura. Las sesiones activas se reconstruyen
  consultando al supervisor tras reiniciar.
- Importar a una ubicación temporal privada, validar formato, tamaño y rutas,
  completar el registro mediante cambio atómico y limpiar cualquier fallo.
  Distinguir un portable de un instalador. Pedir confirmación antes de abrir
  código importado. Conceder carpetas mediante el selector de Android.
- Mantener una sesión activa al inicio. Cerrar sus procesos, archivos, mapas,
  caché y servidor antes de cambiar de espacio. Probar pérdida de permisos,
  duplicados, poco almacenamiento y dos espacios con nombres idénticos.

**Salida** — importar dos ejecutables en un espacio, abrir ambos por separado,
reiniciar Prisma y reabrirlos sin sobrescribir archivos. Un segundo espacio
no debe ver los datos del primero. Eliminar una app conserva los documentos.

### 4. Mostrar la primera ventana · F3-XS-001/003/005 y F3-WN-013

- Mantener la variante de consola y añadir una variante gráfica que compile
  el controlador de pantalla elegido. Probar primero una ventana Win32 propia
  x64 con texto, ratón, teclado y redibujado. Medir una salida X11 de
  diagnóstico antes de integrar la superficie en Android.
- Llevar la imagen a una superficie de la app. Traducir enfoque, DPI, teclado
  virtual, acentos, puntero, portapapeles autorizado y cambio de orientación.
- Verificar la arquitectura de Notepad XP antes de probarlo. Si el binario es
  x86 de 32 bits, validar WoW64 por separado. Mantener una prueba x64 de
  editor para que el desarrollo de ventanas pueda avanzar.

**Salida** — escribir «México – prueba 01», guardar, cerrar, volver a abrir
y comprobar el contenido. Repetir después de rotar y volver del segundo plano.

### 5. Instalar y mantener programas · F3-SH-006/007 y F3-ND-007/011

- Admitir primero portables, después instaladores EXE y finalmente MSI.
  Guardar el estado anterior del prefijo, observar los procesos secundarios,
  detectar accesos directos y confirmar que el ejecutable final existe.
- Tratar fuentes, Visual C++, COM, .NET y otros componentes según necesidad
  comprobada de cada aplicación. Verificar origen, versión, integridad y
  derecho de distribución antes de incluir un componente.
- Actualizar en una copia del estado, probar la apertura y conservar la versión
  anterior hasta confirmar. Desinstalar solo lo que pertenezca a la app.
  Probar interrupción de la instalación y restauración con poco disco.

**Salida** — instalar una aplicación gráfica, abrirla desde su icono, usarla,
actualizarla, recuperar la versión previa y desinstalarla sin romper otra.

### 6. Construir el escritorio y ampliar compatibilidad

- Agregar un menú de aplicaciones, administrador de archivos, barra de tareas,
  ventanas reubicables, cambio de foco y accesos directos de Android. Comenzar
  con una aplicación activa y habilitar dos tras medir memoria y temperatura.
- Integrar abrir con, guardar como, arrastrar archivos autorizados, audio,
  impresión a PDF y red por espacio. Mantener separadas las preferencias
  globales, las del espacio y las de cada aplicación.
- Atender x86 de 32 bits, servicios de usuario, COM, fuentes y multimedia
  según las primeras incompatibilidades reproducibles. Después evaluar
  Direct3D mediante DXVK y VKD3D por modelo de GPU, con una ruta 2D estable.
- Tratar MSIX, WebView2, WinUI y programas que requieren controladores o
  servicios del kernel como grupos independientes. Documentar límites y
  evitar que una aplicación difícil detenga toda la entrega.

**Salida** — abrir un PDF y un editor, cambiar entre ventanas, copiar texto
con permiso, guardar un archivo y recuperar el escritorio tras reiniciar.
La restauración reabre programas y archivos persistidos. Recuperar el estado
interno no guardado de cualquier programa queda fuera de esta promesa.

## Matriz inicial de pruebas

Los [programas de prueba](../../tools/windows-apps/targets.lock.json) tienen
versiones fijadas. El orden es una propuesta de validación. Ninguna fila se
considera compatible en Android hasta contar con evidencia del dispositivo.

| Hito | Programa | Operación que cuenta |
|---|---|---|
| Consola | Oh My Posh 30.6.3 | Versión, prompt, reinicio, UTF-8 y ANSI. |
| Archivos | 7-Zip 26.02 | Instalar, comprimir, extraer y comparar hashes. |
| Edición | Notepad XP y Notepad++ 8.9 | Abrir texto, editar, guardar y reabrir. |
| Documentos | SumatraPDF 3.6.1 | Abrir PDF local, buscar, cambiar página y zoom. |
| Oficina | LibreOffice 26.2.5 | Modificar una hoja, recalcular, guardar y exportar a PDF. |
| Multimedia | VLC 3.0.23 | Reproducir archivo local, comprobar audio y reanudar. |
| Dependencias especiales | KeePass 2.61.1 | Probar con una base sintética desechable, sin credenciales reales. |
| Objetivo adicional | ChatGPT para Windows | Verificar paquete, dependencias y primera ventana. Adquisición y autenticación a cargo del usuario. |

Registrar por versión y dispositivo si la aplicación **se instala**, **abre**,
**completa su tarea** y **vuelve a abrir**. Anotar el primer fallo reproducible,
los datos del teléfono y el recurso afectado. Abrir una ventana no basta para
aprobar la tarea.

## Recursos, aislamiento y entrega

- **Equipo de desarrollo.** Una tarea pesada local en WSL por vez. Usar
  cachés verificadas y no agotar el margen de memoria de Windows. El límite
  JIT actual de 96 MiB corresponde a los mapas ejecutables de un proceso.
  No representa el consumo total del programa ni del teléfono.
- **Perfil propuesto para teléfonos de 6 GB.** Empezar con una aplicación
  activa, resolución de 1280 × 720 y aceleración 3D opcional. Medir PSS total
  del grupo, tiempo hasta primera ventana, temperatura, fotogramas y memoria
  después de cerrar. Ajustar los límites con esos datos. Ante presión reducir
  cachés inactivas y resolución antes de admitir otra sesión. Nunca perder
  documentos para ganar memoria.
- **Aislamiento.** Un prefijo Wine organiza datos. La protección debe venir
  de los límites del proceso Android, permisos y rutas autorizadas. Revisar
  enlaces, unidades y rutas de escape, red, portapapeles y archivos temporales.
  No registrar contenido de documentos ni secretos. Probar un cierre durante
  una escritura y restaurar la última copia válida.
- **Candidato a beta.** Propuesta de mínimo medible de tres aplicaciones
  gráficas útiles, dos espacios independientes, una instalación reversible,
  diez ciclos abrir/cerrar por programa sin crecimiento sostenido de recursos
  y una sesión de 30 minutos con medición térmica. Incluir pruebas en equipos
  de distinta GPU y tamaño de página, pruebas de regresión, revisión de
  licencias y procedimiento de actualización y reversión.

## Decisión para avanzar

Primero cerrar la ejecución desde el APK. Después conectar la terminal,
reemplazar el catálogo de ejemplo y demostrar una ventana con un archivo
persistente. El escritorio se construirá sobre esas sesiones reales.
Estimar fechas tras medir la primera apertura en dispositivo y el coste del
primer programa gráfico. Los tiempos de QEMU no sirven para predecirlos.
