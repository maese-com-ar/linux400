# D05B — Inquiries: núcleo durable y decisión de autoridad pendiente

Estado: núcleo de decisiones implementado; endpoint autenticado, espera/respuesta del programa y aceptación A06/G05 pendientes. No reemplaza el alcance maestro F05 ni el servicio de mensajes completo.

## Decisión pendiente antes de exponer comandos

D03/F05 no fijan una autoridad separada para enviar un inquiry y responderlo. Usar CHANGE para ambas permitiría que el emisor responda mensajes ajenos. Se requiere elegir explícitamente uno de los contratos propuestos:

- Enviar con CHANGE de cola y responder con ALL: conserva el criterio de envío usado por DTAQ y reserva respuesta al operador con autoridad administrativa.
- Enviar con USE y responder con CHANGE: permite enviar a colas legibles y reserva la respuesta al operador autorizado a modificar.

No se eligió silenciosamente ninguno ni se cambiaron autoridades de QSYSOPR. La pregunta está presentada al usuario/padre. Lectura, filtros por emisor, revocación durante espera, cancelación/desconexión y límites de espera requieren contrato del endpoint y pruebas nativas antes de atribuir soporte a la aplicación. El deadline CALL de 30 s permanece vigente.

## Núcleo independiente implementado

`libl400::messaging::Store` acepta actores y queue IDs de un caller **confiable**; no autentica UID/perfil/grupos ni resuelve nombres de objetos. El servicio debe enlazar actor al peer/contexto vigente, resolver identidad persistente de *MSGQ y aplicar autoridades antes de acceder. No se expone un nuevo comando ni una ruta FFI/TUI de inquiry.

Cada inquiry obtiene número positivo monótono, queue ID, UID/perfil del emisor, job de origen histórico, idempotency key y texto UTF-8. El texto admite newline/tab y rechaza otros controles; límites 4096 bytes para inquiry y 2048 para respuesta. Identidades/keys son tokens ASCII imprimibles de 1–128 bytes, sin espacios. Se conservan 64 registros por cola y 4096 globales, snapshot máximo 16 MiB. Capacidad llena rechaza antes de modificar, sin evicción automática. Retención/purge/MSGF y tipos de mensaje restantes permanecen pendientes.

Un envío repetido con mismo queue ID, UID y key devuelve el registro original sólo si cuerpo/perfil coinciden. Se conserva el job original aun con otra sesión del mismo emisor. Misma key con contenido distinto falla; otro UID u otra identidad de cola tiene espacio separado. El servicio futuro debe revalidar autorización también ante retries: deduplicación no concede permisos.

Hay una única respuesta inmutable por inquiry. Mismo UID/perfil del operador, key y contenido permite retry idempotente, conservando el job de respuesta original. Cualquier otra respuesta falla sin sobrescribir la primera. Esta regla no determina quién es operador: esa autorización no está implementada en el núcleo. Serialización concurrente requiere un Mutex del servicio; la lease sólo excluye otros dueños de almacenamiento.

## Persistencia y recuperación

Directorio nuevo privado 0700, snapshot 0600, owner del servicio, archivo regular sin symlink/hardlinks, lectura acotada y lease exclusiva reutilizada del root lock. El JSON versionado niega campos desconocidos y valida orden/IDs, keys únicas, capacidad, actores y respuestas al abrir. Snapshot corrupto no se sustituye con vacío. Reemplazo usa el helper existente con fsync de archivo, rename y fsync del directorio; se sincroniza el parent al crear el directorio.

Una escritura incierta envenena el dueño y bloquea incluso lecturas/retries. Reapertura toma el snapshot validado y permite deduplicar el envío ya persistido. Se prueba fallo inyectado después de reemplazo real; no se certifica power-loss. Pendientes continúan pendientes y respuestas continúan respondidas tras reopen, sin reply automática, relanzamiento ni adopción de procesos. Job de origen es metadata histórica, no prueba de proceso vivo. No se promete ejecución de aplicación exactamente una vez ni respuesta entregada/consumida: el núcleo consulta sin consumir. ACK/resume del programa requieren el futuro protocolo.

## CL existente y evidencia

CL SNDPGMMSG conserva mensaje informativo simple/posicional y literal MSGTYPE(*INFO). Antes se ignoraban campos/tipos adicionales; ahora inquiry/escape, destino, tipos dinámicos y duplicados no soportados fijan CPF0006 sin imprimir el cuerpo como mensaje enviado. No se afirma routing MSGQ ni semántica escape por esta corrección. Nueve unit tests nuevos (siete núcleo, dos CL) y sonda nativa multiproceso verifican persistencia, lease, retries y respuesta inmutable; no son prueba de identidades autenticadas ni espera/reanudación de un programa.

Continuar después de resolver autoridad: manager compartido, comandos, revalidación de queue ID/autoridades, espera interrumpible sin retener locks de catálogo/store, timeout explícito sin pérdida, recuperación/idempotencia de transporte y programa CL/C real consultado/respondido desde QSYSOPR. Mantener deadline/contratos D07 y alcance completo de mensajes/MSGF, job logs, data areas, spool/writers y F06–F13.
