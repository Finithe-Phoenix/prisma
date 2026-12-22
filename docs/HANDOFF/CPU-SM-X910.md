# Primer diagnóstico de CPU de sistema de Prisma en la SM-X910

21 de diciembre de 2026 · Avance parcial de F3-SYS-001 ·
[RFC 0024](../rfc/0024-system-cpu-probe.md) ·
[Plan](../PLAN-PRISMA-PARROT-X86.md)

## Resultado físico

En la Galaxy Tab S9 Ultra con Android 17 se actualizó el APK existente a
`dev.prismaemu.linux` 0.9-lab. Se comparó el hash instalado con el local.
En la pantalla inicial de Prisma, pulsar **CPU x86-64** con el escritorio
cerrado. Repetir después de cerrar el diálogo. En tres ciclos se obtuvo la
misma traza. Solo estaba activo el proceso Android de la aplicación bajo su
UID. El archivo testigo del perfil de Parrot conservó su huella.

```text
APK  fba66759576fc0cbb6cc5c1b853920f18b805ec0b7bd43bdab1fab07c5603feb
1000   JIT   12 B ARM64   RAX=41
1005   CPU   WriteCr2(0)   RAX=41 CR2=41
1008   JIT   260 B ARM64   RAX=0
100a   CPU   ReadCr2(0)   RAX=41 CR2=41
100d   JIT   320 B ARM64   RAX=42
1010   CPU   Cli   RAX=42 CR2=41
1011   CPU   Sti   RAX=42 CR2=41
1012   CPU   Hlt   RAX=42 CR2=41
CPL 0  HLT · RIP 0x1013
CPL 3  #GP(0) · RIP 0x1005
Sin JIT  bloqueado
```

Los pasos JIT son MOV, XOR y ADD emitidos por `prisma-translator` y
ejecutados en ARM64 por `prisma-runtime`. Los cinco pasos CPU se interpretan
en [control.rs](../../shell/prisma-system/src/control.rs). El fallo de
protección es una salida interna anterior a la escritura, sin inyección
mediante IDT. La prueba negativa desactiva el despacho antes del primer
bloque. No se proporcionan archivos ni código externo al método JNI.

La [prueba integrada](../../shell/prisma-system/src/lib.rs) solo opera con un
programa conocido. El escritorio de referencia sigue en ARM64 con PRoot.
Faltan un procesador de sistema de propósito general, MMU, dispositivos y
arranque. El diagnóstico no prueba compatibilidad con la ISO ni rendimiento
del escritorio x86.

## Matriz de la ruta de usuario

La tabla procede del [ejemplo de cobertura](../../shell/prisma-system/examples/coverage.rs).
Cada fila corresponde a una codificación concreta. La emisión de código
ARM64 por sí sola no certifica su semántica. La columna de usuario conserva
las trampas normales aunque el diagnóstico de sistema pueda manejar el
mismo opcode. En particular, SYSCALL no valida el despacho a un kernel invitado.

| Instrucción | Ruta de usuario |
| --- | --- |
| MOV EAX,41 | Emite ARM64 |
| XOR EAX,EAX | Emite ARM64 |
| ADD EAX,1 | Emite ARM64 |
| HLT | Trampa |
| MOV CR2,RAX | Trampa |
| MOV RAX,CR2 | Trampa |
| MOV CR0,RAX | Trampa |
| MOV CR3,RAX | Trampa |
| MOV CR4,RAX | Trampa |
| CLI | Trampa |
| STI | Trampa |
| CPUID | Emite ARM64 |
| RDMSR | Trampa |
| WRMSR | Trampa |
| LGDT [RAX] | Trampa |
| LIDT [RAX] | Trampa |
| INVLPG [RAX] | Trampa |
| IRETQ | Sin decodificar |
| SYSCALL | Emite ARM64 |
| SYSRETQ | Sin decodificar |
| FLD1 | Sin decodificar |
| PXOR XMM0,XMM0 | Emite ARM64 |
| VADDPS YMM0,YMM0,YMM1 | Sin decodificar |
| VPADDD YMM0,YMM0,YMM1 | Sin decodificar |
| LOCK XADD [RAX],ECX | Emite ARM64 |

## Reproducción local

Usar Ubuntu 22.04 WSL2 en el directorio nativo de Prisma. Ejecutar una orden
a la vez con el control de memoria del repositorio. La compilación del APK
se documenta en el [laboratorio Android](../../tools/android/parrot/README.md).

```bash
scripts/prisma-local-run.sh sys-tests cargo +stable test --locked --manifest-path shell/Cargo.toml -p prisma-system --all-targets
scripts/prisma-local-run.sh sys-audit cargo +stable run --locked --manifest-path shell/Cargo.toml -p prisma-system --example coverage
scripts/prisma-local-run.sh sys-lint cargo +stable clippy --locked --manifest-path shell/Cargo.toml -p prisma-system --all-targets --no-deps -- -D warnings
scripts/prisma-local-run.sh sys-asan env RUSTFLAGS=-Zsanitizer=address ASAN_OPTIONS=detect_leaks=1 cargo +nightly test --locked --manifest-path shell/Cargo.toml -p prisma-system --lib --target x86_64-unknown-linux-gnu
```

Pasaron siete pruebas del módulo en el host, también con AddressSanitizer,
Clippy del módulo, formato y 22 pruebas Python del compañero Android.
En el host x86-64 se exige que el diagnóstico no se declare exitoso.
El primer build ARM64 falló al buscar Clang sin versión. El script ya fija
el compilador para API 29 y llvm-ar del NDK. Se conservó el fallo
`sys001Arm` con código 101. La compilación final `fluidSys001b` terminó con 0.
Registros en `~/prisma-logs/F3-WN-019-20261221/`. La captura y las trazas
`sys001b-*` se guardan en las pruebas locales del dispositivo.

## Pendientes de la fase 1

La matriz histórica local `shell/prisma-translator/tests/fused_flags.rs`
se repitió sobre esta revisión. Los 96 653 casos tuvieron cero diferencias
en los recorridos fusionado, separado e interpretado. El resultado anterior
a los cambios `34acea6c` y `ace1e9a3` no se reprodujo. El evaluador de la
prueba corre en x86-64. Es un diagnóstico independiente de los tres ciclos
en silicio ARM64. El archivo previo sigue sin modificar en WSL y su copia
se encuentra en la rama de archivo. Registro local `sys001Flags.log`.

- Validar los resultados de los registros y cada bandera antes de ampliar
  el repertorio. Evitar confundir los resultados del core C++ con la ruta Rust.
- Completar el estado de control, MSR, segmentos, transiciones de modo,
  excepciones precisas, interrupciones, retorno y reanudación tras HLT.
- Ampliar la matriz con pruebas diferenciales, capacidades CPUID coherentes,
  memoria y atómicos. Seguir con una sola vCPU hasta validar esos contratos.
- Conservar el límite de entrada del diagnóstico. La ISO solo corresponde
  a la ruta de arranque cuando exista memoria de invitado aislada.
