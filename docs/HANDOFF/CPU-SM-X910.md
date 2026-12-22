# Diagnóstico de CPU de sistema de Prisma en la SM-X910

22 de diciembre de 2026 · Avance parcial de F3-SYS-001 ·
[RFC 0024](../rfc/0024-system-cpu-probe.md) ·
[Plan](../PLAN-PRISMA-PARROT-X86.md)

## Primer CMPXCHG con LOCK del recorrido · APK 0.24-lab

En la SM-X910, abrir **Kernel amd64** y después **Prueba extensa**.
Se usa el vmlinuz original de Parrot 7.5 sin initrd ni disco. El kernel
se descomprime y ejecuta código en la mitad alta con una vCPU y 96 MiB
de RAM. El entorno ARM64 con PRoot es independiente. Siguen pendientes la
consola interactiva, el cargador de la ISO y la sesión Live.

| Medición | Resultado |
| --- | --- |
| Instrucciones completadas | 983 947 816 |
| Huella de RIP y registros generales | `514147d6264d34b8` |
| JIT en la SM-X910 | 427 380 751 instrucciones y 425 745 171 aciertos |
| Reutilizaciones de IR en la SM-X910 | 893 553 518 |
| Última instrucción completada | 0xffffffff814b15ca |
| Próxima instrucción | `f0 ff 43 58` en 0xffffffff814b15ce |
| SHA-256 del APK instalado | `d9d8a470d16f21248bfd2256efebff67c557b932d097233480541661feb23273` |
| SHA-256 del informe físico extenso | `4240063c534b396a7dcd5598064f62b85d43f93a4c39a7339532c27ef73644bc` |

El desensamblado del ELF identifica `LOCK INC DWORD PTR [RBX+0x58]`.
La siguiente tarea de F3-SYS-001 es incorporar las formas de memoria de
INC y DEC con LOCK. Revisar `decode_group5` del decodificador Rust y
`supported` e `interpret` del intérprete. Comprobar el permiso de escritura
antes de leer, preservar CF y actualizar las demás banderas. Probar cruces
de página, desbordamiento, índices y rechazo de LOCK con destino registro.
Mantener el JIT de registros separado de la memoria invitada y el perfil
de CPUID limitado a capacidades verificadas.

En `85b9e9bc`, el intérprete de WSL reprodujo el contador, la huella y las
dos direcciones de la tabla. La suite con ese ensayo pasó 91 pruebas en
265,49 s. En la tableta pasaron 90 pruebas Rust por separado y el ensayo
con la imagen se ejecutó desde el APK. En WSL pasaron las 297 pruebas
unitarias del decodificador y las cinco de integración, Clippy para
ambos destinos, formato, ASan, 22 pruebas de Android y 1188 de CTest.
Los 18 informes extensos, los 18 breves y los 18 de CPU se cotejaron por
SHA-256 en grupos de tres por versión y tipo de prueba.

### Matriz parcial de ejecución de sistema

La [CPU](../../shell/prisma-system/src/cpu.rs) separa instrucciones de
sistema, interpretación del [IR](../../shell/prisma-system/src/scalar.rs)
y JIT restringido a operaciones de registro. Las pruebas de
[operandos](../../shell/prisma-system/src/scalar_tests.rs) y
[paginación](../../shell/prisma-system/src/paging_tests.rs)
comprueban excepciones con memoria aislada de la CPU invitada.

| Familia | Decodificación y ruta de sistema | Estado o fallo comprobado | Evidencia |
| --- | --- | --- | --- |
| PUSHFQ y POPFQ | CPU en Rust y MMU | RFLAGS, CF, RSP, IF, IOPL y fallo de página sin escritura parcial | `stack_flags_fault_before_commit_across_pages` y 0.19 |
| BT, BTS, BTR y BTC | Decodificador Rust, IR y StoreCarry | Índice enmascarado, tamaño de escritura, CF, fallo sin publicar CF | `bit_operations_honor_width_and_publish_old_bit` y 0.20 |
| DIV e IDIV relativos a RIP | Operación escalar con lectura paginada | Cociente, resto, fallo de lectura antes del cálculo | `rip_divisor_is_loaded_before_any_arithmetic_side_effect` |
| CR4 y tablas sobre RSP | CPU en Rust y MMU | Privilegios, PGE y lectura de CR4 en el rango alto | `paging_global_control_and_stack_tables_are_privileged` y 0.20 |
| MOV mediante FS y GS | IR con LoadSegBase y memoria invitada | Byte alto, cambio de base tras SWAPGS y frontera entre páginas | `gs_rip_store_uses_live_base_after_swapgs` y 0.21 |
| SUB con GS | IR con lectura paginada antes de modificar RAX y RFLAGS | JE tomado, JE no tomado y fallo sin escritura | `gs_relative_sub_drives_both_arms_and_preserves_flags_on_fault` y 0.22 |
| MOV CR3 y ADD con RIP alto | CPU en Rust, JIT de registros y TLB | Cambio de bytes al alternar raíces y #PF(17) con NX | `upper_half_refetches_code_after_address_space_changes` en ARM64 |
| LIDT [RDI] | ModR/M y carga mediante la MMU | Tras fallar la lectura del último byte, un #GP usa la IDT previa | `lidt_rdi_updates_exception_target_only_after_a_complete_read` |
| CMPXCHG con memoria | IR AtomicCmpxchg con acceso exclusivo en una vCPU | Escritura en ambos resultados, fallos de permiso y ausencia | `compare_exchange_write_faults_even_when_the_comparison_fails` |
| x87, SSE, AVX, AVX2 y demás formas de LOCK | Sin habilitar de forma general en la ruta de sistema | Falta validar estado, excepciones y orden de memoria | Pendiente de F3-SYS-001 |

