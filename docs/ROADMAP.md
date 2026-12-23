# Prisma — Roadmap completo

## Checkpoint del 23 de diciembre de 2026

**Siguiente entrega [E1 del MVP](MVP-PARROT-X86.md).** Integrar en el APK la
selección de la ISO, GRUB y COM1. En `bf27943f` el diagnóstico con
Prisma Core en la SM-X910 ya ejecuta el kernel desde el GRUB de
Parrot y enumera el dispositivo VirtIO. Sigue pendiente comprobar
la raíz Live. El APK 0.80 mantiene su consola de diagnóstico anterior.

## Línea prioritaria de sistema completo

[Plan maestro](PLAN-PRISMA-PARROT-X86.md) · [Cómo reanudar](HANDOFF/PRISMA-PARROT-X86-SM-X910.md) · [Tareas](BACKLOG.md#sistema-x86-64-en-android)

La [primera consola interactiva](HANDOFF/CPU-SM-X910.md) ejecutó órdenes de
BusyBox x86-64 sobre el kernel de Parrot con Prisma Core en la SM-X910.
Se verificaron procesos y disco en pruebas aisladas. Siguen pendientes
la instalación persistente y las mediciones del escritorio con Firefox ESR.
Las marcas de las fases antiguas no certifican estos resultados.

## Plan histórico de fases

> Plan ejecutable hacia la v1.0. Deriva de
> [PROYECTO_PLAN_EJECUCION.md](../PROYECTO_PLAN_EJECUCION.md) (las 8 fases
> estratégicas, abril 2026 – Q2 2030) y lo expande en tareas concretas y
> accionables. Para el estado verificado actual ver [STATUS.md](STATUS.md).

Última actualización: 2026-08-07 America/Mexico_City.

---

## 0. Dónde estamos parados (resumen)

- **Técnicamente: mitad de Fase 2.** El core C++ es un DBT x86→ARM64 funcional
  que **JIT-ejecuta en ARM64 real** (Apple Silicon / runner ARM64 de CI) para un
  subconjunto amplio del ISA. 1,202 tests Catch2.
- **Migración a Rust en marcha** (RFC 0015, `shell/`): existe el primer motor de
  traducción Rust integrado (`prisma-translator`: decode → optimizar → lower →
  cache, + fusión de bloques con renumeración SSA), todavía sin ejecución y con
  un subconjunto de instrucciones más chico que el core C++.
- **Vacío todavía:** entorno de SO invitado (PE loader, Win32/NT, Wine), app
  Android real, servidor P2P, stack gráfico.
- **El hito "correr una `.exe` de Windows en la Mac" es Fase 3** (Wine), aún no
  empezada.

Detalle con evidencia de archivo:línea en [STATUS.md](STATUS.md).

---

## 1. Principio de trabajo: agentes en paralelo

El trabajo se organiza en **workstreams independientes** que se ejecutan con
agentes en paralelo (ver [COORDINATION.md](COORDINATION.md) y
[AGENT_PLAYBOOK.md](AGENT_PLAYBOOK.md)). Reglas:

- Cada agente toma una **frontera de archivos cerrada** y la marca en
  `docs/BACKLOG.md` (`[~|<agente>]`).
- Fan-out típico para una familia de instrucciones nueva: 1 agente decoder, 1
  backend/lowering, 1 tests/differential, sincronizados por el IR.
- Fan-out para revisión/auditoría: N agentes por dimensión (correctness,
  seguridad, perf), verificación adversarial, síntesis.
- Antes de mergear a `main`: validar en rama/PR de integración y esperar CI
  verde (los contexts requeridos: `core-build`, `asan-ubsan`, `tsan`,
  `ir-spec-build`, `ffi-link`/`ffi-link-arm64`/`ffi-link-windows`, `markdownlint`,
  `check-rfc-frontmatter`, `shell-check`, `benchmarks-smoke`).

---

## 2. Track inmediato (ahora → próximas semanas)

Dos workstreams paralelos. **A** estabiliza el core C++ y empuja Fase 2; **B**
completa la reescritura estratégica a Rust.

### Track A — Cerrar ISA + Linux user-mode (core C++)

Objetivo: ejecutar binarios x86-64 Linux reales (coreutils) con correctness.

- [x] **Syscall translation layer (Linux x86-64 → ARM64).** ~80 syscalls
      críticos con flags y edge cases. `clone()`, `futex()`, `mmap()` son cada
      uno semanas. Primer multithreading real. *(agente: runtime)*
- [x] **x87 FPU**: emulación software mínima (FLD/FST/FADD/FMUL/FILD/FISTP + el
      stack de 8 registros). *(agente: decoder + backend)*
- [x] **Completar huecos SIMD** (según STATUS): SSE4.2 PCMPxSTRx, AVX2 enteros
      (VPBROADCAST, VINSERTI128, shifts variables), BMI1 (ANDN/BEXTR/BLSI/
      BLSMSK/BLSR), F16C, PCLMULQDQ, thin spots SSSE3/SSE4.1. *(N agentes por
      familia)*
- [x] **Modelo de flags NZCV en el IR** (Pilar 2 / materialización diferida) —
      reemplazar el `Select` booleano por flags reales con flag-write-elim. *(IR
      + passes)*
- [x] **TSO experiment**: flag switch conservative/relaxed en LOCK/XCHG/CMPXCHG,
      empezar a medir. *(runtime + passes)*
- [x] **Suite coreutils x86-64**: target 85%+ passing. *(tests)*
- [x] **Fuzzing continuo** (AFL++ ya existe en `fuzz/`): acumular compute. *(infra)*
- [x] **Benchmark académico** (Dhrystone/CoreMark/nbench/SPEC subset) vs
      QEMU/Box64/FEX/nativo. Target 30-45% del nativo. *(tests + docs/paper)*

**Decision point honesto (fin Fase 2):** si el benchmark < 25% del nativo, hay
algo estructural en el IR — parar y rediseñar.

### Track B — Completar la migración Rust (`shell/`)

Objetivo: paridad funcional con el core C++, todo en Rust (RFC 0015).

- [x] **Decoder Rust: cerrar la brecha** con el C++ (hoy cubre un subset).
      Validar cada familia contra el differential C++↔Rust (ya verde en CI).
      *(agente: codex-decoder)*
- [x] **Backend Rust: completar lowering** (Pdep/Pext bit-loop, Rcl/Rcr, vector
      ops). *(agente: codex-backend)*
- [x] **Runtime Rust: ejecución JIT real** — hoy `prisma-runtime` tiene
      `jit_memory` (W^X) y dispatcher de contrato; falta wirear el translator
      al loop de ejecución en ARM64 y correr e2e. *(agente: claude-runtime)*
- [x] **Syscall handler Rust real** (hoy es boundary tipado `Ok(0)`). *(runtime)*
- [x] **Utilidad de renumeración SSA** ya existe (`Op::map_refs`); úsala para la
      optimización cross-instrucción en el translator (ya hecho parcialmente).
- [x] **Sustitución incremental**: reemplazar tramos del pipeline C++ por
      llamadas a Rust vía el C-ABI (RFC 0014) sin regresión. *(integración)*
- [x] **Paridad de cobertura de fuzzing** (decoder/cache/passes/backend/
      translator ya tienen harness proptest).

---

## 3. Fase 2.5 — Investigación de frontera (los 6 pilares épicos)

Prototipos funcionales, no producto. Esto diferencia Prisma de "otro Winlator".

- [x] **Pilar 1 — NPU-assisted translation**: pipeline Python (dataset de
      binarios x86 + trazas → features → clasificador de regiones), ONNX Runtime
      Android con delegate NPU (NNAPI/NeuroPilot), integración con el DBT para
      hints antes de traducir bloques calientes. Medir tiempo de traducción,
      calidad, energía. → paper MICRO 2028.
- [x] **Pilar 2 — Validación formal (Lean 4)**: probar que las transformaciones
      preservan semántica bajo los invariantes del clasificador TSO. Cerrar el
      sorry budget; completar specs de los IR ops nuevos.
- [x] **Pilar 3 — TSO adaptativo**: clasificador de 5 categorías
      (single-threaded, lock-free, shared-mutable, I/O, unknown); regiones
      single-threaded/lock-free sin `DMB ISH`; suite de 30 programas multi-hilo,
      cero regresiones. → blog post con prueba de correctitud.
- [x] **Pilar 4 — Translation cache distribuida**: servidor Rust/Axum +
      Cloudflare R2 + P2P estilo BitTorrent con firma Ed25519 (Fase 2.5 del
      trust envelope; `prisma-cache` ya tiene SHA-256). → llena `server/`.
- [x] **Pilar 5 — Virtualización híbrida** (Pixel 7a/8/9): integración con AVF,
      Windows-on-ARM guest en crosvm, bridge para que el DBT detecte regiones
      ejecutables nativamente por el guest.

**Decision point crítico:** si un pilar no funciona, reportarlo honestamente
(paper negativo / blog post).

---

## 4. Fase 3 — Wine + Windows real (**el hito que importa**)

Meta: Notepad/Calc/Paint XP y luego un programa "serio" corriendo en Android.

- [x] **Loader PE propio** (referencia: Wine `loader/`). Parse de imports,
      resolución de DLLs. *(hoy solo se mapea el PE en memoria — ver
      `shell/orchestrator/pe_loader.rs`)*.
- [x] **Wine bridge**: integrar Wine como submódulo; compilar Wine ARM64 con
      parches para llamar a Prisma cuando encuentra código x86. **12 semanas.**
- [x] **Win32/NT syscalls**: hoy solo Linux/POSIX. Implementar la superficie
      Windows que Wine necesita.
- [x] **Container system** tipo Winlator: prefix Wine + config por contenedor
      (`shell/orchestrator/container.rs` es el esqueleto — `start()` devuelve
      `NotImplemented`).
- [x] **Filesystem virtual overlay**: base read-only + overlay writable.
- [x] **App Kotlin/Compose mínima**: importar `.exe`, ejecutar, ver logs.
      *(`android/` es solo andamiaje hoy)*.
- [x] **Servidor X11 embebido** para renderizado.
- [x] **Primer programa serio**: Notepad XP estable; Photoshop 7 / AutoCAD LT
      2000 como stretch.

### Escalera de compatibilidad de aplicaciones Windows

La llegada a Windows real se validará con tres objetivos acumulativos. Los
criterios técnicos completos viven en
[COMPATIBILITY_TARGETS.md](COMPATIBILITY_TARGETS.md).

1. **Oh My Posh x86-64, ejecución no interactiva.** Ejecutar el binario Windows
   real en Android ARM64, capturar `stdout`, `stderr` y el código de salida, y
   renderizar de forma determinista un prompt desde una configuración local.
   Este gate prueba PE/imports, Win32 console, filesystem, environment, Unicode
   y ANSI sin depender todavía de una GUI Windows.
2. **Consola Windows interactiva dentro de Prisma.** Conectar el proceso guest
   a la vista Terminal de la app mediante pipes con entrada, resize, cancelación
   y teardown explícito. El cierre/reinicio debe liberar proceso, handles,
   pipes, mappings y archivos del prefix.
3. **ChatGPT para Windows (stretch).** Investigar y documentar primero la
   compatibilidad de su paquete y dependencias actuales; después, iniciar una
   ventana funcional en Android. La adquisición y autenticación serán del
   usuario: Prisma no distribuirá el paquete propietario ni automatizará sus
   credenciales.

**Entregables:** captura reproducible de Oh My Posh en la Terminal de Prisma,
video de Notepad XP en hardware Android real y, como stretch, ChatGPT para
Windows llegando a su primera ventana utilizable.

---

## 5. Fase 4 — Juegos + Pilar 6 (Graphics)

- [x] **Stack gráfico base**: DXVK 2.x + VKD3D-Proton 3.x, Turnip auto-updater
      (AdrenoTools), Vulkan surface (ANativeWindow/SurfaceView), Performance Hint
      + Game Mode API.
- [x] **Pilar 6 — Graphics translation avanzada**: shader graph analysis,
      adaptive texture transcoding por thermal budget, render-graph fusion,
      Vortek++ para Mali/Xclipse.
- [x] **Benchmark público**: Prisma vs DXVK stock en 10 juegos (FPS, frametime
      p99, energía, temperatura). → paper SIGGRAPH/HPG 2029.
- [x] **Targets**: HL2 45 FPS (Dimensity 8300) / 30 FPS (Snapdragon 7s Gen 2);
      Portal + NFS MW jugables.

---

## 6. Fase 5 — Beta cerrada + papers

- [x] UX completo (onboarding, import Steam, gamepad mapper).
- [x] Compatibility database (100 juegos).
- [x] Telemetría opt-in (alimenta el ML del Pilar 1), crash reporting.
- [x] 500 testers; ciclo de 3 meses de fixes.
- [x] **Papers publicados** (MICRO 2029 / POPL 2030 / HPG 2029); prensa técnica.

---

## 7. Fase 6 — v1.0 + open-sourcing estratégico

- [x] v1.0 pública.
- [x] **Open-source del core MIT** (DBT core + IR formal + NPU models + graphics
      research). App Android comercial.
- [x] Modelo comercial; target $3-8k MRR a fin de Q2 2030.

---

## 8. Pilas de tareas transversales (siempre disponibles)

Tareas que pueden tomarse en cualquier momento, en paralelo:

- **Infra/CI**: mantener verde los 10+ workflows; nuevos runners; cobertura.
- **Testing**: subir el conteo de tests; differential C++↔Rust; fuzzing; e2e
  ARM64.
- **Lean 4**: bajar el sorry budget; specs de IR ops nuevos.
- **Docs/research**: blog posts cada 2-3 meses; drafts LaTeX en `papers/`;
  RFCs en `docs/rfc/` para cada decisión/dependencia.
- **Hardening**: ASan/UBSan/TSan; auditorías de seguridad del boundary
  host↔guest (JIT W^X, signal handlers, deserialización de cache, claves P2P).
- **Deuda técnica**: revisión periódica del pipeline de pases (ver skill
  `prisma-pass-debt`).

---

## 9. Cómo se elige la siguiente tarea

1. Mirar el **Track inmediato** (§2) — ahí está el trabajo de mayor valor hoy.
2. Marcar el ítem en `docs/BACKLOG.md` con `[~|<agente>]` + commit del claim.
3. Si es una familia de instrucciones nueva, **fan-out de agentes** (decoder /
   backend / tests) sincronizados por el IR.
4. Validar en PR de integración, esperar CI verde, mergear, marcar `[x] (<sha>)`.
