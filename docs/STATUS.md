# Prisma — Estado del proyecto (verificado en fuente)

## Checkpoint del 23 de diciembre de 2026

**Siguiente entrega [E1 del MVP](MVP-PARROT-X86.md).** Integrar en el APK la
selección de la ISO, GRUB y COM1. En `bf27943f` el diagnóstico con
Prisma Core en la SM-X910 ya ejecuta el kernel desde el GRUB de
Parrot y enumera el dispositivo VirtIO. Sigue pendiente comprobar
la raíz Live. El APK 0.80 mantiene su consola de diagnóstico anterior.

## Corte de sistema completo del 22 de diciembre de 2026

[Plan maestro](PLAN-PRISMA-PARROT-X86.md) · [Cómo reanudar](HANDOFF/PRISMA-PARROT-X86-SM-X910.md) · [Tareas](BACKLOG.md#sistema-x86-64-en-android)

Parrot ARM64 comparte el kernel Android. El ensayo de la ISO amd64 en QEMU
llegó a Live. Prisma Core ejecuta el kernel amd64 de Parrot y una shell
interactiva de BusyBox con un initramfs de diagnóstico. La instalación persistente sigue pendiente.
Firefox ESR en Linux ARM64 falló incluso con contenido local y la
navegación Android queda excluida de su aceptación. Tampoco se ha acreditado
la aceleración del escritorio x86. El laboratorio se archivó por separado.
Accesos locales verificados en `32df7e12`. Persisten fallos de pestañas en Firefox ESR ARM64.

El [APK 0.80 de laboratorio](HANDOFF/CPU-SM-X910.md) en la SM-X910
descomprimió la imagen de Parrot amd64 con su propio código x86
ejecutado por Prisma. Los 64 253 108 bytes coincidieron por SHA-256.
La primera instrucción en 0x3adeec0 se completó en el paso 983 936 039.
Se activó la consola serie temprana del kernel principal en COM1.
Linux usó la inicialización genérica para `Prisma64 CPU` y advirtió
sobre posible inestabilidad. Linux informó que faltan tablas ACPI válidas,
deshabilitó APIC y asignó 63 páginas por CPU. Linux anunció las cachés de
directorios e inodos. Linux configuró CSTAR, invalidó la LDT y escribió DR7.
Tras LOCK XADD, Linux informó de 24 478 páginas y de la política DMA32.
Tras BSWAP, Linux anunció SLUB y el aislamiento de tablas de páginas.
El i8254 en modo 2 respondió a Linux, que inició ftrace y RCU.
Linux consultó el 8259A y anunció 32 IRQ. El manejador de prueba recibió
IRQ0 dos veces. En 0.57 se verificaron IRQ0 e IRETQ en el kernel.
Linux leyó el reloj CMOS de laboratorio y anunció jiffies.
Linux activó ttyS0 y desactivó earlyser0. Continuó en modo PIC.
La corrección de POP RSP resolvió el pánico al atender la interrupción.
El kernel completó la calibración, inicializó la FPU y usó FXSAVE.
Pasó INT3, LFENCE y SHRD. Linux activó una CPU e inicializó devtmpfs.
Linux agotó el sondeo del bus PCI vacío y anunció `vgaarb: loaded`.
Superó PAUSE, configuró las tablas TCP y UDP y registró el RTC.
Con el initramfs de diagnóstico Linux ejecutó XADD con GS y liberó el
initrd. Ambas rutas detectaron ttyS0 en 0x3F8, completaron el sondeo
de las otras UART y descartaron el controlador PS/2. Linux registró
rtc0, PF_INET6 y el certificado del kernel. Sin raíz, el control
terminó en el pánico VFS esperado. Con ramdisk, Linux anunció /init.
La primera instrucción en modo usuario avanzó de 0x40b300 a 0x40b304
en el paso 3 188 375 534. BusyBox entró al kernel por SYSCALL en
0x40d31e y retomó la ejecución en 0x40d320 tras SYSRETQ. Prisma superó
PCMPEQD y RDSSPQ. El script de inicio de BusyBox escribió `PID=1`
en la consola serie. La consola respondió a órdenes desde Android.
El invitado usa el kernel amd64 de Parrot y BusyBox estático de Ubuntu.
En el paso 3.5 se verificaron procesos, SIGTERM, SIGKILL, wait4,
memoria compartida y copia en escritura con Prisma Core en la SM-X910.
El kernel de Parrot montó /dev/vda por VirtIO, escribió y desmontó ext4.
Otro proceso de Prisma arrancó el invitado y recuperó el archivo en la
SM-X910. Esta prueba de 3.6 se ejecutó fuera del APK 0.80.
En 3.7 se comprobó systemd amd64 como PID 1, el inicio y la parada de
servicios, el desmontaje y la detención de la CPU sin apagado por ACPI.
El paso 3.8 se verificó en la SM-X910 con el motor Rust fuera del APK.
El kernel de Parrot cambió a una raíz mínima de Debian amd64 en VirtIO.
Se recuperó y verificó en WSL el archivo creado por el invitado.
En 3.9 la shell del initramfs original de Parrot respondió por COM1
en la SM-X910 y confirmó x86_64, 7.2.11+parrot7.1-amd64 e init como
PID 1. La prueba en Rust tardó 872,30 s fuera del APK. Se detuvo
antes de montar el medio Live. En 3.10 Prisma ya lee el catálogo El Torito y
verifica BOOTX64.EFI y GRUBX64.EFI desde la ISO en WSL. El intérprete de
Prisma ejecutó la entrada de BOOTX64.EFI y su primera consulta
HandleProtocol. La SM-X910 ya leyó la ISO completa y ejecutó el cargador
con JIT ARM64 hasta 0x22794e en dos máquinas sucesivas con variables
compartidas. El APK no cambió. En 3.10, el propio shim leyó los 2 371 584 bytes
de GRUB en WSL y en la SM-X910. Se comprobó cada byte en la RAM invitada.
GRUB obtuvo el mapa EFI, reservó 32 MiB y calibró el reloj en `b8a7816a`.
En `3e07edaa` la SM-X910 mostró el menú original de la ISO en la consola
EFI de diagnóstico. GRUB inició el kernel amd64, que recibió los
238 509 386 bytes del initrd mediante LoadFile2. Se verificaron ambas
imágenes en la RAM del invitado. En `65982ab7` Linux salió de EFI y
ejecutó la primera instrucción del kernel principal. Falta comprobar
el montaje de la raíz Live. El APK 0.80 no incluye el menú.
Superó la modificación de código de una llamada y la consulta PCI temprana
sobre un bus vacío. Ese perfil sigue sin dispositivos PCI en el APK.
Se comprobaron cambios de CR3, accesos por GS, carga de la IDT y
operaciones de memoria con LOCK para una vCPU. La entrada por GRUB se probó fuera del APK.

## Inventario anterior

> Foto del estado real con evidencia de `archivo:línea`. Generado verificando
> el código fuente directamente (no de memoria ni de los docs históricos). Para
> el plan hacia adelante ver [ROADMAP.md](ROADMAP.md).

Ejecución Android actualizada el 2026-12-21. Inventario del 2026-08-17.
Método: sondeo del core C++ + evidencia versionada del runtime Rust, Android,
Wine ARM64EC y workflows de ejecución real. Las tablas ISA históricas se
mantienen; el checkpoint de migración está en
[HANDOFF-migration-2026-08-17.md](HANDOFF/HANDOFF-migration-2026-08-17.md).

---

## TL;DR — "estás aquí"

**Un JIT x86→ARM64 funcional para un subconjunto amplio del ISA (incluyendo
SSE..SSE4.1, AVX-128, AVX-256, FMA3, BMI2, AES-NI, SHA-NI, CRC32 y x87), con
reescritura Rust, app Android Compose y un puente experimental Wine ARM64EC.**
La [prueba de Prisma Wine en una Galaxy Tab S9 Ultra](HANDOFF/PRUEBA-SM-X910.md)
completó tres ciclos de Oh My Posh 30.6.3 x64 bajo el UID de la aplicación.
Se verificaron la salida exacta, el código 0, el proveedor nativo con 20
exportaciones, la liberación del bloqueo y la eliminación de los prefijos.

### Aplicaciones y escritorio en la Galaxy Tab S9 Ultra

La [prueba del 21 de diciembre](HANDOFF/ESCRITORIOS-SM-X910.md) añade
accesos de Android para Wine, Parrot ARM64 con XFCE y sincronización manual
entre carpetas privadas. Son dos paquetes de laboratorio firmados con la
misma clave. Linux comparte el kernel de Android.

### Ejecución de Windows en Android

El [APK experimental](../tools/windows-apps/oh-my-posh/android/apk/README.md)
integra Wine 11.14 y Prisma. El perfil sin red usa una CPU y admite
[CMD interactivo y una unidad C persistente](HANDOFF/PERSISTENCIA-SM-X910.md).
Los programas importados y [Prisma Pixels](HANDOFF/VENTANAS-SM-X910.md)
comparten archivos y registro. Los diagnósticos conservan perfiles desechables.
Quedan la consola PTY, fuentes, teclado gráfico, ventanas múltiples y copias de seguridad.

---

## 1. Subsistemas del core C++ (`core/src/`, `core/include/prisma/`)

| Subsistema | Estado | Notas |
|------------|--------|-------|
| **Decoder** (`decoder/x86_decoder.cpp`, ~7.8k líneas) | Funcional, amplio | x86-64 → IR; puro/sin efectos secundarios |
| **IR SSA** (`include/prisma/ir.hpp`) | Estable | ~30+ familias de ops; spec Lean 4 autoritativa |
| **Passes** (`passes/`, 16 archivos) | Funcional | Pipeline de 10+ pases (const-prop, DCE, CSE, GCSE, LICM, peephole, x87-stack, etc.) |
| **Emitter** (`backend/emitter.cpp`, ~2.3k) | Funcional | ARM64 vía vixl MacroAssembler |
| **Lowering** (`backend/lowering.cpp`, ~2.5k) | Funcional | IR → ARM64; regalloc, ABI, mapping guest↔host |
| **Cache** (`cache/`) | Funcional | FNV-1a + SHA-256 + compresión; SMC-safe |
| **Runtime** (`runtime/`, 8 archivos) | Funcional | Dispatcher + chaining + RAS; JIT W^X (MAP_JIT/mprotect); signal handlers; SMC guard; syscalls Linux x86-64 |
| **Translator** (`translator/translator.cpp`) | Funcional | Fachada decode→IR→passes→lower→emit; CFG; CPUID leaf model |

**Tests:** ~1,200 `TEST_CASE` Catch2 en ~37 archivos (`core/tests/`).

---

## 2. Cobertura de instrucciones x86 (verificada)

### ✅ Implementado (DECODED + LOWERED + TESTED)

- **Base ALU / shifts / mul-div / bit-manip / strings / control flow** — amplio.
- **POPCNT / LZCNT / TZCNT** — `x86_decoder.cpp:7256+`, `lowering.cpp:1947+`
  (CLZ/RBIT/CNT directos).
- **SSE / SSE2 / SSE3 / SSSE3 / SSE4.1** — aritmética packed/scalar, compares,
  shifts, shuffles, blends, conversiones, dot-product, etc.
- **AVX-128** (VEX) — familia entera y FP.
- **AVX-256** (VEX.L=1, ymm) — `x86_decoder.cpp:2900-3104`. Representación
  pair-of-Vec128 (`ymm_hi[]`, `LoadVecRegHi`/`StoreVecRegHi`, RFC 0011).
  **Incluye lane-crossing**: VPERMQ (F2-IR-051), VPERMD (F2-IR-052),
  VINSERTF128/VEXTRACTF128, VBROADCAST*; VPTEST ymm (F2-IR-049); VPGATHER ymm
  (F2-IR-059).
- **FMA3** — packed + scalar, 132/213/231 × {PS,PD,SS,SD} × {xmm,ymm} +
  MADDSUB/MSUBADD. `x86_decoder.cpp:5341-5659`, `lowering.cpp:2338-2403` (FMLA/
  FMLS). e2e en `test_e2e_dispatcher.cpp`.
- **BMI2** — SHLX/SARX/SHRX/RORX, MULX, BZHI, PDEP/PEXT.
- **AES-NI** — AESENC/ENCLAST/DEC/DECLAST/IMC + AESKEYGENASSIST.
  `x86_decoder.cpp:4810+`, emitter AESE/AESD/AESIMC/TBL (F2-IR-055/058).
- **SHA-NI** — las 7 variantes (SHA1RNDS4/NEXTE/MSG1/MSG2, SHA256RNDS2/MSG1/
  MSG2) → ARMv8 crypto. KATs FIPS 180-4. `x86_decoder.cpp:4345-4610`,
  `lowering.cpp:1759-1796` (F2-IR-060). *Primer DBT que baja SHA256RNDS2 al
  choreography de 4 rondas SHA256H/H2.*
- **CRC32** (SSE4.2 `F2 0F 38 F0/F1`) — ARM64 CRC32C{B/H/W/X}.
  `x86_decoder.cpp:4396+`, `emitter.cpp:1344` (F2-IR-057).
- **MOVBE** (`0F 38 F0/F1`) — vía `Bswap`/REV. `x86_decoder.cpp:4453+` (F2-IR-056).
- **x87 FPU** — FLD/FST/FSTP/FADD/FMUL/FSUB/FDIV/FXCH/FILD/FISTP sobre un puente
  reduced-F64 con stack de 8 (`X87Load/Store/Push/Pop`). `x86_decoder.cpp:2650-2766`,
  `lowering.cpp:1848-1925`, pase F2-PS-001 `passes/x87_stack.cpp`. Precisión
  reducida documentada (RFC 0013).
- **Atomics**: CMPXCHG/8B/16B, XADD, LOCK. **RDTSC, SYSCALL, CPUID, XGETBV,
  VZEROUPPER/ALL.**

### ❌ Deliberadamente ausente (documentado en el modelo CPUID)

- **SSE4.2 string** (PCMPESTRI/PCMPISTRI/PCMPESTRM/PCMPISTRM) —
  `translator.cpp:506` (la capacidad SSE4.2 se anuncia off salvo PCMPGTQ/CRC32).
- **BMI1** (ANDN/BEXTR/BLSI/BLSMSK/BLSR) — `translator.cpp:520`.
- **AVX-512 / EVEX** (masking, broadcast, rounding) — fuera de scope.
- **MMX, F16C, PCLMULQDQ, RDRAND, XSAVE** — no decodificados.

> **Nota de reconciliación docs↔código:** un primer sondeo conservador
> reportó ~80-100 instrucciones y marcó x87/FMA3/AVX-256/SHA como ausentes.
> La verificación paralela dirigida **lo corrige**: x87, FMA3, AVX-256, SHA-NI,
> AES, CRC32 y MOVBE **están todos implementados con evidencia de fuente**. Los
> docs históricos (CLAUDE.md/WORK_QUEUE) eran exactos; el primer sondeo leyó
> extractos y subestimó.

---

## 3. Ejecución JIT en ARM64 (probada)

- **JitBuffer** (`runtime/jit_memory.cpp`): mmap (POSIX) / VirtualAlloc
  (Windows); W^X vía MAP_JIT + `pthread_jit_write_protect_np` en Apple Silicon,
  mprotect en Linux; invalidación de I-cache.
- **Dispatcher** (`runtime/dispatcher.cpp:18`): castea el código traducido a
  puntero a función y lo invoca con el `CpuStateFrame`; chaining + patching.
- **Tests e2e** (`test_e2e.cpp`, `test_jit_execution.cpp`, `test_e2e_dispatcher.cpp`):
  traducen x86 → ARM64, escriben buffer ejecutable, lo llaman como función C++,
  verifican el resultado. Gated a hosts ARM64 (`constexpr is_arm64`) + corre en
  el runner `core-build-arm64` / `ffi-link-arm64` de CI.

**El pipeline de bytes → código corriendo está completo para el ISA del MVP.**

---

## 4. Migración a Rust (`shell/`, RFC 0015)

| Crate | LoC src | Estado |
|-------|---------|--------|
| `prisma-decoder` | ~11.8k | Subset del C++ (one/two-byte, grupos, Jcc, mem forms) |
| `prisma-backend` | ~5.6k | Lowering de ~42 ops a ARM64 |
| `prisma-passes` | ~5.0k | 13 pases + 2 function-pass; completo |
| `prisma-runtime` | ~2.6k | jit_memory (W^X), dispatcher de contrato, smc_guard, syscall boundary, **`executor` (ejecuta bloques traducidos en ARM64)** |
| `prisma-ir` | ~1.4k | Tipos IR + `Op::map_refs` (visitor SSA de 97 variantes) |
| `prisma-cache` | ~1.0k | Cache real (zstd + sha256), fix de DoS de deserialización |
| `prisma-translator` | ~0.7k | **Fachada integrada**: decode→optimizar→lower→cache + `translate_block` + `translate_fused_block` (renumeración SSA) + stats/límites/SMC |
| `orchestrator` | ~0.85k | PE loader (mapeo), container (esqueleto) |

- **Fuzzing de robustez** proptest en las 5 superficies (decoder/cache/passes/
  backend/translator).
- **Ejecución JIT en ARM64 ALCANZADA** (PR #43, sha `cc7ada7`): `prisma-runtime::executor`
  envuelve el cuerpo de bloque traducido con prólogo/epílogo AAPCS64, lo instala
  W^X y lo llama como `extern "C" fn(*mut CpuStateFrame)`. Un programa de varias
  instrucciones traducido por `prisma-translator` (`mov rax,rcx; add rax,0x10`)
  ejecuta en el runner `ffi-link-arm64` de CI y verifica `rax = rcx + 16`. La
  validación conductual corre en ARM64 real (gateada a `aarch64`, espejo del
  `constexpr is_arm64` del core C++).
- Gate cross-language real: `ffi-link` (ubuntu) corre `clippy --workspace` +
  `test --workspace` contra el DLL C++ (C-ABI, RFC 0014).

---

## 5. Brecha actual hacia Windows utilizable

- **Wine existe como baseline experimental** y la causa del handoff previo a
  `BeginSimulation` ya está corregida en fuente, pero aún falta validarla en un
  runtime reconstruido; no hay una ejecución Win32 completa que se pueda
  declarar compatible.
- Hay PE mapping, resolución parcial y superficies Win32 en `shell/`, pero los
  prototipos `prisma-loader`/`prisma-wow64cpu` no sustituyen el provider
  ARM64EC ni constituyen un entorno Windows terminado.
- **Syscalls solo Linux x86-64** (POSIX). En Windows es stub `-ENOSYS`.
- **Sin threads de guest** (dispatcher single-threaded), sin TLS sintético más
  allá del segment-base, sin sincronización inter-hilo modelada.
- **Modelo de flags NZCV a medio migrar** (Pilar 2): el pilar `WriteFlags`/
  `ReadFlag`/`CondJumpFlags` **ya existe** y baja a ADDS/SUBS/ANDS + CSET/CSEL
  leyendo NZCV real (`ir.hpp:332-354`, `lowering.cpp:1248-1280`); en paralelo
  sobrevive el legacy `Compare`→CSET-booleano (`lowering.cpp:624-639`). Falta
  retirar el path booleano + síntesis PF/AF. ADC/SBB/RCL/RCR con carry real ya
  aterrizaron (subsistema de CF persistente).
- **Sin entrega de excepciones/señales al guest** (int3/invalid-opcode/SIGSEGV→
  handler del guest). Los signal handlers existen para faults del host.
- **Sin TSO adaptativo** (Pilar 3): todo emite variantes TSO por ahora.
- **Android ya no está vacío**: existe dashboard Compose, Terminal, demos,
  localización y bridge JNI. Aún falta conectar allí una sesión Windows real y
  validarla en hardware Android ARM64.
- `server/` sigue fuera del camino crítico inmediato. `tools/benchmarks/` tiene
  harness real y fixtures adicionales; aún faltan más corpus y baselines.

---

## 6. Posición en el roadmap

| Fase | Ventana (plan) | Estado |
|------|----------------|--------|
| Fase 0-1 (Fundación + decoder + IR Lean) | abr-nov 2026 | ✅ esencialmente |
| **Fase 2 (ISA completo + Linux user-mode)** | dic 2026-may 2027 | **🟡 en curso** (ISA amplio; falta syscall layer, coreutils, benchmark) |
| Fase 2.5 (6 pilares de investigación) | jun-nov 2027 | ⬜ no empezada |
| **Fase 3 (Wine + Windows real)** ← *el hito* | dic 2027-jul 2028 | Consola verificada en SM-X910 (`F3-WN-019`), entorno gráfico pendiente |
| Fase 4-6 (Juegos, beta, v1.0) | 2028-2030 | ⬜ |

Próximos pasos concretos: ver [ROADMAP.md](ROADMAP.md) §2 (Track inmediato).
