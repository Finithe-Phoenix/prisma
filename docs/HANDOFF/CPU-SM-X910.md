# Diagnóstico de CPU de sistema de Prisma en la SM-X910

21 de diciembre de 2026 · Avance parcial de F3-SYS-001 ·
[RFC 0024](../rfc/0024-system-cpu-probe.md) ·
[Plan](../PLAN-PRISMA-PARROT-X86.md)

## Actualización de la SM-X910 · APK 0.11-lab

El 21 de diciembre de 2026 se actualizó el mismo paquete y se comprobó la
huella instalada. Se completaron tres ciclos de **CPU x86-64** en 0.10 y
otros tres en 0.11. Los tres informes de 0.11 coincidieron byte a byte.
Durante el diagnóstico solo se observó el proceso de la aplicación bajo su
UID. La huella del archivo testigo del perfil Parrot se mantuvo intacta.

| Escenario integrado | Resultado en 0.11 |
| --- | --- |
| Control original | RAX 42, HLT en 0x1013, protección en 0x1005 y bloqueo sin JIT |
| Interrupción sintética | El vector 32 reanudó la CPU detenida en HLT. Retorno a 0x2018 |
| Protección de CR2 | El fallo en CPL 3 guardó 0x2300. El manejador de prueba devolvió el control a 0x2303 |
| Retorno de eventos | Tres IRETQ y cuatro bloques JIT, con RAX 42 y la pila de usuario restaurada |
| Llamada rápida | SYSCALL a 0x2400, SYSRETQ a 0x2307, 21 bloques JIT y RAX 42 |

```text
APK 0.11    b369636d9affc21a31e6b3323f10a0ecdcd84ddd7fc8e7b6f2040dc11c22f9ca
Informe     873db9881e86112732e7016e30bd45c4b8a5cfc5485f39358d672a16891483aa
```

El trabajo se divide en dos commits de Rust. [Eventos y retorno](../../shell/prisma-system/src/events.rs)
en `34e53744` y [registros y llamadas rápidas](../../shell/prisma-system/src/fast.rs)
en `4cfeec37`. Cada [programa integrado](../../shell/prisma-system/src/scenario.rs)
usa su propia memoria lineal acotada. Las operaciones de control, pila y
acceso a las tablas son interpretadas por Prisma. El JIT solo traduce
operaciones de registro seleccionadas. Ningún programa procede de la ISO.

### Validaciones de esta revisión

Las órdenes de reproducción del módulo se encuentran más abajo. Para la
prueba física, abrir **CPU x86-64** con el escritorio cerrado, registrar
el informe y cerrar el diálogo. Repetir tres veces y verificar las cinco
filas de la tabla y la igualdad de los informes. Cada ejecución vuelve a
crear la memoria y los registros. Las pruebas de Android usaron la pantalla
de la tableta, con ADB para instalar el APK y recoger evidencia.

- CTest de base, 1 188 casos. Suite compacta de cierre, 1 181 casos y
  7 674 comprobaciones. Pruebas Python del compañero Android, 22 casos.
- Rust estable, 17 casos del módulo. AddressSanitizer y detección de fugas
  en el host, 17 casos. Clippy con advertencias como errores en el módulo
  para host y destino Android ARM64. Formato correcto.
- La primera ejecución de Clippy detectó dos usos de partición de arreglos
  por tamaño constante. Se corrigieron y se repitieron las pruebas.
- Todos los controles finales terminaron con código 0. Registros en
  `~/prisma-logs/F3-WN-019-20261221/` con prefijos `sys001c`, `sys001d`,
  `sys001e` y `fluidSys001`. Informes locales del dispositivo `sys001e-*.txt`
  y captura `sys001e-cpu-1.png`.

### Alcance pendiente de F3-SYS-001

Completar CPUID según capacidades realmente soportadas, registros de
control, transición de modos y propagación de excepciones y fallos
anidados. Comprobar los efectos de INVLPG con una MMU y TLB reales.
Las direcciones de prueba son lineales sin paginación. No hay APIC,
controlador de disco ni arranque de un kernel. Mantener aislada la entrada
de código externo. Consultar el [RFC 0024](../rfc/0024-system-cpu-probe.md).

## Historial del APK 0.9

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

## Diagnóstico histórico de banderas

La matriz histórica local `shell/prisma-translator/tests/fused_flags.rs`
se repitió sobre esta revisión. Los 96 653 casos tuvieron cero diferencias
en los recorridos fusionado, separado e interpretado. El resultado anterior
a los cambios `34acea6c` y `ace1e9a3` no se reprodujo. El evaluador de la
prueba corre en x86-64. Es un diagnóstico independiente de los tres ciclos
en silicio ARM64. El archivo previo sigue sin modificar en WSL y su copia
se encuentra en la rama de archivo. Registro local `sys001Flags.log`.
