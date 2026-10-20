# Organización de ramas Linux/400

Regla vigente: `develop`, `testing` y `main` son permanentes. Como máximo existe
una rama remota adicional, asociada al único PR activo. No crear ramas remotas
paralelas para WIP, respaldo o recuperación. Los bundles y referencias locales
de archivo se conservan sin ocupar ese lugar remoto.

## Publicación autorizada20/10/2026

Andrés pidió publicar al cerrar tareas probadas y comprobar sincronización Cloud/
Andrex. Esta instrucción reemplaza la pausa previa de fetch/push de este encargo,
con autenticación existente y sin ampliar acceso. La integración de Linux/400
es **develop**; PR17 sigue único/draft y usa su WIP existente. El coordinador
realiza el pull de Andrex al recibir SHA remoto verificado. No se autoriza merge,
promoción de ramas permanentes, force push, tag, release ni deployment.

API y fetch20/10 revalidaron los SHA permanentes de la tabla histórica. PR17
seguía en6611f90374488a14b4a68c64152713241dc65040/base main; tras revisar
el diff se cambió únicamente base a develop, conservando draft/head/historia.
Develop ya es ancestro del PR y del lote D07R probado: no hizo falta merge ni
se descartaron cambios. El diff contra develop incluye41 commits de main ya
heredados por la WIP, además del trabajo propio; no significa promoción nueva.

Revisión de todos los workflows en PR/candidato: PR CI sólo admite bases testing/
main; packaging sólo push testing/main; develop-ci sólo push develop; Oracle
es manual workflow_dispatch con SHA/confirmación, opencode sólo comentarios.
Por eso la publicación en WIP con base develop no activa esos jobs. No se
modificaron filtros/runners para evitar presupuesto ni se añade skip-CI. La única
ejecución CI admitida en este encargo sigue siendo Oracle aprobado, con cuotas/
admisión verificadas antes de dispatch; no se lanzó ni se declaró aprobada.

API GitHub tenía14849/15000 requests disponibles en la primera lectura. Billing
y administración de runners devolvieron403 de la integración: minutos/cuota
global y disponibilidad Oracle siguen UNKNOWN. Repo mostró0 bytes de artifacts/
cache, que no demuestra saldo global disponible. Docker Hub/OCI no tienen cuota
de la identidad CI verificable aquí; publicación de código y aceptación CI son
operaciones separadas. No hay pulls de imágenes, subida de assets ni nuevos
permisos/credenciales. La revisión local de los58 commits nuevos al PR no halló
secretos conocidos ni rutas privadas de outputs; fixtures versionados son
sintéticos de compatibilidad. Publicación/pull se verifican por SHA remoto y
comparación del upstream, sin incluir evidencia privada en Git.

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
