# Prisma · Plan de cierre acelerado del 19 de diciembre de 2026

**Actualización del 20 de diciembre.** Pasaron 1 425 pruebas locales de Rust.
El comando de versión agotó el plazo sin imprimir la versión. Android
sigue en 0 de 3 ciclos. Ir a [Próxima ejecución](#próxima-ejecución).

## Resultado que desbloquea la siguiente entrega

El trabajo activo es [F3-WN-019](../BACKLOG.md) en `codex/real-execution`.
La siguiente demostración es ejecutar el binario x64 fijado de Oh My Posh
30.6.3 sobre Android ARM64, capturar ambos canales y cerrar correctamente
tres veces seguidas. Se mantienen los objetivos del
[plan general](PLAN-cierre-2026-12-15.md).

| Orden | Trabajo | Prueba para pasar al siguiente punto |
|---|---|---|
| 1 | Aislar el primer bloqueo de Wine en el equipo actual | Una carga x64 mínima imprime exactamente el texto previsto, devuelve 0 y cierra Wine. Las muestras del programa grande identifican la función que detiene el avance. |
| 2 | Completar el comando de versión | Corregir cada divergencia con una prueba mínima. Comprobar que el proveedor de producción tiene 20 exportaciones, carga como nativo e imprime exactamente `30.6.3` con salida 0. Conservar stderr. |
| 3 | Certificar Wine y Android | Validar la revisión, parche, manifiesto v3 y desensamblado del thunk. Repetir tres veces en hardware ARM64 con prefijos limpios. Inspeccionar mapas, descriptores y procesos antes y después. |
| 4 | Terminar la terminal | Reconciliar STATUS y ROADMAP con las pruebas. Ejecutar F3-WN-020 y comparar UTF-8 y ANSI byte a byte. Probar entrada interactiva, cambio de tamaño, cancelación y reinicio. |
| 5 | Validar ventanas y gráficos | Demostrar edición, guardado y reapertura en Notepad XP con vídeo. Registrar compatibilidad y evaluar DXVK y VKD3D por aplicación. Separar el objetivo opcional F3-WN-022 del cierre de terminal. |
| 6 | Preparar la distribución | Repetir pruebas de estabilidad, sanitizadores, fuzzing y comprobaciones formales. Publicar resultados medidos de rendimiento, validar beta, instalación y reversión, preparar licencias, documentación y entregables de investigación. |

## Disciplina de ejecución

- Usar `~/prisma` en Ubuntu-22.04, una tarea pesada por vez con
  `scripts/prisma-local-run.sh`. No esperar a tener 6 GiB libres. Si el
  equipo supera 85 % de memoria comprometida, conservar el trabajo y hacer
  análisis ligero mientras se recupera el margen.
- Preparar una vez el contenedor sin red. Reutilizar la copia verificada de
  Wine durante la sesión y crear un prefijo distinto por prueba. Cerrar el
  servidor y esperar su salida antes del siguiente intento.
- Si el programa cambia de función, medir el progreso antes de ampliar el
  plazo. Si se repite la posición y el contador de transiciones queda fijo,
  comprobar la instrucción, su traducción y el destino de salida. Evitar
  repeticiones idénticas sin una hipótesis nueva.
- Para cerrar cada corrección, probar el caso mínimo y el conjunto afectado,
  reconstruir la DLL sin marcadores temporales y ejecutar el workspace.
  La comprobación local en Linux con QEMU aporta diagnóstico. Los ciclos de
  aceptación se cuentan en Android físico.

## Evidencia del 19 de diciembre

Se sincronizaron 13 commits de WSL mediante avance directo de
`a4038191` a `c4f56ed1` en GitHub y Windows. Se preservaron el cambio
histórico de noviembre y la matriz local sin seguimiento. GitHub Actions
seguía desactivado y las validaciones se hicieron en el equipo.

Los registros están en `~/prisma-logs/F3-WN-019-20261219/`. Los scripts
indicados son auxiliares locales. El Wine 11.14 de diagnóstico conserva los
hashes comprobados en diciembre. La validación formal de la caché v3 sigue
pendiente.

- `542f4969` limita la lectura predeterminada de una instrucción a 15 bytes,
  indexa las entradas JIT por dirección conservando el dueño de los mapas y
  evita acumular registros de descarte obsoletos al reescribir código.
  Se probaron 1 000 reescrituras, el orden de expulsión y el reemplazo de
  código sin perder otras direcciones.
- `bash serial.sh` ejecutó 66 pruebas del proveedor y Clippy sin errores
  (`unit.log`, `lint.log`). La carga mínima compilada en WSL imprimió
  `control-ok` con salto de línea y devolvió 0 en 1 s bajo la DLL nativa
  (`control/prisma-evidence/`).
- En `diagnosis/prisma-evidence/`, el comando de versión venció a los
  135 s (124). El hilo principal volvió a la misma dirección desde
  1 000 012 hasta 4 194 304 pasos muestreados con 271 transiciones nativas.
  Al restar la base cargada de ntdll, la posición corresponde a
  `NtQueryInformationFile+0x15`. El desensamblado muestra `int 0x2e`.
- La ruta de Wine ahora usa el mismo servicio que `syscall` para esa
  instrucción. El resto de interrupciones conserva su comportamiento.
  `bash second.sh` pasó 67 pruebas y Clippy (`unit2.log`, `lint2.log`).
  Se superó el punto de repetición. El proceso terminó con código 187 y
  `translation-decode` a los 50 s. El verificador devolvió 5.
- En `bash third.sh`, una señal puntual confirmó la llamada a
  `NtQueryInformationFile` por `int 0x2e`. A los 48 s, la primera
  instrucción rechazada fue `SHLD rbx, rsi, 13` en `0x1405dc3e9`
  del ejecutable fijado. El proceso devolvió 187 y el verificador 5.
  El cambio de la ruta de Windows se registró en `149eb310`.
- El decodificador admite ahora `SHLD` y `SHRD` entre registros de
  32 y 64 bits con contador inmediato. Los operandos de memoria, de 16 bits
  y los contadores CL permanecen fuera de este cambio. La primera prueba
  (`shift.log`, 101) calculaba el valor esperado sin truncarlo a 32 bits.
  Tras corregir esa referencia, las dos pruebas específicas y Clippy
  devolvieron 0 (`shift2.log`, `shiftlint.log`). Se comprobaron 144
  combinaciones de operandos y banderas en el intérprete.
- Tras añadir los desplazamientos, `bash fourth.sh` encontró
  `execution-alloc` a los 51 s. `bash fifth.sh` reprodujo el fallo en 50 s
  y comprobó el motivo. Se alcanzó el tope del proveedor de 128 MiB con
  32 760 mapas ejecutables. Ambos procesos devolvieron 187 y el verificador
  devolvió 5. Evidencias en `diagnosis4/` y `diagnosis5/`.
- Se añadió reutilización de cuerpos de código idénticos entre direcciones.
  El índice selecciona un candidato y se comparan todos los bytes antes de
  aceptar una página ejecutable. Se conserva el límite de 128 MiB y se
  descartan referencias obsoletas al reemplazar el código. La prueba con
  1 000 direcciones verificó una sola página en caché, una colisión simulada
  y el reemplazo. Pasaron 68 pruebas del proveedor y Clippy con todos sus
  targets (`unit6.log` y `lint6.log`, código 0).
- Los cambios de desplazamiento y reutilización quedaron en `689f7628`
  y `b3ce9455`. El sexto ensayo superó el punto del agotamiento anterior.
  Apareció un rechazo de `VMOVDQU ymm4, [rsi]` en `runtime.memmove`
  a los 47 s (`diagnosis6/`, proceso 187, verificador 5).
- El invitado veía AVX y un estado XCR0 con registros YMM a pesar de que
  el contexto Wine ARM64EC solo preserva XMM. Se ajustó el anuncio de
  capacidades para ese destino y se mantuvo el perfil anterior de los
  demás destinos. Los tests del backend y el proveedor sumaron 220
  comprobaciones aprobadas. El lint de las dos bibliotecas terminó con
  código 0 (`unit7.log`, `lint7.log`).
- `ba6b3253` evitó la ruta YMM. El séptimo ensayo llegó a la inicialización
  de XML y después falló en `runtime.GOMAXPROCS` con una excepción de
  acceso (código 2 a los 89 s). En `0x14001a685` el decodificador de
  MOVSXD usaba base cero para el operando relativo a RIP. La dirección
  esperada es `0x140dff2f8`. Se corrigió la base para usar el final de la
  instrucción. Se probó también un desplazamiento negativo sin REX.W
  con el opcode fuera del inicio del búfer. Pasaron 296 pruebas del
  decodificador y Clippy (`unit8.log`, `lint8.log`).
- Con la corrección de MOVSXD en `20196094`, el octavo ensayo llegó a
  `regexp.MustCompile` en `semver/v3.init.0`. Falló al interpretar
  `\s` en `constraints.go:202` a los 120 s. El proceso devolvió 2
  y dejó stdout vacío. Inicio, cierre y espera devolvieron 0.
- `bash final.sh` reconstruyó el proveedor de producción con 20 exportaciones
  sin instrumentación temporal. El workspace Rust local pasó 1 423 pruebas,
  sin fallos ni omisiones, incluida la matriz local sin seguimiento.
  Compilación y pruebas devolvieron 0 (`production.log`, `workspace.log`).
  La DLL de producción también imprimió `control-ok` con la carga mínima
  (`controlrelease/prisma-evidence/`). El proceso y el verificador
  devolvieron 0 con el contenedor limitado a 512 MiB.
- En `release1/prisma-evidence/`, la DLL sin marcadores reprodujo el
  rechazo de `\s` en 233 s con salida 2, stdout vacío y cierre correcto.
  El contenedor no registró ningún proceso terminado por falta de memoria.
- En el ejecutable fijado, la comparación corta de Go resta las palabras,
  desplaza el resultado con `SHL RDI, CL` en `0x140005eec` y consume ZF
  con `SETE AL`. La prueba aislada reprodujo una divergencia concreta.
  Con CL igual a 240 y RDI igual a `0x12340000`, se obtenía RFLAGS
  `0x02` en vez de `0x46`. Se conserva el fallo en `shlred.log` (101).
  El decodificador ahora publica las banderas para `SHL r64, CL` entre
  registros. Respeta el contador efectivo cero y conserva las banderas
  indefinidas. Pasaron 140 combinaciones en una prueba del intérprete
  (`shlgreen.log`, 0), además de Clippy de ambas bibliotecas (`lint9.log`, 0).
- El cambio quedó en `032d47f6`. `bash ninth.sh` generó la DLL ARM64EC
  con 20 exportaciones y SHA-256
  `39f557c5798222a98e0fd0c876bb2e1e308867c9a996e7f1eadc96c085f66281`.
  Compilación y auditoría del proveedor devolvieron 0. El workspace local
  pasó 1 424 pruebas sin fallos ni omisiones (`workspace9.log`, 0).
  El conjunto incluye tres pruebas en `fused_flags.rs` que solo existen en
  este checkout. Se conservaron los avisos del enlazador y del orquestador.

## Reanudación del 20 de diciembre

El ensayo `release9` inició el día 19 con un prefijo nuevo, un límite
de 768 MiB y dos CPU virtuales. El reloj de pared cambió de día durante
la ejecución. Descartar esa duración para cualquier comparación.
ADB volvió a enumerar cero dispositivos el día 20. Siguen pendientes los
tres ciclos de aceptación en Android ARM64.

Con el proveedor de producción, Wine cargó la DLL nativa. En este intento
ya no se observó el rechazo de `\s`. El primer error comunicado fue
`translation-decode`. El invitado devolvió 187, stdout quedó vacío y el
verificador devolvió 5. El inicio, las comprobaciones de la DLL, el cierre
y la espera devolvieron 0. Evidencia en `release9/prisma-evidence/`.

Se sincronizaron las siete correcciones desde `c4f56ed1` hasta
`032d47f6` sin reescribir el historial. Se comprobó la igualdad de
las referencias de Windows, WSL y GitHub en `codex/real-execution`.

## Comprobación rápida del cambio de banderas

Desde el checkout nativo de Ubuntu-22.04, con el core ya compilado y la
caché local de Cargo disponible, ejecutar en orden los comandos siguientes.

```bash
cd ~/prisma
export PRISMA_CORE_LIB_DIR="$PWD/core/build"
export LD_LIBRARY_PATH="$PRISMA_CORE_LIB_DIR"
scripts/prisma-local-run.sh shl-check cargo +stable test --locked --offline \
  --manifest-path shell/Cargo.toml -p prisma-translator --lib shl_r64_cl
scripts/prisma-local-run.sh flags-lint cargo +stable clippy --locked --offline \
  --manifest-path shell/Cargo.toml -p prisma-decoder -p prisma-translator --lib -- -D warnings
scripts/prisma-local-run.sh workspace cargo +stable test --locked --offline \
  --manifest-path shell/Cargo.toml -j 1 --workspace --no-fail-fast -- --test-threads=1
```

Si el lanzador devuelve 75, revisar el bloqueo y la memoria comprometida
antes de reintentar. Mientras tanto, analizar el primer fallo guardado.
Para una reproducción pequeña se usaron 512 MiB en el contenedor de Wine.
El último ensayo del binario grande usó 768 MiB. Estos límites solo cubren
ese contenedor. El consumo de Windows, Docker y WSL se mide aparte.

## Escritura escalar en Go

La repetición con una única señal sobre el primer error del traductor
(`lookup/prisma-evidence/`) devolvió 187 en 146 s. La dirección
`0x140419045` corresponde a `github.com/shopspring/decimal.NewFromFloat+0x45`
del ejecutable fijado. Allí Go guarda XMM0 en la pila con
`MOVSD [rsp+8], xmm0` antes de llamar a una función. El decodificador
rechazaba la escritura de 8 bytes. La prueba del caso real registró
`UnsupportedOpcode(17)` en `scalarred.log` (101).

La ruta escalar ahora admite escrituras de memoria MOVSD y MOVSS a través
de la misma lógica de direccionamiento que las lecturas. Conserva el rechazo
de las formas entre registros que requieren preservar la parte alta de XMM.
La prueba verifica el desplazamiento de pila y una escritura de 4 bytes
relativa a RIP desde XMM9. También comprueba rechazos de prefijos, operandos
y datos truncados. Pasaron el caso dirigido y Clippy de las bibliotecas
(`scalargreen.log`, `lint10.log`, ambos 0).

El cambio quedó en `055e62b4`. El script local `bash tenth.sh` compiló la
DLL sin señales temporales, comprobó sus 20 exportaciones y ejecutó el
workspace de Rust. Pasaron 1 425 pruebas sin fallos ni omisiones
(`production10.log`, `workspace10.log`, ambos 0). La DLL comprobada tiene
SHA-256 `be2f1d12d5b6bd4a2fb30bb87cdf3b3a400aa7e0de4157e102e6fd9556fd4ad2`.
Para repetir solo la regresión, usar el siguiente comando en el entorno
descrito arriba.

```bash
scripts/prisma-local-run.sh scalar-check cargo +stable test --locked --offline \
  --manifest-path shell/Cargo.toml -p prisma-decoder --lib scalar_store
```

## Próxima ejecución

Con `055e62b4` y la DLL de producción se ejecutó la carga fijada de
Oh My Posh 30.6.3 en un prefijo nuevo. El límite de 360 segundos venció
(código 124). El reloj de pared saltó durante el ensayo. No se obtuvo
la versión ni se observó otro `translation-decode` antes del corte.
Wine informó dos llamadas a `NtQuerySystemInformationEx` como
implementación parcial. Es una pista, la causa sigue sin confirmar.
El inicio, la verificación del proveedor nativo, el cierre y la espera
devolvieron 0. El grupo de control registró cero eventos `oom` y
`oom_kill`. Se conservan `release10/prisma-evidence/` y
`release10/memory.events`. Se retiró el contenedor temporal y se comprobó
que el bloqueo de ejecución estaba libre.

1. Repetir en una sesión sin suspensión, con el mismo binario, 768 MiB
   y dos CPU virtuales. Tomar tiempos monotónicos y comparar dos muestras
   acotadas de la dirección de ejecución del hilo principal y del contador
   de transiciones nativas al cruzar la consulta de información del sistema.
2. Si avanza, calcular el plazo según el progreso. Si se detiene, aislar
   la rama que se repite y reproducirla en una prueba del motor. Si espera
   una respuesta de Wine, comprobar el estado devuelto y cómo lo consume Go.
   Antes de cambiar Wine, probar esa consulta en un programa x64 mínimo.
3. Retirar las señales temporales, comprobar las 20 exportaciones y repetir
   con el proveedor de producción. Exigir `30.6.3` y código 0. Conservar
   ambos canales y el primer fallo aunque un reintento pase.
4. Certificar el artefacto Wine con manifiesto v3, parche y desensamblado
   del thunk. En Android ARM64 real, repetir tres ciclos consecutivos
   con limpieza comprobada entre ellos. Solo entonces cerrar F3-WN-019.
