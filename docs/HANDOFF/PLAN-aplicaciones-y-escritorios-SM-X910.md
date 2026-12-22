# Prisma en la Galaxy Tab S9 Ultra

> **Histórico.** Para reanudar en `codex/real-execution`, leer la
> [guía actual](PRISMA-PARROT-X86-SM-X910.md) y el
> [plan de sistema x86-64](../PLAN-PRISMA-PARROT-X86.md).
> `F3-WN-019` se cerró en `f8261441`. Las prioridades de este informe
> corresponden a su fecha. Esperar la señal de Danny para `F3-SYS-000`.

Plan de producto y validación del 21 de diciembre de 2026. Propuesta para
`codex/real-execution`. Las pruebas descritas como metas siguen pendientes.

## Dos entradas al mismo trabajo

**Aplicaciones.** Desde la pantalla de inicio de Android, se toca el icono
de un editor Windows. Aparece su ventana, con teclado y ratón, sin pasar por
la biblioteca de Prisma. Puede volver a ella desde Recientes o Samsung DeX.

**Escritorios.** Desde Prisma elige Parrot o el escritorio de aplicaciones
Windows. Desde Windows puede volver al editor. Desde Parrot puede abrir
el mismo documento compartido con una aplicación Linux.
Si la sesión continúa viva, el cambio de vista debe conservar la edición en
curso, el cursor y el foco. Si Android terminó el proceso, se ofrece reabrir
la última versión guardada y se indica qué se recuperó.

**Prueba decisiva.** Crear `Proyecto/Notas de México.txt` desde una aplicación
Windows, editarlo desde Parrot y abrirlo desde Android. Luego modificarlo a la
vez en dos vistas y recuperar ambas versiones. Repetir sin conexión y sin PC.

| Experiencia | Motor previsto | Alcance |
|---|---|---|
| Aplicación Windows directa | Wine y traductor Prisma x64 a ARM64 | Acceso directo, tarea de Android, entrada y archivos. Compatibilidad por programa. |
| Aplicación Linux directa | Proceso ARM64 del entorno Parrot | Publicar una ventana individual desde el mismo entorno del escritorio. |
| Escritorio Parrot | Sistema de usuario ARM64 persistente, XFCE y servidor de pantalla local | Terminal, paquetes, ventanas y directorio personal. Comparte el kernel de Android. |
| Escritorio Windows | Gestor de ventanas, archivos y lanzador sobre Wine | Reutiliza C, registro y aplicaciones del modo directo. |
| Sistema con kernel propio | Investigación independiente de máquinas virtuales | Windows completo o arranque de Linux con kernel propio requieren validar hipervisor, imagen, controladores y licencias. |

Una aplicación con apariencia integrada en Android puede seguir usando
traducción de instrucciones. Un binario Linux ARM64 puede ejecutar sus
instrucciones directamente, aunque la mediación de llamadas al sistema y la
presentación de ventanas tengan costes. Medir ambos por separado.

## Inventario real y restricciones

Lectura por ADB del dispositivo del usuario, sin cambios de configuración.

| Recurso | Observación | Decisión |
|---|---|---|
| SM-X910, Android 17, API 37 | ARM64, páginas de 4096 bytes, SoC SM8550, ocho CPU en línea | Medir los núcleos realmente disponibles para cada proceso en primer plano y al minimizar. |
| Memoria | 10,92 GiB visibles, 3,98 GiB disponibles durante la lectura | Abrir bajo demanda. Medir el grupo completo de procesos y volver a consultar antes de iniciar otra sesión. |
| Almacenamiento | 91 GB libres según `df -h`, Wine 2,2 GB y perfil Windows 1,6 GB según `du -sh` | Mantener el perfil. Instalar Linux por componentes y calcular el pico de descarga, extracción y reversión. |
| Pantalla y GPU | 2960 × 1848 en horizontal, 280 dpi, Adreno 740, OpenGL ES 3.2 y Vulkan anunciados | Probar 1600 × 1000 y 1920 × 1200 antes de la resolución del panel. Verificar aceleración dentro de cada invitado. |
| Ventanas | Android anuncia ventanas libres y actividades en pantalla secundaria | Probar DeX, pantalla dividida, rotación, monitor externo y retorno a la tableta. |
| Virtualización | Sin `/dev/kvm`, sin `/apex/com.android.virt/bin/vm` y sin indicador de hipervisor en las consultas realizadas | No hay una ruta acelerada confirmada en este firmware. Volver a evaluar si cambia el sistema. |

El [perfil diario de Wine](PERSISTENCIA-SM-X910.md) ya guarda C, registro y
programas. [Prisma Pixels](VENTANAS-SM-X910.md) valida una ventana GDI básica.
Quedan pendientes las pruebas con editores de terceros. El
[plan de Windows](PLAN-entorno-windows-android.md) conserva los casos por aplicación.

