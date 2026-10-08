# D05 — Decisiones durables del scheduler

Estado: base de persistencia implementada y contrato parcial. F05 y G05 permanecen abiertos. Este documento no acepta D05/G02 ni certifica un scheduler operacional.

## Frontera y adopción

`libl400::scheduler` es el núcleo de decisiones para un único dueño de almacenamiento. Todavía no se conecta con `SBMJOB`, el daemon ni la TUI. No ejecuta comandos ni señaliza procesos, y no acepta credenciales desde el protocolo. El integrador debe obtener identidad del peer autenticado, comprobar autoridad sobre cola/subsistema, conservar contexto, crear QTEMP propio y usar un ejecutor que respete UID/GID y perfil de plataforma. Esos pasos son requisitos pendientes, no capacidades implícitas del módulo.

La ruta de directorio se proporciona explícitamente; no se toma de variables del usuario. Se exige un directorio privado del UID del servicio y un lock exclusivo durante toda la instancia. El archivo JSON versionado se reemplaza usando `persistence::atomic_write`, con sincronización de archivo y directorio. Se rechazan archivos públicos, symlinks, hardlinks, versiones desconocidas, estados incoherentes y snapshots mayores de 16 MiB. La pérdida de exclusión o una escritura de resultado incierto impide continuar; se debe cerrar, reabrir y recuperar. No se cambia el modo ni dueño de directorios existentes.

El esquema es nuevo y separado del registry PID histórico: no se lo migra ni se lo sobrescribe. En esta primera base se conserva un snapshot completo por cambio. El límite explícito impide crecimiento ilimitado; retención, migración, escala y backup consistente se deben diseñar antes de adopción operacional.

## Identidad, orden y cupos

Cada job recibe un número persistente monótono que nunca depende de su PID. Conserva nombre, cola, comando, contexto (UID/GID, grupos, perfil, biblioteca actual y library list), prioridad, estado y resultado. No hay reintentos ni resubmission implícitos. El número se asigna únicamente después de validar y persistir el cambio.

Cada cola referencia un subsistema existente, tiene hold y límite positivo; cada subsistema tiene estado de despacho y límite positivo. Las colas retenidas admiten envíos pendientes pero no despachan. Menor prioridad numérica se selecciona antes (1–99); empate por número de job. Los jobs retenidos no participan. Los cupos se comparten entre las colas del mismo subsistema. Bajar un límite no termina trabajos; bloquea nuevos despachos hasta disponer de cupo. No se puede mover una cola con jobs reclamados a otro subsistema.

`claim_next` persiste `Starting` antes de entregar el job al ejecutor; ese estado ya consume cupo de cola y subsistema. La API mutable y el lock exclusivo serializan los reclamos. Para usarla desde múltiples handlers del servicio hace falta un único mutex dueño; no se deben abrir stores por sesión.

## Transiciones y ejecución incierta

| Transición | Condición |
| --- | --- |
| Envío → Queued | Cola/contexto/prioridad válidos y escritura confirmada. |
| Queued ↔ Held | Sólo trabajos pendientes. |
| Queued/Held → Cancelled | Cancelación pendiente, sin PID. |
| Queued → Starting | Cola y subsistema habilitados; cupos reservados durables. |
| Starting → Running | El ejecutor comunica identidad completa del proceso. |
| Starting → Failed | Error de lanzamiento confirmado. |
| Running → Completed/Failed | Resultado real del ejecutor: exit o signal. |
| Starting/Running → Interrupted | Reapertura tras pérdida del dueño del scheduler. |

La identidad de proceso incluye PID, boot ID y start ticks de `/proc/PID/stat`; el nombre `comm` puede contener espacios y paréntesis. Comparar sólo PID no permite adoptar ni señalizar un proceso. El núcleo permite comprobar identidad vigente, pero no interpreta un PID ausente como éxito.

Al reabrir se persisten los intentos inciertos como `Interrupted`, conservando la identidad cuando se conoce. **Se bloquea todo nuevo despacho mientras haya intentos pendientes de reconciliación**: un proceso huérfano podría seguir consumiendo recursos, o un lanzamiento no registrado podría haber producido efectos. No se relanza, no se mata por PID ni se reconstruye una ejecución a partir de su ausencia.

`acknowledge_interrupted` requiere revisión explícita por un operador autorizado en la integración futura. Conserva el estado interrumpido y marca sólo su reconocimiento, sin repetir el trabajo. Rechaza el reconocimiento cuando la identidad conocida continúa presente. Si `Starting` no registró proceso, el operador debe reconciliar logs/efectos y posibles procesos desconocidos antes de invocar esta API; esta responsabilidad no puede reemplazarse por una llamada automática. Error de persistencia también detiene todo uso del store: `atomic_write` puede fallar después del rename y la memoria anterior ya no sería confiable.

El núcleo rechaza hold/release/end de trabajos reclamados. Un cambio de registro no acredita suspensión/terminación. La confirmación de control de procesos, resultado y recuperación de workers requiere el ejecutor pendiente.

## Evidencia y trabajo siguiente

Las pruebas cubren hold/release pendiente, cola retenida tras reinicio, prioridad/FIFO, cupos compartidos y reclamos concurrentes, límites reducidos, exclusión de instancia, secuencia durable, contexto, errores de escritura, datos corruptos y protección de archivos. Se usan procesos Linux reales para obtener identidad y resultado; una ejecución que escribió un efecto antes de perder su checkpoint no vuelve a seleccionarse. Estas sondas invocan el executor explícitamente desde el test; no prueban un daemon de producción ni identidad multiusuario.

Siguiente implementación: dueño de store en el servicio; integración autenticada de colas/subsistemas/job descriptions/classes; executor bajo identidad/contexto correctos; observación y control efectivo de workers; migración de vistas/CL/FFI; journal/logs/spool por número de job; reconciliación operacional. Permanecen pendientes scheduling periódico, zonas horarias, omisiones, mensajes inquiry y respuesta, data areas, spool autenticado, writers y los recorridos A05–A07. No se certifican PostgreSQL, corte de energía, kernel/ZFS, perfil full ni distribución instalada desde estas pruebas dev.
