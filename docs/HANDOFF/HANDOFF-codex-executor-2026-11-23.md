# Handoff: Codex como ejecutor y plan de cierre (2026-11-23)

Documento de continuidad. Una sesion nueva de Claude o de Codex puede retomar
el hilo desde aqui. Complementa
[HANDOFF-migration-2026-08-17.md](HANDOFF-migration-2026-08-17.md), que sigue
vigente para el contexto tecnico de `F3-WN-019`.

## 1. Decisiones de Danny (2026-11-23)

1. **`AGENTS.md` es la fuente autoritativa de las reglas operativas.**
   `CLAUDE.md` las refleja. Reglas vigentes:
   - sin GitHub Actions: toda validacion es local, sin runners ni servicios
     de computo externos;
   - sin minimo fijo de RAM libre; usar todos los recursos del equipo;
   - un solo trabajo pesado a la vez; no iniciarlo con commit de memoria del
     host superior a 85%;
   - compilar solo en Ubuntu 22.04 WSL2, en `~/prisma`; nunca en Windows ni en
     `/mnt/c`.
2. **Codex es el ejecutor del trabajo pesado:** builds, Wine, Docker y ciclos
   largos. Claude planifica, escribe tareas acotadas, revisa diffs y logs y
   decide los commits.
3. **Codex corre sin pedir aprobacion y con acceso total**, solo bajo el
   perfil `prisma`.

## 2. Estado del repositorio al cerrar la sesion

- La copia buena es `origin/codex/real-execution` en `a4038191`
  (2026-08-24). Ya incluye el trabajo del allocator ARM64EC.
- `~/prisma` esta en la rama `codex/real-execution`, alineada con el remoto
  mas commits locales de documentacion. **Sin push**: Danny no lo ha
  autorizado todavia.
- El estado local superado quedo preservado en estas ramas (no borrar sin
  permiso):
  - `backup/local-wip-20261123`: cambios sin commitear del checkout viejo en
    `1a128de2`; incluye un `allocator.rs` temprano;
  - `backup/local-real-execution-7308be62`: commit local previo a un rebase;
    equivale a `11ce127f` del remoto.
- Hay un worktree viejo en `~/prisma-f3-serial.wMlQUoRz`, tambien en
  `a4038191`. Su `third_party/wine` es un symlink al submodulo principal y su
  `T` en `git status` es inofensivo. Esta pendiente decidir si se elimina.
- Submodulo Wine: `1012f3d9` (wine-11.14), limpio.
- Backlog: `F3-WN-019` sigue `[~|codex]`.

## 3. Configuracion del equipo

| Recurso | Valor |
|---|---|
| Host Windows | 20 hilos logicos, 15.7 GiB RAM |
| `C:\Users\daedg\.wslconfig` | `processors=20`, `memory=14GB`, `swap=16GB` (antes 8 / 12GB) |
| Codex CLI | Windows `codex-cli 0.169.0`, login ChatGPT |
| Perfil Codex | `C:\Users\daedg\.codex\prisma.config.toml` -> `approval_policy="never"`, `sandbox_mode="danger-full-access"` |

Notas:

- Esta version de Codex exige los perfiles en `<nombre>.config.toml`; rechaza
  `[profiles.x]` dentro de `config.toml`.
- El `codex` de WSL no funciona porque falta `node` en WSL. Usar siempre el CLI
  de Windows.
- Codex 0.169 no tiene `codex mcp-server`; la integracion es via `codex exec`.
- Prueba de humo superada el 2026-11-23: Codex ejecuto dentro de WSL y
  devolvio el commit y `nproc=20`.

## 4. Protocolo de despacho a Codex

Desde PowerShell, en segundo plano, una tarea a la vez:

```powershell
codex exec -p prisma --skip-git-repo-check -C C:\Users\daedg "<tarea>"
```

Plantilla minima de `<tarea>`:

```text
Repositorio: ~/prisma en WSL (rama codex/real-execution). Lee AGENTS.md primero.
Ejecuta todo con: wsl -d Ubuntu-22.04 -- bash -lc "cd ~/prisma && ..."
Objetivo: <uno solo, verificable>
Paralelismo: usa todos los hilos (nproc=20) en un unico trabajo pesado.
Criterio de exito: <comandos + codigos de salida esperados>
Logs: guardalos en ~/prisma-logs/<id-tarea>/ (fuera del repo).
No hagas push. Commitea solo si los tests pasan, con formato <scope>: <what>.
Reporta: comandos ejecutados, codigos de salida, rutas de logs, git status final.
```

Despues de cada tarea, Claude revisa el diff, los logs, la liberacion
determinista de recursos y que no se haya reintroducido instrumentacion masiva.

## 5. Plan

### Etapa A: cerrar `F3-WN-019` (Oh My Posh 30.6.3)