En un ejecutable de prueba independiente para aarch64-linux-android,
los cinco casos de [exec_bittest](../../shell/prisma-runtime/tests/exec_bittest.rs)
pasaron en la SM-X910. La prueba matricial compara 48 combinaciones de
instrucción, ancho, índice y valor inicial, incluidas las dos copias de CF.
Ejecuta directamente el traductor Rust para comprobar su salida ARM64.
El APK de sistema mantiene esas operaciones en el intérprete de IR.

### Verificación de las versiones 0.19 a 0.24

Repetir el procedimiento de 0.18 con la misma imagen privada. Cada
ejecución extensa empieza en la entrada de 64 bits de Linux y vuelve
a descomprimir. Las pruebas en WSL fijan las huellas anteriores para
detectar cambios de ruta. Cada versión recibió tres ejecuciones breves,
tres extensas y tres controles de CPU. Comparar dentro de la misma versión.
Los hashes de informe corresponden a la captura de texto de la interfaz,
incluidos los saltos de línea de PowerShell.

- Se conserva la misma muestra de 64 253 108 bytes en el paso 983 902 208
  y la primera instrucción de la entrada en el paso 983 936 038. Las
  versiones 0.19 a 0.23 se pueden reproducir en `83b5cbc6`, `35f95b02`,
  `656b7d02`, `1e586cea` y `8f99c692`.
- Los registros de la máquina de Danny quedan bajo
  `~/prisma-logs/F3-WN-019-20261221/`. Las letras m, n, o, p, q y r
  identifican esas seis versiones en orden. Para la comparación extensa,
  consultar `sys001iEntryM.log` hasta `sys001iEntryR.log` y sus archivos
  `.exit`. El código 0 exige controles de progreso, aunque admite una
  próxima instrucción sin implementar. Revisar también el informe HOST IR.
- Fallos preservados con código 101. En `sys001ntest` se invocaba el
  antiguo acceso directo de BT en lugar del paso completo. En
  `sys001otest` se corrigió una variable al separar los prefijos. En
  `sys001oBtest` dos pruebas escribían sobre una tabla de páginas propia
  de la imagen sintética. En `sys001qclippy` se corrigió la conversión de
  un desplazamiento con signo. Las repeticiones usan nombres distintos.
- Capturas y texto en `%LOCALAPPDATA%\Prisma\diagnostics\SM-X910-20261221\desktop`.
  Las imágenes, binarios de prueba y registros están fuera de Git.

## Carga de la IDT del kernel · APK 0.23-lab

La ejecución superó LIDT [RDI]. El siguiente punto fue
`LOCK CMPXCHG QWORD PTR [RBX],RDX` en 0xffffffff821861ec.
El desensamblado del ELF muestra `f0 48 0f b1 13` seguido de
JNE. El informe de la interfaz solo incluye los primeros cuatro bytes.

| Medición | Resultado |
| --- | --- |
| Pasos y huella RIP más registros generales | 983 947 559 y `8fa432a8783f7753` |
| JIT en la SM-X910 | 427 380 693 instrucciones y 425 745 171 aciertos |
| Reutilizaciones de IR en la SM-X910 | 893 553 453 |
| Última instrucción | 0xffffffff821861ea |
| SHA-256 del APK instalado | `a075c6f40691d1395fabec2385bf95069d1410f57bbfaaba2fb869de0b6dfe82` |
| SHA-256 del informe físico extenso | `1a66583552782b70706b1721eca1f57d7c97b0c862e114051aca02d46944eb52` |

En la SM-X910 pasaron 87 pruebas del módulo de sistema además de la
ejecución del kernel en el APK. La carga de la IDT no demuestra aún la
entrega de interrupciones externas al kernel de Parrot.

## Operaciones sobre memoria de la CPU invitada · APK 0.22-lab

La SM-X910 superó SUB mediante GS y llegó a LIDT [RDI] en
0xffffffff81337bf4. Aún no se había ejecutado esa variante de LIDT.
La lectura completa del descriptor de diez bytes debe preceder a la
sustitución de la tabla activa.

| Medición | Resultado |
| --- | --- |
| Pasos y huella RIP más registros generales | 983 943 791 y `80b10340bc8b4a86` |
| JIT en la SM-X910 | 427 379 009 instrucciones y 425 743 837 aciertos |
| Reutilizaciones de IR en la SM-X910 | 893 550 795 |
| Última instrucción | 0xffffffff81337bf0 |
| SHA-256 del APK instalado | `8871172039aeaa74caaa835b452ba526c300532a147254786fce78487815297b` |
| SHA-256 del informe físico extenso | `1ce80e8a635a3514a22ddec66001316c2694fcdcf1bdb4027d31971d7b51e2a5` |

Se ejecutaron además 85 pruebas de prisma-system compiladas para
aarch64-linux-android en la tableta. La prueba de la imagen fijada
se hizo por separado desde el APK. El control de cambio de CR3 en
la mitad alta obligó a ejecutar el JIT. La misma dirección con dos
instrucciones distintas produjo la secuencia esperada y NX impidió
una ejecución posterior. Siguen pendientes los bloques enlazados.

## Accesos mediante GS · APK 0.21-lab

