# D05W — Rename conservador de OUTQ sin registro durable

Checkpoint histórico. El criterio IBM aprobado el 2026-10-11 y [D05Y](D05Y-ibm-outq-ownership-rename.md) amplían renombre a colas registradas vacías y resuelven transferencia de propiedad de OUTQ; el actor del writer permanece inmutable. Las restricciones anteriores se conservan como evidencia de D05W.

Continuación independiente R11/D05P. L400RNMOUTQ OUTQ(LIB/NOMBRE)
NEWNAME(nombre) OBJID(id-revisado) CONFIRM(*YES) renombra dentro de la misma
biblioteca. Usa las barreras y autoridades ya exigidas por lifecycle D05C:
marker sintético privado, peer/NSS/contexto/binding actuales, OUTQ *ALL y
biblioteca *CHANGE, guard kernel, cancelación y ausencia de journal pendiente.
No introduce permiso de transferencia de writer ni excepción para root.

La exclusión de catálogo y el mutex de spool protegen revisión y movimiento.
Sólo admite OUTQ sin registro durable en Store: rechaza cola held, archivo
incluso terminal/cancelado, writer incluso detenido y toda referencia validada.
No purga historial ni desprende registro para poder renombrar. Store poisoned
no se reabre automáticamente. Generic RNMOBJ/DLTOBJ siguen rechazando OUTQ.

NEWNAME es nombre no calificado; no cambia biblioteca. Destino existente,
incluido symlink dangling, o el propio nombre se rechaza sin overwrite.
OBJID se cruza con el objeto actual antes de mover. Reutiliza Move/Attributes
del journal: preserva ID, owner/grants, inode y contenido, actualizando sólo el
atributo de modificación previsto por rename. Recuperación antes/después de
Move conserva objeto y no adopta destino ajeno. Una repetición del nombre
anterior no recrea ni adopta objeto; exige revisar el namespace actual.

Metadata44 añade prompting/ayuda y autoridad precisa. La sonda nativa usa peers
reales en contenedor offline descartable, paths/datos sintéticos y sin destinos
reales. No certifica kernel/full, power-loss, restauración portable ni G05/A07.

## Fronteras pendientes

Rename con referencias registradas necesita transacción y recuperación conjunta
de namespace y Store, preservando UUID/receipts/actores/referencias; sigue abierto.
No se reduce lifecycle completo al subset sin registro. Cross-library, retención,
purge, drivers reales y QA operacional siguen abiertos.

D05C exige "UID/perfil del dueño inmutable de writer y *ALL actual de OUTQ" y
mantiene transferencia pendiente. El producto debe definir si exige propuesta
del dueño y aceptación del destinatario autenticado, ambos con *ALL vigente, o
si permite transferencia administrativa sin consentimiento. Consulta enviada;
no se implementa permiso de acceso nuevo ni se presume respuesta. *ESCAPE*
continúa pendiente en el chat principal. Alcance F00–F13 íntegro.
