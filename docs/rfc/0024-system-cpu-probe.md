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

## Límites de confianza

El método JNI no recibe archivos, direcciones de memoria ni bytes desde un
intent. Solo ejecuta la secuencia constante, sin instrucciones de memoria ni
saltos. Cada llamada usa estados independientes inicializados a cero. El
traductor ejecuta una instrucción por bloque. El contador de ejecución avanza
después de retornar de ARM64. El objeto de memoria ejecutable pertenece a
`execute_block` y se descarta al retornar. La ruta de control detiene la CPU
virtual con HLT sin detener el procesador físico.

La ruta privilegiada admite movimientos entre CR2 y registros generales
con ModRM de registro y REX opcional. Comprueba CPL antes de tocar CR2 o
ejecutar HLT. Para CLI y STI comprueba CPL e IOPL en modo largo y modela
la inhibición de interrupciones de STI durante la instrucción siguiente.
La prueba ejecuta CLI, STI y HLT. Comprueba que IF permita reconocer una
interrupción al final. Todavía no modela el controlador ni el despertar.
En CPL 3 se devuelve una salida de protección con RIP en la instrucción que
falla. No hay inyección de excepciones por IDT, cambio real de anillo ni
traducción de direcciones. CR2 es un registro de la CPU invitada y nunca
accede a un registro de control físico.

## Pruebas y siguiente decisión

En CPL 0, comprobar la secuencia RAX 41, 0, 41 y 42, CR2 41 y RIP 0x1013.
En CPL 3, la escritura de CR2 debe fallar en 0x1005 y conservar CR2.
Con JIT desactivado, exigir cero instrucciones ejecutadas y cero avance.
Un host x86-64 que emite ARM64 no puede certificar ejecución física.

Antes de permitir bytes externos hacen falta una memoria de invitado
delimitada, un decodificador de sistema general, excepciones precisas y un
modelo completo de privilegios. Evaluar esas garantías en pruebas aisladas
antes de implementar el arranque directo. No conectar la ISO a este sondeo.
