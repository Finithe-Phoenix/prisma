# Prisma · Plan de cierre del 15 de diciembre de 2026

**Actualización del 19 de diciembre** · Ver el
[plan acelerado y el diagnóstico de Wine](PLAN-cierre-2026-12-19.md)
antes de repetir los ensayos de este documento.

El trabajo activo sigue siendo [F3-WN-019](../BACKLOG.md) en
`codex/real-execution`, dentro de Ubuntu-22.04 en `~/prisma`.
Este corte actualiza la [secuencia de noviembre](HANDOFF-codex-executor-2026-11-23.md).
El objetivo inmediato es demostrar la ejecución de un programa x64 de Windows
en Android ARM64 y que se pueda repetir sin dejar recursos abiertos.

## Orden de entrega

| Orden | Resultado | Evidencia para cerrar |
|---|---|---|
| 1 · Motor y Wine | Corregir el primer fallo reproducible de Oh My Posh. Cubrir cada corrección con una prueba. | Mismo ejecutable y proveedor, 20 exportaciones, Wine con el thunk validado, registro de la primera divergencia y repetición desde un prefijo limpio. |
| 2 · Android ARM64 | Completar F3-WN-019 sobre hardware real. | Tres ciclos consecutivos de `oh-my-posh.exe version`, código 0, salida exacta de 30.6.3 y stderr capturado y contrastado. Verificar carga de la DLL nativa y cierre de procesos, descriptores, mapas y cachés entre ciclos. Adjuntar versión, hashes y comandos. |
| 3 · Estado y terminal | Reconciliar ROADMAP y STATUS con evidencias. Completar F3-WN-020 y la consola interactiva. | Comparación UTF-8 y ANSI con la configuración local versionada. Probar entrada, pipes, cambio de tamaño, cancelación, reinicio y cierre. |
| 4 · Ventanas | Validar Notepad XP en Android y registrar vídeo. | Abrir, escribir, guardar, reabrir y salir varias veces. Registrar compatibilidad y coste de memoria. F3-WN-022 es una prueba adicional con el paquete de Windows del usuario. |
| 5 · Gráficos y calidad | Integrar las rutas DXVK y VKD3D del roadmap y medirlas en la matriz de dispositivos. | Escenas reproducibles, comparación visual, tiempos y memoria frente a la línea base. Revisar seguridad, fuzzing, sanitizadores, pruebas formales y regresiones de reinicio. |
| 6 · Distribución | Validar la beta y preparar una versión reproducible. | Confirmar criterios y resultados de beta, errores pendientes por severidad, instalación limpia, actualización y reversión, licencias, documentación, artículos y publicación autorizada. Registrar por separado qué se probó y qué se publicó. |

Los pasos 3 a 6 quedan planificados hasta cerrar el paso 2. Las casillas
históricas de ROADMAP requieren evidencia antes de contar una entrega.
Una prueba de escritorio bajo QEMU sirve para localizar fallos y no acredita
los tres ciclos en Android. Medir la duración del primer ciclo correcto antes
de estimar fechas para las etapas restantes.

## Cómo trabajar con la memoria disponible

Ejecutar desde WSL y usar una sola tarea pesada, sin umbral de 6 GiB libres.
`scripts/prisma-local-run.sh` usa el bloqueo local de Prisma, revisa el
porcentaje comprometido de Windows y limita por defecto Cargo, CMake y los
tests a un trabajo. Si Windows supera el 85 %, la lectura falla o el bloqueo
está ocupado, devuelve 75 antes de ejecutar el comando. Revisar el motivo y
continuar con análisis ligero hasta poder repetir esa etapa. Evitar builds
directos simultáneos porque el bloqueo es cooperativo.

```bash
cd ~/prisma
export PRISMA_CORE_LIB_DIR="$PWD/core/build"
export LD_LIBRARY_PATH="$PRISMA_CORE_LIB_DIR"
scripts/prisma-local-run.sh decoder cargo +stable test --manifest-path shell/Cargo.toml --locked --offline -p prisma-decoder --lib
scripts/prisma-local-run.sh workspace cargo +stable test --manifest-path shell/Cargo.toml --locked --offline --workspace --no-fail-fast
scripts/prisma-local-run.sh core ctest --test-dir core/build --output-on-failure
```

Cada ejecución admitida muestra el directorio único en `~/prisma-logs/`
con el registro y el código de salida. Conservar el primer fallo. Reutilizar
el árbol compilado y repetir primero la prueba mínima. Si falta memoria,
reducir símbolos de depuración en un perfil de diagnóstico aislado, repetir
en el perfil normal antes del cierre y liberar únicamente recursos propios.
No cerrar aplicaciones del usuario. Para Wine, comprobar el manifiesto v3,
el parche, la revisión y el desensamblado antes de reutilizar la caché formal.

## Evidencia de la sesión local

Directorio de trabajo para los registros en WSL
`~/prisma-logs/F3-WN-019-20261215/`. Base de código `53213666`.
Los cambios del motor se compilaron antes de registrar sus commits.

- R0 (`34acea6c`) sustituye la reutilización ciega de registros por seguimiento de vida.
  El pool escalar tiene diez registros. Si se agotan, devuelve un error
  explícito en vez de sobrescribir un valor vivo. Queda pendiente implementar
  derrames si la carga real los requiere.
