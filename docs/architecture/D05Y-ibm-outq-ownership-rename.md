# D05Y — Propiedad y renombre de OUTQ según el criterio IBM

Decisión de Andrés, 2026-10-11 21:06:20 UTC: «Siempre decidimos como lo hizo
ibm con os/400» (Sentinel_30417c1c1744819187b68b0ebcfe305f). Resuelve la
consulta de producto de D05W y la revisión F05, conservando UTF-8, experiencia
5250 sin shell ordinario y ausencia de compatibilidad binaria obligatoria.
No acepta G05 ni reduce F00–F13.

## Referencia oficial y límites de evidencia

[CHGOBJOWN IBM i 7.5](https://www.ibm.com/docs/en/i/7.5.0?topic=c-change-object-owner),
verificado y transmitido por el padre, establece transferencia directa sin
aceptación del destinatario: *OBJEXIST sobre objeto, *ADD sobre perfil nuevo y
*DLT sobre perfil anterior. *REVOKE es el default; *SAME conserva autoridad del
dueño anterior como privada. Otros usuarios mantienen sus permisos. El
[comando 7.6](https://www.ibm.com/docs/en/i/7.6.0?topic=c-change-object-owner)
corrobora *SAME en el extracto oficial indexado consultado.

[Renaming objects](https://www.ibm.com/docs/en/i/7.6.0?topic=libraries-renaming-objects)
requiere OUTQ vacía y objeto sin uso, autoridad de gestión sobre objeto y
actualización/ejecución sobre biblioteca. El comando correcto es
[RNMOBJ](https://www.ibm.com/docs/en/i/7.6.0?topic=cbr-rename-object-1), no REN.
Estas páginas modernas fundamentan el subset; no prueban compatibilidad histórica
completa. Acceso directo a IBM Docs y al PDF oficial V6R1 SS1-13.pdf devolvió
403 (PDF también timeout previo); no se reintentó ni se eludió. Las búsquedas
posteriores devolvieron resultados ajenos: no se usan como evidencia. Pendiente
verificación integral de las restricciones y locks del OS/400 histórico.

## Transferencia directa acotada

CHGOBJOWN OBJ(LIB/OUTQ) OBJTYPE(*OUTQ) NEWOWN(perfil)
CUROWNAUT(*REVOKE|*SAME) opera exclusivamente en fixture sintético privado.
OBJID opcional fija la identidad revisada. No admite tipos restantes, rutas,
usuario sustituto ni aceptación/confirmación adicional. Exige peer/NSS/contexto
y binding actuales, biblioteca *USE, catálogo exclusivo, guard kernel,
canal vivo, ausencia de cancelación y journal pendiente. Ambos perfiles QSYS
han de ser *USRPRF regulares sin alias, asociados al UID/name NSS actual;
el owner UID del objeto debe coincidir. No hay excepción de UID0.

Las autoridades legacy conservadoras exigen OUTQ *ALL para *OBJEXIST y
perfil *CHANGE o *ALL para *ADD/*DLT. Los bits puros distinguen esas operaciones,
pero este bloque no activa ACL granular para OUTQ/USRPRF: esa ampliación sigue
pendiente. Se comprueba que regenerar las proyecciones originales produce los
mismos bytes antes de cambiar el owner: rebinding NSS o representación no
canónica falla sin reotorgar autoridades a terceros. Grupos y *PUBLIC se
conservan. *SAME deja *ALL privado al owner anterior, incluso si su entrada
privada anterior era más restrictiva; *REVOKE la quita sin insertar *EXCLUDE.
NEWOWN igual al owner actual conserva permisos.

Owner/owner UID y proyecciones ACL se publican con un único intent recuperable
de atributos. El journal existente bloquea admisión durante un cambio parcial
y completa roll-forward al reinicio; no promete xattrs físicamente atómicos.
No hace chown/chmod, cuentas Unix, privilegios host ni cambios de identidad del
writer. El actor de writer es el creador/job original; transferir OUTQ no
transfiere procesos. Una revocación impide a ese actor activar su writer; el
nuevo owner no puede impersonarlo. JOBCTL/SPLCTL y administración completa de
writers siguen pendientes, no se certifica paridad completa con IBM.

## Renombre de cola registrada vacía

RNMOBJ OBJ(LIB/OUTQ) OBJTYPE(*OUTQ) NEWOBJ(nombre) admite OBJID opcional.
L400RNMOUTQ conserva su interfaz revisada OBJID/CONFIRM obligatorios. El RNMOBJ
genérico de otros tipos sigue por su ruta previa. Sólo misma biblioteca,
nombre diferente, destino inexistente (también rechaza symlink dangling).
Biblioteca legacy *CHANGE y OUTQ *ALL son agregados conservadores de las
precondiciones oficiales. Metadata45 describe ambas interfaces y CHGOBJOWN.

Una cola está vacía cuando no tiene archivo salvo tombstones Cancelled sin
contenido. Ready/Held/Writing/Interrupted y Delivered con contenido retenido
impiden renombre. Writer debe estar Stopped sin claim y sin worker o join
pendiente. Hold de cola, writer configurado detenido e historial Cancelled
pueden permanecer. DLTOUTQ continúa rechazando cualquier registro durable.

La exclusión de catálogo y mutex de spool cubren validación y publicación.
Intent conjunta contiene identidad de inode/dispositivo del objeto y directorio
spool, UUID, bindings anterior/nuevo y SHA256 de ambos snapshots; no copia
payload. Move y timestamp preceden cambio del binding en Store. Antes/después
del replacement y de cada checkpoint, recuperación es idempotente. Snapshot
ajeno/interferencia, inode sustituido, destino ajeno, corrupción o lease ocupado
conservan pending y bloquean servicio; no purgan ni adoptan historial.

La apertura especial de recuperación exige snapshot existente y adquiere la
lease normal, pero no convierte Running de otras colas a Interrupted antes de
validar hashes. Esa reconciliación corresponde a la apertura runtime posterior.
Sólo cambia Queue.identity.name: UUID, held, contadores, archivos, actores,
claims y receipts se preservan. Store incierto sigue cerrado sin reopen.
Journal conserva versión1 con variante nueva: binarios anteriores no conocen
la variante y fallan cerrados; recuperación exige este binario o posterior.
Rollback con intent pendiente no se promete. Locks completos de OS/400,
cross-library, destinos reales y recuperación power-loss quedan abiertos.

## Evidencia

Pruebas junto al código: permisos negativos independientes de cada objeto/perfil,
UID stale, parámetros/rutas/locks, *REVOKE/*SAME/no-op, actor inmutable y denegación
a ambos actores de una impersonación; rename con held/writer detenido/historial
cancelado, no vacía, writer activo, lease exclusiva, hashes conflictivos,
reapertura y Running ajeno; recuperación antes/después de las tres acciones y
rechazo de interferencia con pending conservado. Sonda nativa con peers reales
1001/65534 en contenedor cached offline cubre comandos, transferencia sin
aceptación, revocación/reinicio y registro de writer preservado. Resultados y
reproducción: output/validation/cloud-f05-ibm-outq-20261011 y resume.md.

Prioridades configurables de spool no se implementan: claim continúa siguiendo
el número creciente de admisión, con hold/Interrupted como barreras. La consulta
informativa sobre OUTQ no autorizó un bloque de prioridades.