El kernel ejecutó la escritura a través de GS en la mitad alta.
Avanzó hasta `SUB RAX,GS:[RIP+0x451565]` en 0xffffffff83adfa9b.
Este acceso forma parte de una comparación seguida de JE. Para el
diagnóstico se conservan ambos resultados del salto en pruebas sintéticas.

| Medición | Resultado |
| --- | --- |
| Pasos y huella RIP más registros generales | 983 940 389 y `af3285f6593d6ef0` |
| JIT en la SM-X910 | 427 378 075 instrucciones y 425 742 907 aciertos |
| Reutilizaciones de IR en la SM-X910 | 893 547 538 |
| Última instrucción | MOV RAX,[RSP+0x10] en 0xffffffff83adfa96 |
| SHA-256 del APK instalado | `14a51b2488162f84178e3ba3fc6e2b81a37499aee6a13aee6ade8ce920289082` |
| SHA-256 del informe físico extenso | `a1c288b0139fb840fe4b1b04d07daf0056f1baef30780870db30053317dfc7ca` |

## Paginación del kernel principal · APK 0.20-lab

La ejecución de la SM-X910 pasó el BT de 0x3accbc8 y alcanzó código
en la mitad alta del espacio virtual. El último MOV leyó CR4 en
0xffffffff83adf727. Los bytes `65 48 89 05 a6 ad 46 00` siguientes
corresponden a una escritura de RAX relativa a RIP con base GS.
El desensamblado corresponde al ELF de la imagen verificada. El cálculo
lineal requiere sumar la base GS del invitado en el instante del acceso.

| Medición | Resultado |
| --- | --- |
| Pasos y huella RIP más registros generales | 983 939 500 y `89604cedf04191e4` |
| JIT en la SM-X910 | 427 377 893 instrucciones y 425 742 780 aciertos |
| Reutilizaciones de IR en la SM-X910 | 893 546 802 |
| Próximo RIP | 0xffffffff83adf72a |
| SHA-256 del APK instalado | `9a075e753e8e6932250d2adc9e13650822c34bb9297e4eb0507a305a809bf953` |
| SHA-256 del informe físico extenso | `f70b3cc7475f1a9a94c5bcb6666a9ffcd509c05937d6a7980f02974e8e986ce7` |

El ensayo de WSL con el intérprete de Prisma reprodujo el mismo
contador, huella y RIP con 80 pruebas en 258,83 s. Coincidieron las cinco
muestras y la entrada al ELF documentadas en 0.18. El control independiente
con libzstd solo cubre la descompresión. El intérprete y el APK comparten
implementaciones de CPU y MMU, por lo que sus coincidencias por sí solas
no descartan un error común.

## Comprobación de CPU del kernel · APK 0.19-lab

El mismo kernel alcanzó `BT EDX, 12` en 0x3accbc8 después de leer CR4.
El flujo ya atraviesa PUSHFQ y POPFQ. El perfil de CPUID.1 conserva
EDX=0x60. La máscara 0x07008161 de la rutina de Linux exige más capacidades.
El llamador continúa aunque la rutina devuelva un error. Llegar hasta CR4
no acredita la compatibilidad de todas las extensiones.

| Medición | Resultado |
| --- | --- |
| Pasos y huella RIP más registros generales | 983 936 192 y `674af2f9221c3cb1` |
| JIT en la SM-X910 | 427 376 520 instrucciones y 425 741 549 aciertos |
| Reutilizaciones de IR en la SM-X910 | 893 544 439 |
| Última instrucción | XOR EAX,EAX en 0x3accbc6 |
| SHA-256 del APK instalado | `8ddc5ad30b4822ab9cbe3f68e09304896de8c99a01ca4d89ec6c6c56a6099e68` |
| SHA-256 de los tres informes físicos extensos | `f7bc98e3d726b8574d880c03e41ef4ae16338ece793ad0164d96cd790feea256` |

El intérprete de WSL coincidió en las cinco muestras, la entrada al ELF,
el contador final, la próxima instrucción y la huella de registros. La
suite release de sistema con la prueba extensa tardó 243,87 s frente a
342,88 s en el registro anterior, con 75 y 71 pruebas respectivamente.
Son dos observaciones locales, sin control térmico ni medición de cuadros.
Se conserva la prueba breve previa a cada ciclo extenso y se mantiene
intacto el archivo de control del perfil ARM64.

## Entrada en el kernel principal · APK 0.18-lab

En la SM-X910, pulsar **Kernel amd64** y, al terminar la prueba breve,
**Prueba extensa**. Cada arranque comienza desde el vmlinuz verificado.
El APK `dev.prismaemu.linux` 0.18-lab usa la CPU de Prisma en Rust,
una vCPU, RAM de 96 MiB y un puerto COM1 virtual. El perfil ARM64 que se
ve detrás del diálogo no participa en el ensayo. No se ha montado la ISO.

| Control | Resultado de la ejecución extensa en ARM64 |
| --- | --- |
| Primer salto al descompresor reubicado | 0x4da4bc0 |
| Muestra de 64 253 108 bytes | Paso 983 902 208 |
| Primera instrucción completada en la entrada del ELF | 0x3adeec0 en el paso 983 936 038 |
| Pasos retirados al detenerse | 983 936 153 |
| JIT ARM64 | 427 376 504 instrucciones y 425 741 549 reutilizaciones |
| Reutilizaciones de IR | 893 544 438 |
| Huella de registros generales y RIP | `7d58d2e3aae4d8bd` |
| Última instrucción completada | CALL en 0x3adeeee |
| Próxima instrucción | PUSHFQ en 0x12de460, byte 9c |
| Serie | Mensaje temprano de nokaslr, sin bytes omitidos |

