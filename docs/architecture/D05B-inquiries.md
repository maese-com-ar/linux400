# D05B — Inquiries: núcleo durable e integración granular pendiente

Estado: núcleo de decisiones implementado; endpoint autenticado, espera/respuesta del programa y aceptación A06/G05 pendientes. No reemplaza el alcance maestro F05 ni el servicio de mensajes completo.

## Decisión pendiente antes de exponer comandos

La pregunta anterior reducida a CHANGE/ALL versus USE/CHANGE no representa adecuadamente IBM i. La revisión primaria cambia la recomendación: separar agregar mensajes de leerlos/responderlos mediante autoridades granulares, preservando los contratos vigentes de Linux/400 y sin modificar QSYSOPR hasta aprobar el diseño.

IBM documenta envío agregado a QSYSOPR mediante *OBJOPR + *ADD; respuesta mediante *USE + *ADD; eliminación mediante *USE + *DLT. Su guía de seguridad propone público con *OBJOPR + *ADD y *CHANGE para operadores. Fuente primaria: [IBM Support, Restricting Users to the QSYSOPR Message Queue](https://www.ibm.com/support/pages/restricting-users-qsysopr-message-queue), modificada 2019-12-18. La página accesible se verificó; tres páginas IBM Docs devolvieron 403, sin cambios de credenciales ni intentos de eludirlo. La documentación define autoridad, no acredita comportamiento Linux/400.

Linux/400 usa una jerarquía EXCLUDE/USE/CHANGE/ALL: USE habilita lectura/ejecución, CHANGE modifica datos y ALL administra. D03 fija esos contratos para PF/LF; auth.rs y la proyección/kernel policy conservan cuatro niveles. No hay representación de agregar sin leer. DTAQ clasifica envío/recepción como Change; trasladar esa decisión a MSGQ no reproduce por sí solo la semántica IBM.

| Propuesta previa | Consecuencia en Linux/400 | Desviación frente a IBM |
| --- | --- | --- |
| Enviar CHANGE / responder ALL | Emisor obtiene lectura/modificación; operador necesita administración. | No permite emisor append-only y exige demasiado para responder. |
| Enviar USE / responder CHANGE | Lector puede enviar; operador puede responder sin ALL. | Usa permiso de lectura para conceder envío y no representa público append-only. |

**Recomendación de diseño pendiente de aprobación:** extender la representación de autoridades para distinguir object operation, add, read y delete, con reglas específicas por operación MSGQ. Mantener las autoridades agregadas existentes y sus contratos para otros tipos; diseñar migración/versiones de manifests, grupos, precedencia, proyección y eBPF antes de atribuir compatibilidad. Un permiso append-only no puede proyectarse silenciosamente como USE o CHANGE: concedería lectura o modificación adicionales. La calificación del acceso Linux directo/full queda abierta.

Decisión concreta para el usuario/padre: aprobar esta extensión granular orientada a AS/400, o aceptar expresamente una aproximación temporal incompatible. Se recomienda la extensión; no escoger un par de etiquetas gruesas como si fuese equivalencia IBM. La pregunta anterior queda superada por esta revisión, no contestada por defecto. No se eligió política, implementó endpoint ni cambió autoridad pública/operadores de QSYSOPR.

Lectura, filtros por emisor, revocación durante espera, cancelación/desconexión y límites de espera siguen requiriendo contrato y pruebas nativas antes de atribuir soporte de aplicación. El deadline CALL de 30 s permanece vigente.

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

## Continuación del contrato granular — 2026-10-08

[D03A](D03A-granular-authorities.md) y `auth_granular` implementan la evaluación pura opt-in y su proyección conservadora. La decisión binaria antigua no es requisito técnico para este bloque independiente. No se activó migración, endpoint ni política de QSYSOPR; las condiciones de diseño y calificación siguen abiertas. La aplicación requerirá bindings confiables, snapshot validado y journal/revalidación; no instalar el JSON de Grant directamente como autoridad activa.
