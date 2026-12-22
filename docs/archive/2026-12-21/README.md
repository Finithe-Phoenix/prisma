# Respaldo de trabajo sin integrar del 21 de diciembre de 2026

Esta rama conserva dos borradores de WSL en formato de diferencias de Git.
La base exacta es `b196bbaf30e352322b9f157e642dd16edeb4399f`.
La línea activa es `codex/real-execution`. No mezclar esta rama en ella.
El plan se encuentra en `docs/PLAN-PRISMA-PARROT-X86.md` en la línea activa.

- [parrot-lab.patch](parrot-lab.patch) contiene 17 archivos del laboratorio
  Android. Incluye gráficos, monitor, pruebas y el experimento descartado con
  QEMU y una salida a Firefox Android. No instalar este borrador.
- [fused-flags.patch](fused-flags.patch) conserva dos archivos preexistentes
  de otro trabajo, un diagnóstico del traductor y su nota de continuidad.
  Los fallos documentados quedan pendientes de reproducción y diagnóstico.

## Recuperación aislada

Desde un clon con acceso a la rama de respaldo, usar una carpeta nueva.
Este ejemplo reconstruye el estado previo a la documentación sin ejecutar código.

```bash
set -eu
git fetch origin codex/archive-prisma-20261221
archive=$(git rev-parse FETCH_HEAD)
base=b196bbaf30e352322b9f157e642dd16edeb4399f
git worktree add --detach ../prisma-recovery "$base"
cd ../prisma-recovery
for part in parrot-lab fused-flags
do
  git show "$archive:docs/archive/2026-12-21/$part.patch" | git apply --index -
done
test "$(git write-tree)" = 8ab40ffedb945881378ce8c0617c342b5a471108
git diff --cached --check
git diff --cached --stat
```

La igualdad del árbol verifica el contenido y los modos registrados de los
19 archivos sobre la base. Los dos parches también se pueden inspeccionar
por separado. El respaldo excluye imágenes, claves, paquetes, perfiles y logs.