El invitado produjo íntegramente la salida de Zstandard sin recibir el
contenido de referencia. El flujo contiene el ELF y datos de reubicación.
La siguiente tabla recoge las huellas de prefijos desde la dirección física
0x1000000, comparadas por el ensayo extendido de WSL con libzstd. La
tableta presenta en pantalla la última muestra completa. El instante de
muestreo no identifica la instrucción exacta que escribió el último byte.

| Bytes | Paso de muestreo | SHA-256 |
| --- | --- | --- |
| 4 194 304 | 16 778 240 | `4d7e8b12fdb16ccc0a2e5712ea49be2dccfa3777cd015cc1490f64145aae0324` |
| 8 388 608 | 106 724 352 | `00489b228bd39b52fb9251b85c2b2e94528a55e8524d9592eb23d30a28277d1a` |
| 16 777 216 | 275 145 728 | `5ff6e0cbdcc9fac03ab7ffd731b908e755b3ee1cc85a105f7b64a99e5cb6a630` |
| 33 554 432 | 616 512 512 | `add5a4a780356b0daacbab142cde9f54977742276007c50e5b407f4cd78ed785` |
| 64 253 108 | 983 902 208 | `4fbc0697232f48926dc155fcb5edc6692fd23afc8ec3f6f5b214d17be5eaeb4d` |

El encabezado indica tres entradas de programa. El segundo PT_LOAD comienza
en el desplazamiento 0x2400000 y se carga en 0x3200000. La entrada declarada
0x3adeec0 corresponde al desplazamiento 0x2cdeec0. El observador verificó
los primeros 16 bytes del destino al completar la primera instrucción,
`MOV R15, RSI`. El programa invitado eligió y alcanzó esa dirección.
El límite anterior de REP bloqueaba la copia del primer segmento. El
[registro de diseño](../rfc/0024-system-cpu-probe.md) explica el cambio.

### Cobertura de modo sistema y siguiente diagnóstico

| Instrucciones | Ruta en Prisma | Comprobación |
| --- | --- | --- |
| PREFETCHT0 con memoria | El decodificador valida ModRM y desplazamiento. El IR de la sugerencia no altera el estado | Direcciones ausentes sin lectura y codificaciones inválidas rechazadas |
| REP MOVSQ y STOS | Intérprete de cadenas con MMU por elemento | Cruce de página, solapamiento y límite por instrucción |
| MOVZX EDI,AH | IR con selección de byte alto en el intérprete | AH frente a SPL, extensión de los otros tres registros |
| ENDBR64 | CPU con CET ausente | Entrada a la rutina en 0x3accb50 |
| LGDT, LIDT sobre RSP, MOV DS, SS y ES | CPU y descriptores del invitado | Privilegios, presencia, tipo y sombra de interrupciones de SS |
| LEAVE | Carga mediante MMU antes de actualizar RBP y RSP | Fallo sobre el segundo tramo de la lectura |
| PUSHFQ | Pendiente | Reproducible tras entrar en el kernel, antes de la comprobación de CPUID |

El bloqueo de PUSHFQ de esta versión quedó cubierto en 0.19.
El desensamblado de
la imagen muestra una máscara 0x07008161 sobre CPUID.1:EDX en 0x12de4e9.
El perfil actual solo publica 0x60 en ese campo. Verificar la semántica
de cada capacidad antes de exponerla en el perfil de sistema.

### Reproducir la comprobación de 0.18

Para el host usar la ruta de la sección de 0.16 y el mismo vmlinuz de la
tabla de 0.15. Ejecutar desde el repositorio nativo de WSL.

```bash
test -s "$PRISMA_LAB_VMLINUZ" || exit 1
scripts/prisma-local-run.sh sys-elf env PRISMA_LAB_STEPS=4294967295 \
  cargo +stable test --release --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system --lib -- --nocapture
```

Buscar las cinco líneas `ELF verified` y el informe `HOST IR`. Comparar
RIP, huella, contador, muestra, dirección de entrada y paso. El intérprete
del host informa cero operaciones JIT por diseño. La prueba corta sin
PRISMA_LAB_STEPS no certifica el recorrido extenso.

### Validaciones de 0.18

Tres ciclos físicos extensos produjeron informes idénticos. Se verificaron
también tres pruebas breves y tres de CPU, con iguales resultados dentro
de cada grupo. El panel seguía mostrando progreso a los 131–133 segundos
en las tres pruebas extensas. Son tiempos de muestreo de la interfaz.
El rendimiento interactivo sigue sin medirse. Tras los controles no se
observó el hilo de kernel en ejecución. El heap nativo notificó 18 007 KiB
asignados y 114 620 KiB libres en su reserva. La PSS de todo el proceso era
248 656 KiB en esa muestra. El archivo testigo del perfil ARM64 y el
vmlinuz privado conservaron sus huellas.

El resultado en el host fue de 983 936 153 pasos con la misma huella
de RIP y registros generales, el mismo instante de muestreo del resultado
completo y la misma entrada al kernel. Esa ejecución usó exclusivamente
el intérprete de pruebas de Prisma. La comparación de recorridos utiliza
el mismo decodificador. La descompresión con libzstd es una segunda fuente
independiente para los datos.

