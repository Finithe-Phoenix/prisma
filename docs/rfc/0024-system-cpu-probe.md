---
id: 0024
title: Diagnóstico del modo de sistema x86-64 en Android ARM64
status: proposed
authors: [Codex]
created: 2026-12-21
updated: 2026-12-22
supersedes: []
superseded_by: null
---

# Diagnóstico de CPU de sistema en el APK de Prisma

## Alcance

El [plan de sistema completo](../PLAN-PRISMA-PARROT-X86.md) exige distinguir
el código ejecutado por Prisma del escritorio ARM64. La ruta de diagnóstico
es independiente de PRoot y se puede probar sin iniciar Parrot. El escritorio
continúa identificado como ARM64. Esta prueba no arranca Linux.

## Decisión y alternativas

Usar `shell/prisma-system` como biblioteca Rust de Android. Reutiliza
`prisma-translator` para decodificar, optimizar y emitir ARM64 y
`prisma-runtime` para ejecutar bloques con el ABI y el ciclo de vida W^X
existentes. Son dependencias internas. Para la frontera Java se reutiliza
`jni` 0.21, ya presente en `prisma-android` y en el archivo de bloqueo.
Los diagnósticos de compilación usan el decodificador y el IR del mismo
workspace. El APK no incorpora otro traductor ni un runtime externo de CPU.

Esta elección permite probar el JIT en Bionic sin depender de la sesión de
Windows. C++ sigue aportando pruebas de referencia. Su decodificador de
usuario rechaza HLT. En Rust la ruta normal lo convierte en trampa. Mantener
ambos contratos de usuario. No desviar las llamadas al sistema de un kernel
futuro a los manejadores de procesos Linux de Android.

## Memoria y eventos del diagnóstico 0.11

El APK compone tres pruebas cerradas en Rust. El primer programa conserva
el control sin traductor y el rechazo en CPL 3. Los otros dos utilizan
imágenes independientes de 44 KiB. Las tablas, pilas y programas se
construyen de nuevo en cada ejecución. Todos los accesos invitados a datos
pasan por operaciones de longitud comprobada sobre un arreglo de bytes.
Las direcciones no canónicas y los desbordamientos fallan antes de escribir.

El JIT de las dos imágenes solo recibe MOV inmediato a EAX, ECX o EDX y
dos formas de ADD inmediato sobre registros. Las demás operaciones se
interpretan en Rust. No se aceptan rutas, código externo ni punteros del
usuario. Los límites de 32 y 48 pasos evitan una espera indefinida.

### Entrega de eventos

El primer recorrido carga GDTR e IDTR desde operandos relativos a RIP y
ejecuta LTR sobre un descriptor disponible. La prueba usa una TSS de 104
bytes. El modelo implementa puertas de interrupción y trampa de 64 bits,
segmentos de código no conformes y una pila plana. Al cambiar de nivel
consulta la pila de la TSS. Una entrada IST explícita tiene preferencia.
Guarda SS, RSP, RFLAGS, CS y RIP en palabras de 64 bits y agrega el código
de error cuando procede. El manejador retira ese código antes de IRETQ.

El segundo tramo del recorrido provoca una protección al intentar escribir
CR2 en CPL 3. El manejador de prueba conoce la longitud de esa instrucción.
Retira el código, modifica la dirección guardada y usa IRETQ para volver a
CPL 3. Esto demuestra la continuidad del estado. Saltar instrucciones no es
una política de recuperación para un kernel real.

