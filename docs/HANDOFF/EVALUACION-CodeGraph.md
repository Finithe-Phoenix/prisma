# CodeGraph en Prisma

Evaluación de solo lectura del 21 de diciembre de 2026. Sin instalación,
indexación ni cambios en MCP. Referencia del inventario inicial `a466564d`.

## Decisión

Probar la CLI en el árbol nativo de WSL cuando se mida su coste. No hacer
obligatoria la herramienta ni incorporarla a los APK. La pregunta a responder
es si localiza más rápido el código afectado por cambios entre Kotlin, Rust
y C++ sin omitir enlaces de JNI o FFI.

El inventario previo al prototipo Linux tenía 693 entradas versionadas.
De ellas, 378 archivos de Rust, C/C++, Kotlin y Python sumaban 5,41 MiB.
El [proyecto](https://github.com/colbymchenry/codegraph) cubre esos lenguajes.
Usar búsqueda textual para Lean y scripts, y contrastar las fronteras JNI.
Excluir `third_party/wine/` explícitamente. El árbol anidado contenía
12.432 archivos. Conservar `third_party/wine-prisma/` y excluir resultados
de Gradle, Cargo, CMake, APKs, archivos de usuario, claves y registros.

## Prueba propuesta

1. Utilizar la [CLI de Linux x64](https://github.com/colbymchenry/codegraph/releases/tag/v1.6.7)
   en una copia desechable de `~/prisma` en Ubuntu 22.04. Verificar su
   integridad y confirmar opciones de la versión antes de ejecutar.
2. Desactivar [telemetría](https://github.com/colbymchenry/codegraph/blob/v1.6.7/TELEMETRY.md)
   con `DO_NOT_TRACK=1` y el [observador](https://github.com/colbymchenry/codegraph/blob/v1.6.7/src/sync/watch-policy.ts)
   con `CODEGRAPH_NO_WATCH=1`. Revisar exclusiones antes de
   `codegraph init --local-only`. No compartir una base SQLite entre WSL y
   Windows. Evitar el instalador que modifica instrucciones de agentes.
3. Comparar con `rg` y el analizador de Rust en tres cambios conocidos.
   Seguir una llamada de OrchestratorJni a prisma-android, una modificación
   del perfil de Wine hasta sus pruebas y una ruta del traductor hasta el
   emisor. Verificar resultados contra los símbolos reales.
4. Medir tiempo de indexación inicial, actualización tras cambiar un archivo,
   memoria máxima, tamaño de la base, duración de búsquedas y falsos negativos.
   Conservar la CLI solo si reduce trabajo sin afectar las compilaciones.

El tamaño de descarga de una CLI no predice el coste del índice. Quedan
pendientes todas las mediciones de uso real en Prisma.