Se comprobó **Detener** en otra ejecución a 47 185 920 instrucciones,
con la muestra de 4 MiB correcta. Se cerró el resultado y se volvió a
arrancar desde el comienzo. El informe de cancelación no se contó como
ejecución completa. El botón **CPU x86-64** conserva su prueba independiente.
La ruta de Android usa una ventana de progreso y JNI. La CPU y las
mediciones se implementan en Rust.

```text
APK 0.18    1b8c44df1d4bd67c4b3e5512354d8455b74e492e6d2f0a71b398260d459578f5
Informe     672a05462ba5b26f360b0b4d82e8872a71347e003f1a326d774903b3d5c87c45
```

Los artefactos locales están en
`%LOCALAPPDATA%\Prisma\diagnostics\SM-X910-20261221\desktop`.
Los prefijos son `sys001l_first` para la cancelación y `sys001l_ex`
para las pruebas extensas. Los registros de WSL se guardan en
`~/prisma-logs/F3-WN-019-20261221/`. El primer encuentro con PREFETCHT0
está en `sys001iElfL`. El límite de REP se documenta en `sys001iPrefL`.
Ambos ensayos devolvieron 0 al cumplir los controles anteriores. Sus
informes constatan dos paradas por causas distintas. La verificación
actual se encuentra en `sys001iEntryL`.

La compilación final `fluidSys001lB` pasó la verificación de firma y la
comparación del archivo instalado. Pasaron formato y Clippy de Rust en
el host, Clippy para Android ARM64, 296 + 5 pruebas del decodificador,
71 de sistema, 367 de biblioteca con ASan y detección de fugas, 22 de
integración Python y 1 181 del núcleo C++ sin los casos de señales.
CTest completo pasó 1 188 de 1 188 casos. Se conservan los registros
en `~/prisma-logs/F3-WN-019-20261221/` con prefijos `sys001l` y
`fluidSys001lB`. El APK es de laboratorio y requiere que el archivo
vmlinuz se encuentre ya en el directorio privado.

## Primer MiB del ELF comprobado · APK 0.17-lab

En este corte se usó `dev.prismaemu.linux` 0.17-lab. **Kernel amd64**
ejecuta código de la imagen verificada de Parrot 7.5 en el motor Rust.
Tres ciclos físicos retiraron 16 777 216 instrucciones cada uno. Pararon
al alcanzar el presupuesto, con la próxima instrucción en 0x4dbde99. El
descompresor sigue trabajando. No se ha iniciado la consola ni se ha
conectado el initramfs o un disco. **Abrir escritorio** sigue siendo ARM64.

| Medida | Resultado por ciclo en la SM-X910 |
| --- | --- |
| Instrucciones vía JIT ARM64 | 6 771 146 |
| Reutilizaciones del JIT | 6 761 744 |
| Reutilizaciones de IR | 14 894 234 |
| Huella de RIP y registros generales | `d26966d888f54e17` |
| COM1 | Mensaje de nokaslr, cero bytes omitidos |

La huella coincidió con el intérprete de pruebas del host. Además, se
comparó la RAM física en `[0x1000000, 0x1100000)` con el primer MiB de la
salida de una descompresión independiente en WSL. El código de Prisma
produjo esos bytes ejecutando el descompresor x86. Ningún dato de la
salida de referencia se cargó en la máquina. El mismo vmlinuz conserva su
SHA-256. El archivo testigo del perfil ARM64 tampoco cambió.

```text
APK 0.17    0ba7d09a0cb12311782a6007e2c695f45b3602e692b8fc9c52e29b38d61617bc
Informe     c731c9a39fc593e5db381083320ff2d08f147ff5583b39aca1cec94efbe7796f
Primer MiB  696036e519a75bc0a2cdcccbe966a87cde452dfb58e661e908ecd8adc8d9cc7e
```

La huella de 0.16 a 533 079 instrucciones es histórica. Se identificó
una lectura de SPL en lugar de AH durante `MOVZX EDI, AH` en 0x4dc3150.
Después de corregirla, los puntos de control del intérprete son
`418b7ceaf0b6eb69` a 533 079 y `f84fb804f207f3a3` a 1 048 576. En el
ensayo corto la caché pasó de 849 147 a 972 247 reutilizaciones de IR
con las mismas instrucciones antes de corregir AH. El cambio de caché
por sí solo conservó el recorrido. No extrapolar a FPS de escritorio.

### Reproducción de 0.17

Usar el mismo vmlinuz verificado y el procedimiento de 0.16. En WSL,
definir `PRISMA_LAB_VMLINUZ` como se muestra abajo y comprobar que el
registro contenga `HOST IR`. Establecer el presupuesto en 16777216 para
comparar con la tableta. El comando siguiente cubre también el ensayo
largo y comprueba en el paso 16 777 216 el SHA-256 del primer MiB.

```bash
PRISMA_LAB_STEPS=134217728 cargo +stable test --release --locked --offline \
  --manifest-path shell/Cargo.toml -p prisma-system --lib -- --nocapture
```

Para reproducir la referencia del host, usar exclusivamente esta imagen
verificada. Leer dos enteros little-endian de 32 bits en 0x248 y 0x24c
del vmlinuz. Sumar el primero a 0x5000 y tomar la longitud del segundo
menos los cuatro bytes finales. El flujo Zstandard comienza en 0x52cc.
La función ZSTD_decompress de libzstd en WSL dio 64 253 108 bytes.
Calcular SHA-256 de los primeros 1 048 576. Esta comparación parcial
no demuestra que todo el ELF o todas sus reubicaciones sean correctas.

