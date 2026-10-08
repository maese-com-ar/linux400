# Organización de ramas Linux/400

Regla vigente: `develop`, `testing` y `main` son permanentes. Como máximo existe
una rama remota adicional, asociada al único PR activo. No crear ramas remotas
paralelas para WIP, respaldo o recuperación. Los bundles y referencias locales
de archivo se conservan sin ocupar ese lugar remoto.

## Mapa verificado en cloud, 2026-10-08

| Rama remota | SHA observado | Situación |
| --- | --- | --- |
| develop | 9d4bc15345dc9cb973305532b9b30f129db8af7a | Permanente, sin mover |
| testing | ac330e029b297bd69efc23c33f6cfe6bd9bd7a2f | Permanente, sin mover |
| main | 07226f9723f18c8327e992be8f1ae3f6d02a1912 | Permanente, PR 16 integrado |
| wip/cloud-f05-writers-2026-10-08 | HEAD de PR 17 | Única adicional; OPEN/draft, base main |

`develop` y `testing` son antecesores de `main`, sin commits exclusivos; no se
sincronizaron ni promovieron. PR 17 sigue en su base existente. Una promoción,
retarget o merge requiere una decisión explícita: esta regla no la presupone.

Se retiró únicamente `wip/local-recovery-2026-10-08`, cuyo último SHA
`8d6f19aba5d9be19f94f6e07edd276c061a7e49f` está íntegramente en `main`, con
cero commits exclusivos y PR 16 ya MERGED. Antes de retirar la referencia se
verificó un bundle completo, clone independiente, fsck y presencia de todos los
SHA remotos. No hubo force push, eliminación de commits ni cambio de permisos.

## Recuperación y precauciones verificables

Respaldo previo: `/workspace/linux400-cloud-branch-structure-before-20261008.bundle`.
El mapa y evidencia están en `output/validation/cloud-branch-structure-20261008/`.
El bundle conserva también los heads locales existentes, incluido `work`.

```bash
git bundle verify /workspace/linux400-cloud-branch-structure-before-20261008.bundle
git clone --mirror /workspace/linux400-cloud-branch-structure-before-20261008.bundle /workspace/linux400-recovery-inspect.git
git -C /workspace/linux400-recovery-inspect.git fsck --full
git -C /workspace/linux400-recovery-inspect.git show 8d6f19aba5d9be19f94f6e07edd276c061a7e49f
```

Usar un destino nuevo para recuperación. Inspeccionar localmente sin recrear otra
rama remota. Si hiciera falta restaurar una referencia remota, revisar autorización,
concurrencia y límite de ramas antes de un push ordinario; nunca force/bypass.

Workflows revisados en los SHA reales: main y PR 17 sólo construyen/publican
artefactos CI; el paso histórico de release fue retirado antes del merge de PR 16.
Los snapshots antiguos develop/testing aún contienen ese paso condicionado a main.
No se ejecutaron promociones ni workflow_dispatch de protección. Antes de cualquier
promoción futura revisar el workflow resultante; no inferir permiso para release,
tag, deploy o cambios persistentes de seguridad.
