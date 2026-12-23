# Diagnóstico de CPU de sistema de Prisma en la SM-X910

23 de diciembre de 2026 · Avance parcial de F3-SYS-002 y F3-SYS-003 ·
[RFC 0024](../rfc/0024-system-cpu-probe.md) ·
[Plan](../PLAN-PRISMA-PARROT-X86.md)

## Checkpoint del 23 de diciembre · Arranque desde la ISO antes de E1

Último código del corte, `bf27943f`. El siguiente trabajo de producto
es [E1 del MVP](../MVP-PARROT-X86.md). Estas pruebas se ejecutaron con
Rust en la SM-X910 fuera del APK. La versión instalada no se modificó.

Con `faf30715`, Linux superó el fallo de efi_set_virtual_address_map
del ensayo previo. El perfil de consola llegó a la inicialización
de la CPU y se detuvo por falta de memoria de modo real. El mapa E820
reservaba los primeros 2 MiB. sys003dy-arm-cli1 terminó con código 1
tras 315 884 934 pasos del kernel. Pasaron 413 pruebas en WSL,
58 de EFI con detección de fugas y 61 en la tableta.

En `bf27943f` el mapa de EFI identifica 123 páginas entre 0x24000
y 0x9efff como datos de arranque recuperables. sys003dz-arm-cli1
registró esa región como RAM, una advertencia temprana de falta de
memoria baja y la posterior liberación de 5256 KiB de servicios EFI.
Linux superó el punto anterior, enumeró el dispositivo de bloques PCI
1af4:1001 en 0000:00:01.0 y usó el reloj TSC. La tabla ACPI sigue
ausente. En el corte se habían registrado 4 294 967 296 pasos del
kernel y 1 753 042 840 del JIT. El ensayo seguía en curso. No se
acreditan todavía la lectura del medio por Linux, el montaje del
sistema Live, la terminal del sistema ni el escritorio.

En WSL, sys003dzFinalTest1 pasó las 414 pruebas de biblioteca y
sys003dzFinalAsan1 las 59 de EFI con detección de fugas. Ambos
terminaron con código 0. También terminaron con código 0 sys003czLint60,
sys003dzArmLint1 y sys003dzFinalFmt1. Se conservan los primeros fallos
en sys003czUnit56, sys003czUnit57 y sys003czLint58. La última batería
aislada en la tableta corresponde a sys003dy-arm-tests1. Las pruebas
de la compilación dz se distinguen de ese perfil.

El comando físico fue `efi_start ./parrot.iso --grub-live` con
PRISMA_LAB_EFI_STATE en un directorio privado nuevo. El SHA-256 del
binario fue `7ed1a9351946317054d38c2ebec9eae28dd15b7890c8813057bb499b11356068`.
La copia de la ISO coincidió con la huella local
`37336807e077fa709fb4d8db75ada9dce0316b64e0badb046d21e0e99c369f97`.
Esto comprueba la transferencia. La verificación de procedencia y firma
se mantiene como condición para admitir el medio en el APK.

## Paso 3.10 · Consola serie desde la ISO y acceso al medio por VirtIO

En `6fca2273`, `--grub-live` abre la línea de órdenes del GRUB original
mediante su teclado EFI. Introduce las rutas de vmlinuz e initrd del
menú y conserva los parámetros de Live. Para observar el arranque,
sustituye quiet y splash por consola serie, earlyprintk, nokaslr,
rootfstype=ramfs y break=bottom. Es un perfil de diagnóstico aparte
de la selección Try / Install comprobada en `65982ab7`. El medio no
se modifica. El programa mantiene la CPU y la RAM del mismo invitado.

Al terminar EFI se duplica el descriptor del archivo ISO abierto.
El dispositivo PCI VirtIO ofrece 15 180 228 sectores de 512 bytes en
solo lectura. En sys003dx-arm-tests1, la prueba de la cola leyó el
descriptor primario ISO9660 después de cerrar el firmware, rechazó una
escritura y comprobó el contenido original. Esto verifica el dispositivo
sin acreditar que Linux haya montado el sistema Live.

En sys003dw-arm-cli1 Linux imprimió por COM1 su versión y los argumentos
de arranque, y se detuvo en el puerto 0x42 tras 33 159 222 pasos del
kernel. La corrección de `b435320d` implementó las lecturas del canal 2
del i8254 en modo cero. En sys003dx-arm-cli1 detectó 99,994 MHz, activó
ttyS0 y llegó a efi_set_virtual_address_map. La tabla de servicios en
esa versión contenía un puntero nulo. Linux registró una excepción al
ejecutar esa dirección y un pánico tras 233 466 720 pasos. Ambos
intentos terminaron con código 1. El registro de la segunda ejecución
tiene SHA-256
`6704c7d363c9ed3fa53a02c10efc43291a3a9f4e7b897832a028eb095858d6da`.

En WSL, sys003dxFinalTest1 pasó 412 pruebas y sys003dxFinalAsan1 pasó
57 de EFI con detección de fugas. En la SM-X910 pasaron las 60 pruebas
de sys003dx-arm-tests1. Los resultados de las pruebas aisladas se
registran por separado de los dos intentos de arranque.

## Paso 3.10 · Entrada al kernel principal desde GRUB en la SM-X910

En `65982ab7`, la opción `--grub-handoff` arrancó desde la ISO original
de Parrot 7.5 amd64 y ejecutó la primera instrucción del kernel
descomprimido. La misma máquina de 1 GiB recorrió BOOTX64.EFI, GRUB,
Try / Install, LoadFile2 y ExitBootServices. Prisma conservó la RAM
y los registros del invitado. No intervino el arranque directo de 3.9.

| Medida | Resultado |
| --- | --- |
| Pasos de la máquina y del JIT ARM64 | 3 324 943 474 y 1 368 652 115 |
| Mapas entregados y clave de salida | 11 y 33 |
| Páginas asignadas y tablas de configuración | 91 777 y 3 |
| Parámetros de Linux en RSI y luego en R15 | 0x3fdb7000 |
| Entrada del ELF y RIP después de MOV R15, RSI | 0x236deec0 y 0x236deec3 |
| Salida del diagnóstico | 0 |

El primer intento `sys003du-arm-cli1` terminó con código 1 al volver al
menú. La implementación inicial de `810f9aa5` rechazaba el tipo 9
que Linux solicita en la llamada de AllocatePool de RVA 0xd98e2d.
Con páginas ACPI recuperables, Linux pudo completar la salida de EFI.
El observador verifica los 16 primeros bytes de la entrada, los parámetros
EFI de 64 bits, el recuento E820, el puntero de argumentos, la posición
y el tamaño del initrd. También comprueba el efecto de la instrucción.
La dirección elegida por Linux puede cambiar entre ejecuciones.

En `~/prisma-logs/F3-WN-019-20261221`, sys003dvFinalTest2 pasó las
409 pruebas de biblioteca y sys003dvFinalAsan2 las 54 de EFI con
detección de fugas. sys003czLint53, sys003dvArmLint2 y sys003dvFinalFmt2
terminaron con código 0. En la tableta pasaron 57 pruebas en 51,28 s.
Se conservaron los archivos de salida y los códigos de retorno en
`%LOCALAPPDATA%\Prisma\diagnostics\SM-X910-20261221\desktop`.

| Archivo o compilación | SHA-256 |
| --- | --- |
| sys003dvArmCli2 | `309fd98090e4cb296e1be689c91f7c1b59dd1ff3fe62fea859856bd628f9fd96` |
| sys003dv-arm-cli2.log | `9e55275c2ba5d962dbc29d9f905d8701ecd24f6e2f6916e6c8ce14e2542a9444` |
| sys003dv-arm-tests2.log | `bcf698eeb99ac23f267f8fd852d45cbce2aa7c1f6dfbc46ac6ea38181b0a1a31` |

Para reproducir, usar la receta de la sección siguiente con
`--grub-handoff` y un directorio de variables nuevo. Este diagnóstico
termina antes de montar la raíz Live y se ejecuta fuera del APK.

## Paso 3.10 · Linux recibe el initrd completo de la ISO en la SM-X910

En `3e07edaa`, la opción `--grub-initrd` inicia una máquina de 1 GiB.
Prisma ejecutó BOOTX64.EFI, GRUB, la opción Try / Install y la entrada
EFI del kernel amd64 en el mismo invitado. Linux encontró la ruta del
initrd y llamó dos veces a LoadFile2. La segunda llamada a GRUB devolvió
EFI_SUCCESS. El diagnóstico terminó en la primera instrucción de Linux
tras ese retorno, 0x3cf88f75. La prueba independiente de arranque directo
del paso 3.9 no interviene en la cadena.

| Medida en la SM-X910 | Resultado |
| --- | --- |
| Pasos de la máquina | 3 324 940 880 |
| Pasos del JIT ARM64 | 1 368 651 197 |
| Pasos en la entrada EFI del kernel | 986 802 390 |
| Lecturas de la ISO | 447 |
| Bytes entregados por la unidad óptica | 255 950 848 |
| Sectores distintos de vmlinuz | 6997 |
| Sectores distintos del initrd | 116 460 |
| vmlinuz verificado en RAM | 0x3d008000 |
| Entrada EFI del kernel | 0x3cf8e07f |
| initrd verificado en RAM | 0x2de7c000 |
| Tamaño devuelto por LoadFile2 | 238 509 386 bytes |
| Fallos de reserva de páginas | 0 |
| Salida del diagnóstico | 0 |

El SHA-256 del bloque recibido por Linux coincide con el del initrd
original, `afd3add7e806b7828bcc9ba228e59eac377560fdca6a2e0f7330c835d4fc9eac`.
La prueba exige también que la imagen del kernel concuerde con su
SHA-256, que la sección de código sea idéntica y que se hayan leído
todos los sectores de ambos archivos. Los registros están en
`%LOCALAPPDATA%\Prisma\diagnostics\SM-X910-20261221\desktop`.

- SHA-256 de sys003dtArmCli1
  `3c3a0cfac2a20c7cd67b6e838a984c7a0cd85c6834cc4d0c5e1c2e30cd4099b8`.
- SHA-256 de sys003dt-arm-cli1.log
  `00cead72fc5517bac9c54b05f7aa6e4366fd5057abdeca470ceb5aa406e9ebfb`.
- SHA-256 de sys003dtArmBuild1
  `008a70c3e556d77cf8f5ee74de292846222abb75f9d2a609653f4a39f7a0bad8`.
- SHA-256 de sys003dt-arm-tests1.log
  `00a71aea3ee35ccd9b3f87825fbd8a1f82fab93298a00e5660b20b8444f38127`.

sys003dt-arm-tests1 pasó 54 pruebas en 52,16 s con salida 0.
En WSL, sys003czLint50, sys003dtArmLint1 y sys003dtFinalFmt1 terminaron
con código 0. sys003dtFinalTest1 pasó las 406 pruebas de biblioteca y
sys003dtFinalAsan1 las 51 de EFI con detección de fugas. Se conservan
registros y archivos .exit en `~/prisma-logs/F3-WN-019-20261221`.

Para reproducir, comprobar la ISO y definir PRISMA_LAB_ISO. En WSL
usar la copia nativa del repositorio y la protección local de recursos.

```bash
export PRISMA_LAB_EFI_STATE="$(mktemp -d)"
export CARGO_INCREMENTAL=0
cargo +stable run --release --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system --example efi_start -- "$PRISMA_LAB_ISO" --grub-initrd
```

Este corte anterior dejó por verificar la salida de EFI, ya documentada
en la sección previa. El paso 3.10 sigue abierto. Mantener la ISO
accesible mediante un dispositivo de bloques que Linux pueda reconocer
y comprobar que el proceso inicial monta el sistema Live. Exigir una
prueba de la terminal en esta misma máquina. El diagnóstico se ejecutó
fuera del APK y no instala el sistema ni inicia el escritorio.
Se retiraron los ejecutables de prueba, las variables de laboratorio y
la copia temporal de la ISO de la tableta.

## Paso 3.10 · Diagnóstico de la reserva de memoria del initrd

Con `14f5781a`, sys003ds-arm-cli1 registró el resultado de la primera
llamada a LoadFile2 antes del retorno al menú. GRUB devolvió
EFI_BUFFER_TOO_SMALL y 238 509 386 bytes. Es la consulta inicial de
tamaño del kernel. La petición de 58 230 páginas contiguas devolvió
EFI_NOT_FOUND en la máquina de 512 MiB. Linux no llegó a la segunda
llamada. La salida del diagnóstico fue 1.

- SHA-256 de sys003dsArmCli1
  `a5dba71d90095793a801c0ce539ee860a37bf6f18bad86505fc1ef19025c5a62`.
- SHA-256 de sys003ds-arm-cli1.log
  `bb13b930398cba9d983830126f688cae8216710af61e6d3d1aa1db43725a270f`.
- SHA-256 de sys003dsArmBuild1
  `d85e98957f340c37e428ce38183369f7f6ed7835731a1f60c3488b1ed25f12f9`.
- SHA-256 de sys003ds-arm-tests1.log
  `e1020f7d518bbe5d2139cf6261ad5684c077327bf208470a608ac49ca6ee3a74`.

sys003ds-arm-tests1 pasó 53 pruebas en 51,78 s con salida 0.
En WSL, sys003czLint49, sys003dsArmLint1 y sys003dsFinalFmt1 terminaron
con código 0. sys003dsFinalTest1 pasó las 405 pruebas de biblioteca y
sys003dsFinalAsan1 las 50 de EFI con detección de fugas.

## Paso 3.10 · Consulta de interfaces gráficas desde Linux EFI

En `70cf5aaf`, LocateHandleBuffer comparte la consulta de protocolos de
LocateHandle. Devuelve la lista en memoria del pool que puede liberar
el invitado. Se verificó una consulta sin resultados, la recuperación
de un identificador válido y el borrado al liberar la lista. El perfil
de prueba de Prisma sigue sin GOP.

sys003dr-arm-cli1 confirmó una llamada a LoadFile2 y dos búsquedas más
de identificadores. El kernel volvió a GRUB y el invitado quedó esperando
en el menú. El diagnóstico alcanzó el límite de 4 000 000 000 pasos
con salida 1. Las lecturas seguían en 256 sectores del initrd.

- SHA-256 de sys003drArmCli1
  `b7d4f4192d368a1721e94c1f9d8d7d5d64f9165e4f0fce65a06e6e8f2a35bf18`.
- SHA-256 de sys003dr-arm-cli1.log
  `40e67ad49a3d2b055e7b5f623ec1ff460ce2a2ef03e0643a24c86c6ee110ac56`.
- SHA-256 de sys003drArmBuild1
  `dab35fc73cf9f369fb54ff79245e1b84e47c7b20c9ed9a007f88da412fe68549`.
- SHA-256 de sys003dr-arm-tests1.log
  `ba76bb1e9eb550efb5091669720e748362142e475585ea30c3f5a27d497a88ef`.

sys003dr-arm-tests1 pasó las 53 pruebas en 51,45 s con salida 0.
En WSL, sys003czLint48, sys003drArmLint1 y sys003drFinalFmt1 terminaron
con código 0. sys003drFinalTest1 pasó las 405 pruebas de biblioteca y
sys003drFinalAsan1 las 50 de EFI con detección de fugas.

## Paso 3.10 · Linux encuentra el initrd e invoca LoadFile2

En `f70128a6`, LocateDevicePath reconoce la ruta de proveedor del
initrd registrada por GRUB cuando se solicita LoadFile2. El kernel
recibe el identificador del dispositivo y la dirección del nodo final.
Se comprueban ambos destinos antes de modificar la RAM invitada.

La ejecución sys003dq-arm-cli1 confirmó `initrd_located: true` y
`initrd_calls: 1`. El kernel entró en la función de GRUB una vez.
Todavía se contaban los mismos 256 sectores del initrd. La consulta
siguiente fue para localizar dispositivos gráficos mediante
LocateHandleBuffer. El puntero de la tabla en 0x138 estaba a cero.
La ejecución terminó con código 1 y retorno a 0x1cf8a4f0 tras
986 805 390 pasos en el código de entrada del kernel.

- SHA-256 de sys003dqArmCli1
  `b95abb4a512d97fefbf69ff406a13bd67a03495c11c9da2217e9436a43e2b0b9`.
- SHA-256 de sys003dq-arm-cli1.log
  `ec806e4fed583e3ee06a0c6848373e3fddf1d0ebbedec1f2986e8ef9be7f98ae`.
- SHA-256 de sys003dqArmBuild1
  `600d9ef7a3658974f14c98b1869275cf60560f02e4c9f9f488a81c6960a1abdc`.
- SHA-256 de sys003dq-arm-tests1.log
  `a5a2f6628200ef74e08b4e1c7fd18215e1f36f794446031c017c94da1a6edc07`.

sys003dq-arm-tests1 pasó las 52 pruebas en 50,98 s con salida 0.
En WSL, sys003czLint47, sys003dqArmLint1 y sys003dqFinalFmt1 terminaron
con código 0. sys003dqFinalTest1 pasó las 404 pruebas de biblioteca y
sys003dqFinalAsan1 las 49 de EFI con detección de fugas.

## Paso 3.10 · Linux busca la ruta EFI del initrd

En `3bbe0888` la CPU Rust ejecuta REPE CMPSB. Se comprobó la resta en
el orden origen menos destino, el cambio de sentido, el contador cero,
los indicadores y la reanudación exacta después de un fallo de página.
La primera ejecución de `--grub-initrd` con esta instrucción en la SM-X910,
sys003dp-arm-cli1, llegó a 986 802 301 pasos en la entrada EFI de Linux
y 1 877 775 704 en total. El kernel llamó al desplazamiento 0xb8 de la
tabla de servicios de arranque y encontró una dirección nula.
La dirección de retorno 0x1cf88e05 coincide con RVA 0xd96e05 en el
kernel original. El diagnóstico terminó con salida 1.

- SHA-256 de sys003dpArmCli1
  `b33d9a28e6ee8172907da8d32cbd9df6d9de570bb02a7d9c002e546552d281a2`.
- SHA-256 de sys003dp-arm-cli1.log
  `aa85681070e9fd69d9080004c87ca5c4c11658b51a595746e61d74564dbdd6dc`.
- SHA-256 de sys003dpArmBuild1
  `83aac91ce827de42a010667b36fa7be284a4225888ab42b2df39a843a741e5a3`.
- SHA-256 de sys003dp-arm-tests1.log
  `0864ccb75e6e6afca1219974094c11b5df424cbdfceae02f515090495627e0a0`.

sys003dp-arm-tests1 pasó 52 pruebas en 50,54 s con salida 0. En WSL,
sys003czLint46, sys003dpArmLint1 y sys003dpFinalFmt1 terminaron con
código 0. sys003dpFinalTest1 pasó las 404 pruebas de la biblioteca y
sys003dpFinalAsan1 las 49 de EFI con detección de fugas.

## Paso 3.10 · Primera llamada EFI del kernel ejecutada en la tableta

GRUB transfirió el control a 0x1cf8e07f en el invitado de la SM-X910.
El [control de entrada](../../shell/prisma-system/src/media/shim/stub.rs)
comprueba la sección .text completa, el retorno a un módulo de GRUB y
los argumentos de entrada. El SHA-256 de .text en la imagen de esta ISO es
`88f3efe48c269a83294cc431b165968d0d2fb730142967b57fcf9268424eedea`.
El PE del kernel carece de reubicaciones de base. Se cotejan los bytes
con los de la imagen original que sigue en la RAM invitada.

sys003do-arm-cli1 ejecutó `--grub-stub` y terminó con código 0 en
890 973 396 pasos con 455 965 286 pasos del JIT. En la séptima instrucción
del kernel se ejecutó la llamada desde RVA 0xd9c08a a 0xd9ac62.
Se verificaron RDI, RSI, RDX y el retorno guardado en la pila. Se conserva
el mismo invitado desde BOOTX64.EFI. El arranque directo del paso 3.9
permanece como prueba independiente.

La continuación sys003do-arm-cli2 con `--grub-initrd` terminó con salida 1
tras 18 537 pasos dentro del código EFI de Linux. El punto de parada fue
0x1cf80686, RVA 0xd8e686, bytes F3 A6 de REPE CMPSB.

- SHA-256 de sys003doArmCli1
  `ecb92082c1c231aeb12b265b042a7c0208e7a4ac548e23d9018ee4754c273848`.
- SHA-256 de sys003do-arm-cli1.log
  `8c55a965d1907dcd41701ea755731b89cdc1406c204f3fb57297c106611e4cf9`.
- SHA-256 de sys003do-arm-cli2.log
  `c768e0a30d2166b45c49a1ec86b383f959ff3512bcf33f08322ceb1959deb501`.
- SHA-256 de sys003doArmBuild1
  `7f0a8fa48e4c0d16e8813e161b589789b8d0d4acef966ebbb0b8305a3996bd08`.
- SHA-256 de sys003do-arm-tests1.log
  `df64a0636142131b9fdee82ce2fa6482bc0c136484f88fd7d790454c723d270e`.

sys003do-arm-tests1 pasó las 50 pruebas en 50,14 s con salida 0.
En WSL, sys003czLint45, sys003doArmLint1 y sys003doFinalFmt1 terminaron
con código 0. sys003doFinalTest1 pasó las 402 pruebas de la biblioteca y
sys003doFinalAsan1 pasó las 47 de EFI con detección de fugas.

## Paso 3.10 · Kernel íntegro en RAM y registro de LoadFile2

La prueba sys003dm-arm-cli1 terminó con código 1. GRUB mostró
`error: failed to install protocols.` y pidió una tecla.
Prisma rechazaba cualquier ruta EFI registrada por el invitado.
Se conservó el primer registro, junto a las 48 pruebas de
sys003dm-arm-tests1 que sí pasaron. En WSL, sys003dmFinalTest1 y
sys003dmFinalAsan1 dieron 400 y 45 resultados correctos.

El módulo linux de esta ISO publica el nodo de proveedor de medios
de Linux para initrd junto con EFI_LOAD_FILE2_PROTOCOL. En `fbcd0e35`
se acepta esa ruta completa, incluido el nodo final. Se rechazan
rutas desconocidas, duplicados y punteros nulos antes de publicar el
conjunto de protocolos. El diagnóstico comprueba que la dirección de
la función pertenece a código enlazado de los módulos del invitado.

Con `--grub-loader`, sys003dn-arm-cli1 terminó con código 0. La SM-X910
ejecutó 791 978 001 pasos, incluidos 419 878 397 en el JIT ARM64.
La imagen vmlinuz de 14 328 320 bytes en 0x1d008000 dio el SHA-256
`a3fbe888297f0f4fcb961bd124e41f429b232f7095f17af75f2690532052a606`.
Coincidió con el archivo original de la ISO. El registro pasó de dos
a cuatro protocolos dinámicos. La función de carga de initrd estaba
en 0x1fbda4b0. Registrar la función aún no acredita que Linux la invoque.

En la continuación `--grub-initrd`, sys003dn-arm-cli2 terminó con código
1 en la dirección 0x1cf8e07f. Coincide con la base 0x1c1f2000 más el
punto de entrada EFI del kernel, RVA 0xd9c07f. Faltaba admitir el
código que acababa de cargar GRUB.

- SHA-256 de sys003dnArmCli1
  `31f840f722f96c34f877c2c1ccfdd3498eb3bcd8550856c29315278b539c3fec`.
- SHA-256 de sys003dn-arm-cli1.log
  `8584b7e5c82c3b361909bd5480683c04f2e62fdd8f2c296c208c94d4b853cd45`.
- SHA-256 de sys003dn-arm-cli2.log
  `4ab0a70c5ba505b9909aba68289b5b707292eb82865704d15b22ff8007db3a0b`.
- SHA-256 de sys003dnArmBuild1
  `62a92949c253716653015bd6973df6a7aa0dbefa5d8ee0816c13330003f247de`.
- SHA-256 de sys003dn-arm-tests1.log
  `5d75cc85da84d41b174f5c3643454f8364d6e3b3dfe9cd597589470aa0c61353`.

sys003dn-arm-tests1 pasó 49 pruebas en 49,10 s con código 0.
En WSL, sys003czLint44, sys003dnArmLint1 y sys003dnFinalFmt1 terminaron
con código 0. sys003dnFinalTest1 pasó 401 pruebas de la biblioteca y
sys003dnFinalAsan1 pasó las 46 de EFI con detección de fugas.

## Paso 3.10 · Lectura del kernel elegido por el menú de Parrot

En `7537615e`, la opción `--grub-kernel` pulsa Enter por EFI solo si
aparecen la opción seleccionada `*Try / Install` y el submenú Advanced Modes
tras la lectura de grub.cfg. Se detiene en la última lectura necesaria
para cubrir el archivo vmlinuz de la ISO. La máquina usa 512 MiB de RAM
invitada para la ruta Live. Las pruebas anteriores conservan 64 MiB.

Se cuentan los sectores distintos de dos intervalos de la ISO original.
El de vmlinuz empieza en 3 769 931 y tiene 14 328 320 bytes. El de initrd
empieza en 3 653 317 y tiene 238 509 386 bytes. Las lecturas repetidas
o solapadas se cuentan una vez, incluido el último sector parcial.
El diagnóstico rechaza lecturas del kernel previas a la selección.

La SM-X910 completó la prueba sys003dl-arm-cli1 con código 0 en
781 554 235 pasos, de los que 416 348 132 pasaron por el JIT ARM64.
Se cubrieron los 6997 sectores del kernel. La unidad respondió a 75
lecturas de 16 875 520 bytes en total. Los 256 sectores
del initrd observados aquí pueden proceder de la caché de lectura
anticipada. La prueba no acredita el salto a Linux.

- SHA-256 de sys003dlArmCli1
  `d46ca4947943d32f2990ca150df71673e18f7e83f796b4a1e6843e3125d7ca60`.
- SHA-256 de sys003dl-arm-cli1.log
  `c3e10114e731140515a416b49bf453eafba757f6752d9b1bf81f7c7b5ac74242`.
- SHA-256 de sys003dlArmBuild1
  `774926038f50f0d7019d53759d38dc4df6c9fff60791b1769eb0c2171f7d92dc`.
- SHA-256 de sys003dl-arm-tests1.log
  `9ea62bfc7a6f8d424431979a13ccf36f39d4f0257f36ab26b3d30a02d2340fff`.

sys003dl-arm-tests1 pasó las 47 pruebas en 48,71 s con código 0.
En WSL, sys003czLint42, sys003dlArmLint1 y sys003dlFinalFmt1 terminaron
con código 0. sys003dlFinalTest1 pasó las 399 pruebas de la biblioteca y
sys003dlFinalAsan1 las 44 de EFI con detección de fugas.

## Paso 3.10 · Menú original de la ISO en la consola EFI de la SM-X910

Con `faf00555`, el canal 2 del temporizador reproduce el modo 3 que
programa el módulo play. Se verificaron los divisores pares e impares,
el cambio de frecuencia al terminar el semiciclo, el reinicio por la
entrada de habilitación y el regreso al modo 0. La señal es virtual.
No se reproduce audio en Android.

El diagnóstico ARM64 sys003dk-arm-cli1 ejecutó BOOTX64.EFI y GRUB
de la ISO completa en una sola máquina de Prisma. Se detuvo al pedir
una tecla con el menú en la consola EFI de 80 por 25. La captura
sys003dk-arm-menu.txt proviene del campo console_output del registro.
Se conserva el texto del invitado. El APK 0.80 sigue sin esta interfaz
y el diagnóstico no ofrece salida gráfica EFI.

```text
GNU GRUB  version 2.14-2parrot3
*Try / Install
 Advanced Modes
 Failsafe Modes
 Power Off
```

| Medida en la SM-X910 | Resultado |
| --- | --- |
| Pasos desde BOOTX64.EFI | 687 856 706 |
| Pasos del JIT ARM64 | 384 968 997 |
| Pasos en el código de GRUB | 197 661 368 |
| Pasos en los módulos | 27 185 008 |
| Operaciones sobre la ISO | 51 |
| Bytes de la ISO leídos por EFI Block I/O | 2 523 136 |
| Sectores de grub.cfg | 2811 y 2812 |
| Salida del diagnóstico | 0 |

- SHA-256 de sys003dkArmCli1
  `cd33ce8e70a9b73684c3bd0c91ba28772640c54e4f58659c4438807ca700d150`.
- SHA-256 de sys003dk-arm-cli1.log
  `055b75a25a03eb62e9518d44959bea40db509280b1650f0fbfc6b1ba3719842a`.
- SHA-256 de sys003dkArmBuild1
  `dc054dceb4d9bc53ee094aa7990fc031e59bd0a289d3cfbccafa68b2e880493b`.
- SHA-256 de sys003dk-arm-tests1.log
  `bd9021a982d18a68e0bb9c68e16d0764910c1e49707bb4e46c4f22e0fddbf2fb`.

sys003dk-arm-tests1 registró 46 pruebas correctas en 48,01 s y salida 0.
En WSL, sys003czLint41, sys003dkArmLint1 y sys003dkFinalFmt1 terminaron
con código 0. sys003dkFinalTest1 pasó 398 pruebas de biblioteca y
sys003dkFinalAsan1 pasó las 43 pruebas EFI con detección de fugas.

Para reproducir en WSL con PRISMA_LAB_ISO apuntando al archivo verificado,
utilizar una carpeta privada para las variables EFI.

```bash
export PRISMA_LAB_EFI_STATE="$(mktemp -d)"
export CARGO_INCREMENTAL=0
cargo +stable run --release --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system --example efi_start -- "$PRISMA_LAB_ISO" --grub-iso
```

## Paso 3.10 · GRUB accede a la ISO completa desde la SM-X910

En `d3842e61` el [lector de bloques EFI](../../shell/prisma-system/src/media/shim/firmware/services/optical.rs)
mantiene abierto el archivo original y ofrece dos rutas al invitado.
La unidad óptica tiene bloques de 2048 bytes. La partición de arranque
tiene sectores de 512 bytes. Solo se permite leer, con un máximo de
1 MiB por solicitud. La prueba comprueba el último sector de la ISO,
la partición y los bytes del archivo de configuración, el rechazo de
escrituras, la falta de página sin cambios parciales y el cierre del archivo.

Se transfirieron los 7 772 276 736 bytes de Parrot-security-7.5_amd64.iso
al almacenamiento temporal de la SM-X910. El SHA-256 calculado en el
equipo y de nuevo en Android fue
`37336807e077fa709fb4d8db75ada9dce0316b64e0badb046d21e0e99c369f97`.
La igualdad de las copias no certifica la firma de la distribución.
Los registros de transferencia son sys003dj-media1.log y .sha256.

La primera prueba completa sys003dj-arm-cli1.log terminó con código 1.
GRUB leyó 2 523 136 bytes en 51 operaciones, incluidos los sectores
2811 y 2812 de /boot/grub/grub.cfg. La consola indicó
`error: no suitable video mode found.` y después el módulo play
se detuvo en 0x3a0e0a5 al enviar 0xb6 al puerto 0x43. La secuencia
de la ISO usa el canal 2 del i8254 para dos tonos de 440 Hz.

- SHA-256 del ejecutable de sys003djArmCli1
  `9001a16aa79f9c12a4145a25da3df6e90a1a0c08136ac5c30d20c7e2569b9927`.
- SHA-256 de sys003dj-arm-cli1.log
  `fc86ca4a92e222be18b71b0b4ad5d2cb388f8833cc45d5a67fae2a9492bb7011`.

sys003czUnit40 pasó 42 pruebas en WSL. sys003czLint40, sys003djArmLint1
y sys003djArmBuild1 terminaron con código 0. El binario de pruebas pasó
45 comprobaciones en la tableta en 48,52 s. Esta vez PRISMA_LAB_ISO
señalaba al archivo completo. El fallo de play se obtuvo en una prueba
independiente del ejemplo de arranque.

- SHA-256 del binario de pruebas sys003djArmBuild1
  `2145cc22e86b57d813dde3245c7816623ecfc4234c0cdf3e97318fc7b14e2ed7`.
- SHA-256 de sys003dj-arm-tests1.log
  `f91fe13f2baad645c76f25fcde6158414dc3ef5ae46fd71b3c4ab1cd4e336d94`.

## Paso 3.10 · La consola de GRUB respondió en la SM-X910

La prueba de diagnóstico en Rust envía una orden fija al detectar el primer
indicador de GRUB. El cargador obtiene cada tecla en formato EFI_INPUT_KEY
y escribe la respuesta por la consola EFI de la misma máquina. La ejecución
se detiene cuando GRUB vuelve a pedir una tecla.

```text
GNU GRUB  version 2.14-2parrot3
grub> echo $grub_cpu $grub_platform
x86_64 efi
grub>
```

Con la partición de arranque verificada, el JIT ARM64 de Prisma ejecutó
321 114 159 de los 509 011 984 pasos. GRUB procesó los 100 objetos y
ejecutó 3 669 124 pasos de módulos. El indicador identifica el cargador
EFI de x86-64. El intérprete de órdenes que responde aquí pertenece a
GRUB. El arranque de Linux por la ISO se evalúa aparte.

La primera ejecución de sys003di-arm-efi1 dio 101 en la tableta y
sys003czTrace37 dio 1 en WSL. Ambas recibieron la respuesta esperada.
La comprobación de Prisma exigía que el puntero a los módulos permaneciera
activo al llegar a la consola. El código de GRUB en RVA 0x941d pone ese
puntero a cero. Se comprueba el valor inicial en 0x9007 y su limpieza
antes de aceptar la respuesta.

En Windows, `%LOCALAPPDATA%\Prisma\diagnostics\SM-X910-20261221\desktop`
contiene sys003di-arm-efi2.log y el código 0 en el archivo .exit.
La segunda ejecución registró 43 pruebas correctas en 52,54 s. La prueba
de catálogo completo requiere la ISO y se ejecutó en WSL. Se confirmó
que el directorio temporal de la prueba de teclado se eliminó.

- SHA-256 del binario de sys003diArmBuild2
  `5d2f050cadfba0fffdf782764d4b304e9d654aa306b33bcb023d437bb7f169ae`.
- SHA-256 de sys003di-arm-efi2.log
  `8b3df057adc5b2e9e8213b6fb9889e356799c24fffff81c0971ed3e5664c2b3f`.

Los registros de WSL se encuentran en `~/prisma-logs/F3-WN-019-20261221`.
sys003czTrace39, sys003czLint38, sys003diArmLint2 y sys003diFinalFmt2
terminaron con código 0. sys003diFinalTest2 pasó las 395 pruebas de la
biblioteca y sys003diFinalAsan2 las 40 de EFI con detección de fugas.
Para reproducir, usar el comando de la sección de módulos con la opción
`--grub-console` y un directorio privado para las variables EFI.

## Paso 3.10 · GRUB termina el bucle de los 100 módulos en la tableta

El diagnóstico de `90e8eb91` llegó al final del bucle de objetos
integrados en 0x3dc2007. El cargador de Parrot 7.5 y el propio GRUB
ejecutaron el trabajo en la CPU x86-64 de Prisma. El binario de la
SM-X910 usó la partición EFI de la ISO y un estado privado nuevo.
Continuar hasta el menú requiere que GRUB encuentre la unidad de arranque.

| Medida en la SM-X910 | Resultado |
| --- | --- |
| Objetos enlazados | 100 |
| Pasos dentro del código de módulos | 8544 |
| Pasos en el código principal de GRUB | 19 706 658 |
| Pasos totales desde BOOTX64.EFI | 482 375 104 |
| Pasos traducidos por el JIT ARM64 | 311 303 352 |

El programa de pruebas registró 42 resultados correctos y terminó en
46,29 s con código 0. La prueba del catálogo completo solo se activa en
WSL con la ISO. Se comprobaron la partición y el binario en la tableta
y se retiró el directorio de diagnóstico. Se mantuvo el APK 0.80.

- SHA-256 del binario sys003dhArmBuild1
  `b898cddb8a9ba961fe9217102dddba7d959198a2b9d739bdf434678fd1b666e8`.
- SHA-256 de sys003dh-arm-efi1.log
  `5a6a5e910a53ed876ef8374096a579549736842c33bb7c2b31fef3a91ae9cacf`.

Para reproducir con la ISO original en WSL, definir PRISMA_LAB_ISO.
La opción `--grub-modules` verifica el mapa, la reserva inicial, la
calibración del reloj y el final del recorrido del catálogo. El orden de
las pruebas históricas que siguen refleja los puntos anteriores de avance.

```bash
export PRISMA_LAB_EFI_STATE="$(mktemp -d)"
export CARGO_INCREMENTAL=0
cargo +stable run --release --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system --example efi_start -- "$PRISMA_LAB_ISO" --grub-modules
```

En WSL, sys003dhFinalTest1 completó 394 pruebas y sys003dhFinalAsan1
completó 39 con detección de fugas. Ambas salidas fueron 0.

