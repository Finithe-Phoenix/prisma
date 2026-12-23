# Prisma Core en la Galaxy Tab S9 Ultra · ParrotOS x86-64

## Objetivo vigente · 23 de diciembre de 2026

Seguir las [entregas del MVP](MVP-PARROT-X86.md). La próxima entrega E1
lleva al APK la selección de la ISO, el menú y la consola del kernel ya
comprobados fuera de la aplicación. E2 exige la terminal de la raíz Live.
E3 exige un escritorio utilizable y un archivo recuperado al volver a
abrir la sesión. E4 y E5 conservan instalación autónoma, Firefox y
rendimiento. Este orden de entrega prevalece sobre el orden histórico
de investigación. Todas las pruebas finales siguen vigentes.

## Evidencia acumulada desde el 21 de diciembre de 2026

La fase 0 se verificó en la [tableta](HANDOFF/PRISMA-PARROT-X86-SM-X910.md).
La [prueba extensa del APK 0.80](HANDOFF/CPU-SM-X910.md) ejecutó en la
SM-X910 el descompresor amd64 de Parrot. Coincidieron los 64 253 108 bytes
por SHA-256 y se comprobó la ejecución en la entrada del kernel principal.
El kernel cargó su IDT y ejecutó operaciones con LOCK y accesos mediante
GS. El kernel principal activó `earlyser0` y escribió por COM1.
Linux anunció SLUB, el aislamiento de tablas de páginas, ftrace y RCU.
Superó la consulta de máscaras del 8259A y leyó el reloj CMOS.
Linux activó ttyS0, recibió IRQ0 en modo PIC y completó la calibración.
Linux ejecutó FNINIT, FXSAVE, INT3 y LFENCE. VFS registró el montaje
inicial de rootfs sobre nullfs. Linux ejecutó SHRD e inicializó devtmpfs.
Linux completó el sondeo del bus vacío. Superó PAUSE y registró el RTC.
Con el initramfs de diagnóstico Linux liberó 2 148 KiB tras la extracción.
Ambas rutas detectaron ttyS0 y superaron el sondeo de las tres UART
ausentes. Linux descartó el i8042 y registró rtc0. Linux inició /init.
Prisma registró la primera instrucción del intérprete BusyBox en CPL 3
en 0x40b300. Con el kernel de Parrot se verificó el primer SYSCALL
y SYSRETQ. Ya se pasó la PLT y la comparación de bytes de BusyBox.
BusyBox superó PSHUFD, MOVLPD, MOVHPD, PCMPEQD y RDSSPQ.
El proceso inicial imprimió su PID por COM1. La consola respondió a órdenes desde Android.
El invitado usa el kernel amd64 de Parrot y BusyBox estático de Ubuntu.
En el paso 3.5 se verificaron procesos, SIGTERM, SIGKILL, wait4,
memoria compartida y copia en escritura con Prisma Core en la SM-X910.
El kernel de Parrot montó /dev/vda por VirtIO, escribió y desmontó ext4.
Otro proceso de Prisma arrancó el invitado y recuperó el archivo en la
SM-X910. Esta prueba de 3.6 se ejecutó fuera del APK 0.80.
En 3.7 [systemd amd64](HANDOFF/CPU-SM-X910.md) completó dos ciclos
de servicios y detención ordenada fuera del APK.
El cargador original ya inició Linux en el diagnóstico. El paso 3.10 sigue abierto.