El ensayo largo final en WSL alcanzó 134 217 728 instrucciones,
con huella `e0a7b249518da68a` y el mismo primer MiB. El presupuesto se agotó
en el descompresor. Este conteo pertenece exclusivamente al host.

### Validaciones de 0.17

Los tres informes de kernel y los tres de CPU se repitieron por separado.
Tras cerrar los diagnósticos se observaron 15 795 KiB asignados en el
heap nativo y cero mapeos rwxp del proceso en esa muestra. El asignador
puede mantener páginas libres residentes temporalmente. No es una
prueba de estabilidad prolongada. Las capturas y los informes locales
llevan el prefijo `sys001k-`. Las pruebas de Rust dieron 296 + 5 casos
del decodificador y 63 de sistema, con 359 de biblioteca bajo ASan
y detección de fugas. También pasaron 22 pruebas de integración Python,
1 181 casos del núcleo C++ y Clippy para host y Android ARM64.
Los registros se guardan en `~/prisma-logs/F3-WN-019-20261221/` con
prefijos `sys001k`, `fluidSys001k` y `sys001iFinalK`.

Se conservaron los primeros fallos. `sys001iCDQE` detectó que la
ruta F3 interceptaba REP MOVSQ. `sys001iCache` expuso una expectativa
de posición de caché obsoleta y el error de registro alto.
`sys001iCacheB` detectó el cambio de huella, aislado con
`sys001kAlias`. En `sys001iLongWord` el caso de prueba de IMUL
apuntaba a dos páginas ausentes. Ahora lee desde 0xdffc y solo la
segunda página está ausente. El fallo conserva destino y banderas
y deja 0xe000 en CR2.

## Salida serie del descompresor · APK 0.16-lab

En este corte la tableta tenía instalado `dev.prismaemu.linux` 0.16-lab. En **Kernel
amd64** se entra directamente en el vmlinuz de la ISO, con una vCPU y
96 MiB de RAM. Tres ejecuciones en la SM-X910 devolvieron informes
idénticos y el mismo recorrido que el intérprete de pruebas del host.
La interfaz **CPU x86-64** conserva los tres resultados de control de 0.14.
El perfil ARM64 se mantuvo separado. Su archivo testigo no cambió.

| Medida | Resultado físico |
| --- | --- |
| Instrucciones retiradas | 533 079, de las cuales 236 505 pasaron por el JIT |
| Reutilizaciones | 180 128 de código ARM64 y 395 804 de IR |
| Recorrido de RIP y registros generales | `7b36a12780590212` |
| Primer RIP fuera del intervalo de carga inicial | 0x4da4bc0 |
| Última instrucción completada | 0x4da7790 |
| Instrucción pendiente | CDQE en 0x4da7793, bytes 48 98 |
| Salida COM1 | `KASLR disabled: 'nokaslr' on cmdline.`, cero bytes omitidos |

El texto de COM1 lo emitió el descompresor. Es la confirmación de la
opción `nokaslr` elegida para este ensayo de direcciones reproducibles.
Faltan la descompresión completa, la consola interactiva, reloj e
interrupciones de dispositivos, el initramfs y el disco. Este diagnóstico
no acredita el arranque desde la ISO, el escritorio o Firefox.

```text
APK 0.16    7ca2d153fdf4f48cf8ffd27bbd437420b2487cb756e9bba631328f5f6c863ae8
Informe     57b1663144e322d638c9dd5032078f6c96ce59ce022420b03e1fd2d1f401544a
```

### Reproducción del recorrido

Conservar el medio original. Extraer únicamente `live/vmlinuz` y cotejar las
huellas de la sección 0.15. Usar una copia en el sistema de archivos nativo
de Ubuntu 22.04 WSL2. Para la prueba física, el archivo debe estar bajo
`no_backup/parrot-7.5-amd64.vmlinuz` del paquete de laboratorio.
La verificación se repite dentro de Rust al pulsar el botón. Con el
escritorio cerrado, pulsar **Kernel amd64**, guardar el mensaje, cerrar y
repetir tres veces en total. Comparar el informe completo. Repetir los
controles de **CPU x86-64**. No publicar el kernel ni el APK.

En el host se utilizó la ruta local que sigue. La variable
`PRISMA_LAB_VMLINUZ` debe estar definida para que la prueba opcional
ejecute el caso del kernel real. Verificar la presencia de `HOST IR` en el
registro. La ejecución sin esta variable solo prueba los casos integrados.

```bash
cd ~/prisma
export PRISMA_LAB_VMLINUZ="$HOME/prisma-logs/F3-WN-019-20261221/desktop/parrot-7.5.vmlinuz"
test -s "$PRISMA_LAB_VMLINUZ" || exit 1
cargo +stable test --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system -p prisma-decoder --all-targets -- --nocapture
cargo +stable clippy --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system -p prisma-decoder --all-targets --no-deps -- -D warnings
```

En 0.16 pasaron 355 pruebas de Rust y, en un ciclo separado, 350 de
biblioteca con ASan y comprobación de fugas. También pasaron formato,
Clippy del host y Android ARM64, 22 pruebas del compañero y 1 181 casos
del núcleo con 7 674 verificaciones. Los registros de cada orden y código
de salida están en `~/prisma-logs/F3-WN-019-20261221/`, con prefijos
`sys001i`, `sys001j` y `fluidSys001`. La primera compilación de las
pruebas escalares necesitó importar los símbolos de su módulo padre.
Clippy detectó un cálculo de paridad y literales de test sin separadores.
Se conservaron los fallos y las repeticiones finales terminaron con código
0. Las capturas y trazas físicas están bajo
`Prisma/diagnostics/SM-X910-20261221/desktop` en LocalAppData.
Los informes de kernel de esta revisión son `sys001j-kernel-1.txt` a
`sys001j-kernel-3.txt`.