## Paso 3.10 · Ejecución de los módulos integrados de GRUB

El [índice ELF de Prisma](../../shell/prisma-system/src/media/shim/modules.rs)
lee las 100 entradas de la imagen de Parrot y compara el código reubicado
antes de admitir cada módulo. La prueba del catálogo examina 98 objetos con
código y dos sin código, y cuenta 14 967 reubicaciones de instrucciones.
El registro de módulos cuenta objetos enlazados. No todos poseen una
rutina de inicio. Los pasos en código de módulos se cuentan por separado.

Se conservaron las primeras ejecuciones en el directorio habitual del
laboratorio. sys003czUnit22 detectó que all_video carece de tabla de
símbolos. Es un objeto de dependencias sin código. sys003czLint23
detectó una importación sobrante. Ambas comprobaciones pasaron en el
ciclo 24. En Android, sys003df-arm-efi1 terminó con código 101 porque
el primer objeto alcanzó la dirección de retorno sin ejecutar un
inicializador. El punto de control ahora exige que se hayan procesado
40 objetos y ejecutado instrucciones en los módulos.

sys003czTrace32 en WSL llegó al objeto 40, font, y completó 4762 pasos
en código de módulos. Se detuvo con salida 1 en 0x3c67ec2, instrucción
66 A3 con dirección absoluta de 64 bits y operando de 16. La CPU Rust
en `18515ddd` ya admite esas lecturas y escrituras y comprueba
conservación de los bits altos, cruce de página y bytes vecinos.

En `aacffa47` la SM-X910 llegó al final de la iteración de font en
0x3dc1ff7. El invitado ejecutó 472 596 044 pasos desde BOOTX64.EFI.
Hubo 307 692 079 pasos de JIT ARM64, 9 931 638 en el código principal
de GRUB y 4792 dentro de módulos. El contador de objetos alcanzó 40.
La prueba de release `verified_lab_image_efi_grub_finds_modules_and_reads_memory_map`
ahora exige ese punto además de la calibración y los controles de memoria.

En Windows, `%LOCALAPPDATA%\Prisma\diagnostics\SM-X910-20261221\desktop`
contiene sys003dg-arm-efi1.log. Se registraron 41 pruebas correctas en
45,98 s y salida 0. El programa de diagnóstico recibió la partición EFI
verificada, comprobó sus bytes y se retiró del dispositivo. La prueba
del catálogo completo queda condicionada a la ISO en WSL.

- SHA-256 del binario de sys003dgArmBuild1
  `37fa49be394c84bd2f2a41ca00b86848017538e2b0fb3a360a6c5fac5cb00e72`.
- SHA-256 de sys003dg-arm-efi1.log
  `e856ee797b5a813812c3e0bbf5f286fcf528704d3b8c9eec9034204ea021460b`.

Los registros de WSL se conservan en `~/prisma-logs/F3-WN-019-20261221`.
sys003czLint25, sys003dgArmLint1 y sys003dgFinalFmt1 terminaron con código 0.
sys003dgFinalTest1 validó todos los destinos de prisma-system, con 393
pruebas de biblioteca correctas.
sys003dgFinalAsan1 pasó las 38 pruebas EFI con AddressSanitizer y detección
de fugas. Ambos códigos de salida fueron 0.

Con estado previo, sys003czTrace33 alcanzó el módulo 85, serial. Se
detuvo con código 1 en el puerto 0x2ff. `577e2a4a` implementó la
consulta del registro de prueba de las tres UART ausentes, que leen
0xff sin retener escrituras ni modificar COM1. Se conservaron los
controles de anchura, privilegios y puertos vecinos.

## Paso 3.10 · GRUB inicializa su reloj en la SM-X910

En `b8a7816a`, el GRUB x86 de Parrot 7.5 ejecutó su calibración de TSC
con el [temporizador de Prisma](../../shell/prisma-system/src/pit.rs).
El diagnóstico Android se detuvo en 0x3dc1eb9, al volver de la inicialización
de la plataforma. Se comprobaron las variables escritas por el código
invitado, la sección de módulos, el resultado del mapa EFI, la reserva
de memoria y el multiplicador calculado para el reloj.

| Medida en la SM-X910 | Resultado |
| --- | --- |
| Pasos de la CPU desde BOOTX64.EFI | 468 155 638 |
| Pasos traducidos por JIT ARM64 | 305 972 898 |
| Pasos dentro del código de GRUB | 5 496 255 |
| Área inicial de GRUB | 8192 páginas de 4096 bytes |
| Escala de milisegundos por ciclo en Q32 | 43 008 |

El binario de pruebas usa la partición EFI completa de 4 325 376 bytes.
La prueba `verified_lab_image_efi_grub_finds_modules_and_reads_memory_map`
ahora continúa hasta la calibración. La prueba del catálogo de la ISO se
ejecuta en WSL, pues requiere el medio completo. El registro de la tableta
`sys003de-arm-efi1.log` incluye 39 resultados correctos en 44,84 s, con
salida 0. Se cotejaron los archivos en el dispositivo y se comprobó la
eliminación del directorio temporal. El APK 0.80 sigue sin cambios.

- SHA-256 del binario sys003de-system-tests
  `95bfbf2aba4fc2df06351c6f9548a262acec36f9034a1fd566b5aaf8a2f6a1f8`.
- SHA-256 del registro de Android
  `2a22a07ccf6f9adedad17e7cda8fc878be993a9ac70f1ffd8617fb3fdabf0474`.

En `~/prisma-logs/F3-WN-019-20261221` se conservan los archivos .log
y .exit. sys003czLint18 y sys003deArmLint1 validaron Clippy para ambos
destinos. sys003deFinalFmt1 y sys003deFinalTest1 terminaron con código 0.
Pasaron las 391 pruebas de la biblioteca y la ejecución de todos los
destinos de prisma-system.
sys003deFinalAsan1 completó las 36 pruebas EFI con AddressSanitizer
y detección de fugas, con salida 0.

Con el perfil EFI de 64 MiB y archivos de variables nuevos, el binario
de sys003deArmBuild1 ejecutó las pruebas de release con la partición
verificada. El resultado de la calibración corresponde al valor que
escribió el invitado. La frecuencia virtual no mide el rendimiento real
de la S9 Ultra.

La sección mods ocupa 0x221000 bytes en RVA 0x1f000. El encabezado de
la copia fijada contiene la firma 0x676d696d, inicio 24 y fin 2 229 056.
Una inspección local encontró 100 objetos ELF64 de tipo ET_REL y máquina
62. Los dos primeros nombres son video_fb y video. En las secciones
ejecutables se observaron 14 967 reubicaciones RELA de tipo 1.
Este inventario estático permite contrastar la carga dinámica posterior.

La traza con variables previas sys003czTrace21 devolvió 1 después de
468 662 158 pasos, de ellos 5 889 815 dentro de GRUB. La llamada indirecta
en RVA 0x4954 intentó ejecutar 0x3d8f9e9 con retorno a 0x3dbd956. La
dirección corresponde a una base candidata 0x3d8f000 más 0x9e9, el
desplazamiento de grub_mod_init en video_cirrus. El control de ejecución
solo admitía el código principal y detuvo el salto. Verificar el módulo
reubicado antes de admitir su ejecución. El contador clock_scale se lee
solo en el punto de control del reloj. Su cero en la traza extendida
indica que esa medición estaba desactivada.


## Paso 3.10 · Inicialización de la memoria de GRUB

La máquina de diagnóstico EFI dispone de 64 MiB desde `5b62cb69`.
El área privada inicial de GRUB necesita 32 MiB además del firmware,
la pila, el cargador y su imagen. Sigue siendo una sola máquina de
Prisma con traducción x86-64 a ARM64 en la SM-X910. El APK instalado
conserva su versión y sus recursos. La ruta de Linux con arranque directo
tiene presupuesto y pruebas independientes.

Para reproducir desde el repositorio de WSL, definir PRISMA_LAB_ISO
con la ruta de Parrot Security 7.5 amd64 y usar un estado privado nuevo.
La opción `--grub` se detiene en la primera llamada de GRUB. La opción
`--grub-heap` exige que encuentre los módulos, acepte el mapa y complete
la reserva. La opción `--trace` continúa hasta el siguiente límite y
devuelve 1 si falta una operación.

```bash
export PRISMA_LAB_EFI_STATE="$(mktemp -d)"
export CARGO_INCREMENTAL=0
cargo +stable run --release --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system --example efi_start -- "$PRISMA_LAB_ISO" --grub-heap
```

El primer registro `sys003dc-arm-efi1.log` conservó el fallo de la
prueba del contador con código 101. La máquina ya tenía 8775 páginas
ocupadas. Se estaban contando las reservas de tipo EfiLoaderData,
mientras que GRUB usa AllocateAddress con EfiLoaderCode para su área
inicial. Se corrigió el contador y se mantuvo la comprobación de 8192
páginas junto con la verificación del número de páginas en uso.

En la SM-X910, `sys003dd-arm-efi1.log` documenta 37 pruebas con código
0 en 45,31 s. GRUB llegó a 0x3dbf40e con 1426 pasos dentro de GRUB,
462 660 806 en total y 304 140 847 con JIT. La cuenta de páginas fue
8775 en total, 8192 solicitadas por el asignador. La entrada pasó a
0x3dba000 al ampliar la memoria. El cargador eligió la nueva ubicación
con AllocatePages. Se conservaron sys003ddFinalTest1 con 389 pruebas
y sys003ddFinalAsan1 con 34 pruebas EFI y detección de fugas en WSL,
ambas con código 0. La traza sys003czTrace17, con variables persistentes,
superó la reserva y se detuvo con código 1 tras 10 679 pasos dentro de
GRUB. La pantalla virtual indicaba `no TSC found`.

## Paso 3.10 · Primeras instrucciones de GRUB x86 en Prisma

El 23 de diciembre de 2026, en `d0f4e8bd`, BOOTX64.EFI transfirió el
control al GRUB de Parrot Security 7.5 amd64. El [motor Rust](../../shell/prisma-system/src/media/shim.rs)
ejecutó las cuatro instrucciones iniciales de GRUB, incluidas las dos
escrituras de argumentos y la llamada a la rutina en RVA 0x8e92.
El [control de entrada](../../shell/prisma-system/src/media/shim/grub.rs)
comparó la sección de código completa con la imagen original ajustada
por sus 1506 reubicaciones DIR64. La prueba negativa rechazó una copia
sin reubicar y otra con un byte de código alterado.

| Entorno | Pasos totales | Pasos JIT | Entrada y destino |
| --- | --- | --- | --- |
| WSL con la ISO | 462 659 375 | 0 | 0x1dba000 y 0x1dc1e92 |
| SM-X910, ejecución 1 | 462 659 375 | 304 140 246 | 0x1dba000 y 0x1dc1e92 |
| SM-X910, ejecución 2 | 462 659 375 | 304 140 246 | 0x1dba000 y 0x1dc1e92 |

Con PRISMA_LAB_ISO apuntando a la ISO original, desde Ubuntu 22.04
en WSL, crear una carpeta de estado nueva para reproducir los contadores.

```bash
export PRISMA_LAB_EFI_STATE="$(mktemp -d)"
export CARGO_INCREMENTAL=0
cargo +stable run --release --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system --example efi_start -- "$PRISMA_LAB_ISO" --grub
```

El límite de 320 millones de pasos en sys003czTrace8 fue insuficiente.
Con el límite de 900 millones, sys003daGrub1 terminó con código 0.
El proceso de diagnóstico de la SM-X910 usó la partición verificada
y el binario de sys003daArmBuild1 con SHA-256
`8168a7786cf031bcf6f9b23f274fb93a5d2fd1f65bc7cff20331892ad1e0c786`.
Los registros de Windows `sys003da-arm-efi1.log` y `sys003da-arm-efi2.log`
documentan dos ciclos de 32 pruebas, con salida 0 en 22,61 y 22,47 s.
Estos tiempos incluyen la batería completa de pruebas EFI.
La consulta del catálogo de la ISO se omite con solo la partición.
Se comprobó la retirada de ambos directorios temporales.
El APK permanece sin cambios. El menú de GRUB y el arranque de Linux
desde GRUB aún requieren pruebas independientes.

La siguiente traza en WSL, sys003czTrace11, usó `2420bc8a` para abrir
la interfaz de la imagen. Después de 530 pasos en GRUB se detuvo con
código 1 en la consulta de memoria EFI con retorno a 0x1dbf967.

En `bd42b902` se añadió el [mapa de memoria](../../shell/prisma-system/src/media/shim/firmware/services/pages/map.rs).
En la SM-X910, `verified_lab_image_efi_grub_finds_modules_and_reads_memory_map`
comprobó el puntero a la sección mods en RVA 0x1f000 y la respuesta de
GRUB al primer GetMemoryMap. Se llegó a **0x1dbfd54** con 545 pasos
dentro de GRUB, 462 659 921 en toda la ejecución y 304 140 484 con JIT.
Ese punto corresponde al retorno de la consulta en RVA 0x6d54.
Todavía falta comprobar la carga y ejecución de los módulos.

El binario sys003dbArmBuild1 pasó 35 pruebas EFI en la tableta en 43,66 s,
incluida otra transferencia de control a GRUB. El proceso terminó con
código 0 y se verificó la retirada del directorio de pruebas. Se usó la
partición EFI verificada. El catálogo completo se comprueba en WSL.

- SHA-256 de sys003db-system-tests
  `a3e5da530a456ef14241bbb2d5d5414ac165aa08d657e9c2f5202e255f284f5d`.
- SHA-256 de sys003db-arm-efi1.log
  `37c58662cc97520b06bc822efc963fbfced6226e8a4c3c16cc677f51f4ba6ba9`.

En WSL, sys003czTrace13 alcanzó 1373 pasos dentro de GRUB. El procesador
se detuvo en 0x1dc0c74, instrucción A3 con dirección absoluta de 64 bits
y operando de 32. En `4733dda8` se añadieron las transferencias A0 a A3
de 8 y 32 bits sin prefijo, con pruebas de anchura, extensión con ceros,
límites de memoria y conservación del estado ante fallos de página.
La traza sys003czTrace15 llegó a 24 861 pasos de GRUB. Se agotaron las
6144 páginas disponibles en el perfil de 32 MiB. El mensaje de la consola
confirmó que faltaban 2637 páginas para la reserva inicial de GRUB.
Ambas trazas devolvieron 1 y se conservaron con sus códigos de salida.

## Paso 3.10 · BOOTX64.EFI lee GRUBX64.EFI

El firmware de Prisma expone el [volumen de solo lectura](../../shell/prisma-system/src/media/shim/firmware/services/fs.rs)
en `dc2cc865`, [páginas y tablas](../../shell/prisma-system/src/media/shim/firmware/services/pages.rs)
en `eacaef9d` y [protocolos del invitado](../../shell/prisma-system/src/media/shim/firmware/services/protocols.rs)
en `37e0ebab`. Son implementaciones en Rust sin dependencias nuevas.
El diagnóstico se ejecutó fuera del APK. Las cifras de pasos cuentan
operaciones del motor. Un paso traducido puede abarcar varias instrucciones.

La prueba `verified_lab_image_efi_shim_reads_original_grub` inicia una
máquina con variables privadas nuevas y sigue el código del cargador
original hasta que read_image vuelve a 0x225c9d. Comprueba RAX igual
a cero, el tamaño en RSP y los 2 371 584 bytes apuntados por RSP + 40
contra GRUBX64.EFI. Una segunda prueba independiente lee el archivo
hasta el final y comprueba el reposicionamiento a través del protocolo.

| Entorno | Pasos | Pasos JIT | Bytes de GRUB |
| --- | --- | --- | --- |
| WSL con la ISO | 16 364 944 | 0 | 2 371 584 |
| SM-X910 con partición verificada | 16 364 944 | 5 428 332 | 2 371 584 |

Para reproducir, usar las variables de laboratorio indicadas más abajo
y compilar la prueba larga en modo release.

```bash
cargo +stable test --release --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system --lib efi_ -- --nocapture
```

Las trazas con variables persistentes sys003czTrace2 y 3 se detuvieron
en AllocatePages e InstallMultipleProtocolInterfaces. Tras añadir esos
servicios, sys003czTrace6 alcanzó el límite de 30 millones de pasos dentro
de la comprobación de la imagen. Los tres intentos devolvieron 1.

En `~/prisma-logs/F3-WN-019-20261221`, sys003czRel7 pasó 30 pruebas
con la ISO y sys003czLint7 y sys003czArmLint1 terminaron con código 0.
Se conservaron los fallos de estilo de sys003czLint1 y 4, corregidos
en las ejecuciones 2 y 5. El binario ARM64 de sys003czArmBuild1 tiene
SHA-256 `aefe671ed9e4991c5ef1d2859dd909fffe7c3698c24794254d1b0d48dc068adc`.
En la tableta, `sys003cz-arm-efi1.log` en la carpeta de diagnóstico de
Windows registra 30 resultados correctos en 1,56 s. La prueba del catálogo
completo se omite internamente al recibir solo la partición de 4 325 376
bytes. Se comprobaron las huellas de los dos archivos antes de ejecutar
y se retiró el directorio temporal. La huella SHA-256 del registro es
`f2ee733d0fcc3670b659e89943786cd39445dca54d378b1107050b510846acb4`.

## Paso 3.10 · dos ejecuciones del cargador original en la SM-X910

El 23 de diciembre se probó la entrada de BOOTX64.EFI en la tableta.
El lector y la CPU son de Prisma. Se conservó el APK 0.80 y se usó un
proceso de diagnóstico independiente. El criterio de finalización sigue
siendo llegar a GRUB y Linux desde la ISO original. Estos resultados
alcanzan puntos intermedios del cargador.

En `06d40f6b` el [programa Rust](../../shell/prisma-system/examples/efi_start.rs)
inicia la biblioteca de la imagen verificada con la misma CPU que Linux.
En WSL se selecciona el intérprete. En Android se usa el JIT ARM64.
Se obtuvieron estos resultados en la SM-X910 con la partición verificada.

| Punto de parada | Pasos | Pasos JIT | Resultado |
| --- | --- | --- | --- |
| Entrada efi_main | 47 921 | 19 174 | 4778 reubicaciones verificadas |
| HandleProtocol | 47 992 | 19 203 | Tipo de memoria de la imagen leído |
| Retorno de InitializeLib | 48 317 | 19 340 | Dos consultas, dos reservas y dos liberaciones |
| Registro de diagnóstico | 75 034 | 28 257 | Pasó la instrucción MOVAPS |
| Primera llegada a 0x22794e | 156 197 | 54 509 | 11 consultas, 2 aciertos y 1 actualización |
| Segunda llegada a 0x22794e | 269 141 | 93 863 | 12 consultas, 3 aciertos y 2 actualizaciones |

Se ejecutó dos veces el mismo binario desde la entrada original con
máquinas nuevas. Se cerró el archivo entre máquinas y se comprobó la
igualdad de los bytes persistentes. La prueba usa una carpeta temporal
y la elimina al finalizar. El archivo de WSL conserva SbatLevel, de
18 bytes y atributos 3. La memoria todavía en uso al parar en mitad
de la ejecución pertenece a cada invitado y se libera con él.

En `98760fa1` el [almacén](../../shell/prisma-system/src/media/shim/firmware/services/nvram.rs)
separa las variables de shim del anfitrión. Se probó exclusión mutua,
reapertura, actualización, eliminación y rechazo de daños, enlaces y
una escritura incompleta antes de publicar. El dispositivo virtual apunta
a la entrada 1 del catálogo, bloque 479 y 2112 bloques de 2048 bytes.
La ruta de archivo es `\EFI\BOOT\BOOTX64.EFI`.

### Reproducción de las pruebas del cargador

En Ubuntu 22.04, con PRISMA_LAB_ISO apuntando al medio original y el
repositorio en el sistema de archivos de WSL, usar una carpeta 0700
dedicada a esta máquina. Conservar la ruta entre ejecuciones.

```bash
export PRISMA_LAB_EFI_STATE="$(mktemp -d)"
export CARGO_INCREMENTAL=0
cargo +stable test --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system --lib efi_ -- --nocapture
cargo +stable run --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system --example efi_start -- "$PRISMA_LAB_ISO"
cargo +stable run --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system --example efi_start -- "$PRISMA_LAB_ISO" --trace
```

El comando sin opción vuelve con 0 al completar InitializeLib. La traza
avanza hasta una operación pendiente o hasta el límite y devuelve 1 si no
completa la ejecución. Tras un fallo interno de rustc al leer la caché
incremental en sys003cxUnit2 se recompiló con CARGO_INCREMENTAL=0.
Los registros originales quedan en ~/prisma-logs/F3-WN-019-20261221.

- sys003cwTrace1 se detuvo en 0x2876de por la configuración inicial de
  SSE en VPoolPrint. Se habilitó OSFXSR y OSXMMEXCPT en la entrada EFI.
  La entrada directa de Linux conserva su estado.
- sys003cwTrace2 llegó a la primera llamada a SetVariable en 90 165 pasos.
  sys003cxTrace1 y 2 agotaron sus presupuestos en UnpackDevicePath por
  falta de la ruta de la imagen. Tras incorporar ambas rutas,
  sys003cxTrace3 llegó a PFLUSH y se detuvo al imprimir.
- En `41118b17`, [la consola de firmware](../../shell/prisma-system/src/media/shim/firmware/console.rs)
  recoge texto en 80 × 25 celdas. sys003cyTrace2 registró el mensaje
  del cargador `Failed to find fs: Unsupported` y la consulta de capacidad
  de las variables. Con QueryVariableInfo se alcanzó el límite de
  3 000 000 pasos en sys003cyTrace3. El protocolo de archivos
  quedó implementado en el siguiente ciclo.

### Evidencia del laboratorio

En Windows se guardaron los resultados en
`%LOCALAPPDATA%\Prisma\diagnostics\SM-X910-20261221\desktop`.
Verificar el código de salida y las trazas del cargador. Las pruebas
condicionales sin imagen no certifican el uso del medio.

- sys003cv-arm-efi1.log verificó el binario anterior con el JIT de la
  tableta. sys003cx-arm-efi1.log contiene la ejecución con la partición.
  El binario sys003cx-system-tests tiene SHA-256
  `e844ac3dcaf6ede24ac529c713a5425f15759f9fc0f250769c5ac281a2089b87`.
- sys003cx-iso1.log repitió los mismos puntos de parada con el lector
  de la ISO completa en la SM-X910. Se verificaron 7 772 276 736 bytes
  y SHA-256
  `37336807e077fa709fb4d8db75ada9dce0316b64e0badb046d21e0e99c369f97`
  antes de ejecutar. Registro SHA-256
  `4041e99bf8a49526d274b02916c70d4a29d264faf497b8cc6bb630c5af7d1653`.
  Pasaron las 20 pruebas efi_ y 346 de regresión con el filtro
  `--skip verified_lab_image`. Se retiró la copia de la tableta.
  Para repetir, usar una carpeta privada nueva en /data/local/tmp,
  comprobar huellas, modo 0700 para la carpeta y el binario test,
  0400 para parrot.iso y guardar ambos códigos de salida.

```sh
TMPDIR="$PWD" PRISMA_LAB_ISO=./parrot.iso ./test efi_ --nocapture --test-threads=1
TMPDIR="$PWD" ./test --test-threads=1 --skip verified_lab_image
```

- sys003cy-arm-efi1.log corresponde al binario con consola
  `9a8818a3da469253d2a5f13f66e192049aac58ba8dddadf51c16f66081a2acb6`.
  Pasaron 23 pruebas con PRISMA_LAB_ESP. La prueba que requiere el
  catálogo completo solo ejercitó esa ruta con PRISMA_LAB_ISO.
  Las carpetas temporales fueron retiradas y se detuvo la activación
  periódica de pantalla al acabar las pruebas.
- En WSL los registros sys003cwFinalTest y sys003cwFinalAsan contienen
  369 pruebas con código 0. sys003cxFinalTest1 y sys003cxFinalAsan1
  verificaron 375 y 20 pruebas. sys003cyFinalTest1 y sys003cyFinalAsan1
  verificaron 378 y 23 pruebas. Estos dos últimos ciclos limitaron ASan
  a media con detección de fugas. Formato, Clippy local, Clippy para
  Android y compilaciones ARM64 terminaron en 0.

## Paso 3.10 · primera consulta de BOOTX64.EFI en WSL

Prisma ejecutó la entrada amd64 original y una consulta a los servicios
de arranque en pruebas Rust de laboratorio. Falta arrancar por UEFI
hasta GRUB, Linux y el medio Live. La prueba está fuera del APK y solo
se compila con las pruebas de prisma-system.

El [ensayo](../../shell/prisma-system/src/media/shim.rs) carga las diez
secciones de la imagen verificada en 8 MiB de RAM del invitado. El cambio
`8ccbe97f` comparte con Linux las tablas de páginas y la GDT. Se comprobó
el rechazo de páginas parciales y el límite de la última página.

- En WSL el intérprete de Prisma ejecutó 47 921 pasos desde 0x225000
  hasta 0x2274a3, la entrada de efi_main. Verificó los argumentos, la
  pila, el retorno, RAX y las 4778 reubicaciones de la sección .rela
  frente a los sumandos del archivo inalterado.
- En `cf19792f`, el [servicio en Rust](../../shell/prisma-system/src/media/shim/firmware.rs)
  resolvió una consulta de la imagen cargada desde InitializeLib.
  En el paso 47 992 la CPU llegó a 0x28600b. El valor de PoolAllocationType
  en la RAM pasó de 4 a 2 al leer ImageDataType. Se verificaron también
  CRC, identificador desconocido, protocolo ausente, acceso sin privilegio
  y salida fuera del mapeo. Ambos ensayos en WSL registraron jit=0.
- Continuar por el acceso de EFIDebugVariable a GetVariable en 0x285f72.
  Preparar un almacén del invitado y probar consulta, ausencia y tamaño
  insuficiente sin alterar el binario. Faltan los demás servicios y el
  acceso al sistema de archivos del medio desde el firmware.

Con la variable PRISMA_LAB_ISO exportada y apuntando al archivo original,
ejecutar la prueba de lectura de la sección siguiente con `-- --nocapture`.
Verificar que aparezcan tanto `shim steps=47921` como
`shim HandleProtocol calls=1 steps=47992`. Sin imagen, las pruebas
condicionales no proporcionan evidencia del cargador.

Para repetir en Android con el NDK configurado en WSL se usa el comando

```bash
cargo +stable test --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system --lib --no-run --release --target aarch64-linux-android
```

El binario de prueba sys003cv-system-tests tiene SHA-256
`934decacc4f6a6782cbd72dd39b50aa80fc90b8c91805b9b475c52adad7cacba`. Copiar el binario y la partición del
bloque 479, SHA-256 `9b056904780d8c71d8399c00b1dc48266eb51941694a6f5d0571b3ff22c637db`,
a una carpeta temporal propia en la SM-X910. Verificar ambas huellas,
modo 0700 para carpeta y ejecutable y 0400 para efi.img. En esa carpeta

```sh
PRISMA_LAB_ESP=./efi.img ./sys003cv-system-tests efi_ --nocapture --test-threads=1
```

Exigir las dos trazas y jit positivo en ARM64. Retirar solo los archivos
propios y la carpeta vacía tras guardar registro y código de salida.
La partición permite comprobar el cargador por separado del lector de ISO.
ADB perdió la conexión en esta etapa. El 23 de diciembre se recuperó
y se completó la prueba de la primera consulta indicada arriba.

Registros en ~/prisma-logs/F3-WN-019-20261221. En sys003cuFinalTest y
sys003cuFinalAsan pasaron 360 pruebas de prisma-system, incluida la
ruta compartida con Linux. En sys003cvFinalTest pasaron 363 y en
sys003cvFinalAsan las ocho de media con detección de fugas. Formato,
Clippy local y cruzado, pruebas y compilación ARM64 terminaron en 0.

## Paso 3.10 en curso · lectura de la ISO en Rust

El [lector](../../shell/prisma-system/src/media.rs) de `f48f6c95`
abre el medio original en solo lectura y conserva 4 325 376 bytes.
Solo admite esta edición amd64. En Ubuntu 22.04 con la ISO original
en la ruta indicada por PRISMA_LAB_ISO se puede repetir la comprobación.

```bash
cargo +stable run --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system --example efi_media -- "$PRISMA_LAB_ISO"
cargo +stable test --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system --lib efi_
```

La ISO mide 7 772 276 736 bytes. El descriptor del bloque 17 apunta al
catálogo El Torito del bloque 478. Su sección EFI indica el bloque 479
y 8448 sectores de 512 bytes. Corresponde a boot/grub/efi.img. La otra
imagen efi.img mide 688 128 bytes y queda fuera de esta ruta.
Se compararon los archivos del volumen FAT12 con los de EFI/boot
extraídos por separado de la ISO. Coinciden byte por byte según SHA-256.

| Archivo | Bytes | SHA-256 | Entrada RVA |
| --- | --- | --- | --- |
| BOOTX64.EFI | 1 036 152 | `e103c5d02657879f141b086ed703584d28bb9e2721b423333be085ee1b4d397b` | 0x25000 |
| GRUBX64.EFI | 2 371 584 | `0c98c584e29a38d3c8a8d0e7b7fdf4e116a00f5786e53e2249ade017a8a6f72b` | 0x1000 |

El grub.cfg de la imagen EFI busca /.disk/info y encadena el de
/boot/grub/grub.cfg. El menú Live de la ISO referencia el kernel
y el initramfs de 3.9. Quedan por ejecutar el cargador y el firmware
de la misma máquina invitada y comprobar el acceso al medio desde Linux.

En WSL, sys003ctCLI1 terminó en 0 y sys003ctNegative en 1 al pasar
vmlinuz como medio. Los ensayos alteraron el puntero, el catálogo y
una copia de la partición en RAM. El primer Clippy falló por chunks_exact
y al cambiar a as_chunks se corrigió el tipo de retorno. Unit3 y Lint3
pasaron. Los registros sys003ct* están en ~/prisma-logs/F3-WN-019-20261221.
Formato, Clippy local y cruzado para Android, 857 pruebas de Rust,
850 con ASan y detección de fugas y 1181 de C++ con 7674 aserciones
y filtro `~signal_handler*` terminaron en 0. Esta fase de lectura se
validó en WSL. No cambió el APK.

## Parrot Security 7.5 amd64 · paso 3.9 verificado

La consola del initramfs original respondió en la SM-X910 en 872,30 s.
El arranque desde la ISO con firmware UEFI sigue pendiente. La prueba
se ejecuta fuera del APK 0.80 y se detiene antes de montar el medio Live.