La [actividad](../../android/app/src/wine/java/dev/prismaemu/app/WineActivity.kt)
serializa las ejecuciones. El [supervisor](../../tools/windows-apps/oh-my-posh/android/launch.c)
fija la afinidad y el [ejecutor](../../android/app/src/wine/java/dev/prismaemu/app/WineRunner.kt)
limita Go a una CPU. La [variante Wine](../../android/app/src/wine/AndroidManifest.xml)
retira los permisos de Internet y de VM personalizada. Conservar estas garantías
durante el primer prototipo.

## Arquitectura propuesta

- **Un catálogo.** Identificadores estables de entorno, programa y documento.
  Icono, nombre, arquitectura, origen y última prueba por versión. Los accesos
  directos solo resuelven identificadores registrados. Una petición externa
  nunca especifica rutas ejecutables ni órdenes arbitrarias.
- **Un responsable por sesión.** Separar el ciclo de vida de Wine y del
  entorno Linux del de las pantallas Compose. Cada vista se conecta mediante
  un identificador. Serializar el acceso al mismo perfil. Al cambiar de vista,
  transferir la superficie y el foco. Al cerrar, solicitar guardado, esperar al
  invitado, replegar procesos y liberar buffers, canales y archivos abiertos.
- **Dos almacenes privados.** Conservar el paquete y la firma de Prisma Wine.
  Evaluar un paquete Linux con UID propio para separar sus permisos de red y
  sus descargas. El usuario verá un lanzador común. Un directorio Wine o PRoot
  por sí solo no constituye una frontera de seguridad.