Usamos el [manual de Intel sobre interrupciones en modo de 64 bits](https://www.intel.com/content/dam/support/us/en/documents/processors/pentium4/sb/25366821.pdf#page=201)
como referencia para el formato de las puertas y la pila.

### Llamada rápida

Otra imagen programa EFER, STAR, LSTAR, FMASK, GS_BASE y KERNEL_GS_BASE
mediante WRMSR y RDMSR. El modelo también admite FS_BASE. Solo SCE varía en
EFER y el modo largo ya está activo. SYSCALL guarda el retorno en RCX y las
banderas en R11. Aplica la máscara y selecciona el destino de LSTAR. El
servicio invitado intercambia GS dos veces y ejecuta una suma. SYSRETQ
verifica el destino antes de volver a CPL 3. Se comprueba que RSP permanezca
intacto. No participa el despacho de llamadas de Android.

La [referencia de instrucciones de AMD](https://www.amd.com/content/dam/amd/en/documents/processor-tech-docs/programmer-references/24594.pdf)
y las descripciones de [SYSCALL](https://www.felixcloutier.com/x86/syscall)
y [SYSRET](https://www.felixcloutier.com/x86/sysret) documentan los campos
y las transiciones usadas para diseñar las pruebas.

## Memoria paginada y arranque protegido

El despachador de [CPU](../../shell/prisma-system/src/cpu.rs) obtiene solo
los bytes necesarios para el subconjunto admitido. El código de las pruebas
permanece fijo. Las instrucciones de registro permitidas pasan por el JIT
de Prisma. Para la fase de 32 bits solo se traduce MOV r32,imm32. Usamos
el mismo efecto en registros inicialmente extendidos con ceros. Un byte
INC o DEC de 32 bits no se interpreta como prefijo REX.

La cuarta imagen arranca con segmentos planos de 32 bits ya cargados,
CR0.PE activo y paginación apagada. La RAM física de 56 KiB contiene la
GDT y las tablas iniciales. El código en 0x8100 carga GDTR con seis bytes,
activa CR4.PAE, escribe CR3 con 0xd000, programa EFER.LME y NXE y activa
CR0.PG. La raíz de la dirección cero se deja inválida. La instrucción
siguiente se obtiene con traducción de páginas y código de compatibilidad.
El salto lejano exige un descriptor de código presente en CPL 0 con L=1
y D=0 antes de transferir el control a 0x2000. LMA depende del estado
activo. Véase [AMD, activación del modo largo](https://www.cs.wm.edu/~smherwig/readings/manuals/amd/sdm/amd64_arch_programmers_manual-vol2-system_programming.pdf#page=553).

La [MMU](../../shell/prisma-system/src/mmu.rs) admite 48 bits lineales y 40
físicos en cuatro niveles. Las hojas de 4 KiB, 2 MiB y 1 GiB pueden apuntar
fuera del respaldo físico. Ese acceso se rechaza como error del modelo.
Se combinan los permisos U/S, R/W y NX a través de los niveles, se comprueba
CR0.WP y se actualizan A y D. Una escritura que cruza dos páginas valida
ambos destinos antes de copiar los datos. Los bits de las tablas pueden
cambiar durante la traducción. Las entradas de TLB por vCPU guardan números
de página invitados. Escribir CR0, CR3, CR4 o cambiar NXE las invalida.
INVLPG [RAX] vacía la TLB completa, también para hojas grandes.

La lectura desde CPL 3 en 0x10000 provoca #PF(4). El manejador lee CR2,
escribe la PTE en 0xb080, ejecuta INVLPG e IRETQ. El procesador reintenta el
mismo MOV. Después se suma uno y se guarda 42 en 0xc000. El programa
comprueba también las marcas A y D. El despachador entrega fallos de página
tanto en la obtención de instrucciones como en operandos. Si falla la
entrega de #GP por paginación, intenta entregar #PF. Una segunda excepción
contributiva durante #GP o un nuevo fallo de página o de descriptor durante
#PF llevan a #DF. Si también falla la entrega de #DF por estas causas, se
detiene esa vCPU hasta recrearla. Véase [Intel, clasificación de excepciones](https://www.intel.cn/content/dam/www/public/us/en/documents/manuals/64-ia-32-architectures-software-developer-vol-3a-part-1-manual.pdf#page=214).

### Reutilización de código ejecutable en 0.14

La [caché por vCPU](../../shell/prisma-system/src/jit.rs) conserva hasta
32 traducciones de una instrucción. Cada entrada posee un bloque sellado
por [prisma-runtime](../../shell/prisma-runtime/src/executor.rs). El dueño
mantiene el mapeo ejecutable durante la llamada y lo libera con el Drop de
ExecBuffer al reemplazar la entrada, limpiar la caché o destruir la máquina.
Una traducción fallida deja libre su posición. No se cambia una página de
código ejecutable a modo escritura para actualizarla.

En cada paso la MMU vuelve a comprobar la ejecución antes de consultar la
caché. Solo se reutiliza código cuando coinciden el modo, la dirección
lineal y todos los bytes de la instrucción. La comparación cubre escrituras
por un alias físico y evita conservar un puntero a la RAM del invitado.
Este criterio presupone operaciones de registro sin direcciones físicas
incrustadas y una sola vCPU. Extenderlo antes de enlazar bloques o integrar
operandos de memoria en el JIT.

La quinta imagen ejecuta tres veces ADD en 0x270a mediante LOOP, deja 41
en RAM y coloca MOV EAX,42 seguido de HLT escribiendo en 0x1070a. Tras
JMP al mismo RIP se exige el valor 42, dos reutilizaciones y una
sustitución. El contador mide la reutilización en esa prueba, sin
extrapolarlo al tiempo de cuadro del escritorio.

### Límites del modelo

CPUID expone un perfil de prueba de Prisma con MSR, PAE, SYSCALL, NX,
páginas de 1 GiB, modo largo y anchos de dirección. No anuncia SIMD.
La cobertura de cada familia es parcial. Faltan modo real y paginación
heredada, excepciones de 32 bits, más formas de operandos y descriptores,
invalidación de bloques enlazados y validación general del ISA.
El vector 32 se inyecta de forma determinista. Faltan reloj, APIC y una
consola del kernel. Rechazar cualquier imagen distinta de la fijada para el ensayo de laboratorio.

## Entrada directa de laboratorio del kernel amd64

Desde 0.15 hay dos pruebas independientes. CPU x86-64 conserva las cinco
imágenes cerradas. Kernel amd64 aparece cuando existe el archivo privado
`no_backup/parrot-7.5-amd64.vmlinuz`. No hay importador genérico ni rutas
elegibles por intent. El APK excluye el kernel y la ISO.

La entrada acepta solo la longitud y la huella del vmlinuz extraído de la
ISO de referencia. Se calcula SHA-256 sobre los mismos bytes que recibe
el cargador antes de interpretar la cabecera o reservar la RAM. Este control
acota el ensayo a una versión conocida. No establece procedencia por sí
solo. La validación previa del medio figura en el [registro del dispositivo](../HANDOFF/PRISMA-PARROT-X86-SM-X910.md).

### Dependencias internas

Reutilizar `prisma-cache` para su función SHA-256 evita otro proveedor.
`prisma-ir` y `prisma-decoder`, antes dependencias de pruebas del módulo,
ahora son directas para interpretar los operandos con la MMU de sistema
y distinguir los bloques que admite el backend ARM64. Los tres módulos
ya se resolvían en el workspace. No se incorpora ningún emulador externo.

### Contrato

[linux.rs](../../shell/prisma-system/src/linux.rs) prepara una vCPU y
96 MiB de memoria privada siguiendo el [protocolo de entrada Linux x86-64](https://docs.kernel.org/arch/x86/boot.html).
Valida tamaño, cabecera, versión, alineación, relocación y rango de
inicialización. La carga usa la base preferida del kernel. La GDT define
CS 0x10 y datos 0x18. RSI apunta a la página de parámetros en 0x10000.
Los argumentos, el mapa E820 y la memoria de inicialización cuentan con
traducción identidad. Se entra en modo largo con interrupciones deshabilitadas
en la base más 0x200. No intervienen firmware, initramfs o disco.

[scalar.rs](../../shell/prisma-system/src/scalar.rs) interpreta operaciones
escalares del IR y efectúa accesos por la MMU. Difiere la publicación de
registros y banderas hasta completar la escritura del operando. MOVS y STOS
avanzan por elemento para poder reanudar una operación parcial. Los bloques
que pasan al traductor se limitan a instrucciones de registro y operaciones
de IR autorizadas. Los accesos de memoria nunca usan la dirección lineal del
invitado como dirección del proceso Android. El código de prueba del host
permite ejecutar también esos bloques en el intérprete. La selección del
intérprete de referencia solo existe con cfg(test).

La huella de recorrido combina RIP y los 16 registros generales tras cada
instrucción. Permite contrastar dos recorridos del mismo motor. No acredita
toda la memoria, las banderas, la semántica de cada instrucción ni el
arranque del sistema. El informe muestra el último RIP completado, el de
detención y la causa. No avanzar el RIP al encontrar un opcode desconocido.

### Caché de decodificación y puerto serie en 0.16

Para una vCPU se conservan 32 instrucciones de IR de modo largo. Se
comparan RIP y los bytes completos tras comprobar el permiso de ejecución
de cada byte. El contenido se vuelve a decodificar en la primera
diferencia. El coste de reservar, traducir y sellar bloques de código ARM64
se contabiliza por separado. El despacho actualizado admite, entre otros,
CMOV con memoria, desplazamientos variables, ADC, SBB, IMUL y DIV e IDIV
de registros. El fallo de división guarda la dirección de reintento
sin código de error. La prueba de host mantiene la huella a 65 536 pasos
del ensayo 0.15.

El [puerto serie](../../shell/prisma-system/src/serial.rs) implementa el
subconjunto de COM1 por sondeo, en 0x3f8 a 0x3ff. La vCPU posee sus
registros, divisor, estado y salida. Las escrituras de configuración del
divisor y de bucle local jamás entran en la salida. Se guardan los
primeros 4 KiB transmitidos y se cuentan los bytes descartados. El puerto
no se conecta al hardware del host. Se devuelve un error explícito por
puertos desconocidos. Este modelo carece de IRQ, temporización y entrada
interactiva.

La línea de órdenes de laboratorio usa `console=ttyS0 earlyprintk=serial
nokaslr`. La opción final se eligió para repetir direcciones en una prueba
acotada, sin disco ni red y con una única imagen. No propagarla a la
configuración de uso normal. La traza se detiene al detectar una
instrucción pendiente o un límite de 1 048 576 instrucciones. El contador
de REP representa una instrucción por repetición completa, no una por
elemento. Cada REP tiene además un límite de 4 194 304 elementos.

### Verificación del ELF y cachés en 0.17

El límite físico sube a 16 777 216 instrucciones. El ensayo corto en
WSL usa 1 048 576 y la prueba extendida permite ajustar el presupuesto
con `PRISMA_LAB_STEPS` hasta 2^30. La variable solo existe en el
binario de pruebas. El cálculo final de SHA-256 lee una vista prestada
de la RAM física, a partir de 0x1000000. El laboratorio compara el primer
MiB con una referencia independiente obtenida en WSL del flujo Zstandard
del vmlinuz. Solo la prueba del host contiene el valor esperado. La
comparación cubre ese intervalo y ese instante. La reubicación posterior
del ELF puede volver a cambiarlo.

Se añaden las extensiones de signo del acumulador, rotaciones, corrimientos
de 16 bits, exploración de bits con prefijo F3 bajo el CPUID actual,
operaciones aritméticas de byte, NOP con prefijos e IMUL con memoria e
inmediatos. Las lecturas de memoria pasan por la MMU y el intérprete
retiene el resultado hasta que la operación pueda completarse. Las
operaciones de byte sin REX que nombran AH, CH, DH y BH se resuelven en
el intérprete del modo sistema. Su representación genérica en el IR aún
necesita distinguirlas de SPL, BPL, SIL y DIL para el JIT.

Las cachés por vCPU tienen cuatro vías por conjunto con reemplazo LRU.
Se permiten hasta 128 conjuntos de código ejecutable y 512 de IR. El
límite es de entradas, no de bytes. Un fallo en una traducción de
reemplazo libera el mapeo anterior de esa vía. El código se vuelve a leer
con los permisos vigentes en cada acceso. Se mantienen las pruebas de
alias, cambio de modo, colisiones, orden LRU y destrucción.

### Prueba extensa y evidencia de entrada en 0.18

El panel ejecuta una prueba breve de 16 777 216 instrucciones. Al terminar
por presupuesto se puede iniciar otra desde cero con un máximo de
4 294 967 295. Cada 1 048 576 instrucciones retiradas, Rust informa al
hilo de trabajo de Android del contador, RIP, instrucciones vía JIT y
tamaño de la última muestra. El panel limita la actualización visible y
deja el hilo principal libre. Detener se atiende entre instrucciones.
Una REP en curso puede retrasar la cancelación. Al ocultar la actividad
se cancela el ensayo. El código de la vCPU, la RAM y los mapeos del JIT
pertenecen a la ejecución en curso y se liberan al salir del bucle.

Con el vmlinuz fijado por SHA-256, la prueba observa los primeros 4, 8,
16 y 32 MiB del ELF y finalmente sus 64 253 108 bytes. Busca el sufijo de
ocho bytes de cada intervalo cada 1 024 instrucciones después de la prueba
breve. El sufijo solo sirve como señal para tomar la muestra. La evidencia
es el SHA-256 de **todo** el intervalo. La referencia se calcula por
separado con libzstd y solo se compara automáticamente en pruebas del
host. El APK muestra la última huella calculada para su contraste externo.
No se inyectan instrucciones, saltos, datos ni resultados en la vCPU.

Al muestrear el ELF completo se leen la entrada y los encabezados PT_LOAD
del propio invitado. Para esta imagen sin aleatorización, la entrada
física se busca dentro de los bytes de archivo de cada segmento. El
observador guarda los 16 primeros bytes y comprueba que coincidan en
la dirección física de destino al retirarse la instrucción con ese RIP.
Depende del mapa identidad inicial. La comparación no se usa para cambiar
el destino ni para cargar el segmento. No usar esta observación como
prueba general de arranque con KASLR, mapeos no identidad u otro kernel.

El perfil reconoce las sugerencias PREFETCH admitidas por el decodificador
y ENDBR64 con CET ausente. Se añaden LGDT y LIDT con desplazamiento de
ocho bits sobre RSP, LEAVE de 64 bits y cargas de DS, ES y SS desde la
GDT. El subconjunto comprobado requiere datos planos, escritura habilitada
y bit de acceso ya establecido. MOV SS mantiene la inhibición de IRQ hasta
la siguiente instrucción. Quedan fuera los descriptores no planos, la LDT
y la actualización del bit de acceso en memoria.

La primera copia de un segmento PT_LOAD usa 4 200 148 palabras de
64 bits. El límite anterior de 4 194 304 impidió esa copia después de
descomprimir. El nuevo máximo de 8 388 608 elementos limita cada REP
a 64 MiB o menos. Se valida cada acceso. Un fallo deja RCX, RSI y RDI
en el elemento pendiente y no adelanta RIP.

### Pila, paginación e instrucciones de bits en 0.19 y 0.20

La CPU de sistema usa la MMU con el nivel de privilegio actual para
[PUSHF y PUSHFQ](https://www.felixcloutier.com/x86/pushf:pushfd:pushfq)
y [POPF y POPFQ](https://www.felixcloutier.com/x86/popf:popfd:popfq).
La copia apilada excluye RF y VM. Al restaurar se preservan VIF y VIP.
Solo el anillo 0 puede cambiar IOPL y la escritura de IF se decide con
el IOPL anterior. El cambio de RSP y de las banderas espera a que termine
la lectura o escritura completa, incluido el posible cruce de página.

En un acierto de la caché de IR se vuelven a comprobar el permiso de
ejecución y los bytes. Una instrucción contenida en una página requiere una
sola traducción para la comparación. Si cruza el límite se deja de leer al
encontrar la primera diferencia. Esto evita una falta de página espuria
cuando el invitado sustituye la instrucción por otra más corta.

La familia [BT con inmediato](https://www.felixcloutier.com/x86/bt)
usa el ancho seleccionado por el prefijo. Los bits altos del inmediato
se ignoran. El cálculo relativo a RIP incluye el inmediato final.
El intérprete ejecuta las operaciones Compare y StoreCarry del IR y
publica CF tras validar la escritura de memoria. La forma con índice
en registro admite destino registro. Las variantes con LOCK siguen
fuera del subconjunto y requieren semántica atómica antes de aceptarlas.

El ensayo incorpora DIV e IDIV de 32 y 64 bits con divisor relativo a
RIP y LGDT y LIDT sobre RSP sin desplazamiento. La escritura de CR4
admite PGE. Se conserva la invalidación completa de la TLB al cambiar
CR3 o CR4, incluidas las entradas globales. No se amplía CPUID.

### Bases de segmento en 0.21

La CPU acepta MOV con un operando de memoria con prefijo FS o GS.
El decodificador produce LoadSegBase, que el intérprete evalúa en cada
acceso leyendo la base de la vCPU. La entrada en caché contiene la
operación, nunca el valor de la base. Tras sumar el desplazamiento
y la base como enteros de 64 bits, la MMU verifica la dirección lineal
y los permisos. No se pasan direcciones del invitado al JIT de registros.

Las pruebas cubren el cambio de base con WRMSR y SWAPGS, el segundo
acceso con el mismo IR, la diferencia entre AH y SPL, un desplazamiento
que envuelve el espacio de 64 bits y una escritura que cruza a una página
de supervisor. Otros usos del prefijo de segmento siguen sin habilitarse.

### Aritmética relativa a segmento en 0.22

La lista de instrucciones con FS o GS incluye formas de memoria de ADD,
OR, AND, SUB, XOR, CMP, TEST, MOVZX y MOVSX. Se exige LoadSegBase en
el IR. La prueba de SUB con origen relativo a RIP comprueba ambos destinos
de JE y un fallo de lectura sin modificar las banderas ni el destino.

La prueba `upper_half_refetches_code_after_address_space_changes`
alterna dos raíces de paginación mediante MOV CR3. Ambas resuelven
0xffff800000002000, una con ADD ECX,1 y otra con ADD ECX,2.
La secuencia esperada es 1, 2, 4, 5. En ARM64 se exige una
reutilización de código y dos reemplazos. Al retirar el permiso de
ejecución, la misma dirección debe provocar #PF(17) antes de modificar
ECX. Se prueba una traducción individual sin enlaces entre bloques.

### Descriptores en modo largo en 0.23

El decodificador Rust expone `system_memory64` para LGDT, LIDT e
INVLPG con direccionamiento de 64 bits. Reutiliza ModR/M, SIB, prefijo
REX opcional y desplazamientos con signo. La CPU lee bytes de instrucción
hasta completar el operando. El cálculo de la dirección no accede a la
memoria apuntada. Tras validar el privilegio, las cargas de tabla leen
los diez bytes con la MMU antes de modificar el registro de tabla.
INVLPG conserva la invalidación conservadora sin leer la página indicada.

Una prueba instala una IDT mediante LIDT [RDI], intenta reemplazarla con
un descriptor truncado por un fallo de página y entrega #GP por la puerta
de la primera tabla. Otra prueba sitúa el último byte de la instrucción
junto a una página ausente y comprueba el fallo solo si falta el SIB.
La ruta de 32 bits conserva su descriptor de seis bytes y su dirección
absoluta de 32 bits. No se habilitan prefijos de tamaño de dirección
ni cambios de privilegio adicionales en esta familia.

### Comparación e intercambio con una vCPU en 0.24

La ruta de sistema usa el IR AtomicCmpxchg para operandos de memoria
de 8, 16, 32 y 64 bits. El decodificador incluye los prefijos y la
longitud completa en la dirección relativa a RIP. La MMU verifica el
acceso como escritura, incluidas ambas páginas si las hay, antes de leer
el valor de comparación. [CMPXCHG](https://www.felixcloutier.com/x86/cmpxchg)
requiere una escritura también si la comparación falla. En ese caso se
reescribe el valor leído y se actualiza el acumulador. Los cambios de
registros, banderas y RIP solo se publican tras completar la escritura.

Esta operación es indivisible dentro del modelo de una vCPU. La máquina
posee la RAM de forma exclusiva durante el paso completo. Ningún otro
hilo, dispositivo ni callback accede a esos bytes durante la operación.
Antes de añadir SMP, DMA concurrente o memoria compartida hace falta
un modelo de sincronización común para todos los lectores y escritores.
La prueba no valida el orden de memoria de varias CPU ni habilita CX8.

### Incrementos y cadenas de bits en 0.25 y 0.26

El intérprete usa el mismo acceso exclusivo de una vCPU en INC y DEC
sobre memoria. El IR conserva CF y calcula las otras banderas con el
ancho elegido. El acceso inicial valida escritura en todas las páginas.
La ruta de [LOCK](https://www.felixcloutier.com/x86/lock) se limita a
formas de memoria comprobadas. Se rechazan LOCK BT, LOCK sobre registros
y las operaciones de control de flujo que comparten el opcode FF.

Para [BT](https://www.felixcloutier.com/x86/bt),
[BTS](https://www.felixcloutier.com/x86/bts), BTR y BTC, el decodificador
de sistema amplía el índice de registro con signo, calcula el desplazamiento
de la palabra y usa los bits bajos como posición interna. La dirección
efectiva inicial puede estar desalineada. Solo se alinea el desplazamiento.
Para un índice inmediato se conservan el desplazamiento codificado y la
máscara de ancho. BT permite memoria de solo lectura. Las tres operaciones
con escritura verifican permisos incluso cuando el nuevo bit vale lo mismo.

La ruta de sistema y la de registros comparten la extracción del bit
original y la publicación de CF. El decodificador general sigue rechazando
las formas bloqueadas de esta familia. La operación con memoria requiere
exclusividad durante el paso completo. El código JIT de registros nunca
recibe estas direcciones invitadas.

### Llamada directa con CS y control diferencial en 0.27

Solo en la ruta de sistema en modo largo, el patrón exacto `2e e8 rel32`
usa el decodificador de CALL sobre el opcode en RIP+1. El prefijo también
cuenta en los seis bytes que compara la caché. La dirección de retorno
es RIP+6 y el destino suma a ese valor el desplazamiento con signo. El
almacenamiento de la pila sigue pasando por la MMU antes de publicar RSP
y RIP. Una instrucción truncada por falta de página y una pila partida
tienen pruebas distintas. Sigue vigente la política del decodificador
general para prefijos de CALL.

En Linux x86-64, el test `differential_bit_strings_against_native_x86_64`
ejecuta instrucciones fijas en el procesador del equipo. Se contrastan
48 bytes de memoria y ambas copias de CF con el intérprete paginado,
en 168 combinaciones de cuatro operaciones, tres anchos, siete índices
y dos patrones iniciales. El código ensamblador existe solo dentro del
test de x86-64. Cada instrucción utiliza un búfer privado de la pila con
alineación de 64 bytes y un índice acotado. No necesita memoria ejecutable
asignada en tiempo de ejecución ni se incluye en el APK.

### Excepciones de arranque y dirección efectiva de CMP y TEST

Cuando HLT termina un paso se informa de esa instrucción y del RIP de
reanudación por separado. La CPU ya no solicita los cuatro bytes de la
siguiente instrucción para formar ese informe. Solo se informa de la
última excepción entregada, si la hubo. Un #PF durante la descompresión
puede ser normal. Para diagnosticar una parada se contrasta el RIP
culpable con la dirección lineal de CR2 y el flujo de control del ELF.
La traza acotada conserva hasta doce pares de RIP en la mitad alta que
quedan fuera de una distancia hacia delante de 1 a 15 bytes. Puede omitir
saltos cortos y no permite reconstruir una pila de llamadas. La interfaz
muestra los tres más recientes.

El diagnóstico de la 0.28 detectó que las formas 3A y 3B de CMP y 84 y
85 de TEST podían emitir una referencia relativa a RIP con base cero.
La 0.29 comparte entre estas operaciones y las formas 38 y 39 de CMP el
cálculo de dirección y la carga de operandos. Se calcula el RIP siguiente
con el PC del opcode y la longitud del opcode, ModR/M, SIB y desplazamiento.
El PC del opcode ya incluye los prefijos. Solo después se escoge el orden
de la resta o la operación AND, sin almacenar resultados en los operandos.
Se mantienen las comprobaciones de paginación, la lectura del dato en
cada ejecución y el tratamiento de FS y GS que corresponda.

Las demás llamadas a `emit_addr_with_size` sin PC deben auditarse antes
de habilitar sus formas relativas a RIP en la CPU de sistema. Incluyen
las variantes de memoria de grupo 2, grupo 4, ADC, SBB, XADD, XCHG,
POP, POPCNT, LZCNT, TZCNT, BSF, BSR, MOVBE, MOVNTI, CRC32C y ciertas
rutas vectoriales. Cada caso requiere considerar sus bytes de escape y
los inmediatos posteriores al ModR/M. Este cambio cubre CMP y TEST.

En 0.29, las formas F6 y F7 de TEST con inmediato admiten FS y GS
exclusivamente para memoria y el subopcode 0. En 0.30 se añaden INC y
DEC de memoria con esos segmentos en los subopcodes 0 y 1 de FF. La
dirección segmentada se calcula en cada ejecución a partir de la base
vigente, aun si la decodificación estaba en caché. Las formas indirectas
de control de flujo de FF con esos prefijos continúan fuera del perfil.

### SETcc con destino en memoria · 0.31

Se aceptan las 16 condiciones con ModR/M de memoria en la CPU de
sistema. El decodificador utiliza Select y una escritura de ocho bits.
SETP y SETNP en memoria leen PF mediante LoadRflags y una comparación
temporal, igual que las pruebas de paridad de los saltos. El mismo
mecanismo evalúa el acarreo para SETB y SETAE. Las banderas temporales
no se copian al estado arquitectónico. El camino de registro de la CPU
de sistema mantiene su tratamiento de AH a BH y de REX.

Con un acierto de caché se vuelven a leer registros y banderas. La MMU
valida el destino aun cuando el resultado sea cero. La CPU solo avanza
RIP después de escribir el byte. LOCK queda excluido y los accesos
a memoria permanecen en el intérprete de IR. No cambia el CPUID.

### Operaciones con LOCK en la ALU · 0.32

Se admiten ADD, OR, AND, SUB y XOR cuando el destino es memoria y la
fuente un registro o un inmediato. Las comprobaciones del ModR/M
excluyen los destinos de registro, CMP, ADC y SBB de esta ampliación.
Se mantiene el contrato de propiedad exclusiva de la RAM durante el
paso de la única vCPU. Antes de incorporar SMP habrá que verificar otra
vez la atomicidad y el orden de memoria.

En la caché de decodificación se clasifica el acceso de lectura para
escritura una vez por instrucción. Cuando los bytes siguen vigentes, se
usa esa clasificación con los registros y traducciones actuales. Para
estas cinco operaciones con y sin LOCK se validan las dos páginas antes
de leer un operando partido y se conserva el error de escritura. Los
cambios a memoria y banderas se publican después de comprobar el destino.

En Linux x86-64, `differential_locked_alu_against_native_x86_64` usa
instrucciones nativas con datos locales para contrastar 80 casos de
fuente registro. Se comparan los ocho bytes completos, la fuente y las
banderas definidas. AF queda fuera de la comparación en las operaciones
lógicas. Las pruebas portátiles cubren inmediatos, direcciones relativas
a RIP, fallo de escritura y reintento.

### Lectura de selectores y retorno por IRETQ · 0.33

La ruta de sistema acepta [MOV desde un registro de segmento](https://www.felixcloutier.com/x86/mov)
en modo largo con dirección de 64 bits. El operando contiene el selector
visible de ES, CS, SS, DS, FS o GS. Se conservan las bases de FS y GS.
El destino de 16 bits preserva el resto del registro. Los destinos de
32 y 64 bits se extienden con ceros. En memoria se escriben dos bytes
incluso con REX.W. Los selectores reservados y los prefijos fuera del
perfil se rechazan. No se modifica la ruta de modo usuario.

El decodificador comparte el cálculo de dirección de las tablas y
de INVLPG. La lectura de código se detiene en cuanto el ModR/M, SIB
y desplazamiento están completos. El destino de memoria pasa por la
MMU antes de avanzar RIP. Se prueba una escritura partida con fallo
en la segunda página y reintento. El programa de control conserva las
instrucciones originales de Parrot desde MOV EAX,SS hasta IRETQ y
verifica el marco de cinco palabras tanto con SS nulo como con SS de
datos de núcleo. Las comprobaciones de descriptores y privilegios las
realiza el mismo IRETQ que ejecuta la CPU del APK.

### XOR entre registros con prefijos CS · 0.34

El [código de llamadas estáticas de Linux](https://github.com/torvalds/linux/blob/master/arch/x86/kernel/static_call.c)
incluye una secuencia de cinco bytes para poner EAX a cero en el espacio
de un CALL. En modo largo la ruta de sistema admite uno o más prefijos
CS seguidos de 31 con ModR/M de registro y respeta el límite de quince
bytes. El decodificador y el traductor ordinarios reciben la instrucción
completa. La ruta nueva excluye operandos de memoria y combinaciones con
LOCK. Se conserva la longitud y cada byte de la clave para volver a
validar el código antes de reutilizar IR o bloques ejecutables.

La prueba sobre código modificable empieza con un CALL, lo reemplaza
por XOR, repite la instrucción y modifica únicamente el ModR/M final.
Se verifican RAX, RSP, RIP y las banderas definidas. En la S9 Ultra se
exigen un acierto del JIT y un reemplazo, y se vuelve a ejecutar el CALL.
El ensayo del kernel en WSL comprueba por separado los bytes de la RAM
invitada antes y después del cambio. Las comprobaciones de direcciones
específicas de la imagen se compilan únicamente en las pruebas.

### IN y OUT de 8, 16 y 32 bits · 0.36

La CPU acepta las formas de [IN](https://www.felixcloutier.com/x86/in)
y [OUT](https://www.felixcloutier.com/x86/out) con DX o puerto inmediato
en el perfil largo. Se extrae el ancho del opcode y del prefijo 66.
Se verifica CPL frente a IOPL antes del dispositivo. La protección sigue
siendo conservadora mientras falte el mapa de permisos de E/S de la TSS.
Las lecturas a AL o AX conservan los bits superiores y las lecturas a
EAX extienden con ceros. Los puertos ajenos al perfil devuelven un
error sin avanzar RIP. No se reenvía E/S al anfitrión.

El [acceso PCI temprano de Linux](https://github.com/torvalds/linux/blob/master/arch/x86/pci/early.c)
escribe la dirección en 0xCF8 y consulta datos entre 0xCFC y 0xCFF.
En [el mecanismo 1 de PCI](https://wiki.osdev.org/PCI),
el perfil implementa el registro de dirección convencional de 32 bits
por máquina, con espacio de 256 bytes por función. Solo se aceptan
transferencias alineadas en la ventana de datos habilitada. Las
funciones ausentes devuelven unos del ancho solicitado y las escrituras
no crean estado de dispositivo. Un acceso a la ventana deshabilitada
queda como puerto sin implementar.

Este perfil tiene el bus vacío. Faltan la incorporación de funciones,
BAR, interrupciones y los dispositivos VirtIO de F3-SYS-002.
COM1 conserva su interfaz de ocho bits. El registro de configuración
se reinicia con la máquina y no tiene recursos externos.
### AF en las operaciones lógicas de la ALU · 0.36

[XOR](https://www.felixcloutier.com/x86/xor) deja AF indefinida.
Para que el resultado de PUSHFQ sea reproducible, el intérprete de
sistema conserva el valor anterior de AF en XOR, OR y AND, igual que
el traductor ARM64 cuando el decodificador omite el productor de AF.
PF se calcula a partir del resultado. CMPXCHG sigue calculando AF y PF
con la resta, incluso cuando el IR de comparación omite esos campos.
Las pruebas cubren ambos valores iniciales de AF, la secuencia de pila
observada en el kernel y actualizaciones de memoria con LOCK.

### XCHG con ModR/M · 0.37

El [intercambio XCHG](https://www.felixcloutier.com/x86/xchg) usa dos
lecturas antes de escribir los registros y mantiene las banderas
aritméticas. Con 86 E0 sin REX, AH y AL comparten RAX. El intérprete
mantiene los otros 48 bits y RSP. El JIT de sistema rechaza los bytes
altos heredados. Con 40 86 E0, Prisma selecciona SPL y AL y ya puede
usar la ruta de registros de ARM64.

Para 86 y 87 con memoria, el decodificador incluye prefijos y
desplazamiento en el cálculo de la dirección relativa a RIP. El IR
AtomicXchg usa la MMU con permisos de escritura en todos los fragmentos,
con o sin LOCK. Solo se publica el nuevo registro tras la escritura.
La exclusión depende de la propiedad de la RAM por la única vCPU
durante todo el paso. Para SMP o DMA concurrente habrá que revisar ese
supuesto. El perfil de sistema rechaza LOCK entre registros.

### Productos de doble ancho con F6 y F7 · 0.38

En la CPU de sistema, [MUL](https://www.felixcloutier.com/x86/mul) e
[IMUL de un operando](https://www.felixcloutier.com/x86/imul) pasan
por el intérprete del IR de Rust. El decodificador lee los operandos
antes de escribir el resultado. Usa AX para 8 bits y el par de registros
de datos y acumulador para 16, 32 y 64 bits. En 64 bits se interpretan
Mul y UMulHi o SMulHi. La mitad superior se calcula con u128 o i128.
La caché conserva el tamaño decodificado y si el producto tiene signo.

CF y OF reflejan si la mitad superior difiere de cero en MUL o de la
extensión de signo de la mitad inferior en IMUL. Las demás banderas
aritméticas, indefinidas para estas formas, mantienen el valor anterior.
No usar la ruta de JIT restringido hasta que pueda publicar también
las banderas del producto completo. Ante fallo de lectura se descartan
los registros y las banderas calculados localmente.

La prueba diferencial de x86-64 comprueba ambos productos para cuatro
anchos y seis pares de operandos por ancho. Compara RAX, RDX, CF y OF.
En ARM64 se comprueban además las formas del kernel, los alias de byte
alto y el reintento de una lectura mediante GS relativa al final de la
instrucción, con la segunda página de solo lectura.

### MOV inmediato a memoria mediante FS y GS · 0.39

La CPU de sistema usa `system_segment_mov_imm64` para C6 y C7
con FS o GS y destino en memoria. El decodificador de aplicaciones
conserva su rechazo de estos prefijos para MOV inmediato. El de sistema
reutiliza el cálculo de ModR/M, el tamaño y la extensión con signo del
inmediato. Rechaza registros como destino, LOCK, REP, VEX y direcciones
de 32 bits. El límite de longitud es de quince bytes.

La dirección relativa a RIP parte del final del inmediato. LoadSegBase
lee la base vigente en cada ejecución y StoreMem comprueba las páginas
antes de publicar el dato. La caché valida todos los bytes del código.
La prueba del kernel emplea dos bases GS y modifica el último byte
del inmediato. La prueba de FS verifica el fallo en la segunda página
y el reintento de escrituras de 16, 32 y 64 bits.

La prueba extensa con la imagen autorizada comprueba la huella en el
paso 1 028 945 432, el RIP tras el MOV y las marcas de versión y
activación de la consola serie temprana del kernel.

### DIV e IDIV con ModR/M y SIB · 0.40

El perfil largo de sistema decodifica [DIV](https://www.felixcloutier.com/x86/div)
e [IDIV](https://www.felixcloutier.com/x86/idiv) mediante
`system_division64`. Antes de tocar datos se solicitan los bytes de la
instrucción, incluidos SIB y desplazamiento. El cálculo de direcciones
comparte `system_address64` con las operaciones de tablas y de segmentos.
La lectura usa la MMU y las bases actuales de FS o GS. Se admiten
operandos de 8, 16, 32 y 64 bits. No se acepta LOCK ni la dirección de
32 bits con prefijo 67. La ruta de usuario sigue independiente.

La CPU calcula con un dividendo de doble anchura. El caso de byte usa
AX, con cociente en AL y resto en AH. Las divisiones de palabra
conservan los bits superiores de RAX y RDX. Las de 32 bits extienden con
ceros. Una lectura incompleta se traduce en fallo de página antes de
hacer la división. Un divisor cero o un cociente que no cabe producen
la excepción de división sin publicar las salidas. Las banderas de
estado indefinidas conservan sus valores previos.

La prueba del kernel reproduce el uso del resto tras el acceso mediante
RSP. Otras pruebas cubren el cruce de página del dato y de la instrucción,
el reintento, los alias de byte alto, REX y direcciones con índice
escalado. El recorrido extenso comprueba la huella anterior al DIV y
la dirección de retorno al flujo normal en 0xffffffff83b1edd8.

### Acarreo en las operaciones escalares · 0.41

[ADC](https://www.felixcloutier.com/x86/adc) consume CF como acarreo
y [SBB](https://www.felixcloutier.com/x86/sbb) lo consume como préstamo.
La vCPU usa el valor x86 de entrada en el IR. Conserva el ancho del
operando para calcular CF, OF, SF, ZF, AF y PF. El cálculo de la dirección
relativa a RIP incluye el tamaño de la instrucción completa. Una operación
de lectura y escritura debe comprobar el permiso de escritura incluso
cuando el resultado coincida con el valor original. Si falla se conserva
el estado anterior para reintentar.

En el host x86-64, la comparación de 144 casos con LOCK incluye 64 de
ADC y SBB. La garantía de exclusión en Prisma sigue limitada al modelo
actual de una sola vCPU. La secuencia de Parrot compara R8D con EAX,
actualiza una palabra de 32 bits en la pila y vuelve a leerla.

### Cargas por CPU y consola serie · 0.42

La forma de memoria de [MOVSXD](https://www.felixcloutier.com/x86/movsx:movsxd)
con FS o GS usa la ruta existente de direcciones de ModR/M. El PC
relativo incluye todos los prefijos y el desplazamiento. El IR conserva
la lectura de la base de segmento para que un acierto de caché lea la
base vigente. Se leen cuatro bytes incluso con un destino de 64 bits.
REX.W selecciona la extensión de signo. La escritura de un registro de
32 bits limpia su mitad alta. Se conserva el estado de las banderas.

La versión anterior transmitió 4 055 bytes por COM1 en el ensayo largo,
con solo 41 bytes libres. Se amplió el límite por máquina de 4 a 64 KiB,
con asignación bajo demanda y descarte contabilizado al saturarse. La
prueba del límite verifica el final de la captura, el recuento de exceso
y el estado inicial de una segunda máquina. La validación del kernel
sigue exigiendo cero descartes.

### Almacenamiento de las tablas de descriptores · 0.43

[SGDT](https://www.felixcloutier.com/x86/sgdt) y
[SIDT](https://www.felixcloutier.com/x86/sidt) en modo largo guardan dos
bytes de límite y ocho de base en la memoria de la vCPU. Se usa el mismo
cálculo de dirección de LGDT y LIDT. Se comprueban las páginas con el
privilegio del llamante antes de guardar los datos. Los valores proceden
de los registros del invitado. El perfil actual no admite activar
CR4.UMIP. Las cargas de tablas siguen requiriendo CPL 0.

La prueba de pila cubre el desplazamiento de seis bytes usado por el
kernel y protege los datos adyacentes. Otra prueba restaura una GDT
guardada y comprueba que LTR marca ocupado el descriptor de la tarea
en esa tabla. El caso de CPL 3 incluye el fallo de la segunda página,
la conservación de la primera y el reintento tras cambiar el mapa.

### CSTAR y lecturas condicionales con segmentos · 0.44

En 0.43 la ejecución llegó a WRMSR con ECX igual a 0xc0000083.
El [índice de MSR de Linux](https://github.com/torvalds/linux/blob/master/arch/x86/include/asm/msr-index.h)
identifica este registro como CSTAR. La vCPU conserva su valor separado
de LSTAR. La ruta de SYSCALL de 64 bits sigue consultando LSTAR. Queda
pendiente ejecutar llamadas desde modo de compatibilidad. Las escrituras
de direcciones no canónicas en los MSR de destino y base generan #GP(0)
antes de modificar el registro, según la especificación de
[WRMSR de AMD](https://www.scs.stanford.edu/~zyedidia/docs/x86/amd-manual-v3.pdf#page=543).

La ruta de diagnóstico del kernel llegó a un CMOVE relativo a GS.
La forma de memoria de [CMOVcc](https://www.felixcloutier.com/x86/cmovcc)
lee el operando aunque la condición sea falsa. El IR emite la carga antes
de la selección. Se validaron 16 condiciones por 32 combinaciones de
banderas con FS y SIB. Para GS se ejercitó la instrucción del kernel con
fallo de página, reintento y ambos resultados de ZF.

### Tabla local de descriptores en registros · 0.45

La vCPU conserva el selector, la base y el límite efectivo de la LDT.
[LLDT](https://www.felixcloutier.com/x86/lldt) con selector nulo
invalida la tabla. Con selector no nulo se verifica CPL 0, el índice
en la GDT, el tipo, la presencia y la dirección base antes de sustituir
el estado. La consulta del descriptor usa una lectura paginada de 16 bytes.
El índice máximo de un selector solo permite direccionar los primeros
64 KiB. El bit TI selecciona la LDT para buscar descriptores de segmento.
Se mantienen las restricciones de segmentos planos del perfil de CPU.

El diagnóstico comprueba #GP y #NP con el código de selector y el RIP
de la instrucción, un fallo de página y reintento, la conservación del
estado ante un fallo y la independencia de la GDT. Se incorporó
[SLDT](https://www.felixcloutier.com/x86/sldt) con destino de registro
de 32 o 64 bits y se generalizó LTR a los registros, incluido REX.B.
Quedan pendientes las formas de memoria y el destino de 16 bits de SLDT.

### Inicialización de registros de depuración · 0.46

La vCPU admite [MOV a y desde registros de depuración](https://www.felixcloutier.com/x86/mov-2)
en modo largo, con ModR/M de registro y REX.B. El estado reside en la
estructura de control de cada máquina. Las lecturas y escrituras exigen
CPL 0. Se modelan DR0 a DR3, DR6 y DR7. DR4 y DR5 son alias porque el
perfil actual no permite activar CR4.DE. Los 32 bits altos de DR6 y DR7
deben ser cero. El valor inicial de DR6 sigue las
[definiciones de Linux](https://github.com/torvalds/linux/blob/master/arch/x86/include/uapi/asm/debugreg.h).

La vCPU permite preparar direcciones y desactivar la depuración. Las
solicitudes de habilitar puntos de interrupción o detección general se
rechazan antes de modificar el registro, porque falta la entrega de #DB.
No se manipula ningún registro de depuración del host. Los ensayos
cubren los 16 registros generales, el reinicio, alias, privilegios, #GP,
la sombra de interrupciones y la lectura del último byte de una página.

### XADD con registros y memoria paginada · 0.47

[XADD](https://www.felixcloutier.com/x86/xadd) deja la suma en el
destino y el valor anterior del destino en el registro fuente. Para LOCK
el IR usa AtomicXadd. En esta máquina una sola vCPU tiene acceso exclusivo
a la RAM hasta confirmar la escritura y los registros. Sin LOCK se usa
la secuencia escalar. Ambas rutas comprueban permisos de escritura
antes de aceptar el operando en memoria. La dirección relativa a RIP
se calcula desde el final de la instrucción, incluidos los prefijos.

La prueba diferencial en WSL compara también el registro fuente con
x86-64 nativo. Entre los 160 casos con LOCK hay 16 de XADD. Se cubren
cuatro anchos, un registro usado como dirección y sumando, alias de
byte alto, el fallo de la segunda página y el reintento. Sigue pendiente
validar la exclusión entre varias vCPU.

### Desplazamientos y rotaciones sobre memoria · 0.48

El decodificador Rust resuelve ModR/M, SIB, desplazamiento e inmediato
para las formas de memoria de
[SAR, SHL y SHR](https://www.felixcloutier.com/x86/sal:sar:shl:shr)
y las rotaciones ROL y ROR en modo largo. Cuenta desde el final del
inmediato al calcular una dirección relativa a RIP. La vCPU suma la base
FS o GS activa y valida la escritura completa antes de operar. El cálculo
de valor y banderas se comparte con los registros. Se confirman las
banderas después de escribir el resultado. Quedan fuera RCL, RCR, /6,
LOCK y el prefijo de tamaño de dirección 67.

La prueba diferencial ejecuta 900 casos en x86-64 de WSL. Compara el
resultado en los ocho bytes y las banderas definidas para cinco operaciones,
cuatro anchos, cinco entradas y nueve cuentas por CL. Se comprueban aparte
la cuenta implícita de uno, el inmediato al final de una página, FS y GS
con índice escalado y el reintento tras #PF en la segunda página. El
primer fallo de la prueba de #PF se debió a la llamada directa al intérprete
de IR. La prueba ahora usa la entrada de sistema y reintenta con la vCPU.

### Consulta anticipada de IR y CMPXCHG con base por CPU · 0.49

En modo largo, la vCPU busca el RIP en su propia caché de IR antes de
clasificar el opcode. Una consulta sin coincidencia no asigna ni desaloja
entradas. Para cada acierto se vuelve a validar la ejecución de todos
los bytes mediante la MMU actual. Si cambian, la clasificación habitual
se hace desde el RIP original. Si la instrucción cruza de página y el
primer byte ya es distinto, se detiene el cotejo antes de leer la página
siguiente. Solo se insertan instrucciones escalares de modo largo. No se
guardan direcciones de datos ni permisos. El IR y el código nativo
conservan sus dueños y límites originales.

La vCPU admite CMPXCHG de memoria con FS o GS cuando el decodificador
produce LoadSegBase. Se usa AtomicCmpxchg en el intérprete de una sola
vCPU, con lectura para escritura incluso al fallar la comparación. La
prueba del kernel recorre los dos caminos del JNE con dos bases de GS
y el mismo RIP. Para FS se prueban los cuatro anchos relativos a RIP,
página de solo lectura y reintento. Las pruebas de caché cubren pérdida
de permisos, una sustitución por CLI al final de una página, cambio de
modo y conservación de las cuatro vías en caso de fallo de búsqueda.

### Inversión del orden de los bytes en registros · 0.50

El núcleo de sistema admite los opcodes 0F C8 a 0F CF ya representados
por Op::Bswap en el decodificador de Prisma. La ruta de referencia usa
swap_bytes para u32 o u64 y la ruta traducida usa el emisor existente
REV W o REV X. La escritura de 32 bits pone a cero la parte alta.
El cálculo conserva las banderas. La operación no realiza accesos a datos
en memoria y se admite en la lista de IR del JIT.

Se prueban los 16 registros con dos anchos y dos entradas en cada ruta
sobre ARM64. Se verifica el conjunto de registros, las banderas, el avance
de RIP y la reutilización. Se reproduce la secuencia observada en el
kernel con RSI, dos XOR y un almacenamiento que pasa por la MMU.
El final de página y el rechazo de formas con 66, LOCK, REP o GS se
verifican también de forma aislada.

### Tamaño de la caché de la vCPU · 0.51

La 0.50 alcanzó la escritura de Linux al puerto 0x43 pero requirió
23 438 045 instalaciones para 490 760 433 instrucciones JIT. Para
reducir las expulsiones se mantienen cuatro vías LRU y se aumenta el
número de conjuntos de 128 a 1 024 en código y de 512 a 2 048 en IR.
El límite por vCPU es de 4 096 traducciones y 8 192 entradas de IR.
El límite es de entradas. Una página por traducción equivale a 16 MiB
de código a plena ocupación en la SM-X910 con páginas de 4 KiB. Hay
que medir por separado equipos con páginas mayores, el IR y los metadatos.

Se mantiene la asignación bajo demanda de cada bloque, su liberación al
reemplazarlo y la comprobación del RIP, modo y bytes. En una segunda
vuelta sobre 1 024 direcciones diferentes se requieren 1 024 aciertos.
Al vaciar la caché se destruyen sus entradas y el siguiente acceso es
frío. La prueba de ocupación llena las 4 096 vías y verifica el vaciado.
La comparación con el mismo kernel obliga a conservar la huella al llegar
al puerto 0x43, los mensajes de SLUB y de aislamiento de tablas y el
primer acceso al i8254.

### Canal 0 del i8254 · 0.52

Cada máquina posee el contador, el divisor y dos registros de captura
independientes, uno de estado y otro de cuenta. El reloj de laboratorio
avanza un ciclo virtual de 100 MHz por paso completado. El dispositivo
calcula los pulsos de 1 193 182 Hz solo en los accesos de E/S, con
aritmética entera desde el origen. El perfil de entrada directa inicia
el contador en modo 2 binario, GATE alto y divisor 65 536. Es una elección
de configuración de la máquina. Este tiempo determinista no proporciona
entropía ni mide segundos de pared.

El comando 0xC2 captura estado y cuenta. IN AL devuelve primero el estado
y luego los bytes bajo y alto del mismo instante. Se conserva cada muestra
pendiente aunque el invitado envíe otro comando. El bit de cuenta nula
se borra al cargar el divisor. La primera carga se aplica al siguiente
pulso y los cambios de divisor al terminar el periodo en curso.
Las operaciones pasan por IOPL. Las configuraciones no admitidas detienen
el ensayo. Faltan IRQ0, otros modos, otros canales y avance en HLT.

Referencia de programación, [Intel 8254](https://www.cs.umb.edu/cs341/Intel8254/I8254PIT.pdf#page=8),
lectura de estado y cuenta y modo 2. La frecuencia nominal se aproxima
según el [capítulo 11 del chipset Intel](https://cdrdv2-public.intel.com/334658/7th-gen-core-family-mobile-u-y-processor-lines-i-o-datasheet-vol-1.pdf#page=88).

### IRQ0 y controlador 8259A · 0.53

Cada máquina conserva las máscaras y los registros de solicitud y servicio
de dos controladores en cascada por IRQ2. Al inicio ambas máscaras son 0xFF.
Se admite inicialización por flanco en modo 8086, prioridad fija, lectura
de IRR e ISR, fin de interrupción específico, no específico y automático.
La entrada física conectada es IRQ0. La cascada se prueba en aislamiento.
No se admiten rotación, sondeo ni modo de nivel. Las órdenes no admitidas
detienen la ejecución. El puerto POST 0x80 solo guarda el último byte
escrito en la máquina local. No modela demoras de un bus físico.

El temporizador calcula el ciclo de su siguiente flanco ascendente.
La vCPU comprueba la fecha antes de retirar otra instrucción. La máscara
del controlador, IF y la inhibición tras STI y MOV SS gobiernan la entrega.
Si HLT admite un despertar, se avanza al próximo flanco virtual sin esperar
al reloj del anfitrión. Un flanco pendiente se entrega antes de avanzar.
La prueba de CPU usa un divisor de 3 y verifica los ciclos 336 y 587,
el vector 32, la pila, el fin de interrupción, IRETQ y el retorno exacto.
Esta prueba aislada no acredita que Linux ya haya habilitado IRQ0.

Referencias de programación, [Intel 8259A](https://www.scs.stanford.edu/26sp-cs212/pintos/specs/8259A.pdf#page=17)
y [retardos de E/S de Linux](https://github.com/torvalds/linux/blob/master/arch/x86/kernel/io_delay.c).

### Reloj de calendario del laboratorio · 0.54

El selector 0x70 conserva el bit de inhibición de NMI y usa los otros
siete bits para direccionar los registros de 0x71. No se inyectan NMI.
El calendario arranca el 22 de diciembre de 2026 a las 00:00 UTC en cada
máquina para reproducir exactamente el diagnóstico. Usa los mismos ciclos
virtuales de 100 MHz que el i8254. Una instalación persistente necesitará
una fuente de hora real y almacenamiento de ajustes independiente.

El perfil es BCD de 24 horas con día de la semana, siglo y calendario
gregoriano. Simula la ventana de actualización durante los últimos 244 µs
de cada segundo. Leer C reconoce las banderas de actualización, alarma a
medianoche y periodicidad a 1 024 Hz. D indica alimentación válida.
La RAM CMOS general es privada de la sesión. Se rechazan cambios de
modo y ajuste de fecha o alarma. IRQ8 sigue deshabilitada.
Referencia de registros, [DS12885 y DS12C887A](https://www.analog.com/media/en/technical-documentation/data-sheets/DS12885-DS12C887A.pdf#page=13).

### Orden de prefijos de REP MOVS y REP STOS · 0.55

Parrot utiliza 66 F3 AB para llenar una región con AX. El despachador
acepta los prefijos F3 y 66 en ambos órdenes para A4, A5, AA y AB.
A4 y AA mantienen un elemento de un byte. A5 y AB usan dos bytes con
66 y conservan la semántica previa con F3 48. Los prefijos no habilitan
otras instrucciones. Se reutiliza la operación por elemento, limitada
a 8 388 608 iteraciones. Sigue pendiente interrumpir una repetición larga
en un límite de elemento para entregar IRQ durante la instrucción.

Las pruebas cubren 16 combinaciones de orden, operación y dirección.
Un STOSW que cruza una página ausente debe conservar los dos bytes de
esa palabra y las escrituras de los elementos anteriores. La prueba
cambia AX y mapea la página antes del reintento para comprobar que
solo se escribe la palabra restante. Con RCX cero se comprueba la
lectura del opcode y su fallo con NX activado y desactivado.

### BSF y BSR con fuente en memoria · 0.56

El decodificador de sistema calcula los operandos con ModR/M, SIB,
desplazamiento y RIP de la instrucción siguiente. El motor solicita los
bytes del código a través de la MMU hasta completar la dirección y
comprueba el permiso de lectura de los datos. Se admiten tamaños de
16, 32 y 64 bits y bases FS y GS. Se rechazan LOCK, F2 y direcciones
de 32 bits. La ruta F3 heredada conserva la interpretación de búsqueda
de bit de esta CPU sin ABM ni BMI1.

El valor cero activa ZF y el perfil conserva el destino indefinido.
El índice de un valor distinto de cero sustituye los bits bajos del
destino de 16 bits o escribe un resultado extendido con ceros.
Un fallo al leer la segunda página debe conservar el destino y ZF.
Se prueban ambas bases de segmento, las longitudes incompletas y el
operando de Parrot en 0xffffffff83ff1320 desde 0xffffffff81484928.

### Restauración de RSP durante IRQ0 · 0.57

En la imagen de Parrot 7.5 la ruta de interrupción guarda RSP en
[R11] en 0xffffffff8217893a, cambia a la pila de interrupciones y
ejecuta POP RSP en 0xffffffff82178955. El decodificador anterior
sumaba 8 al puntero recién recuperado. Para el destino RSP de 64 bits
se conserva el valor leído, pues la escritura del destino sustituye
el incremento de la pila. Se comprueban 5C y 8F C4, las variantes
con REX.B que seleccionan R12, el retorno posterior y el fallo de
lectura entre páginas. La máquina admite 8F /0 con destino de registro
de 64 bits. La variante de memoria de 8F queda fuera del perfil.

La prueba registra la primera interrupción del controlador, el número
de entregas y el primer IRETQ que recupera RIP y RSP de esa interrupción.
IRQ0 es la única entrada física conectada en este perfil. La consola
se comprueba cuando cambia su longitud. Una línea completa de pánico
de Linux detiene el diagnóstico con error y conserva COM1 para análisis.

Referencia de la secuencia de [POP](https://www.felixcloutier.com/x86/pop).

### Inicialización de x87 y cambio de contexto · 0.58

La máquina de diagnóstico de modo largo implementa el subconjunto x87
de arranque en Rust. CPUID.01H:EDX incluye FPU y FXSR en este perfil.
No se anuncian SSE, SSE2, AVX ni XSAVE. La aritmética x87 general sigue
pendiente. Las instrucciones no implementadas detienen el diagnóstico.
La CPU del sistema usa su propio estado por vCPU, independiente del
traductor de usuario. No usa la FPU del anfitrión para ejecutar al invitado.

| Operaciones | Efecto y comprobación |
| --- | --- |
| FNINIT, FNCLEX, FWAIT | Inicialización, limpieza y comprobación de errores pendientes |
| FLD1, FLDZ | Pila de ocho registros de 80 bits, TOP y desbordamiento con y sin máscara |
| FLDCW, FNSTCW, FNSTSW | Palabras de control y estado en memoria o AX según la codificación |
| CLTS, CR0, CR4 | Privilegios, TS, EM, MP, NE, OSFXSR y OSXMMEXCPT |
| FXSAVE y FXRSTOR | Formatos de punteros de 32 y 64 bits, ModR/M, SIB, FS, GS y RIP |

Se conservan las etiquetas completas en la máquina. La imagen de memoria
contiene etiquetas abreviadas en orden físico y datos en orden lógico.
Al restaurar se reconstruyen las etiquetas con la clasificación de cada
valor de 80 bits. FNINIT deja los registros vacíos y conserva sus bits,
MXCSR y XMM. Con CR4.OSFXSR se incluyen los 16 XMM y MXCSR con máscara
0xffbf. Con OSFXSR desactivado se omiten los valores SIMD al guardar
y se conservan los vigentes al restaurar. Se reservan al software los
últimos 48 bytes de la zona de 512. La MMU valida el intervalo completo
antes de escribir. El estado se restaura tras validar MXCSR y las páginas.

Desalineación a 16 bytes y MXCSR inválido provocan #GP. El perfil
entrega #NM por TS o EM y aplica la condición MP con TS en FWAIT.
Las excepciones pendientes sin máscara se entregan como #MF con NE.
La señalización histórica por IRQ13 queda pendiente y detiene la prueba.
Los registros de diagnóstico recogen el primer FNINIT, el primer guardado
completado con destino y máscara y el número de restauraciones completas.
Un intento fallido no incrementa los contadores.

Referencias de [FNINIT](https://www.felixcloutier.com/x86/finit:fninit),
[FWAIT](https://www.felixcloutier.com/x86/wait:fwait),
[FXSAVE](https://www.felixcloutier.com/x86/fxsave) y
[FXRSTOR](https://www.felixcloutier.com/x86/fxrstor).

### Interrupción de software INT3 · 0.58

La instrucción [INT3](https://www.felixcloutier.com/x86/intn:into:int3:int1)
de un byte se entrega mediante el vector 3 de la IDT del invitado,
incluso con IF a cero. Se comprueba el nivel de privilegio de la puerta
y su presencia antes de alterar la pila. El RIP guardado corresponde al
byte siguiente a CC. No se fuerza RF ni se inserta un código de error en
la pila de #BP. Una puerta de interrupción borra IF y una de trampa lo
conserva. Las pruebas incluyen cambio de pila al entrar desde CPL 3,
IRETQ, #GP y #NP con el índice de IDT y el RIP original al fallar.

En el ELF de Parrot se observa la llamada en 0xffffffff83ae3b65.
El destino 0xffffffff83ae39d0 contiene CC y cuatro NOP. La instrucción
de 0xffffffff83ae39da escribe 0x1234 y la comparación en
0xffffffff83ae3b6a comprueba ese resultado. Si falla, Linux ejecuta UD2
en 0xffffffff83ae3b74. El diagnóstico registra la primera entrega de #BP y
el primer IRETQ posterior. Para atribuir el retorno a esa trampa hay que
comprobar el destino porque puede llegar otra interrupción intermedia.
La máquina no escribe la constante de prueba ni modifica el flujo de Linux.

### Barreras y primer conjunto XMM en la CPU de sistema · 0.59

En el perfil de diagnóstico se habilitan los bits 25 y 26 de CPUID.01H:EDX
para ejecutar las barreras y las operaciones SSE y SSE2 implementadas.
El soporte es parcial. El perfil solo admite la imagen verificada y
detiene la ejecución al encontrar instrucciones sin implementar. No se
anuncian XSAVE, AVX ni AVX2. Se conservan en pruebas los perfiles
anteriores de 0.57 y 0.58, con las mismas huellas hasta sus últimas
instrucciones de referencia.

| x86 | CPUID | Intérprete x86-64 | JIT ARM64 y referencia en ARM64 |
| --- | --- | --- | --- |
| LFENCE | SSE2 | LFENCE | DSB SY seguido de ISB |
| MFENCE | SSE2 | MFENCE | DMB ISH |
| SFENCE | SSE | SFENCE | DMB ISHST |

El decodificador comparte la representación Op::Fence con el traductor.
Las tres instrucciones ignoran los tres bits bajos del ModR/M en la forma
de registro. Las formas de memoria pasan por la MMU. El emisor de LFENCE
serializa la ejecución además de ordenar los accesos. Se verifica el
código ARM64 de las traducciones y se comprueba que una barrera sustituya
un NOP en caché, cambie de tipo y deje de ejecutarse al revocar el permiso
de la página. Las pruebas comprueban IF, registros, CPL y el límite
de captura de tres bytes.

Las formas de registro admitidas de MOVAPS, MOVUPS, MOVDQA, MOVDQU,
XORPS, PXOR y PADDD usan el JIT y el estado XMM de la vCPU. Los
operandos en memoria usan el intérprete y la traducción de páginas del
invitado. La prueba de referencia de PXOR y PADDD compara 512 resultados
contra SSE2 nativo. CR0.EM y CR4.OSFXSR controlan #UD. CR0.TS controla
#NM. Se vuelven a revisar en cada uso de la caché de instrucciones.
LDMXCSR y STMXCSR comparten el estado de FXSAVE y FXRSTOR. La carga
comprueba la máscara antes de cambiar el registro. Se prueba #GP para
bits reservados y direcciones desalineadas donde se exige alineación.
La aritmética de punto flotante SSE y la cobertura general siguen pendientes.

#### Prefijo DS en actualizaciones de memoria

En el ELF de referencia, 0xffffffff81348231 contiene F0 4C 0F AB 28.
En la ejecución con una vCPU el primer byte cambia a 3E. El operando
sigue siendo un bit de memoria con índice en R13. El motor revalida los
bytes de la instrucción y ejecuta BTS sin LOCK. El cálculo de la
dirección relativa a RIP incluye el prefijo y conserva la extensión REX.
Las pruebas verifican los dos órdenes con 66, el fallo de escritura
antes de cambiar los datos o las banderas y el reintento tras el fallo.
El modelo sigue limitado a una sola vCPU.

Referencias de [LFENCE](https://www.felixcloutier.com/x86/lfence),
[MFENCE](https://www.felixcloutier.com/x86/mfence),
[SFENCE](https://www.felixcloutier.com/x86/sfence),
[LDMXCSR](https://www.felixcloutier.com/x86/ldmxcsr) y
[STMXCSR](https://www.felixcloutier.com/x86/stmxcsr).

### Desplazamientos dobles en la vCPU · 0.60

El traductor de aplicaciones ya decodificaba el inmediato sobre registros
de 32 y 64 bits. Para el arranque, `system_double_shift64` decodifica
el destino antes de acceder a las páginas del invitado. Se usan las
rutinas compartidas de ModR/M, SIB, REX y dirección relativa a RIP.
La ruta de sistema ejecuta estas instrucciones en el intérprete Rust.
La ejecución con CL toma el valor antes de escribir el destino, incluso
si CL forma parte del propio destino. En la forma con inmediato, ese
byte también cuenta para calcular el siguiente RIP.

Las variantes [SHLD](https://www.felixcloutier.com/x86/shld) y
[SHRD](https://www.felixcloutier.com/x86/shrd) admiten 16, 32 y 64 bits.
La cuenta se reduce a cinco bits para palabras y dobles palabras y a
seis bits para 64 bits. Ante una cuenta efectiva de 17 a 31 en una
palabra de 16 bits, Prisma detiene la ejecución sin modificar el estado.
Esa combinación tiene resultado indefinido. Para la cuenta cero se
conservan las banderas. Toda escritura de 32 bits a un registro limpia
su mitad alta. OF se actualiza para un bit y se conserva cuando queda
indefinido. La escritura de memoria comprueba todas las páginas y la
vCPU solo actualiza las banderas tras completar el acceso.

La prueba diferencial x86-64 recorre los 256 valores de CL, las dos
direcciones, tres anchos y cuatro pares de operandos, excluyendo los
casos indefinidos. Compara el destino y las banderas definidas en
5 184 casos. Las pruebas aisladas incluyen el inmediato del kernel,
registros extendidos, alias de CL, el límite de captura en página,
FS y GS con SIB, un fallo de escritura y el reintento correcto.

### Acceso PCI directo y puertos de byte · 0.61

El perfil implementa el mecanismo 1 fijo. El registro de dirección de
32 bits en 0xCF8 conserva su máscara y estado por máquina. El
[sondeo de Linux](https://github.com/torvalds/linux/blob/master/arch/x86/pci/direct.c)
también escribe 1 en 0xCFB antes de probar ese registro. Un bus vacío
sin información de firmware reciente puede provocar un segundo sondeo.
La selección por byte de 1 y de 0 en 0xCFB no altera el mecanismo fijo.
Los puertos de byte del [mecanismo 2](https://wiki.osdev.org/PCI) en
0xCF8 y 0xCFA se modelan sin dispositivo. Sus lecturas devuelven 0xFF y
sus escrituras carecen de efecto. El invitado puede reconocer la ausencia
del segundo mecanismo. Se mantienen los errores en puertos vecinos y
anchos no admitidos. Las comprobaciones de IOPL preceden al despacho.

La prueba de la secuencia del ELF verifica que el registro de dirección
se pueda guardar, modificar, leer y restaurar, incluso al ejecutar el
sondeo de byte posterior. El bus permanece sin dispositivos. No se
publica un identificador de proveedor ni una clase de puente que no
tengan un dispositivo implementado.

### PAUSE en el perfil de sistema de 64 bits · 0.62

La forma [PAUSE](https://www.felixcloutier.com/x86/pause) de dos bytes
F3 90 se reconoce antes del despacho de cadenas con REP. La vCPU indica
una espera breve al procesador con `core::hint::spin_loop`. Avanza dos
bytes, retira una instrucción y conserva RCX y las banderas aritméticas.
Termina la inhibición temporal de interrupciones de STI. El temporizador
virtual conserva su ritmo y la vCPU sigue ejecutable.

Las pruebas incluyen RCX a cero y al máximo, operandos de cadena
inválidos, el retorno por pila, un fallo de captura en la segunda página,
una instrucción que acaba justo al final de la página y la sustitución
del segundo byte por AA para ejecutar REP STOSB. El control de la imagen
verifica la huella anterior a PAUSE y el avance hasta el RET instalado
por el kernel en lugar del salto del ELF.

### Arranque con un initramfs de diagnóstico · 0.63

La ruta habitual conserva el arranque sin ramdisk. La segunda ruta de
**Kernel amd64** usa el mismo vmlinuz de Parrot, CPU, RAM y reloj y
entrega un archivo CPIO a Linux. En ambos casos el APK inicia una sola
máquina. El invitado solo recibe los datos preparados en memoria.

El archivo opcional `no_backup/busybox-amd64` pertenece al directorio
privado de la aplicación. La copia local de diagnóstico procede de
`busybox-static` 1:1.30.1-7ubuntu3.1 de Ubuntu 22.04, ejecutable ELF
x86-64 estático de 2 193 272 bytes. Se comprobó con `dpkg -V`. Se
utiliza exclusivamente para el diagnóstico de espacio de usuario.
El APK y el repositorio no incluyen el binario. Para distribuir una
versión que lo incluya habrá que revisar procedencia, actualizaciones
y obligaciones de licencia y código fuente.

El botón aparece tras la prueba corta cuando existe ese archivo. La
parte Android comprueba el tamaño y cierra el descriptor tras leer una
copia acotada. JNI comprueba el tamaño antes de copiar. Rust verifica
el SHA-256 de esa copia antes de crear el archivo y rechaza otros bytes.
No se ejecuta BusyBox en el anfitrión desde la aplicación.

| Entrada | SHA-256 |
| --- | --- |
| BusyBox amd64 | `b3c1009e1b5c927e537487c80639cdf404f69e3eb49371d9be5d841672be3ff9` |
| CPIO de diagnóstico | `272c9229daa5ef8d6267df4e0350e9ee19da67e5584104eb80cdce293297117f` |

El módulo Rust `linux/initramfs.rs` construye el
[archivo newc de Linux](https://docs.kernel.org/driver-api/early-userspace/buffer-format.html)
sin compresión. Incluye 38 entradas con fecha fija, nombres y datos
alineados a cuatro bytes, un marcador final y relleno a 512 bytes.
Incluye /dev/console, /dev/null, /dev/ttyS0, /bin/busybox, enlaces a sus
utilidades y /init. El [proceso inicial](https://docs.kernel.org/filesystems/ramfs-rootfs-initramfs.html)
está diseñado para montar devtmpfs, proc y sysfs y lanzar una shell en
la consola del invitado. La consola serie de esta versión aún no acepta
entrada interactiva. La existencia del archivo y el inicio de la
extracción no prueban que se haya ejecutado PID 1.

Conforme al [protocolo de arranque x86](https://docs.kernel.org/arch/x86/boot.html)
se usa el mínimo entre el límite de RAM y el byte posterior a
initrd_addr_max. Se alinea el inicio hacia abajo a 4 KiB y se excluye
la región completa de pref_address más init_size. En el kernel de
prueba esa región termina justo antes de 0x04e4a000. El archivo ocupa
2 198 528 bytes desde 0x05de7000. Solo tras copiarlo se publican su
dirección y tamaño en los campos 0x218 y 0x21C de boot_params.

Los controles de pasos y registros de la imagen sin ramdisk conservan
su recorrido previo. Las dos rutas comparten la verificación del ELF.
Se comparan por separado las trazas de Android y WSL porque los
parámetros y el mapa de memoria modifican las decisiones de Linux.
La prueba con BusyBox usa PRISMA_LAB_VMLINUZ, PRISMA_LAB_BUSYBOX y
PRISMA_LAB_INIT_STEPS. PRISMA_LAB_CPIO_OUT permite crear una copia
nueva para comprobar el formato con GNU cpio sin sobrescribir archivos.

### Controlador ISA ausente e instrucciones de byte · 0.63

El [sondeo de Linux](https://github.com/torvalds/linux/blob/master/arch/x86/kernel/i8237.c)
comprueba si existe el controlador DMA de ISA. Solo IN de un byte en
0x87 devuelve 0xFF por ausencia del dispositivo. Se conserva el control
de IOPL, el rechazo de escrituras, de otros anchos y de puertos vecinos.
La CPU de sistema admite INC y DEC de byte del grupo FE mediante el IR
existente y conserva CF. Las pruebas verifican AL, AH, registros con REX,
operandos de memoria y el resultado ENODEV del código de Linux.

### Memoria por CPU y detección del puerto serie · 0.64

El [decodificador](../../shell/prisma-decoder/src/decode.rs) acepta
XADD con FS o GS cuando el destino es memoria con direccionamiento de
64 bits. Usa el mismo cálculo de dirección del IR que otros operandos
segmentados. La base se lee al ejecutar la instrucción, incluso si el
IR ya estaba en caché. Se rechazan REP, los destinos de registro con
prefijo de segmento y la combinación de segmento con dirección de 32 bits.

El intérprete de sistema maneja 65 48 0F C1 02. Suma RAX al valor de
64 bits en GS:[RDX], devuelve el valor anterior en RAX y actualiza las
banderas. Al fallar la escritura de la segunda página se preservan
ambas mitades, RIP, los registros y las banderas para reintentar. Las
pruebas también cubren el alias AH en un operando relativo a RIP.
El control de la imagen con ramdisk comprueba la dirección anterior,
la huella, los cinco bytes y la siguiente dirección en el kernel real.

El [sondeo de Fintek](https://github.com/torvalds/linux/blob/master/drivers/tty/serial/8250/8250_fintek.c)
consulta las parejas 0x4E/0x4F y 0x2E/0x2F. El perfil carece de Super
I/O. Las escrituras de índice de ese sondeo se descartan y la lectura
de datos da 0xFF. Los controles cubren los cuatro valores de entrada,
la selección de 0x23, la salida, los anchos y los privilegios.
El control sin ramdisk comprueba el primer OUT en 0xffffffff81d01780.
El mensaje de detección de ttyS0 identifica el UART existente en 0x3F8.
La recepción interactiva y las interrupciones de ese UART siguen pendientes.

### Consulta de UART adicionales · 0.65

El perfil solo ofrece COM1. El [mapa x86 de Linux](https://github.com/torvalds/linux/blob/master/arch/x86/include/asm/serial.h)
asigna las bases 0x2F8, 0x3E8 y 0x2E8 a las tres UART siguientes.
El [controlador 8250](https://github.com/torvalds/linux/blob/master/drivers/tty/serial/8250/8250_port.c)
guarda el registro de interrupciones, prueba si se conservan dos
patrones de bits y lo restaura. Los puertos de un byte 0x2F9, 0x3E9 y
0x2E9 devuelven 0xFF e ignoran escrituras, de modo que el controlador
detecta que faltan estos dispositivos.

Las pruebas comprueban la secuencia completa en las cuatro direcciones,
la conservación de los demás bits de RAX, el aislamiento de COM1, IOPL,
anchos y puertos vecinos. La prueba con la imagen de Parrot exige que
ambas rutas lleguen al mismo IN AL, DX con la huella ya observada en
la SM-X910 y completen la lectura. El control con initramfs también
comprueba que Linux liberó el initrd sin registrar fallo de extracción.

### Controlador PS/2 ausente · 0.66

El hardware del perfil no incluye un i8042. La máquina devuelve 0xFF
en lecturas de un byte de estado y datos por 0x64 y 0x60. El
[controlador de Linux](https://github.com/torvalds/linux/blob/master/drivers/input/serio/i8042.c)
acota su intento de vaciar el búfer si el bit de salida permanece
activo. Esta detección no proporciona teclado ni ratón al invitado.

Se comprueban lecturas repetidas, las formas IN con DX y con puerto
inmediato, los bits superiores de RAX, las banderas, IOPL, otras
anchuras, puertos vecinos y rechazo de escrituras. Las dos pruebas
largas verifican el RIP, los bytes, el puerto y la huella a la llegada
del kernel al primer IN y comprueban el valor al completar la lectura.

### Saltos relativos con prefijo CS · 0.67

En modo largo, el prefijo CS no añade una base a la dirección de
destino del salto relativo. El desplazamiento parte del final de toda
la instrucción. Para 2E E9 y 2E EB el motor de sistema reutiliza el
decodificador de JMP con el RIP del opcode. Conserva el prefijo y el
desplazamiento completo en la clave de caché y el tamaño de lectura.
Se mantiene el tratamiento anterior de CALL con prefijo CS.

Se verifica que los saltos de 8 y 32 bits no escriben en la pila ni
alteran las banderas, que un cambio de desplazamiento invalida el
resultado y que se comprueban permisos al cruzar de página. Un caso
reubica la secuencia de salto, llamada, escritura de R8 en la pila y
retorno observada en el ELF. Las pruebas de la imagen comprueban el
destino al ejecutar los seis bytes en 0xffffffff81995326.


### Comprobación de selectores y entrada en modo usuario · 0.68

Las instrucciones [VERR y VERW](https://www.felixcloutier.com/x86/verr:verw)
leen un selector de 16 bits. La CPU de sistema usa el registro o la
dirección efectiva calculada por el decodificador, incluidas las formas
con REX, SIB y desplazamientos relativos a RIP. Comprueba los límites
de GDT o LDT, el tipo y los niveles de privilegio. Un selector inválido
deja ZF a cero. Un fallo de acceso al operando o descriptor conserva
RIP y las banderas para reintentar. La lectura del operando se hace con
los permisos del programa y la del descriptor con privilegio de sistema.

En la dirección 0xffffffff81001892 del ELF original hay siete NOP.
Durante el arranque se observó 0F 00 2D A7 tras SWAPGS, una forma de
VERW relativa a RIP. El [código de salida a espacio de usuario de Linux](https://github.com/torvalds/linux/blob/master/arch/x86/include/asm/nospec-branch.h)
usa esa instrucción. Prisma actualiza ZF y conserva el selector. Esto no acredita mitigaciones microarquitectónicas
del procesador anfitrión.

El informe conserva el primer RIP y su sucesor solo tras completar una
instrucción que empezó con CPL 3. Una excepción, una lectura fallida o
un IRETQ desde CPL 0 no marcan ese evento. Se distingue del anuncio que
imprime Linux antes de ejecutar /init y de la salida que emita el proceso.
El BusyBox de diagnóstico tiene la entrada ELF 0x40b300. Su llamada
relativa con prefijo 67 mantiene el ancho de RIP y de la pila en modo
largo. El control cubre desplazamientos positivos y negativos y un
intento de escribir la pila desde CPL 3 en una página del supervisor.

### Prueba de control sin raíz · 0.68

La imagen de control sin initramfs ni disco llega al error de montaje
de VFS. La prueba comprueba el mensaje final, el tipo de parada, el
número de pasos, el RIP y la huella. Los perfiles anteriores y las
ejecuciones más cortas siguen rechazando todos los pánicos. La prueba
con initramfs rechaza explícitamente cualquier pánico. La interfaz
explica la diferencia antes de elegir entre los dos arranques.
### Salto indirecto de BusyBox y llamadas al sistema · 0.70 y 0.71

La tabla de saltos del ELF de prueba incluye MOVSXD, ADD y
`3e ff e0` en 0x4a2fd1. El
[prefijo NOTRACK](https://sourceware.org/pipermail/binutils/2017-May/098152.html)
comparte el byte de DS. El perfil actual carece de CET. Para los saltos
y llamadas indirectos cercanos con ese prefijo, el motor reutiliza las
operaciones JumpReg y CallReg de la IR. La caché conserva los bytes
originales y su longitud. La dirección de retorno incluye el prefijo.
Cada ejecución vuelve a leer el destino y a comprobar los permisos.
La lista de formas con LOCK sigue separada.

Los eventos de SYSCALL y SYSRETQ se registran tras ejecutar la
instrucción correspondiente y comprobar el cambio de privilegio. Se
guarda solo el primer paso con sus dos direcciones por sentido. Quedan
fuera los argumentos y resultados. No se presupone que los dos eventos
pertenezcan a la misma tarea ni que la llamada haya tenido éxito.

### Operaciones SSE2 en el arranque del ejecutable estático · 0.70 y 0.71

El decodificador distingue F3 0F 7E de 66 0F 7E. El primero transfiere
los 64 bits bajos al XMM y pone la mitad alta a cero. Para 0F 16
la CPU intercala los 64 bits bajos del destino con los del origen mediante
VecUnpack. En memoria se leen exactamente ocho bytes. Se prueban MOVD,
MOVQ, MOVLHPS, MOVHPS, PUNPCKLDQ, PAND y POR. Solo las operaciones
entre registros sin acceso a RAM entran en el JIT. La MMU verifica
las lecturas y escrituras de 4 y 8 bytes, incluidos los cruces de página.

El ensayo `verified_lab_image_busybox_entry` es independiente del
arranque. Carga el ELF estático con hash fijo en páginas de prueba y usa
una pila inicial sintética. Se detiene antes del primer SYSCALL. Con
las entradas auxiliares de identidad y seguridad, se observó la
instrucción en 0x40d31e con RAX 158 y RDI 0x3001. Se verificaron los
inmediatos del ELF. En el primer ensayo se habían omitido las identidades
y se observó otra llamada en 0x466a39. Este ensayo sirve para encontrar
instrucciones ausentes. La validación del proceso exige arrancar Linux.

El primer ensayo de ARM64 de 0.69 rechazó MOVLHPS porque la conversión
intermedia requería cuatro pares de registros. Se conserva la prueba
que lo reprodujo en el traductor de WSL, incluidos los bytes 0F 16 C1.
La operación VecUnpack ya toma los 64 bits bajos del origen. Eliminar
la conversión deja tres pares para el origen, el destino y el resultado.
Se verifica tanto la emisión del bloque ARM64 en WSL como la ejecución
con el JIT y con la referencia en la tableta.

### Entrada en la llamada al sistema · 0.71

En 0xffffffff810000ad el kernel ejecuta `65 ff 35 60 df f1 02`.
PUSH r/m64 con prefijo FS o GS aplica la base del segmento únicamente
al operando de lectura. La CPU toma el dato antes de modificar RSP y
pone la escritura de ocho bytes en la pila en espera hasta verificar
todos los accesos. Reutiliza el cálculo de direcciones del decodificador,
incluido el desplazamiento relativo al final de la instrucción.

Se comprueba que la entrada en caché observa cambios de base, que se
lee el valor anterior de RSP al usarlo como base de la dirección y que
la denegación de lectura del operando tiene prioridad sobre la de
escritura de la pila. La variante de 16 bits y las combinaciones con
LOCK siguen excluidas. La prueba extensa verifica los bytes al entrar
y el valor de RSP y RIP tras la instrucción.
### Saltos indirectos con F2 y copias de BusyBox · 0.72

El perfil de CPU de Prisma no ofrece MPX. La entrada de la PLT en
0x401284 usa el prefijo BND antes de FF /4. Se acepta F2 para FF /2
y FF /4 con REX opcional. El desplazamiento se calcula a partir de
0x40128b. El acceso de lectura a 0x613ef8 se comprueba en cada visita.
Cambiar el puntero o retirar permisos debe tener efecto incluso cuando
coinciden la dirección y los bytes de la instrucción en la caché.

El ensayo de copia ejecuta el resolvedor de la reubicación IRELATIVE del
ELF identificado por SHA-256 y coloca su resultado en la tabla de la
prueba. La pila es sintética. La prueba se detiene antes del SYSCALL de
inicio y no completa la inicialización de libc. En esa memoria aislada,
el umbral de copia en 0x61d868 sigue en cero. Se fija en 16 KiB para
probar tanto la ruta ordinaria como la de escrituras no temporales.
Este ajuste se compila únicamente en las pruebas. El invitado que
arranca Linux utiliza sus propios datos.

Se validan 18 tamaños de 0 a 32 768 bytes, con origen y destino
desalineados. Se comprueban el valor de retorno, los bytes copiados,
el origen y los márgenes del destino. La ruta larga encontró MOVNTDQ
en 0x40250d y llega a SFENCE. El motor usa StoreVec con alineación de
16 bytes y permisos del invitado. La política de caché del anfitrión
no se modifica. Una forma con dos registros se rechaza. La prueba de
permisos cambia de CPL tras una primera escritura y exige el fallo
de página sin alterar la memoria.
### Búsqueda del terminador de cadenas en BusyBox · 0.73

La rutina de 0x454350 compara bytes con cero, reúne bits de signo en
un entero y ubica el primero con BSF. Para las cadenas largas combina
bloques mediante mínimos sin signo. Se admiten PCMPEQB, PCMPGTB,
PMINUB, PMAXUB y PMOVMSKB en la ruta XMM de la CPU de sistema.
Las lecturas pasan por la MMU y el intérprete comprueba la alineación.
Solo se envían al JIT las formas sin acceso a memoria del invitado.

Cada XMM se mantiene en dos registros de 64 bits. El backend usa
temporalmente V0 y V1 para ejecutar CMEQ, CMGT, UMIN o UMAX en
dos grupos de ocho bytes. El empaquetado en PMOVMSKB enmascara
cada bit 8i+7 y multiplica por una constante con bits 49−7i.
El producto correspondiente queda en 56+i. Los demás términos
caen fuera del byte alto y no coinciden entre sí en los 64 bits
bajos. Se concatenan las dos máscaras, con los bits restantes del
registro a cero. Se conservan los indicadores del invitado.

Se ensayan las 65 536 máscaras con datos en los bits descartados,
registros altos, comparaciones con signo y extremos sin signo. Las
operaciones con dos vectores se cotejan con SSE2 en el anfitrión x86.
La prueba aislada del ELF ejecuta la rutina original con 23 longitudes
y cuatro posiciones de terminación. Una coincide con el último byte
mapeado y las demás permiten cruzar una página. Se valida el retorno
a la pila de prueba y que el contenido de la cadena permanezca intacto.
### Relleno de memoria, desplazamientos y recepción serie · 0.74

El motor ejecuta PSHUFD, PSHUFLW y PSHUFHW con las 256 selecciones
de origen. Se prueban registros extendidos, origen y destino iguales y
lecturas a través de la MMU. Las formas de memoria verifican alineación
y permisos antes de modificar el destino. La prueba aislada de BusyBox
ejecuta la rutina de 0x403640 con 21 tamaños y tres valores, incluido
un entero con bits altos no nulos. Se comprueban el puntero devuelto,
el intervalo completo y ambos márgenes.

El intérprete de Rust usa desplazamientos comprobados de 128 bits para
PSLLDQ y PSRLDQ. El JIT distingue los casos de cero, menos de ocho
bytes, de ocho a quince y de saturación a cero. PSLLD y PSRLD actúan
sobre cada palabra de 32 bits. El oráculo de prueba recorre bits
individuales en ambas direcciones para cada cuenta inmediata.
PADDB y PSUBB usan aritmética modular por byte y se cotejan con SSE2.

El receptor COM1 tiene una cola privada de un byte o de dieciséis en
modo FIFO. Se modelan el nivel de disparo, el tiempo de espera de
cuatro caracteres, el estado de desbordamiento y la prioridad de las
causas de recepción. La base de tiempo es la misma del PIT. Véase la
[hoja de datos de la UART](https://www.ti.com/lit/ds/symlink/tl16c550d.pdf)
en las secciones sobre FCR e interrupciones del FIFO.

Se eleva IRQ4 en el flanco activo con OUT2 habilitado. HLT avanza hasta
el siguiente evento que pueda interrumpir al procesador. Una prueba
con IRQ0 enmascarada espera la recepción de un byte a 115200 8N1, lee
IIR y ejecuta IN AL,DX en el manejador invitado. Otra prueba llena la
cola y comprueba el orden de lectura y su reinicio. El receptor y el
controlador se descartan con la máquina. La prueba inyecta un byte
en el receptor virtual. Falta conectar el teclado de Android y probar
una orden con la consola de Linux.

### Comparación de cadenas y salida de COM1 en Android · 0.75

Las formas de memoria de MOVLPD y MOVHPD leen ocho bytes mediante
la MMU. El IR usa `VecInsertLane` para actualizar la mitad baja o alta
del XMM. La otra mitad se conserva. Las pruebas verifican el valor
anterior del registro, el límite de página y la reanudación tras un fallo.
El filtro de instrucciones escalares admite también los intercambios
de acumulador con registro de los opcodes 91 a 97.

En el ejecutable fijado de BusyBox, las rutinas de 0x430360 y 0x4317b0
se ejecutan hasta RET en una máquina de prueba. Se contrastan los
resultados exactos de 2 688 comparaciones con bytes sin signo, órdenes
de punteros invertidos y las dieciséis alineaciones relativas. Un
terminador ocupa el último byte legible. Esta prueba separa la cobertura
de instrucciones de la ejecución de procesos por el kernel.

La ejecución extensa expone una vista de la salida de COM1. Rust
procesa hasta los últimos 1 024 bytes cuando cambia la longitud.
Selecciona cuatro líneas no vacías de hasta 92 caracteres y filtra
controles. JNI libera la referencia local en cada llamada. El panel
muestra la última actualización pendiente cada 1,6 segundos como
máximo. La cancelación sigue consultándose cada 1 048 576 pasos.
El informe final usa la salida original. Se comprueba la cancelación
antes de la primera instrucción incluso con la entrada en cero.

### Comparaciones, aritmética y entrada de consola · 0.76

El IR para comparaciones de enteros de 16 y 32 bits se ejecuta en la
máquina paginada. El intérprete de Rust distingue la igualdad y la
comparación con signo. El JIT emite dos comparaciones NEON por XMM.
Se conservan las banderas escalares. Las pruebas usan valores límite,
operandos de memoria y SSE2 como referencia en el anfitrión x86-64.

SHUFPS y SHUFPD forman la mitad baja del resultado a partir del primer
operando y la alta a partir del segundo, según el inmediato. La dirección
relativa a RIP incluye ese último byte. Se prueban 256 controles, registros iguales y distintos,
y memoria. PADDW, PADDQ, PSUBW, PSUBD y PSUBQ operan módulo el ancho
de cada elemento. Se verifican el desbordamiento y la falta de acarreo
entre elementos contiguos.

El ensayo aislado de BusyBox ejecuta PCMPEQD y MOVAPS desde 0x4edd5c
y comprueba los 16 bytes escritos y los márgenes. Un segundo ensayo
parte de 0x4ed916 con registros de prueba y comprueba las dos sumas
en un destino desalineado. Este último bloque incluye SHUFPD y PADDQ.
La cobertura de un bloque aislado no demuestra que Linux lo haya
recorrido durante el arranque.

El script de la imagen de diagnóstico imprime el PID mediante la
expansión de `$$` en la shell de BusyBox. Define el indicador de la shell
interactiva mediante PS1. Se mantiene la misma longitud del script y
la ubicación del CPIO. El hash de la imagen de 2 198 528 bytes es
`6c1ba3538bb335e296c1517579490c76d9deed1e4a979e93ec456b20e203391d`.

En la sesión interactiva, Rust habilita la entrada al recibir una
línea completa `PID=1` y el indicador `prisma # ` por COM1. El panel
conserva como máximo una línea pendiente de 256 unidades UTF-16. Envía
UTF-8 y retorno de carro. Cada consulta recibe como máximo el espacio
libre del receptor, hasta 16 bytes. El bucle local de la UART inhabilita
la entrada externa. La cancelación descarta la cola. La aplicación
no ejecuta el texto. Solo el invitado puede consumirlo o producir eco.

Un ensayo de CPU recibe datos desde la función de progreso, respeta la
capacidad restante y ejecuta IN y OUT en x86 para devolver los bytes.
También se prueban el rechazo de un tamaño excesivo, la cancelación,
la detección del indicador y el caso de cola llena.

### RDSSP con CET ausente

La CPU de sistema no anuncia CET por CPUID. CR4.CET no pertenece
a los bits que permite escribir el perfil. RDSSPD y RDSSPQ dejan
intacto todo el registro en este caso, incluso su mitad superior.
Se exige F3, grupo /1 y operando de registro. Véase el
[manual de Intel, RDSSPD/RDSSPQ](https://cdrdv2-public.intel.com/671110/325383-sdm-vol-2abcd.pdf#page=1288).
El último byte se obtiene mediante la MMU antes de avanzar RIP.
Una prueba retira el mapeo de ese byte, verifica el fallo y lo repone.
Otra ejecuta la rutina de BusyBox en 0x414250 con la opción de guardar
la máscara de señales desactivada y verifica el retorno, el valor
guardado y los campos de contexto.

### IRQ de transmisión y consola serie de laboratorio · 0.78

El puerto virtual drena los bytes de salida de inmediato. La indicación
THRE se activa al habilitar IER[1] con el transmisor vacío y vuelve al
drenar una escritura. Leer IIR solo consume la indicación si informa
la causa 2. Los errores de línea y la recepción tienen prioridad.
Véase la [especificación PC16550D, modo FIFO](https://www.mouser.com/datasheet/2/405/pc16550d-443503.pdf#page=16).
Se conserva el modelo de tiempo de recepción. El emisor síncrono no
simula el tiempo en el cable. La prueba de dos ráfagas consecutivas
verifica que la relectura de IIR y el acceso al divisor no generan otra
interrupción. El informe cuenta por separado IRQ4 en el vector 0x34
del PIC de Linux e IRQ0 en el vector 0x30.

El diagnóstico con initramfs mantiene el límite de 4 294 967 295 pasos.
El modo de consola requiere un initramfs verificado y un anfitrión
capaz de contar 17 179 869 180 pasos. Solo este modo admite entrada.
El diálogo necesita ver primero el PID y después el indicador, incluso
si aparece otro mensaje del kernel entre dos consultas. La vista muestra
hasta ocho líneas de COM1 al habilitar la entrada. El informe registra
hasta 64 KiB. El estado de la sesión se pierde al cerrar.

### Vista de consola y frecuencia de entrada · 0.79

Al ejecutar el perfil interactivo y tras observar la primera instrucción
en modo usuario se consulta la entrada cada 65 536 pasos. Las demás
rutas mantienen el intervalo de 1 048 576. El límite de 16 bytes por
consulta y la cola por sesión no cambian. El ritmo de muestreo en pasos
de CPU no constituye una medición de latencia de extremo a extremo.

El visor de texto en Rust divide las líneas largas por caracteres Unicode
y conserva las ocho filas más recientes de la muestra en modo interactivo.
Omite las secuencias CSI, incluida la consulta de posición de ash, sin
enviar respuestas desde el anfitrión. No emula una terminal VT completa.
El informe de diagnóstico conserva la salida original. El panel actualiza
la salida de la consola cuando cambia. Las estadísticas durante los
periodos sin salida se actualizan cada 1,6 s para evitar redibujados
continuos y conservar la accesibilidad de los controles.

### SSE2 escalar de la CPU de sistema · 0.80

El intérprete en Rust de `prisma-system` acepta MOVSS y MOVSD de
memoria por medio del IR existente. Se comprueban permisos y límites
de 4 u 8 bytes, incluso si la operación cruza páginas. Una carga borra
los bits altos del XMM, una escritura fallida conserva la memoria
original. La operación MOVSD de cadenas se mantiene separada.

Para CVTSI2SD, CVTTSD2SI, ADDSD, SUBSD y MULSD se usan significandos
enteros y resultados intermedios de hasta 128 bits. El redondeo es
al más cercano con empate al par. CVTTSD2SI trunca hacia cero.
La conversión desde entero y las operaciones aritméticas conservan
la mitad alta del destino. Se actualiza PE en MXCSR al retirar una
operación inexacta. El resultado no depende del modo FP del anfitrión.
COMISD y UCOMISD entre registros comparten comparación para los
operandos admitidos. Se preservan los bytes originales en la caché.

El alcance se limita a ceros con signo y números normales finitos
en el modo de control predeterminado de MXCSR. Se permite el estado
acumulado de las seis excepciones. NaN, infinitos, subnormales,
resultados fuera de rango y otros modos quedan fuera del perfil.
En esos casos se detiene la ejecución antes de confirmar el destino.
La aritmética nueva usa el intérprete, sin habilitar un camino JIT
que pierda estado parcial. Se contrastan 30 000 operaciones en
anfitrión y en ARM64 y el cálculo de tiempos del BusyBox verificado.
Ver [pruebas físicas y controles](../HANDOFF/CPU-SM-X910.md).

Referencias de instrucciones en el [manual de Intel](https://www.intel.com/content/www/us/en/developer/articles/technical/intel-sdm.html)
y fichas de [MOVSD](https://www.felixcloutier.com/x86/movsd),
[CVTSI2SD](https://www.felixcloutier.com/x86/cvtsi2sd),
[CVTTSD2SI](https://www.felixcloutier.com/x86/cvttsd2si)
y [COMISD](https://www.felixcloutier.com/x86/comisd).

### Contratos para los dispositivos de la primera máquina · Propuesta

Los siguientes contratos de F3-SYS-002 guían la implementación en Rust.
La versión 0.80 todavía anuncia un bus PCI vacío. La referencia del
protocolo es [VirtIO 1.2 de OASIS](https://docs.oasis-open.org/virtio/virtio/v1.2/virtio-v1.2.html),
secciones 2, 4.1, 5.1, 5.2, 5.7 y 5.8. Para el primer disco se propone
PCI por los módulos integrados en el kernel de la ISO. Verificar primero
la enumeración de un puente de host, la asignación de BAR, la negociación
y la interrupción en el perfil PIC. Mantener la máquina de control sin
dispositivos y las mismas huellas de arranque.

Cada máquina posee su transporte, colas divididas y estado de interrupción.
La negociación debe rechazar bits no ofrecidos. La primera implementación
omitirá descriptores indirectos y colas empaquetadas. Antes de hacer E/S,
comprobar los límites físicos contra la RAM, la dirección de cada búfer,
los solapamientos, la longitud acumulada y los ciclos en la cadena.
Una cadena mal formada deja intacto el destino y requiere recuperación
si no hay un búfer de estado seguro. Copiar y validar los descriptores
antes de producir efectos. Publicar el índice usado después de completar
los datos. Respetar la supresión de notificaciones y el reconocimiento
de la interrupción. Al reiniciar, dejar de aceptar trabajo, cancelar o
terminar lo pendiente, invalidar respuestas antiguas, vaciar las colas
y liberar recursos antes de cambiar la RAM.

| Dispositivo | Interfaz y prueba de aceptación |
| --- | --- |
| Bloque | Una cola con lectura, escritura y FLUSH. Convertir sectores de 512 bytes mediante aritmética comprobada. Rechazar escrituras en el medio ISO. Propagar errores de E/S en el estado de la petición. Sincronizar el archivo privado antes de completar FLUSH y al cerrar. Validar el archivo desde el invitado después de un nuevo arranque. |
| Red | Un par de colas RX y TX. Presupuestar memoria y número de paquetes. Desactivar descargas de trabajo sin implementar. Verificar tráfico y DNS en el invitado, incluyendo pérdida y recuperación de conexión. |
| Entrada | Colas de eventos y estado. Anunciar solo ejes, teclas y botones reales. Mantener por sesión las teclas pulsadas y liberar al perder foco. Verificar desde el invitado pulsación, liberación y cambio de resolución. |
| GPU | Colas de control y cursor. Acotar recursos 2D por bytes y validar formato, tamaño, rectángulos y respaldo antes de presentar. Liberar recursos al retirar el scanout. Verificar patrones conocidos, tamaño físico, latencia y cuadros realmente presentados antes de anunciar aceleración. |

### Apertura del archivo de disco en Linux y Android

La CPU de sistema usa directamente `libc` 0.2 para las constantes
`O_NOFOLLOW` y `O_NONBLOCK` de la ABI destino. Ya lo usa prisma-runtime
y el lockfile conserva 0.2.186. Evita codificar a mano valores de la
plataforma y no añade bibliotecas nativas. Se aplica al último componente
de la ruta en el directorio privado de confianza seleccionado por el host.
El primer intento con las constantes genéricas de Linux siguió un enlace
simbólico de prueba en la SM-X910. El preprocesador del NDK 29 para API 29
mostró 0100000 en AArch64 y 00400000 en x86-64 para O_NOFOLLOW.
Conservar las pruebas de apertura de enlaces en ambas plataformas.

### Primer almacenamiento de bloques · F3-SYS-003 · paso 3.6 parcial

`prisma_system::block::Disk` es el almacenamiento de sectores en Linux
y Android para x86-64 y AArch64. Solo el anfitrión selecciona el directorio
privado y el medio verificado. El invitado no recibirá rutas ni descriptores
del sistema. La versión inicial usa operaciones posicionales y bloqueos de la
biblioteca estándar. Se probó con Rust 1.100.0. El código usa
[File::try_lock](https://doc.rust-lang.org/std/fs/struct.File.html#method.try_lock),
disponible desde Rust 1.89. La dependencia directa de libc se justifica en el apartado anterior.

El disco privado es un archivo regular `prisma-guest.disk` creado de forma
exclusiva con modo 0600. El primer sector del archivo queda reservado al
anfitrión. Los primeros doce bytes contienen PRISMA-DISK y un cero. Siguen
la versión 1 como u32 y la capacidad en sectores como u64, ambos en orden
little-endian. El resto de la cabecera debe ser cero. El anfitrión debe
asignar un directorio propio a cada disco. Nunca se reemplaza un archivo
existente. La reapertura comprueba tipo, enlaces, permisos, versión, longitud
y presupuesto. El presupuesto lógico no incluye la cabecera de 512 bytes.
Un fallo de creación puede dejar un archivo incompleto que debe
diagnosticarse por separado. El medio de instalación se abre sin cabecera
y siempre en lectura. La verificación de procedencia es un paso aparte.

Las operaciones admiten múltiplos de 512 bytes entre 512 bytes y 1 MiB.
Los límites se verifican antes de realizar E/S. Solo hay un propietario
de escritura. Un error del sistema de archivos puede dejar una escritura
parcial. No hay diario propio. Al procesar FLUSH o apagar hay que propagar
errores de sincronización. Drop reintenta sincronizar datos pendientes y
el descriptor libera el bloqueo al cerrarse. Los bloqueos coordinan a
los usuarios de esta interfaz, sin impedir la modificación por otros
programas con acceso al archivo.

El [ensayo ext4](../HANDOFF/CPU-SM-X910.md) comprueba la reapertura por
un proceso distinto. La prueba con el transporte se detalla a continuación.

### Transporte de bloque PCI en Rust · paso 3.6

El [perfil de prueba](../../shell/prisma-system/src/linux/disk_lab.rs)
conecta un disco por máquina. Presenta un puente sintético y una
función PCI 1af4:1001 con subsistema 2, BAR de E/S de 64 bytes e INTA
en IRQ11. Se admite la interfaz heredada de VirtIO y una cola dividida
de 128 entradas. El controlador anuncia SEG_MAX de 126, FLUSH y RO
solo para medios de lectura. Admite IN, OUT, GET_ID de 20 bytes y FLUSH.
El perfil normal conserva el bus vacío. No hay DMA a punteros del host.

La vCPU se detiene durante cada notificación y no hay otros productores.
El [dispositivo](../../shell/prisma-system/src/virtio.rs) usa un PFN
de 4 KiB y comprueba el anillo completo al registrarlo. Antes de procesar
cada petición comprueba la cadena directa, las direcciones físicas,
los solapamientos con la cola y entre segmentos, la dirección de los
datos y el límite de 1 MiB. Exige una cabecera separada de 16 bytes
y un estado escribible de un byte. Una cadena inválida detiene la
prueba. Una petición fuera del disco recibe IOERR y una operación
desconocida recibe UNSUPP. Se actualizan los datos y el estado antes
de publicar el índice usado. El registro ISR se limpia al leerlo.
La interrupción se entrega por el PIC secundario y la cascada de IRQ2.

Es una prueba de una sola máquina sin MSI-X, indirectos, EVENT_IDX,
colas empaquetadas ni acceso concurrente a RAM. No se admite reiniciar
una cola con trabajo pendiente. El cierre propaga errores de flush.
La [evidencia física](../HANDOFF/CPU-SM-X910.md) distingue la reapertura
con un proceso nuevo del apagado del sistema y del arranque Live.

### Reloj de usuario y arranque de servicios amd64 · paso 3.7

El cargador ELF dinámico de Parrot lee RDTSC durante el arranque.
La [vCPU](../../shell/prisma-system/src/cpu.rs) toma el contador virtual
del i8254 a 100 MHz justo antes del retiro. Devuelve las mitades de 32
bits en EDX y EAX con extensión por cero. Conserva los indicadores
aritméticos. Con CR4.TSD activo y CPL distinto de cero se genera #GP(0)
antes de modificar registros. Las lecturas de la máquina invitada son
independientes del reloj de pared de Android. Se conserva el anuncio de
capacidades de reloj de CPUID hasta completar el modelo del TSC.

El perfil de servicios amplía a 160 MiB la RAM visible por E820 y el
mapeo de identidad con páginas de 2 MiB. El cargador usa la longitud
real de RAM y el límite inclusivo de initrd_addr_max para situar el
ramdisk por encima de la zona del descompresor. Los perfiles anteriores
mantienen 96 MiB. La [prueba](../HANDOFF/CPU-SM-X910.md) exige que dos
servicios cooperen mediante /run y que el proceso 1 sea systemd. Tras
la parada de la unidad inicial se pide sync y apagado. Se comprueban
la secuencia de COM1 sin pérdidas y la detención de la CPU por Linux.

### Movimiento de mitades XMM en ld-linux

Para 0F 12 sin prefijo el ModR/M determina el origen. Si es un registro,
MOVHLPS usa VecUnpack con las mitades altas de la fuente y del destino,
en ese orden. Se leen ambas antes de escribir para que funcione también
cuando coinciden los índices. Si es memoria, MOVLPS lee ocho bytes e
inserta la mitad baja. La forma 66 0F 12 sigue requiriendo memoria.
Se conservan los controles de prefijos y permisos, la entrega de fallos
de página antes de escribir y la selección de registros altos con REX.
El [ensayo de sistema](../../shell/prisma-system/src/simd_tests.rs)
incluye los bytes de ld-linux, alias de registros y límites de página.

### Capacidades de la vCPU en el laboratorio de servicios

El perfil de servicios activa CMOV, CX8 y MMX en CPUID.1:EDX para
el kernel y el espacio de usuario. El resto de perfiles conserva la
identificación anterior. No hay cambios en la comprobación de glibc.
La máquina sigue teniendo una vCPU. Una instrucción ajena al subconjunto
implementado detiene el ensayo con un error.

CMOV se apoya en las condiciones de la ruta escalar. Para CMPXCHG8B se
lee el operando con permisos de escritura. Se comparan EDX y EAX con la
memoria y se almacena ECX y EBX si coinciden. En caso contrario se
reescribe el valor anterior y se devuelve en EDX y EAX. Se actualiza ZF
después de la escritura. Los demás indicadores aritméticos se conservan.
La exclusión es válida mientras una sola vCPU posee la RAM. El perfil
no anuncia CX16.

[MMX](../../shell/prisma-system/src/fpu/mmx.rs) opera sobre los ocho
registros físicos de x87. Los resultados usan los 64 bits bajos y marcan
los 16 superiores a unos. Se comprueba CR0.EM, CR0.TS y las excepciones
pendientes. EMMS deja las etiquetas vacías. La ruta de memoria reutiliza
el cálculo de dirección del [decodificador](../../shell/prisma-decoder/src/modrm.rs).
Las formas bajas de desempaquetado leen cuatro bytes. Las pruebas cubren
fallo de página, límites de instrucción, REX, restauración y alias con
x87. El test diferencial x86-64 usa ensamblador de registros con códigos
de operación constantes y EMMS. Los valores se comparan contra el cálculo
Rust de cada operación. No se emite código del invitado en esas pruebas.

El primer intento mantuvo la cadena de proveedor de CPU propia y el
cargador de la ISO omitió la consulta de capacidades. En el perfil de
servicios la hoja 0 de CPUID modela GenuineIntel, familia 6 en la hoja 1.
El bit 31 de ECX de la hoja 1 identifica el entorno virtual. La hoja
0x40000000 devuelve Prisma64 CPU en EBX, ECX y EDX. La identidad es
la misma en CPL 0 y 3. Se sigue utilizando una única máquina de Prisma.
La identificación no garantiza compatibilidad total con un procesador
comercial ni con el resto de la distribución.


El registro 0x8b solo está disponible en el perfil de servicios y en
modo privilegiado. La revisión virtual vale cero incluso después de
CPUID. Se admite limpiarla y se rechaza la escritura de otros valores.
El traductor despacha f3 c3 en modo largo como un retorno cercano que
consume ocho bytes de la pila. Conserva el prefijo en la caché y comprueba
ambos bytes antes de reutilizar la traducción.

PANDN con prefijo 66 usa la operación AndNot añadida al final de la
enumeración del IR de Rust. La referencia evalúa `(!destino) & fuente`.
El backend ARM64 genera dos BIC con los operandos en orden inverso,
uno para cada mitad de 64 bits. La forma de memoria sigue en la MMU,
con una sola lectura antes de modificar el registro.
MOVS y STOS sin REP ejecutan una sola transferencia, incluso con RCX
a cero. Comparten el manejo de fallos y la actualización de RSI y RDI
con las formas repetidas. El contador solo cambia en las repetidas.

El laboratorio de servicios incluye systemd-executor de la misma ISO,
invocado por el gestor de procesos. La lista de archivos fija también
ese ejecutable por tamaño y SHA-256. Si el gestor anuncia una congelación
por consola, la prueba se cancela con error. El éxito requiere el inicio
del servicio, su parada, el mensaje final del kernel y CPU detenida.

En ausencia de controlador de apagado la versión ensayada de Linux
imprime `reboot: Power off not available: System halted instead`.
El informe distingue este estado mediante HaltWithoutPowerOff. Se
comprueban además el desmontaje, la sincronización final, la solicitud
de apagado y la ausencia de pérdida de datos en COM1. Este resultado
no certifica ACPI, el reinicio de Android ni la persistencia de un
sistema instalado.

### Cambio de raíz y precisión simple · paso 3.8

La [prueba Debian](../HANDOFF/CPU-SM-X910.md) cambia la raíz de la
misma máquina a /dev/vda usando switch_root. El programa de ensayo
requiere una copia privada y verificada del disco. El resultado solo
se admite si la secuencia por COM1 identifica el cambio, la raíz
Debian y la escritura con posterior montaje de solo lectura. Un aviso
de fallo, un cierre fallido del disco, una parada imprevista o la pérdida
de salida invalidan el resultado. El ensayo con 16 MiB conserva su
perfil original y el medio nuevo admite 192 MiB.

El [intérprete de sistema](../../shell/prisma-system/src/simd.rs) procesa
operandos escalares de 32 bits y conserva los 96 superiores del destino.
La referencia de redondeo al más cercano con empates a par usa enteros
y conserva el resto de la división. Se limita a ceros con signo y
valores normales finitos con control MXCSR predeterminado. Rechaza,
entre otros, NaN, infinitos, operandos subnormales, división por cero
y desbordamiento. El comparador carga cuatro u ocho bytes según el
tamaño y mantiene el acarreo sincronizado con RFLAGS. Estas pruebas
no acreditan la traducción JIT de operaciones de precisión simple.

### Entrada directa de Parrot Security amd64 · paso 3.9

El [laboratorio Rust](../../shell/prisma-system/src/linux/parrot_lab.rs)
admite el par exacto de kernel e initramfs de la ISO 7.5. Mantiene el
perfil de CPU de servicios. La tabla inicial de 512 entradas de 2 MiB
cubre 1 GiB. Se autoriza ese tamaño para el ensayo y se mantienen
los límites de los demás perfiles. La copia del archivo se hace en la
región de RAM ya reservada, después de comprobar el espacio de
descompresión del kernel y el límite indicado por initrd_addr_max.
La longitud y el SHA-256 se verifican antes de publicar la ubicación
y el tamaño en los parámetros de arranque. La máquina local se
descarta si la lectura o la comprobación fallan.

Se usa la opción break=top de initramfs-tools. La entrada por COM1
espera al prompt y respeta el espacio disponible de la FIFO. El
resultado requiere el anuncio de /init, la respuesta con arquitectura,
versión y nombre del proceso 1, el retorno al prompt, cero bytes
descartados y la parada solicitada por el ensayo. El eco de la orden
por sí solo es insuficiente. El perfil no conecta la ISO como disco.
UEFI y el arranque desde el medio se evalúan por separado.

El perfil usa rootfstype=ramfs para evitar la cuota predeterminada
de tmpfs durante la extracción. El tamaño del invitado sigue acotado
a 1 GiB y el archivo admitido es fijo. El verificador rechaza un
aviso de extracción incompleta incluso si se consigue abrir una shell.

DIVSD se limita al perfil escalar finito del intérprete. El cálculo
usa enteros de 128 bits, el redondeo predeterminado y la marca de
precisión en MXCSR. Se mantiene el rechazo de excepciones sin soporte,
incluida la división por cero. Esta prueba no mide el JIT de DIVSD.

### Catálogo de arranque de Parrot Security amd64 · paso 3.10

Prisma identifica la sección final EFI del catálogo El Torito y mantiene
la partición FAT12 en un único búfer inmutable. Usa bloques de 2048 bytes
para los LBA del CD y sectores de 512 para la longitud. Solo acepta la
disposición y las huellas de esta edición. La huella de la partición se
comprueba antes de usar los dos directorios y los rangos contiguos de
los ejecutables. No montar la ISO en el anfitrión ni crear memoria
ejecutable para el firmware. Consultar la [prueba de lectura](../HANDOFF/CPU-SM-X910.md).

Este control local cubre el catálogo, la partición y ambos ejecutables.
La verificación de la firma del medio completo es independiente. Al
añadir servicios UEFI seguir la [especificación de acceso al medio](https://uefi.org/specs/UEFI/2.10/13_Protocols_Media_Access.html).
Mantener el arranque directo de 3.9 como prueba separada.

### Primera llamada del cargador a servicios de arranque

El laboratorio usa el intérprete de Prisma en x86-64 y habilita el JIT
en AArch64. En ambos casos utiliza Machine y las mismas tablas de páginas
del arranque directo. Solo acepta BOOTX64.EFI del medio verificado. Su
entrada PE tiene una reubicación ABSOLUTE sin efecto. El propio cargador
ejecuta el bucle de reubicación dinámica.

El [formato de las tablas UEFI](https://uefi.org/specs/UEFI/2.10/04_EFI_System_Table.html)
define las cabeceras, los punteros del invitado y el CRC. El ensayo
expone únicamente [HandleProtocol](https://uefi.org/specs/UEFI/2.10/07_Services_Boot_Services.html)
para la [imagen cargada](https://uefi.org/specs/UEFI/2.10/09_Protocols_EFI_Loaded_Image.html).
Las entradas restantes quedan nulas. La CPU ejecuta la llamada indirecta
y el retorno x86. El servicio en Rust comprueba el privilegio y los
argumentos mediante la MMU. Todos los datos viven en la máquina de esa
prueba. Aún no hay firmware completo ni ejecución de GRUB.

### Servicios de firmware de una máquina privada

[Prueba física y registros](../HANDOFF/CPU-SM-X910.md).
Se conserva el punto de entrada de Linux independiente del subsistema
EFI. La máquina del cargador tiene RAM privada y publica sus tablas con
CRC. Las llamadas usan direcciones del invitado, incluida la dirección
del quinto argumento en la pila. La CPU ejecuta la llamada y el retorno.

La [memoria de arranque](https://uefi.org/specs/UEFI/2.10/07_Services_Boot_Services.html)
dispone de 4 MiB en rangos alineados a ocho bytes. Cada rango liberado
se limpia. Las [rutas de dispositivo](https://uefi.org/specs/UEFI/2.10/10_Protocols_Device_Path_Protocol.html)
describen el CD del catálogo y el archivo de la partición por separado.

Para [variables UEFI](https://uefi.org/specs/UEFI/2.10/08_Services_Runtime_Services.html)
el perfil admite 64 registros de shim de hasta 4096 bytes, con nombres de
hasta 255 unidades CHAR16. El idioma del laboratorio es volátil. El perfil
rechaza escrituras de otros proveedores y atributos de autenticación que
no puede procesar. No se accede al firmware real de Android ni del PC.
La copia persistente se publica mediante escritura en un temporal nuevo,
sincronización, cambio de nombre en la misma carpeta privada y sincronización
del directorio. Se libera el bloqueo al cerrar el archivo del directorio.
La huella detecta corrupción accidental. La firma de la ISO y Secure Boot
siguen requiriendo validación independiente.

La [consola de texto](https://uefi.org/specs/UEFI/2.11/12_Protocols_Console_Support.html)
conserva las celdas, atributos y cursor en memoria del proceso. El informe
muestra texto escapado para que los controles del invitado no lleguen al
terminal anfitrión. Todavía no hay presentación gráfica en el APK.

### Volumen y servicios EFI para la lectura de GRUB

La implementación de [acceso a medios UEFI](https://uefi.org/specs/UEFI/2.11/13_Protocols_Media_Access.html)
opera sobre la partición FAT12 ya verificada por BootMedia. El índice acepta
las cadenas contiguas y los nombres cortos del medio de Parrot 7.5. Las
rutas se resuelven dentro de la imagen. Hay hasta 32 aperturas simultáneas,
con posiciones separadas, lectura de directorios, tamaño, fin de archivo
y cierre. Una escritura devuelve protección contra escritura. La prueba de
fallo en la segunda página comprueba que ni la posición ni la primera
página cambian cuando el destino resulta inválido.

Los [servicios de arranque](https://uefi.org/specs/UEFI/2.11/07_Services_Boot_Services.html)
usan 64 MiB de RAM invitada durante este diagnóstico. Los primeros 8 MiB
contienen el firmware, el ejecutable, la pila y el área de AllocatePool.
El resto permite reservar páginas de 4096 bytes en una dirección concreta,
bajo un máximo o en cualquier zona libre. FreePages comprueba la región
completa antes de limpiarla. Una tabla de hasta 64 entradas se refleja en
EFI_SYSTEM_TABLE, con actualización del CRC. Las interfaces del invitado se
registran por identificador y GUID. Cada lote se valida antes de modificar
el registro de hasta 64 interfaces. Las direcciones siguen perteneciendo
al invitado. Su ciclo de vida termina con la instancia de la máquina.

La prueba de lectura de extremo a extremo en release se detiene al volver
de read_image en la copia fijada de BOOTX64.EFI. Compara la longitud y el
contenido del búfer del invitado con todos los bytes de GRUBX64.EFI de la
partición. La transferencia del control a GRUB se debe verificar por separado.

### Validación de la entrada a GRUB

Prisma observa el salto del cargador a la imagen amd64. Para esta ISO se
admite la sección de código en RVA 0x1000 a 0xdfff. Se exige el retorno
al punto de llamada en shim, la convención de argumentos EFI y el contenido
completo de la sección reubicada. Rust construye una referencia temporal
con las entradas DIR64 de la imagen fijada y la compara con la memoria
invitada. El invitado carga y reubica su imagen por sus propios medios.
Al terminar la comprobación se libera la copia temporal. Quedan fuera
del alcance la verificación de firmas y el soporte de otras versiones.

El primer punto de control en RVA 0x8e92 comprueba que GRUB escribió
los argumentos en sus variables y dejó el retorno esperado en la pila.
Para consultar su propio ejecutable admite OpenProtocol y CloseProtocol
con acceso por identificador, consulta o prueba. Las modalidades de
controlador y exclusividad quedan pendientes. El registro de consumidores
pertenece a cada máquina. El mapa de memoria indica las zonas fijas de
firmware, cargador y pila y agrupa las páginas dinámicas contiguas por tipo.
La clave cambia al reservar o liberar páginas. La reserva fija del pool
evita modificar el mapa al asignar bloques dentro de esa zona.
El descriptor de 48 bytes incluye el tipo, la dirección física, el número
de páginas y los atributos. La transición virtual se detalla más adelante.

GRUB solicita 32 MiB de memoria para su asignador inicial. El perfil EFI
utiliza 64 MiB de RAM total tras comprobar que con 32 MiB faltaban 2637
páginas. El segundo punto de control comprueba que el invitado encontró
la sección de módulos, obtuvo el mapa y completó la reserva antes de
volver de la rutina de inicialización. La entrada directa de Linux y el
presupuesto de memoria del APK permanecen iguales.

El temporizador de vigilancia usa el reloj virtual del invitado. Inicia con
300 segundos, permite el rearme sin datos de registro y se desactiva al
recibir un intervalo cero. El vencimiento termina la máquina de diagnóstico
con un error de tiempo agotado. Los registros persistentes de eventos y el
reinicio automático del firmware quedan pendientes.

### Reloj del entorno de arranque

El perfil EFI anuncia el TSC de 100 MHz ya implementado por RDTSC y
añade el canal 2 del i8254 en modo binario 0, con escritura baja y alta.
La compuerta y la salida están en el puerto 0x61. El avance usa los ciclos
virtuales y la misma base de 1 193 182 Hz que el canal 0. Stall avanza
ese reloj con comprobación de desbordamiento. GRUB realiza su calibración
en la CPU invitada. El arranque directo de Linux conserva su CPUID y los
puertos que ya utilizaba.

### Código de los módulos ELF de GRUB

El catálogo de la ISO fijada contiene 100 objetos ELF64 para x86-64,
incluidos dos con la sección de código vacía. La escritura de las
reubicaciones la efectúa GRUB. Al volver de su enlazador, Prisma busca
la entrada original por la posición relativa de la tabla de símbolos
en la imagen. Se coteja la sección de código con los datos originales
y con los valores resueltos por el enlazador invitado para las entradas
R_X86_64_64. Se comprueba la base de las referencias internas a código.
Las importaciones externas usan la resolución del invitado. Este control
comprueba concordancia en el punto de carga y carece de valor como
autenticación independiente de esas importaciones.

La máquina registra intervalos de código separados de los datos.
Rechaza solapamientos, repeticiones y código modificado al enlazar.
Un módulo de dependencias sin símbolos y sin código no añade un
intervalo ejecutable. Las estructuras del índice toman prestada la
imagen de BootMedia y se liberan al finalizar cada ejecución.

### Entrada de texto por EFI

El protocolo de entrada simple de Prisma ofrece Reset y ReadKeyStroke.
La cola admite una línea de diagnóstico ASCII de hasta 255 bytes y añade
un retorno de carro. Una lectura sin teclas devuelve EFI_NOT_READY.
Si una escritura de EFI_INPUT_KEY provoca una falta de página, se conserva
la tecla. Cada sesión dispone de una cola nueva y de una pantalla propia.
El campo WaitForKey no ofrece todavía un evento de espera.

La prueba de consola usa el indicador de GRUB como punto de sincronización.
La línea de respuesta debe aparecer en la pantalla del invitado, seguida
de otra solicitud de entrada. El diagnóstico no expone comandos libres
al host. El intérprete y la edición de línea los ejecuta el cargador.

### Unidad óptica de solo lectura

La opción de disco completo conserva el descriptor del archivo seleccionado
por el host durante la vida de BootMedia. Los lectores se sincronizan sobre
el mismo archivo y cada lectura fija la posición. El constructor rechaza
archivos no ordinarios y enlaces simbólicos finales. El host debe comprobar
el SHA-256 completo antes de abrir la imagen. El lector interno solo coteja
el catálogo y los componentes fijados de arranque.

La interfaz implementa la [revisión 1 de EFI Block I/O](https://uefi.org/specs/UEFI/2.10/13_Protocols_Media_Access.html#block-i-o-protocol).
La unidad física presenta bloques de 2048 bytes y su partición lógica
expone sectores de 512 bytes sobre la copia FAT12 verificada. Ambas
comparten un nodo de hardware en la [ruta de dispositivo](https://uefi.org/specs/UEFI/2.10/10_Protocols_Device_Path_Protocol.html).
La ruta de la partición añade el nodo CD-ROM. Las operaciones de escritura
devuelven EFI_WRITE_PROTECTED y las transferencias se limitan a 1 MiB.
Se comprueban todas las páginas de destino antes de copiar el primer byte.

La máscara cfg_sectors marca la lectura de los bloques 2811 y 2812 del
medio fijado. Puede incluir una lectura anticipada. La prueba del menú
también exige que la consola del invitado muestre las opciones de Parrot
cuando GRUB solicite una tecla.

### Temporizador del menú

El canal 2 admite el modo 3 binario con acceso bajo y alto además del
modo 0 de la calibración. En el [i8254 de Intel](https://www.scs.stanford.edu/25sp-cs212/pintos/specs/8254.pdf#page=13)
un periodo impar mantiene la salida alta un pulso más que la fase baja.
Prisma usa los ciclos del invitado. La señal del altavoz se limita al
estado del puerto 0x61. El menú de texto y la señal observada no
demuestran salida gráfica ni audio audible.

### Selección de Try / Install

Se conserva el menú como punto de control sin interacción. El siguiente
punto de control solo permite Enter sobre la opción Live marcada en pantalla.
La ISO es la única unidad adjunta y las escrituras están protegidas.
El contador distingue los sectores de vmlinuz y de initrd por su
posición en el medio fijado, con una marca por sector para no contar
repeticiones. El lector nunca pide al host que cargue el kernel al
seleccionar esa opción.

Para validar la RAM, se buscan candidatos alineados a página desde
8 MiB con las marcas MZ y HdrS. Se calcula el SHA-256 de hasta ocho
candidatos completos y se compara con el valor fijado para el arranque
directo. El nivel de evidencia de una coincidencia es la presencia del
archivo en la memoria de la máquina invitada. La transferencia de
control al kernel y el inicio de Linux son verificaciones posteriores.

### Registro de la función de carga de initrd

GRUB instala EFI_LOAD_FILE2_PROTOCOL y la ruta de medios de Linux
mediante [InstallMultipleProtocolInterfaces](https://uefi.org/specs/UEFI/2.10/07_Services_Boot_Services.html#efi-boot-services-installmultipleprotocolinterfaces).
Se cotejan los 24 bytes de la ruta del initrd y se rechaza un segundo
registro de la misma ruta. El registro mantiene direcciones del
invitado. La función de carga debe pertenecer a un módulo verificado.
La opción `--grub-loader` se detiene después del registro y de la
comprobación del kernel en RAM.

### Primera llamada del kernel en el arranque por GRUB

La imagen x86-64 fijada no tiene reubicaciones PE de base.
Prisma acepta su entrada EFI únicamente después de confirmar la
imagen de origen en memoria, la dirección de retorno a un módulo de
GRUB, la tabla EFI y la identidad de .text en la imagen cargada.
El punto de control `--grub-stub` se alcanza al ejecutar la primera
llamada. La prueba de continuación `--grub-initrd` mantiene las
comprobaciones anteriores y contabiliza los pasos en la sección
verificada. Los registros de esta última distinguen la lectura de
sectores de la ejecución del kernel.

La instrucción [REPE CMPSB](https://www.felixcloutier.com/x86/rep:repe:repz:repne:repnz)
lee el origen y el destino antes de avanzar los índices. En una falta
de página conserva los indicadores previos a la instrucción y el
avance de las comparaciones ya completadas. La última resta de bytes
determina los indicadores al finalizar correctamente. El contador
cero evita toda lectura de operandos.

### Servicios utilizados por el kernel EFI

La implementación de LocateDevicePath se limita a la ruta del initrd
con LoadFile2. Devuelve el identificador registrado y avanza el puntero
solo hasta el nodo final. Se contabiliza la ejecución del punto de
entrada de GRUB por separado de la búsqueda de la ruta.

[LocateHandleBuffer](https://uefi.org/specs/UEFI/2.10/07_Services_Boot_Services.html#efi-boot-services-locatehandlebuffer)
usa la misma tabla que LocateHandle y admite AllHandles y ByProtocol.
El resultado contiene un recuento de identificadores y un puntero del
pool de arranque que el invitado devuelve mediante FreePool. Si no
existe una interfaz compatible se devuelve EFI_NOT_FOUND. El perfil
de diagnóstico sigue sin publicar un protocolo de salida gráfica.


### Selección de Try / Install

Se conserva el menú como punto de control sin interacción. El siguiente
punto de control solo permite Enter sobre la opción Live marcada en pantalla.
La ISO es la única unidad adjunta y las escrituras están protegidas.
El contador distingue los sectores de vmlinuz y de initrd por su
posición en el medio fijado, con una marca por sector para no contar
repeticiones. El lector nunca pide al host que cargue el kernel al
seleccionar esa opción.

Para validar la RAM, se buscan candidatos alineados a página desde
8 MiB con las marcas MZ y HdrS. Se calcula el SHA-256 de hasta ocho
candidatos completos y se compara con el valor fijado para el arranque
directo. El nivel de evidencia de una coincidencia es la presencia del
archivo en la memoria de la máquina invitada. La transferencia de
control al kernel y el inicio de Linux son verificaciones posteriores.

### Registro de la función de carga de initrd

GRUB instala EFI_LOAD_FILE2_PROTOCOL y la ruta de medios de Linux
mediante [InstallMultipleProtocolInterfaces](https://uefi.org/specs/UEFI/2.10/07_Services_Boot_Services.html#efi-boot-services-installmultipleprotocolinterfaces).
Se cotejan los 24 bytes de la ruta del initrd y se rechaza un segundo
registro de la misma ruta. El registro mantiene direcciones del
invitado. La función de carga debe pertenecer a un módulo verificado.
La opción `--grub-loader` se detiene después del registro y de la
comprobación del kernel en RAM.

### Primera llamada del kernel en el arranque por GRUB

La imagen x86-64 fijada no tiene reubicaciones PE de base.
Prisma acepta su entrada EFI únicamente después de confirmar la
imagen de origen en memoria, la dirección de retorno a un módulo de
GRUB, la tabla EFI y la identidad de .text en la imagen cargada.
El punto de control `--grub-stub` se alcanza al ejecutar la primera
llamada. La prueba de continuación `--grub-initrd` mantiene las
comprobaciones anteriores y contabiliza los pasos en la sección
verificada. Los registros de esta última distinguen la lectura de
sectores de la ejecución del kernel.

La instrucción [REPE CMPSB](https://www.felixcloutier.com/x86/rep:repe:repz:repne:repnz)
lee el origen y el destino antes de avanzar los índices. En una falta
de página conserva los indicadores previos a la instrucción y el
avance de las comparaciones ya completadas. La última resta de bytes
determina los indicadores al finalizar correctamente. El contador
cero evita toda lectura de operandos.

### Servicios utilizados por el kernel EFI

La implementación de LocateDevicePath se limita a la ruta del initrd
con LoadFile2. Devuelve el identificador registrado y avanza el puntero
solo hasta el nodo final. Se contabiliza la ejecución del punto de
entrada de GRUB por separado de la búsqueda de la ruta.

[LocateHandleBuffer](https://uefi.org/specs/UEFI/2.10/07_Services_Boot_Services.html#efi-boot-services-locatehandlebuffer)
usa la misma tabla que LocateHandle y admite AllHandles y ByProtocol.
El resultado contiene un recuento de identificadores y un puntero del
pool de arranque que el invitado devuelve mediante FreePool. Si no
existe una interfaz compatible se devuelve EFI_NOT_FOUND. El perfil
de diagnóstico sigue sin publicar un protocolo de salida gráfica.

### Recepción del initrd por Linux

La opción `--grub-initrd` comparte con el arranque directo el tamaño de
RAM de 1 GiB y los valores de longitud y SHA-256 fijados para la imagen de
Parrot. La sesión crea su propio mapa. El modo del menú conserva 64 MiB
y las pruebas que se detienen en la lectura de vmlinuz, el registro del
cargador o la primera llamada del kernel conservan 512 MiB.

La primera invocación de LoadFile2 sirve para conocer el tamaño.
La prueba de recepción espera el retorno de la transferencia al código
del kernel. Exige un resultado EFI_SUCCESS y comprueba la longitud, la
cobertura de los sectores y el SHA-256 del bloque que recibió el invitado.
Las direcciones de los argumentos pertenecen al mapa de identidad
de esta fase. No se inserta una copia del initrd desde el host.

La prueba completa tiene un límite de 6 000 000 000 pasos. Si el invitado
retorna al menú inicial se informa del fallo sin volver a enviar Enter.

### Salida de EFI y entrega a Linux

El perfil verificado usa el desplazamiento 232 de la tabla de arranque para
[ExitBootServices](https://uefi.org/specs/UEFI/2.10/07_Services_Boot_Services.html#efi-boot-services-exitbootservices).
Prisma exige el identificador de la imagen y una clave publicada por
GetMemoryMap que siga vigente. Una clave obsoleta deja la tabla intacta
y permite reintentar. Tras el éxito se desactiva el temporizador de
vigilancia, se retiran las consolas y BootServices de la tabla de sistema
y se vuelve a calcular el CRC. La CPU invitada ejecuta el retorno.

La solicitud de tipo 9 para el mapa final recibe páginas completas de
EfiACPIReclaimMemory. Se impide su liberación parcial por FreePages.
FreePool limpia la reserva completa y cambia la clave del mapa.
El perfil sigue sin implementar los grupos de eventos de salida.
No se presume compatibilidad con otras imágenes.

El modo `--grub-exit` se detiene en el retorno al cargador de Linux.
`--grub-handoff` sigue la rama indirecta de RVA 0xd9c060 hasta la
dirección elegida por el invitado y verifica la primera instrucción del
ELF. Ver la [prueba en ARM64](../HANDOFF/CPU-SM-X910.md).

### Consola serie y medio Live

`--grub-live` selecciona la consola del GRUB verificado con la tecla c.
Envía las órdenes linux, initrd y boot a través de EFI. Los parámetros
de diagnóstico fijan COM1, desactivan la aleatorización de direcciones,
seleccionan ramfs y piden al initramfs de Parrot una pausa tras mountroot.
La [prueba de entrada](../HANDOFF/CPU-SM-X910.md) mantiene por separado
la selección Try / Install con sus parámetros originales.

La unidad óptica de EFI y VirtIO usan el mismo archivo de solo lectura.
El descriptor se duplica sin resolver de nuevo la ruta. Los accesos de
VirtIO son posicionales y se comprueba la longitud exacta del medio.
El cierre del dispositivo libera su descriptor y BootMedia conserva el
original hasta el fin de la sesión. El dispositivo anuncia protección
contra escritura y rechaza también escrituras emitidas sin negociar RO.

La consola exige un mensaje de ejecución de /init, una línea distinta
del eco del comando y otro prompt. La prueba requiere /dev/vda, SquashFS,
una raíz overlay en /root, os-release de Parrot, systemd ejecutable,
arquitectura x86_64 y la versión del kernel de la ISO. Un pánico, pérdida
de datos serie o agotar el presupuesto de pasos invalida la prueba.

En el [i8254](https://www.cs.umb.edu/cs341/Intel8254/I8254PIT.pdf),
las lecturas del contador 2 en modo cero alternan bytes bajo y alto.
El latch conserva una muestra para el par de lecturas. El contador
continúa tras llegar a cero y la señal OUT permanece activa.

### Servicios EFI después de la salida

El perfil de consola Live de `faf30715` conserva las variables del
invitado, el almacén privado y los intervalos de ejecución publicados.
Descarta los protocolos de arranque y los identificadores de archivos.
La máquina conserva el propietario del almacén hasta el final de la sesión.

En [SetVirtualAddressMap](https://uefi.org/specs/UEFI/2.10/08_Services_Runtime_Services.html#efi-runtime-services-setvirtualaddressmap)
el perfil admite una transición con descriptores de 48 bytes de versión
1. Cada región de ejecución debe coincidir en tipo, tamaño y dirección
física. Se rechazan duplicados, solapamientos, punteros no canónicos y
direcciones sin alinear. El firmware prepara ambas tablas antes de
publicar los punteros virtuales y sus CRC. Los dos servicios de transición
conservan las direcciones físicas.

Las llamadas del kernel solo se atienden en modo largo a nivel cero
cuando la traducción de la instrucción llega a la página del firmware
y coincide el RET. Se conserva la lectura de variables con atributo
de ejecución, las consultas de capacidad y la política de escritura
limitada al espacio de shim. Los demás servicios no implementados
devuelven EFI_UNSUPPORTED. No se afirma cobertura general de UEFI.