### Matriz adicional de ejecución

| Instrucciones | Ejecución y control | Prueba |
| --- | --- | --- |
| MOV, LEA, TEST y CMOV con memoria | Decodificador Rust, IR escalar y MMU. Conservar estado en fallo | scalar_tests.rs y regresiones de RIP en decode.rs |
| CALL, RET, RETFQ, PUSH, POP y POPFQ | Acceso a pila invitada, verificación de destino y CS | Cambio de GDT en la entrada real y prueba de selector inválido |
| MOVS y STOS con REP | Copia por elemento con DF. Reintento por #PF | Copia inversa y fallo en el segundo elemento |
| DIV, IDIV, ADC, SBB, IMUL y desplazamientos | Control de desbordamiento y excepciones. #DE sin código | scalar_tests.rs |
| IN y OUT de byte | Verificar privilegios y conservar bits altos, COM1 por sondeo | serial.rs y mensaje de la tableta |

El commit `cb3a16c6` corrigió CMOV relativo a RIP y desplazamientos
incompletos de ModR/M. `8a62ff7f` incorporó la caché de IR, la nueva
cobertura de CPU y el puerto serie.

## Primera entrada al kernel de la ISO · APK 0.15-lab

El 21 de diciembre, la SM-X910 ejecutó parte del descompresor amd64 del
kernel de Parrot 7.5 con Prisma Core. Se ejecutó el punto de entrada del
kernel comprimido, sin firmware ni initramfs. No se alcanzó la consola de
Linux. No hay escritorio amd64 o Firefox del invitado disponibles todavía.

Se verificó de nuevo la huella SHA-256 de la ISO frente al registro del medio
firmado. Se extrajo `live/vmlinuz` sin modificar sus 14 328 320 bytes. La
primera transferencia USB quedó truncada. Se repitió y se verificó el
archivo completo en el directorio privado de la app. La ISO y el kernel
quedan fuera del repositorio. La compilación del APK tampoco los incluye.

| Punto observado | Resultado |
| --- | --- |
| Kernel | 7.2.11+parrot7.1-amd64, protocolo 0x020f |
| Carga | Imagen protegida en el offset 0x5000, entrada 0x5200 del archivo, RIP 0x1000200 |
| Recorrido | 65 536 instrucciones, 26 360 por el JIT ARM64 y 26 151 reutilizaciones de código |
| Primer RIP fuera de la carga inicial | 0x4da4bc0 después de la copia del invitado |
| Última instrucción completada | 0x4dc2b57, límite de diagnóstico en 0x4dc2b5b |
| Huella del recorrido | `f033b3c4e965cd86` tanto en el intérprete de pruebas como en la tableta |

Tres informes de kernel idénticos y tres informes de CPU iguales a 0.14.
El testigo del perfil ARM64 conservó la misma huella. El ejecutor de host
es una referencia interna, no una segunda implementación independiente.

```text
ISO 7.5    37336807e077fa709fb4d8db75ada9dce0316b64e0badb046d21e0e99c369f97
vmlinuz    a3fbe888297f0f4fcb961bd124e41f429b232f7095f17af75f2690532052a606
APK 0.15   7f9bf70719133bae4a8acf658b723df8ed762a75fffa2e298f78898b5f1e89a3
Informe    1ff73507981e792f712205000e1f51cd0fc09110f70e8ace158a6ef90c8c64e0
```

El cambio `2c6800fc` corrige el cálculo de las direcciones RIP de grupo 3
cuando hay prefijos e inmediatos. `fb0ffdec` añade el cargador y la prueba.
El diagnóstico independiente de CPU sigue disponible aunque falte la
imagen del kernel. Ver el [contrato de entrada](../rfc/0024-system-cpu-probe.md).

## Código modificado y reutilización · APK 0.14-lab

Sobre la versión anterior se añadieron una [caché de traducciones](../../shell/prisma-system/src/jit.rs)
por vCPU y una quinta imagen. Al pulsar **CPU x86-64** la tableta
presentó los mismos resultados del arranque protegido y la línea
`JIT · reutilizaciones 2 · cambios 1`. Se comprobó la huella del APK
instalado y los tres informes fueron idénticos. Se conservó la huella del
archivo testigo de Parrot ARM64. El ensayo sigue sin kernel ni disco.

| Operación | Decodificación y ejecución | Control | Evidencia |
| --- | --- | --- | --- |
| LOOP y JMP corto | cpu.rs, interpretados | RCX y banderas, desplazamiento negativo, destino no canónico | scenario_tests.rs y tres ciclos físicos |
| ADD reemplazado por MOV | cpu.rs y jit.rs, IR y JIT ARM64 | Dos aciertos y una sustitución tras escritura por un alias físico | SM-X910, RAM 41 antes de modificar el código y RAX 42 al detenerse |
| Permiso de ejecución | MMU antes de consultar la caché | NX tras la escritura por alias | scenario_tests.rs, host |

```text
APK 0.14    2a98eae1a9a6c8074cb8fe882f717515fb5252ae0cffeca9eae35f981fcdecce
Informe     6da094b1e6ecfb86a8e67024281e9b44cbbf5a7c12ca81e5391961f47a715bca
```