[Estado y reanudación](HANDOFF/PRISMA-PARROT-X86-SM-X910.md) ·
[Cola canónica](BACKLOG.md#sistema-x86-64-en-android) ·
[Inventario del proyecto](STATUS.md) · [Guía para agentes](../AGENTS.md)

## Resultado que debe poder comprobar el usuario

En la SM-X910, abrir Prisma sin PC, seleccionar la ISO oficial amd64 de
ParrotOS, iniciar el entorno Live, instalarlo en un disco privado y volver
a arrancar desde ese disco. Abrir Firefox ESR de la distribución, navegar,
guardar una descarga, apagar Android y recuperar los datos tras el reinicio.
El sistema debe continuar operativo al desconectar USB. La red solo es
necesaria para las operaciones que usan Internet.

El kernel, los servicios, el escritorio y las aplicaciones son x86-64.
Prisma Core traduce el código de la CPU invitada a ARM64. El objetivo de
fluidez se juzga con trabajo interactivo, tiempos de cuadro y latencia en
la tableta. No hay garantía previa de rendimiento equivalente al nativo.

## Contrato de ejecución

```text
Galaxy Tab S9 Ultra SM-X910 | Snapdragon 8 Gen 2 for Galaxy | Adreno 740
Android ARM64
└── APK Prisma y ciclo de vida de la sesión
    ├── Prisma Core DBT → código ARM64 en el procesador físico
    ├── Modelo de CPU x86-64, MMU, RAM, reloj e interrupciones
    ├── Firmware, disco, red, entrada, audio y GPU virtuales
    ├── Presentación Android → pantalla de la tableta
    └── Una máquina x86-64
        ├── Kernel Linux amd64 e initramfs
        └── ParrotOS amd64 instalado o Live
            ├── systemd, terminal, gestor de paquetes y archivos
            └── Plasma o MATE, Firefox ESR y aplicaciones de la distribución
```

- El kernel invitado atiende las llamadas de sus procesos. Separar esta ruta
  de la traducción de llamadas al sistema del modo usuario. Aprovechar el
  decodificador, IR, optimizador, emisor, caché y pruebas existentes tras
  verificar qué implementación C++ o Rust ejecuta cada tramo.
- Una sesión de sistema se inicia directamente desde Android. Sin PRoot
  intermedio, otra distribución, segunda VM, servidor remoto ni motor de
  CPU ajeno. Reservar QEMU para comparación aislada de resultados en pruebas.
  No copiar código de otros emuladores al core.
- El entorno Parrot ARM64 existente comparte el kernel de Android y sirve
  como referencia independiente. Conservarlo y proteger sus datos. Un
  resultado ARM64 se registra en su propia columna.
- La ISO oficial es la entrada de aceptación final. Extraer kernel e initramfs
  sirve para aislar problemas de arranque. Ese ensayo no acredita el paso
  por firmware, cargador oficial, Live e instalador.
- Ante una incompatibilidad, informar del componente, modo, error reproducible
  y última operación confirmada. Una apertura de Android, WebView o navegador
  externo invalida la prueba de Firefox. Mostrar siempre el renderizador real
  y distinguir la composición Android de la aceleración 3D dentro de Linux.
- Quedan en pausa Windows, Wine, DeX y los demás entornos. Mantener sus
  artefactos y pruebas existentes. Los nuevos componentes o dependencias
  requieren justificación técnica y de licencia según las normas del proyecto.

## Etapas y condiciones de salida

Cada etapa tiene una fila en el backlog. Registrar el cambio, el método, la
referencia de la prueba y el resultado antes de marcarla como completada.
Los fallos de corrección preceden a cualquier optimización.

### 0. Integridad y punto de partida · F3-SYS-000

- [x] Inventariar versiones de Windows, WSL y dispositivo, cambios locales,
  arquitectura, RAM física y disponible, espacio, modos de pantalla y procesos.
  Verificar respaldo y restauración en copia antes de cambiar datos.
- [x] Revisar los accesos Internet, variables de entorno, asociaciones MIME,
  preferencias KDE y XFCE, terminal, enlaces y accesos persistentes. Migrar
  solo configuraciones que Prisma introdujo y conservar las del usuario.
- [x] Retirar las redirecciones a Android del flujo Linux y aislar el borrador
  QEMU. Evitar su empaquetado. No desinstalar aplicaciones personales ni borrar
  imágenes o perfiles como parte de una migración automática.
- [x] Mostrar en la interfaz el motor y la arquitectura observados. Probar
  la ruta feliz y el caso donde falta o falla el navegador Linux.

**Salida.** Desde cada entrada, el navegador se ejecuta dentro de Linux o
aparece un error local verificable. Ninguna prueba dispara una actividad
externa. Registrar por separado el fallo previo de Firefox ARM64.

### 1. CPU y traductor · F3-SYS-001

- [ ] Elaborar una matriz de instrucción, decodificación, IR, ejecución,
  excepción, prueba y ruta real del APK. Comprobar flags, registros vivos,
  enteros, x87, SSE, AVX, AVX2 y operaciones atómicas. Exponer en CPUID solo
  las capacidades implementadas. Reproducir los diagnósticos de banderas
  guardados antes de decidir qué corregir.
- [x] Probar en la SM-X910 el subconjunto de modo largo para LGDT, LIDT,
  LTR, HLT con reanudación, cambio de pila, protección de CR2 e IRETQ.
  Verificar RDMSR, WRMSR, SWAPGS, SYSCALL y SYSRETQ en el diagnóstico.
- [x] Inicializar x87 por vCPU. Verificar FNINIT y FXSAVE dentro del
  kernel en la tableta. Probar FXRSTOR, #NM, #MF y los fallos de memoria
  del subconjunto actual con secuencias aisladas en WSL y en ARM64.
- [x] Entregar INT3 al vector 3 de Linux y comprobar el destino de IRETQ.
- [ ] Completar la aritmética x87 y las excepciones aún pendientes.
  Verificar FXRSTOR durante un cambio de contexto real de Linux.
- [x] Ejecutar las barreras SSE/SSE2 en Rust y verificar el LFENCE
  instalado por Linux, con pruebas de invalidación y perfiles de CPUID.
- [ ] Completar SSE/SSE2, incluidos los cálculos de punto flotante.
  Mantener la indicación de cobertura parcial mientras falten operaciones.
- [x] Ejecutar los desplazamientos dobles, comprobar los indicadores
  y superar SHRD en 0xffffffff813ee115 en el kernel de la tableta.
- [ ] Ampliar el modelo de estado con registros de control y de segmento,
  MSR, tablas de descriptores, niveles de privilegio, cambios de modo,
  interrupciones, excepciones precisas y retorno al contexto interrumpido.
- [x] En el [programa de prueba](HANDOFF/CPU-SM-X910.md), verificar
  CR0, CR3, CR4, el salto de 32 a 64 bits, CPUID, entrega de #PF, INVLPG y
  reintento desde CPL 3 en la SM-X910. Probar fallos anidados en el host.
- [x] [Verificar casos de sistema](HANDOFF/CPU-SM-X910.md) de la pila de
  banderas, operaciones de bits, FS y GS, LIDT y CMPXCHG en una vCPU.
- [x] Verificar INC y DEC con LOCK y las cadenas de bits en memoria.
  Contrastar CF y los datos con instrucciones nativas x86-64 en WSL.
- [x] Aislar la parada HLT en el controlador de excepciones, corregir
  CMP y TEST relativos a RIP y comprobar los contadores con FS y GS.
- [x] Probar las 16 condiciones de SETcc con memoria, la ALU con LOCK
  en una vCPU y el marco de IRETQ construido con SS y CS. Verificar
  la sustitución de una llamada por XOR con prefijos CS y la consulta
  PCI temprana por IN y OUT en un bus vacío.
- [x] Verificar XCHG en registros y memoria, bytes altos, REX, GS,
  dirección relativa a RIP y reintento de escritura al cruzar páginas.
- [x] Probar MUL e IMUL con producto completo, CF y OF en los cuatro
  anchos y contrastar 48 casos con x86-64 nativo.
- [x] Comprobar MOV inmediato a memoria por FS y GS, el reintento
  tras un fallo de página y la detección de código modificado.
- [x] Validar DIV e IDIV con registros, pila e índices escalados, incluidos
  errores de división, fallos de página y reintento.
- [x] Verificar ADC y SBB en memoria paginada y comparar las operaciones
  con LOCK con el host x86-64.
- [x] Verificar MOVSXD segmentado con base dinámica y un acceso entre dos
  páginas, con recuperación después de un fallo de lectura.
- [x] Guardar GDTR e IDTR con la MMU y probar la restauración de la GDT
  antes de ejecutar LTR.
- [x] Probar CSTAR por vCPU y CMOVcc de memoria con FS y GS. Verificar que
  Linux continúa tras WRMSR sin entrar al controlador de #GP.
- [x] Probar LLDT y SLDT en registros, incluidos selector nulo, descriptor
  ausente, permisos y reintento de lectura entre páginas.
- [x] Comprobar la inicialización de los registros de depuración por vCPU,
  los accesos sin privilegios y el rechazo de puntos de interrupción activos.
- [x] Verificar XADD con y sin LOCK en una vCPU, incluidos los cuatro
  anchos, el valor devuelto y el reintento tras un fallo de página.
- [x] Probar SAR, SHR, SHL, ROL y ROR sobre memoria paginada. Contrastar
  900 casos con x86-64 y verificar el reintento tras fallo de escritura.
- [x] Probar CMPXCHG con base de segmento dinámica y comprobar la caché de
  IR con sustitución de código, revocación de permisos y cambio de modo.
- [x] Contrastar BSWAP en el intérprete y el JIT ARM64. Comparar la
  reutilización de traducciones hasta la primera consulta al i8254.
- [ ] Ampliar la cobertura de accesos inválidos y codificaciones de sistema
  más allá de las imágenes integradas. Mantener las restricciones del modo
  usuario. Validar el orden de memoria antes de SMP.

- [x] Elegir una única ruta de CPU para el APK y demostrar que el código de
  diagnóstico x86 pasa por ella. Comparar registros, memoria y excepciones
  con resultados de referencia y rechazar instrucciones desconocidas.

**Control mínimo verificado en la [SM-X910](HANDOFF/CPU-SM-X910.md#alcance-del-control-de-cpu).**
La matriz de ISA y excepciones sigue abierta.

**Salida.** Un programa privilegiado mínimo en la tableta produce la salida
esperada y deja trazas acotadas de bloques traducidos y ejecutados por Prisma.
Si se deshabilita el traductor en una prueba de control, el arranque debe fallar.

### 2. Máquina mínima · F3-SYS-002

- [x] Atender el sondeo directo de PCI a partir de 0xCFB y conservar
  el registro de dirección de 32 bits. Verificar el bus vacío y la
  ausencia del mecanismo 2 antes de añadir dispositivos.
- [x] Ejecutar PAUSE sin cambiar RCX ni acceder a datos y conservar la
  entrega de interrupciones. Verificar el código modificado por Linux.

- [x] Probar RAM física acotada, tablas de cuatro niveles, permisos,
  fallos de página, cruce de páginas y vaciado de TLB con CR3 e INVLPG.
- [x] Verificar en la tableta la reutilización de una traducción y su
  reemplazo cuando cambian los bytes por un alias de memoria.
- [x] Probar el mapa alto del kernel y la sustitución de código individual
  al alternar dos raíces CR3 en ARM64. Comprobar el rechazo tras activar NX.
- [ ] Extender la validación de la MMU al resto del mapa del kernel y a
  la invalidación de bloques enlazados.

- [x] En el ensayo de CPU de 0.16, entrar por el protocolo de 64 bits con
  una vCPU y mapa E820. Comprobar un mensaje temprano por COM1 y la
  huella del recorrido en la tableta. La prueba usa el vmlinuz extraído.
- [x] Verificar la descompresión por SHA-256 y el paso a la entrada del
  kernel principal en la SM-X910 con la imagen de laboratorio de Parrot 7.5.
- [x] Verificar la salida del kernel principal por `earlyser0` en COM1
  con la versión, el mapa E820, NX y los diagnósticos de CPU y ACPI.
- [x] Implementar el canal 0 del i8254 en modo 2 con estado por máquina.
  Probar el comando 0xC2 y las tres lecturas de Linux antes de conectar IRQ0.
- [x] Modelar el par de controladores 8259A en prioridad fija, sus máscaras
  y su inicialización. Conectar IRQ0 y comprobar su entrega y reconocimiento
  mediante un manejador de prueba en WSL y en la SM-X910.
- [x] Leer el reloj CMOS de laboratorio desde el kernel en la SM-X910.
- [x] Verificar el traspaso de earlyser0 a ttyS0 y la salida por COM1
  después de desactivar la consola temprana.
- [x] Verificar IRQ0 dentro del kernel invitado, retorno a la misma pila
  y dirección con IRETQ y fin de la calibración.
- [x] Construir en Rust el CPIO de diagnóstico y comprobar que Linux
  detecta su posición, tamaño e inicio de extracción en la tableta.
- [x] Verificar que Linux libera el initrd sin anunciar fallo de extracción
  y detecta la UART 16550A en 0x3F8.
- [x] Distinguir el IER de COM1 de los tres puertos serie ausentes.
- [x] Verificar el sondeo limitado del i8042 ausente y el registro de rtc0.
- [x] Comprobar que el kernel inicia /init y que su intérprete BusyBox
  amd64 ejecuta la primera instrucción en modo usuario en la SM-X910.
- [x] Verificar en el mismo arranque de la tableta la primera entrada
  de BusyBox en el kernel por SYSCALL y el retorno por SYSRETQ.
- [x] Probar la recepción de COM1 en una CPU de diagnóstico con IRQ4,
  salida de HLT, lectura del byte por IN y retorno con IRETQ.
- [x] Mostrar las últimas líneas de COM1 en Android durante el arranque
  y contrastar la vista con el informe del invitado.
- [x] Verificar en una CPU de prueba que la entrada de la función de
  progreso llega a la UART y que el invitado devuelve los bytes por OUT.
- [x] Verificar la entrada de Android por la UART desde la shell Linux
  sin inyectar respuestas ni recurrir a una terminal externa.
- [x] Verificar la salida de /init por COM1 y confirmar el PID desde el
  invitado. Mantener separada esta evidencia del anuncio de Linux.
- [ ] Integrar hora real y persistencia del calendario en el perfil de instalación.
- [ ] Completar el kernel mínimo, consola, reloj, temporizadores,
  interrupciones y APIC. Modelar PCI y ACPI según los requiera el kernel.
- [x] Definir [contratos de VirtIO](rfc/0024-system-cpu-probe.md) para bloque, red, entrada y GPU. Bloque verificado en el perfil PCI de laboratorio.
- [x] Cancelar una prueba extensa desde el APK, comprobar que termina
  el hilo y repetir la prueba corta en el mismo proceso en la tableta.
- [ ] Verificar el reinicio del invitado y la liberación de memoria,
  mapas, descriptores e hilos en sesiones prolongadas.

**Salida.** Un kernel Linux x86-64 mínimo escribe en la consola serie en la
SM-X910, recibe interrupciones y se reinicia limpiamente. El primer hito
interactivo se alcanza al completar las primeras cuatro pruebas de la etapa 3.

### 3. Del kernel a la ISO · F3-SYS-003

Superar los diez pasos en orden y guardar el último mensaje del primer fallo.

| Paso | Resultado verificable |
| --- | --- |
| 3.1 | Verificado el diagnóstico privilegiado con trazas de Prisma |
| 3.2 | Verificados el reloj y la consola del kernel amd64 de Parrot |
| 3.3 | Verificado en 0.77 con initramfs de diagnóstico y `PID=1` por COM1 |
| 3.4 | Verificado en 0.78 con órdenes y respuestas de BusyBox amd64 por COM1 |
| 3.5 | Verificado en 0.80 con fork, SIGTERM, SIGKILL, wait4, memoria compartida y copia en escritura |
| 3.6 | Verificado en la SM-X910. Linux montó ext4 por VirtIO, escribió y desmontó. Un segundo arranque recuperó ambos archivos. |
| 3.7 | Verificado en la SM-X910. systemd amd64 inició y detuvo los servicios, desmontó y sincronizó los archivos. Linux detuvo la CPU sin apagado por ACPI. |
| 3.8 | Verificado en la SM-X910. Debian amd64 mínimo ejecutó programas, creó y renombró archivos. Se recuperaron los datos de ext4 tras el montaje de solo lectura. |
| 3.9 | Verificado en la SM-X910. El kernel y el initramfs originales de Parrot arrancaron directamente. La shell confirmó x86_64, versión del kernel y proceso inicial por COM1. |
| 3.10 | En curso. Prisma ejecutó BOOTX64.EFI y GRUB x86 con el JIT de la SM-X910. GRUB encontró los módulos, reservó 32 MiB y calibró el reloj. En `3e07edaa` la SM-X910 mostró el menú original de la ISO en la consola EFI de diagnóstico. GRUB inició el kernel amd64, que recibió los 238 509 386 bytes del initrd mediante LoadFile2. Se verificaron ambas imágenes en la RAM del invitado. En `65982ab7` Linux salió de EFI y ejecutó la primera instrucción del kernel principal. Falta comprobar el montaje de la raíz Live. El APK 0.80 no incluye el menú. |

**Salida.** Evidencias separadas para arranque directo y desde la ISO. La
terminal, el kernel y el proceso inicial deben atribuirse al mismo invitado.

### 4. ParrotOS amd64 instalado · F3-SYS-004

- [ ] Verificar procedencia y firma del medio. Adjuntar la ISO en solo lectura
  y un disco virtual nuevo. Implementar primero vídeo básico, teclado y ratón.
- [ ] Iniciar Live, abrir el instalador original y mostrar de forma inequívoca
  el disco privado de destino. Conservar el entorno ARM64 y la ISO fuente.
- [ ] Arrancar desde el disco sin ISO. Comprobar arquitectura de kernel, ELF y
  paquetes, servicios, repositorios, terminal, gestor de archivos y aplicaciones.
  Inventariar incompatibilidades por versión y reproducibilidad.

**Salida.** Repetir instalación de prueba, inicio, apagado y reinicio sin PC.
Registrar por separado cada aplicación compatible. El escritorio por sí solo
no acredita compatibilidad completa de todos los paquetes.

### 5. Gráficos y entrada · F3-SYS-005

- [ ] Medir el framebuffer de referencia. Implementar VirtIO GPU y evaluar
  Mesa con VirGL o Venus según las capacidades reales del invitado, el
  controlador Android y la Adreno 740. Probar compatibilidad antes de elegir.
- [ ] Presentar mediante superficie nativa Android y Vulkan u OpenGL ES.
  Medir copias por cuadro y ancho de banda. Ensayar buffers compartidos,
  regiones modificadas, sincronización de pantalla y doble o triple buffer.
- [ ] Corregir cortes y retrasos al arrastrar y redimensionar ventanas.
  Probar orientación, cambio de tamaño, escalado HiDPI, teclado, ratón,
  multitáctil y S Pen. Medir por separado decodificación de vídeo y gráficos.

**Salida.** Una carga 3D verificada dentro del invitado muestra el renderizador
activo y actividad correlacionada de la GPU física. Medir las metas iniciales
de presentación con el escritorio en movimiento. Si se usa software,
etiquetarlo y dejar pendiente la aceleración.

### 6. Rendimiento del DBT · F3-SYS-006

- [ ] Perfilar tiempo en traducción, despacho, MMU, interrupciones, esperas,
  presentación y código generado. Priorizar el mayor costo medido.
- [ ] Evaluar encadenamiento de bloques, traducción por niveles, asignación
  de registros, SIMD a NEON, accesos frecuentes al kernel y caché de TLB.
  Comparar cada cambio con el mismo caso antes y después.
- [ ] Persistir traducciones solo si coinciden bytes, permisos, contexto,
  versión del emisor y capacidades de CPU. Invalidar de forma segura tras
  escrituras, actualizaciones o cambios de página. Aplicar límites y W^X.
- [ ] Probar 1, 2, 4, 6 y 8 vCPU tras validar SMP y coherencia. Comparar
  rendimiento sostenido, temperatura, RAM y batería. Medir la distribución
  de tareas en los núcleos de rendimiento y eficiencia antes de fijar afinidad.

**Salida.** Mejoras repetibles en el arranque, aplicaciones y escritorio,
con pruebas diferenciales y de regresión. Mantener las obligaciones de
demostración formal para cambios de semántica de memoria.

### 7. Red y Firefox ESR · F3-SYS-007

- [ ] Proporcionar VirtIO Net, conexión a la red disponible, DNS desde Linux,
  IPv4 e IPv6 cuando proceda, reloj, certificados, cambio de Wi-Fi y recuperación
  tras suspensión. Diferenciar un fallo de resolución de un cierre de proceso.
- [ ] Verificar Firefox ESR amd64 de la distribución en un perfil de prueba.
  Comenzar con un archivo local y después HTTPS, Google, varias pestañas,
  vídeo, descarga, historial y restauración de sesión. Conservar el sandbox.
- [ ] Probar fuentes, procesos de contenido y aceleración. Correlacionar el
  ejecutable ELF y el PID de Linux con la ventana y el paquete en primer plano
  de Android. Si falla, conservar el primer error y el estado del escritorio.

**Salida.** Dos horas de navegación dentro del invitado, persistencia tras
reinicio y pruebas negativas de red sin salida a Android ni pérdida de sesión.

### 8. Datos y ciclo de vida · F3-SYS-008

- [ ] Implementar disco privado de crecimiento dinámico con límites y prueba
  de espacio agotado. Validar usuarios, permisos, aplicaciones y configuración.
  Mapear carpetas compartidas solo con autorización explícita y revocable.
- [ ] Implementar instantáneas, copia verificable, exportación, importación
  y recuperación tras cierre inesperado. Ensayar restauración sobre una copia.
- [ ] Separar el apagado con disco persistente de la suspensión que conserva
  RAM, CPU y dispositivos. Versionar formatos y rechazar restauraciones
  incompatibles conservando el disco recuperable.

**Salida.** Archivos y permisos validados antes y después de cada ciclo.
Reanudar la ejecución se certifica aparte de recuperar archivos.

### 9. Experiencia de escritorio · F3-SYS-009

- [ ] Mantener como referencia el Plasma de la ISO 7.5. Ofrecer el perfil
  clásico de MATE si se valida en la distribución. Reproducir la referencia
  visual con el fondo del guacamayo `debri.jpg` disponible en Parrot,
  barra superior de Aplicaciones, Lugares y Sistema y barra inferior de tareas.
- [ ] Integrar gráficas de CPU, RAM y red, reloj, volumen y batería. Separar
  telemetría del invitado, motor y Android. Mostrar «sin datos» cuando una
  métrica no esté disponible. Detener el muestreo al cerrar la sesión.
- [ ] Validar accesibilidad, legibilidad, foco, teclado físico y virtual,
  desplazamiento y precisión del puntero a resolución adaptativa.

**Salida.** El monitor refleja cargas controladas y la imagen se adapta al
área real de la ventana sin pixelado por escalado innecesario.

### 10. Estabilidad y autonomía · F3-SYS-010

- [ ] Dimensionar RAM de invitado, caché, superficies y disco según memoria y
  espacio medidos. Responder a presión de memoria y temperatura. Evitar espera
  activa de CPU y presentación continua de imágenes estáticas.
- [ ] Comparar perfiles de rendimiento y autonomía con el mismo trabajo.
  Probar reposo real, segundo plano y terminación del proceso por Android.
- [ ] Verificar limpieza determinista al cerrar y reiniciar. Registrar memoria
  residente, descriptores, hilos, mapas JIT y archivos temporales por ciclo.
  Proteger los datos antes de cualquier prueba destructiva en una copia.

**Salida.** Cumplir la matriz final, reproducir los resultados desde un perfil
limpio y documentar límites, problemas abiertos y procedimiento de recuperación.

## Medición en la tableta

| Indicador | Meta inicial | Meta avanzada |
| --- | --- | --- |
| Escritorio interactivo | 60 FPS | 90–120 FPS |
| Arrastre de ventanas | 60 FPS | 120 FPS |
| Resolución de prueba | 1920 × 1200 | Hasta 2960 × 1848 según área útil |
| Latencia de entrada p95 | Menos de 50 ms | Menos de 25 ms |
| Tiempo de cuadro p95 | Menos de 20 ms | Menos de 10 ms |
| Cuadros perdidos | Menos del 5 % | Menos del 1 % |

Confirmar primero el modo de pantalla y la frecuencia efectiva. Repetir por
lo menos tres veces cada escenario con el mismo gesto, duración, resolución,
carga y estado térmico. Separar arranque frío, caché caliente y uso sostenido.
Comparar con ARM64 a igualdad de aplicación y configuración cuando sea posible.
Registrar el p50, p95 y peor intervalo y conservar el tamaño de muestra.

Contar imágenes distintas presentadas por la superficie Android durante el
movimiento. Calcular pérdidas frente a los intervalos esperados a la frecuencia
objetivo declarada. Medir desde el evento de entrada hasta la presentación
que incorpora el cambio, declarando los relojes usados. Los eventos de puntero,
la frecuencia nominal, los FPS fuera de pantalla y la copia de un mismo cuadro
no acreditan fluidez. Si la instrumentación solo mide una parte de la latencia,
indicarlo en el resultado.

| Prueba de aceptación final | Mínimo |
| --- | --- |
| Arranques consecutivos | 30 |
| Reinicios consecutivos | 30 |
| Suspensiones y reanudaciones | 50 |
| Sesión continua | 8 horas |
| Firefox ESR dentro de Linux | 2 horas |
| Carga gráfica sostenida | 60 minutos |
| Ciclos de persistencia con verificación de contenido y permisos | 100 |
| Corrupciones, fugas confirmadas o sustituciones por Android | 0 |

## Panel de diagnóstico y evidencia

Cada sesión debe informar del anfitrión, arquitectura invitada, motor activo,
vCPU, RAM, versión del sistema, renderizador, GPU, bloques traducidos y
ejecutados, aciertos de caché, FPS presentados, latencia y temperatura disponible.
No precargar números de demostración. El panel ayuda a investigar y debe poder
contrastarse con pruebas independientes.

| Afirmación | Evidencia necesaria |
| --- | --- |
| Parrot amd64 | Identidad del kernel, cabeceras ELF y arquitectura de paquetes |
| CPU de Prisma | Traza del despachador y bloques de kernel y usuario, con prueba de control |
| Firefox Linux | PID, binario, ventana y ausencia de lanzamientos Android |
| GPU del invitado | Renderizador dentro de Linux y actividad física correlacionada |
| Persistencia | Contenido y permisos tras apagar, reiniciar y restaurar |
| Autonomía del dispositivo | Arranque en frío con USB desconectado y sin host remoto |

## Estimación histórica del proyecto completo

La siguiente estimación precede a las pruebas de la SM-X910. No es una
fecha de entrega del MVP. Para el corte actual consultar las
[pruebas de aceptación](MVP-PARROT-X86.md).

| Paquete de trabajo | Semanas orientativas |
| --- | --- |
| Integridad y auditoría | 1–2 |
| CPU privilegiada y MMU | 8–16 |
| Hardware virtual y kernel mínimo | 6–12 |
| Arranque de ParrotOS oficial | 6–12 |
| Almacenamiento y conectividad | 4–8 |
| Aceleración gráfica | 8–16 |
| Optimización avanzada del DBT | 12–24 |
| Integración y estabilización | 6–12 |

La suma serial preliminar es de 51 a 102 semanas de esfuerzo. El calendario
puede superar dos años. Reestimar tras la auditoría, la primera terminal y la
primera medición sostenida. Los mayores riesgos son la corrección de la CPU,
el coste de la MMU, la disponibilidad de controladores gráficos y la presión
térmica. Si una meta resulta inviable, publicar el resultado reproducible y
revisar las opciones con Danny antes de alterar el objetivo de ejecución.