- D1 a D3 y NEG en Rust (`ace1e9a3`). La matriz local preexistente
  `shell/prisma-translator/tests/fused_flags.rs` (sin seguimiento) comparó
  96 653 casos en cada ruta con x86 nativo. Cero diferencias en las rutas
  fusionada, separada e interpretada. Registro `matrix1.log`, código 0.
  Los dos primeros intentos del workspace en `workspace1.log` y
  `workspace2.log` devolvieron 101. Se corrigieron las expectativas del
  decodificador y el uso de la dirección invitada en la nueva prueba de JA.
  En `workspace3.log` (101) la prueba añadida de JA carecía de la referencia
  de resultado de CmpFlags. Se corrigió el IR del test y se seleccionó la
  salida por marco para el bloque individual. Prueba aislada en
  `~/prisma-logs/f3-branch.zcBxRESw/`, código 0.
  El evaluador ARM64 de esta matriz es software. El hallazgo de JB/JAE del
  motor C++ requiere una regresión separada que cubra tanto CMP como ADD.
- Proveedor en `shell/target/f3-20261215/`. Se ejecutó
  `bash shell/target/f3-20261215/build.sh` (Cargo 1.97.1, perfil release,
  ARM64EC, offline, locked y un trabajo) y `python3 shell/target/f3-20261215/audit.py`.
  Código 0, 20 de 20 exportaciones, con advertencias del enlazador CRT.
  SHA-256 de la DLL final
  `58a9f35abcdf3c0def74677dc84fa4bc77b368320977f8665c663603288a15b3`.
  Registro `provider.log`. Los auxiliares locales de enlace y la biblioteca
  zstd verificada proceden del árbol anterior. Conservarlo.
- Diagnóstico con Wine 11.14 existente. Cuatro pruebas del parche pasaron
  y se comprobó el despacho híbrido en el desensamblado. El artefacto
  carece del manifiesto v3, así que sigue pendiente el build formal A2.
  `bash cycle.sh` desde el directorio de registros agotó 150 s en wineboot
  (124, `cycle.QbickoTy/`). El servidor se cerró y la espera devolvió 0.
  ADB en el puerto privado 5059 no detectó dispositivos y se cerró.
- En `bash cycle-local.sh` se copiaron los archivos al contenedor en 180 s.
  Wine inicializó en 16 s y cargó xtajit64 como DLL nativa. La aplicación
  excedió el límite de 85 s (124, salida estándar vacía). El hash del
  proveedor no cambió y stop y wait devolvieron 0. Evidencia en
  `cycle.PPSCKWbh/prisma-evidence/`.
- `bash scripts/test-prisma-local-run.sh` (0, `32846e08`) comprobó el bloqueo,
  los umbrales 85/86, el fallo del medidor y la retención de logs y códigos.
  Intento simultáneo de prueba rechazado (75) mientras corría Wine.
- `bash ~/prisma-logs/F3-WN-019-20261215/verify.sh` (0) ejecutó en serie
  rustfmt sobre los tres archivos, `git diff --check`, Cargo test workspace
  sin filtros (1 415 correctas, 0 ignoradas), Clippy con `-D warnings` en las
  bibliotecas prisma-backend, prisma-decoder y prisma-translator, y CTest
  con el binario de core ya compilado (1 188 correctas). Registros
  `workspace4.log`, `clippy.log` y `ctest.log`. El lint global del orquestador
  y una recompilación completa de C++ quedan fuera de esa comprobación.
- `bash cycle-stream.sh` (2, `cycle.tHhDlXQV/`) falló en la transferencia
  de archivos por tiempo agotado antes del arranque. El intento con
  `bash cycle-packed.sh` (124, `cycle.soJb8Ltu/prisma-evidence/`) sí llegó
  a ejecutar la aplicación. La preparación del archivo tardó 152 s y la
  extracción 44 s. Wine inicializó en 12 s, con avisos de rundll32 en los
  entornos secundarios de 32 bits. Se confirmó la carga nativa de xtajit64.
  Con límite de 260 s, se midieron 267 s incluido el cierre, 0 bytes en
  stdout y 1 894 en stderr con traza de Wine. Stop y wait devolvieron 0.
  En dos muestras, `memory.events` y `memory-late.events` mostraron cero
  eventos OOM. El host marcó 52 % de memoria comprometida en una muestra.
  Se retiraron el contenedor y el archivo temporal, se liberó el bloqueo y
  se detuvo Docker Desktop, que estaba apagado al empezar.

## Siguiente prueba de F3-WN-019

Mantener el claim abierto. Hay 0 de 3 ciclos válidos. El código 124 pertenece
al límite del diagnóstico. Se desconoce si la espera se debe al coste de la
emulación o a un bucle. El fallo anterior de Go no apareció en estos dos
lanzamientos y eso no acredita su corrección.

1. Reutilizar el entorno de `cycle-local.sh` con un prefijo nuevo. Verificar
   los hashes y la carga del proveedor. Usar una sola copia de Wine por
   sesión y separar las evidencias de cada ejecución.
2. En el proveedor de diagnóstico, distinguir el avance por bloques de
   las transiciones a Wine con contadores acotados por hilo en
   `run_simulation` y `DispatchStop::BlockLimit`. Comparar el progreso
   con una carga mínima que termine. Sin volcados de memoria ni trazas
   por instrucción. Aislar la primera divergencia en una prueba pequeña.
3. Corregir y repetir la matriz, los tests y la comprobación de exportaciones.
   Retirar el diagnóstico adicional antes de capturar la salida definitiva.
   Validar Wine formalmente y ejecutar los tres ciclos en Android ARM64.

El registro local de Git conserva por separado la investigación previa de
noviembre y la matriz de pruebas sin seguimiento. No se publicaron cambios.