El módulo de ejecución y el de sistema pasaron 274 pruebas de Rust en
conjunto. LeakSanitizer detectó 100 bytes retenidos por la prueba de
truncado de Utsname en el host. La prueba ahora usa una cadena estática de
la misma longitud. Tras el cambio pasaron las 171 pruebas de biblioteca
con ASan y detección de fugas. Los registros locales de esta revisión
tienen prefijos `sys001h` y `fluidSys001h`, incluido el primer fallo.
Ver el [RFC 0024](../rfc/0024-system-cpu-probe.md) para los límites de
reutilización. Esta medición no determina los FPS del escritorio.

## Arranque protegido y paginación · APK 0.13-lab

La versión 0.12 incorporó la MMU en `f8570179` y el despacho compartido en
`8eb8027a`. La versión 0.13 añade entrada de 32 a 64 bits en `275fd8c3`.
Ambas se instalaron conservando el paquete y la huella del archivo testigo.
Tres ciclos por versión dieron informes idénticos dentro de cada serie.
En la tableta se actualizó la aplicación. El escritorio ARM64 sigue aparte.
No se ha cargado ningún kernel ni disco del sistema amd64.

Para repetir, cerrar el escritorio, pulsar **CPU x86-64**, registrar la
salida y cerrar el diálogo. Repetir otras dos veces. Además de los resultados
de 0.11, verificar en 0.13 las tres líneas siguientes.

```text
32 bits → 64 bits · JIT × 6
CPUID · #PF(4) · CR2=0x10000
INVLPG · 0x10000 → 0xc000 · dato=42
```

La primera línea corresponde al código de entrada protegido. Las otras
dos aparecen también en 0.12. La prueba verifica la dirección guardada
por #PF y el dato en la RAM física después de volver al mismo MOV.

### Matriz de la ruta de sistema

| Operación | Decodificación y ejecución | Fallo o control comprobado | Evidencia |
| --- | --- | --- | --- |
| MOV r32,imm32 | Selección en cpu.rs, IR y JIT ARM64 | Detención sin JIT del programa inicial | Tableta, seis MOV del arranque |
| MOV CR0/3/4, RDMSR y WRMSR | control.rs, fast.rs y mmu.rs, interpretados | Faltan PAE o LME, cambio de LME activo, reserva de bits | boot_tests.rs, paging_tests.rs y arranque en tableta |
| LGDT y salto EA ptr16:32 | cpu.rs y events.rs, interpretados | Descriptor de datos, selector nulo o fuera de límite | boot_tests.rs, salto a 0x2000 en tableta |
| CPUID | mmu.rs, interpretado | Hojas desconocidas a cero, anchos 40 y 48 | paging_tests.rs y hoja 0x80000008 en tableta |
| MOV moffs64, INVLPG y retorno | cpu.rs, mmu.rs y events.rs, interpretados | #PF de usuario, CR2, IRETQ, permisos, NX y cruce de página | Tabla reparada por el invitado en la SM-X910. Invalidez de entrada previa probada en host |
| ADD EAX,imm8 | Selección en cpu.rs, IR y JIT ARM64 | Comprobación del dato final en RAM | Tableta, 41 pasa a 42 |
| #GP seguido de #PF, #DF con IST y fallo de #DF | Despacho en cpu.rs, puertas y pilas en events.rs | Entrega serial, pila alternativa y parada de la vCPU | Solo host en paging_tests.rs |

Ampliar las formas de operando y registrar instrucciones aritméticas
con sus banderas. No inferir cobertura de x87, SIMD o atómicos de la
ruta de sistema a partir de las pruebas del traductor de usuario.

### Evidencia de las dos versiones

```text
APK 0.12    7bf656525693b918a86bfcb3b9e47924fe8a5798a662025c50fb5ce2f9392dc8
Informe     0b370d3229fb6fbea748aea69a34a69b3a1cffdcba90550ef7db481ce9ae5e7d
APK 0.13    696145449bdced369cb572c7325b9fc5efc279eb8136047909b65ad7cb141d10
Informe     216a59d4d543ce170bce2110c2eaf65e139dcd50e93189df82dd2437ffa6aae8
```

Registros en `~/prisma-logs/F3-WN-019-20261221/`. El prefijo `sys001f`
corresponde a 0.12, `sys001g` a 0.13 y `fluidSys001` a los APK.
El primer ciclo guardó el fallo de la expectativa antigua sobre MOV CR0.
Se corrigió la prueba para distinguir CR1 desconocido del valor inválido de
CR0. Otras correcciones restablecieron RIP después de WRMSR en la prueba de
NX, aclararon el cálculo del código de error y actualizaron la importación
de una prueba tras extraer cpu.rs. Los registros iniciales se conservaron.

En 0.13 pasaron 33 pruebas de Rust en el host, las mismas 33 con ASan y
detección de fugas, Clippy para el host y Android ARM64, formato, 22 pruebas
de integración del paquete y 1 181 casos del núcleo con 7 674 verificaciones.
Los ensayos de control en el host preparan explícitamente los inmediatos de
MOV donde no se puede ejecutar ARM64. La ejecución JIT se comprobó en el
dispositivo. Las trazas y capturas locales tienen prefijos `sys001f-` y
`sys001g-` en `Prisma/diagnostics/SM-X910-20261221/desktop` bajo LocalAppData.

## Historial del APK 0.11-lab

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

### Límites en 0.11

En 0.11 las direcciones eran lineales, sin paginación. La evolución se documenta en el [RFC 0024](../rfc/0024-system-cpu-probe.md).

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
