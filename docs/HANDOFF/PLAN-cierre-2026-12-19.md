# Prisma · Plan de cierre acelerado del 19 de diciembre de 2026

> **Histórico.** Para reanudar en `codex/real-execution`, leer la
> [guía actual](PRISMA-PARROT-X86-SM-X910.md) y el
> [plan de sistema x86-64](../PLAN-PRISMA-PARROT-X86.md).
> `F3-WN-019` se cerró en `f8261441`. Las prioridades de este informe
> corresponden a su fecha. Esperar la señal de Danny para `F3-SYS-000`.

**Corte del 20 de diciembre de 2026.** Oh My Posh 30.6.3 completó
[tres ciclos en Linux ARM64 con QEMU](#tres-ciclos-locales-verificados).
Pasaron 1 431 pruebas locales de Rust. Android físico sigue en 0 de 3.
F3-WN-019 permanece abierto. El [paquete con Wine v3](PRUEBA-wine-arm64.md)
pasó otra serie de tres ciclos locales. Ver el [plan del entorno Windows
en Android](PLAN-entorno-windows-android.md).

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

## Punto de partida del 20 de diciembre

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

## Ensayo con reloj monotónico

El 20 de diciembre se repitió el diagnóstico desde `c3625879`. Los archivos
están en `~/prisma-logs/F3-WN-019-20261220/` en Ubuntu-22.04. Se utilizó
la imagen ARM64 local sin red, con un límite de 768 MiB y dos CPU. Cada
ejecución usó un prefijo nuevo. No se modificó el ejecutable original.

- La revisión de Wine es `1012f3d99507b80d4869eabf0853567660a7ecbb`.
  El parche pasó `git apply --check`. Se verificaron los hashes de las
  DLL, el export de kernel32 y el desensamblado de `RtlUserThreadStart`
  según `docker/Dockerfile.wine-arm64`. Se encontraron el thunk esperado y
  la llamada a `RtlExitUserThread`. Evidencia en `start.disasm` y
  `wine-source.sha256`. El árbol instalado usado para diagnóstico carece
  de manifiesto v3. Queda pendiente la certificación del artefacto.
- El intento `diag1` devolvió 124 al llegar al límite de 450 s. Los tiempos
  de inicio y fin de `/proc/uptime` dieron 450,19 s. El inicio, la verificación
  de la DLL, el cierre y la espera devolvieron 0. El hilo de entrada 372
  registró 7 000 126 pasos y 3 988 transiciones antes de los dos mensajes
  de `NtQuerySystemInformationEx`. Después registró 7 500 135 pasos y
  4 432 transiciones. Llegó a 10 000 180 pasos y 6 229 transiciones en
  `runtime.resolveNameOff` tras pasar por `reflect.implements`.
  Las llamadas devolvieron el control al programa. No hay evidencia de
  bloqueo dentro de esas llamadas. No se observó la entrada en `main.main`
  antes del corte. Se guardaron ambos canales en `diag1/prisma-evidence/`.
- En `5835d0d0`, el lector de Wine reutiliza un búfer de 15 bytes en la
  pila. Se mantiene la lectura validada en cada paso y la comprobación de
  los bytes de código antes de reutilizar la traducción. Ante una lectura
  rechazada que cruce el final de página se intenta leer solo hasta ese
  límite. Se libera el búfer de la ruta dinámica antes de entrar en el JIT.
  Las 71 pruebas del proveedor y Clippy de todos sus destinos locales
  devolvieron 0 (`fetch-unit.log`, `fetch-lint.log`).
- En `233faf55`, `scripts/prisma-local-run.sh` escribe `timing` junto a
  `exit`. La marca `clock_jump=1` señala una diferencia mayor de dos
  segundos entre el reloj del sistema y el tiempo de actividad de Linux.
  Si aparece, descartar el tiempo de pared para comparaciones de velocidad.
  `bash scripts/test-prisma-local-run.sh` devolvió 0, incluida una simulación
  de salto de una hora (`runner.log`).

## Primera salida y correcciones de cierre

La DLL de `5835d0d0` imprimió por primera vez los siete bytes esperados de
`30.6.3` con salto de línea. En `normal1/prisma-evidence/`, tanto el programa
como el verificador interno devolvieron 0 en 352,58 s. Se descartó el
intento para la serie de aceptación. El lanzador externo se editó mientras
estaba en uso y terminó con código 2. Además, la DLL todavía escribía
diagnósticos de registros y direcciones de pila al salir. Se detuvo la
serie antigua durante `clean1` y se conservó el resultado interrumpido.
El cierre del servidor de esa prueba fue manual y el verificador devolvió 4.

- `48392a85` retira el volcado de registros y la inspección temporal del
  asignador de Go del proveedor de producción. Conserva los errores
  simbólicos y las pruebas históricas. Las 71 pruebas y Clippy del proveedor
  pasaron (`quiet-unit.log`, `quiet-lint.log`).
- `e65bb408` evita registrar una interrupción por señal como un éxito del
  lanzador. El caso de desconexión devuelve 129 en la prueba local.
- `de787df4` comprueba explícitamente los errores del proveedor, las trazas,
  la integridad de la DLL y la terminación del servidor. El script de la
  imagen de prueba crea prefijos privados y deja 900 s para el comando de
  versión en QEMU, dado que el primer éxito local superó los 350 s.
  `bash scripts/test-oh-my-posh-cycles.sh` pasó nueve casos con sustitutos
  locales, sin ejecutar GitHub Actions. La serie real de diagnóstico usa
  otro controlador local con un límite de 690 s por ejecución.
- El ensayo `final1` con la DLL sin trazas imprimió la versión correcta
  pero falló con `execution-alloc` después de 390,36 s. Se rechazó la
  ejecución (programa 187, verificador 5). El grupo de control no registró
  eventos OOM. Ese marcador agrupa varias causas y por sí solo no permite
  atribuir el fallo al límite de caché.
- `a4b68b36` permite retirar las páginas JIT más antiguas cuando no cabe
  otra traducción, sin elevar el límite de 128 MiB por caché. La retirada
  actualiza ambos índices y libera los mapas fuera del bloqueo. Se impide
  retirar código cuando hay otra ejecución activa en el mismo ejecutor.
  Una prueba de tres páginas cubre reemplazos de distintos tamaños,
  rechazo de entradas excesivas, concurrencia y consistencia de índices.
  Pasaron 72 pruebas del proveedor (`fifo-unit.log`). Clippy señaló
  comillas de código faltantes en un comentario (`fifo-lint.log`, 101).
  Tras corregirlo, Clippy y la compilación ARM64EC devolvieron 0
  (`fifo-lint2.log`, `fifo-dll.log`). Persisten avisos del enlazador MSVC
  sobre inicializadores de la sección `.CRT`.

## Tres ciclos locales verificados

El 20 de diciembre se completó la segunda etapa del plan en Linux ARM64
bajo QEMU con Wine 11.14. Se usó el ejecutable oficial de Windows x64.
La prueba de Android requiere hardware y un artefacto certificado por
separado. La vista de terminal de `DemoHub.kt` sigue siendo una simulación.

### Por qué fallaba la repetición

- `fifo1` pasó en 373,43 s. `fifo2` imprimió la versión pero terminó con
  187 después de 375,07 s. El controlador rechazó ese ciclo con código 5.
- `retry1` distinguió un conflicto de uso mediante `execution-alloc-busy`
  a los 177,06 s. `owner1` probó restringir el ejecutor a un solo hilo.
  Falló a los 9,31 s. Se descartó esa restricción. En `initialize_thread`
  los hilos de Wine reciben una referencia al mismo ejecutor del proceso.
  El contador global impedía retirar páginas inactivas mientras otro
  hilo ejecutaba código en una página distinta.
- `ab4ec169` protege cada dirección ejecutable con una referencia por
  invocación. La búsqueda y la protección ocurren bajo el mismo bloqueo.
  Al expulsar una página se omiten las que siguen en uso, incluso cuando
  varios RIP comparten el mismo código. El presupuesto de mapas ejecutables
  baja de 128 a 96 MiB **compartidos por proceso**. La contabilidad excluye
  otros datos de Wine y las cachés de IR. Si la reserva falla, se intenta
  liberar hasta 16 mapas inactivos y reintentar una vez. No se reintenta
  una solicitud inválida. Las pruebas cubren alias entre hilos, reemplazo,
  falta de páginas disponibles y error persistente del sistema.
- `ba3efad3` exige que el registro de Wine identifique la DLL nativa en
  cada arranque y rechaza errores fatales de Go. El controlador de la imagen
  pasó 14 casos simulados. Los tres ensayos reales usaron el controlador
  local que registra cada operación del ciclo por separado.

### Resultados de la misma DLL

Cada ciclo creó un prefijo nuevo. La carga nativa, la identidad de la DLL
antes y después de ejecutar, la integridad del proveedor original de Wine y
la salida exacta de siete bytes se verificaron en los tres. Los tiempos son
del comando de versión según `/proc/uptime`, sin la preparación ni el cierre.

| Registro | Tiempo | stdout | stderr en bytes | Salida | Cierre y espera |
|---|---:|---|---:|---:|---|
| `pin21` | 361,49 s | `30.6.3\n` | 2 312 | 0 | 0 y 0 |
| `pin22` | 383,55 s | `30.6.3\n` | 2 306 | 0 | 0 y 0 |
| `pin23` | 373,94 s | `30.6.3\n` | 2 312 | 0 | 0 y 0 |

Wine registró mensajes del cargador, avisos y funciones incompletas en
`stderr`. No aparecieron errores ni trazas privadas de Prisma, errores
fatales de Go o líneas `:err:`. Tras cada ciclo se comprobó la ausencia de
procesos activos `guest.exe` y `wineserver`. El contenedor de dos CPU llegó
al límite de 768 MiB y el kernel recuperó memoria. Los contadores `oom` y
`oom_kill` permanecieron a cero. Se retiró el contenedor al terminar.

- SHA-256 del ejecutable `770c11d133ce635f2412aeb0c1cdd6dd679021eda68beb51213848d8a5c863f6`.
- SHA-256 de `xtajit64.dll` con 20 exportaciones `138a77938597b43e1c305de598a2b3ccbfe735c5c492bdd02b6a83d1c1b94e86`.
  Solo cambió un comentario del presupuesto después de compilar la DLL.
- SHA-256 de las tres salidas `6c51549f0c83fd1870a23dfd7f55ab284b1ac5c49abb4cd0968ae1193f0f0b62`.

### Cómo verificar esta sesión

Desde `~/prisma` en Ubuntu-22.04, con el entorno local de compilación,
estos controles devolvieron 0. Los auxiliares y binarios locales
permanecen en el equipo. Para repetir los ciclos hay que preparar otro
contenedor aislado y elegir directorios de salida nuevos. Se conservan
`pin23.sh`, `run.sh`, `pin2{1,2,3}/cycle.sh` y los archivos `*.command`
con los argumentos exactos. El entorno usa `GOMAXPROCS=1`,
`GODEBUG=asyncpreemptoff=1` y `WINEDLLOVERRIDES=xtajit64=n`.

```bash
logs="$HOME/prisma-logs/F3-WN-019-20261220"
(cd "$logs" && sha256sum -c --strict --quiet results.sha256)
bash scripts/test-prisma-local-run.sh
bash scripts/test-oh-my-posh-cycles.sh
python3 third_party/wine-prisma/test_patch.py
export PRISMA_CORE_LIB_DIR="$PWD/core/build"
export LD_LIBRARY_PATH="$PRISMA_CORE_LIB_DIR"
tag="repeat-$(date +%s)-$$"
bash "$logs/gate.sh" "$tag-provider"
bash "$logs/workspace.sh" "$tag-workspace"
```

Los dos últimos comandos usaron originalmente las etiquetas `shared` y `workspace`. El control del proveedor pasó
74 pruebas y Clippy con `-D warnings`. La suite de Rust con `--locked`,
`--offline`, `-j 1` y `--test-threads=1` pasó 1 431 pruebas, sin fallos
ni omisiones. Incluye tres pruebas de `fused_flags.rs` que ya estaban en
la copia local y siguen sin seguimiento. El compilador informó avisos de
nombres en el orquestador y el enlace ARM64EC mantuvo `LNK4210`.
Se comprobaron los 76 registros de `results.sha256`.

### Siguiente paso de F3-WN-019

1. Completado en el segundo corte. La exportación de Wine desde BuildKit
   y la auditoría de manifiesto v3, parche, exportaciones y desensamblado
   pasaron. Los [resultados del paquete](PRUEBA-wine-arm64.md#resultados-de-la-segunda-serie-local)
   se mantienen separados de la primera instalación de diagnóstico.
2. Conectar Android ARM64 físico. `adb -P 5059 devices -l` devolvió 0 y
   una lista vacía. El servidor de prueba se cerró. Validar la ruta real
   de ejecución y captura de ambos canales con el proveedor de Prisma.
3. Repetir tres veces con prefijos independientes y comprobar descriptores,
   mapas, cachés y procesos antes y después. Incluir recuperación tras
   una excepción que abandone la pila del JIT, ya que los ciclos normales
   solo ejercitan el cierre normal. Mantener F3-WN-020 en espera.
