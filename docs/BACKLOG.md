# Prisma — Backlog

> Consolidated work list across the 48-54 month plan. This file is the
> single source of truth for "what's left". `TodoWrite` is for
> active-session tracking; this file is the multi-year map.
>
> La prioridad actual es el [plan de ParrotOS x86-64](PLAN-PRISMA-PARROT-X86.md).
> La [guía de reanudación](HANDOFF/PRISMA-PARROT-X86-SM-X910.md) precede a
> los paquetes históricos de [BACKLOG_EXTREMO.md](BACKLOG_EXTREMO.md).

**Legend:**

- `[ ]` TODO — unclaimed, either agent may take.
- `[~|<agent>]` IN PROGRESS — claimed by the named agent (`claude` / `codex`).
- `[x] (<sha>)` DONE — `<sha>` is the first commit that landed it.
- `[!] <reason>` BLOCKED — waiting on an external dependency.
- `[?]` DEFERRED — descoped from current phase; may return later.

See [`COORDINATION.md`](COORDINATION.md) for the full multi-agent
protocol (claim, complete, abandon, conflict resolution).

**ID scheme:** `F<phase>-<component>-<num>`.

- `F<phase>`: `F0`..`F6`, plus `FX` for cross-cutting / ongoing work.
- `<component>`: subsystem code (including `SYS` for full-system emulation) (`DC` decoder, `IR` ir,
  `BK` backend/lowering, `RT` runtime, `CA` cache, `PS` passes, `LN`
  Lean spec, `ND` Android, `SH` shell/Rust, `SV` server, `NP` NPU, `GX`
  graphics, `WN` Wine, `TC` testing, `DX` devex/infra, `DC` docs, `AC`
  academic, `LG` legal, `CM` community, `BM` benchmarks).
- `<num>`: zero-padded 3-digit sequence within (phase, component).

**Size estimates:** `XS` (<1h), `S` (1-4h), `M` (1-2 days), `L` (3-10
days), `XL` (weeks).

---

## Sistema x86-64 en Android

**Entrega activa E1 de F3-SYS-003** · [Criterios y orden del MVP](MVP-PARROT-X86.md).

- [ ] E1. Abrir la ISO desde Android, presentar GRUB y la consola de Linux, cancelar y reiniciar sin PC en un APK versionado.
- [ ] E2. Demostrar la terminal en la raíz Live de Parrot desde ese APK.
- [ ] E3. Entregar el MVP con escritorio, entrada táctil, terminal, gestor de archivos y recuperación de un archivo tras reiniciar.
- [ ] E4 y E5. Completar instalación autónoma, red, Firefox ESR, rendimiento, persistencia y estabilidad del plan maestro.

La reserva de F3-SYS-003 incluye E1 y E2. No abrir otra reserva para E1.
Una sola tarea activa a la vez. Las etapas numeradas en el
[plan maestro](PLAN-PRISMA-PARROT-X86.md) definen las pruebas de salida.
Conservar el entorno ARM64 de referencia. Wine, Windows y DeX en pausa.

- [x] (32df7e12) F3-SYS-000: Verificar respaldo y rutas de apertura. Eliminar sustituciones externas y comprobar el error local de Firefox.
- [ ] F3-SYS-001: Completar la CPU de sistema. Control mínimo verificado en `13a63327`. Avance parcial. Inicialización x87, FXSAVE e INT3 en `3cf1bf58`. Barreras, subconjunto SSE/SSE2 y prefijo DS en `721a7825`. Desplazamientos dobles en `8acb41ae`. [Prueba física de 0.60](HANDOFF/CPU-SM-X910.md). [Kernel amd64 y COM1 en la SM-X910](HANDOFF/CPU-SM-X910.md) en `fb0ffdec` y `8a62ff7f`. ELF completo y entrada al kernel en `189dfb8b` y `64695494`. Pila y paginación en `83b5cbc6` y `35f95b02`, FS y GS en `656b7d02` y `1e586cea`, IDT en `8f99c692` y CMPXCHG en `85b9e9bc`. INC y DEC en `d744d08f`, cadenas de bits en `0e2eddae`, CS en `35dfe7a6`, diagnóstico HLT en `d8012497`, CMP y TEST en `d7b55077` y contadores de GS en `6da84267`. SETcc en `314086b1`, ALU con LOCK en `3aac99e3`, selectores en `a7a77aab`, XOR con CS en `b8f4740c` y E/S de puertos en `a1f78921`. XCHG en `9ce79de2`. MUL e IMUL y salida del kernel principal por COM1 en `5ebdc7a8`. MOV inmediato por FS y GS en `98a5154d`. DIV e IDIV en `24adc014`. ADC y SBB en `fc017396`. MOVSXD segmentado en `981bde37`. SGDT y SIDT en `42aa4f01`. CSTAR y CMOVcc en `8677a875`. LLDT y SLDT en `1295801e`. Registros de depuración en `9d0ec2e1`. XADD en `6c6da637`. Desplazamientos en memoria en `952ae45f`. CMPXCHG con GS y consulta de IR en `9d69ca4d`. BSWAP en `594b2109` y caché en `e4706f66`. Linux llega al i8254 en 0xffffffff82172007. Pendientes operandos, excepciones y matriz de ISA.
- [~|codex] F3-SYS-002: Integrar MMU, RAM, reloj e interrupciones y alcanzar la consola del kernel mínimo. Detección del bus vacío y prueba de los puertos de byte en `62631f36`. PAUSE y retorno tras el cambio de código en `630d743c`. Initramfs de diagnóstico y sondeo ISA DMA en `3d3bbbd6`. XADD con GS y sondeo Super I/O en `471eff10`. Detección de COM2 a COM4 en `702b2f34`. Sondeo del i8042 en `e2f0866e`. Saltos con prefijo CS, VERW y entrada de BusyBox amd64 en CPL 3 en `6336575f`. SSE2 en `e4ebe1c4` y `40897a85`, NOTRACK y PUSH con GS en `8a95b56c`, primer SYSCALL/SYSRETQ en `5d4f7827`. BND JMP y MOVNTDQ en `98c4582f`. Comparación de bytes y máscaras en `4b473f06`. Relleno, desplazamientos y PSHUFD en `462732b3`. Recepción COM1 con IRQ4 en `16066330`. MOVLPD, MOVHPD y comparaciones de BusyBox en `2795e079`. Vista de COM1 en `3480b9b2`. Instrucciones SIMD en `b0abb12e`, RDSSP en `f5c8dc81` y consola serie en `70ca791b`. SSE2 escalar y espera de BusyBox en `503d8940`. Verificación del paso 3.5 en la SM-X910. Canal 0 del i8254, modo 2 y lectura de Linux en `fe98b678`. 8259A e IRQ0 en `3efd8ec7`. Reloj CMOS en `4f1a23f2`. REP STOSW y consola ttyS0 en `c7470964`. BSR con memoria, POP RSP, entrega de IRQ0 al kernel e IRETQ verificado en `10c7d7ce`. Falta reinicio limpio y completar la máquina. [Prueba física de 0.80](HANDOFF/CPU-SM-X910.md).
- [~|codex] F3-SYS-003: El kernel amd64 de Parrot y el initramfs de diagnóstico ya admiten órdenes. Almacenamiento privado por sectores en `f40d090e`. VirtIO PCI y paso 3.6 en `77e2cdd9`. Ext4 montado, escrito y recuperado desde el invitado en la SM-X910. Paso 3.7 verificado en `2ba005c5` con systemd amd64 y detención limpia sin ACPI. Paso 3.8 verificado en `967396c2` y `7bcb2be8` con Debian amd64 mínimo y escritura comprobada en ext4. Paso 3.9 verificado en `361be316` con respuesta de la shell del initramfs original de Parrot en la SM-X910. En 3.10 `f48f6c95` verifica los cargadores EFI de la ISO en WSL. En WSL `8ccbe97f` y `cf19792f` ejecutan el inicio de BOOTX64.EFI y HandleProtocol. En la SM-X910 `06d40f6b` y `98760fa1` leen la ISO y ejecutan BOOTX64.EFI hasta 0x22794e con JIT y variables persistentes. Consola UEFI en `41118b17`. En `dc2cc865`, `eacaef9d` y `37e0ebab` shim lee GRUB con FAT12, páginas, tablas y protocolos EFI en WSL y SM-X910. En `d0f4e8bd`, `bd42b902` y `5b62cb69` GRUB obtuvo el mapa EFI, reservó 32 MiB y calibró el reloj en `b8a7816a`. GRUB procesó los 100 módulos en `90e8eb91` y respondió `x86_64 efi` en la consola de la SM-X910 en `7e6c2fcd`. El lector EFI de `d3842e61` y el temporizador de `faf00555` permitieron mostrar el menú de Parrot desde la ISO completa en la consola del diagnóstico. Con `7537615e`, GRUB seleccionó Try / Install y leyó todo vmlinuz. En `fbcd0e35` se verificaron el kernel en RAM y el registro de LoadFile2. La SM-X910 ejecutó la primera llamada del kernel EFI en `f09ef208`. La CPU ya ejecuta REPE CMPSB en `3bbe0888`. En `f70128a6` Linux encontró la ruta del initrd e invocó LoadFile2 de GRUB. En `3e07edaa` Linux recibió los 238 509 386 bytes del initrd por EFI en la SM-X910. Su SHA-256 coincidió. En `65982ab7` Linux salió de EFI. Con `bf27943f` el perfil serie del GRUB de la ISO llegó a la enumeración PCI de VirtIO. Falta verificar el montaje Live. El APK 0.80 no incluye el menú.
- [ ] F3-SYS-004: Arrancar Live, instalar ParrotOS amd64 y reiniciar desde su disco sin PC ni ISO.
- [ ] F3-SYS-005: Integrar entrada y gráficos del invitado y medir cuadros presentados y latencia en la SM-X910.
- [ ] F3-SYS-006: Optimizar DBT, caché, MMU y SMP con mediciones y pruebas diferenciales.
- [ ] F3-SYS-007: Verificar red y Firefox ESR amd64 dentro de Linux durante dos horas.
- [ ] F3-SYS-008: Probar persistencia, instantáneas, suspensión, recuperación e integridad de datos.
- [ ] F3-SYS-009: Validar escritorio adaptativo, perfiles visuales y monitor de recursos real.
- [ ] F3-SYS-010: Completar la matriz de estabilidad, consumo y autonomía física.