El [programa de prueba](../../shell/prisma-system/examples/parrot_boot.rs)
ejecuta la misma CPU de Prisma sin CPIO de diagnóstico ni BusyBox
externo. La [imagen de arranque](#medio-oficial-y-controladores-de-almacenamiento)
se mantiene intacta. El kernel tiene SHA-256
`a3fbe888297f0f4fcb961bd124e41f429b232f7095f17af75f2690532052a606`.
Los 238 509 386 bytes de live/initrd.img tienen SHA-256
`afd3add7e806b7828bcc9ba228e59eac377560fdca6a2e0f7330c835d4fc9eac`.
Se revisaron /init, /scripts/functions y /scripts/live del archivo
original. El punto de parada top precede a los scripts init-top.

En Ubuntu 22.04, desde el repositorio nativo y con el NDK configurado,
usar las entradas extraídas en la carpeta privada indicada por lab.

```bash
export PRISMA_LAB_VMLINUZ="$lab/vmlinuz"
export PRISMA_LAB_INITRD="$lab/initrd.img"
cargo +stable test --manifest-path shell/Cargo.toml --locked --offline \
  -p prisma-system --lib parrot_
cargo +stable build --manifest-path shell/Cargo.toml --locked --offline \
  --release --target aarch64-linux-android -p prisma-system --example parrot_boot
```

Usar un directorio nuevo con modo 0700 en /data/local/tmp. Comprobar
las huellas de vmlinuz, initrd.img y parrot_boot tras la transferencia.
Las imágenes llevan modo 0400 y el ejecutable 0700. Ejecutar en esa
carpeta `./parrot_boot .`. Conservar la salida y el código del comando
y retirar solo los tres archivos de esa prueba cuando finalice.

El primer ejecutable ARM64 de `81c10e77` tiene SHA-256
`712c6c92618f5024d83755113eabced9e24982df319445e36f09b0f65a693712`.
Prisma cargó el archivo en 0x31c8a000 con 1 GiB de RAM. El kernel
anunció 736 740 KiB disponibles, pasó boot=live, components y
break=top al espacio de usuario y escribió
`Trying to unpack rootfs image as initramfs...` en 3,206634 s del
reloj virtual. La consola ttyS0 está en el puerto 0x3f8 con IRQ 4.
El aviso de ACPI sin RSDP permanece. No hay un segundo hipervisor.

Los registros locales en WSL sys003ckFinal* y sys003ckCheck acreditan
839 pruebas Rust, 832 con AddressSanitizer y 1 181 casos de C++ con
`~signal_handler*`. Clippy pasó en Linux y en aarch64-linux-android.
El primer registro de la tableta está en
`SM-X910-20261221/desktop/sys003ck-parrot1.log` en Windows.

La ejecución de pruebas release en la tableta acreditó 321 casos
con 14 filtrados que usan archivos externos. El primer intento real
terminó en 710,43 s con código 1, paso 6 542 436 762, huella
ad1d2bc8c2aa997e, 2 907 662 507 pasos JIT y GuestPanic en
0xffffffff81cf96ef. Se conservó la salida y el código originales.

```text
[   34.969881] Initramfs unpacking failed: write error
[   36.446548] Freeing initrd memory: 232920K
[   53.153213] Failed to execute /init (error -2)
[   53.156546] Kernel panic - not syncing: No working init found.
```

Las tres entradas CPIO iniciales contienen 72 599 106 bytes. Al
redondear cada archivo a páginas de 4 KiB, el total estimado junto
con el CPIO comprimido ya extraído es de 442 830 848 bytes. Se trata
de una estimación sin descontar posibles rutas repetidas o enlaces.
El [código de Linux](https://github.com/torvalds/linux/blob/master/init/initramfs.c)
indica escritura incompleta sin identificar por sí solo la causa.
La [elección de tmpfs](https://github.com/torvalds/linux/blob/master/init/do_mounts.c)
y su [límite predeterminado](https://github.com/torvalds/linux/blob/master/mm/shmem.c)
sugieren probar rootfstype=ramfs con el mismo GiB de RAM del invitado.
La referencia de upstream no identifica la configuración de Parrot
ni demuestra el código de error interno.

### Prueba del intérprete escalar

En los pasos 1 879 048 192 y 2 147 483 648 se observaron
0xffffffff81b33591 y 0xffffffff81b3363e. El ELF contiene una secuencia
de desplazamientos y lecturas indexadas de un byte. Son muestras
de ejecución sin perfil estadístico de costes por instrucción.
En `6da7fd08` el [intérprete](../../shell/prisma-system/src/scalar.rs)
usa 16 posiciones cuando todos los identificadores de resultado
son menores que 16. Las demás instrucciones conservan 128 posiciones.
La prueba cubre también referencias dispersas, ausentes y fuera de rango.
En el host de WSL pasaron 841 pruebas Rust, 834 con AddressSanitizer
y 1 181 casos de C++.

Se midió el mismo bucle con datos privados y 500 000 iteraciones de
diez instrucciones, incluida la comprobación de los resultados.
La [prueba](../../shell/prisma-system/src/scalar_tests.rs) se ejecuta
con `PRISMA_LAB_SCALAR_BENCH=1` en release y el filtro
`scalar_table_lookup`. Se alternaron los binarios en orden ABBA
cuatro veces en WSL x86-64. Las medianas fueron 907,38 ms antes y
780,02 ms después, un 14,04 % menos en esta prueba del intérprete.
Véase sys003clCompare1.log. No extrapolar al arranque en ARM64
ni a la velocidad del escritorio.

### Arranque con ramfs

El binario ARM64 `b804d440` de SHA-256
`7c23000c5acb19b49eaa3393546ce612efe660b76e3166521b198cad26a9d653`
usó rootfstype=ramfs, el mismo kernel y el mismo initrd. Se observaron
736 740 KiB disponibles y la liberación de 232 920 KiB a 45,659878 s
del reloj del invitado sin aviso de extracción fallida. Esta prueba
incluye también el cambio de intérprete. En sys003cm-parrot1.log
quedó registrada la primera instrucción no admitida, antes de que
Linux anunciase la ejecución de /init. La prueba terminó a los 589,11 s
con código 1, paso 6 154 952 666 y huella 71ec76c5d9abd769.
En la tableta pasaron 323 pruebas Rust con 14 filtradas.

El RIP 0x7fc4ec423ccf con bytes 67 8d 51 ff coincide con la instrucción
`lea edx,[ecx-1]` a 0xbaccf de usr/lib/x86_64-linux-gnu/libc.so.6 del
initramfs. El archivo tiene SHA-256
`cc7377e8816cefadbb4ee083f5387f67a4a883d90bc273160842a6ac075af662`.
Es la única coincidencia con ese desplazamiento de página en los ELF
revisados de usr/bin, usr/sbin y usr/lib/x86_64-linux-gnu. No atribuir
este proceso a PID 1 sin la respuesta de la consola.

### Dirección de 32 bits en LEA

El [decodificador](../../shell/prisma-decoder/src/decode.rs) admite
el prefijo 67 en LEA. La escritura de 32 bits extiende con ceros y
para destino de 64 bits se limita a 32 bits la dirección calculada.
Se mantienen las restricciones de forma de memoria, segmento, LOCK
y prefijos de repetición. El [ensayo](../../shell/prisma-system/src/scalar_tests.rs)
repite la secuencia original y comprueba el resultado al cambiar los
bytes en la misma dirección, los registros extendidos, la escala,
el acarreo, los desplazamientos negativos y las formas relativas
y absolutas. En la SM-X910 compara el intérprete con el JIT nativo.
El tercer ejecutable ARM64 de `9ac5e2a8` lleva SHA-256
`04018707059913c5e6e92d2bc126aed67d365475c31dbc67390f83482b3242d8`.
Las pruebas Rust en la tableta pasaron 324 casos con 14 filtrados.

En sys003cn-parrot1.log se superó la instrucción de libc. El kernel
anunció `Run /init as init process` en 62,979877 s de reloj virtual.
El intento terminó a los 686,85 s con código 1 al encontrar
41 90 31 d2 en 0x55c99828821a, paso 7 529 736 389, huella
c792f259dfb0b406. En WSL, sys003cnFinal* acredita 843 pruebas Rust,
836 con AddressSanitizer y 1 181 de C++.

### Intercambio de EAX con R8D

En el CPIO original, bin apunta a usr/bin. Los nombres usr/bin/sh,
usr/bin/busybox y usr/sbin/watchdog comparten el inodo 111. Los
826 128 bytes de este ejecutable se depositan en la última entrada.
Su SHA-256 es
`229d805adac0896fcd6e881a0f33c2af6ea2a87976344cf4086d4b3bda8ad12a`.
El desplazamiento 0x1021a contiene 41 90 31 d2 f7 f1 para XCHG, XOR
y DIV. El decodificador de Prisma clasificaba 41 90 como NOP y el
perfil de sistema rechazaba la instrucción vacía. La corrección
`239f56cb` reutiliza XCHG del acumulador cuando REX.B selecciona R8.
La regresión comprueba el intercambio en 16, 32 y 64 bits, las banderas,
el código modificado en la misma dirección y el cociente y resto de
la secuencia original. El primer Clippy de las pruebas quedó en
sys003coLint1. La aserción corregida muestra el IR al fallar.

El cuarto ejecutable ARM64 lleva SHA-256
`2caf21b81b2eab0ec319d28f98e8703942b00988f06092587d5fb0cef0b3000c`.
Pasaron 325 pruebas en la tableta, 14 filtradas. En sys003co-parrot1.log
se superó XCHG y se observó que init, PID 1, recibió SIGSEGV en sh.
Linux registró el fallo de escritura en 0x7abaf al ejecutar FE 05 AF AB
07 00 en 0x55c9982c6e91. El intento terminó a los 695,23 s con código
1 por GuestPanic, paso 7 529 874 080, huella 1c8f2e52d01bce44.

### Incremento y decremento relativos a RIP

El grupo FE usaba 0 como referencia en la dirección relativa. El
desplazamiento se debe sumar a 0x55c9982c6e97 para obtener
0x55c998341a46. La prueba con los bytes reales falló antes del
cambio en sys003cpUnit1. Pasó en sys003cpUnit2 con `65ab71a2`.
También se verifican el desplazamiento negativo, la dirección
absoluta SIB, la escritura denegada sin efectos parciales y el
reintento con permisos válidos. El cálculo se hace en el
decodificador Rust de todo el perfil, sin alterar el ELF del invitado.

El quinto binario ARM64 tuvo SHA-256
`b69f17ddc80ec44871148ab0ee4c1a38b3c64d75f0b7882a463d02fa68150c2e`.
En la SM-X910 pasaron 326 pruebas, con 14 filtradas. En WSL pasaron
847 pruebas Rust, 840 con AddressSanitizer y 1 181 casos de C++.
En sys003cp-parrot1.log se observa que /init escribió
`Loading, please wait...`. Aparecieron los mensajes de usbhid y
`Spawning shell within the initramfs`. El intento se detuvo al cabo
de 835,79 s con código 1, en 0x7f80de83a7b2, paso 9 252 018 623,
huella 013683e04176bcc7. No hubo respuesta de la consola.

### División escalar de doble precisión

En el initramfs se encontraron dos ELF con F2 0F 5E C1 en la posición
0x7b2 dentro de una página. Uno de ellos es libply.so.5.0.0 a 0x127b2
en ply_get_timestamp. El otro es libpangoft2-1.0.so.0.5600.3 a 0xe7b2.
Cuatro bytes y la dirección parcial no permiten identificar el proceso.
La [referencia](../../shell/prisma-system/src/simd/fp64.rs) de `e62a5817`
admite DIVSD para las entradas finitas normales y ceros con signo,
con resultado normal o cero exacto. Usa el cociente entero y conserva
información del resto al redondear. Rechaza el divisor cero y los
casos fuera del perfil antes de escribir el registro. Se comprueba
la precisión de 10 000 pares frente a la división nativa y se prueba
la conservación de la mitad alta del destino y del estado al fallar.

El sexto binario tuvo SHA-256
`ee2350da70cd67e5f0fecbf60813b6fa1057206aba27446b0ce0f667fe3e15ee`.
Pasaron 327 pruebas Rust en Android, 14 filtradas, y en WSL pasaron
848 pruebas Rust, 841 con AddressSanitizer y 1 181 casos de C++.
En sys003cq-parrot1.log quedó la parada por MOVAPD en
0x7f80de83322f a los 835,11 s, paso 9 252 018 635, código 1,
huella 121e34cc04ac3bd5. La separación entre los dos últimos RIP
coincide con 0x127b2 y 0xb22f de libply.so.5.0.0, de SHA-256
`7631116a3fd3ba46774f4714edeae83c03bd6bf52eb8c72d83d4eb99ecc386c1`.
La segunda posición se encuentra en ply_event_loop_watch_for_timeout,
inmediatamente después de la llamada a ply_get_timestamp y de varias
operaciones escalares.

### Operaciones XMM de Plymouth

361be316 amplía el decodificador Rust y el perfil de sistema para
las copias y la selección mediante máscaras del temporizador. El
ensayo de comparación escalar cubre las ocho condiciones con entradas
finitas, el rechazo de NaN y la conservación de los bits superiores.
La dirección relativa en memoria cuenta el byte de condición y la
lectura respeta el ancho escalar al final de una página. Se exige
alineación de 16 bytes para MOVAPD y se permite MOVUPD sin alinear.
Se conservan sys003crLint1 y la repetición tras corregir las
importaciones en sys003crLint2.

El séptimo binario tuvo SHA-256
`49068ffc7993f72b62f25abc65b554c578d6e0d8f3588998555c76d49c642414`.
En Android pasaron 331 pruebas, 14 filtradas. En WSL pasaron 853
pruebas Rust, 846 con AddressSanitizer y 1 181 de C++. En
sys003cr-parrot1.log se ve la shell ash de BusyBox 1.37.0 de
Debian 1:1.37.0-6+b10 y el indicador `(initramfs) `. La secuencia
ESC [ 6 n impedía al verificador detectar el final de la línea.
Se observó el paso 9 932 111 872 sin que el host hubiera enviado la
orden. Se comprobó la ruta del proceso y el SHA-256. Se detuvo solo
ese ejecutable sin disco con SIGTERM a los 955,33 s. ADB devolvió
143 y el envoltorio de PowerShell terminó con 1.

### Verificación de la consola oficial

361be316 reconoce la consulta de posición tras el indicador, acepta
solo indicadores al principio de línea y espera una nueva respuesta
tras enviar la orden por COM1. La prueba inicial sys003csUnit1 detectó
que el caso simulado de FIFO parcial reemplazaba la salida en vez de
acumularla como el puerto real. La repetición con salida acumulativa
y las pruebas de consulta tardía y eco pasaron en sys003csUnit2.

El octavo ejecutable ARM64 tiene SHA-256
`20ab322f92734c7d3ad50377127812bf83c17daff5bb2a877819dcb929362d73`.
Con el mismo kernel e initramfs, la consola devolvió esta respuesta
completa, separada del eco de la orden, y volvió al indicador.

```text
PRISMA_LIVE x86_64 7.2.11+parrot7.1-amd64 init
(initramfs)
```

Para producirla, la shell del invitado comprobó BOOT=live y la
existencia de /scripts/live y /usr/bin/live-boot. Ejecutó uname -m,
uname -r y cat /proc/1/comm. Se recibieron los bytes por COM1 sin
pérdidas. La parada Cancelled fue solicitada por el ensayo al recibir
el segundo indicador. El comando terminó con código 0 en 872,30 s
de tiempo real. La pantalla entró en reposo durante este ciclo y se
reactivó sin reiniciar la máquina. No se introdujeron teclas manualmente.

| Medida | Resultado del octavo arranque |
| --- | --- |
| Pasos | 9 265 545 216 |
| Instrucciones JIT | 4 260 525 827 |
| Último RIP | 0xffffffff81714da5 |
| Huella de ejecución | 52cee2b16f08376c |
| Aplicación Android | Se conservó el paquete de laboratorio 0.80 |
| Estado del medio | Imágenes originales en solo lectura y sin disco de destino |

En Windows, el archivo sys003cs-parrot1.log del directorio
`%LOCALAPPDATA%/Prisma/diagnostics/SM-X910-20261221/desktop` tiene
SHA-256 `22d57fd57bf8d1f488b80bf13e2f19b4a103c1387fd7eeba9203a37dfe159708`.
Se conservan los archivos .exit, .seconds y sys003cs-abi-system-tests.txt.
Las pruebas release en Android pasaron 332 casos con 14 filtrados.
El registro de WSL sys003csFinal* incluye 854 pruebas Rust, 847 con
AddressSanitizer y detección de fugas, y 1 181 casos C++ con 7 674
aserciones y filtro `~signal_handler*`. Pasaron fmt y Clippy con
advertencias como errores en las plataformas revisadas. Se comprobó
el SHA-256 de las tres copias temporales antes de retirarlas y se
verificaron de nuevo los archivos de arranque del APK. El siguiente
ensayo debe demostrar que se ejecuta el cargador del medio por UEFI.
No usar la respuesta del initramfs como evidencia de Plasma, navegador,
red, instalación persistente ni rendimiento del escritorio.

## Debian amd64 mínimo · paso 3.8 verificado

### Entradas y reproducción

Se seleccionaron los 33 paquetes de prioridad required del índice
main para Debian 13.8 trixie amd64. APT en modo simulación y con
estado vacío en un directorio de laboratorio resolvió otros 45 sin recomendaciones.
El [manifiesto](../../tools/android/parrot/tests/debian-amd64.tsv)
fija nombre, versión, arquitectura, tamaño, SHA-256 y ruta en el archivo.
El total es de 32 772 900 bytes. No se instalaron paquetes en Ubuntu.

El llavero debian-archive-keyring.gpg de la ISO tiene SHA-256
`506b815cbb32d9b6066b4a2aa524071e071761e7e7f68c3ac74f3061ba852017`.
gpgv validó InRelease del 21 de noviembre de 2026, huella SHA-256
`bfacad4ca61899ce20d4a0d439f29339f66541561b67506364efb88e27dee870`.
Se comprobaron las [claves de Debian](https://ftp-master.debian.org/keys.html)
del archivo y de lanzamiento de trixie, huellas
`04B54C3CDCA79751B16BC6B5225629DF75B188BD` y
`41587F7DB8C774BCCF131416762F67A0B2C39DE4`.
El SHA-256 del índice firmado main/binary-amd64/Packages.xz es
`be3d7d96a040eda0505c1808cccc67f183bbc05dff0842c50f88e6c396557412`.
El índice descomprimido se comprobó de nuevo contra InRelease. La
validación de los paquetes de Debian es independiente de la verificación
de la ISO de Parrot registrada en el handoff del dispositivo.

En WSL ejecutar los pasos de uno en uno con el control de memoria.
La [descarga](../../tools/android/parrot/tests/fetch-debian-lab.sh) usa
los paquetes fijados. Si una versión desaparece del espejo, usar la
copia local verificada y conservar las mismas huellas.

```bash
work=$(mktemp -d)
tools=tools/android/parrot/tests
bash "$tools/fetch-debian-lab.sh" "$work/packages"
fakeroot bash "$tools/make-debian-lab.sh" "$work/packages" "$work/image"
cargo +stable run --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system --example block_lab -- import-debian "$work/image"
cargo +stable build --release --offline --locked --manifest-path shell/Cargo.toml \
  --target aarch64-linux-android -p prisma-system --example disk_boot
```

La [preparación de ext4](../../tools/android/parrot/tests/make-debian-lab.sh)
extrae los paquetes con dpkg-deb sin ejecutar sus scripts de mantenimiento.
La base de dpkg sigue sin configurar. Es una raíz de prueba de 192 MiB.
El identificador de ext4 puede variar en cada creación. El primer
source.ext4 pasó las cinco etapas de e2fsck -fn y tuvo SHA-256
`6a63f95d908a208b43b1ba10dfc97be979298d28b2d9b51714545ef586c8fc59`.
El [importador](../../shell/prisma-system/examples/block_lab.rs) incorpora
393 216 sectores después de una cabecera de 512 bytes. SHA-256 inicial
de prisma-guest.disk en WSL y en la tableta
`e527877783897cf541fc5867ee9a29fc35917a455a6deb98a23876814063d0ee`.

Transferir una copia de trabajo de prisma-guest.disk, los cinco módulos
de 3.6, vmlinuz, busybox y disk_boot a una carpeta privada temporal
nueva en la SM-X910. Comparar el SHA-256 de cada archivo. Ejecutar
`./disk_boot debian .` dentro de esa carpeta. El [motor Rust](../../shell/prisma-system/src/linux/disk_lab.rs)
activa el perfil de servicios con 160 MiB de RAM y el kernel de Parrot.
El initramfs de prueba tiene 5 817 344 bytes y se coloca en 0x9a73000.
BusyBox monta el disco por VirtIO y transfiere la raíz con switch_root.
En este perfil /bin/dash de Debian debe quedar como PID 1. La identidad
de la raíz se comprueba en /proc/mounts, /proc/1/exe y /etc/os-release.
La prueba ejecuta uname y dpkg, crea un directorio, copia, renombra y
elimina archivos, sincroniza y vuelve a montar la raíz en solo lectura.
La parada del ensayo se solicita desde el host al recibir el resultado
por COM1. Es distinta del apagado real de servicios comprobado en 3.7.

El primer ejecutable ARM64 tuvo SHA-256
`8ceb3c7ca066ce221e3b349e1906f850c2f203bf9b026af65e6730c995faf36f`.

Tras montar /dev/vda el primer intento emitió `PRISMA_DEBIAN_SWITCH`.
Falló a los 352,59 s en 0x55a953938296, paso 4 538 373 041, huella
fd3107d824098da4. El desplazamiento y los bytes f3 49 0f 2a se
localizaron en /usr/bin/grep de Debian en 0x1f296. El archivo dio
`bd6686bf7a650a9717fd7e73fdb07dc63b70547a1da41bce093c56df937a66eb`.
Le siguen DIVSS, comparaciones COMISS en memoria y CVTTSS2SI.

La [referencia Rust](../../shell/prisma-system/src/simd/fp32.rs) para
precisión simple se contrastó con 4 096 pares de operandos en suma,
resta, multiplicación y división, además de conversiones desde enteros.
El fallo inicial de la prueba de la secuencia en 0x1f296 quedó en
`sys003cjUnit1` y `sys003cjUnit2`. La variante COMISS del comparador
todavía no se admitía en memoria. El ensayo corregido lee el operando
exacto de cuatro bytes al final de una página. El segundo arranque
utilizó la copia de disco original y el ejecutable ARM64 de SHA-256
`2291d28d79a4ba90540984ded0fc1ce9379b301b2b97bf29fbf639a208a0b2e1`.

El segundo arranque completó la secuencia en 371,70 s con 4 568 711 168
pasos, 2 312 942 938 de ellos por JIT y huella 8d774a4117d32555.
La copia recuperada con ADB tuvo SHA-256
`619c291a7e8e5e5c3087f144404a1b25657730c1026ec00ea685d09ab5a7269b`.
Tras comparar la cabecera con el original, los 192 MiB de ext4 dieron
`f0ae5524580aaf46d7a722554f07fbe67930935af2ef23a1e5311d3f096004e5`.

El tercer arranque repitió el ensayo desde el mismo disco inicial
con la sincronización del acarreo de COMISS y el binario ARM64
`7c2e6ddc2c03d7925ca27acfbe796168b825e48985de7e028f4e4cae5f021a1c`.
Terminó en 375,77 s y repitió los pasos, el recuento JIT, la huella
y ambos SHA-256 de salida. En los dos ciclos correctos se recibió
`PRISMA_DEBIAN_ROOT` seguido de `PRISMA_DEBIAN_SAVED_RO`, con parada
`Cancelled` solicitada por la prueba y código de salida 0. En WSL
e2fsck -fn terminó con código 0. debugfs encontró únicamente saved
en /root/prisma, modo 0644, UID y GID 0. cmp comprobó los 23 bytes
de `Debian amd64 on Prisma` con salto de línea final. Se retiraron los
archivos temporales de la tableta y se verificaron los hashes del
kernel y BusyBox del APK 0.80. Este paso no actualiza la aplicación.

Los registros locales sys003cj-debian1 y sys003cj-debian2 viven en
el diagnóstico SM-X910-20261221/desktop de Windows. En WSL, dentro de
~/prisma-logs/F3-WN-019-20261221, se conservaron sys003ciFsck2,
sys003ciFsck3 y sys003cjFinal*. Pasaron 835 pruebas Rust, 828 con
AddressSanitizer y detección de fugas y 1 181 casos C++ con el filtro
`~signal_handler*`. La ejecución release de prisma-system en Android
pasó 318 pruebas, con 13 que requieren material del laboratorio
filtradas. La prueba directa del initramfs oficial sigue en 3.9.

## systemd amd64 · paso 3.7 verificado

El motor Rust de Prisma ejecutó systemd amd64 de Parrot como PID 1
en la SM-X910. Dos arranques independientes alcanzaron la detención
ordenada del kernel sin controlador de apagado eléctrico. La prueba
usa unidades de laboratorio en un ramdisk fuera del APK 0.80. Quedan
pendientes el initramfs oficial y el arranque de la ISO.

### Comprobación de CPU y ejecución del cargador

El cuarto intento usa el perfil de servicios con CMOV, CX8 y MMX
en el kernel y en espacio de usuario. Los demás perfiles mantienen
su CPUID. El programa ARM64 de este intento tiene SHA-256
`d1e02a10d8f3a4bb7dcff0edf8c8f6b10fdb568afb951cb647a4a3f00c4c173a`.
Se conserva el ejecutable original de glibc extraído de Parrot.
La configuración de CPU es independiente de la cantidad de RAM.

La [prueba de MMX](../../shell/prisma-system/src/fpu/mmx.rs) comparó
44 operaciones de registros en Rust con el procesador anfitrión x86-64.
Se cubrieron 225 pares de valores por operación y coincidieron los
9 900 resultados. El primer ensayo de despacho creó una máquina sin
tablas de páginas y falló al leer el código. Se corrigió la preparación
de la RAM de prueba. También se verificaron registros físicos x87,
FXSAVE y FXRSTOR, EMMS, CMPXCHG8B con y sin LOCK y fallos de página.

El cuarto arranque alcanzó el mismo rechazo de libc a los 255,47 s,
paso 3 261 987 847 y huella 9e0e08714a84d39a. Con la cadena de fabricante
Prisma64 CPU, la ruta del cargador de Parrot en 0x16ab5 pone a cero RDI.
La función en 0x15810 salta a 0x1586e cuando RDI es cero y omite CPUID
con EAX igual a 1. La ruta para una CPU de familia Intel sí consulta esa
hoja. Se comprobó con objdump en el cargador de la propia ISO.

El quinto programa usa la familia virtual GenuineIntel y anuncia Prisma64 CPU
en la hoja de hipervisor. SHA-256 del ejecutable ARM64
`6a36b5e0d2ba39716e3e8032c381ac66cdf3ec960981a629bd9e15d300bbe203`.

El cargador superó la comprobación de x86-64-baseline. A los 264,93 s,
paso 3 348 541 201, el motor frenó en 0x7ff3d409cfe2 con Unsupported.
Huella 99bd622453cbe2e4. El único segmento ejecutable de los 22 ELF
que coincidió con el desplazamiento de página y los bytes f3 c3 90 66
fue libcrypto.so.3 en 0x28afe2, un retorno cercano con prefijo REP.

La primera prueba de REP RET reprodujo el fallo en el despachador de
cadenas. La corrección envía ambos bytes a la ruta de RET y conserva
RCX y los indicadores. El caso con una pila a caballo entre dos páginas
comprueba que un fallo de lectura conserva RIP y RSP. Para el perfil de
servicios se añadió la revisión de microcódigo virtual cero en 0x8b.
En el quinto arranque el kernel había registrado fallos al limpiar y
leer ese registro.

El sexto ejecutable ARM64 tiene SHA-256
`f49c7df6ad7a554635c60b2bf3b4b3d2921ec5aa429f6597fc5adccf2c3e3e84`.
Ya no aparecieron los errores RDMSR y WRMSR de 0x8b. El kernel sigue
sin encontrar el modelo en su lista de microcódigo. A los 263,74 s
Prisma alcanzó 0x7f9733bb423e, paso 3 355 069 542, huella
cc9a63c7b70ef506. El fallo Unsupported en 66 44 0f df correspondió
a PANDN de libc.so.6, desplazamiento 0xb023e.

El código de retorno y microcódigo en `23ef2814` pasó 655 pruebas Rust
en WSL, 650 con ASan y 311 en Android. Se excluyeron en Android las
13 pruebas de imagen que se ejecutan con los insumos en WSL.

Para el séptimo intento se descompuso PANDN en AND y XOR. El intérprete
de Rust dio los mismos resultados que SSE2 en 128 pares de registros
y 128 lecturas de memoria. La traducción, en cambio, necesitaba cuatro
pares de registros temporales y el backend disponía de tres. La prueba
completa de WSL falló con `too many vector temporaries`. La SM-X910
se detuvo en el mismo paso y con la misma huella a los 265,54 s.
SHA-256 de ese ejecutable ARM64
`3f4ea00e1e88f8500bc984a369a64c6f06d280ca35127c7acbfe06a1d212ed46`.

La corrección representa PANDN con AndNot y emite dos BIC. El caso de
prueba incluye los 15 bytes de libc en 0xb023e que ejecutan PANDN sobre
XMM8 y XMM9 seguidos por PADDB. Para MOVS y STOS sin REP se probó la
secuencia del systemd de la ISO en 0xa9e0. Tras REP STOSQ con RCX a cero,
STOSD y STOSW deben escribir los últimos seis bytes sin alterar RCX.
También se verificaron el sentido inverso y el reintento tras fallo de
página. SHA-256 del octavo programa ARM64
`8f0bb983c2045aaa85a96f61afb1ecbd18565889fdbd12688b6dc5cd7535de85`.

El octavo intento superó PANDN. El PID 1 imprimió
`systemd 257.13-1~deb13u1 running in system mode`,
`Detected virtualization vm-other.` y `Detected architecture x86-64.`.
El gestor inició la configuración de nombre y machine-id. Se vieron
avisos de kmod y libbpf. El fallo fatal fue
`Failed to allocate manager object: No such file or directory`,
seguido de `Freezing execution.`. Se verificó la ruta del ejecutable
del proceso aislado antes de terminarlo con SIGTERM a los 309,33 s.
ADB devolvió 143, registrado como fallo por el script. La última muestra
fue el paso 3 758 096 384. No hubo apagado del invitado.

La validación local de prisma-ir, prisma-backend, prisma-decoder y
prisma-system sumó 830 pruebas Rust, incluidas siete de integración.
Pasaron las 823 pruebas de biblioteca con ASan y detección de fugas.
El core C++ pasó 1 181 casos y 7 674 aserciones sin signal_handler.
Se ejecutaron fmt y Clippy con avisos como errores en WSL y Clippy
para aarch64-linux-android. El APK de laboratorio sigue en 0.80.

En WSL se conservan los registros `sys003c*` en
`~/prisma-logs/F3-WN-019-20261221/`. `sys003cdUnit2` reproduce el fallo
de REP RET. `sys003ceUnit2` registra una importación ausente en la
prueba de referencia y `sys003ceFinalTest` el límite del backend.
Los registros de la tableta y los códigos de salida por intento están en
`%LOCALAPPDATA%/Prisma/diagnostics/SM-X910-20261221/desktop/`.
Los intentos cuarto a octavo se identifican por `sys003cb-systemd1`,
`sys003cc-systemd1`, `sys003cd-systemd1`, `sys003ce-systemd1` y
`sys003cf-systemd1`. Los binarios de la ISO no se incluyen en Git.
La SM-X910 pasó 314 pruebas ARM64 de esta versión, incluida la traducción
de los dos PANDN y PADDB de libc. Se filtraron los 13 casos con imagen
externa. Estas pruebas validaron los cambios de `c6b49f96` y `2da8ba60`.

### Incorporación de systemd-executor

En libsystemd-core-257.so de Parrot, manager_new carga la cadena ubicada
en 0x194a48 desde 0xeecaf. En 0xeecb6 llama a pin_callout_binary con
`/usr/lib/systemd/systemd-executor`. Este archivo no se detecta siguiendo
solo las dependencias ELF. Se extrajo dos veces del mismo medio.
Sus siete dependencias directas ya figuran en el manifiesto y los
22 archivos anteriores coincidieron byte a byte. El ejecutable añadido
mide 150 000 bytes y su SHA-256 es
`7444817ff087099a021e7c4eabefc0f894f48028513a78c207da03572329e136`.

El noveno programa ARM64 tiene SHA-256
`28094b0684671d96f7cd8446616b40ae499a0fd9faf51b8f29b469436c470e07`.
El CPIO ocupa 22 778 368 bytes en 0x8a46000. En caso de congelación
explícita del gestor, la prueba ahora termina con error al observar el
aviso por COM1. El anuncio de PID 1 y la detección de arquitectura
por sí solos no certifican que se ejecuten los servicios.

En la novena ejecución, PID 1 alcanzó prisma.target. El servicio
de comprobación encontró el archivo creado por el primer servicio y
leyó systemd en /proc/1/comm. Se recibió `PRISMA_SYSTEMD_RUNNING`,
después `PRISMA_SERVICE_STOPPED`. Se alcanzó shutdown.target, terminó
sync y systemd-shutdown desmontó los sistemas de archivos. La salida
del servicio sync no encontró el socket del journal y se ignoró el
aviso. También se conservaron los avisos de kmod y libbpf.

Con 3 844 695 580 pasos y 1 876 309 768 traducciones ejecutadas, Linux
escribió `reboot: Power off not available: System halted instead`.
Prisma observó Control(Halted) en 0xffffffff812f1957, huella
6bbf3333fe9a23e7. El validador no contemplaba este texto y devolvió
1 a los 366,20 s. Se conserva el fallo original en
`sys003cg-systemd1.log`, SHA-256
`0b4553dc24c6995067e0b1b67815f2d84b9d4ccb455ce4d2b6e7e560f0c70366`.

El décimo intento mantiene el invitado y cambia la comprobación en
Rust. El validador ahora exige además el desmontaje, la sincronización
posterior, el anuncio de apagado de systemd y la línea final del kernel.
Rechaza una parada con pérdida de salida, errores de la CPU,
marcadores desordenados y texto parcial. SHA-256 del programa ARM64
`1d9060209825de2e98b2ef9bcd80a10c768d75404ed79b177c1ba6b701697edb`.

El décimo arranque en la SM-X910 terminó con código 0 en 366,98 s.
Coincidieron las 16 muestras, la dirección de detención y la huella
final con el intento anterior. El validador informó
`systemd shutdown=HaltWithoutPowerOff dropped=0`. Se conservaron los
archivos `sys003ch-systemd1.log`, `.exit` y `.seconds` en el directorio de
diagnóstico de Windows. SHA-256 del registro
`32220b56b6c6baf1c5c85e88e72c7ab18b34d93b66897092f3349362e0516f66`.
Se eliminó el directorio de ensayo temporal de Android. El APK siguió
en el mismo proceso y se verificaron las copias privadas de vmlinuz y
BusyBox por SHA-256.

Los registros de WSL `sys003chFinal*`, `sys003chCheck` y `sys003chArm*`
cubren fmt, Clippy con avisos como errores, 831 pruebas de Rust, 824
con ASan y detección de fugas y 1 181 del núcleo C++ sin signal_handler.
Pasaron 315 pruebas en la tableta, con 13 casos de imagen externa
filtrados. Ver `sys003ch-abi-system-tests.txt`.

### Cómo repetir el laboratorio de servicios

El [perfil de systemd](../../shell/prisma-system/src/linux/systemd_lab.rs)
usa 160 MiB de RAM invitada, una vCPU y el mismo kernel verificado. El
[manifiesto](../../shell/prisma-system/src/linux/systemd-amd64.tsv) fija
23 ELF de la ISO de Parrot 7.5 amd64, de 20 570 600 bytes en conjunto
desde el noveno intento. Los ocho primeros usaron 22 ELF y 20 420 600
bytes. Se incluyen systemd y systemd-shutdown 257.13-1~deb13u1, el cargador y las
dependencias directas y transitivas encontradas con readelf. Se verificó
la extracción por segunda vez con comparación de bytes. El sistema de
archivos es un ramdisk de diagnóstico con BusyBox de Ubuntu y unidades
de prueba. La sesión omite el disco para aislar el arranque de servicios.

El [extractor](../../tools/android/parrot/tests/extract-systemd-lab.sh)
lee el SquashFS con unsquashfs desde el byte 18 188 288 de la ISO
verificada. Las dos extensiones ISO9660 de filesystem.squashfs son
contiguas. Usa un hilo y comprueba el tamaño y SHA-256 de cada archivo.
La tableta comprueba de nuevo las huellas antes de ejecutar código.

```bash
work=$(mktemp -d)
bash tools/android/parrot/tests/extract-systemd-lab.sh "$iso" "$work/systemd"
scripts/prisma-local-run.sh systemd-boot cargo +stable build --locked --offline \
  --manifest-path shell/Cargo.toml -p prisma-system --release \
  --target aarch64-linux-android --example systemd_boot
```

Transferir los 23 archivos, vmlinuz, busybox y systemd_boot a una carpeta
temporal nueva de modo 0700 en la tableta. Dar permiso de ejecución solo
al programa ARM64. En ese directorio ejecutar `./systemd_boot .`.
En WSL usar PRISMA_LAB_SYSTEMD para la ruta de los 22 archivos,
PRISMA_LAB_VMLINUZ y PRISMA_LAB_BUSYBOX para verificar el montaje del
ramdisk y el mapa E820 en la prueba local.

### Primeros tres arranques del laboratorio de servicios

En la SM-X910 el primer arranque alcanzó `PRISMA_SYSTEMD_EXEC pid=1`.
Es el mensaje del shell antes de exec. A los 239,04 s Prisma se detuvo
con Unsupported en 0x7f226a27feab, paso 3 256 297 563, huella
81642c2b7ad23ba2. Los bytes 0f 31 80 25 corresponden a RDTSC y el
inicio de AND en ld-linux-x86-64.so.2, desplazamiento 0x1deab.
El primer binario ARM64 dio
`cba44bb4e6d1008e04fbb4a0d3faf435d1143e0f547e517f88b3583fb38f2d3d`.

Con RDTSC y la comprobación de CR4.TSD de `7457c114`, la orden de
apagado se solicita al terminar el servicio de comprobación. La unidad
de arranque permanece activa hasta ejecutar su ExecStop. El último
servicio exige shutdown.target, ejecuta sync y solicita el apagado.
El segundo programa ARM64 tuvo SHA-256
`dfcb0902ca6d3b9fcb5b65787bebc38beaf3824382a26151b99a08b56da5b8e8`.

Este segundo intento superó la lectura del contador. El cargador
se detuvo en 0x7ff91bf522e1 al llegar a MOVHLPS xmm6,xmm3, bytes
0f 12 f3 en el desplazamiento 0x82e1. Tras 238,97 s se habían ejecutado
3 253 734 338 pasos, huella 8e0bbedd4c98012b. Cada arranque puede
cambiar la ubicación de las bibliotecas del usuario. La identificación
usa el desplazamiento dentro de la página y los bytes de los segmentos
ejecutables de los ELF verificados.

El tercer intento empleó el [decodificador](../../shell/prisma-decoder/src/decode.rs)
con MOVHLPS entre registros y MOVLPS desde memoria.
SHA-256 del programa ARM64
`e932b5d04ca7013793dc7865c6155003cf01049a8eefe3e57f9de6e5eb3030e0`.

MOVHLPS se ejecutó en la SM-X910. Al cabo de 242,55 s la consola
anunció `/lib/x86_64-linux-gnu/libc.so.6: CPU ISA level is lower than required`.
Al salir PID 1 con 127, Linux terminó en GuestPanic con código
0x00007f00, paso 3 259 677 142 y huella 13579efa80f397d2.
readelf identifica x86-64-baseline en la libc verificada. La
[comprobación de glibc](https://codebrowser.dev/glibc/glibc/sysdeps/x86/get-isa-level.h.html)
incluye CMOV, CX8 y MMX. Prisma todavía no anunciaba estas capacidades
en el tercer intento. Se conserva ese perfil como control.

Pasaron 316 pruebas de biblioteca y cinco de integración del decodificador,
325 del motor de sistema y 1 181 del core con 7 674 aserciones sin
signal_handler. Se repitieron las 641 pruebas de biblioteca Rust con
ASan y detección de fugas. La SM-X910 pasó 304 pruebas de biblioteca
ARM64, con 13 casos verified_lab_image filtrados. El ensayo del cargador
se ejecutó aparte. El APK instalado sigue en 0.80-lab.

## Disco del invitado · paso 3.6

Se verificó el [controlador Rust](../../shell/prisma-system/src/virtio.rs)
en la SM-X910 con el [programa de arranque](../../shell/prisma-system/examples/disk_boot.rs)
fuera del APK. El perfil usa una vCPU, 96 MiB y el kernel amd64 de Parrot
7.2.11+parrot7.1-amd64. El ramdisk de diagnóstico de 5 817 344 bytes en
`0x5a73000` contiene BusyBox amd64 de Ubuntu y los cinco módulos del
initrd de la ISO. No se inicia el entorno Live en esta prueba.

Linux encontró la función 00:01.0, asignó BAR0 en 0xc000 a 0xc03f
y activó virtio-pci. El módulo virtio_blk anunció una cola y 32 768
sectores de 512 bytes. Ext4 montó /dev/vda en /mnt con escritura y diario
ordenado. El primer proceso comprobó /proof.txt, creó /guest.txt, ejecutó
sync y desmontó. Un proceso nuevo inició otra máquina sin restaurar RAM,
leyó ambos archivos y desmontó el mismo volumen. El host detuvo cada
traza al recibir la línea completa por COM1 y cerró el disco. El motivo
interno `Cancelled` indica esta parada solicitada por el observador.
El apagado ordenado del sistema corresponde al paso 3.7.

| Sesión | Pasos | Huella de control | Segundos |
| --- | --- | --- | --- |
| PRISMA_DISK_WRITTEN | 4 503 896 064 | f5b2ebba36b75725 | 316,71 |
| PRISMA_DISK_REOPENED | 4 503 961 600 | 2566a5e1ac89f5d3 | 319,80 |

El primer binario ARM64 tuvo SHA-256
`05557be77042fa8069043f8b6dd2f8ba5dd03b472d6caff990c33086cb2a9a75`.
Tras corregir dos avisos de Clippy se usó
`2321660e2fa2bc518e9bdacc8361ab495c92aea33a328b6597b12ad30b9ef853`.
El volumen ext4 tras la escritura dio
`6f48349720267a707bfe5974255c58bb3e8079164f70660b2a055037252b87e9`.
Tras la recuperación dio
`eb1002785dc29cbc16218ef69bbd1b5a8fc87a96c24e3cb060ce249f46da6b25`.
El montaje modifica metadatos. En ambos casos se validaron los archivos
por contenido y las cinco fases de e2fsck sin montar en el host.

### Reproducción sobre un directorio temporal exclusivo

Usar el kernel, initrd y BusyBox verificados. El
[extractor](../../tools/android/parrot/tests/extract-disk-modules.sh)
solo acepta el initrd identificado más abajo. Necesita GNU dd, cpio y xz
en Ubuntu. Compilar en serie con el NDK del proyecto.

```bash
work=$(mktemp -d)
bash tools/android/parrot/tests/extract-disk-modules.sh "$initrd" "$work/modules"
bash tools/android/parrot/tests/make-block-lab.sh "$work/disk"
scripts/prisma-local-run.sh disk-boot cargo +stable build --locked --offline \
  --manifest-path shell/Cargo.toml -p prisma-system --release \
  --target aarch64-linux-android --example block_lab --example disk_boot
```

En una carpeta nueva de modo 0700 en /data/local/tmp, transferir los dos
ejecutables ARM64, los cinco archivos .ko, source.ext4, vmlinuz y busybox.
Verificar SHA-256 y dar modo 0700 solo a los dos ejecutables del host.
Ejecutar los siguientes comandos en esa carpeta en la tableta.

```sh
./block_lab import .
./disk_boot write .
./disk_boot reopen .
```

Después de cada ejecución recuperar prisma-guest.disk en una ruta local
nueva, comprobar el hash de transferencia y verificar en WSL.

```bash
tail -c +513 "$disk" > "$work/check.ext4"
e2fsck -fn "$work/check.ext4"
debugfs -R 'cat /proof.txt' "$work/check.ext4" | cmp "$work/disk/root/proof.txt" -
debugfs -R 'cat /guest.txt' "$work/check.ext4" | cmp <(printf 'Prisma amd64 persisted\n') -
```

En WSL pasaron 318 pruebas de prisma-system, las mismas 318 con ASan
y detección de fugas y 1 181 pruebas del core con 7 674 aserciones
sin la familia signal_handler. En la SM-X910 pasaron 298 pruebas
del binario de pruebas ARM64, sin los casos verified_lab_image que
dependen de rutas de laboratorio. La consola 0.80 no recibió cambios.

## Ensayo previo de almacenamiento de bloques en Rust

El [módulo de sectores](../../shell/prisma-system/src/block.rs)
de `f40d090e` se probó en Ubuntu 22.04 y en Android ARM64 en la SM-X910.
Se usó el [programa de prueba](../../shell/prisma-system/examples/block_lab.rs)
fuera del APK. La consola del APK 0.80 sigue usando el ramdisk temporal.

El ensayo creó un ext4 de 16 MiB con `/proof.txt`. Un proceso leyó
32 768 sectores desde un medio de solo lectura y los escribió en
el archivo de disco, lo sincronizó y lo cerró. Un segundo proceso volvió
a abrirlo y comprobó cada bloque de 64 KiB contra la fuente al exportarlo.
La imagen recuperada en ambos sistemas coincidió byte por byte con la
entrada. Tras recuperar la copia de Android, `e2fsck -fn` completó sus
cinco pasadas. `debugfs` leyó `Prisma ext4 round trip` y se comparó
el contenido de `/proof.txt` con el original, incluido el salto de línea.
Se retiraron del directorio temporal de la tableta el ejecutable, la
entrada, el disco y la copia.

La imagen fuente de esta ejecución tuvo SHA-256
`8217d5e018a9ac38e46f6ec95c6753dd9405c8fe68b742825bb53690eb8a95d4`.
Cada ejecución puede generar UUID y fechas diferentes. Comparar siempre
con el original de la misma ejecución. El programa ARM64 tuvo SHA-256
`f6f2b1895b6edab69bc5087175d1aab9aecfb2dbda183d35cbf6511e159460db`.

Para reproducir en WSL, desde la raíz del repositorio nativo, usar una
carpeta de ensayo nueva en cada prueba. Ejecutar con el control local de
recursos del repositorio. La creación del sistema de archivos requiere
las utilidades de e2fsprogs.

```bash
work=$(mktemp -d)
lab="$work/test"
bash tools/android/parrot/tests/make-block-lab.sh "$lab"
scripts/prisma-local-run.sh disk-lab cargo +stable build --locked --offline \
  --manifest-path shell/Cargo.toml -p prisma-system --example block_lab
bin=shell/target/debug/examples/block_lab
"$bin" import "$lab"
"$bin" export "$lab"
cmp "$lab/source.ext4" "$lab/recovered.ext4"
e2fsck -fn "$lab/recovered.ext4"
debugfs -R 'cat /proof.txt' "$lab/recovered.ext4" | cmp "$lab/root/proof.txt" -
```

En Android se utilizó el mismo ejemplo con el destino
`aarch64-linux-android` en release y una carpeta de prueba exclusiva
del usuario shell en `/data/local/tmp`. El directorio privado de la
aplicación, la ISO y los datos ARM64 quedaron fuera de la prueba.
Este ensayo inicial solo verificaba el archivo desde Android. La prueba
del paso 3.6 descrita arriba cubre el montaje y la lectura desde Linux.

El kernel y los módulos virtio_blk, virtio_mmio, ext4, crc16,
mbcache y jbd2 de la ISO comparten la versión 7.2.11+parrot7.1-amd64.
`virtio_blk` no declaró dependencias de otros módulos y `virtio_mmio`
no anunció el parámetro device en los metadatos examinados. Por ello se eligió PCI para el paso 3.6.

En Android la primera ejecución se detuvo al preparar un enlace
duro porque el usuario shell recibió EACCES. Esa prueba se conserva en
Linux. La segunda ejecución en la SM-X910 permitió reproducir una
apertura indebida de un enlace simbólico. Tras la corrección de la
[constante del sistema](../rfc/0024-system-cpu-probe.md) se repitieron
las pruebas de permisos, enlaces simbólicos, cabeceras alteradas y
truncadas, exclusión entre procesos, cierres, límites, lectura y escritura.
Las 313 pruebas de sistema en WSL pasaron, también con ASan y detección
de fugas. En Android pasaron 293 pruebas sin imagen externa. Se repitió
la prueba ext4 con los dos ejecutables corregidos.

El registro `sys003bwLint1` conserva la comprobación manual de múltiplos
de 512 que objetó Clippy. Se corrigió con is_multiple_of. En WSL quedan
`sys003bwArm4`, `sys003bwArmLint4`, `sys003bx*` y los primeros ensayos
en `~/prisma-logs/F3-WN-019-20261221/`. En Windows se conservan
`sys003bw-system-tests.txt`, `sys003bw-rerun-system-tests.txt` y
`sys003bw-abi-system-tests.txt` en orden cronológico, junto a
`sys003bx-recovered.ext4`, en
`%LOCALAPPDATA%/Prisma/diagnostics/SM-X910-20261221/desktop/`.

## Procesos amd64 y memoria de la consola · APK 0.80-lab

El motor Rust de Prisma de `503d8940` ejecutó el kernel de Parrot y la consola
BusyBox de diagnóstico en la SM-X910. Se conservan el CPIO, los 96 MiB,
la vCPU única, las rutas de entrada y los archivos descritos en 0.79.
La versión 0.80 corrige la detención en MOVSD en 0x590062. El
[alcance de SSE2](../rfc/0024-system-cpu-probe.md) incluye el cálculo
del intervalo de espera de BusyBox. El ensayo del ELF prepara los registros
de los bloques seleccionados y se detiene antes de llamar a la función
de espera. La ejecución completa de `sleep` se verificó por separado
desde el teclado de la aplicación.

El primer arranque devolvió `x86_64` a `uname -m`. Se confirmó que
`/tmp/prisma80` no existía, se escribió el resultado de 700 + 89 y se
leyó 789. La espera de un hijo con `exit 7` devolvió 7. La tubería
`echo prisma | wc -c` contó siete bytes y `sleep 1` terminó en 0.

El segundo arranque ocurrió en el mismo proceso Android, PID 27884.
La consola volvió a mostrar `PID=1` y se confirmó que el archivo
temporal anterior había desaparecido. El PID 100, ya identificado
como sleep en procfs, recibió SIGTERM y produjo `kill=0 term=143`.
El PID 103 recibió SIGKILL y produjo `kill=0 term=137`. En la prueba
de dos hijos concurrentes se esperó primero al segundo hijo y luego
al primero. El resultado fue `a=17 b=23`. La variable x de una subshell
cambió a 42 y el padre conservó el 7 original. Se verificó el cálculo
de una huella SHA-256 desde el invitado sobre la misma entrada que en WSL.

Las primeras muestras con prompt fueron a los 257 y 260 segundos de
los dos arranques. En la primera se habían completado 3 415 998 464
pasos, de los cuales 1 686 236 049 usaron el JIT. El promedio fue
13,29 millones de pasos por segundo y una fracción del 49,36 % con JIT.
La segunda registró 3 387 555 840 pasos y 1 669 597 385 con JIT.
Estas medidas incluyen el inicio de la consola y el intervalo de muestreo.
La velocidad y la latencia del futuro escritorio siguen sin medirse.

| Sesión | Pasos al detener | IRQ4 | PSS abierta y cerrada en KiB |
| --- | --- | --- | --- |
| 1 | 5 289 213 952 | 740 | 325 154 y 155 134 |
| 2 | 8 500 543 488 | 4 416 | 371 587 y 166 965 |

Las dos sesiones finalizaron desde **Detener** y **Cerrar**. No hubo
bytes omitidos en COM1. Los mapeos bajaron de 2 978 a 2 793 y de
2 986 a 2 798 respectivamente. Los descriptores bajaron de 215 a 179
en ambos casos y los hilos de 29 a 28 y de 30 a 29. En la segunda
sesión el proceso permaneció en Android por más de 17 minutos desde
el inicio del kernel. Son muestras de proceso. La cancelación libera
la máquina, pero no acredita aún un apagado y reinicio solicitado
por Linux ni recuperación después de que Android mate la aplicación.

Los SHA-256 de los informes de las sesiones 1 y 2 son
`4b24b55e6d49bdf370e9eb1e21f88684c29e15be970e307bb22fe898e5827616`
y `54784ff90c8e9116744d3d7654add187b016dbff21e10735d6268f07bae7dab9`.

### Verificación de procesos desde la terminal de Prisma

En una consola de laboratorio recién iniciada comprobar con órdenes
separadas que el PID es positivo y que su nombre en procfs es
`sleep`. Solo entonces terminar el hijo propio y recoger su estado.

```sh
/bin/sleep 3600 & p=$!; echo pid=$p
cat /proc/$p/comm
kill -TERM $p; k=$?; wait $p; echo kill=$k term=$?
```

La prueba inicial que enviaba TERM en la misma línea que el arranque
de `sleep 120` dejó de detenerse en MOVSD, pero devolvió `signal=0`.
Al repetir con 3600 segundos, el PID 107 aceptó la señal y la espera
siguió pendiente al cancelar la sesión. Con una terminal interactiva
de BusyBox en WSL y un enlace `sleep` al mismo ejecutable, tres
intentos de señal inmediata dieron 0 y tres tras el inicio del hijo
dieron 143. La prueba inmediata depende de cuándo ejecuta el hijo su
programa. El código de salida de `kill` por sí solo no demuestra que
el hijo haya terminado.

### Prueba de memoria entre procesos

El [programa Rust](../../tools/android/parrot/tests/guest_ipc.rs)
amd64 no requiere libc. Ejecuta mmap anónimo dos veces, escribe en
ambas páginas y crea un hijo. El hijo verifica el contenido inicial,
escribe 37 en la privada y 41 en la compartida y termina con 23.
El padre comprueba con wait4 el PID y el estado del hijo, el 41
compartido y el 13 original de la página privada. El dueño de cada
página ejecuta munmap al salir del ámbito en cada proceso.

Ejecutar en el repositorio nativo de Ubuntu 22.04 con el BusyBox
verificado y la herramienta estable de Rust.

```bash
scripts/prisma-local-run.sh ipc bash tools/android/parrot/tests/check-guest-ipc.sh
```

El [script](../../tools/android/parrot/tests/check-guest-ipc.sh)
comprueba localmente el ejecutable, comprime una copia y muestra las
órdenes para reconstruirla en la consola temporal de Prisma. Introducir
una línea cada vez, esperar el indicador y detenerse ante cualquier
error. Comprobar que la huella SHA-256 de `ipc` en el invitado coincide
con la impresa en WSL antes de introducir la última línea. El resultado
esperado es `ipc=0`. El archivo se pierde al detener la máquina.
El arranque normal no requiere este programa ni el equipo de desarrollo.

El ELF estático de 1 624 bytes generado con rustc 1.100.0
dio SHA-256 `b75fb34e70d3fb73a21b2ca64c11baa236dc55d34ddd80f66b9a85edd9e29263`.
La terminal de WSL completó 32 repeticiones consecutivas. En una prueba
adicional `strace` registró dos llamadas munmap correctas por proceso.
En tres copias de control se modificó el retorno del hijo, se convirtió
la página compartida en privada o se convirtió la privada en compartida.
Los códigos obtenidos fueron 15, 16 y 17 respectivamente. Las copias
de control se quedaron en WSL.

La SM-X910 reconstruyó el mismo ELF desde la consola y devolvió
la misma huella con BusyBox. La primera ejecución devolvió `ipc=0`.
En la misma sesión se ejecutó este bucle. El contador llegó a 32.
Código de la prueba en `d7c5f5e2`.

```sh
i=0; while test $i -lt 32; do ./ipc || break; i=$((i+1)); done; echo count=$i
```

### Controles de la versión 0.80

El APK instalado dio SHA-256
`c34c7d36d4f3128ed7eb6e2b1e92d6208f8c714bedf1c48ad004c757ab2e464f`.
Los SHA-256 del kernel, BusyBox y el marcador del entorno ARM64
coincidieron antes y después. El CPIO de 2 198 528 bytes retuvo
`6c1ba3538bb335e296c1517579490c76d9deed1e4a979e93ec456b20e203391d`.
El intérprete de WSL repitió los recorridos `4647dd41eda230d9`
con ramdisk y `e3ff6dca512ceef7` sin él. El segundo exige el pánico
VFS esperado. Las instrucciones de reproducción figuran en el apartado
de 0.79.

En WSL se ejecutaron en serie formato, Clippy, 306 pruebas de sistema
en las tandas corta y larga, 315 del decodificador y cinco de integración,
153 del backend y dos de integración, ASan con detección de fugas, 22
pruebas de las herramientas Android y 1 188 de CTest. La tanda larga
duró 1 174,33 segundos. En la SM-X910 pasaron 287 pruebas ARM64 sin
imagen externa y ocho sobre el ELF real de BusyBox. Los registros
`sys001bv*`, `sys001iEntryBV` y `fluidSys001bv` están en
`~/prisma-logs/F3-WN-019-20261221/`. El inventario del medio y los
controles de la terminal de WSL están en la subcarpeta `desktop/`.
En Windows se conservan informes y capturas `sys001bv_login*`,
`sys001bv_ipc-*` y muestras `sys001bv-login*-resources.txt` en
`%LOCALAPPDATA%/Prisma/diagnostics/SM-X910-20261221/desktop/`.

### Medio oficial y controladores de almacenamiento

La segunda lectura de `Parrot-security-7.5_amd64.iso` dio
`37336807e077fa709fb4d8db75ada9dce0316b64e0badb046d21e0e99c369f97`
sobre los 7 772 276 736 bytes. Coincide con el registro de la lista
firmada del [handoff](PRISMA-PARROT-X86-SM-X910.md).
7-Zip avisó de 6 299 648 bytes al final del volumen ISO y extrajo
`live/initrd.img` en una carpeta local de diagnóstico. La imagen
de 238 509 386 bytes tiene SHA-256
`afd3add7e806b7828bcc9ba228e59eac377560fdca6a2e0f7330c835d4fc9eac`.
El inventario encontró tres archivos CPIO iniciales y otro comprimido
con Zstandard desde el desplazamiento 72 855 040. Solo el contenido de
este último ocupa 362 457 812 bytes. El perfil de 96 MiB es insuficiente
incluso para alojar ese initrd sin extraer.

`modules.builtin` registra virtio, virtio_ring y virtio_pci. El
ramdisk contiene virtio_blk.ko.xz, virtio_mmio.ko.xz, ext4.ko.xz,
squashfs.ko.xz y loop.ko.xz. Según `modules.dep`, ext4 necesita crc16,
mbcache y jbd2. La copia de laboratorio se mantiene fuera de Git.
El ensayo de 3.6 usa este inventario para construir el ramdisk reducido.

## Consola interactiva y reinicio de la máquina · APK 0.79-lab

Código `70ca791b` en la SM-X910 con Android 17, 11 454 080 KiB
de RAM visible y pantalla de 2960 × 1848 en horizontal. El kernel
recibe 96 MiB y una vCPU de Prisma. La aplicación usa JNI para ejecutar
el motor Rust en un hilo local. No se ejecuta un emulador adicional.
ADB envió pulsaciones y leyó la interfaz, sin ejecutar las órdenes
del invitado en una shell del anfitrión.

Para repetir, abrir **Kernel amd64**, esperar el resultado breve
y pulsar **Iniciar consola amd64**. Al recibir el indicador de la shell,
escribir las órdenes y alternar Enter y **Enviar**. Para concluir, pulsar
**Detener** y **Cerrar**. La [guía del APK](../../tools/android/parrot/README.md)
indica qué archivos se requieren en el almacenamiento privado.

Se hicieron tres arranques en el mismo proceso de Android. La primera
muestra de la consola apareció a los 4 min 16 s en las tres repeticiones.
La lectura de la interfaz fue periódica, así que los tiempos acotan la espera observada. No miden
la latencia de una tecla. Se verificó el orden de las respuestas de
COM1 y la vuelta al indicador sin bytes omitidos. La vista muestra las
últimas ocho filas, omite la consulta de cursor y conserva el informe
de diagnóstico aparte. El segundo y tercer arranque parten de RAM nueva.

| Sesión | Órdenes y resultados observados |
| --- | --- |
| 1 | `uname -m` devolvió `x86_64` antes y después del límite de diagnóstico. La suma dio 42, el nombre del proceso inicial fue `sh` y se leyeron `uname -r` y `/proc/version`. |
| 2 | Arquitectura `x86_64`, producto 111 × 22 igual a 2442 y `/proc/uptime` con valores 146.33 y 119.90. |
| 3 | Arquitectura `x86_64`, producto 222 × 33 igual a 7326 y proceso inicial `sh`. |

La tercera sesión probó además `sh -c "exit 7" & wait $!; echo rc=$?`.
La respuesta fue `rc=7`. La siguiente orden lanzó un hijo con `sleep 120`
para probar SIGTERM y wait. Se detuvo al guardar XMM1 en RSP+8 mediante
MOVSD en 0x590062. El tercer informe se llama `sys001bu_login3-signal.txt`.
La interrupción de esta prueba dejó la señal y la escritura en /tmp
sin verificar en 0.79.

El momento de cada orden y de la cancelación lo decide el operador.
Los recuentos de sesiones interactivas son evidencia de esas sesiones.
El diagnóstico sin entrada fija 4 294 967 295 pasos,
25 IRQ4, el indicador de ash y la huella `4647dd41eda230d9`. El control
sin ramdisk exige el pánico VFS en 2 002 978 913, una IRQ4 y la huella
`e3ff6dca512ceef7`. Se comprobaron ambos resultados en el intérprete
de WSL y se compararon con los arranques de 0.78 en ARM64.

| Sesión | Pasos al detener | IRQ4 | PSS abierta y cerrada en KiB |
| --- | --- | --- | --- |
| 1 | 4 412 735 488 | 221 | 323 492 y 169 074 |
| 2 | 4 109 172 736 | 132 | 315 791 y 167 649 |
| 3 | 4 160 169 590 | 343 | 316 042 y 159 097 |

Se observaron 29 hilos con la consola y 28 después de cerrar. Tras
las tres salidas había 179, 180 y 180 descriptores respectivamente.
En la tercera sesión la PSS fue 300 353 KiB justo después del cierre
y 159 097 KiB unos diez segundos más tarde. Se muestra esa última
lectura en la tabla.
Son mediciones puntuales en el proceso de la aplicación. Quedan
pendientes sesiones prolongadas, recuperación tras interrupciones
del sistema y persistencia del disco. No hay escritorio amd64 en esta
prueba y el initramfs se descarta al cerrar.

| Artefacto | SHA-256 |
| --- | --- |
| APK instalado | `663d0f088049b9e19547c149e6b8e4c05d8226a84973e723ad213a4b2a0d8cf8` |
| Kernel | `a3fbe888297f0f4fcb961bd124e41f429b232f7095f17af75f2690532052a606` |
| BusyBox | `b3c1009e1b5c927e537487c80639cdf404f69e3eb49371d9be5d841672be3ff9` |
| Informe de la sesión 1 | `7b64b3b77159cafc6057820665e09a2632987b83120c6c88e052ad412f62f140` |
| Informe de la sesión 2 | `d89b0db92f867d24ac24a12798d9bc8eb9b3ab44480b7bc2bd36d25fe53c3cac` |
| Informe de la sesión 3 | `62e9e89a78b89e1132a4fe61e17df25ab878da5ac6cce543a889f9656eb79df7` |

En Ubuntu 22.04 se ejecutaron en serie formato, Clippy, pruebas de
Rust, compilación para Android y ASan con detección de fugas. Pasaron
300 pruebas de sistema tanto en la tanda corta como en la larga, 315 del
decodificador y cinco de integración, 153 del backend y dos de integración,
22 de Android y 1 188 de CTest. En ARM64 pasaron 282 pruebas sin imagen
y siete sobre el ELF real de BusyBox. Se verificaron las tres pruebas
breves del APK. Los controles locales de esta versión terminaron con
código cero. Registros `sys001bu*`, `sys001iEntryBU` y `fluidSys001bu`
en `~/prisma-logs/F3-WN-019-20261221/`. En Windows, informes y capturas
`sys001bu_login*-final.txt`, `sys001bu_login*-results.png` y muestras
`sys001bu-login*-resources.txt` en
`%LOCALAPPDATA%/Prisma/diagnostics/SM-X910-20261221/desktop/`.

La primera ejecución fallida de 0.78 se conserva junto a estos controles.
La prueba que fijaba la huella anterior a IRQ4 se actualizó solo tras
observar el mismo valor nuevo en la tableta y el intérprete de WSL.

### Reproducción del ensayo de CPU

Desde el árbol nativo de WSL, usar como entradas el kernel de la ISO
aprobada y el BusyBox estático verificado. El ensayo largo requiere un
anfitrión de 64 bits. Comprobar antes el límite de memoria comprometida y
que no haya otro build activo. Ejecutar en serie con los registros locales.

```bash
export PRISMA_LAB_VMLINUZ="$HOME/prisma-logs/F3-WN-019-20261221/desktop/parrot-7.5.vmlinuz"
export PRISMA_LAB_BUSYBOX=/bin/busybox
export PRISMA_LAB_STEPS=4294967295 PRISMA_LAB_INIT_STEPS=4294967295
cargo +stable test --release --locked --offline --manifest-path shell/Cargo.toml \
  -p prisma-system --lib -- --nocapture --test-threads=4
unset PRISMA_LAB_STEPS PRISMA_LAB_INIT_STEPS
```

Si faltan las variables de imagen, las pruebas de laboratorio pueden
regresar sin ejecutar Linux. Confirmar la presencia de `INITRAMFS`,
`HOST IR Report` e `INIT IR Report` en el registro y contrastar las
huellas de la tabla. Las pruebas del JIT en la tableta requieren el APK
ARM64 y los dos archivos en el almacenamiento privado del paquete.

## Primera consola interactiva amd64 de Prisma · APK 0.78-lab

El JIT ARM64 de Prisma ejecutó el kernel amd64 de la ISO de Parrot
7.5 y el BusyBox amd64 del initramfs de diagnóstico en una sola máquina.
El controlador 16550A pudo continuar la salida después de los primeros
16 bytes de uname. La consola mostró `x86_64 GNU/Linux` y el indicador
`prisma # `. En el APK se habilitó el campo de entrada de Android.

En la sesión iniciada con **Iniciar consola amd64** se enviaron cinco
órdenes con el teclado de la aplicación mediante ADB. Android recibió
las pulsaciones. El invitado recibió los bytes por COM1.

| Orden | Respuesta del invitado |
| --- | --- |
| `uname -m` | `x86_64` |
| `echo $((40+2))` | `42` |
| `cat /proc/1/comm` | `sh` |
| `cat /proc/version` | Comienza con `Linux version 7.2.11+parrot7.1-amd64` |
| `echo $((327*19))` | `6213` tras el límite de la prueba de diagnóstico |

Se pulsó **Detener** en el paso 4 492 099 584. El informe conserva
215 interrupciones de COM1 y cero bytes omitidos. La sesión es
temporal. El kernel y el intérprete son programas x86-64. Se usó
BusyBox estático de Ubuntu, sin el sistema de archivos de Parrot ni
su cargador de arranque. Los ensayos posteriores recrearon la máquina.

El informe `sys001bt_login-final.txt` tiene SHA-256
`7b2b2abf7ce2628b2ecf1d5ed879149523fb66d82ddb1d18da11fcd300b9db5c`.
Las capturas son `sys001bt_login-found.png`, `sys001bt_uname.png`,
`sys001bt_math.png` y `sys001bt_late-kb.png`. El sondeo de la interfaz
con UI Automator falló durante las actualizaciones de 100 ms. Se usaron
capturas y controles visibles de la aplicación para operar la consola.
La tabla siguiente corresponde al diagnóstico sin entrada.

| Ruta | Pasos | Huella de RIP y registros | IRQ0 |
| --- | --- | --- | --- |
| Con initramfs | 4 294 967 295 | `4647dd41eda230d9` | 150 199 |
| Sin ramdisk | 2 002 978 913 | `e3ff6dca512ceef7` | 2 471 |

| Ruta | JIT ARM64 | Aciertos JIT | Reutilizaciones de IR |
| --- | --- | --- | --- |
| Con initramfs | 2 071 126 244 | 2 066 260 032 | 3 673 826 927 |
| Sin ramdisk | 918 423 937 | 915 643 841 | 1 818 456 770 |

El perfil con initramfs entregó 25 IRQ4 y el control sin ramdisk una.
La nueva primera interrupción cambió la huella a partir de la apertura
del puerto por Linux. El ensayo ARM64 `sys001btProbe-path.txt` conservó
las direcciones de las instrucciones y el estado de la huella del recorrido en
puntos concretos. El intérprete comprobó la misma secuencia hasta el
retorno a modo usuario. En el XML de ADB un punto sustituye al carácter
ESC de la consulta de posición del cursor. Al comparar COM1 se verificó
esa transformación concreta.

El primer ensayo de la UART (`sys001btEntry1`, salida 101) confundió
la línea 4 con el vector 12 del PIC al reinicio. El segundo programa
la base 0x30 de Linux y comprueba el vector 0x34. En `sys001iEntryBT`
el control sin disco conservaba el recuento anterior a la primera IRQ4.
Se retuvo el fallo con salida 101 y se comprobó por separado el nuevo
paso de la misma parada VFS. Se repitió el control en 0.79.

En las tres repeticiones sin entrada se muestrearon 20 vistas de COM1
por arranque. En el control sin raíz se obtuvieron nueve. Se cotejaron
228 líneas con el informe de salida. Las velocidades medias por tramo
fueron 12,169, 12,164 y 12,207 millones de pasos por segundo. Se midió
desde el segundo 4 hasta los segundos 346, 347 y 344 respectivamente.
El JIT cubrió el 48,61 %, 48,54 % y 48,68 % de esos pasos. Es una tasa
de ejecución de CPU, sin medición de cuadros ni de latencia gráfica.

En el mismo proceso Android se midió la memoria proporcional (PSS) con dumpsys
y de hilos y descriptores en procfs. En las dos salidas bajó en uno
el número de hilos y se mantuvo el de descriptores. Los mapas incluyen
también el entorno Android y fluctúan. Las dos muestras de salida
son insuficientes para excluir fugas en sesiones prolongadas.

| Muestra | PSS en KiB | Hilos | Descriptores |
| --- | --- | --- | --- |
| Segundo arranque | 300 988 | 29 | 206 |
| Tras la salida | 171 817 | 28 | 206 |
| Tercer arranque | 302 369 | 30 | 206 |
| Tras la salida | 172 055 | 29 | 206 |

Registros `sys001bt-init{2,3}-{t2,post}-resources.txt`.

### Validación de 0.78

| Artefacto | SHA-256 |
| --- | --- |
| APK instalado | `fdedb4f8bccac15ffcf808b69c4f2212cb4575604fe21a48ec807fa6fb6f3bfa` |
| Informe con initramfs | `2810dcbd22ed4133253911f8110bad0ab0cea1a7a628ad6b17459543ad2f7f3c` |
| Informe sin ramdisk | `021b31700115229622842aba2f5fb81931c121b78254bbc1a583d9dfaa3113b3` |

Se cotejaron tres ejecuciones con initramfs, una sin ramdisk, cinco
pruebas cortas y tres controles de CPU en la SM-X910. El intérprete
de WSL reprodujo los pasos, huellas, interrupciones, barreras, parada
y COM1 de ambas rutas, con 15 434 y 14 801 caracteres respectivamente.

En la tanda corta pasaron 298 pruebas en WSL y 280 en ARM64. Se excluyeron
once pruebas de imagen del primer grupo ARM64. Pasaron por separado
las siete que requieren el ELF estático de BusyBox. El APK ejecutó
ambos arranques. Pasaron 153 pruebas del backend y dos de
integración, 315 del decodificador y cinco de integración, formato,
Clippy en ambos destinos, ASan con detección de fugas, 22 pruebas de
Android y 1 188 de CTest. Registros `sys001bt*`, `sys001iEntryBT`,
`fluidSys001bt`. Capturas `sys001bt_init-tail.png` y `sys001bt_ex-tail.png`.

## El script de inicio escribe su PID por COM1 · APK 0.77-lab

Tras los cambios SIMD la versión 0.76 superó PCMPEQD en 0x4edd5c.
Se detuvo en RDSSPQ en 0x4142a9 tras 3 188 661 508 instrucciones.
En tres arranques en la SM-X910 se obtuvo la huella `9bd09dbe2ad43adc`.
En 0.77 BusyBox pudo continuar y el script de la imagen de diagnóstico
imprimió `PID=1`. Es la comprobación de 3.3 con el vmlinuz de Parrot
y un initramfs propio. Aún falta el sistema de archivos de la ISO.

| Ruta | Pasos | Huella de RIP y registros | IRQ0 |
| --- | --- | --- | --- |
| Con initramfs | 4 294 967 295 | `b7a3497469bf8ee8` | 147 360 |
| Sin ramdisk | 2 002 978 912 | `46911bb20dc555e9` | 2 471 |

| Ruta | JIT ARM64 | Aciertos JIT | Reutilizaciones de IR |
| --- | --- | --- | --- |
| Con initramfs | 2 071 527 843 | 2 065 290 011 | 3 677 289 052 |
| Sin ramdisk | 918 424 149 | 915 477 964 | 1 818 432 060 |

La consola mostró `Linux (none) 7.2`. Son los primeros 16 bytes de la
línea de uname. Más tarde Linux escribió su propio mensaje sobre el
generador aleatorio. Se alcanzó el límite con RIP 0xffffffff813be3cd.
No apareció el indicador de la shell. La UART solo señalaba recepción.

El primer ensayo largo de 0.76 (`sys001iEntryBR`, salida 101) paró en
el paso 1 529 327 288. Al cambiar el script cambió la huella. Se fijó
el hash del CPIO y se cotejaron los 13 puntos de ejecución con dos
recorridos del JIT ARM64 antes de volver a probar el intérprete.

Se descartó el índice de caché que combina la dirección con su página.
Conservó los 13 puntos y la huella final pero perdió 1 057 170 aciertos
del JIT. El recorrido aislado en ARM64 tardó 380,52 s frente a 367,85 s
con el índice original. Es una comparación de una muestra por variante.
La compilación 0.77 probada usaba el índice experimental. Los archivos
`sys001bsProbe-path.txt` y `sys001bsPerf-path.txt` guardan los ensayos.

### Validación de 0.77

| Artefacto | SHA-256 |
| --- | --- |
| APK instalado | `e7f49e50c48f243b8e2e4ff82c1e623a7c042022d426e4e2f503fb8c1505393f` |
| Informe con initramfs | `bfd472b578032fa438bf88c304038bcd1c0868e1d51ddf3770f58a97b2e0b5db` |
| Informe sin ramdisk | `6cebdc4c429f8ca201e7764b404e2e83214b1985141cc23f466e41800ed2d826` |

Se cotejaron tres ejecuciones con initramfs, una sin ramdisk, cuatro
pruebas cortas y tres controles de CPU en la SM-X910. El intérprete
de WSL reprodujo los pasos, huellas, interrupciones, barreras, parada
y COM1 de ambas rutas, con 15 204 y 14 801 caracteres respectivamente.

Pasaron 296 pruebas de sistema en WSL y 278 en ARM64. Se excluyeron
once pruebas de imagen del primer grupo ARM64. Pasaron por separado
las siete que requieren el ELF estático de BusyBox. El APK ejecutó
ambos arranques. Pasaron 153 pruebas del backend y dos de
integración, 315 del decodificador y cinco de integración, formato,
Clippy en ambos destinos, ASan con detección de fugas, 22 pruebas de
Android y 1 188 de CTest. Registros `sys001bs*`, `sys001iEntryBS`,
`fluidSys001bs`. Capturas `sys001bs_init-tail.png` y `sys001bs_ex-tail.png`.

## Comparación de cadenas de BusyBox y vista en vivo de COM1 · APK 0.75-lab

El kernel de Parrot 7.5 ejecutó BusyBox amd64 en modo usuario con
la imagen CPIO de diagnóstico. Superó MOVLPD en 0x43037a y avanzó
13 175 pasos más que en 0.74. La parada actual es PCMPEQD en
0x4edd5c (`66 0f 76 c0`). COM1 termina en `Run /init as init process`.
Aún falta una línea producida por el script y confirmar el PID.

| Ruta | Pasos | Huella de RIP y registros | IRQ0 |
| --- | --- | --- | --- |
| Con initramfs | 3 188 629 030 | `3bc4332773729bb2` | 6 027 |
| Sin ramdisk | 2 002 978 912 | `46911bb20dc555e9` | 2 471 |

| Ruta | JIT ARM64 | Aciertos JIT | Reutilizaciones de IR |
| --- | --- | --- | --- |
| Con initramfs | 1 554 885 999 | 1 551 500 533 | 2 801 054 806 |
| Sin ramdisk | 918 424 149 | 915 644 098 | 1 818 457 023 |

La vista de COM1 actualiza las últimas cuatro líneas durante la prueba.
La captura `sys001bq_init-com1.png` muestra la inicialización de devtmpfs.
El kernel indica que carece de acceso a la configuración PCI. El perfil
actual simula un bus vacío. El control sin raíz conserva el pánico VFS
esperado. Ninguno de los arranques prueba un escritorio ni un disco.

En las cuatro ejecuciones se cotejaron 144 líneas de 48 muestras de la
vista en vivo con el informe completo. Las tres pruebas con ramdisk
alcanzaron 13,40, 13,20 y 13,11 millones de pasos por segundo entre
la primera y última muestra de progreso (217, 217 y 214 segundos).
Estas tasas corresponden al arranque, sin entorno gráfico.

El primer ensayo local de cancelación en la dirección cero detectó
una resta sin verificar al calcular la base del informe. Se conservó
`sys001bqEntry1.log` con código 101. La prueba corregida y los demás
controles terminaron con código cero.

### Validación de 0.75

| Artefacto | SHA-256 |
| --- | --- |
| APK instalado | `7372dd89f9a1732b40fe87d0a093ede5b312dc26a0938bbf2cffb9f4c3d0e460` |
| Informe con initramfs | `77bbd0ab3d099144f894353f87272119430dc7ad88853e04212a7427a13338d0` |
| Informe sin ramdisk | `3d633629213ad960ed8b0653e92bf67e619a38ed6ddde1f653b488c9426535bf` |

Se cotejaron tres ejecuciones con initramfs, una sin ramdisk, cuatro
pruebas cortas y tres controles de CPU en la SM-X910. El intérprete
de WSL reprodujo los pasos, huellas, interrupciones, barreras, parada
y COM1 de ambas rutas, con 15 142 y 14 801 caracteres respectivamente.

Pasaron 286 pruebas de sistema en WSL y 270 en ARM64. El grupo ARM64
excluyó nueve pruebas de imagen. Otras cinco con BusyBox pasaron por
separado, incluidas 2 688 comparaciones de cadenas. El APK ejecutó
ambos arranques. Pasaron 152 pruebas del backend y dos de
integración, 314 del decodificador y cinco de integración, formato,
Clippy en ambos destinos, ASan con detección de fugas, 22 pruebas de
Android y 1 188 de CTest. Registros `sys001bq*`, `sys001iEntryBQ`,
`fluidSys001bq`. Capturas `sys001bq_init-tail.png` y `sys001bq_ex-tail.png`.

## BusyBox rellena memoria y llega a la comparación de cadenas · APK 0.74-lab

El kernel amd64 de Parrot y el BusyBox del initramfs de diagnóstico
pasaron PSHUFD en 0x403653. Prisma llegó a 0x43037a, 8 391 pasos más
que la versión anterior. La comparación de cadenas de 0x430360 usa
`66 0f 12 0f` (MOVLPD) y MOVHPD para cargar dos mitades de 64 bits.
COM1 todavía termina en `Run /init as init process`.

| Ruta | Pasos | Huella de RIP y registros | IRQ0 |
| --- | --- | --- | --- |
| Con initramfs | 3 188 615 855 | `a1c2b8f87440a6f1` | 6 027 |
| Sin ramdisk | 2 002 978 912 | `46911bb20dc555e9` | 2 471 |

| Ruta | JIT ARM64 | Aciertos JIT | Reutilizaciones de IR |
| --- | --- | --- | --- |
| Con initramfs | 1 554 880 969 | 1 551 495 888 | 2 801 043 546 |
| Sin ramdisk | 918 424 149 | 915 644 098 | 1 818 457 023 |

Se probaron las 256 selecciones de PSHUFD, PSHUFLW y PSHUFHW y
las 256 cuentas de los desplazamientos lógicos de bytes y de palabras
de 32 bits. La rutina de 0x403640 pasó 63 casos de relleno de memoria.

Una CPU de prueba con IRQ0 enmascarada salió de HLT al recibir IRQ4
y leyó un byte por COM1. Otra prueba cubre la cola y el desbordamiento.
Aún falta verificar la salida de /init, confirmar el PID y conectar la
entrada a la consola de Linux. No hay una terminal x86 interactiva.

En los tres intervalos entre la primera y la última muestra de progreso
del APK (`sys001bp_init*-state-*.txt`) se observaron 13,53, 13,26 y
13,23 millones de pasos por segundo en 216, 219 y 215 segundos.
Los tiempos se redondean a segundos y el entorno gráfico aún no está
activo. No se atribuye una mejora de rendimiento a estos cambios.

### Validación de 0.74

| Artefacto | SHA-256 |
| --- | --- |
| APK instalado | `60d8b79155b3239964dbd4750347ae6b0983c3e5c1c6bb43914a54a795d20df3` |
| Informe con initramfs | `13af143a5fee4623650dcdbca7c859f16297c39e95638d9e7244a626ced60910` |
| Informe sin ramdisk | `3d633629213ad960ed8b0653e92bf67e619a38ed6ddde1f653b488c9426535bf` |

Se cotejaron tres ejecuciones con initramfs, una sin ramdisk, cuatro
pruebas cortas y tres controles de CPU en la SM-X910. El intérprete
de WSL reprodujo los pasos, huellas, interrupciones, barreras, parada
y COM1 de ambas rutas, con 15 142 y 14 801 caracteres respectivamente.

Pasaron 283 pruebas de sistema en WSL y 268 en ARM64. El grupo ARM64
excluyó ocho pruebas de imagen. Pasaron por separado cuatro con el ELF
verificado de BusyBox, que cubren entrada, copia, longitud de cadena
y relleno. El APK ejecutó ambos arranques. Pasaron 151 pruebas del backend y dos de
integración, 313 del decodificador y cinco de integración, formato,
Clippy en ambos destinos, ASan con detección de fugas, 22 pruebas de
Android y 1 188 de CTest. Registros `sys001bp*`, `sys001iEntryBP`,
`fluidSys001bp`. Capturas `sys001bp_init-tail.png` y `sys001bp_ex-tail.png`.

## Búsqueda de cadenas dentro de BusyBox · APK 0.73-lab

Se superaron PCMPEQB y PMOVMSKB en 0x45437e y 0x454382. El arranque
con el kernel de Parrot amd64 avanzó otros 15 488 pasos y llegó a
`66 0f 70 c0 00` en 0x403653. Es PSHUFD en la rutina de relleno de
memoria de BusyBox. La consola sigue en `Run /init as init process`.

| Ruta | Pasos | Huella de RIP y registros | IRQ0 |
| --- | --- | --- | --- |
| Con initramfs | 3 188 607 464 | `bb0a59f0454ad925` | 6 027 |
| Sin ramdisk | 2 002 978 912 | `46911bb20dc555e9` | 2 471 |

| Ruta | JIT ARM64 | Aciertos JIT | Reutilizaciones de IR |
| --- | --- | --- | --- |
| Con initramfs | 1 554 878 286 | 1 551 493 766 | 2 801 037 226 |
| Sin ramdisk | 918 424 149 | 915 644 098 | 1 818 457 023 |

El backend Rust emite comparaciones de bytes, mínimos y máximos
mediante NEON. Para PMOVMSKB agrupa los bits de signo con enteros
de 64 bits. Las 65 536 máscaras se probaron en ARM64 y en WSL.
La prueba aislada de 0x454350 devolvió las 92 longitudes esperadas
con la pila de ensayo. No se ha confirmado la salida del script,
la identidad de PID 1 ni una consola interactiva.

El JIT ejecutó el 48,76 % de los pasos de esta prueba. Se cuentan
también las transiciones de sistema. En los tres arranques,
el intervalo entre la primera y la última muestra de progreso fue de
218, 217 y 215 segundos. Las tasas aproximadas fueron de 13,61, 13,38
y 13,22 millones de pasos por segundo. Se usaron los contadores del
APK en `sys001bo_init*-state-*.txt`, con el
tiempo redondeado a segundos. Estos datos miden el arranque parcial.
La fluidez del escritorio todavía no se puede medir.

### Validación de 0.73

| Artefacto | SHA-256 |
| --- | --- |
| APK instalado | `02b9f4863db82446fd074739e8f48718352e9db33b1b7919815e686d6591c486` |
| Informe con initramfs | `22a87a24becd1afe4b4a3e749b8029567f517f371bd530f7ab88932e53551ead` |
| Informe sin ramdisk | `3d633629213ad960ed8b0653e92bf67e619a38ed6ddde1f653b488c9426535bf` |

Se cotejaron tres ejecuciones con initramfs, una sin ramdisk, cuatro
pruebas cortas y tres controles de CPU en la SM-X910. El intérprete
de WSL reprodujo los pasos, huellas, interrupciones, barreras, parada
y COM1 de ambas rutas, con 15 142 y 14 801 caracteres respectivamente.

Pasaron 277 pruebas de sistema en WSL y 263 en ARM64. El grupo ARM64
excluyó siete pruebas de imagen. Las de entrada ELF, copia y búsqueda
del terminador de cadena pasaron por separado con el binario verificado.
El APK ejecutó ambos arranques. Pasaron 150 pruebas del backend y dos de
integración, 312 del decodificador y cinco de integración, formato,
Clippy en ambos destinos, ASan con detección de fugas, 22 pruebas de
Android y 1 188 de CTest. Registros `sys001bo*`, `sys001iEntryBO`,
`fluidSys001bo`. Capturas `sys001bo_init-tail.png` y `sys001bo_ex-tail.png`.

## BusyBox ejecuta el salto indirecto de la PLT · APK 0.72-lab

La tableta volvió a ejecutar el kernel amd64 de Parrot y el BusyBox
estático del initramfs de diagnóstico. El salto de 0x401284 obtuvo
su destino en 0x613ef8. La ejecución llegó a 0x45437e, 77 782 pasos
después del límite observado en 0.71. La instrucción pendiente es
`66 0f 74 e0` (PCMPEQB xmm4, xmm0). Le sigue PMOVMSKB en 0x454382.

| Ruta | Pasos | Huella de RIP y registros | IRQ0 |
| --- | --- | --- | --- |
| Con initramfs | 3 188 591 976 | `fab099b1c68c2e82` | 6 027 |
| Sin ramdisk | 2 002 978 912 | `46911bb20dc555e9` | 2 471 |

| Ruta | JIT ARM64 | Aciertos JIT | Reutilizaciones de IR |
| --- | --- | --- | --- |
| Con initramfs | 1 554 873 013 | 1 551 489 784 | 2 801 026 922 |
| Sin ramdisk | 918 424 149 | 915 644 098 | 1 818 457 023 |

La consola llega a `Run /init as init process`. Sigue sin verificarse
la salida del script, su PID ni una terminal interactiva. El pánico
VFS se admite únicamente en el control sin ramdisk.

Una prueba aislada ejecutó el resolvedor de BusyBox en 0x42f610, puso
su resultado en 0x613ef8 y llamó a 0x401280 con 18 tamaños de copia.
El umbral de 16 KiB en 0x61d868 pertenece solo a la prueba previa
a la inicialización de libc. La copia de 32 KiB ejecutó MOVNTDQ y
SFENCE. El arranque con Linux conserva los valores del invitado.

### Validación de 0.72

| Artefacto | SHA-256 |
| --- | --- |
| APK instalado | `ceb74d78e3eb1f7cd23733f24e87187a7dbb9038b7787f25dc73c983e85f4f13` |
| Informe con initramfs | `4ba2ab24051de6404f0adaafd55c3f06cceddf6a84c510c52efdaefa5306fd0f` |
| Informe sin ramdisk | `3d633629213ad960ed8b0653e92bf67e619a38ed6ddde1f653b488c9426535bf` |

Se cotejaron tres ejecuciones con initramfs, una sin ramdisk, cuatro
pruebas cortas y tres controles de CPU en la SM-X910. El intérprete
de WSL reprodujo los pasos, huellas, interrupciones, barreras, parada
y COM1 de ambas rutas, con 15 142 y 14 801 caracteres respectivamente.

Pasaron 274 pruebas de sistema en WSL y 261 en ARM64. El grupo ARM64
excluyó seis pruebas de imagen. Las de entrada ELF y copias de BusyBox
pasaron por separado en la tableta con el binario verificado. Las dos
rutas de arranque se ejecutaron en el APK. Pasaron 150 pruebas del backend y dos de
integración, 311 del decodificador y cinco de integración, formato,
Clippy en ambos destinos, ASan con detección de fugas, 22 pruebas de
Android y 1 188 de CTest. Registros `sys001bn*`, `sys001iEntryBN`,
`fluidSys001bn`. Capturas `sys001bn_init-tail.png` y `sys001bn_ex-tail.png`.

## Primer SYSCALL de BusyBox y retorno a modo usuario · APK 0.71-lab

El kernel amd64 de Parrot y el BusyBox estático del initramfs de
diagnóstico se ejecutaron dentro de la misma máquina de Prisma.
Desde **Kernel amd64**, elegir **Probar con initramfs** en la SM-X910.

| Paso | Evento | RIP de origen | RIP siguiente |
| --- | --- | --- | --- |
| 3 188 375 533 | Primera instrucción en CPL 3 | `0x40b300` | `0x40b304` |
| 3 188 437 845 | SYSCALL | `0x40d31e` | `0xffffffff81000080` |
| 3 188 438 132 | SYSRETQ | `0xffffffff810001c8` | `0x40d320` |

La dirección de retorno es la siguiente instrucción de BusyBox.
No se interpretó el valor de retorno de la llamada. El último mensaje
por COM1 sigue siendo `Run /init as init process`. Faltan la salida
del script, el PID comprobado desde el invitado y la interacción por
terminal. El medio oficial completo sigue pendiente.

| Ruta | Pasos | Huella de RIP y registros | IRQ0 |
| --- | --- | --- | --- |
| Con initramfs | 3 188 514 194 | `cfdc0b4a6b567337` | 6 027 |
| Sin ramdisk | 2 002 978 912 | `46911bb20dc555e9` | 2 471 |

| Ruta | JIT ARM64 | Aciertos JIT | Reutilizaciones de IR |
| --- | --- | --- | --- |
| Con initramfs | 1 554 845 453 | 1 551 463 949 | 2 800 959 731 |
| Sin ramdisk | 918 424 149 | 915 644 098 | 1 818 457 023 |

La parada con el archivo de diagnóstico fue en 0x401284, tras ENDBR64.
El ELF contiene `f2 ff 25 6d 2c 21 00`, un BND JMP que lee el destino
de 0x613ef8. Validar el acceso al puntero tras un cambio de página o de
permisos. El control sin disco ni ramdisk conserva el error esperado
al montar la raíz.

### Validación de 0.71

| Artefacto | SHA-256 |
| --- | --- |
| APK instalado | `4f7dae5bcc7ff3d717a6426f5decf0f862c539f6955d700eee7f0138bb8ea042` |
| Informe con initramfs | `1e51d20f802b5f7339d1f6a1845f2cec0b3678a6ca55f3e59d6a758a75177e8c` |
| Informe sin ramdisk | `3d633629213ad960ed8b0653e92bf67e619a38ed6ddde1f653b488c9426535bf` |

Se cotejaron tres ejecuciones con initramfs, una sin ramdisk, cuatro
pruebas cortas y tres controles de CPU en la SM-X910. El intérprete
de WSL reprodujo los pasos, huellas, interrupciones, barreras, parada
y COM1 de ambas rutas, con 15 142 y 14 801 caracteres respectivamente.

Pasaron 270 pruebas de sistema en WSL y 258 en ARM64. Las cinco de
imagen quedan fuera del auxiliar ARM64. Las dos rutas actuales se
ejecutaron en el APK. Pasaron 150 pruebas del backend y dos de
integración, 310 del decodificador y cinco de integración, formato,
Clippy en ambos destinos, ASan con detección de fugas, 22 pruebas de
Android y 1 188 de CTest. Registros `sys001bm*`, `sys001iEntryBM`,
`fluidSys001bm`. Capturas `sys001bm_init-tail.png` y `sys001bm_ex-tail.png`.

### Diagnósticos intermedios de 0.69 y 0.70

Los dos APK ejecutaron el primer SYSCALL desde 0x40d31e al manejador
0xffffffff81000080 en el paso 3 188 437 845. La CPU se detuvo diez
pasos después en 0xffffffff810000ad. Los dos informes de la SM-X910
tienen SHA-256 `4c87b71fb8ee02ab959395c56f0a109f9b415638d0b50c623372776c43b75756`.
Registros locales `sys001bk_init-full.txt` y `sys001bl_init-full.txt`.

En la primera prueba aislada del ELF faltaban entradas de identidad
en el vector auxiliar. Al incluirlas se pudo recorrer la inicialización
SSE2 y verificar en 0x40d31e la instrucción de llamada de arch_prctl.
Ese ensayo utiliza una pila sintética y se detiene antes de la llamada.
El arranque con Linux se comprueba por separado.

La prueba independiente ARM64 de 0.69 detectó un fallo de traducción de
MOVLHPS con 253 casos aprobados y uno fallido. Se canceló el recorrido
largo de WSL de ese candidato. Se conservan `sys001iEntryBK.cancel`
y el primer fallo de la prueba que reprodujo el problema de traducción
en WSL, `sys001blRed.log`. Tras reutilizar el operando de origen pasaron
el caso de regresión y las 254 pruebas físicas en 0.70. Los casos de
PUSH con FS y GS reprodujeron la parada antes del arreglo de 0.71 en
`sys001bmRed.log`. La versión 0.71 integra ambas correcciones.

## BusyBox amd64 entra en modo usuario · APK 0.68-lab

La SM-X910 ejecutó el kernel de Parrot 7.5 y el initramfs de diagnóstico
con la CPU de Prisma. Tras el anuncio de /init el motor registró la primera
instrucción completada en CPL 3 en el paso 3 188 375 533. El RIP pasó de
0x40b300 a 0x40b304, que corresponde a ENDBR64 en la entrada del ELF
verificado de BusyBox. El script /init usa /bin/sh, enlace a ese binario.

| Ruta | Pasos | Huella de RIP y registros | IRQ0 |
| --- | --- | --- | --- |
| Con initramfs | 3 188 409 009 | `54e536fe4100969e` | 6 026 |
| Sin ramdisk | 2 002 978 912 | `46911bb20dc555e9` | 2 471 |

| Ruta | JIT ARM64 | Aciertos JIT | Reutilizaciones de IR |
| --- | --- | --- | --- |
| Con initramfs | 1 554 808 826 | 1 551 430 906 | 2 800 872 638 |
| Sin ramdisk | 918 424 149 | 915 644 098 | 1 818 457 023 |

Tras otros 33 476 pasos el motor se detuvo en 0x4a2fd1. El ELF y la
lectura del invitado coinciden en `3e ff e0`, un salto indirecto por RAX
con prefijo NOTRACK. El último mensaje de COM1 sigue siendo el anuncio
del kernel. Quedan por comprobar la salida del script, la identidad del
proceso desde el invitado y la terminal. Esta prueba usa el kernel extraído
y un archivo de diagnóstico sin disco. El arranque de la ISO sigue pendiente.

El control sin ramdisk reproduce el pánico de VFS de 0.67 al no tener raíz.
La prueba exige la huella y el diagnóstico exactos solo para ese control.

### Validación de 0.68

| Artefacto | SHA-256 |
| --- | --- |
| APK instalado | `2a30eb3e8570c8c6ed5fe469078c974a10ce510b2c49b709adc05bd7195063dc` |
| Informe con initramfs | `27ed7111f6880246ec3670a76ac24b965d72afc3e5399ac0a14c2e08fe688250` |
| Informe sin ramdisk | `3d633629213ad960ed8b0653e92bf67e619a38ed6ddde1f653b488c9426535bf` |

Se cotejaron tres ejecuciones con initramfs, una sin ramdisk, cuatro
pruebas cortas y tres controles de CPU en la SM-X910. El intérprete
de WSL reprodujo los pasos, huellas, interrupciones, barreras, parada
y COM1 de ambas rutas, con 15 142 y 14 801 caracteres respectivamente.

Pasaron 257 pruebas de sistema en WSL y 246 en ARM64. Las cuatro de
imagen quedan fuera del auxiliar ARM64. Las dos rutas actuales se
ejecutaron en el APK. Pasaron 150 pruebas del backend y dos de
integración, 309 del decodificador y cinco de integración, formato,
Clippy en ambos destinos, ASan con detección de fugas, 22 pruebas de
Android y 1 188 de CTest. Registros `sys001bj*`, `sys001iEntryBJ`,
`fluidSys001bj`. Capturas `sys001bj_init-tail.png` y `sys001bj_ex-tail.png`.

## Linux anuncia el inicio de /init · APK 0.67-lab

El intérprete de WSL comprobó el destino del salto con prefijo CS.
La traza del JIT en la SM-X910 coincidió con la del intérprete. Con el initramfs
de diagnóstico Linux completó las dos comprobaciones de mapeos W+X
y escribió `Run /init as init process`. Esta línea registra un intento.
Aún no se comprobó ninguna instrucción del proceso en CPL 3 en esta versión.

| Ruta | Pasos | Huella de RIP y registros | IRQ0 |
| --- | --- | --- | --- |
| Con initramfs | 3 188 359 915 | `fca20f7cffaf7c38` | 6 026 |
| Sin ramdisk | 2 002 978 912 | `46911bb20dc555e9` | 2 471 |

| Ruta | JIT ARM64 | Aciertos JIT | Reutilizaciones de IR |
| --- | --- | --- | --- |
| Con initramfs | 1 554 791 717 | 1 551 414 878 | 2 800 829 875 |
| Sin ramdisk | 918 424 149 | 915 644 098 | 1 818 457 023 |

Con el archivo, tras SWAPGS, Prisma se detuvo en 0xffffffff81001892
con 0F 00 2D A7. En el ELF original hay siete NOP. Linux sustituyó esa
secuencia durante el arranque. Sin disco ni ramdisk VFS no pudo montar la
raíz. El control terminó en un pánico de Linux en unknown-block(0,0).

### Validación de 0.67

| Artefacto | SHA-256 |
| --- | --- |
| APK instalado | `7b51f273ca7e9aef006124002ad575801d6dab57359aa6e7bcee06722aea2786` |
| Informe con initramfs | `6bc7a891691509c5c750656f221c5c9698bc9c23fc5d67925e307dbd91e5465b` |
| Informe sin ramdisk | `3d633629213ad960ed8b0653e92bf67e619a38ed6ddde1f653b488c9426535bf` |

Se cotejaron tres ejecuciones con initramfs, una sin ramdisk, cuatro
pruebas cortas y tres controles de CPU en la SM-X910. El intérprete
de WSL reprodujo los pasos, huellas, interrupciones, barreras, parada
y COM1 de ambas rutas, con 15 142 y 14 801 caracteres respectivamente.

Pasaron 251 pruebas locales con recorrido corto y 240 en ARM64.
Se conserva el fallo del recorrido amplio de WSL en `sys001iEntryBI`.
La aserción de ausencia de pánico rechazó el control sin raíz.
La corrección posterior exige ese fallo de VFS concreto y mantiene el
rechazo de pánicos en la ruta con initramfs. Registros `sys001bi*`,
`fluidSys001bi` y capturas `sys001bi_init-tail.png` y `sys001bi_ex-tail.png`.

## Linux supera el sondeo PS/2 y registra rtc0 · APK 0.66-lab

El kernel de Parrot completó la consulta del i8042 en las dos rutas de
**Kernel amd64**. Indicó que no había controlador, registró rtc0 y
ajustó la hora con el reloj de laboratorio. También anunció PF_INET6,
PF_PACKET, taskstats y la carga del certificado incluido en la imagen.
Estos mensajes no acreditan conectividad ni una hora sincronizada.
Persisten los avisos de MCE y de falta de microcódigo para el modelo
de CPU actual. Sigue pendiente comprobar el inicio de /init.

| Ruta | Pasos | Huella de RIP y registros | IRQ0 |
| --- | --- | --- | --- |
| Con initramfs | 1 975 661 726 | `eac65daecb0172fb` | 2 388 |
| Sin ramdisk | 1 968 244 145 | `1050201015dc6991` | 2 367 |

| Ruta | JIT ARM64 | Aciertos JIT | Reutilizaciones de IR |
| --- | --- | --- | --- |
| Con initramfs | 901 979 853 | 899 427 318 | 1 796 209 212 |
| Sin ramdisk | 899 123 208 | 896 676 260 | 1 789 612 862 |

El último mensaje de COM1 fue `Key type fscrypt-provisioning registered`.
En ambos casos el último RIP completado es 0xffffffff81995324.
Retomar 0xffffffff81995326, bytes 2E E9 14 95 7F 00. El ELF verificado
contiene un salto relativo con prefijo CS a 0xffffffff8218e840.
Comprobar los seis bytes en ejecución y el destino en el siguiente paso.

### Validación de 0.66

| Artefacto | SHA-256 |
| --- | --- |
| APK instalado | `092f4f1ccc364c47620ddba4402ad37045cc1943eb8ecd2ce2c21d4c8e5a34b7` |
| Informe con initramfs | `846484b72b4d62b47972593078aef27b44c47473072a91b3a4c0282b6df04372` |
| Informe sin ramdisk | `ab2bfe42b221aa863e7eadd93effbee6af213e4cc0329a4c1084410343911f40` |

Se cotejaron tres ejecuciones con initramfs, una sin ramdisk, cuatro
pruebas cortas y tres controles de CPU en la SM-X910. El intérprete
de WSL reprodujo los pasos, huellas, interrupciones, barreras, parada
y COM1 de ambas rutas, con 13 648 y 13 488 caracteres respectivamente.

Pasaron 247 pruebas de sistema en WSL y 236 en ARM64. Las cuatro de
imagen quedan fuera del auxiliar ARM64. Las dos rutas actuales se
ejecutaron en el APK. Pasaron 150 pruebas del backend y dos de
integración, 309 del decodificador y cinco de integración, formato,
Clippy en ambos destinos, ASan con detección de fugas, 22 pruebas de
Android y 1 188 de CTest. Registros `sys001bh*`, `sys001iEntryBH`,
`fluidSys001bh`. Capturas `sys001bh_init-tail.png` y `sys001bh_ex-tail.png`.

## Linux completa el sondeo serie · APK 0.65-lab

Las dos rutas de **Kernel amd64** superaron el sondeo de las UART
ausentes. El kernel mantuvo la consola ttyS0 y anunció que iba a buscar
el controlador PS/2 por sus puertos. En **Probar con initramfs** sigue
registrándose la liberación de los 2 148 KiB de la imagen inicial.
No se ha visto la ejecución de /init.

| Ruta | Pasos | Huella de RIP y registros | IRQ0 |
| --- | --- | --- | --- |
| Con initramfs | 1 532 096 302 | `571e485586077957` | 1 057 |
| Sin ramdisk | 1 524 499 164 | `79ca5d35317e6090` | 1 035 |

| Ruta | JIT ARM64 | Aciertos JIT | Reutilizaciones de IR |
| --- | --- | --- | --- |
| Con initramfs | 671 791 285 | 669 959 415 | 1 390 701 310 |
| Sin ramdisk | 668 772 934 | 667 040 807 | 1 383 879 957 |

En ambas rutas la última instrucción completada está en 0xffffffff81df9e6b.
El siguiente IN AL, DX en 0xffffffff81df9e6e consulta el estado por 0x64.
El [controlador i8042 de Linux](https://github.com/torvalds/linux/blob/master/drivers/input/serio/i8042.c)
intenta vaciar el búfer con un número limitado de lecturas. Retomar
los puertos de estado y datos del controlador ausente sin alterar COM1.
La futura entrada del teclado requiere un dispositivo funcional.

### Validación de 0.65

| Artefacto | SHA-256 |
| --- | --- |
| APK instalado | `02843808c96f4b888b9726350309db9032383be829ccb299dac435b7041dd428` |
| Informe con initramfs | `9e31174ba508e54463759c49df98b6c8bd4e0d4c1cdc2c335187a6889ef6d7d5` |
| Informe sin ramdisk | `ed3b0d394ff59046a5ab65c1ab864a6e2c227e59d8d98c5e3bdfa99a2a3be137` |

Se cotejaron tres ejecuciones con initramfs, una sin ramdisk, cuatro
pruebas cortas y tres controles de CPU en la SM-X910. El intérprete
de WSL reprodujo los pasos, huellas, interrupciones, barreras, parada
y COM1 de ambas rutas, con 12 380 y 12 220 caracteres respectivamente.

En la primera ejecución con ramdisk la vista de progreso indicó
1 min 36 s a las 08:24:56. El muestreo de las 08:25:15 ya mostró el
resultado. El intervalo aproximado de 96 a 115 s mide la llegada a
esta parada en el APK de diagnóstico. Incluye la traza de registros y
la verificación del ELF. Sigue sin medirse un arranque completo.

Pasaron 246 pruebas de sistema en WSL y 235 en ARM64. Las cuatro de
imagen quedan fuera del auxiliar ARM64. Las dos rutas actuales se
ejecutaron en el APK. Pasaron 150 pruebas del backend y dos de
integración, 309 del decodificador y cinco de integración, formato,
Clippy en ambos destinos, ASan con detección de fugas, 22 pruebas de
Android y 1 188 de CTest. Registros `sys001bg*`, `sys001iEntryBG`,
`fluidSys001bg`. Capturas `sys001bg_init-tail.png` y `sys001bg_ex-tail.png`.

## Linux libera el initrd y detecta ttyS0 · APK 0.64-lab

En **Kernel amd64** elegir **Probar con initramfs** tras el resultado
corto. Después de XADD en 0xffffffff8176dc31 el kernel anunció
`Freeing initrd memory: 2148K`, sin error de extracción registrado.
A continuación inicializó FUSE y detectó una UART 16550A en 0x3F8 con
IRQ 4. **Prueba extensa** llegó al mismo sondeo tras superar el primer
OUT de Fintek en 0xffffffff81d01780. Sigue pendiente comprobar PID 1.

| Ruta | Pasos | Huella de RIP y registros | IRQ0 |
| --- | --- | --- | --- |
| Con initramfs | 1 529 327 288 | `0dfe823cfaf8ef23` | 1 049 |
| Sin ramdisk | 1 521 016 586 | `63b60c093e0d4789` | 1 025 |

| Ruta | JIT ARM64 | Aciertos JIT | Reutilizaciones de IR |
| --- | --- | --- | --- |
| Con initramfs | 670 574 008 | 668 815 018 | 1 388 326 590 |
| Sin ramdisk | 667 161 695 | 665 503 792 | 1 380 811 760 |

En ambas rutas el último RIP completado es 0xffffffff81cf9738. La
siguiente instrucción es IN AL, DX en 0xffffffff81cf973c, puerto
0x2F9. El [controlador serie](https://github.com/torvalds/linux/blob/master/drivers/tty/serial/8250/8250_port.c)
comprueba si el registro IER retiene los bits escritos. Retomar el
sondeo de las [tres UART ausentes](https://github.com/torvalds/linux/blob/master/arch/x86/include/asm/serial.h)
sin cambiar el estado de COM1.

### Validación de 0.64

| Artefacto | SHA-256 |
| --- | --- |
| APK instalado | `feac05d3b4e34caaa085c13583eed31b004e800d599828ef4df7e7295098b8ef` |
| Informe con initramfs | `4210200bb633d6420326dde0c3e305f70400717521ada06d12c50cef757dbddb` |
| Informe sin ramdisk | `a9f4555ea10ecf0d4eef21adea39212c0f47745c239f9baaa0ebc8494bc7fc1f` |

Se cotejaron tres ejecuciones con initramfs, una sin ramdisk, cuatro
pruebas cortas y tres controles de CPU en la SM-X910. El intérprete
de WSL reprodujo los pasos, huellas, interrupciones, barreras, parada
y COM1 de ambas rutas, con 12 279 y 12 119 caracteres respectivamente.

Se muestreó el proceso 20857 durante los últimos dos ciclos con ramdisk.
En el primero el RSS pasó de 312 488 a 161 632 KiB y en el segundo de
312 168 a 161 204 KiB. En ambas muestras posteriores se contaron 24
hilos y 2 754 mapas frente a 25 hilos y 2 943 mapas durante la ejecución.
Los descriptores pasaron de 194 a 194 y de 194 a 192. Datos locales en
`sys001bf-stats.txt`. Es una observación corta. La verificación de
reinicios prolongados sigue abierta.

Pasaron 244 pruebas de sistema en WSL y 233 en ARM64. Las cuatro de
imagen quedan fuera del auxiliar ARM64 y se usan las dos rutas actuales
en el APK. Pasaron 150 pruebas del backend y dos de integración, 309 del
decodificador y cinco de integración, formato, Clippy en ambos destinos,
ASan con detección de fugas, 22 pruebas de Android y 1 188 de CTest.
Registros `sys001bf*`, `sys001iEntryBF`, `fluidSys001bf`. Capturas
`sys001bf_init-tail.png` y `sys001bf_ex-tail.png`.

## Linux comienza a extraer el initramfs · APK 0.63-lab

En **Kernel amd64**, esperar el resultado corto y elegir **Probar con
initramfs**. Requiere la copia privada de BusyBox descrita en el
[RFC 0024](../rfc/0024-system-cpu-probe.md). Linux reconoció el ramdisk
en 0x05de7000 e imprimió `Trying to unpack rootfs image as initramfs...`.
No se ha verificado el fin de la extracción, PID 1 ni una terminal.
**Prueba extensa** conserva el control sin ramdisk. En él Linux detectó
la ausencia del controlador ISA DMA y anunció el controlador 8250/16550.

| Ruta | Pasos | Huella de RIP y registros | RIP pendiente |
| --- | --- | --- | --- |
| Con initramfs | 1 474 674 045 | `5e7a265a6dd82798` | 0xffffffff8176dc31 |
| Sin ramdisk | 1 520 563 349 | `c4f8e8020bc0413f` | 0xffffffff81d01780 |

| Ruta | JIT ARM64 | Aciertos JIT | Reutilizaciones de IR |
| --- | --- | --- | --- |
| Con initramfs | 643 058 694 | 641 633 133 | 1 338 245 575 |
| Sin ramdisk | 666 985 564 | 665 341 363 | 1 380 427 466 |

Con el archivo se entregaron 885 IRQ0 y se ejecutaron 1 320 barreras.
El siguiente paso es XADD sobre GS:[RDX] con RAX, bytes 65 48 0F C1 02.
Sin el archivo hubo 1 023 IRQ0 y 1 614 barreras. La siguiente instrucción
es OUT DX, AL por 0x4E, en el [sondeo del controlador Fintek](https://github.com/torvalds/linux/blob/master/drivers/tty/serial/8250/8250_fintek.c).

### Validación de 0.63

| Artefacto | SHA-256 |
| --- | --- |
| APK instalado | `cf2eecfff431348d40b38ab55703d0fcef9aab83e11aee821e3e8a91a8fe30b9` |
| Informe con initramfs | `c54df8186ede34a1e953d509d02b7b38d29619abb0c044d37a0b0ed37d3af5c0` |
| Informe sin ramdisk | `062f7902c59b61d0733dffc8c9b1d1d96adec6805279cc7c5fe098da2b919149` |

Tres ejecuciones con el archivo y una sin él, cuatro pruebas cortas y
tres controles de CPU en la tableta. El intérprete de WSL reprodujo
las dos trazas, incluidos los respectivos 11 340 y 12 030 caracteres de
COM1. GNU cpio verificó las 38 entradas, el binario y la lectura de
/init. BusyBox comprobó la sintaxis del script con sh -n.

Pasaron 240 pruebas de sistema en WSL y 229 en ARM64. Las cuatro pruebas
de imagen están filtradas en el auxiliar Android. Las dos rutas actuales
se ejecutaron en el APK. Pasaron 150 pruebas del backend y dos de
integración, 308 del decodificador y cinco de integración, formato,
Clippy en ambos destinos, ASan con detección de fugas, 22 pruebas de
Android y 1 188 de CTest. Registros locales `sys001be*`, `sys001iEntryBE`
y `fluidSys001be`. Se conserva el primer fallo de INC AL en `sys001betest`
y el primer intento de cpio con el bloqueo de compilación ocupado.
Capturas `sys001be_init-tail.png` y `sys001be_ex-tail.png`.

## Linux registra el RTC tras PAUSE · APK 0.62-lab

En **Kernel amd64** y **Prueba extensa**, Linux anunció PF_INET, las
tablas TCP y UDP, PF_UNIX y PF_XDP. El último mensaje de COM1 fue
`platform rtc_cmos: registered fallback platform RTC device`. La
inicialización de protocolos aún no da conectividad. El perfil sigue
sin adaptador de red, disco, initramfs ni terminal interactiva.

| Medición | Resultado |
| --- | --- |
| Pasos | 1 474 644 459 |
| Huella de RIP y registros generales | `62e5e94af822c616` |
| JIT ARM64 | 643 011 450 instrucciones y 641 598 274 aciertos |
| Reutilizaciones de IR | 1 338 298 284 |
| IRQ0 | 886, primer retorno verificado en 1 179 603 260 |
| INT3 y retorno a 0xffffffff83ae39da | Pasos 1 183 143 228 y 1 183 143 682 |
| Barreras | 1 325, primera LFENCE en 0xffffffff81001d51 |
| Última instrucción completada | 0xffffffff83ae5ef4 |
| RIP pendiente | 0xffffffff83ae5ef9 · E4 87 · IN AL, 0x87 |
| SHA-256 del APK instalado | `32f0cec64b00f305aa06dcef7ecd42c7353dc7ab0f4a601532020ef628a6961e` |
| SHA-256 del informe | `328f8700d8ea5cbb083711101307ace872b67452bb553fe5568dea1d724b4fc4` |

La [CPU en Rust](../rfc/0024-system-cpu-probe.md) reconoce F3 90 antes
de REP. Se comprobó que en 0xffffffff814d2a44 la imagen en ejecución
contiene F3 90 C3 CC. Se superó la parada anterior en 44 890 062 pasos.

El siguiente acceso es la lectura de
[DMA_PAGE_0](https://github.com/torvalds/linux/blob/master/arch/x86/include/asm/dma.h).
En el [sondeo del i8237](https://github.com/torvalds/linux/blob/master/arch/x86/kernel/i8237.c)
Linux reconoce la ausencia de ese controlador mediante el valor 0xFF.
El ELF contiene IN AL, 0x87 seguido de INC AL y JNE. Mantener la
comprobación de privilegios y el rechazo de puertos ajenos al perfil.

### Validación de 0.62

Coincidieron tres pruebas extensas de la tableta y se cotejaron tres
pruebas cortas y tres controles de CPU. El intérprete de WSL reprodujo
pasos, huella, RIP, FPU, IRQ, INT3, barreras, puerto y los 11 300
caracteres de COM1. Se verificaron las versiones anteriores de CPUID
en WSL, el APK instalado, el kernel privado y el marcador de ARM64.

Pasaron 235 pruebas de sistema en WSL y 225 en ARM64. Las tres pruebas
de imagen se excluyen del binario auxiliar de Android. El APK lee la
imagen privada con el perfil actual. Pasaron 150 pruebas del backend
y dos de integración, 308 del decodificador y cinco de integración,
formato, Clippy en ambos destinos, ASan con detección de fugas, 22
pruebas locales de Android y 1 188 de CTest. Registros `sys001bd*`,
`sys001iEntryBD` y `fluidSys001bd`. Capturas `sys001bd_ex-done.png`
y `sys001bd_ex-tail.png`.

## Fin del sondeo PCI y llegada a PAUSE · APK 0.61-lab

El kernel amd64 de Parrot 7.5 terminó el sondeo directo de PCI.
El perfil sigue sin un puente reconocible ni funciones PCI. En COM1 se
recibieron `PCI: Fatal: No config space access function found` y
`PCI: System does not support PCI`. La ejecución continuó y el último
mensaje fue `vgaarb: loaded`. Sigue pendiente un bus que permita enumerar
los dispositivos del invitado. Todavía no hay pantalla del invitado,
terminal interactiva, initramfs ni disco.

| Medición | Resultado |
| --- | --- |
| Pasos | 1 429 754 397 |
| Huella de RIP y registros generales | `90a6be5174736780` |
| JIT ARM64 | 620 781 946 instrucciones y 619 956 621 aciertos |
| Reutilizaciones de IR | 1 297 811 681 |
| IRQ0 | 751, primer retorno verificado en 1 179 603 260 |
| INT3 y retorno a 0xffffffff83ae39da | Pasos 1 183 143 228 y 1 183 143 682 |
| Barreras | 947, primera LFENCE en 0xffffffff81001d51 |
| Última instrucción completada | 0xffffffff814d2a40 · ENDBR64 |
| RIP pendiente | 0xffffffff814d2a44 · F3 90 · PAUSE |
| SHA-256 del APK instalado | `05ac94243081f7d27edc1630c17af995367d66935ec7e710077e96f216286f57` |
| SHA-256 del informe | `f3f63ed0011b39f0ccdfee007efa06eea28120c8050d7919a718af21e95718ff` |

### Qué cambió en los puertos

La prueba extensa comprueba los registros DX y AL en la parada de 0.60,
la huella anterior, el byte EE y la siguiente dirección. La
[implementación Rust](../rfc/0024-system-cpu-probe.md) deja intacto
el registro de dirección de 32 bits al sondear los puertos de byte.
Las pruebas aisladas comprueban los dos mecanismos con los bytes del
ELF y verifican los permisos de E/S. La ejecución completa en la tableta
avanzó 94 301 473 pasos respecto a 0.60.

### Siguiente instrucción

El decodificador ya reconoce [PAUSE](https://www.felixcloutier.com/x86/pause).
La CPU de sistema envía F3 a la rutina de cadenas repetidas. Probar el
límite exacto de captura de dos bytes, los registros y las banderas.
El ELF contiene E9 después de PAUSE. En la ejecución se lee C3 CC.
Comprobar el retorno real a través de la pila y la invalidación de
traducciones cuando Linux modifica el código.

### Validación de 0.61

Los tres informes extensos de la tableta coinciden en SHA-256. El
intérprete de WSL reproduce la huella, los pasos, los RIP, la FPU,
IRQ, INT3, las barreras y los 9 942 caracteres de COM1. Se verificaron
tres pruebas cortas, tres controles de CPU, la imagen privada, el APK y
el marcador de datos ARM64. Se conservaron las referencias anteriores
de 0.57 y 0.58 en WSL.

Pasaron 233 pruebas de sistema en WSL y 223 en ARM64. Las tres pruebas
de imagen se excluyen del binario auxiliar de Android. El APK utiliza
el kernel privado con el perfil actual. Pasaron 150 pruebas del backend
y dos de integración, 308 del decodificador y cinco de integración,
formato, Clippy en ambos destinos, ASan con detección de fugas, 22
pruebas locales de Android y 1 188 de CTest. Registros `sys001bc*`,
`sys001iEntryBC` y `fluidSys001bc`. Capturas `sys001bc_ex-done.png`
y `sys001bc_ex-tail.png`.

### Cancelación y reinicio de la prueba en 0.61

Se pulsó **Detener** en otra prueba extensa. La interfaz confirmó la
cancelación tras 121 634 816 pasos. Android conservó el proceso 25657.
Se contó el hilo `prisma-kernel` mediante `ps -T`. Los valores en KiB
proceden de `dumpsys meminfo` y corresponden al proceso completo.

| Momento | Hilos de kernel de Prisma | Heap nativo asignado | PSS total |
| --- | --- | --- | --- |
| Antes | 0 | 18 043 | 254 408 |
| Durante | 1 | 133 023 | 282 308 |
| Tras cancelar | 0 | 16 853 | 282 441 |
| Tras repetir la prueba corta | 0 | 17 161 | 251 261 |

Los informes breves anteriores y posteriores coincidieron en SHA-256.
La memoria asignada bajó en la cancelación y el PSS bajó después.
Es un ciclo del diagnóstico dentro del APK. Faltan reinicio del invitado
completo y pruebas prolongadas. Evidencias locales
`sys001bc-resources.txt` y `sys001bc-cancelled.png`.

## Linux inicializa devtmpfs y consulta PCI · APK 0.60-lab

La prueba extensa del APK superó SHRD. En COM1 Linux informó
`smp: Brought up 1 node, 1 CPU` y `devtmpfs: initialized`. Después
registró los gobernadores térmicos y liberó 48 KiB de alternativas SMP.
La vCPU llegó a la detección PCI con `OUT DX, AL`. La ejecución se detuvo
al encontrar un puerto de E/S sin implementar. Faltan la consola
interactiva, la carga del initramfs y el disco de Parrot.

| Medición | Resultado |
| --- | --- |
| Pasos | 1 335 452 924 |
| Huella de RIP y registros generales | `99becd997803de42` |
| JIT ARM64 | 572 838 027 instrucciones y 572 281 688 aciertos |
| Reutilizaciones de IR | 1 210 713 593 |
| IRQ0 | 468, primer retorno verificado en 1 179 603 260 |
| INT3 y retorno a 0xffffffff83ae39da | Pasos 1 183 143 228 y 1 183 143 682 |
| Barreras | 466, primera LFENCE en 0xffffffff81001d51 |
| Última instrucción completada | 0xffffffff83b662d2 · MOV EDX, 0xCFB |
| RIP pendiente | 0xffffffff83b662d7 · EE · OUT DX, AL |
| SHA-256 del APK instalado | `4fa48edefee9faf8d559b19e0e7cb429c8657db69c3fde2a6f833ad9f9f8071e` |
| SHA-256 del informe | `3a114e6ad7d62c84a010677d10ea9020258e5d003db402d58f22ce8a1392a470` |

### Del desplazamiento doble a la detección de PCI

El [intérprete de sistema](../rfc/0024-system-cpu-probe.md) ejecuta
SHRD y SHLD. La prueba del kernel comprueba la huella, los cinco bytes
de SHRD en 0xffffffff813ee115 y el avance exacto a 0xffffffff813ee11a.
El informe de la tableta avanzó 70 489 676 pasos desde la parada anterior.

Para F3-SYS-002, conservar las consultas tempranas por palabra de 0.36.
El [sondeo directo de Linux](https://github.com/torvalds/linux/blob/master/arch/x86/pci/direct.c)
coincide con el ELF verificado. En 0xffffffff83b662d0 Linux carga AL con
1, escribe un byte en 0xCFB y prueba el registro de dirección de 32 bits
en 0xCF8. Con el bus vacío puede probar el segundo mecanismo en
0xffffffff83b663b1. Aislar los accesos de byte a 0xCFB, 0xCF8 y 0xCFA
del registro de dirección de 32 bits. Verificar la restauración de ese
registro y la respuesta de bus vacío sin exponer puertos de Android.
ACPI sigue sin una RSDP válida y no hay dispositivos PCI conectados.

### Validación de 0.60

Coincidieron los tres informes extensos de la tableta y se cotejaron las
tres pruebas cortas y los tres controles de CPU. El intérprete de WSL
reprodujo los pasos, la huella, los RIP, la FPU, IRQ, INT3, las barreras,
el puerto y los 8 971 caracteres de COM1. Los perfiles 0.57 y 0.58
conservaron sus huellas. Se comprobaron la identidad del APK instalado,
la imagen privada y el marcador del entorno ARM64.

Pasaron 230 pruebas de sistema en WSL, incluidas 5 184 comparaciones de
desplazamientos dobles con la CPU x86-64. Pasaron 220 pruebas aisladas en
ARM64. Se excluyeron del binario auxiliar las tres pruebas que requieren
la imagen privada. El APK usa la imagen privada con el perfil actual.
Pasaron 150 pruebas del backend y dos de integración, 308 del decodificador
y cinco de integración, formato, Clippy en ambos destinos, ASan con
detección de fugas, 22 pruebas locales de Android y 1 188 de CTest.
Registros locales `sys001bb*`, `sys001iEntryBB` y `fluidSys001bb`.
Capturas `sys001bb_ex-done.png` y `sys001bb_ex-tail.png`.

## Linux monta su raíz inicial sobre nullfs · APK 0.59-lab

En **Kernel amd64** y **Prueba extensa** se comprobó el primer LFENCE.
Linux registró la inicialización de AppArmor y terminó con el mensaje
`VFS: Finished mounting rootfs on nullfs`. Es el montaje inicial del
kernel. Falta cargar el initramfs y montar la distribución desde el disco.
Todavía no se puede abrir una terminal ni el escritorio amd64.

| Medición | Resultado |
| --- | --- |
| Pasos | 1 264 963 248 |
| Huella de RIP y registros generales | `4ef4e615deef622a` |
| JIT ARM64 | 543 310 770 instrucciones y 543 045 950 aciertos |
| Reutilizaciones de IR | 1 144 206 634 |
| IRQ0 | 257, primer retorno verificado en 1 179 603 260 |
| INT3 y retorno a 0xffffffff83ae39da | Pasos 1 183 143 228 y 1 183 143 682 |
| Barreras | 126, primera LFENCE en 0xffffffff81001d51 |
| Última instrucción completada | 0xffffffff813ee110 |
| RIP pendiente | 0xffffffff813ee115 · SHRD RAX, RDX, 32 |
| SHA-256 del APK instalado | `ba054df337fa979264bddf9396acc03f9eb0acd8963d5ec737aa66238c590a97` |
| SHA-256 del informe | `d34a7e4d5877b1a566114c7f5effa976d171e2d84b2d05bd3918fbb8a8501d50` |

### Cambios de código durante el arranque

La [CPU Rust](../rfc/0024-system-cpu-probe.md) ejecutó el LFENCE
instalado por Linux sobre los NOP del ELF. En el primer ensayo
`sys001iSseB` llegó a 1 241 570 662 pasos y 55 barreras. En
0xffffffff81348231 se leyó 3E 4C 0F AB 28 en lugar de F0 4C 0F AB 28.
Se agregó la forma de BTS con prefijo DS y una prueba del reintento
tras fallo de página. Se conserva el control de la huella anterior al BTS.

El siguiente límite se identificó comparando los cuatro bytes mostrados
por la aplicación con la instrucción completa del ELF, 48 0F AC D0 20.
La misma secuencia aparece en 0xffffffff813ee13a. Verificar ambos sitios,
las banderas y la variante que toma el desplazamiento de CL. Referencias
de [SHRD](https://www.felixcloutier.com/x86/shrd) y
[SHLD](https://www.felixcloutier.com/x86/shld).

### Validación de 0.59

Los tres informes extensos de la SM-X910 coinciden en SHA-256.
El intérprete de WSL coincide en pasos, huella, IRQ, FPU, INT3, barreras,
parada y los 7 195 caracteres de COM1. También se cotejaron las tres
pruebas cortas, los tres controles de CPU, el APK instalado, el kernel
privado y el marcador de datos ARM64. En WSL se reprodujeron los perfiles
de CPU de 0.57 y 0.58. Las tres pruebas con imagen privada se excluyen
del binario auxiliar de la tableta.

Pasaron 225 pruebas de sistema en WSL y 216 en ARM64. La comparación con
SSE2 nativo cubrió 512 casos. El soporte SSE/SSE2 sigue siendo parcial.
Las pruebas de XMM y MXCSR usan secuencias aisladas. El ensamblador del
NDK confirmó las cuatro palabras ARM64 en `sys001baEncoding`.
Pasaron 150 pruebas del backend y dos de integración, 308 del decodificador
y cinco de integración, formato, Clippy en ambos destinos, ASan con
detección de fugas, 22 pruebas locales de Android y 1 188 de CTest.

Se conservaron tres salidas 101. En `sys001iSseA` faltaba Debug en Profile.
En `sys001baclippy` se corrigió el formato de un identificador de Rust en
la documentación y en `sys001baBclippy` se sustituyó chunks_exact por
as_chunks. Pasaron `sys001baCtest`, `sys001baCclippy`, `sys001iEntryBA`
y `fluidSys001ba`. Los registros locales corresponden a `sys001ba*` y
las capturas a `sys001ba_ex-done.png` y `sys001ba_ex-tail.png`.

## Parrot inicializa la FPU y ejecuta INT3 · APK 0.58-lab

En **Kernel amd64** y **Prueba extensa**, el kernel 7.2.11 de Parrot
7.5 registró `x86/fpu: x87 FPU will use FXSAVE`. La máquina de Prisma
ejecutó FNINIT en 0xffffffff812f1d0f y FXSAVE en 0xffffffff83ae49ee.
El destino fue 0xffffffff83c4ade0 y la máscara MXCSR fue 0xffbf.
La prueba de Linux completó INT3 y volvió al código que escribe 0x1234.
La ejecución posterior superó la rama a UD2 de la comprobación.

| Medición | Resultado |
| --- | --- |
| Pasos | 1 223 262 548 |
| Huella de RIP y registros generales | `ee723391b760df3c` |
| JIT ARM64 | 526 709 237 instrucciones y 526 515 499 aciertos |
| Reutilizaciones de IR | 1 107 479 356 |
| Entregas del temporizador | 132, primer IRETQ verificado en 1 179 603 260 |
| INT3 en el paso 1 183 143 222 | 0xffffffff83ae39d0 → 0xffffffff81001240 |
| IRETQ en el paso 1 183 143 676 | 0xffffffff83ae39da |
| Última instrucción completada | 0xffffffff81001d4c |
| RIP sin implementar | 0xffffffff81001d51 · 0F AE E8 · LFENCE |
| SHA-256 del APK instalado | `e19b12be7d339554a34e460fd95b314bfb77cb302123dabc9c461964de29d379` |
| SHA-256 del informe | `ff9d38f54dec97fbce14a3529856464a39de98d32a7aff192c35761e7886e5be` |

La [implementación de x87 e INT3](../rfc/0024-system-cpu-probe.md)
se probó con el perfil nuevo y la referencia anterior de CPUID en WSL.
FXRSTOR se ejecutó con secuencias aisladas. En esta traza del kernel
solo se observó el guardado. La aritmética x87 general, el cambio real
de contexto de Linux y la terminal siguen pendientes. No se cargaron
initramfs ni disco.

### Continuación tras el cambio de código de Linux

El ELF verificado contiene NOP en 0xffffffff81001d51. En la misma
dirección virtual, la vCPU obtuvo 0F AE E8 2E. Conservar la comprobación
de permisos y de bytes en cada reutilización. El decodificador Rust ya
emite Op::Fence y el backend dispone de DMB. Revisar la ruta de sistema,
el perfil de CPU y la serialización de ejecución de
[LFENCE](https://www.felixcloutier.com/x86/lfence).
[MFENCE](https://www.felixcloutier.com/x86/mfence) también requiere SSE2
y [SFENCE](https://www.felixcloutier.com/x86/sfence) requiere SSE.
Documentar la cobertura real de cada familia y verificar las barreras
en el intérprete y en la tableta.

### Validación de 0.58

Los tres informes extensos de la tableta fueron idénticos. Coincidieron
con el intérprete de WSL en pasos, huella, último RIP, parada, IRQ, FPU,
INT3 y los 5 920 caracteres de COM1. Se verificaron tres pruebas cortas
y tres controles de CPU. El kernel y el marcador de datos ARM64 conservaron
sus huellas. La versión instalada se cotejó por SHA-256.

Pasaron 210 pruebas de sistema en WSL, 308 del decodificador, cinco de
integración y 203 en ARM64. Las dos pruebas de imagen se excluyen del
binario auxiliar ARM64. Se prueba el perfil actual desde el APK con la
imagen privada. Se verificaron formato, Clippy en ambos destinos, ASan
con detección de fugas, 22 pruebas de Android locales y 1 188 de CTest.

Conservar los primeros errores de compilación y pruebas. En
`sys001iFpuStart` el recolector de datos movía el campo de la FPU antes
de la última lectura. En `sys001aztest` faltaba una guarda de compilación
en una aserción del perfil anterior. En `sys001azBtest` el control de
banderas aún esperaba el CPUID antiguo. Las tres salidas 101 se
conservaron. `sys001iFpuA` llegó a CC con la FPU funcionando y el perfil
de CPU pasó en `sys001azCtest`. Con la entrega de INT3 incluida pasaron
`sys001azDtest`, `sys001azDclippy`, `sys001iEntryAZ` y `fluidSys001az`.
Capturas `sys001az_ex-done.png` y `sys001az_ex-tail.png` y registros
`sys001az*` en los directorios locales de diagnóstico.

## Linux recibe IRQ0 y completa la calibración · APK 0.57-lab

En la SM-X910 abrir **Kernel amd64** y **Prueba extensa**.
En 0.57 el kernel de Parrot 7.5 recibió el vector 0x30 del 8259A.
El primer IRETQ volvió al RIP y RSP previos. La consola registró
`Calibrating delay loop... 98.04 BogoMIPS (lpj=164864)`. Este valor
solo describe la calibración del bucle de Linux.

| Medición | Resultado |
| --- | --- |
| Pasos al alcanzar el límite | 4 294 967 295 |
| Primera interrupción | paso 1 179 598 703 en 0xffffffff81299437 |
| Primer retorno coincidente | paso 1 179 603 260 |
| Entregas del temporizador | 1 058 227 |
| Huella de RIP y registros generales | `a3b81df12b7b594b` |
| JIT en la SM-X910 | 1 190 256 862 instrucciones y 1 185 749 297 aciertos |
| Reutilizaciones de IR | 3 827 530 240 |
| Última instrucción completada | 0xffffffff814384b9 |
| RIP al agotar el presupuesto | 0xffffffff814384bb |
| SHA-256 del APK instalado | `6adecd71df77d636bc3a6e29d271902cc67350e005b48f55a7744e43c8e90785` |
| SHA-256 del informe extenso | `08f1c69e8a238b40a31172e4a7cd7300ac69786255b5f91a04b715824af603be` |

### Siguiente requisito de CPU

La consola muestra `x86/fpu: Giving up, no FPU found and no math emulation present`.
En el ELF verificado, 0xffffffff83ae49bd prueba el bit de FPU. Si está a cero
se imprime ese mensaje y 0xffffffff83ae49cd ejecuta HLT seguido de EB FD.
Las interrupciones despiertan la CPU y el retorno conduce al mismo HLT.
El mensaje posterior de inicialización del generador aleatorio confirma
actividad del reloj. No hay avance hacia una terminal. El RIP final ocurre
dentro de la atención de una interrupción. Aumentar el límite no soluciona
la ausencia de FPU.

La otra rama llega a 0xffffffff812f1cd0 y a FNINIT en 0xffffffff812f1d0f.
Consultar la [inicialización de Linux](https://github.com/torvalds/linux/blob/master/arch/x86/kernel/fpu/init.c).
En el decodificador de usuario FNINIT se admite sin efectos. La máquina
requiere palabras de control y estado, etiquetas y registros de 80 bits
por vCPU, salvado y restauración, CR0 y excepciones. Mantener CPUID
coherente con la capacidad implementada. No forzar el salto del kernel.
La imagen ejecuta FXSAVE en 0xffffffff83ae49ee con destino relativo a
RIP en 0xffffffff83c4ade0 y lee MXCSR_MASK a +28. Probar el guardado
de 512 bytes alineados a 16, restauración de etiquetas y registros,
permisos entre páginas, MXCSR y su máscara, CR4.OSFXSR y los fallos
precisos antes de anunciar FXSR. Referencias de
[FNINIT](https://www.felixcloutier.com/x86/finit:fninit),
[FXSAVE](https://www.felixcloutier.com/x86/fxsave) y
[FXRSTOR](https://www.felixcloutier.com/x86/fxrstor).
Separar la comprobación x87 de las capacidades SIMD y XSAVE.

### Fallo reproducido en 0.56

La lectura de BSR pasó. En la primera prueba extensa, COM1 registró
un fallo de captura en cero, error 0x10 y pánico al terminar la tarea
inactiva. La prueba agotó el límite en la espera tras el pánico. El
manejador de IRQ usa POP RSP para recuperar la pila original. Una
prueba aislada reprodujo 0xD008 en lugar de 0xD000. Tras corregirlo
Linux pasó la calibración. Se añadieron [pruebas y detección de pánico](../rfc/0024-system-cpu-probe.md).
Se detuvo deliberadamente la ejecución larga de WSL de 0.56 al confirmar
el mismo bucle. Se conservan `sys001iEntryAX.log`, salida 101 por SIGTERM,
`sys001iEntryAX-stop.log` y `sys001ax_ex-full.txt`. La prueba previa
`sys001ayBefore` falló por el incremento extra. La primera corrección
dejó pendiente admitir 8F C4 en el perfil, registrado en `sys001aytest`.
Ambas salidas 101 se conservaron. El reintento pasó con `sys001ayRetry`.

### Validación de 0.57

Pasaron 195 pruebas de sistema en WSL y 190 en ARM64. La prueba con
la imagen privada se ejecutó desde la aplicación. Pasaron 307 pruebas
del decodificador, cinco de integración, 22 de Android locales y
1 188 de CTest. También pasaron formato, Clippy en host y ARM64 y
ASan de Rust con detección de fugas. Los dos informes extensos de
la tableta fueron idénticos. El intérprete en WSL coincidió en pasos,
huella, RIP, entregas, retorno y los 6 734 caracteres de COM1.
La pila al interrumpir en WSL fue 0xffffffff83203e08. Se compararon
tres controles de CPU y tres pruebas cortas. El sondeo inicial de
siete minutos venció. Se recogió el informe de la misma ejecución
ya finalizada y se amplió el sondeo a once minutos en la repetición.
Se verificaron las huellas del APK instalado, el kernel y el marcador
persistente de ARM64. Registros `sys001ay*`, `sys001iEntryAY`,
`fluidSys001ay` y capturas `sys001ay_ex-done.png` y `sys001ay_ex-tail.png`.

## Parrot activa ttyS0 y permanece en modo PIC · APK 0.55-lab

En la SM-X910 abrir **Kernel amd64** y **Prueba extensa**.
Parrot 7.5 completó REP STOSW y avanzó otros 1 620 723 pasos.
El kernel anunció una consola de texto provisional de 80 × 25,
activó ttyS0 y desactivó earlyser0. Los avisos de cambio de consola
aparecen dos veces en COM1. A continuación anunció APIC deshabilitado y
`APIC: Keep in PIC mode(8259)`. Faltan la entrega verificada de IRQ0 en
Linux, el initramfs, el disco, la terminal interactiva y el escritorio.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 179 599 282 |
| Huella de RIP y registros generales | `c6e2a849e2da72a9` |
| JIT en la SM-X910 | 512 847 019 instrucciones y 512 657 483 aciertos |
| Reutilizaciones de IR | 1 067 741 431 |
| Última instrucción completada | 0xffffffff81484924 |
| Instrucción pendiente | BSR R13,[RIP+0x2b6c9f0] en 0xffffffff81484928 |
| SHA-256 del APK instalado | `8fb9b5601643018a3d2d2e71827e556429a57c6b9e1cfb4b8a32903bcb483260` |
| SHA-256 del informe extenso | `9bf19c56155b60076ab27e776ca8b88ccd4b483df016bc72b28c6a8b4dc47974` |

El ELF muestra BSR RBX,R14 seguido por BSR R13 con fuente de 64 bits en
0xffffffff83ff1320. Probar el cálculo con RIP de la instrucción siguiente
y la conservación del destino y ZF si falla la lectura de memoria.

El primer ensayo `sys001awtest` salió con 101 por exigir el bit de
captura de instrucción con NX desactivado. La prueba ahora comprueba
ambos modos. Se conservó el registro original y se repitieron las pruebas
y Clippy con el prefijo `sys001awRetry`. Pasaron 191 pruebas de sistema
en WSL, 186 en la tableta, 305 del decodificador, cinco de integración,
22 de Android locales y 1 188 de CTest. Formato, Clippy en host y ARM64
y ASan de Rust pasaron. La imagen privada se probó desde la aplicación.
Se compararon tres informes por grupo del control de CPU, recorrido
corto y recorrido extenso. Coincidieron con WSL los pasos, huella, ELF,
parada y COM1 del recorrido extenso. Ver `sys001aw*`, `fluidSys001aw`,
`sys001iEntryAW`, `sys001aw_ex-done.png` y `sys001aw_ex-tail.png`.

## Parrot lee el reloj CMOS · APK 0.54-lab

En la SM-X910 abrir **Kernel amd64** y **Prueba extensa**.
El kernel de Parrot 7.5 ejecutó OUT 0x70 e IN 0x71 y anunció
`clocksource: jiffies`. Avanzó otros 235 516 pasos. El calendario de
laboratorio se inicia el 22 de diciembre de 2026 a medianoche UTC y
avanza con la vCPU. No sincroniza la hora con Android. Siguen pendientes
la verificación de IRQ0 en Linux, initramfs, disco, terminal y escritorio.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 177 978 559 |
| Huella de RIP y registros generales | `f43d1c75057ce737` |
| JIT en la SM-X910 | 512 068 655 instrucciones y 511 885 080 aciertos |
| Reutilizaciones de IR | 1 066 362 668 |
| Última instrucción completada | 0xffffffff81ce36f5 |
| Instrucción pendiente | REP STOSW en 0xffffffff81ce36fb |
| SHA-256 del APK instalado | `bb0b1897869480c9128e80b9bd4555254cc6b41bf4d21f6957ca9bad5d351435` |
| SHA-256 del informe extenso | `67e6bcb195ff4a0818008cd570129060d1030875d4d9d16e897ac22b0a13fca7` |

El ELF confirma la secuencia 66 F3 AB. El motor admite F3 66 AB.
Conservar el avance por elemento y la comprobación de permisos de ambas
páginas en escrituras que cruzan el límite de una página.

Pasaron 188 pruebas de sistema en WSL, 183 en la tableta, 305 del
decodificador, cinco de integración, 22 de Android locales y 1 188 de
CTest. Formato, Clippy en host y ARM64 y ASan de Rust pasaron.
La imagen privada se probó desde la aplicación. Se compararon tres
informes por grupo del control de CPU, recorrido corto y recorrido
extenso. Coincidieron con WSL los pasos, huella, ELF, parada y COM1
del recorrido extenso. Ver `sys001av*`, `fluidSys001av`, `sys001iEntryAV`
y las capturas `sys001av_ex-done.png` y `sys001av_ex-tail.png`.

## Parrot consulta los controladores de interrupciones · APK 0.53-lab

En la SM-X910 abrir **Kernel amd64** y **Prueba extensa**.
El kernel de Parrot 7.5 ejecutó OUT 0xA1, OUT 0x21 e IN 0x21 y
confirmó la máscara 0xFB. Anunció 32 IRQ, 16 preasignadas, e inició
la configuración de SRCU. Se detuvo 285 865 pasos después del punto de
0.52, al seleccionar un registro CMOS. El ELF muestra OUT 0x70,AL e
IN AL,0x71. Faltan el reloj CMOS, initramfs, disco, terminal y escritorio.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 177 743 043 |
| Huella de RIP y registros generales | `a79eca0451ad8f99` |
| JIT en la SM-X910 | 511 950 455 instrucciones y 511 771 344 aciertos |
| Reutilizaciones de IR | 1 066 176 072 |
| Última instrucción completada | 0xffffffff812efd89 |
| Acceso pendiente | OUT 0x70,AL en 0xffffffff812efd8b |
| SHA-256 del APK instalado | `5ce22127fd6a391acce52a334b55923ae7587bf89866d3cf93496d4d36e0e38d` |
| SHA-256 del informe extenso | `be60531a367d6a79c12e10068a402241cffc9f30eba8f1f0bd560d545ff1c2e5` |

El [manejador de prueba](../../shell/prisma-system/src/scenario_tests.rs)
recibió IRQ0 dos veces en WSL y en ARM64, emitió el fin de interrupción y
volvió con IRETQ. También se probaron máscaras, prioridad, cascada y el
bloqueo temporal tras STI. Falta observar la entrega dentro de Linux.

Pasaron 185 pruebas de sistema en WSL, 180 en la tableta, 305 del
decodificador, cinco de integración, 22 de Android locales y 1 188 de
CTest. Formato, Clippy en host y ARM64 y ASan de Rust pasaron.
La imagen privada se probó desde la aplicación. Tres ejecuciones por
grupo del control de CPU, recorrido corto y recorrido extenso con
informes idénticos en cada grupo. Coincidieron con WSL los pasos,
huella, ELF, parada y COM1 del recorrido extenso.
Ver `sys001au*`, `fluidSys001au`, `sys001iEntryAU` y las capturas
`sys001au_ex-done.png` y `sys001au_ex-tail.png`.

## Parrot lee el temporizador e inicia RCU · APK 0.52-lab

En la SM-X910 abrir **Kernel amd64** y **Prueba extensa**.
El kernel de Parrot 7.5 ejecutó OUT 0x43,AL con 0xC2, leyó estado,
byte bajo y byte alto de 0x40 y continuó en 0xffffffff82172019.
El perfil usa el [canal 0 del i8254](../rfc/0024-system-cpu-probe.md)
en modo 2. Linux anunció la reserva de 196 páginas para ftrace y la
inicialización de RCU con una CPU. Avanzó otros 53 350 850 pasos.
Siguen pendientes IRQ0, initramfs, disco, terminal y escritorio.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 177 457 178 |
| Huella de RIP y registros generales | `702f0aa2449b116f` |
| JIT en la SM-X910 | 511 829 630 instrucciones y 511 658 226 aciertos |
| Reutilizaciones de IR | 1 065 942 519 |
| Última instrucción completada | 0xffffffff812e7273 |
| Acceso pendiente | OUT 0xA1,AL en 0xffffffff812e7278 |
| SHA-256 del APK instalado | `918d7faa5ea957102678d0a989ba467811c5972a6c02ca0f7f2f5baf6561a035` |
| SHA-256 del informe extenso | `cc236e6ca927cb928a2e2a8897e642ac979ba412b79bcd4094e698bbc161abae` |

El ELF local muestra OUT 0xA1 con 0xFF, OUT 0x21 con 0xFB, IN 0x21
y comparación con 0xFB. Implementar las máscaras del par de controladores
[8259A](https://www.scs.stanford.edu/26sp-cs212/pintos/specs/8259A.pdf#page=17)
por máquina. Verificar inicialización, solicitudes, servicio y fin de
interrupción antes de conectar el temporizador.

Pasaron 180 pruebas de sistema en WSL, 175 en la tableta, 305 del
decodificador, cinco de integración, 22 de Android locales y 1 188 de
CTest. Formato, Clippy en host y ARM64 y ASan de Rust pasaron.
La prueba de imagen privada se hace en la aplicación. Los tres informes
extensos coincidieron entre sí y con el recorrido sin JIT en WSL en
pasos, huella, ELF, parada y los 5 289 caracteres de COM1. El control de CPU se repitió
tres veces. Las tres pruebas cortas también coincidieron.
Se conserva la nomenclatura de las pruebas comparativas de CPU.
Ver `sys001at*`, `fluidSys001at`, `sys001iEntryAT` y las capturas
`sys001at_ex-done.png` y `sys001at_ex-tail.png`.

## Parrot solicita el temporizador i8254 · APK 0.51-lab

En la SM-X910 abrir **Kernel amd64** y **Prueba extensa**.
El kernel de Parrot 7.5, ejecutado directamente por Prisma, completó
BSWAP RSI, anunció la configuración de SLUB y activó el aislamiento de
tablas de páginas. La consola termina con `Poking KASLR using i8254`.
El puerto de control 0x43 todavía no tiene un temporizador conectado.

El perfil tiene una vCPU y 96 MiB de RAM. Se ejecuta el kernel extraído
de la ISO. No se ha conectado el initramfs ni el disco. Faltan el espacio
de usuario, la terminal y el escritorio. Persisten los avisos de CPU
genérica, ACPI ausente y APIC deshabilitado.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 124 106 328 |
| Avance desde 0.49 | 61 242 270 pasos |
| Huella de RIP y registros generales | `1f54002dc15417ee` |
| JIT en la SM-X910 | 490 760 433 instrucciones y 490 630 108 aciertos |
| Reutilizaciones de IR | 1 017 201 798 |
| Última instrucción completada | 0xffffffff82172005 |
| Acceso pendiente | OUT 0x43,AL en 0xffffffff82172007 |
| SHA-256 del APK instalado | `8386e4907b720853fa1abcd418fb9a3f549fb439baad362b121ff8abd9ac021d` |
| SHA-256 del informe extenso | `c2336804a413c0a222c73bf35d77a1130799d64884000b1dc8be60a516811980` |

### BSWAP y caché de traducciones

La 0.50 (`594b2109`) habilitó BSWAP en el JIT y el intérprete.
Se usó una ejecución extensa en la SM-X910 como referencia para 0.51
(`e4706f66`). En ambas coinciden los pasos, la huella, la última
instrucción, la parada, el ELF, las instrucciones JIT y el texto de COM1.

| APK | Ejecuciones JIT sin acierto | PSS de muestra en KiB | Intervalo observado en s |
| --- | --- | --- | --- |
| 0.50 | 23 438 045 | 269 877 | 292 |
| 0.51 | 130 325 | 287 748 | 78 · 78 · 61 |

El cambio de capacidad redujo un 99,4 % los accesos JIT sin acierto.
La PSS aumentó unos 17,5 MiB entre muestras cercanas a los 1 093
millones de pasos. La tabla usa la diferencia de hora de escritura
entre la captura de progreso y el informe completo. Incluye la espera
del sondeo por ADB, de unos 15 a 20 s, y solo hay una referencia de 0.50.
No se ha medido el rendimiento de un escritorio.

- APK 0.50 de referencia, SHA-256
  `ac988ccc2f467ef90dbcff5359cd28aad8b6430fb285681f8fb6074fe5557473`.
- Informe 0.50 de referencia, SHA-256
  `677cffe1ebc8fdd8d503a26ba032de60126908b2400a6d2af1370544eda1384f`.

### Validación de 0.50 y 0.51

Pasaron 175 y 176 pruebas de sistema en WSL, 170 y 171 en la tableta,
respectivamente. Ambas versiones pasaron 305 pruebas del decodificador,
cinco de integración, 22 de Android locales y 1 188 de CTest. También
pasaron formato, Clippy en host y ARM64 y ASan de Rust con detección de
fugas. El objetivo general de CMake intentó configurar Wine y falló por
falta de flex (`sys001asSanBuild.log`, código 1). Para el núcleo C++
usar `cmake --build "$dst" --target prisma_core_tests --parallel 5`,
con `dst=$HOME/prisma-local-artifacts/sys001as-core-asan`. Quedan los
registros `sys001asSanConfig`, `sys001asSanBuildCore` y
`sys001asSanCTest` para la validación adicional con ASan y UBSan.
Las 1 188 pruebas pasaron también con ambos sanitizadores activos.

En 0.51 se repitieron el control de CPU y los dos recorridos del
kernel tres veces cada uno. Los informes de cada grupo fueron idénticos.
WSL verificó cinco muestras del ELF y coincidió con la SM-X910 en
los 4 448 caracteres de COM1, huella, pasos, entrada, hash del ELF y parada.

Procedimiento de 0.36. Prefijos de los registros para 0.50 y 0.51
`sys001ar` y `sys001as`, `fluidSys001ar` y `fluidSys001as`,
`sys001iEntryAR` y `sys001iEntryAS`. Capturas de la última versión en
`sys001as_ex-done.png` y `sys001as_ex-tail.png`, informe de la pantalla en
`sys001as_ex-full.txt`.

### Alcance del control de CPU

En la 0.51, **CPU x86-64** muestra HLT en CPL 0 con RAX=42,
#GP(0) en CPL 3 y bloqueo con el JIT desactivado. La secuencia de
interrupción incluye IRQ 32, tres IRETQ y cuatro ejecuciones JIT.
El cambio de 32 a 64 bits llega a #PF(4), INVLPG y reintento con
dato 42. Los tres controles tienen SHA-256
`6da094b1e6ecfb86a8e67024281e9b44cbbf5a7c12ca81e5391961f47a715bca`.

Tras construir el APK, la prueba complementaria de `9b8e73d3` elevó
los recuentos a 177 en WSL y 172 en ARM64. En la tableta se excluyó
`verified_lab_image` del binario auxiliar porque la imagen privada se
prueba desde el APK. La prueba complementaria confirmó que
el perfil de CPUID no anuncia x87, SSE2, AVX ni AVX2. Para FLD1,
PXOR XMM0,XMM0, VADDPS y VPADDD de la [matriz de usuario](#matriz-de-la-ruta-de-usuario)
se comprobó el rechazo en CPL 0 y 3 sin avanzar RIP ni alterar GPR,
XMM0 o banderas. La parada Unsupported del laboratorio no implementa
la entrega de #UD. Prueba de WSL y ARM64 en `sys001asProfile` y
matriz de usuario en `sys001asCoverage.log`.

El control cumple la prueba de salida del programa privilegiado mínimo
de F3-SYS-001. Sigue abierta la [matriz de ejecución de sistema](#matriz-parcial-de-ejecución-de-sistema).
No atribuir al sistema la cobertura SIMD del traductor de usuario.
Mantener el perfil de [CPUID](../../shell/prisma-system/src/mmu.rs) y
verificar cada ampliación con estado y excepciones del invitado.
La siguiente dependencia del kernel es un dispositivo de F3-SYS-002.

### Siguiente operación en Rust

La instrucción E6 43 envía 0xC2 al puerto de control. Siguen tres
lecturas del canal 0 en 0x40. El kernel comprueba el bit 6 del estado y
repite si la cuenta aún no se cargó. Modelar el reloj del invitado,
la programación del contador y las lecturas de estado y cuenta retenidos
según el [manual del 8254](https://www.cs.umb.edu/cs341/Intel8254/I8254PIT.pdf#page=8).
Probar el avance del reloj entre lecturas, las órdenes repetidas antes
de consumir un valor, el orden de los bytes, el reinicio y los permisos de
E/S. Para el canal 0 y la futura entrega de IRQ0, consultar también
[Intel, temporizadores del PCH, sección 11.1](https://cdrdv2-public.intel.com/334658/7th-gen-core-family-mobile-u-y-processor-lines-i-o-datasheet-vol-1.pdf#page=88).
Conservar la huella en la primera escritura. Evitar respuestas constantes y la redirección a puertos reales.

## Despacho de la vCPU y CMPXCHG con GS · APK 0.49-lab

La **Prueba extensa** de **Kernel amd64** en la SM-X910 completó
CMPXCHG byte GS:[RDI],CL en 0xffffffff8169082b. La primera operación
pendiente es BSWAP RSI. Linux conserva el mismo último mensaje sobre la
inicialización de memoria. El kernel amd64 de Parrot 7.5 usa arranque
directo con una vCPU y 96 MiB, sin initramfs ni disco. Persisten los
avisos de CPU genérica, ACPI ausente y APIC deshabilitado. Faltan
espacio de usuario, terminal y escritorio.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 062 864 058 |
| Avance desde 0.48 | 162 004 pasos |
| Huella de RIP y registros generales | `dbe4fefb4980e8bd` |
| JIT en la SM-X910 | 460 269 342 instrucciones y 458 449 163 aciertos |
| Reutilizaciones de IR | 963 965 054 |
| Última instrucción completada | 0xffffffff8171574a |
| Operación pendiente | BSWAP RSI en 0xffffffff8171574e |
| SHA-256 del APK instalado | `185754f16f927be1ddcd9ef1ca8b9c2d082277ef495be51c5f60f06f63202118` |
| SHA-256 del informe extenso | `05a1809bdaa215b2ee9543f443ffc9d19d5c35ed70540917d023bd133830a6b4` |

El cambio `9d69ca4d` pasó 172 pruebas de sistema en WSL y 167 en la
tableta, 305 del decodificador, cinco de integración, 22 pruebas Android
locales y 1 188 de CTest. También pasaron formato, Clippy de host y ARM64
y ASan. Se repitieron el control de CPU y los dos recorridos del kernel
tres veces cada uno. Dentro de cada grupo se obtuvieron informes
idénticos. WSL verificó cinco muestras del ELF. Con el JIT de la tableta
coinciden la huella, los pasos, la entrada, la suma del ELF, la parada
y los 4 290 caracteres de COM1.

Se conserva el procedimiento de 0.36. Prefijos de los registros
`sys001aq`, `fluidSys001aq` y `sys001iEntryAQ`. Capturas en
`sys001aq_ex-done.png` y `sys001aq_ex-tail.png`, informe en
`sys001aq_ex-full.txt`.

### Medición del cambio de caché

Durante la descompresión se estimó el intervalo entre los pasos
300 000 000 y 700 000 000 mediante interpolación lineal de las muestras
adyacentes de la pantalla. El reloj muestra segundos enteros. Las tres
pruebas por versión se ejecutaron en la misma SM-X910, en orden de
versión. Se usaron los archivos `sys001ap_ex*-state-*.txt` para 0.48
y `sys001aq_ex*-state-*.txt` para 0.49.

| APK | Tiempos estimados en s | Mediana en s | Millones de pasos por s |
| --- | --- | --- | --- |
| 0.48 | 40,0 · 40,3 · 40,6 | 40,3 | 9,9 |
| 0.49 | 29,7 · 30,1 · 30,3 | 30,1 | 13,3 |

La mediana estimada se redujo un 25 %. La medida se limita a este
tramo de CPU y memoria. El escritorio y la GPU quedan por evaluar.

En WSL se ejecutó el test release `linux::tests::verified_lab_image` con
`PRISMA_LAB_STEPS=33554432` alternando los binarios A y B en orden AB,
BA y AB. Los seis informes de IR fueron idénticos, con huella
`f1efaf7b0a5a11fd`. Los tiempos de A (0.48) fueron 12,37, 9,59 y
5,79 s. Los de B (0.49) fueron 8,03, 8,46 y 3,88 s. La variación es alta.
Se conservan los registros con prefijo `sys001PerfAQ`.

### Diagnóstico previo a 0.50

El ELF contiene 48 0F CE y dos XOR antes de escribir en [RAX].
El decodificador produce Op::Bswap y el backend ya emite REV.
Añadir la ejecución en el intérprete de sistema y admitir en el JIT
las formas de registro de 32 y 64 bits. Verificar las banderas,
la extensión a cero y los registros altos.

## Desplazamientos sobre memoria del invitado · APK 0.48-lab

La **Prueba extensa** de **Kernel amd64** en la SM-X910 completó
SAR word [RBX+0x1c],1 en 0xffffffff816f812c y el CMP siguiente.
El kernel llegó a la comparación e intercambio de un byte por GS.
El último mensaje de COM1 sigue siendo la política de inicialización
de memoria. Se mantiene el arranque directo de Linux amd64 de Parrot 7.5
con una vCPU y 96 MiB, sin initramfs ni disco. Faltan el espacio de
usuario, la terminal y el escritorio. Persisten los avisos de CPU
genérica, ACPI ausente y APIC deshabilitado.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 062 702 054 |
| Avance desde 0.47 | 2 897 pasos |
| Huella de RIP y registros generales | `bad74ec51db3f507` |
| JIT en la SM-X910 | 460 224 946 instrucciones y 458 421 367 aciertos |
| Reutilizaciones de IR | 963 832 490 |
| Última instrucción completada | 0xffffffff81690827 |
| Operación pendiente | CMPXCHG byte GS:[RDI],CL en 0xffffffff8169082b |
| SHA-256 del APK instalado | `15d459096f4856c9fb819bf172f3ea082d1a83d258a60ba4d920cb179ee32d88` |
| SHA-256 del informe extenso | `87bb87fcfd9ff85a859d77df11c5ab1a7c7ebad714aa3200b783b4e57019228e` |

El cambio `952ae45f` pasó 168 pruebas de sistema en WSL y 163 en la
tableta, 305 del decodificador, cinco de integración, 22 pruebas Android
locales y 1 188 de CTest. Se verificaron también formato, Clippy de host
y ARM64 y ASan. El control de CPU y ambos recorridos del kernel se
repitieron tres veces cada uno con informes idénticos dentro de cada
grupo. El intérprete de WSL verificó cinco muestras del ELF. En Android
y WSL coinciden la huella, los pasos, el hash del ELF, la entrada, la
parada y los 4 290 caracteres de COM1.

Se conserva el procedimiento de 0.36. Registros con prefijos
`sys001ap`, `fluidSys001ap` y `sys001iEntryAP`. Primer fallo conservado
en `sys001aptest.log` (101), corrección en `sys001apRetrytest.log` (0).
Capturas en `sys001ap_ex-done.png` y `sys001ap_ex-tail.png`, informe
en `sys001ap_ex-full.txt`.

### Diagnóstico previo a 0.49

El ELF contiene 65 0F B0 0F seguido de JNE en 0xffffffff8169082f.
En scalar.rs la lista de instrucciones con FS y GS omite CMPXCHG,
aunque el IR ya representa AtomicCmpxchg. Validar ambos resultados,
la base dinámica del segmento y los permisos incluso si la comparación
falla. Medir si se puede reutilizar antes el IR sin omitir la lectura
de los bytes con la MMU actual.

## Inicialización de memoria en Linux · APK 0.47-lab

En la SM-X910 abrir **Kernel amd64** y **Prueba extensa**. Tras
completar LOCK XADD en 0xffffffff8141e971, Linux informó de la lista
de zonas del nodo 0, con 24 478 páginas y política DMA32. También
anunció el llenado a cero de la pila y la inicialización al reservar
memoria dinámica. La última instrucción pendiente es SAR sobre memoria.

Se ejecuta el kernel amd64 extraído de Parrot 7.5 con Prisma Core
en una sola vCPU y 96 MiB de RAM. No se ha conectado el initramfs ni
el disco. Faltan la consola interactiva y el escritorio. Continúan
los avisos de CPU genérica, tablas ACPI ausentes y APIC deshabilitado.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 062 699 157 |
| Avance desde 0.46 | 1 119 860 pasos |
| Huella de RIP y registros generales | `749eae5f330087a1` |
| JIT en la SM-X910 | 460 224 053 instrucciones y 458 420 809 aciertos |
| Reutilizaciones de IR | 963 830 541 |
| Última instrucción completada | 0xffffffff816f8126 |
| Operación pendiente | SAR word [RBX+0x1c],1 en 0xffffffff816f812c |
| SHA-256 del APK instalado | `ee945723ff2d7d3a05e95dd15a1ecefcef6e34d8e5d6af124377660af5c18f59` |
| SHA-256 del informe extenso | `575e93c5656263d278e4644b2417b25c2403e7292d3eb27334a2d373a7821073` |

El cambio `6c6da637` pasó 163 pruebas de sistema en WSL y 159 en la
tableta, 305 del decodificador, cinco de integración, 22 pruebas Android
locales y 1 188 de CTest. También pasaron el formato, Clippy de host y
ARM64 y ASan. El control de CPU y ambos recorridos del kernel se repitieron
tres veces cada uno con informes idénticos dentro de cada grupo. El
intérprete de WSL verificó cinco muestras del ELF. La tableta y WSL
coinciden en la suma final, entrada, huella, recuento de pasos y parada.
Se comprobaron 4 290 caracteres de COM1 en cada recorrido extenso.

Se conserva el procedimiento de 0.36. Los registros usan los prefijos
`sys001ao`, `fluidSys001ao` y `sys001iEntryAO`. Capturas en
`sys001ao_ex-done.png` y `sys001ao_ex-tail.png`, informe de la pantalla en
`sys001ao_ex-full.txt`.

### Diagnóstico previo a 0.48

En el ELF se observa 66 D1 7B 1C y luego CMP en 0xffffffff816f8130.
La forma de registro de SAR ya existe en scalar.rs. Compartir el cálculo
con la forma de memoria, usando una lectura con permisos de escritura.
Verificar las banderas, el ancho de 16 bits y el reintento sin escrituras
parciales. Conservar el perfil de CPUID de esta prueba.

## Registros de depuración de la vCPU · APK 0.46-lab

En la SM-X910 abrir **Kernel amd64** y **Prueba extensa**. La vCPU
completó MOV DR7,RSI y se detuvo en LOCK XADD. La última línea de COM1
sigue siendo el anuncio de la caché de inodos. Se conserva la entrada
directa de 96 MiB sin initramfs ni disco. Falta la consola interactiva.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 061 579 297 |
| Avance desde 0.45 | 1 055 pasos |
| Huella de RIP y registros generales | `441f45e491fa50e2` |
| JIT en la SM-X910 | 459 836 852 instrucciones y 458 040 587 aciertos |
| Reutilizaciones de IR | 962 801 028 |
| Última instrucción completada | 0xffffffff8141e969 |
| Operación pendiente | LOCK XADD qword [RDI],RAX en 0xffffffff8141e971 |
| SHA-256 del APK instalado | `bd552e6833405b31f490e8277dc59c4ca6cfaf1ce91cfd242daa7fd7736d2ed9` |
| SHA-256 del informe extenso | `be8287f4d0c90990b41d797f7849b54c0c276561012021269664dc226520e92e` |

El cambio `9d0ec2e1` pasó 160 pruebas de sistema en WSL y 156 en la
tableta, 305 del decodificador, cinco de integración, 22 pruebas Android
locales y 1 188 de CTest. También pasaron el formato, Clippy de host y
ARM64 y ASan. El control de CPU y ambos recorridos del kernel se repitieron
tres veces cada uno con informes idénticos dentro de cada grupo. El
intérprete de WSL verificó cinco muestras del ELF. La tableta y WSL
coinciden en la suma final, entrada, huella, recuento de pasos y parada.
Se comprobaron 4 055 caracteres de COM1 en cada recorrido extenso.

Se conserva el procedimiento de 0.36. Los registros usan los prefijos
`sys001an`, `fluidSys001an` y `sys001iEntryAN`. Capturas en
`sys001an_ex-done.png` y `sys001an_ex-tail.png`, informe de la pantalla en
`sys001an_ex-full.txt`.

### Diagnóstico previo a 0.47

En el ELF se observa F0 48 0F C1 07. La instrucción TEST AL,2 en
0xffffffff8141e976 consulta el valor anterior. Conservar la propiedad
exclusiva de la RAM por una vCPU hasta confirmar toda la operación.

## Desactivación de la tabla local · APK 0.45-lab

En la SM-X910 abrir **Kernel amd64** y **Prueba extensa**. La vCPU
completó LLDT SI con el selector nulo y llegó a la inicialización de
los registros de depuración. La última línea de COM1 sigue siendo el
anuncio de la caché de inodos. Se conserva la entrada directa de
96 MiB sin initramfs ni disco. Falta la consola interactiva.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 061 578 242 |
| Avance desde 0.44 | 25 pasos |
| Huella de RIP y registros generales | `a5ef688707737984` |
| JIT en la SM-X910 | 459 836 611 instrucciones y 458 040 520 aciertos |
| Reutilizaciones de IR | 962 800 549 |
| Última instrucción completada | 0xffffffff8217c009 |
| Operación pendiente | MOV DR7,RSI en 0xffffffff8217c00b |
| SHA-256 del APK instalado | `3f4d97a403a93a44b461b6a9e33990e827be6b61ad81712072000a382d783fe6` |
| SHA-256 del informe extenso | `6cb326c2b90c3c5ea0f47f3b336a1c72288c84583992390ca9aef1487acff12e` |

El cambio `1295801e` pasó 157 pruebas de sistema en WSL y 153 en la
tableta, 305 del decodificador, cinco de integración, 22 pruebas Android
locales y 1 188 de CTest. También pasaron el formato, Clippy de host y
ARM64 y ASan. El control de CPU y ambos recorridos del kernel se repitieron
tres veces cada uno con informes idénticos dentro de cada grupo. El
intérprete de WSL verificó cinco muestras del ELF. La tableta y WSL
coinciden en la suma final, entrada, huella, recuento de pasos y parada.
Se comprobaron 4 055 caracteres de COM1 en cada recorrido extenso.

Se conserva el procedimiento de 0.36. Los registros usan los prefijos
`sys001am`, `fluidSys001am` y `sys001iEntryAM`. Capturas en
`sys001am_ex-done.png` y `sys001am_ex-tail.png`, informe de la pantalla en
`sys001am_ex-full.txt`.

El intérprete identificó tres escrituras en 0xffffffff81337dcf,
a 0x174, 0x175 y 0x176 en los pasos previos 1 061 575 826,
1 061 576 563 y 1 061 577 282. Son los índices de SYSENTER del
[mapa de MSR de Linux](https://github.com/torvalds/linux/blob/master/arch/x86/include/asm/msr-index.h).
El perfil no anuncia SEP. Linux usa la [ruta de escritura con recuperación](https://github.com/torvalds/linux/blob/master/arch/x86/kernel/cpu/common.c)
y continúa hasta LLDT. Mantener la excepción de los MSR ausentes.

### Diagnóstico previo a 0.46

En el ELF se observa 0F 23 FE. La rama selecciona DR7 y continúa en
0xffffffff8217c00e. Modelar el estado de depuración de cada vCPU
sin acceder a los registros físicos de la tableta.

## Escritura de CSTAR durante el arranque · APK 0.44-lab

En la SM-X910 abrir **Kernel amd64** y **Prueba extensa**. La escritura
en 0xc0000083 terminó sin #GP(0). En WSL se comprobaron la dirección
de WRMSR, el registro, el valor 0xffffffff81002170 y el paso siguiente
en 0xffffffff81338021. Desapareció la traza de error de COM1. La CPU
llegó a LLDT SI. Se conserva la entrada directa de 96 MiB sin initramfs
ni disco. Falta la consola interactiva.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 061 578 217 |
| Pasos desde la escritura de CSTAR | 2 403 |
| Huella de RIP y registros generales | `03754ee939af26f6` |
| JIT en la SM-X910 | 459 836 604 instrucciones y 458 040 520 aciertos |
| Reutilizaciones de IR | 962 800 547 |
| Última instrucción completada | 0xffffffff813380ab |
| Operación pendiente | LLDT SI en 0xffffffff813380ad |
| SHA-256 del APK instalado | `299fbcc575c7b334269fcafe77a5def5895747acc3ed26354ce8b2a645f710d6` |
| SHA-256 del informe extenso | `d13f61d399b32c2510f6604e6234719513e970d530a817db9d788092ab322637` |

El cambio `8677a875` pasó 154 pruebas de sistema en WSL y 150 en la
tableta, 305 del decodificador, cinco de integración, 22 pruebas Android
locales y 1 188 de CTest. También pasaron el formato, Clippy de host y
ARM64 y ASan. El control de CPU y ambos recorridos del kernel se repitieron
tres veces cada uno con informes idénticos dentro de cada grupo. El
intérprete de WSL verificó cinco muestras del ELF. La tableta y WSL
coinciden en la suma final, entrada, huella, recuento de pasos y parada.
Se comprobaron 4 055 caracteres de COM1 en cada recorrido extenso.

Se conserva el procedimiento de 0.36. Los registros usan los prefijos
`sys001al`, `fluidSys001al` y `sys001iEntryAL`. Capturas en
`sys001al_ex-done.png` y `sys001al_ex-tail.png`, informe de la pantalla en
`sys001al_ex-full.txt`.

El total bajó respecto de 0.43 al evitar la ruta de diagnóstico. El
CMOVE de esa ruta se probó por separado con GS y fallo de página.
El intérprete registró otro #GP(0) en WRMSR, 0xffffffff81337dcf, en
el paso 1 061 577 283. Linux lo manejó y llegó a LLDT. Investigar el
índice de ese MSR antes de cambiar el perfil de CPU.

### Diagnóstico previo a 0.45

En el ELF, TEST ESI,ESI seguido de JNE conduce a 0F 00 D6 con SI
igual a cero. Invalidar la LDT de la vCPU y comprobar el paso a
0xffffffff813380b0. Conservar la protección por privilegio.

## Registro de la GDT en la pila · APK 0.43-lab

En la SM-X910 abrir **Kernel amd64** y **Prueba extensa**. La vCPU de
Prisma completó SGDT en 0xffffffff81337faf. Linux informó por COM1
de un error al escribir el MSR 0xc0000083 en 0xffffffff8133801f.
La referencia registró #GP(0) en el paso 1 061 575 814. Linux
intentó escribir 0xffffffff81002170. Se detuvo al iniciar la traza
de llamadas, durante un CMOVE relativo a GS. La prueba usa el vmlinuz
extraído con 96 MiB de RAM y sin initramfs ni disco. Falta la consola
interactiva.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 061 610 895 |
| Avance desde 0.42 | 36 104 pasos |
| Huella de RIP y registros generales | `ab013e017b597acf` |
| JIT en la SM-X910 | 459 850 509 instrucciones y 458 051 905 aciertos |
| Reutilizaciones de IR | 962 827 225 |
| Última instrucción completada | 0xffffffff812e4585 |
| Operación pendiente | CMOVE RBX,qword GS:[RIP+0x2c4ca87] en 0xffffffff812e4588 |
| SHA-256 del APK instalado | `79a5dfa055558073fc5547e478554537c4f8e76890aa6893b6bae048de9306cf` |
| SHA-256 del informe extenso | `bdd44703ea9442fecb50b91be34fbd7f601d11c8c0c19a6d33acd6ca7f64c1a5` |

El cambio `42aa4f01` pasó 151 pruebas de sistema en WSL y 147 en la
tableta, 305 del decodificador, cinco de integración, 22 pruebas Android
locales y 1 188 de CTest. También pasaron el formato, Clippy de host y
ARM64 y ASan. El control de CPU y ambos recorridos del kernel se repitieron
tres veces cada uno con informes idénticos dentro de cada grupo. El
intérprete de WSL verificó cinco muestras del ELF. La tableta y WSL
coinciden en la suma final, entrada, huella, recuento de pasos y parada.
Se comprobaron 4 238 caracteres de COM1 en cada recorrido extenso.

Se conserva el procedimiento de 0.36. Los registros usan los prefijos
`sys001ak`, `fluidSys001ak` y `sys001iEntryAK`. Capturas en
`sys001ak_ex-done.png` y `sys001ak_ex-tail.png`, informe de la pantalla en
`sys001ak_ex-full.txt`.

### Diagnóstico previo a 0.44

Investigar primero WRMSR a CSTAR y después el CMOVE que aparece al
informar del error. El ELF contiene 65 48 0F 44 1D 87 CA C4 02 en
0xffffffff812e4588. Volver a comprobar SGDT en el recorrido correcto.
Si se resuelve la escritura, el flujo puede evitar la ruta de error.

## Lectura por CPU con extensión de signo · APK 0.42-lab

En la SM-X910 abrir **Kernel amd64** y **Prueba extensa**. La vCPU de
Prisma completó MOVSXD en 0xffffffff812fec9a. Linux volvió a consultar
el mismo desplazamiento relativo a GS antes de ejecutar SGDT. La
última línea de COM1 sigue siendo el anuncio de la caché de inodos.
La prueba usa el vmlinuz extraído, con 96 MiB de RAM y sin initramfs
ni disco. Falta la consola interactiva.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 061 574 791 |
| Avance desde 0.41 | 1 610 pasos |
| Huella de RIP y registros generales | `bd5f68f89ccbc858` |
| JIT en la SM-X910 | 459 835 667 instrucciones y 458 039 813 aciertos |
| Reutilizaciones de IR | 962 798 189 |
| Última instrucción completada | 0xffffffff81337fa8 |
| Operación pendiente | SGDT [RSP+6] en 0xffffffff81337faf |
| SHA-256 del APK instalado | `8e95dafea13be16e7ae43df01de9a0e653f5fef386877aec40f4536dd8de100f` |
| SHA-256 del informe extenso | `0dc14a2fcaba9297c9759e3bd170e4a00e88fec281b3a8ad03d1e17fbc21da54` |

El cambio `981bde37` pasó 148 pruebas de sistema en WSL y 144 en la
tableta, 305 del decodificador, cinco de integración, 22 pruebas Android
locales y 1 188 de CTest. También pasaron el formato, Clippy de host y
ARM64 y ASan. El control de CPU y ambos recorridos del kernel se repitieron
tres veces cada uno con informes idénticos dentro de cada grupo. El
intérprete de WSL verificó cinco muestras del ELF. La tableta y WSL
coinciden en la suma final, entrada, huella, recuento de pasos y parada.
Se comprobaron 4 055 caracteres de COM1 en cada recorrido extenso.

Se conserva el procedimiento de 0.36. Los registros usan los prefijos
`sys001aj`, `fluidSys001aj` y `sys001iEntryAJ`. Capturas en
`sys001aj_ex-done.png` y `sys001aj_ex-tail.png`, informe de la pantalla en
`sys001aj_ex-full.txt`.

### Diagnóstico previo a 0.43

El ELF contiene 0F 01 44 24 06. Guardar el límite de la GDT y su
base en diez bytes desde RSP+6. La operación siguiente se encuentra
en 0xffffffff81337fb4. Linux compara la base en RSP+8 y utiliza LTR.

## Cachés de directorios e inodos · APK 0.41-lab

En la SM-X910 abrir **Kernel amd64** y **Prueba extensa**. La vCPU de
Prisma completó ADC en 0xffffffff81a82bcd. Linux anunció 688 128 bytes
para el registro de mensajes, 8 192 entradas para la caché de directorios
y 4 096 para la de inodos. Persiste la advertencia de CPU genérica.
Faltan tablas ACPI válidas y APIC está deshabilitado. La prueba usa
el vmlinuz extraído, con 96 MiB de RAM y sin initramfs ni disco.
Falta la consola interactiva.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 061 573 181 |
| Avance desde 0.40 | 113 913 pasos |
| Huella de RIP y registros generales | `945fac2906d53353` |
| JIT en la SM-X910 | 459 835 330 instrucciones y 458 039 534 aciertos |
| Reutilizaciones de IR | 962 796 726 |
| Última instrucción completada | 0xffffffff812fec92 |
| Operación pendiente | MOVSXD R14,dword GS:[RIP+0x2c32392] en 0xffffffff812fec9a |
| SHA-256 del APK instalado | `1514bc67a5e539eff8823dcafc3a014ad50abb7ec0ff50bbe2b53ba299bda442` |
| SHA-256 del informe extenso | `f31782b1b82bbc5b750406936f26483d0eb7dfbc06e7f6ebffa524780bfc27f7` |

El cambio `fc017396` pasó 146 pruebas de sistema en WSL y 142 en la
tableta, 304 del decodificador, cinco de integración, 22 pruebas Android
locales y 1 188 de CTest. También pasaron el formato, Clippy de host y
ARM64 y ASan. El control de CPU y ambos recorridos del kernel se repitieron
tres veces cada uno con informes idénticos dentro de cada grupo. El
intérprete de WSL verificó cinco muestras del ELF. La tableta y WSL
coinciden en la suma final, entrada, huella, recuento de pasos y parada.
Se comprobaron 4 055 caracteres de COM1 en cada recorrido extenso.

Se conserva el procedimiento de 0.36. Los registros usan los prefijos
`sys001ai`, `fluidSys001ai` y `sys001iEntryAI`. Capturas en
`sys001ai_ex-done.png` y `sys001ai_ex-tail.png`, informe de la pantalla en
`sys001ai_ex-full.txt`.

### Diagnóstico previo a 0.42

El ELF contiene 65 4C 63 35 92 23 C3 02. El operando se lee en la
base de GS más 0xffffffff83f31034. La operación siguiente es LEA en
0xffffffff812feca2. COM1 está cerca del límite de 4 KiB.

## División durante el arranque · APK 0.40-lab

En la SM-X910 abrir **Kernel amd64** y **Prueba extensa**. La vCPU de
Prisma completó el DIV en 0xffffffff83b1edd3. El kernel de Parrot 7.5
registró 63 páginas de datos por CPU y volvió a mostrar sus parámetros
de arranque. Indicó que pasará `nokaslr` al espacio de usuario. Este
aviso es posterior al mensaje de desactivación de KASLR del descompresor.
Continúan el aviso de CPU genérica y la falta de tablas ACPI válidas.
La prueba usa el vmlinuz extraído con 96 MiB de RAM y sin initramfs ni
disco. Falta la consola interactiva.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 061 459 268 |
| Avance desde 0.39 | 685 380 pasos |
| Huella de RIP y registros generales | `50ac224e76c7764b` |
| JIT en la SM-X910 | 459 794 240 instrucciones y 458 008 666 aciertos |
| Reutilizaciones de IR | 962 701 345 |
| Última instrucción completada | 0xffffffff81a82bca |
| Operación pendiente | ADC dword [RSP+0x48],0 en 0xffffffff81a82bcd |
| SHA-256 del APK instalado | `ff0f22bc6fc21cc4334d8c58f3c134e02a59b6bf3cf8f1788d65708ee4442922` |
| SHA-256 del informe extenso | `3ab6c073a5e5f4fc2ba7f06185733f64128872b6ed492cc5443432258791a6d9` |

El cambio `24adc014` pasó 142 pruebas de sistema en WSL y 138 en la
tableta, 304 del decodificador, cinco de integración, 22 pruebas Android
locales y 1 188 de CTest. También pasaron el formato, Clippy de host y
ARM64 y ASan. El control de CPU y ambos recorridos del kernel se repitieron
tres veces cada uno con informes idénticos dentro de cada grupo. El
intérprete de WSL verificó cinco muestras del ELF. La tableta y WSL
coinciden en la suma final, entrada, huella, recuento de pasos y parada.
Se comprobaron 3 800 caracteres de COM1 en cada recorrido extenso.

Se conserva el procedimiento de 0.36. Los registros usan los prefijos
`sys001ah`, `fluidSys001ah` y `sys001iEntryAH`. Capturas en
`sys001ah_ex-done.png` y `sys001ah_ex-tail.png`, informe de la pantalla en
`sys001ah_ex-full.txt`.

### Diagnóstico previo a 0.41

En el ELF, 41 39 C0 compara R8D y EAX. Siguen 83 54 24 48 00 y
8B 44 24 48. El ADC suma el acarreo al dato en la pila y MOV carga el
resultado. Mantener la comprobación de escritura incluso si CF es cero.

## Inicio de la memoria por CPU · APK 0.39-lab

En la Galaxy Tab S9 Ultra SM-X910 abrir **Kernel amd64** y luego
**Prueba extensa**. El arranque directo del kernel 7.2.11 de Parrot 7.5
usa una vCPU y 96 MiB de RAM. La ruta de sistema de Prisma ejecutó
la escritura con GS de 0xffffffff81349764. Linux imprimió las zonas
DMA y DMA32, la preparación del nodo de memoria y `setup_percpu`
con una CPU. La prueba se detuvo durante esta fase. Todavía faltan
la terminal interactiva, initramfs, disco y el arranque desde la ISO.

La salida por COM1 conserva el aviso del fabricante genérico de CPU de
0.38. Linux informa que falta una RSDP válida y que falló la
inicialización de tablas ACPI. APIC quedó deshabilitado. El controlador
de interrupciones y la descripción del hardware siguen pendientes en
F3-SYS-002. El registro de arranque no certifica relojes funcionales.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 060 773 888 |
| Avance desde 0.38 | 31 828 456 pasos |
| Huella de RIP y registros generales | `588d08ab75430ef8` |
| JIT en la SM-X910 | 459 623 119 instrucciones y 457 847 580 aciertos |
| Reutilizaciones de IR | 962 051 615 |
| Última instrucción completada | 0xffffffff83b1edd0 |
| Operación pendiente | DIV qword [RSP+0x10] en 0xffffffff83b1edd3 |
| SHA-256 del APK instalado | `183922c2d0a4c4b2fcc3aaad203087a56605744938e9064921c397326cd13b29` |
| SHA-256 del informe extenso | `41d5ec65edd78ed4ed87b45ae8e8a82c28b02cbbb245b8b374e2c10e8921e7aa` |

El cambio `98a5154d` pasó 137 pruebas de sistema en WSL y 133
en ARM64 físico. También pasaron 303 pruebas del decodificador, cinco de
integración, 22 pruebas Android locales, formato, Clippy para ambos
destinos, ASan y 1 188 pruebas de CTest. Se compararon tres recorridos
breves, tres extensos y tres controles de CPU por SHA-256 dentro de cada
grupo. Se verificaron cinco muestras en WSL. El intérprete y la tableta
coinciden en la suma final del ELF, el paso de entrada,
el recuento total, la huella, la última dirección y la parada.
Se cotejaron 3 550 caracteres de COM1, sin bytes omitidos.

Mismo procedimiento de 0.36. Archivos locales con prefijos `sys001ag`,
`fluidSys001ag` y `sys001iEntryAG`. Desplazar el resultado hacia arriba
para ver las últimas líneas y el botón **Cerrar**. La captura
`sys001ag_ex-done.png` muestra la cabecera. `sys001ag_ex-tail.png`
muestra la última parte y `sys001ag_ex-full.txt` recoge el informe.

### Diagnóstico previo a 0.40

El ELF contiene 48 F7 74 24 10 en 0xffffffff83b1edd3. El kernel usa
el resto en RDX en 0xffffffff83b1edd8. Hay divisiones por RCX en
0xffffffff83b1ede0 y 0xffffffff83b1edee. El perfil admite por ahora
divisores en registros y direcciones relativas a RIP. Generalizar la
lectura de DIV e IDIV a direcciones con ModR/M y SIB en modo largo.
Revisar `instruction` en [cpu.rs](../../shell/prisma-system/src/cpu.rs),
`special_op` en [scalar.rs](../../shell/prisma-system/src/scalar.rs)
y `system_address64` en [modrm.rs](../../shell/prisma-decoder/src/modrm.rs).
Verificar por separado el cruce de página de la instrucción y del dato,
la prioridad del fallo de lectura sobre el error de división, el
desbordamiento y el reintento sin modificar RDX, RAX ni RIP al fallar.

## Consola serie temprana de Linux · APK 0.38-lab

En la SM-X910, **Kernel amd64** y **Prueba extensa** ejecutan el
vmlinuz de Parrot 7.5 con Prisma. El kernel principal ya imprime por
COM1 la versión `7.2.11+parrot7.1-amd64`, la línea de arranque, el mapa
E820 y la activación de `earlyser0`. Se ven NX, llamadas estáticas
de APIC y mensajes de PAT y ACPI. Hay cero bytes omitidos en COM1.
El último mensaje observado corresponde a la verificación temprana de
las tablas ACPI. Faltan la consola interactiva, initramfs, disco e ISO.

Linux informa de un fabricante desconocido `Prisma64 CPU`, usa la
inicialización genérica y advierte de posible inestabilidad. También
informa que falta DMI válido, que MTRR está deshabilitado y que
la CPU carece de PAT. Conservar estos diagnósticos. La línea de APIC
solo acredita el establecimiento de llamadas estáticas. Todavía
falta validar el controlador de interrupciones y los temporizadores.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 028 945 432 |
| Avance desde 0.37 | 12 350 746 pasos |
| Huella de RIP y registros generales | `c0a7aa0df43b9a68` |
| JIT en la SM-X910 | 442 063 636 instrucciones y 440 400 574 aciertos |
| Reutilizaciones de IR | 935 429 618 |
| Última instrucción completada | 0xffffffff83b6f833 |
| Operación pendiente | MOV con GS en 0xffffffff81349764 |
| SHA-256 del APK instalado | `8074fdcd6578baf01370135e43de21fcaad0ac1b89732c6b8e5ddf6832880196` |
| SHA-256 del informe extenso | `8873a9cb9612d92a32277eb96c8b85c24d90aa6f4b4ad1027241c823031efcb7` |

El cambio `5ebdc7a8` pasó 135 pruebas de sistema en WSL, incluidas
48 comparaciones de productos con x86-64 nativo, y 131 en ARM64 físico.
Pasaron también el formato, Clippy en ambos destinos, ASan, 302 pruebas
de decodificación, cinco de integración, 22 pruebas Android locales y
1 188 con CTest. La comparación con WSL incluye las cinco muestras del ELF,
su entrada, el recuento de pasos, la huella, el punto de parada y los 1 285 caracteres de COM1.
Los tres controles de CPU, los tres recorridos breves y los tres extensos
produjeron informes idénticos dentro de cada grupo.

Los registros siguen el procedimiento de 0.36, esta vez con los prefijos
`sys001af`, `fluidSys001af` y `sys001iEntryAF`. El código 101 de
`sys001afclippy.log` se debió a cuatro literales de prueba con grupos
de dígitos desiguales. Tras corregirlos, `sys001afRetrytest.log` y
`sys001afRetryclippy.log` terminaron con código 0. Captura e informe en
`sys001af_ex-done.png` y `sys001af_ex-full.txt`.

### Diagnóstico de GS previo a 0.39

Los bytes 65 C6 05 68 0D C0 02 01 escriben 1 en el byte cuya dirección
es la suma de GS.base y 0xffffffff83f4a4d4. Comprobar el RIP final
0xffffffff8134976c, el tamaño del inmediato y los permisos de página.
El filtro de segmentos en `decode_mov_rm_imm` rechaza la instrucción.
Conservar las restricciones de la ruta de usuario.

## XCHG en el kernel · APK 0.37-lab

En la SM-X910 elegir **Kernel amd64** y **Prueba extensa**. La misma
imagen amd64 de Parrot 7.5 avanzó 32 018 pasos respecto de 0.36.
Se superó XCHG AL,AH en 0xffffffff83ae0815 y REP MOVSD copió 123
elementos de 32 bits. La referencia en WSL comprueba RCX y el RIP
siguiente después de ambas instrucciones. Continúa el arranque directo
sin initramfs ni disco. Aún falta llegar a una consola interactiva.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 016 594 686 |
| Huella de RIP y registros generales | `75aea29b441db38e` |
| JIT en la SM-X910 | 438 582 867 instrucciones y 436 940 036 aciertos |
| Reutilizaciones de IR | 924 026 034 |
| Última instrucción completada | 0xffffffff8142de1c |
| Operación pendiente | MUL RDX en 0xffffffff8142de20 |
| SHA-256 del APK instalado | `3f284d0081b79710cb4038b112febdb674e686b1608bb43449d6b2047eb47893` |
| SHA-256 del informe extenso | `b5c06de9e5d2fa904baecf0b86e584bfe4e62964d9c33b937be6077a7d1ebcc1` |

El cambio `9ce79de2` pasó 131 pruebas de sistema en WSL y 128 en
ARM64 físico, 302 de decodificación, cinco de integración, 22 pruebas
locales de Android y 1 188 con CTest. Los tres informes de cada tipo
coincidieron por SHA-256 con el procedimiento de 0.36. Las cinco muestras
del ELF y el paso de entrada se mantuvieron. La comparación con el
intérprete de WSL coincide en recuento, huella, última dirección y parada.
Registros en el mismo directorio con prefijos `sys001ae`,
`fluidSys001ae` y `sys001iEntryAE`.

### Diagnóstico anterior a 0.38

Los bytes 48 F7 E2 multiplican RAX por RDX con resultado de 128 bits.
El kernel copia la mitad superior en RSI en 0xffffffff8142de23 y vuelve
a multiplicar en 0xffffffff8142de42, esta vez por RCX. Comprobar
el par RDX y RAX, las banderas CF y OF y las lecturas antes de publicar
el producto, especialmente cuando el operando también es el destino.

## Consultas PCI tempranas · APK 0.36-lab

En la SM-X910, seleccionar **Kernel amd64** y **Prueba extensa**.
Se ejecuta el vmlinuz amd64 de Parrot 7.5 con el motor Rust de Prisma.
El kernel usa OUT DX,EAX para seleccionar una dirección de configuración
en 0xCF8 e IN AX,DX para leer una palabra. La máquina de esta prueba
tiene un bus PCI vacío. La lectura devuelve 0xffff. Se superó la
parada de 0.34 en 30 965 pasos. Aún faltan la consola interactiva,
los dispositivos de almacenamiento, el initramfs y la carga desde la ISO.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 016 562 668 |
| Huella de RIP y registros generales | `91308290c3625ac8` |
| JIT en la SM-X910 | 438 572 695 instrucciones y 436 930 943 aciertos |
| Reutilizaciones de IR | 923 998 211 |
| Última instrucción completada | 0xffffffff83ae0810 |
| Operación pendiente | `86 e0` en 0xffffffff83ae0815 |
| SHA-256 del APK instalado | `ff4fbbd160b2952a440f1abdbb01e8550b70a86113d5041665a10a25a46c1882` |
| SHA-256 del informe extenso | `23424b82c6dbe00078f9eb42a0313b5f8a360197deb775ecb338580e6528d793` |

### Diagnóstico previo a 0.37

El ELF contiene MOV ECX,123, XCHG AL,AH y REP MOVSD. Comprobar el
intercambio de ambos bytes del mismo registro conservando las banderas
y los bits superiores. Con REX cambia la selección de los registros de
ocho bits. Revisar `byte_index` y `jit_safe` en
[scalar.rs](../../shell/prisma-system/src/scalar.rs). El
[decodificador](../../shell/prisma-decoder/src/decode.rs) ya genera
las dos cargas antes de ambas escrituras de registro. Tratar por separado
el caso de memoria. Su dirección relativa a RIP aún necesita el PC final
y AtomicXchg requiere validación de escritura, incluso sin LOCK.
No ampliar CPUID con estas pruebas.

### Discrepancia de 0.35 y corrección en 0.36

El APK 0.35 de diagnóstico local tenía SHA-256
`d88d79e322aa29418e497c897d041d894b871705df407f8212f724b5f78d51d6`.
Los dos motores llegaron al mismo punto, pero la huella de WSL era
`cfb74308b3e05a4b` y la de ARM64 era `91308290c3625ac8`.
Se compararon 30 966 pasos desde 1 016 531 703. Coincidieron todos los
RIP y hubo 330 diferencias de registros. Tras SUB RSP,0x88 y XOR EAX,EAX
en 0xffffffff8143622a, el estado de las banderas enmascaradas era
0x44 en el intérprete y 0x54 en ARM64. Tras PUSHFQ, el primer cambio
en los registros generales fue POP RAX en 0xffffffff8217bed5, paso
1 016 542 061. Ahora la prueba extensa comprueba ese RIP, los bits bajos
relevantes de RAX, la huella intermedia y la huella del último paso.

En el directorio de registros se conservaron `sys001iProbeAC.log`
(101, conflicto de archivos de diagnóstico) y `sys001iProbeAC2.log`
(0, prueba aislada). Se retiró esa instrumentación temporal.
`sys001acAfRed.log` reprodujo 0x246 en lugar de 0x256 (101).
Una primera corrección demasiado amplia afectó a CMPXCHG
(`sys001adtest.log`, 101). La corrección final conserva AF solo en las
operaciones lógicas de la ALU. Las pruebas y Clippy pasaron en
`sys001adRetrytest.log` y `sys001adRetryclippy.log`. También pasaron
ASan, Clippy de Android ARM64, las 301 pruebas del decodificador y
5 de integración, 22 pruebas Android locales y las 1 188 de CTest.

### Procedimiento y resultados de 0.31 a 0.36

Cada APK usa la misma imagen privada de Parrot 7.5, una vCPU y 96 MiB
de RAM. En **Kernel amd64**, comparar el resultado breve y el de
**Prueba extensa**. Repetir tres veces junto con **CPU x86-64**.
Son 54 informes. Se cotejaron por SHA-256 los grupos de tres de cada
tipo y versión. La interfaz muestra pasos incluidos los eventos de
excepción. El contador de JIT cubre instrucciones traducidas ejecutadas.

| APK | Commit | Pruebas WSL | Pruebas en la SM-X910 |
| --- | --- | --- | --- |
| 0.31 | `314086b1` | 109 | 107 |
| 0.32 | `3aac99e3` | 114 | 111 |
| 0.33 | `a7a77aab` | 118 | 115 |
| 0.34 | `b8f4740c` | 120 | 117 |
| 0.35 | diagnóstico local | 125 | 122 |
| 0.36 | `a1f78921` | 127 | 124 |

Las columnas cuentan pruebas de prisma-system. Las pruebas nativas de
referencia x86-64 solo se ejecutan en WSL y la imagen real de la tableta
se comprueba a través del APK. Salvo la discrepancia de 0.35, el recorrido extenso de
WSL con intérprete y el de la tableta con JIT coinciden en pasos, huella
de RIP y registros, última dirección y punto de parada. Se comprobaron
cinco muestras del ELF en WSL, los 64 253 108 bytes de la última muestra
en el paso 983 902 208 y la entrada a 0x3adeec0 en el paso 983 936 039.

La serie se reproduce en Ubuntu 22.04 con el procedimiento de prueba
extensa de este archivo y `PRISMA_LAB_STEPS=4294967295`. En
`~/prisma-logs/F3-WN-019-20261221/` consultar `sys001iEntryY.log`,
`sys001iEntryZ.log`, `sys001iEntryAA.log`, `sys001iEntryAB.log`,
`sys001iEntryAC.log` y `sys001iEntryAD.log` con sus archivos `.exit`. Los registros del APK
tienen prefijo `fluidSys001` y sufijos y, z, aa, ab, ac y ad. Los informes
físicos y las capturas se guardaron localmente bajo
`%LOCALAPPDATA%\Prisma\diagnostics\SM-X910-20261221\desktop`.
Se conservan el primer diagnóstico de Clippy en `sys001aaclippy.log`
(código 101) y su repetición satisfactoria en `sys001aaRetryclippy.log`.

## Cambio de código durante el arranque · APK 0.34-lab

El ELF contiene CALL en 0xffffffff821861dd. En WSL se comprueban
los cinco bytes de RAM en 0x21861dd en dos momentos de la ejecución.
En el paso 983 936 038 son `e8 96 98 00 00`. En el paso 1 013 462 586
son `2e 2e 2e 31 c0`. Tras ejecutar el XOR se comprueban RAX a cero,
los bits de estado definidos y RIP en 0xffffffff821861e2. El programa
de prueba aislado en ARM64 verifica la invalidación del JIT al cambiar
solo el último byte. En el APK físico el informe de kernel acredita el
avance de 3 069 117 pasos hasta OUT DX,EAX.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 016 531 703 |
| Huella de RIP y registros generales | `ebf48ec0d08f084b` |
| JIT en la SM-X910 | 438 561 049 instrucciones y 436 922 922 aciertos |
| Reutilizaciones de IR | 923 973 561 |
| Última instrucción completada | 0xffffffff8213bfbd |
| Operación pendiente | `ef` en 0xffffffff8213bfc2 |
| SHA-256 del APK instalado | `733e7ad0788d0b6790559e08f1fa8241eed4a06667366b0cb15de4b5ffd24907` |
| SHA-256 del informe extenso | `af9d77374d62da08c248ef031e9f10523965aeefbe34193f9f9680c1223c8047` |

## Selectores de segmento e IRETQ · APK 0.33-lab

En la SM-X910 el kernel superó MOV EAX,SS en 0xffffffff812ec5db y
avanzó 1 038 407 pasos más. El control de regresión usa los mismos 20
bytes del kernel. Comprueba PUSH RSP, el ajuste del valor guardado,
PUSHFQ, MOV EAX,CS, el inmediato de retorno con extensión de signo
y el IRETQ a 0xffffffff812ec5ef con la pila original.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 013 462 586 |
| Huella de RIP y registros generales | `7867098791e74262` |
| JIT en la SM-X910 | 437 864 488 instrucciones y 436 226 636 aciertos |
| Reutilizaciones de IR | 921 099 949 |
| Última instrucción completada | 0xffffffff821861da |
| Operación pendiente | `2e 2e 2e 31` en 0xffffffff821861dd |
| SHA-256 del APK instalado | `3fd67dac4af2b61602b1563fae556f0b6797a8f9c1c7edb9e7b0d6ad594881b0` |
| SHA-256 del informe extenso | `9f7bd5cdbae7a89f693639c9bf2125bd4311d566540f0818c16fb807006981d7` |

## Operaciones aritméticas y lógicas con LOCK · APK 0.32-lab

La versión 0.32 ejecutó `LOCK OR byte ptr [R13+0x3d],0x80` y avanzó
28 456 855 pasos más hasta el inicio de un marco de retorno del kernel.
El siguiente MOV lee el selector de pila, seguido de PUSH RAX y PUSH RSP.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 1 012 424 179 |
| Huella de RIP y registros generales | `dc2426bc1762fefa` |
| JIT en la SM-X910 | 437 636 014 instrucciones y 435 998 199 aciertos |
| Reutilizaciones de IR | 920 127 984 |
| Última instrucción completada | 0xffffffff83b6e15f |
| Operación pendiente | `8c d0` en 0xffffffff812ec5db |
| SHA-256 del APK instalado | `517aa3879b7e547bd6735b5057033026a515831897b0dcebbc0b54ffcb0660fd` |
| SHA-256 del informe extenso | `1b1f046401a58133f629d60dbbf031b4fe3d406b5d4e79a2f3593e3c3637e527` |

## Escritura condicional en la pila · APK 0.31-lab

En el ELF verificado, `0f 94 44 24 2a` guarda el resultado de ZF en
RSP+0x2a. Siguen TEST RCX,RCX y otro SETE en RSP+0x2b. El recorrido
superó ambas instrucciones y llegó a `f0 41 80 4d 3d 80` en
0xffffffff812fdd14, un LOCK OR de un byte en R13+0x3d. El nuevo
punto de parada queda 11 244 pasos después del anterior.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 983 967 324 |
| Huella de RIP y registros generales | `6404c71a7c22cba2` |
| JIT en la SM-X910 | 427 388 538 instrucciones y 425 751 349 aciertos |
| Reutilizaciones de IR | 893 568 853 |
| Última instrucción completada | 0xffffffff812fdd0e |
| SHA-256 del APK instalado | `daef37d98dd7278173c44eeef3223261ecdb2a47852dc89cffd893f6a418c39e` |
| SHA-256 del informe extenso | `facdbe11fbabca8dbe4bbc5fbe8c6b3082e9222fb9c41ad72f0634a454fe6636` |

La prueba `setcc_and_fs_cmov_memory_all_conditions_and_flag_combinations`
verifica 512 casos con base e índice extendidos, desplazamiento
negativo, conservación de los registros, banderas y bytes vecinos.
`kernel_sete_writes_adjacent_bytes_using_live_flags` comprueba los
dos resultados y reutiliza la decodificación. La prueba de SETNP
relativo a RIP observa #PF(3) incluso con resultado cero y reintenta
la misma instrucción después de restablecer el permiso de escritura.

## Contador de la CPU invitada · APK 0.30-lab

En la SM-X910, seleccionar **Kernel amd64** y después **Prueba extensa**.
Prisma ejecuta directamente el vmlinuz amd64 de Parrot 7.5 con su motor
Rust, una vCPU y 96 MiB. La CPU de sistema sigue en F3-SYS-001. Faltan
la consola interactiva, el initramfs, el disco y el arranque por el
cargador de la ISO. ARM64 con PRoot sigue siendo un perfil independiente.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 983 956 080 |
| Huella de RIP y registros generales | `126a8acd97f5c38a` |
| JIT en la SM-X910 | 427 384 377 instrucciones y 425 748 239 aciertos |
| Reutilizaciones de IR en la SM-X910 | 893 559 878 |
| Última instrucción completada | 0xffffffff81435d66 |
| Operación pendiente | `0f 94 44 24 2a` en 0xffffffff81435d6b |
| SHA-256 del APK instalado | `fcc8d54ebd2c81b17a79f14d2789f158f9c09ae05de7b83a4d8a283c5f09bdf6` |
| SHA-256 del informe físico extenso | `cc728bc53a97b018ed6bcfc06f471f5371207b1d76fd486aedbfb1045853852e` |

La primera instrucción del kernel principal se ejecutó en el paso
983 936 039. Los 64 253 108 bytes de la descompresión coinciden con la
referencia calculada con libzstd. La versión 0.30 superó el incremento
del contador de GS en 0xffffffff81412c29. El ELF contiene INC, CALL,
DEC y JE. Las operaciones sobre el contador tienen desplazamientos
distintos pero la misma dirección efectiva. Una prueba aislada emplea un
RET local como destino de CALL. El APK ejecuta la rutina de Parrot.

### Verificación de las versiones 0.25 a 0.30

En `6da84267` el intérprete de WSL coincidió con la tableta en contador, huella y
ambas direcciones. La suite con el recorrido extenso pasó 106 pruebas en
195,14 s. Pasaron 104 pruebas del ejecutable ARM64. La imagen real se ejecutó
por separado desde el APK. También pasaron las 299 pruebas unitarias y
cinco de integración del decodificador, formato, Clippy en WSL y ARM64,
ASan en WSL, 22 pruebas de Android y 1188 de CTest.

Las versiones 0.25 a 0.30 corresponden a `d744d08f`, `0e2eddae`,
`35dfe7a6`, `d8012497`, `d7b55077` y `6da84267` en ese orden. Los registros
y códigos de salida quedan en `~/prisma-logs/F3-WN-019-20261221/`.
Ver `sys001iEntryS.log` hasta `sys001iEntryX.log` y sus archivos
`.exit`. La compilación se registra en `fluidSys001x.log`. Comparar con
`sys001x_ex*-full.txt` en
`%LOCALAPPDATA%\Prisma\diagnostics\SM-X910-20261221\desktop`.
Entre la 0.19 y la 0.30 se cotejaron los 36 informes extensos, 36 breves y
36 controles de CPU en grupos de tres por versión y tipo mediante SHA-256.

## CMP y TEST relativos a RIP · APK 0.29-lab

El recorrido cambió en el descompresor. La primera instrucción del
kernel se completó en el paso 983 936 039. El control de 16 777 216
pasos tiene la huella `0cce14553bb9ed85`. La lectura del dato a través
de GS se completó en 0xffffffff81430937 y el flujo llegó al incremento
del contador en GS en 0xffffffff81412c29. Las trayectorias de 0.28 y
0.29 divergen antes del #PF de 0.28. La prueba aislada confirma la
corrección de esa dirección. Este ensayo de arranque no demuestra una
nueva visita a la instrucción que causó el fallo.

| Medición | Resultado |
| --- | --- |
| Pasos completados | 983 950 042 |
| Huella de RIP y registros generales | `6133e939f4f523d4` |
| JIT en la SM-X910 | 427 381 273 instrucciones y 425 745 559 aciertos |
| Reutilizaciones de IR en la SM-X910 | 893 555 261 |
| Última instrucción completada | 0xffffffff8218f370 |
| SHA-256 del APK instalado | `397fa66a0082781c914264835f97a9f112c9de6793aa36b147f37ecbdcef0dfc` |
| SHA-256 del informe físico extenso | `18fdf5e0e4a83cfc05e338d65899d1cab4bbaa331e3d02e51e70e6458e011560` |

### Reproducción de la corrección

En la SM-X910 abrir **Kernel amd64** y tocar **Prueba extensa** al
terminar el control breve. El perfil usa 96 MiB, una vCPU, el vmlinuz
de Parrot 7.5 y `nokaslr`. Arranca en 0x1000200 desde el APK. Cada prueba
reinicia la CPU y la RAM. No se usa el perfil ARM64 para ejecutar el ensayo.

La 0.28 produjo un #PF espurio al leer 0x1d93968 en vez de
0xffffffff832079d8. La prueba `parrot_cmp_reads_high_half_data_then_branches_on_unsigned_borrow`
recrea los bytes y direcciones reales de CMP y JB. Primero retira la página
de datos y comprueba que CR2 contiene la dirección lineal correcta.
Después la mapea en modo de solo lectura y comprueba el salto para tres
valores, sin alterar RDI ni la memoria. Hay pruebas para los dos órdenes de
CMP y para TEST, con desplazamientos negativos y positivos.

El primer ciclo `sys001wtest` salió con código 101 al detectar una
trayectoria distinta en el descompresor. Se identificó el primer CMP
corregido en el paso 328 741, en 0x4dc5265, con los bytes
`48 3b 05 fc f9 04 00`. La referencia correcta es 0x4e14c68. Antes se
leía 0x4f9fc. En `sys001iWshort.log` se verificó el cambio y la misma
huella SHA-256 del primer MiB. En `sys001iRetraceW.log` se midieron los
nuevos pasos de los puntos de control. Esa ejecución terminó con código
101 en 0xffffffff81430937 al faltar TEST con inmediato y base GS.
Se mantuvieron los cinco SHA-256
de referencia calculados por libzstd. La prueba de AH y SPL se conserva
en `kernel_movzx_ah_distinguishes_bare_rex_from_no_rex`.

Para repetir en WSL, usar los comandos de la sección de la 0.18 con
`PRISMA_LAB_STEPS=4294967295`. Comparar las cinco líneas de verificación,
la entrada, el contador, los RIP y la huella de los registros generales
contra el resultado del APK. El contador incluye los pasos de entrega de
excepciones. La huella no certifica todo el estado del sistema.

El decodificador ya incluía el inmediato en el RIP siguiente de F6 y F7.
La ruta de sistema acepta ahora la variante de TEST sobre memoria con FS
o GS. Se comprueban la base activa en cada lectura, el fallo de la segunda
página, el inmediato de 32 bits con signo sobre un dato de 64 y el salto
condicional posterior. Se conservan los avisos de Clippy en
`sys001wBclippy.log` y `sys001wCclippy.log` con código 101.
Se retiró el punto y coma sobrante y se agruparon los dígitos del literal
del test. El cuarto ciclo pasó sin suprimir avisos.

## Diagnóstico de la parada del kernel · APK 0.28-lab

La 0.28 reproduce el contador y la huella de la 0.27. Se añadió
el registro acotado de la última excepción entregada, el estado de IRQ y
los saltos de la mitad alta que se apartan de los 15 bytes siguientes.
El APK presenta hasta tres saltos en orden inverso. El intérprete de
prueba conserva doce. No se toca la pila ni se leen instrucciones
posteriores a HLT para reconstruir esos saltos.

La SM-X910 registró #PF(0) en 0xffffffff81474069 en el paso 983 951 001.
CR2 contenía 0x1d93968. El desensamblado del ELF identifica
`48 3b 3d 68 39 d9 01`, CMP RDI con el dato en RIP siguiente + 0x1d93968.
La dirección correcta es 0xffffffff832079d8. El controlador de excepciones
tempranas tomó el salto de 0xffffffff83aff0ab hacia 0xffffffff83aff11d
y llamó indirectamente a 0xffffffff81337ad0. Se ejecutó HLT en
0xffffffff81337add con las IRQ enmascaradas. La dirección de reanudación
era 0xffffffff81337ade. La llamada está dentro de un bucle. Se preserva
la parada tal como ocurrió y se corrige la dirección de la lectura.

- APK instalado con SHA-256
  `4a2bdd73c8c88825221c110f11c9140cc373729768ce13b1ccb2cf7ad93658c4`.
- Informe extenso con SHA-256
  `c13286a65935b0ac5381e5cc0800ac132d43b6688e94798118a4370bedb22961`.
- Las 99 pruebas del ejecutable ARM64 pasaron en la tableta. Los ensayos
  con imagen se realizaron directamente desde el APK.

## CALL relativo con CS y primera parada HLT · APK 0.27-lab

Tras 960 instrucciones adicionales el kernel llegó a HLT.
La versión 0.27 muestra `Control(Halted)` y los bytes del salto de
reanudación. La instrucción que detuvo la vCPU es `f4` en la posición
anterior. El salto posterior todavía no se ejecutó.

| Medición | Resultado |
| --- | --- |
| Instrucciones completadas | 983 951 098 |
| Huella de RIP y registros generales | `583446b9ed07f49a` |
| JIT en la SM-X910 | 427 381 601 instrucciones y 425 745 841 aciertos |
| Reutilizaciones de IR en la SM-X910 | 893 556 094 |
| Última instrucción completada | 0xffffffff81337add |
| RIP de reanudación | 0xffffffff81337ade |
| SHA-256 del APK instalado | `5ad619d84a1f8c2a9c04bfed7813575e0180bacf582a8485f8e2d131363a2c40` |
| SHA-256 del informe físico extenso | `36beeefad8d402fb87b834ff8857fbed4904eb1580c344e377623145d838fda4` |

En `sys001utest.log` se conserva el primer fallo con código 101. El
test de lectura de código esperaba #PF(16) con NXE apagado. Ahora
comprueba los dos casos, #PF(0) sin NXE y #PF(16) con NXE.
El ciclo `sys001uBtest` y Clippy pasaron tras el ajuste del test.
La comparación nativa en Linux x86-64 verificó 168 casos de operaciones
de bits. En Android pasaron 97 pruebas Rust con la imagen de prueba
sintética y el APK usó el kernel real por separado.

En WSL, las 99 pruebas de sistema con el recorrido completo pasaron en
260,15 s. El contador y la huella se reprodujeron en el intérprete.

## Cadenas de bits en memoria · APK 0.26-lab

Las formas que usan un registro como índice recorren la memoria en
ambas direcciones. En la tableta el kernel superó la secuencia de
LOCK BTS, JB y LOCK INC. La siguiente parada fue `2e e8 d9 9a 71 00`
en 0xffffffff81a74e21. El desensamblado del ELF indica un CALL relativo
con prefijo CS a 0xffffffff8218e900 y retorno a 0xffffffff81a74e27.

| Medición | Resultado |
| --- | --- |
| Instrucciones completadas | 983 950 138 |
| Huella de RIP y registros generales | `4112f0e9d6470b5f` |
| JIT en la SM-X910 | 427 381 311 instrucciones y 425 745 569 aciertos |
| Reutilizaciones de IR en la SM-X910 | 893 555 313 |
| Última instrucción completada | 0xffffffff81a74e1e |
| SHA-256 del APK instalado | `c85c16567756ebe6c766b83da6c9f3a4620a3fe8e463a7c021c0fef42622d8e5` |
| SHA-256 del informe físico extenso | `69269b9c1644ae2f5f8a2bbdaba2355ac17cbd73f84b117e08500e774532afcc` |

El primer ciclo `sys001ttest.log` salió con 101. La imagen de paginación
ya escribe 41 en 0xc000. El nuevo caso de prueba suponía que ese valor
era cero. Se fijó una marca explícita para verificar que el cambio en
0xc008 no afecte a 0xc000. Se conservan el registro y el código original.
Pasaron `sys001tBtest` y `sys001tBclippy` tras la corrección.

El ensayo extenso de WSL en `sys001iEntryT.log` pasó con las 96 pruebas
en 235,98 s. El ejecutable ARM64 pasó 95 pruebas. El ensayo con el
archivo de la imagen se ejecutó desde el APK en la tableta.

## INC y DEC con LOCK · APK 0.25-lab

En `d744d08f`, las formas de memoria de 16, 32 y 64 bits se ejecutan con
la RAM en posesión exclusiva de una vCPU. La instrucción que antes detenía
el kernel modificó su contador y el recorrido avanzó 1854 instrucciones.
El kernel llegó a `LOCK BTS QWORD PTR [RIP-0x5bbd2d],RAX` en
0xffffffff83b05bc4. La base está en 0xffffffff83549ea0. El salto JB
siguiente depende del bit previo.

| Medición | Resultado |
| --- | --- |
| Instrucciones completadas | 983 949 670 |
| Huella de RIP y registros generales | `2f8172bdb9763479` |
| JIT en la SM-X910 | 427 381 214 instrucciones y 425 745 559 aciertos |
| Reutilizaciones de IR en la SM-X910 | 893 555 106 |
| Última instrucción completada | 0xffffffff83b05bc1 |
| SHA-256 del APK instalado | `26cf9755dab06340efcac09372fed810ff56bb0f4561f499f92ecaa4904d6d84` |
| SHA-256 del informe físico extenso | `bcd7238240c80cad0d7df32aa01bc776355d408ef7b3ecade32a94529de20d4f` |

Pasaron 92 pruebas en la tableta y 93 en WSL. La prueba extensa del
intérprete en `sys001iEntryS.log` alcanzó el mismo punto en 232,76 s
para la suite completa. Los tres informes físicos extensos coinciden.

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
La versión 0.25 superó esta parada.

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
| INC y DEC con LOCK | IR y MMU con acceso exclusivo durante el paso | CF, desbordamiento, índices y fallo sin escritura parcial | `locked_inc_dec_preserve_carry_and_obey_operand_width` y 0.25 |
| Cadenas de bits | IR de sistema con índice firmado o inmediato | Posición de la palabra, CF, JB, rechazo de LOCK BT y fallo al cruzar página | `locked_bts_rip_publishes_the_old_bit_to_the_next_jump` y 0.26 |
| CALL directo con CS | CALL rel32 en modo largo con prefijo en caché | Retorno, dirección de destino, fallo de pila y de lectura de código | `cs_call_checks_fetch_and_stack_before_commit` y 0.27 |
| CMP y TEST relativos a RIP | Dirección calculada con la longitud completa | Orden, JB, CR2 y permisos de la página | `parrot_cmp_reads_high_half_data_then_branches_on_unsigned_borrow` y 0.29 |
| TEST inmediato con FS y GS | IR con base actual y lectura paginada | Extensión con signo, cruce de página y JE | `segmented_test_immediate_reads_live_base_and_includes_the_immediate_in_rip` y 0.29 |
| INC y DEC con FS y GS | IR de memoria con acceso de escritura | Cambio de base, CF, JE y fallo en segunda página | `gs_kernel_counter_roundtrips_across_call_and_drives_je` y 0.30 |
| SETcc en memoria | Select y StoreMem de un byte | 16 condiciones, 32 estados de banderas y reintento tras #PF | `kernel_sete_writes_adjacent_bytes_using_live_flags` y 0.31 |
| ADD, OR, AND, SUB y XOR con LOCK | IR y acceso exclusivo a memoria en una vCPU | Cuatro tamaños, inmediatos relativos a RIP, 80 casos nativos y reintento | `kernel_lock_or_updates_one_byte_and_reloads_on_cache_hit` y 0.32 |
| MOV desde registro de segmento | ModR/M de sistema y MMU | Seis selectores, bases, 16 a 64 bits, fallo de escritura y retorno IRETQ | `kernel_segment_pushes_construct_a_same_ring_iretq_frame` y 0.33 |
| XOR con prefijos CS | Decodificación y JIT de registros | Cambio de CALL a XOR, variación del ModR/M e invalidación del bloque | `replaced_kernel_call_refetches_prefixes_and_last_modrm_byte` y 0.34 |
| IN y OUT | Despacho de puertos privado por máquina | Ancho, permisos, ambas palabras de configuración PCI y aislamiento de COM1 | `kernel_early_pci_word_query_selects_each_lane_on_the_empty_bus` y 0.36 |
| XCHG de registros | Dos cargas, dos escrituras, AH en intérprete y SPL con REX en JIT | Estado de RAX, RSP y banderas tras intercambio y repetición | `kernel_xchg_swaps_both_halves_of_ax_without_touching_flags_or_rsp` y 0.37 |
| XCHG de memoria | AtomicXchg y MMU en una vCPU | RIP, GS, #PF de escritura, reintento con y sin LOCK | `xchg_memory_faults_as_write_before_changing_either_operand` y 0.37 |
| MUL e IMUL de un operando | IR de producto completo, UMulHi y SMulHi | Alias de AH y RDX, CF, OF, fallo de lectura y 48 casos nativos | `differential_pair_products_against_native_x86_64` y 0.38 |
| MOV inmediato con FS o GS | Decodificación exclusiva de sistema, LoadSegBase y StoreMem | RIP final, cambio de base, último byte del código y reintento de escritura | `kernel_gs_immediate_byte_store_tracks_base_and_refetches_the_immediate` y 0.39 |
| DIV e IDIV de 8 a 64 bits | Decodificación de sistema y lectura por MMU | Pila, SIB, FS, GS, #PF, #DE, alias de AH y reintento | `kernel_stack_divisor_is_read_again_after_rsp_changes` y 0.40 |
| ADC y SBB | IR escalar y accesos paginados | Acarreo, préstamo, escritura y fallos de página | `carry_memory_write_fault_retries_without_consuming_input_cf` y 0.41 |
| MOVSXD con FS y GS | IR escalar y MMU | Base dinámica, extensión de signo y #PF de lectura | `kernel_movsxd_reads_live_per_cpu_dword_on_every_hit` y 0.42 |
| SGDT y SIDT | CPU de sistema y MMU | Registros de la vCPU, CPL 3, #PF y restauración con LGDT | `saved_gdt_restores_the_table_used_by_ltr` y 0.43 |
| WRMSR y RDMSR de CSTAR | vCPU de sistema | #GP, separación de LSTAR y CPL | `guest_wrmsr_cstar_delivers_gp_without_losing_the_previous_target` y 0.44 |
| CMOVcc de memoria con FS y GS | IR escalar y MMU | 512 combinaciones y #PF con ZF a cero | `kernel_gs_cmove_checks_the_source_even_when_zf_is_clear` en la suite física |
| LLDT y SLDT en registros | Descriptores de la vCPU | TI, CPL, #GP, #NP, #PF y reintento | `kernel_lldt_si_invalidates_a_cached_local_table_but_not_the_gdt` y 0.45 |
| MOV de DR0 a DR3, DR6 y DR7 | Control por vCPU | Privilegios, #GP, reinicio y rechazo de puntos activos | `kernel_debug_reset_and_aliases_use_only_guest_registers` y 0.46 |
| XADD con y sin LOCK | IR escalar y MMU de una vCPU | Cuatro anchos, alias, RIP, #PF y reintento | `kernel_locked_xadd_returns_the_old_qword_to_the_following_test` y 0.47 |
| SAR, SHR, SHL, ROL y ROR en memoria | vCPU de sistema y MMU | Cuatro anchos, CL, inmediato, FS, GS y #PF | `differential_memory_shifts_against_native_x86_64` y 0.48 |
| CMPXCHG por FS o GS | AtomicCmpxchg en la MMU | Base por CPU, JNE, RIP y #PF | `kernel_gs_compare_exchange_reloads_the_per_cpu_base_before_jne` y 0.49 |
| BSWAP de 32 y 64 bits | Op::Bswap, intérprete y REV W/X | Banderas, 16 registros y extensión a cero | `bswap_all_registers_preserves_flags_and_zero_extends_dwords` y 0.50 |
| FLD1, FLDZ y FNINIT | Estado x87 de la vCPU | Comparación con la CPU x86 del host, CPL 3 y aislamiento | `compare_x87_stack_and_abridged_tags_with_native_fxsave64` y 0.58 |
| FXSAVE y FXRSTOR | Decodificador de memoria, MMU y vCPU | Áreas de 512 bytes, cruce de páginas, etiquetas, XMM, MXCSR | `x87_context_roundtrip_keeps_logical_stack_physical_tags_xmm_and_software_bytes` |
| FWAIT, FNCLEX, FLDCW, FNSTCW, FNSTSW y CLTS | Control x87 | #NM, #MF, enmascaramiento, CPL y reinicio | `x87_stack_overflow_masked_and_pending_unmasked_fault` y 0.58 |
| INT3 | Vector 3 de IDT | Puerta de trampa e interrupción, #GP y #NP | `int3_user_gate_checks_dpl_and_presence_before_committing_rip` y 0.58 |
| LFENCE, MFENCE y SFENCE | IR y barreras ARM64 | ModR/M, reemplazo de código y permisos | `fence_aliases_serialize_and_translate_to_the_correct_arm_barriers` y 0.59 |
| MOVAPS, MOVUPS, MOVDQA, MOVDQU, XORPS, PXOR y PADDD | Registros XMM y MMU | Fallos precisos, alias y cruces de página | `compare_xmm_integer_lanes_against_native_sse2` y `xmm_memory_fault_is_atomic_and_retry_revalidates_the_second_page` |
| LDMXCSR y STMXCSR | Control de la FPU | Máscara y alineación | `mxcsr_roundtrips_without_16byte_alignment_and_rejects_reserved_bits` |
| BTS con DS | Actualización de memoria | REX e invalidación del código parcheado | `kernel_lock_to_ds_patch_keeps_the_rex_index_and_invalidates_cached_bytes` y 0.59 |
| SHLD y SHRD | Intérprete de sistema, registros y MMU | Comparación con x86, límites de página, FS, GS y reintento | `differential_double_shifts_against_native_x86_64` y 0.60 |
| Sondeo PCI directo | Puertos virtuales 0xCFB, 0xCF8 y 0xCFA | Privilegios, anchos y registro de dirección | `linux_pci_probe_preserves_the_address_and_the_legacy_probe_finds_no_bus` y 0.61 |
| PAUSE | Despacho directo de la vCPU | Límite de página, RET, RCX, STI y sustitución por REP STOSB | `pause_retires_once_without_touching_string_operands_or_flags` y 0.62 |
| VADDPS y VPADDD | Perfil de sistema limitado | Rechazo con registros conservados en CPL 0 y 3 | `system_profile_rejects_unadvertised_vector_examples_without_retiring` |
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