- **Documentos compartidos por elección.** El usuario elige una carpeta
  `Proyecto` mediante el [selector de Android](https://developer.android.com/training/data-storage/shared/documents-files).
  Ofrecerla en `C:\Compartido` y `~/Compartido` con un intermediario que
  traduzca los permisos de Android. Empezar con copias de trabajo versionadas,
  confirmar la escritura y detectar cambios externos antes de reemplazar.
  Una URI de Android no equivale a una ruta POSIX. Conservar las versiones
  en conflicto y probar la revocación del permiso.
- **Recuperación.** Exportar datos y configuración con los procesos detenidos.
  Verificar integridad, restaurar en un perfil independiente y probar antes de
  activar. Mantener un respaldo externo elegido por el usuario. Cada motor
  conserva sus propios binarios, registro, cachés y ajustes.

## Entregas y pruebas de aceptación

### 1. Proteger lo existente y abrir una app desde Android

1. Inventariar versión de motor y perfil, probar exportación y restauración
   en una copia desechable. Mantener el diagnóstico separado de los datos diarios.
2. Añadir a Prisma Pixels y CMD la acción **Fijar en Inicio** mediante
   [accesos directos de Android](https://developer.android.com/develop/ui/compose/system/shortcuts/creating-shortcuts).
   Reutilizar la [tarea en Recientes](https://developer.android.com/guide/components/activities/recents)
   al tocar el mismo icono. Si el lanzador no admite fijarlo, abrir desde el catálogo.
3. Abrir en frío, pintar, minimizar, volver y tocar el icono diez veces.
   Exigir un solo proceso invitado, dibujo recuperado, salida limpia y
   recuperación de un acceso a un programa retirado.

### 2. Arrancar Parrot ARM64 en un perfil de laboratorio

La [documentación de Parrot](https://docs.parrotsec.org/docs/containers/parrot-on-docker/)
publica `parrotsec/core` para ARM64. Se consultó el índice OCI de
`parrotsec/core:latest` y su manifiesto Linux ARM64. Las dos capas suman
189 728 888 bytes comprimidos. El identificador observado fue
`sha256:a14b62d81f001cd2ea37bef717b0ab1718ed64b5e58c72001cc5cbab6a46a6df`.
La consulta solo leyó metadatos. La imagen base requiere añadir el escritorio.

1. Verificar procedencia, digest, arquitectura y licencias antes de descargar.
   Extraer en un perfil temporal con límites de espacio y validación de rutas.
   Promover la instalación después de la prueba de arranque. La ISO ARM64
   de escritorio no demuestra soporte de arranque para la SM-X910.
2. Comparar un prototipo local con [PRoot-Distro](https://github.com/termux/proot-distro)
   y una integración empaquetada. Validar pronto la ejecución de programas
   instalados bajo las [restricciones de Android sobre ejecutables](https://developer.android.com/about/versions/10/behavior-changes-10).
   Si solo funciona el prototipo, declarar su dependencia de Termux antes de
   ofrecerlo. Evaluar Debian ARM64 como control si Parrot no arranca.
3. Comprobar arquitectura, identidad de la distribución, Bash interactivo,
   locales, DNS y APT. Instalar un editor, guardar texto con acentos,
   cerrar, reabrir y probarlo sin red. Registrar qué servicios requieren
   privilegios o funciones del kernel ausentes. Mantener Android sin root.

### 3. Usar la tableta como laptop

1. Instalar XFCE, terminal, gestor de archivos y editor. Probar primero
   [Termux:X11](https://github.com/termux/termux-x11) como referencia local.
   Evaluar empaquetado, licencias y mantenimiento antes de integrar un
   servidor gráfico. Mantener el transporte de pantalla en el dispositivo.
2. Validar teclado español, acentos, AltGr, Ctrl+C/V, ratón, rueda, clic
   derecho, selección, arrastre y S Pen como puntero. Añadir audio y
   portapapeles explícito. Probar DeX y monitor cuando estén disponibles.
3. Abrir terminal, editor y gestor de archivos durante 30 minutos. Después
   probar navegador y ofimática ARM64 por separado. Registrar si cada aplicación
   instala, abre, guarda, imprime a PDF cuando aplique y reabre. Probar
   suspensión y desconexión del monitor sin duplicar procesos.

### 4. Compartir proyectos y alternar vistas

- Implementar el intercambio de documentos entre paquetes y el selector
  **Abrir con**. Comprobar espacios, acentos, nombres que solo cambian en
  mayúsculas, pérdida de permisos, falta de disco y cierre durante la copia.
- Publicar una aplicación Linux desde el menú del escritorio. Identificar
  ventanas, diálogos y foco del mismo proceso. Verificar el cambio entre
  vista directa y escritorio con texto todavía sin guardar.
- Si un motor solo admite mostrar el escritorio entero, mantener esa capacidad
  visible en el catálogo hasta demostrar el manejo de ventanas individuales.
  Ofrecer acceso al documento guardado entre motores incluso cuando solo
  pueda permanecer activo uno.

### 5. Ampliar aplicaciones y escritorio Windows

- Completar eventos de teclado, entrada de texto, fuentes, ratón y redibujado.
  Verificar un editor x64 de terceros y un visor PDF con las versiones fijadas
  en [el catálogo de pruebas](../../tools/windows-apps/targets.lock.json).
- Separar **Importar**, **Instalar** y **Abrir**. En una copia del perfil,
  ejecutar un instalador de confianza, resolver su acceso directo, abrirlo
  tras reiniciar y comprobar reversión y desinstalación.
- Sustituir la presentación de un solo proceso por superficies por ventana,
  orden, foco, diálogos y composición. Compartir un servidor Wine por perfil
  cuando se valide la concurrencia. Probar dos programas, cerrar uno y seguir
  editando con el otro. Conservar la apertura directa como opción predeterminada.

### 6. Decidir sobre sistemas operativos completos

Si se necesita un kernel independiente, evaluar por separado el
[marco de virtualización de Android](https://source.android.com/docs/core/virtualization),
el acceso permitido a aplicaciones de terceros, las imágenes ARM64, el
arranque, la aceleración y los controladores. Para Windows, comprobar además
la licencia y la compatibilidad de la imagen. No presentar Wine como una
instalación de Windows. Sin aceleración verificable, conservar esta línea como
investigación. La propuesta no requiere desbloquear el cargador, sustituir el
firmware ni modificar las particiones.

## Rendimiento, recuperación y entrega

| Prueba | Procedimiento y condición para avanzar |
|---|---|
| Memoria | Registrar memoria disponible, PSS de cada grupo, presión y cierres del sistema en reposo y con carga. Probar una sesión y después dos. Reducir cachés y resolución antes de abrir una segunda si hay presión. |
| CPU | Linux usa el planificador de Android. Comparar 1, 2 y 4 trabajadores en tareas divisibles. Wine conserva una CPU hasta reproducir y resolver el fallo al cancelar. Repetir cancelación, reinicio y comparación de salidas antes de ampliar afinidad. |
| Gráficos | Medir primer fotograma, latencia de entrada y tiempos de cuadro p50 y p95 para cada resolución. Probar 2D estable antes de aceleración. Meta inicial de interacción fluida a 30 fps y luego 60 fps si el dispositivo lo sostiene. |
| Batería y calor | Comparar dos sesiones de 30 minutos con brillo y carga similares, una con batería. Registrar consumo, estado térmico y caídas sostenidas. Evitar actividad gráfica al minimizar. |
| Datos y recuperación | Diez aperturas y cierres por aplicación, una actualización interrumpida, restauración y un reinicio de Android programado con el usuario. Comprobar contenido, procesos, hilos y descriptores residuales. |
| Independencia | Instalar componentes en la tableta. Con el cable desconectado y sin red, abrir ambos modos, editar, guardar y recuperar el proyecto. Distinguir dependencia de componentes locales y dependencia de una PC. |

Los objetivos de resolución, fluidez y concurrencia son propuestas que deben
medirse. No reservar memoria fija basándose en la RAM total. Si la segunda
sesión degrada la primera, guardar y alternar con consentimiento, sin terminar
un proceso que tenga cambios sin guardar. Para las compilaciones locales
mantener una tarea pesada a la vez en Ubuntu 22.04 WSL2 y el límite de
memoria comprometida del equipo de desarrollo.

**Primera entrega.** Dos iconos de Android para CMD y Prisma Pixels, un
respaldo restaurado y Parrot ARM64 capaz de conservar un archivo y un paquete.
La siguiente demostración reúne XFCE y la prueba compartida del documento.
Cada resultado debe identificar dispositivo, compilación, escenario, medidas,
fallos y procedimiento para volver a la versión anterior.
