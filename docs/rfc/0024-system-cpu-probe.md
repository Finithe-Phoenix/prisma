---
id: 0024
title: Diagnóstico del modo de sistema x86-64 en Android ARM64
status: proposed
authors: [Codex]
created: 2026-12-21
updated: 2026-12-21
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

### Límite actual

La implementación cubre las codificaciones de las pruebas. La inyección de
la interrupción es determinista y carece de APIC y reloj. Solo se entrega
el fallo de protección previsto. Otros problemas, incluidos descriptores
inválidos y fallos durante la entrega, devuelven un error al diagnóstico.
Faltan paginación, permisos por página, cambios de modo, fallos anidados y
validación general del ISA. No habilitar la entrada de código de una ISO en
esta ruta de pruebas.
