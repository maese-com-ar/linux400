# D05J — Criterio ACK aprobado; eliminación administrativa separada

Complementa D05B/D05H/D05I y el plan maestro. La decisión funcional
quedó resuelta por Andrés el2026-10-10T15:14:16.343068+00:00 («Ok» a la
propuesta de conservar historial y separar eliminación administrativa).
[D05K](D05K-attended-messages.md) implementa confirmación conservadora; no purga
datos reales, no borra automáticamente ni inventa un plazo de retención.

## Contrato técnico propuesto

- Lectura y espera siguen sin consumir. Confirmación es una decisión durable
  sobre queue ID y número, nunca sobre posición de pantalla o nombre reutilizado.
- INFO/DIAG pueden confirmarse; INQ sólo después de respuesta durable. No
  confirmar pendientes ni fabricar ANSWERED. Una respuesta existente y los
  reintentos del remitente conservan sus valores e identidad originales.
- ACK exige autoridad existente USE+DELETE (RemoveMessage). Consulta exige
  lectura por separado; no se otorga poder de borrar por tener envío/respuesta.
  Revalidar NSS, identidad de cola y grants incluso en retry, bajo el mismo lock.
- Guardar actor, clave de operación y estado por escritura atómica con los
  límites existentes y bloqueo ante persistencia incierta. Misma operación
  devuelve confirmación previa; conflicto o cola reemplazada falla sin efecto.
- Vista normal separa mensajes por atender de historial confirmado; acción
  «Confirmar recibido» y texto de resultado coherente, sin paths ni formatos
  internos. Historial/diagnóstico técnico sólo con autoridad de consulta vigente.
- Añadir ACK no libera capacidad: los 64/cola, 4096 globales y 16MiB continúan
  incluyendo el historial. Mostrar saturación real, no prometer cola ilimitada.

## Retención y eliminación

Primera etapa recomendada: ninguna purga automática ni duración inventada.
ACK conserva contenido/respuesta/procedencia. La futura acción administrativa
de eliminar debe ser explícita, sólo sobre terminales elegibles y sin esperas
vivas; no borra inquiries pendientes ni reasigna números.

Antes de liberar payload se necesita tombstone durable, acotado y coherente
con el horizonte de deduplicación: identidad de cola/mensaje/remitente, clave,
huellas de contenido/origen/argumentos y resultado de la operación. No guardar
credenciales ni copiar respuestas sensibles en un tombstone público. Reintentos
reautorizan igual que antes; mensaje retirado nunca se vuelve a enviar porque
el registro de payload desapareció. No prometer exactly-once ni recuperabilidad
de una respuesta cuyo contenido fue eliminado deliberadamente.

No elegir una caducidad silenciosa de claves ni deducir edad de mtime/número/job
UUID. Si se añade retención por edad posteriormente, persistir tiempos de
creación/confirmación y definir tratamiento conservador de reloj retrocedido.
Reboot/recovery no hace elegibles mensajes por sí mismo. Tombstones necesitan
límite propio: al saturar se rechaza purga sin perder dedup; no evicción oculta.
El horizonte de olvido de claves debe quedar explícito antes de un mecanismo
que lo altere. Esta etapa no se anuncia como gestión operacional completa.

## Orden verificable posterior a la decisión

1. ACK durable no destructivo y autoridades/retries/migración; tests antes de
   admitir para pendientes, queue ID cambiado, revocación y escritura incierta.
2. Comando/vista del operador, help y capturas 80/132; confirmar no reenvía,
   consulta no consume y refresh revocado limpia información anterior.
3. Eliminación administrativa con tombstones/referencias/horizonte explícitos;
   demostrar cola llena, fallo/restart y ausencia de reenvío o ANSWERED falso.

La base vigente ya cuenta con tests de capacidad mixta, recuperación, reply y
retry al límite y snapshots intactos tras rechazo. Son base de regresión,
no aceptación de ACK/retención ni cierre de F05/G05. Versiones/campos internos,
escape y opciones de pantalla se resuelven técnicamente; no se pide al usuario
elegir representación JSON ni detalles de locking.

Continuación técnica D05L: retirada manual sólo atendida y *ALL actual;
4096 decisiones retiradas como límite separado, sin expiración/evicción de
claves. Payload retirado conserva huellas/auditoría y nunca se readmite por
retry. Referencias vivas impiden retirar durante entrega; historial posterior
de waits y retención operacional completa siguen pendientes. Evidencia
vigente en resume; no se aplica a datos reales ni acepta G05.

D05M completa la presentación de waits retirados con HISTORY_REMOVED/NO,
identidad histórica verificada y autoridad actual. El intento conserva su
resultado, sin texto ni reanudación. Retención operacional completa sigue
pendiente; no se acepta G05 por esta continuidad.