| # | Tarea | Ejecuta | Estado |
|---|---|---|---|
| A1 | Build base: `shell/` (cargo build/test/clippy `-D warnings`) y `core/` (cmake + tests) con todos los hilos | Codex | bloqueado: medicion hecha en `299e319d`, linea base roja (ver 5.1) |
| A2 | Reconstruir Wine ARM64EC con el patch del thunk y pasar el gate de desensamblado del Dockerfile | Codex | pendiente |
| A3 | Un ciclo de Oh My Posh para localizar el fallo actual | Codex; Claude analiza | pendiente |
| A4 | Corregir la corrupcion de allocator/page-cache que persiguen los commits `3d228f88`..`a4038191` | Claude diagnostica; Codex implementa | pendiente |
| A5 | Retirar las trazas de diagnostico masivas y dejar marcadores simbolicos acotados | Codex; Claude revisa | pendiente |
| A6 | Tres ciclos limpios: codigo 0, stdout/stderr exactos, 20 exports, sin fugas; marcar `[x] (<sha>)` | Codex; Claude verifica | pendiente |

#### 5.1 Resultado de A1 (2026-11-23)

Tres intentos; logs en `~/prisma-logs/A1/`, `A1-run2/` y `A1-run3/` (fuera del repo).

- Intentos 1 y 2 fallaron por entorno: CMake 3.22 (core pide 3.30), toolchain
  stable corrupto y `~/.bashrc` con `distcc` hacia `192.168.68.62` (prohibido
  por la regla de computo local). Corregido: CMake 3.31.12 en `~/.local/opt`
  (SHA-256 verificado), stable 1.100.0 con clippy/rustfmt y
  `~/prisma-logs/a1env.sh` para anular distcc/ccache/sccache en la medicion.
- Intento 3, hallazgos reales:
  - `core-build` falla en `core/src/runtime/syscall_handler.cpp:133`:
    `FutexWaitTable g_futex_table;` quedo fuera de `namespace prisma::runtime`
    desde `d0a459cf` (#334). Ninja se detuvo en 27/257; puede haber mas errores
    detras. `core-test` y `shell-test` no corrieron.
  - `shell-clippy` stable 1.100: 49 errores (`assert_is_empty` 23,
    `cast_possible_truncation` 13, `cast_sign_loss` 5, `manual_isolate_lowest_one` 2,
    `cast_precision_loss` 2, `cast_possible_wrap` 2, `needless_range_loop` 1,
    `single_element_loop` 1) en `prisma-passes`, `prisma-backend` y
    `prisma-decoder`, mas dependencias sin uso `thiserror` (`prisma-passes`) y
    `rspirv` (`prisma-vortek`).
  - `shell-fmt`: espacios sobrantes en `prisma-vortek/src/shader_graph.rs` y
    `texture_transcoder.rs`.
- Recursos en `core-build` (-j 20): CPU media 61 %, maxima 86 %, RAM pico
  10.3 GiB de 13 GiB de WSL, sin swap. Margen de RAM ~2.7 GiB: no subir `-j`.

### Etapa B: honestidad del roadmap (solo documentacion)

`docs/ROADMAP.md` marca `[x]` en todo hasta la Fase 6 (beta con 500 testers,
papers publicados, v1.0, MRR). Eso no corresponde al estado real: estamos en
Fase 2/3 y `F3-WN-019` esta abierto. Hay que reconciliarlo con
`docs/STATUS.md` y el codigo, desmarcando lo no hecho, para medir lo que falta.

### Etapa C: resto de la escalera Windows (Fase 3)

1. `F3-WN-020`: prompt determinista de Oh My Posh desde una configuracion local.
2. Consola Windows interactiva en la Terminal de la app (pipes, resize,
   cancelacion, teardown explicito).
3. Notepad XP estable en hardware Android real, con video.
4. `F3-WN-022` (stretch): ChatGPT para Windows hasta su primera ventana.

### Etapa D: Fases 4 a 6

Graficos (DXVK/VKD3D, Pilar 6), benchmarks, beta, papers, v1.0 y open-source
del core. Se detallan con el inventario real que entregue la Etapa B.

## 6. Pendientes de Danny (no bloquean A1)

- Autorizar el push de los commits de documentacion a
  `origin/codex/real-execution`.
- Decidir si se elimina el worktree `~/prisma-f3-serial.wMlQUoRz`.

## 7. Como retomar en otra sesion

Pegar en una sesion nueva de Claude Code abierta en `~/prisma`:

```text
Lee docs/HANDOFF/HANDOFF-codex-executor-2026-11-23.md y continua el plan desde
la primera tarea pendiente, usando Codex como ejecutor segun la seccion 4.
```

Al completar cada tarea, actualizar la columna **Estado** de la seccion 5 en
este archivo, con el sha del commit correspondiente.