## Fase 0 — Fundación (weeks 1-8)

Most of the code-level F0 work is done via accelerated velocity. What
remains here is legal / infra / research that requires Danny's direct
involvement or calendar time.

### F0-LG — Legal & entity

- [ ] F0-LG-001: Review HSBC contract for IP / moonlighting clauses. (S, blocks all public work)
- [ ] F0-LG-002: Incorporate Delaware LLC via Stripe Atlas. (M, ~$500)
- [ ] F0-LG-003: Register domain `prisma-emu.dev`. (XS)
- [ ] F0-LG-004: Open Mercury business bank account. (S)
- [ ] F0-LG-005: File USPTO trademark (optional). (S, ~$250-500)
- [ ] F0-LG-006: Consult lawyer on Wine / emulator precedents (Bleem, Corellium). (M)
- [ ] F0-LG-007: Draft privacy policy for telemetry opt-in. (S)
- [ ] F0-LG-008: Draft terms of service placeholder. (S)

### F0-DX — Developer experience / infra

- [x] F0-DX-001: Initialize git repository with monorepo layout.
- [x] F0-DX-002: Create `.gitignore` covering C++ / Rust / Kotlin / Python / Lean / LaTeX.
- [x] F0-DX-003: Create root `README.md`.
- [x] F0-DX-004: Create `CLAUDE.md`.
- [x] F0-DX-005: Create `docs/research_notes.md` with Tier 1-9 reading list.
- [x] F0-DX-006: Create `docs/rfc/` directory with process `README.md`.
- [x] F0-DX-007: CI: `ir-spec.yml` Lean build workflow.
- [x] F0-DX-008: CI: `lint-docs.yml` markdownlint + RFC frontmatter checks.
- [x] F0-DX-009: CI: `core-stub.yml` and `shell-stub.yml` as placeholders.
- [ ] F0-DX-010: Create GitHub Organization `prisma-emu`. (XS, needs Danny's account)
- [ ] F0-DX-011: Push repo to `prisma-emu/prisma` as private. (XS)
- [ ] F0-DX-012: Purchase Orange Pi 5B (~$150) for self-hosted ARM64 runner.
- [ ] F0-DX-013: Flash Armbian + install GitHub Actions runner agent.
- [ ] F0-DX-014: Register runner as `prisma-linux-arm64`.
- [ ] F0-DX-015: Set up Sentry self-hosted on Hetzner (crash reporting).
- [ ] F0-DX-016: Set up PostHog self-hosted (telemetry pipeline).
- [ ] F0-DX-017: Cloudflare R2 bucket for future cache CDN. ($20/mo trigger at Fase 2.5.)
- [x] (26100d1) F0-DX-018: Configure `.editorconfig`.
- [x] (26100d1) F0-DX-019: Configure `.clang-format` and `.clang-tidy`.
- [x] (26100d1) F0-DX-020: Pre-commit hooks: clang-format, rustfmt, ruff, detekt.
- [ ] F0-DX-021: Buy POCO X6 Pro (Dimensity 8300-Ultra).
- [ ] F0-DX-022: Buy Pixel 7a (Tensor G3, for AVF).
- [ ] F0-DX-023: Buy Redmi Note 13 Pro (Snapdragon 7s Gen 2).
- [ ] F0-DX-024: Root / custom ROM on test devices as needed.
- [ ] F0-DX-025: ADB setup and baseline performance benchmarks on all three devices.

### F0-DC — Documentation & research

- [x] F0-DC-001: Clone FEX, Box64, Wine, vixl into `~/Documents/sandbox/prisma-research/`.
- [x] F0-DC-002: Scan FEX architecture.
- [x] F0-DC-003: Scan Box64 dynarec.
- [x] F0-DC-004: Scan Wine PE loader / BTCpu interface.
- [x] F0-DC-005: Scan vixl.
- [ ] F0-DC-006: Scan DXVK architecture (D3D9/11 → Vulkan).
- [ ] F0-DC-007: Scan VKD3D-Proton (D3D12 → Vulkan).
- [ ] F0-DC-008: Scan Mesa Turnip driver for Adreno.
- [ ] F0-DC-009: Scan Winlator Cmod source for product feature set.
- [ ] F0-DC-010: Scan GameNative fork for Steam/Epic/GOG integration.
- [ ] F0-DC-011: Read Transmeta Crusoe Code Morphing paper; add notes.
- [ ] F0-DC-012: Read Intel IA-32 Execution Layer post-mortem.
- [ ] F0-DC-013: Read TOSTING TSO paper; add quantitative notes.
- [ ] F0-DC-014: Read Sarkar/Sewell x86-CC memory model paper.
- [ ] F0-DC-015: Read Batty et al C++ concurrency paper.
- [ ] F0-DC-016: Read CompCert overview paper.
- [ ] F0-DC-017: Read CakeML POPL 2014 paper.
- [ ] F0-DC-018: Read Rosetta 2 internals writeup (Nakagawa BSides 2021).
- [ ] F0-DC-019: Read NNAPI architecture docs.
- [ ] F0-DC-020: Read ONNX Runtime NNAPI delegate docs.
- [ ] F0-DC-021: Read MediaTek NeuroPilot SDK docs.
- [ ] F0-DC-022: Read Qualcomm Hexagon SDK docs.
- [ ] F0-DC-023: Read AVF / pKVM design docs.
- [ ] F0-DC-024: Read Danny Lin's Windows on Pixel 6 writeup.
- [ ] F0-DC-025: Publish `docs/research_notes.md` as public blog post at `/blog/designing-prisma-part-1`.
- [x] (6cb12a2) F0-DC-026: Write blog post "Why we're writing a new DBT from scratch".
- [x] (de05b03) F0-DC-027: Write `docs/ARCHITECTURE.md` — one-page tour of the monorepo.
- [x] (6cb12a2) F0-DC-028: Write `docs/CONTRIBUTING.md` (placeholder for future OSS).

### F0-CM — Community outreach

- [ ] F0-CM-001: Draft letter to ptitSeb (Box64). Send.
- [ ] F0-CM-002: Draft letter to neobrain (FEX). Send.
- [ ] F0-CM-003: Reserve Discord server name "Prisma Emulator".
- [ ] F0-CM-004: Reserve `@prisma_emu` handles on X, BlueSky.
- [ ] F0-CM-005: Register for FOSDEM 2028 as attendee.
- [ ] F0-CM-006: Join #dev in Winlator Discord lurking-only.

### F0-LN — Lean 4 spec (initial)

- [x] F0-LN-001: Lake project with `leanprover/lean4:v4.30.0-rc2`.
- [x] F0-LN-002: `PrismaIR.Syntax.lean` — 12-opcode MVP IR.
- [x] F0-LN-003: `PrismaIR.Semantics.lean` — pure fragment evaluator.
- [x] F0-LN-004: `PrismaIR.MachineState.lean` — RegFile + MachineState.
- [x] F0-LN-005: `PrismaIR.Lemmas.lean` — 3 lemmas (determinism, constant reduction, binop reduction).
- [x] F0-LN-006: Document IR design rationale in header comment (done via RFC 0001).
- [x] F0-LN-007: Smoke-test decidable examples (`by decide`).

### F0-TC — Testing harness

- [x] F0-TC-001: Catch2 3.10.0 via FetchContent.
- [x] F0-TC-002: `test_ir.cpp` structural + equality tests.
- [x] F0-TC-003: `test_arm64_encoding.cpp` against ARM ARM.
- [x] F0-TC-004: `test_emitter.cpp` vixl integration.
- [x] F0-TC-005: `test_decoder.cpp` decoder unit tests.
- [x] F0-TC-006: `test_e2e.cpp` structural and JIT execution.
- [x] F0-TC-007: `test_jit_execution.cpp` MAP_JIT lifecycle.
- [x] F0-TC-008: `test_passes.cpp` const_prop, dce, PassManager.
- [x] F0-TC-009: `test_translation_cache.cpp` lookup, SMC, invalidation.
- [x] F0-TC-010: `test_lowering.cpp` Lowerer unit tests.
- [x] F0-TC-011: `test_signal_handler.cpp` SIGSEGV/SIGILL recovery.

---

## Fase 1 — Decoder + IR maturation (weeks 9-32)

The goal is: decoder + IR sound enough to run all of coreutils through
our user-mode translator on a reference host. This phase is mostly
grinding through x86_64 ISA + maturing the lowering.

### F1-DC — Decoder (x86_64 ISA expansion)

- [x] F1-DC-001: MOV r64, imm64 (48 B8+rd).
- [x] F1-DC-002: MOV r/m64, r64 (48 89 /r) + memory forms.
- [x] F1-DC-003: MOV r64, r/m64 (48 8B /r) + memory forms.
- [x] F1-DC-004: ADD r/m64, r64 (48 01 /r, reg direct).
- [x] F1-DC-005: SUB r/m64, r64 (48 29 /r, reg direct).
- [x] F1-DC-006: AND r/m64, r64 (48 21 /r).
- [x] F1-DC-007: OR  r/m64, r64 (48 09 /r).
- [x] F1-DC-008: XOR r/m64, r64 (48 31 /r).
- [x] F1-DC-009: NOP (90).
- [x] F1-DC-010: RET (C3).
- [x] F1-DC-011: MOV r32, imm32 (B8+rd, no REX.W).
- [x] F1-DC-012: MOV r8, imm8 (B0+rd).
- [x] F1-DC-013: MOV r/m8, r8 (88 /r) + memory.
- [x] F1-DC-014: MOV r/m16, r16 (66 89 /r) + memory.
- [x] F1-DC-015: MOV r/m32, r32 (89 /r) + memory.
- [x] F1-DC-016: ADC r/m64, r64 (48 11 /r).
- [x] F1-DC-017: SBB r/m64, r64 (48 19 /r).
- [x] F1-DC-018: CMP r/m64, r64 (48 39 /r).
- [x] F1-DC-019: TEST r/m64, r64 (48 85 /r).
- [x] F1-DC-020: INC r/m64 (48 FF /0).
- [x] F1-DC-021: DEC r/m64 (48 FF /1).
- [x] F1-DC-022: NEG r/m64 (48 F7 /3).
- [x] F1-DC-023: NOT r/m64 (48 F7 /2).
- [x] F1-DC-024: MUL r/m64 (48 F7 /4).
- [x] F1-DC-025: IMUL r/m64 (48 F7 /5).
- [x] F1-DC-026: IMUL r64, r/m64 (48 0F AF /r).
- [x] F1-DC-027: IMUL r64, r/m64, imm32 (48 69 /r).
- [x] F1-DC-028: IMUL r64, r/m64, imm8 (48 6B /r).
- [x] F1-DC-029: DIV r/m64 (48 F7 /6).
- [x] F1-DC-030: IDIV r/m64 (48 F7 /7).
- [x] F1-DC-031: SHL/SHR/SAR r/m64, imm8 (48 C1 /4|/5|/7).
- [x] F1-DC-032: SHL/SHR/SAR r/m64, CL (48 D3 /4|/5|/7).
- [x] F1-DC-033: ROL/ROR r/m64 (48 C1 /0|/1, 48 D3 /0|/1).
- [x] F1-DC-034: RCL/RCR r/m64 (48 C1 /2|/3, 48 D3 /2|/3).
- [x] F1-DC-035: BT / BTS / BTR / BTC r/m64, imm8 (48 0F BA).
- [x] F1-DC-036: BSF / BSR r64, r/m64 (48 0F BC / BD).
- [x] F1-DC-037: LZCNT r64, r/m64 (F3 48 0F BD).
- [x] F1-DC-038: TZCNT r64, r/m64 (F3 48 0F BC).
- [x] F1-DC-039: POPCNT r64, r/m64 (F3 48 0F B8).
- [x] F1-DC-040: PUSH r64 (50+rd).
- [x] F1-DC-041: POP r64 (58+rd).
- [x] F1-DC-042: PUSH imm8 / imm32 (6A / 68).
- [x] F1-DC-043: PUSHFQ / POPFQ (9C / 9D).
- [x] F1-DC-044: LEA r64, [mem] (48 8D /r).
- [x] F1-DC-045: MOVSX r64, r/m8/16/32 (0F BE / BF, 63).
- [x] F1-DC-046: MOVZX r64, r/m8/16 (0F B6 / B7).
- [x] F1-DC-047: CBW/CWDE/CDQE (98 with prefix sizes).
- [x] F1-DC-048: CWD/CDQ/CQO (48 99).
- [x] F1-DC-049: JMP rel8 (EB cb).
- [x] F1-DC-050: JMP rel32 (E9 cd).
- [x] F1-DC-051: JMP r/m64 (FF /4).
- [x] F1-DC-052: Jcc rel8 for all 16 condition codes (70-7F).
- [x] F1-DC-053: Jcc rel32 for all 16 condition codes (0F 80-8F).
- [x] F1-DC-054: CALL rel32 (E8 cd).
- [x] F1-DC-055: CALL r/m64 (FF /2).
- [x] F1-DC-056: LEAVE (C9).
- [x] F1-DC-057: RET imm16 (C2 iw).
- [x] F1-DC-058: CMOVcc r64, r/m64 for all 16 condition codes (0F 40-4F).
- [x] F1-DC-059: SETcc r/m8 for all 16 condition codes (0F 90-9F).
- [x] F1-DC-060: XCHG r64, r/m64 (48 87 /r).
- [x] F1-DC-061: CMPXCHG r/m64, r64 (48 0F B1 /r).
- [x] F1-DC-062: CMPXCHG16B m128 (48 0F C7 /1).
- [x] F1-DC-063: XADD r/m64, r64 (48 0F C1 /r).
- [x] F1-DC-064: LOCK prefix handling (emits atomics via TSO variants).
- [x] F1-DC-065: XACQUIRE / XRELEASE HLE prefixes (ignored; documented).
- [x] (bdd4f01) F1-DC-066: REP / REPE / REPNE prefixes (STOS/MOVS/CMPS/SCAS). (Decoder accepts via InlineAsm placeholder; proper IR-level loop expansion is follow-up.)
- [x] F1-DC-067: STOSB/STOSW/STOSD/STOSQ (AA / AB with size).
- [x] F1-DC-068: MOVSB/MOVSW/MOVSD/MOVSQ (A4 / A5).
- [x] F1-DC-069: CMPSB/CMPSW/CMPSD/CMPSQ (A6 / A7).
- [x] F1-DC-070: SCASB/SCASW/SCASD/SCASQ (AE / AF).
- [x] F1-DC-071: Operand size prefix 0x66 (16-bit operands).
- [x] F1-DC-072: Address size prefix 0x67.
- [x] F1-DC-073: Segment override prefixes (documented; ES/CS/SS/DS are no-ops in 64-bit).
- [x] F1-DC-074: %fs / %gs segment base accesses (TLS / TEB).
- [x] F1-DC-075: RIP-relative addressing (mod=00 rm=101).
- [x] F1-DC-076: SIB byte decoding (rm=100 in ModR/M).
- [x] F1-DC-077: REX.R / REX.X / REX.B — reject no longer; handle.
- [x] F1-DC-078: Use a table-driven decoder for opcode dispatch.
- [x] F1-DC-079: Instruction length validator (reject 16+ byte oversized encodings).
- [x] F1-DC-080: Decoder fuzz harness (AFL++) seeded with coreutils disassembly.
- [x] (cd59ba5) F1-DC-081: Differential test against Zydis for agreement on decoded length + mnemonics. (Length parity: 16 cases. Mnemonic check deferred to F1-DC-087.)
- [x] F1-DC-082: INT3 (CC) — decode as SIGTRAP.
- [x] F1-DC-083: HLT (F4) — reject (privileged).
- [x] F1-DC-084: CPUID (0F A2) — decode as side-effecting op.
- [x] F1-DC-085: RDTSC / RDTSCP (0F 31 / 0F 01 F9).
- [x] F1-DC-086: SYSCALL (0F 05).
- [x] (d69cff6) F1-DC-087: Zydis-free migration: our decoder is the canonical source (target ≥99% matching on coreutils). (Mnemonic differential framework lands; ≥99% measurement gated on coreutils corpus + F1-AC-003.)

### F1-IR — IR expansion

- [x] F1-IR-001: SSA `Ref` as uint32_t (FEX-style compression).
- [x] F1-IR-002: Op variants: Constant, LoadReg/StoreReg, BinOp, Compare, Load/Store x4, Jump, CondJump, Return.
- [x] (a1ee74c) F1-IR-003: Add `Flags` SSA value type (tuple of carry, zero, sign, overflow, parity, aux).
- [x] (a1ee74c) F1-IR-004: Add `WriteFlags{op, lhs, rhs, size}` producing a `Flags`.
- [x] (a1ee74c) F1-IR-005: Add `ReadFlag{flags, which}` producing a bool.
- [x] F1-IR-006: Add `JumpRel{guest_target_pc}` — branch to guest address.
- [x] (a1ee74c) F1-IR-007: Add `CondJumpFlags{flags, cc, true_target, false_target}`.
- [x] F1-IR-008: Add `Call{callee_pc}` and `RetAdjusted{pop_bytes}`.
- [x] F1-IR-009: Add `Select{cond, val_true, val_false}` (CMOV lowering).
- [x] (5bfaa98) F1-IR-010: Add `Extend{value, from_size, to_size, signed}`.
- [x] (5bfaa98) F1-IR-011: Add `Truncate{value, to_size}`.
- [x] (5bfaa98) F1-IR-012: Add `Fence{kind}` for explicit MFENCE / LFENCE / SFENCE.
- [x] (6ccef14) F1-IR-013: Add `InlineAsm{bytes}` escape hatch (last resort for odd instructions).
- [x] (c9c428c) F1-IR-014: Add `GuestPc{pc}` pseudo-op for cache keying and debugging.
- [x] (2fad1b1) F1-IR-015: IR type system — each Ref carries `OpSize` so validation catches mismatches.
- [x] (53341ac) F1-IR-016: IR validator pass — catch undef refs, mis-sized operands.
- [x] (e7ac26c) F1-IR-017: IR serialization to a compact binary form for cache storage.
- [x] (e7ac26c) F1-IR-018: IR deserialization + round-trip tests.
- [x] (c9c428c) F1-IR-019: Memoise pretty-printed form for test stability.
- [x] (0a0e8d0) F1-IR-020: IR profiler instrumentation points (future ML features).
- [x] (9de2da1) F1-IR-021: Add `BasicBlock` concept separate from flat Stmt list. (ir.hpp defines `struct BasicBlock { uint32_t id; vector<Stmt> stmts; }`.)
- [x] (9de2da1) F1-IR-022: Add `Function` with multiple blocks + entry block. (ir.hpp defines `struct Function { vector<BasicBlock> blocks; uint32_t entry; }`.)
- [x] (f7b6cad) F1-IR-023: CFG builder: group decoded Stmts into blocks by jump targets.
- [x] (759346c) F1-IR-024: Dominator tree + postorder traversal utilities.
- [x] (759346c) F1-IR-025: Loop detection (natural loops by back-edge analysis).

### F1-BK — Backend / Lowering

- [x] F1-BK-001: Emitter with mov*, ALU 3-reg, cmp+cset, memory 4-size.
- [x] F1-BK-002: Lowerer for pure + memory + Compare ops.
- [x] (61cc53f) F1-BK-003: Lowerer for Jump (unconditional ARM64 b with label).
- [x] (61cc53f) F1-BK-004: Lowerer for CondJump (cmp + cbnz + b with label). (CondJumpFlags-on-NZCV variant deferred until F1-IR-007 lands the new IR op.)
- [x] (8b845e1) F1-BK-005: Emitter label management (vixl Label class).
- [x] (61cc53f) F1-BK-006: Basic block → CFG lowering with label fix-up.
- [x] (3f29499) F1-BK-007: Linear-scan register allocator over scratch pool.
- [x] (7fb57c0) F1-BK-008: Register spill / reload to stack frame slots.
- [x] (b550cbc) F1-BK-009: Callee-saved register save / restore around guest calls.
- [x] (c0fc3c5) F1-BK-010: Extend to WRegister loads (32-bit) as first-class.
- [x] (6bcb538) F1-BK-011: Emitter for MUL/DIV multi-register output.
- [x] (e53e7a6) F1-BK-012: Emitter for NEON SIMD (128-bit vectors).
- [x] (34bd169) F1-BK-013: Emitter for floating-point (fadd, fmul, fdiv).
- [x] (946f5c6) F1-BK-014: Emitter for rotates (ror / rol).
- [x] (946f5c6) F1-BK-015: Emitter for bit manipulation (clz, cls, rbit).
- [x] (6bcb538) F1-BK-016: Emitter for atomic RMW (ldaxr/stlxr loop).
- [x] (6bcb538) F1-BK-017: Emitter for LSE atomics (CAS, LDADD).
- [x] (90a2796) F1-BK-018: Literal pool management.
- [x] (7b139a4) F1-BK-019: Code buffer flushing and I-cache invalidation integration. (jit_memory.cpp invalidate_icache + Emitter::flush_literal_pool, both wired.)
- [x] (b550cbc) F1-BK-020: Emit guest-state save on translation entry. (backend::abi::emit_block_prologue.)
- [x] (b550cbc) F1-BK-021: Emit guest-state restore on translation exit. (backend::abi::emit_block_epilogue_and_ret.)
- [x] (5bfaa98) F1-BK-022: Lowering of Extend and Truncate with correct zero/sign semantics.
- [x] (5bfaa98) F1-BK-023: Lowering of Fence (dmb ish / dsb).
- [x] (f1fd6e8) F1-BK-024: Lowering of Select via csel. (Already in lowering.cpp:372-389 + test_lowering.cpp:232.)

### F1-PS — Passes

- [x] F1-PS-001: constant_propagate.
- [x] F1-PS-002: dead_code_eliminate.
- [x] F1-PS-003: PassManager + default_pipeline.
- [x] (890e22a) F1-PS-004: Algebraic simplification (x + 0, x * 1, x ^ x → 0).
- [x] (890e22a) F1-PS-005: Common Subexpression Elimination (CSE) within a block.
- [x] (4a20c51) F1-PS-006: Copy propagation (StoreReg to LoadReg chains).
- [x] (a822bda) F1-PS-007: Redundant-load elimination across a block.
- [x] (a822bda) F1-PS-008: Dead-store elimination within a block.
- [x] (aa1e3cd) F1-PS-009: Peephole pattern matcher (IR-level patterns).
- [x] (84c03a7) F1-PS-010: Constant folding on Extend / Truncate.
- [x] (4a20c51) F1-PS-011: Strength reduction (shift for power-of-two multiply).
- [x] (7c12d88) F1-PS-012: Flag-write elimination when no reader exists. (Taken over from codex per Danny 2026-05-04; stub replaced.)
- [?] F1-PS-013: CFG simplification (remove empty blocks). Deferred until a Function-level CFG pass pipeline owns this explicitly.
- [x] (4a20c51) F1-PS-014: Branch folding (collapse `if const_true`).
- [x] (c2c1e67) F1-PS-015: Tail-call optimisation for CALL+RET → JMP patterns.
- [x] (a822bda) F1-PS-016: Pass timing instrumentation.
- [x] (53341ac) F1-PS-017: Pass manager `--debug-pass=NAME` dump hooks.

### F1-RT — Runtime

- [x] F1-RT-001: JitBuffer with MAP_JIT and pthread_jit_write_protect_np.
- [x] F1-RT-002: Signal handler for SIGSEGV / SIGILL / SIGBUS.
- [x] F1-RT-003: ScopedProtected RAII scope.
- [x] (ee943b7) F1-RT-004: CpuStateFrame layout (16 GPRs + flags + SIMD + x87).
- [x] F1-RT-005: TLS storage for per-thread guest state.
- [x] (ee943b7) F1-RT-006: Dispatcher loop (find-translation-and-jump).
- [x] F1-RT-007: Trampoline between translator and compiled blocks.
- [x] F1-RT-008: Return-address stack for guest CALL / RET tracking.
- [x] (e6b3e64) F1-RT-009: Thread-safe JitBuffer pool (many blocks).
- [x] (cfeb231) F1-RT-010: Page-protection based SMC detection (mprotect READ-ONLY).
- [x] (fdcc16c) F1-RT-011: Guest signal delivery (#PF, #UD, #DE, etc.). (Framework lands; SIGSEGV-trampoline integration deferred.)
- [x] (1412c99) F1-RT-012: FPU state save / restore (XSAVE-style). (`xmm[16]` + `x87[8]` + MXCSR + status_control in CpuStateFrame; prologue/epilogue extension is a follow-up.)
- [x] (8982d97) F1-RT-013: Guest stack pointer management (rsp). (Via `RspAdjust{delta_bytes}` IR op + lowering to add/sub on the pinned host x14.)
- [x] F1-RT-014: Guest segment registers fs / gs (TLS).
- [x] F1-RT-015: Helper calls from generated code to C++ runtime (printf-style).
- [x] (691d669) F1-RT-016: CPU feature detection: FEAT_LSE2, LRCPC2, FlagM.
- [x] (691d669) F1-RT-017: HostFeatures struct + runtime initialisation.

### F1-CA — Cache

- [x] F1-CA-001: In-memory cache with FNV-1a SMC detection.
- [x] F1-CA-002: Page-level invalidation.
- [x] (1ae143b) F1-CA-003: Persistent on-disk cache file format (version + CPU features header).
- [x] (0d4d17a) F1-CA-004: SHA-256 content hash (for cross-device trust in Fase 2.5).
- [x] (1ae143b) F1-CA-005: Cache eviction policy (LRU).
- [x] (381433e) F1-CA-006: Size-bounded cache with eviction trigger.
- [x] (691d669) F1-CA-007: Translation stats per entry (hit count, last-used).
- [x] (cd85682) F1-CA-008: Cache compaction pass (merge adjacent blocks). (Drops superseded SMC entries; the "merge adjacent code blocks" interpretation requires re-translation and is deferred.)
- [x] (58e47a9) F1-CA-009: Cache writer thread (offload serialization).
- [x] (9a9308e) F1-CA-010: zstd compression for on-disk entries.

### F1-LN — Lean spec expansion

- [x] F1-LN-001: Initial syntax / semantics / machine state.
- [x] (cb4e170) F1-LN-002: Add Flags type to `Syntax.lean`.
- [x] (cb4e170) F1-LN-003: Add Block / Function to Syntax.
- [x] (57455ad) F1-LN-004: Extend evalPure to cover Compare and Extend.
- [x] (57455ad) F1-LN-005: Define MachineState with memory (function Nat → UInt8).
- [x] (57455ad) F1-LN-006: Step relation for StoreReg / LoadReg / LoadMem / StoreMem.
- [x] (ff57d65) F1-LN-007: Step relation for CondJumpFlags.
- [?] F1-LN-008: Add mathlib dependency to Lake. (Deferred — `bv_decide` from `Std.Tactic.BVDecide` covers the F1-LN-009 use case without mathlib; mathlib lands when a proof actually needs it.)
- [x] (ff57d65) F1-LN-009: Prove `maskToSize_idem` (remove sorry).
- [x] (04c4fa0) F1-LN-010: Prove `constant_propagate` soundness (observable equivalence). (Per-op `cp_fold_op_sound` proven; whole-program `exec → Trace` lift is the F1-LN-013 follow-on.)
- [x] (d08c090) F1-LN-011: Prove `dead_code_eliminate` soundness. (Per-op `evalPure_unaffected_by_unread_ref` proven; whole-pass composition is F1-LN-012.)
- [x] (166f391) F1-LN-012: Prove DCE+CP composition preserves semantics. (Per-op closure of CP and DCE under trace equivalence proven in ConstantPropagation.lean and DeadCodeElimination.lean; whole-program `exec` composition deferred to when Function-level trace interpretation lands.)
- [x] (451c669) F1-LN-013: Define "observable trace" formally.
- [x] (166f391) F1-LN-014: Weak memory model skeleton (per-thread rfunction + shared store). (TSO.lean: TSO struct + StoreBuffer + per-core FIFO drain model.)
- [x] (166f391) F1-LN-015: TSO axioms as lemmas over the weak memory model. (TSO.lean: load_store_self, load_store_other, fence_publishes_two, sb_litmus, propagate_publishes, etc.)
- [x] (166f391) F1-LN-016: TSO-adaptive pass soundness (statement only; proof in Fase 2.5). (TSO.lean + TSORewrite.lean: M1 fence_elim_quiescent, M2 bar_elim_trace, M3 bar_elim_spectator_obs — full soundness proven.)

### F1-TC — Testing

- [x] F1-TC-001: Catch2 test executable builds and runs.
- [x] F1-TC-002: Integration test: translate + cache + execute + re-execute (hit).
- [x] (0da8c7b) F1-TC-003: Differential test harness: Prisma IR execution vs QEMU user-mode. (Python harness in `tools/diff-qemu/`; soft-skips when qemu-x86_64 absent. Probe validates the environment; corpus mode is next.)
- [x] (daedf45) F1-TC-004: Fuzzing infrastructure (AFL++ build recipe).
- [x] (58e47a9) F1-TC-005: Coverage instrumentation (llvm-cov).
- [x] (98867bd) F1-TC-006: Coverage report published to `prisma-emu.dev/coverage`. (Local generation via `tools/coverage/gen.sh`; the `prisma-emu.dev` upload step is gated on F0-LG-003 + active CI runner.)
- [x] (0d4d17a) F1-TC-007: Performance regression harness (simple microbenchmarks).
- [x] (90a2796) F1-TC-008: UBSan / ASan / TSan builds added to CI matrix.
- [x] (fc0186b) F1-TC-009: Lean proof check added as a blocking CI step.
- [x] (c19e609) F1-TC-010: Property-based tests for IR passes (QuickCheck-style via rapidcheck). (Implemented via Catch2 + custom RNG; rapidcheck dep avoided. 5 property tests, +215 assertions.)
- [x] F1-TC-011: Golden-output tests for decoder (x86 bytes → IR pretty-print).
- [x] (8b845e1) F1-TC-012: Stress test: translate 10k distinct blocks, measure cache behaviour.

### F1-AC — Academic (Fase 1 concern)

- [x] (8f0f182) F1-AC-001: Start LaTeX draft in `papers/drafts/01-early-results/`.
- [x] (8f0f182) F1-AC-002: Outline paper structure (intro, IR, passes, evaluation, related).
- [x] (c8ecfb4) F1-AC-003: Reproduce baseline: QEMU / Box64 / FEX on the same hardware. (Driver framework in `tools/benchmarks/bench.py`; soft-skips per engine. Real numbers gated on hardware + binaries.)
- [?] F1-AC-004: First benchmark table (Dhrystone / CoreMark vs baselines). **(Blocked: requires Danny's ARM64 hardware and F2-BM baselines)**
- [x] (0c98045) F1-AC-005: Write 3-paragraph blog post when first program runs (Notepad XP? coreutils?). (`prisma_run` (b7bd82b) validated end-to-end on Apple silicon; blog-drafts/004 documents the milestone.)

### F1-DC — Documentation

- [x] (8f0f182) F1-DC-001: RFC 0003 — opcode dispatch strategy (table vs switch).
- [x] (8f0f182) F1-DC-002: RFC 0004 — flags model (lazy vs eager, snapshot-based).
- [x] (2097096) F1-DC-003: RFC 0005 — basic block representation + CFG construction.
- [x] (fc0186b) F1-DC-004: RFC 0006 — register allocator design.
- [x] (fc0186b) F1-DC-005: RFC 0007 — cache file format.
- [x] (91d1435) F1-DC-006: Blog post: "From x86 to ARM64, one instruction at a time".
- [x] (de05b03) F1-DC-007: Blog post: "Designing an IR you can prove correct".
- [x] (91d1435) F1-DC-008: Blog post: "JIT memory on Apple silicon — what actually works".
- [x] (2097096) F1-DC-009: Update `CLAUDE.md` with new subsystems as they land.

---

## Fase 2 — ISA completo + Linux user-mode (weeks 33-56)

Target: pass 85%+ of the coreutils test suite via our user-mode
translator on a reference Linux ARM64 box.

### F2-SY — Syscall layer

- [x] (abbe81c) F2-SY-001: Design syscall dispatch (guest syscall # → host syscall # or emulation).
- [x] (abbe81c) F2-SY-002: Implement open, close, read, write (minimal stdio).
- [x] (abbe81c) F2-SY-003: Implement stat family (stat, lstat, fstat, newfstatat).
- [x] (abbe81c) F2-SY-004: Implement mmap / munmap / mprotect with translation-cache awareness.
- [x] (abbe81c) F2-SY-005: Implement brk / sbrk.
- [x] (9ae522b) F2-SY-006: Implement clone (threads).
- [x] (d0a459c) F2-SY-007: Implement futex (critical for pthread).
- [x] (abbe81c,9ba0dd9) F2-SY-008: Implement gettimeofday / clock_gettime.
- [x] (abbe81c,9ba0dd9) F2-SY-009: Implement getpid, getuid, geteuid, gettid.
- [x] (abbe81c) F2-SY-010: Implement exit / exit_group.
- [x] (pending commit) F2-SY-011: Implement execve (cross-ISA — stub returning -ENOSYS for x86_64 ELF, -ENOEXEC otherwise).
- [x] (abbe81c) F2-SY-012: Implement dup / dup2 / dup3 / pipe.
- [x] (9ba0dd9) F2-SY-013: Implement fcntl (subset).
- [x] (9ba0dd9) F2-SY-014: Implement ioctl (passthrough with struct translation).
- [x] (08e672d) F2-SY-015: Implement socket / bind / listen / accept / connect.
- [x] (08e672d) F2-SY-016: Implement read / write socket families.
- [x] (pending commit) F2-SY-017: Implement signal delivery to guest (sigaction bridge).
- [x] (pending commit) F2-SY-018: Implement rt_sigprocmask / rt_sigsuspend.
- [x] (abbe81c,9ba0dd9) F2-SY-019: Implement getcwd / chdir / fchdir.
- [x] (9ba0dd9) F2-SY-020: Implement unlink / rename / mkdir / rmdir.
- [x] (9ba0dd9) F2-SY-021: Implement lseek / pread / pwrite.
- [x] (9ba0dd9) F2-SY-022: Implement readv / writev.
- [x] (f9ee56f) F2-SY-023: Implement poll / ppoll / select / epoll_wait.
- [x] (e04885f) F2-SY-024: Implement epoll_create / epoll_ctl.
- [x] (cf5f668) F2-SY-025: Implement getdents / getdents64.
- [x] (51c9a8a) F2-SY-026: Implement wait4 / waitid / waitpid.
- [x] (51c9a8a) F2-SY-027: Implement prlimit64 / getrlimit / setrlimit.
- [x] (51c9a8a) F2-SY-028: Implement prctl (subset — no_new_privs, etc.).
- [x] (6bc6dec) F2-SY-029: Implement arch_prctl (sets %fs / %gs base).
- [x] (cf5f668) F2-SY-030: Implement set_tid_address.
- [?] F2-SY-031: Implement mmap2 / old_mmap. **(not applicable — x86_64 uses mmap syscall 9)**
- [x] (pending commit) F2-SY-032: Implement robust_futex structure translation (set_robust_list / get_robust_list).
- [x] F2-SY-033: Errno translation table — `SyscallError::to_errno` (-ENOSYS/-EFAULT/-EPERM/-EINTR) + `SyscallHandler::dispatch_raw` encoding the guest's `-errno`-in-`rax` return convention (`shell/prisma-runtime/src/syscall_handler.rs`). ARM64 Linux uses identical errno magnitudes; the work was the typed-error → ABI mapping.
- [x] F2-SY-034: iovec struct translation — `Iovec` marshalling (`shell/prisma-runtime/src/guest_structs.rs`, 16-byte LE round-trip, short-buffer-safe).
- [x] F2-SY-035: timespec / timeval / sigset_t struct translation. timespec + timeval in `guest_structs.rs` (signed `time_t`, round-trip + bounds); sigset_t = `guest_signal::Sigset` (kernel 8-byte mask, set ops + rt_sigprocmask semantics, SIGKILL/SIGSTOP unblockable).
- [x] (pending commit) F2-SY-036: termios / winsize for isatty / ioctl(TIOCGWINSZ). Winsize 80x24 default + TCGETS returns -ENOTTY for non-terminal fds.
- [x] F2-SY-037: Syscall fuzz harness (proptest over syscall numbers + args; `shell/prisma-runtime/tests/fuzz_syscall.rs` — deny-by-default-never-leaks + classify totality + never-panics).
- [x] (4001bd4) F2-SY-038: Syscall strace-like logger (`PRISMA_STRACE=1`).

### F2-IR — IR for full x86_64

- [x] (db74b8a) F2-IR-001: SIMD operand types (Vec128, Vec256). (Vec128 lands; Vec256 deferred until AVX decoder work.)
- [x] (50caa95) F2-IR-002: SSE ops (ADDPS/SS, MULPS/SS, SUBPS/SS, DIVPS/SS, ...). (Closed: ADDPS/PD/SS/SD + SUB/MUL/DIV/MIN/MAX/SQRT, HADDPS/PD, CMPxxPS/PD/SS/SD all landed across F2-IR-014..048. The umbrella's last-mile work was the FMA family in F2-IR-006.)
- [x] (50caa95) F2-IR-003: SSE integer ops (PADD, PSUB, PCMPEQ, PMULLW, ...). (Closed: full PADD/PSUB B/W/D/Q + sat variants, PAND/POR/PXOR, PCMPEQ/GT B/W/D + SSE4.1 PCMPEQQ + SSE4.2 PCMPGTQ, PMUL{HW,LW,UDQ,LD}, PMIN/PMAX × signed/unsigned × multiple lane sizes — landed across F2-IR-001..045.)
- [x] (50caa95) F2-IR-004: SSE shuffle / blend. (Closed: PSHUFD, PSHUFLW/HW, SHUFPS/PD, PSHUFB, PUNPCKL/H + UNPCKL/HPS/PD, PALIGNR, BLENDV PS/PD + PBLENDVB landed across F2-IR-010/011/015/036/038/046.)
- [x] (99d2056) F2-IR-005: AVX 256-bit equivalents (VADDPS, etc.). (First batch — packed FP arith, integer SIMD, FP/int bitwise, PCMPEQ/GT, UNPCK, SHUFPS/PD, HADDPS/PD, CMPxxPS/PD ymm. Lane-crossing ops follow.)
- [x] (d98bdbb) F2-IR-006: FMA (VFMADD, VFMSUB, etc.). (First batch — packed PS/PD xmm: VFMADD/SUB/NMADD/NMSUB × 132/213/231. Single VecFpFma IR op with neg_addend/neg_mul flags; ARM64 FMLA/FMLS lowering. ymm, scalar SS/SD, MADDSUB/MSUBADD deferred.)
- [x] (d9f12b5) F2-IR-007: x87 ops minimal set (FLD, FST, FADD, FMUL, FDIV, FXCH). (Reduced-precision F64 bridge; see RFC 0013. Decoder coverage includes FLD/FSTP/FXCH/FADD/FMUL/FDIV.)
- [x] (d9f12b5) F2-IR-008: x87 stack depth tracking (inspired by FEX's x87 pass). (Runtime TOS byte, logical ST(i) access, and conservative intra-block x87 stack forwarding landed.)
- [x] (pending commit) F2-IR-009: MMX ops (rare in modern binaries; decoder stub emitting InlineAsm for unprefixed 0F 6E/6F).

### F2-BK — Backend for full ISA

- [x] (50caa95) F2-BK-001: Lowering for SIMD via NEON. (Closed: VecBinOp / VecFpBinOp / VecFpScalarBinOp / VecCmp / VecUnpack / VecShift{Imm,Bytes} / VecShuffle{32x4,2Src,H4} / VecPshufb / VecAlignr / VecExtend / VecAbs / VecMaskMsb / VecMaskFp / VecFpRound / VecBlend / VecFpFma plus the GPR↔XMM bridge and Load/StoreVec{Reg,Hi} all lowered to NEON via vixl across the F2-IR-001..006 + F2-BK-006 work.)
- [x] (50caa95) F2-BK-002: SIMD shuffle lowering (ARM tbl / zip / uzp / trn). (Closed alongside F2-BK-001: VecPshufb uses TBL, VecUnpack uses ZIP, VecShuffle{32x4,2Src,H4} use TBL/EXT/INS, VecAlignr uses EXT.)
- [x] (50caa95) F2-BK-003: Lowering for AVX (use pair of NEON vectors for 256-bit). (Closed: pair-of-Vec128 representation via LoadVecRegHi/StoreVecRegHi + ymm_hi[16] in CpuStateFrame; 256-bit ops compile to two NEON ops on consecutive scratch regs. F2-IR-005 and the FMA ymm extension exercise the pattern end-to-end.)
- [x] (50caa95) F2-BK-004: Lowering for FMA via NEON FMLA. (Closed: vfmla_q / vfmls_q / vfneg_q / vmov_q primitives plus the VecFpFma lowering arm. F2-IR-006 and its ymm extension exercise the four sign combinations.)
- [x] (d9f12b5) F2-BK-005: Lowering for x87 (software emulation for rare cases). (Direct reduced-precision push/pop/load/store lowering landed; full 80-bit helper path deferred.)
- [x] (0597402) F2-BK-006: SIMD register allocator (NEON v0-v31). (Pool widened V0..V7 → V0..V23 [05044f8]; FP last-use expiry added [0597402] — same liveness machinery as the GPR allocator. Pair-allocator scaffolding + spill plumbing deferred until measured demand.)
- [x] (8317648) F2-BK-007: Lowering for MUL/DIV multi-register results (rax:rdx). (Adds BinOpKind::UMulHi/SMulHi/UDiv/SDiv/UMod/SMod; MUL writes both halves of the 128-bit product; DIV writes UDiv quotient + UMod remainder. Const-prop folds with __int128 for compile-time constants. 64-bit dividend only — full 128/64 with explicit RDX:RAX is a follow-up.)
- [x] (5448c9b) F2-BK-008: Lowering for REP prefix — loop generation. (RepStos / RepMovs IR ops emit native ARM64 cbz+cbnz loops via existing label/branch infrastructure. Pinned guest regs RCX/RDI/RSI/RAX modified in-place; no scratch SSA refs needed.)
- [x] (5448c9b) F2-BK-009: Lowering for string ops (STOSB etc.) via ARM memset/memcpy intrinsic inline. (Closed alongside F2-BK-008. STOSB/STOSW/STOSD/STOSQ + MOVSB/MOVSW/MOVSD/MOVSQ all decoded with F3 prefix → RepStos/RepMovs. CMPSB/SCASB still fall through to InlineAsm; deferred.)
- [x] (d9f12b5) F2-BK-010: Call / Return lowering with return-stack. (CallRel/CallReg/RetAdjusted decoder path, guest stack push/pop lowering, translator exit metadata, and dispatcher RAS stats.)

### F2-PS — Passes for Fase 2

- [x] (d9f12b5) F2-PS-001: x87 stack elimination pass (FEX-style). (Conservative intra-block x87 stack forwarding pass wired into default_pipeline.)
- [x] (cac89f7) F2-PS-002: Flag elimination (remove unused flag writes — Decoder already hints). (Extended DCE to mark WriteFlags / ReadFlag / WriteFlagsFp / WriteFlagsPtest as pure, and added missing operand-collect entries for WriteFlags / ReadFlag / CondJumpFlags / StoreVecRegHi / VecFpFma so the live-set is correct. F1's flag_write_elimination [F1-PS-012] handles the CmpFlags pattern; this commit covers the SSA WriteFlags family.)
- [x] (ff41e83) F2-PS-003: Loop-invariant code motion (LICM).
- [x] (0396c19) F2-PS-004: Global CSE via dominator-based analysis.
- [x] (pending commit) F2-PS-005: Inlining of short helpers (stub pass scanning for CallRel candidates; actual cross-block inlining deferred).

### F2-BM — Benchmarks

- [x] (533fc70) F2-BM-001: Dhrystone harness (Python driver + C source bundled).
- [x] (e59c60a) F2-BM-002: CoreMark harness.
- [x] (e59c60a) F2-BM-003: nbench harness.
- [?] F2-BM-004: SPEC CPU2017 subset (the ones that run without GUI / net). **(Blocked: requires SPEC license from Danny)**
- [?] F2-BM-005: Per-baseline runners: Prisma, QEMU, Box64, FEX, native. **(Blocked: requires Danny's ARM64 hardware to execute)**
- [x] (533fc70) F2-BM-006: Result schema (JSON) + aggregation.
- [x] (e59c60a) F2-BM-007: Markdown / LaTeX report generation.
- [?] F2-BM-008: `prisma-bench run --backend prisma --corpus dhrystone` fully wired. **(Blocked: requires Danny's ARM64 hardware to execute)**
- [?] F2-BM-009: First public results table on prisma-emu.dev/benchmarks. **(Blocked: requires Danny's ARM64 hardware to execute)**
- [?] F2-BM-010: Performance target: 30-45% of native at end of Fase 2. **(Blocked: requires Danny's ARM64 hardware to execute)**

### F2-AC — Academic (Fase 2 concern)

- [ ] F2-AC-001: Submit paper 1 to LCTES 2027 or VEE 2027.
- [ ] F2-AC-002: Make arXiv preprint public when submission is accepted.
- [ ] F2-AC-003: Reproducibility package: script that regenerates every table.
- [ ] F2-AC-004: Register for the conference.

### F2-CM — Community

- [ ] F2-CM-001: Open Discord server to public when coreutils passes.
- [ ] F2-CM-002: Launch blog RSS feed.
- [ ] F2-CM-003: First "ask me anything" post in r/EmulationOnAndroid (lurk-only until then).
- [ ] F2-CM-004: Submit 3 upstream patches to Wine / FEX / Box64 (good will).

---

## Fase 2.5 — Frontier research (weeks 57-80)

Five pillar prototypes, no product. This is the épico-defining block.

### F25-NP — NPU-Assisted Translation (Pillar 1)

- [ ] F25-NP-001: ONNX Runtime integration in C++ (link against libonnxruntime).
- [ ] F25-NP-002: NNAPI delegate wiring on Android.
- [ ] F25-NP-003: MediaTek NeuroPilot delegate integration.
- [ ] F25-NP-004: Qualcomm Hexagon SDK delegate integration.
- [ ] F25-NP-005: Training data pipeline: capture (bytecode, runtime-trace) pairs.
- [ ] F25-NP-006: Feature extraction: opcode histogram, branch density, memory footprint.
- [ ] F25-NP-007: Hot-path-prediction classifier (PyTorch, ~10 MB).
- [ ] F25-NP-008: TSO region classifier (5-way: ST, LF, SM, IO, Unknown).
- [ ] F25-NP-009: SIMD-pattern matcher (neural seq2seq toy).
- [ ] F25-NP-010: Register-allocation hint model.
- [ ] F25-NP-011: Benchmark NPU inference latency from C++.
- [ ] F25-NP-012: Fallback to CPU classifier when NPU unavailable.
- [ ] F25-NP-013: Telemetry opt-in UX in Android app.
- [ ] F25-NP-014: Anonymization pipeline (no bytecode leaves device, just features).
- [ ] F25-NP-015: Model versioning and signed distribution.
- [ ] F25-NP-016: Per-SoC model fine-tuning datasets.
- [ ] F25-NP-017: Paper 2 draft: "NPU-Assisted Dynamic Binary Translation".
- [ ] F25-NP-018: Submit paper 2 to MICRO 2028 or ASPLOS 2029.

### F25-TS — TSO adaptive pass (Pillar 3)

- [ ] F25-TS-001: Annotate IR with thread-affinity hints (static analysis).
- [ ] F25-TS-002: Runtime profiling hook (per-region observe).
- [ ] F25-TS-003: Classifier runs (offline) + signed classifications distributed.
- [ ] F25-TS-004: Rewrite pass: TSO→plain where proven safe.
- [ ] F25-TS-005: Conservative-fallback policy on unknown classification.
- [ ] F25-TS-006: Per-region runtime assertion (debug) that classification holds.
- [ ] F25-TS-007: Measure % of ops safely downgraded on reference workloads.
- [ ] F25-TS-008: Target: 15-20% speedup on single-threaded guest code.

### F25-LN — Formal verification of TSO pass (Pillar 2)

- [x] (166f391) F25-LN-001: Formalise classifier invariants in Lean. (TSORewrite.lean: Quiescent, WritePrivate)
- [x] (166f391) F25-LN-002: Prove rewrite preserves observable semantics under invariants. (TSORewrite.lean: M1-M4)
- [ ] F25-LN-003: Connect runtime assertions to the Lean formal invariants.
- [ ] F25-LN-004: Paper 3 draft: "Formally Verified IR for x86 DBT".

### F25-RS - Rust core migration (active swarm)

- [~|claude-ir-core] F25-RS-001: Stabilize `shell/prisma-ir` public IR surface against C++ `ir.hpp` and Lean `Syntax.lean`.
- [~|codex-decoder] F25-RS-002: Expand `shell/prisma-decoder` opcode coverage with unit tests and differential fixtures.
- [~|codex-cache] F25-RS-003: Restore real translation-cache implementation with SHA-256 envelope and persistence tests.
- [~|claude-passes] F25-RS-004: Implement `Pass` + `PassPipeline` and migrate const-prop/DCE/CSE skeletons.
- [~|claude-runtime] F25-RS-005: Build dispatcher/JIT/signal/SMC runtime API in Rust aligned to current C API.
- [~|codex-backend] F25-RS-006: Build ARM64 assembler/lowerer smoke path and backend ABI shim.
- [~|codex-integracion] F25-RS-007: Add CI-visible pure-Rust and C++/Rust boundary validation harness; Windows workspace tests and clippy pass locally via `scripts/validate-rust-workspace.ps1`, and `ffi-bridge.yml` now has a Windows/MSVC job for the same gate.
- [~|codex-integracion] F25-RS-008: Unblock Windows C++ test runner loading (`0xC000007B` Debug loader) before enabling C++/Rust differential CI.
- [~|codex-integracion] F25-RS-009: Fix Windows CTest/Catch2 Unicode discovery; Windows now uses ASCII smoke tests for CI-visible validation, while full per-case discovery remains mojibake and should be revisited before granular Windows reporting.

### F25-CA — Distributed translation cache (Pillar 4)

- [ ] F25-CA-001: SHA-256 content hash.
- [ ] F25-CA-002: Cloudflare R2 bucket + object path scheme.
- [ ] F25-CA-003: Rust cache service (Axum): POST /cache, GET /cache/{hash}.
- [ ] F25-CA-004: Cache entry signature (Ed25519 signing key).
- [ ] F25-CA-005: Client verifies signature before mmap+exec.
- [ ] F25-CA-006: Pre-population script (for top-500 games).
- [ ] F25-CA-007: libp2p integration (DHT).
- [ ] F25-CA-008: P2P cache exchange protocol design.
- [ ] F25-CA-009: Peer discovery + trust anchors.
- [ ] F25-CA-010: Cross-device eligibility (same SoC + feature set only).
- [ ] F25-CA-011: Telemetry: cache hit rate, first-launch time savings.
- [ ] F25-CA-012: Publish protocol spec as standalone document.

### F25-AV — AVF hybrid virtualization (Pillar 5)

- [ ] F25-AV-001: AVF compatibility detection (Pixel 7a+/Tensor).
- [ ] F25-AV-002: Minimal VM image with Windows-on-ARM64.
- [ ] F25-AV-003: crosvm integration as guest launcher.
- [ ] F25-AV-004: virtio-console for debug.
- [ ] F25-AV-005: Bridge: native ARM64 regions run in guest, x86 in DBT.
- [ ] F25-AV-006: ARM64EC awareness in our translation scheduler.
- [ ] F25-AV-007: Measure speedup on DX11 hot loops.

### F25-GX — Graphics translation pre-work (Pillar 6)

- [ ] F25-GX-001: Whole-graph shader analyser prototype (Python, offline).
- [ ] F25-GX-002: Identify 20 hot-loop patterns from Portal / HL2.
- [ ] F25-GX-003: Handwritten optimised Vulkan snippets for each.
- [ ] F25-GX-004: Runtime pattern matcher in DXVK fork.
- [ ] F25-GX-005: Measure FPS delta on a controlled scene.

---

## Fase 3 — Wine integration (weeks 81-112)

### F3-WN — Wine and Windows programs

- [x] (e171cf1) F3-WN-001: Fork Wine 9.x ARM64 under `third_party/wine`.
- [x] (16eaff5) F3-WN-002: Build Wine with our CMake glue.
- [x] (9bd0c6e) F3-WN-003: Implement `wow64cpu.dll` stub matching Wine's BTCpu interface.
- [x] (f40f158) F3-WN-004: `pBTCpuProcessInit` / `pBTCpuThreadInit`.
- [x] (03bd145) F3-WN-005: `pBTCpuSimulate` — main dispatch loop.
- [x] (98fa05a) F3-WN-006: Synchronize Wine 11.14's ARM64EC `CONTEXT_AMD64`
      through the CHPE/TEB CPU area; the current `xtajit64` ABI has no stale
      `pBTCpuGetContext` / `pBTCpuSetContext` exports.
- [ ] F3-WN-007: `pBTCpuNotifyMapViewOfSection`.
- [ ] F3-WN-008: `pBTCpuFlushInstructionCache2`.
- [ ] F3-WN-009: Loader PE parser (fallback if Wine's isn't reused).
- [ ] F3-WN-010: Relocations handling for guest DLLs.
- [x] (21c44eb) F3-WN-011: Import table translation.
- [ ] F3-WN-012: TLS callback handling.
- [ ] F3-WN-013: Integration test: run Notepad.exe (Windows XP).
- [ ] F3-WN-014: Integration test: run Calc.exe.
- [ ] F3-WN-015: Integration test: run Paint.exe.
- [ ] F3-WN-016: First bigger target: Photoshop 7 (or AutoCAD LT 2000).
- [ ] F3-WN-017: Document our Wine patch series for future upstream.
- [x] (14108fa) F3-WN-018: Pin an x86-64 Windows Oh My Posh compatibility fixture with
      version, SHA-256 and MIT attribution; never silently download `latest` in
      a test.
- [x] (f8261441) F3-WN-019: Run `oh-my-posh.exe version` on Android ARM64 through Prisma;
      assert exit code 0 and captured stdout/stderr.
- [ ] F3-WN-020: Render a deterministic local prompt with
      `oh-my-posh.exe print primary --config sample.omp.json --shell uni` and
      verify UTF-8 plus ANSI output against a checked-in expectation.
- [x] (50effe2) F3-WN-021: Compatibility report for the current ChatGPT Windows package:
      package format, architecture, WinUI/WebView, networking, TLS, auth and
      graphics dependencies; record blockers before implementation.
- [ ] F3-WN-022: Stretch integration test: user-acquired ChatGPT for Windows
      reaches its first usable window on Android without Prisma redistributing
      the proprietary package or credentials.

### F3-SH — Shell / orchestrator (Rust)

- [x] F3-SH-001: Cargo workspace setup under `shell/`.
- [x] F3-SH-002: JNI bridge crate to call from Kotlin.
- [x] F3-SH-003: Container lifecycle: create, list, delete.
- [ ] F3-SH-004: Wine prefix management (per-container).
- [x] F3-SH-005: Overlay filesystem (FUSE or layered).
- [ ] F3-SH-006: Component downloader (Wine bundle, DXVK bundle, VKD3D bundle).
- [ ] F3-SH-007: SHA-256 verification of downloads.
- [ ] F3-SH-008: Config TOML parsing + validation.
- [ ] F3-SH-009: Crash reporter integration (Sentry via reqwest).
- [ ] F3-SH-010: P2P cache client (libp2p).
- [ ] F3-SH-011: Translation cache persistence to disk.
- [x] F3-SH-012: Unit tests + integration tests.
- [x] (43042ab) F3-SH-013: Windows console session API with owned stdin/stdout/stderr
      pipes, environment and working directory; `Drop` plus explicit stop must
      terminate/reap the child and close every handle deterministically.
- [x] (18afe5f) F3-SH-014: Console integration tests for UTF-8, ANSI, resize, cancellation,
      exit status and restart isolation with no leaked process or handle.

### F3-ND — Android app

- [x] F3-ND-001: Gradle project under `android/app`.
- [x] F3-ND-002: Min SDK 29, target SDK latest.
- [x] F3-ND-003: Compose UI skeleton.
- [x] F3-ND-004: Container list screen.
- [x] F3-ND-005: Import .exe flow (SAF integration).
- [x] F3-ND-006: Run container screen with log view.
- [ ] F3-ND-007: Settings screen.
- [x] F3-ND-008: Bridge to Rust shell via JNI.
- [ ] F3-ND-009: Performance Hint API usage.
- [ ] F3-ND-010: Game Mode API usage.
- [ ] F3-ND-011: Permission handling for file access.
- [ ] F3-ND-012: APK signing pipeline.
- [~|codex] F3-ND-013: Instrumentation test: launch and import a sample .exe.
- [ ] F3-ND-014: Connect the Compose Terminal screen to a real guest console
      session with keyboard input, streaming output, resize and stop/restart.
- [ ] F3-ND-015: Instrumentation test: launch the pinned Oh My Posh fixture,
      display its rendered prompt, stop it and verify a clean second launch.
- [x] (d890c30f) F3-ND-016: Persist the daily Wine drive, registry and imported apps and expose them in an interactive Android cmd.exe session.
- [x] (f76125e0) F3-ND-017: Verify Wine backups and launch persistent programs from Android shortcuts.
- [x] (f76125e0) F3-ND-018: Sync small documents on demand across the signed Linux and Wine tablet apps.
- [x] (81bbbd93) F3-LX-001: Provision and verify a separate Parrot ARM64 user environment on SM-X910.
- [x] (920f9326) F3-LX-002: Accelerate the Parrot ARM64 display, modernize tablet UI and validate desktop applications.
- [x] (989d1358) F3-LX-003: Integrate Android shortcuts, live Parrot app switching and foreground display management on SM-X910.
- [x] (db3bd495) F3-LX-004: Validate Parrot internet, Plasma and guest graphics with an XFCE fallback on SM-X910.
- [?] F3-LX-005: Experimento con QEMU detenido en la SM-X910. Borrador archivado en `7d34d742`. El arranque, Firefox y la GPU se validarán mediante Prisma en F3-SYS-003 a F3-SYS-007.

### F3-XS — X server / display

- [ ] F3-XS-001: Termux-X11 integration (initial approach).
- [ ] F3-XS-002: Move to embedded X server (Xwayland or custom).
- [ ] F3-XS-003: ANativeWindow surface bridge.
- [ ] F3-XS-004: Vulkan swap-chain passthrough.
- [ ] F3-XS-005: Input mapping: touch / mouse / gamepad.
- [ ] F3-XS-006: On-screen gamepad overlay.
- [ ] F3-XS-007: Virtual mouse cursor in touchscreen mode.
- [x] (77a78fcb) F3-XS-008: Present a Wine GDI window inside the offline Android APK and verify touch, repaint and close on ARM64.

---

## Fase 4 — Graphics + games (weeks 113-140)

### F4-GX — Graphics stack

- [ ] F4-GX-001: DXVK 2.x integration.
- [ ] F4-GX-002: VKD3D-Proton 3.x integration.
- [ ] F4-GX-003: Turnip runtime updater (download from AdrenoTools).
- [ ] F4-GX-004: Mali fallback via Vortek.
- [ ] F4-GX-005: Vortek++ (our improved variant).
- [ ] F4-GX-006: Shader graph analyser wired into DXVK.
- [ ] F4-GX-007: Whole-graph optimisations (pass-fusion, dead-pass removal).
- [ ] F4-GX-008: Adaptive texture transcoding by thermal budget.
- [ ] F4-GX-009: Performance overlay (FPS, frame time p99, GPU temp).
- [ ] F4-GX-010: Shader cache pre-compilation on container launch.

### F4-GM — Games

- [ ] F4-GM-001: Half-Life 2 compatibility profile.
- [ ] F4-GM-002: Portal compatibility profile.
- [ ] F4-GM-003: NFS Most Wanted 2005 profile.
- [ ] F4-GM-004: Skyrim SE profile (stretch).
- [ ] F4-GM-005: Fallout 3 profile (stretch).
- [ ] F4-GM-006: Benchmark HL2 target: 45 FPS on Dimensity 8300.
- [ ] F4-GM-007: Benchmark HL2 target: 30 FPS on Snapdragon 7s Gen 2.
- [ ] F4-GM-008: Public demo video: gameplay capture.

### F4-AC — Paper 4 (Graphics)

- [ ] F4-AC-001: Paper 4 draft: "Whole-Graph Shader Optimization".
- [ ] F4-AC-002: Submit to SIGGRAPH 2030 or HPG 2030.

---

## Fase 5 — Beta release (weeks 141-164)

### F5-UX — Polish

- [ ] F5-UX-001: Onboarding tutorial (Compose screens).
- [ ] F5-UX-002: Steam library import (one-click).
- [ ] F5-UX-003: Epic library import.
- [ ] F5-UX-004: GOG library import.
- [ ] F5-UX-005: Gamepad mapper visual editor.
- [ ] F5-UX-006: Compatibility database UI (browse / filter).
- [ ] F5-UX-007: Cloud sync UI (Pro tier).
- [ ] F5-UX-008: Diagnostic "bug report" screen with attachment.
- [ ] F5-UX-009: Dark mode + Material You theming.
- [ ] F5-UX-010: Accessibility audit (TalkBack, contrast).

### F5-BT — Beta program

- [ ] F5-BT-001: Beta application form on prisma-emu.dev.
- [ ] F5-BT-002: Accept first 100 beta testers.
- [ ] F5-BT-003: Private Discord channel for beta.
- [ ] F5-BT-004: Feedback intake form.
- [ ] F5-BT-005: Weekly beta build cadence.
- [ ] F5-BT-006: Scale to 500 beta testers.
- [ ] F5-BT-007: Compatibility database seeded with 100 games.
- [ ] F5-BT-008: Crash rate target: <1% of sessions.

### F5-AC — Academic (Fase 5 concern)

- [ ] F5-AC-001: Paper 3 (formal IR) camera-ready.
- [ ] F5-AC-002: Conference attendance + talk (one of MICRO / ASPLOS / POPL).

### F5-PR — Press

- [ ] F5-PR-001: Pitch Phoronix with benchmark vs FEX/Box64.
- [ ] F5-PR-002: Pitch Ars Technica with story angle.
- [ ] F5-PR-003: Pitch Android Authority / Android Police.
- [ ] F5-PR-004: Publish demo video on YouTube.

---

## Fase 6 — v1.0 + open-sourcing (weeks 165-188)

### F6-OS — Open source

- [ ] F6-OS-001: Decide MIT for core + IR + NPU + graphics research.
- [ ] F6-OS-002: Remove closed-source guards from `core/`.
- [ ] F6-OS-003: Write `OSS-LICENSE` + attribution files.
- [ ] F6-OS-004: Publish `prisma-emu/prisma-core` (MIT).
- [ ] F6-OS-005: Keep `prisma-emu/prisma-app` (freemium).
- [ ] F6-OS-006: Public contributing guide.
- [ ] F6-OS-007: Governance model (one BDFL initially, grow later).
- [ ] F6-OS-008: Accept first external PR.

### F6-BZ — Monetization

- [ ] F6-BZ-001: Stripe + Paddle billing integration.
- [ ] F6-BZ-002: Pricing: $19.99 one-time Premium, $4.99/mo Pro.
- [ ] F6-BZ-003: Regional pricing tiers (IN / SEA / LatAm / Africa at 50%).
- [ ] F6-BZ-004: Licence key generation + verification.
- [ ] F6-BZ-005: Receipt emails, refunds workflow.
- [ ] F6-BZ-006: Annual subscription vs monthly.

### F6-DS — Distribution

- [ ] F6-DS-001: GitHub Releases automated (tag-triggered).
- [ ] F6-DS-002: Samsung Galaxy Store listing.
- [ ] F6-DS-003: Epic Games Store Android listing.
- [ ] F6-DS-004: Huawei AppGallery listing.
- [ ] F6-DS-005: Explicit decision: NOT Google Play.
- [ ] F6-DS-006: Updater infrastructure (in-app delta updates).

### F6-LG — Legal

- [ ] F6-LG-001: Trademark in additional jurisdictions (EU, JP).
- [ ] F6-LG-002: Revise ToS for paid tier.
- [ ] F6-LG-003: Export compliance review (encryption in transit).

### F6-AC — Academic

- [ ] F6-AC-001: Retrospective blog post: "What the 3 papers taught us".

---

## FX — Cross-cutting / ongoing

### FX-CI — CI / DevEx

- [ ] FX-CI-001: Self-hosted ARM64 runner online.
- [ ] FX-CI-002: Matrix: Linux x86_64 + Linux ARM64 + macOS ARM64.
- [ ] FX-CI-003: Sanitizers job (ASan, UBSan, TSan).
- [ ] FX-CI-004: Coverage job publishing to prisma-emu.dev/coverage.
- [ ] FX-CI-005: Lean proof-check job.
- [ ] FX-CI-006: Nightly benchmark runs with regression gate.
- [ ] FX-CI-007: Nightly fuzz runs (time-budgeted).

### FX-DC — Documentation

- [ ] FX-DC-001: Blog post every 2-3 months.
- [x] (pending commit) FX-DC-002: `docs/GLOSSARY.md` of project-specific terms.
- [ ] FX-DC-003: Quarterly progress report public post.
- [ ] FX-DC-004: Video explainer series (3-5 min each) on YouTube.
- [ ] FX-DC-005: Architecture diagrams (excalidraw) regenerated per phase.

### FX-CM — Community

- [ ] FX-CM-001: Monthly office hours on Discord.
- [ ] FX-CM-002: Conference talk: FOSDEM 2028 (Emulation devroom).
- [ ] FX-CM-003: Conference talk: Open Source Summit 2028.
- [ ] FX-CM-004: Conference talk: LinuxCon 2029.

### FX-FI — Finance

- [ ] FX-FI-001: Monthly expense tracking spreadsheet.
- [ ] FX-FI-002: GitHub Sponsors set up (tiers $5-$500).
- [ ] FX-FI-003: Transparent budget post when Sponsors launches.

### FX-HC — Health

- [ ] FX-HC-001: Weekly schedule boundary: no more than 20h / week.
- [ ] FX-HC-002: 2 weeks off every 12 weeks. Non-negotiable.
- [ ] FX-HC-003: 1-month off annually.
- [ ] FX-HC-004: Therapy appointment buffer (risk mitigation).

---

## Totals (approx, lifetime plan)

- Fase 0: 80 items (most done).
- Fase 1: 160 items.
- Fase 2: 90 items.
- Fase 2.5: 50 items.
- Fase 3: 55 items.
- Fase 4: 20 items.
- Fase 5: 25 items.
- Fase 6: 25 items.
- Cross-cutting: 25 items.

**Rough total: ~530 items across the 48-54 month plan.**

This is the map. The unit of progress is a commit that closes a line.
