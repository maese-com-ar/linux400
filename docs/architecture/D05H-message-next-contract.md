# D05H — Variables UTF-8 y criterio ACK adoptados; retención operacional pendiente

2026-10-10. Decisión UTF-8 adoptada por Andrés el2026-10-10T14:25:30.095058Z; Criterio ACK aprobado2026-10-10T15:14:16.343068+00:00: atendido con historial; eliminación administrativa separada, sin automatismo ni plazo inventado.
Fuentes accesibles: [D05B](D05B-inquiries.md), [D05F](D05F-message-files.md),
[D03A](D03A-granular-authorities.md), messaging.rs y auth_granular.rs.
No se reintenta ni elude el HTTP403 de IBM; no se atribuye compatibilidad IBM.
La aprobación de /dev/null y aplicación en ba2334e superaron ese bloqueo
inicial: PostgreSQL arrancó en la ISO. El recorrido completo sigue pendiente
tras el fallo posterior de metadata temporal corregido en4659144, aún sin
verificación ISO. Esta propuesta no adopta contratos ni modifica ese patch.

| Requisito | Base vigente | Decisión que falta / propuesta mínima |
| --- | --- | --- |
| Sustitución MSGF | Literales preservados; catálogo v2 y source durable v4. | Adoptado: *CHAR UTF-8 explícito, PARMS/ARG1..ARG8, templates numerados, sin requisito binario/interoperabilidad IBM. [Contrato D05I](D05I-utf8-message-variables.md). |
| Recepción/ACK | DSPMSG y L400WAITMSG no consumen; Read exige OBJOPR+READ y RemoveMessage ya exige USE+DELETE. | Definir si ACK marca entrega/consumo conservando historial o elimina payload. Recomiendo separar lectura no destructiva y ACK revisado por queue ID+número; conservar una decisión durable/idempotente y negar ACK obsoleto. Definir pendientes/answered, waits y dedup antes del endpoint; no prometer exactly-once. |
| Retención | Todos los estados ocupan64 registros/cola,4096 globales y16MiB JSON; no evicción/purge. No hay timestamps de mensaje. | Definir elegibilidad, duración/reloj, referencias vivas y horizonte de deduplicación. Recomiendo ninguna purga automática inicial; política explícita sobre terminales y tombstones antes de liberar capacidad. No deducir edad de mtime, número o UUID de job. |

La primera decisión está resuelta: implementar variables UTF-8 con experiencia
coherente del producto. Versiones, escape y almacenamiento son detalles técnicos
resueltos en D05I; no se piden decisiones rutinarias al usuario. La expansión
usa el catálogo ya autorizado bajo el mismo lock/identidad; retry compara
argumentos y origen, no sólo el texto expandido. Literales antiguos no se
interpretan como templates. No se persigue formato binario MSGDTA.

Recepción/retención dependen de una decisión sobre historial versus eliminación:
eliminar una inquiry y su key rompe retries existentes; conservar tombstones
sin límite sólo traslada la saturación. Los waits actuales referencian número,
queue ID y contexto; purga no puede producir ANSWERED falso ni reasignar número.
Una respuesta perdida no autoriza reconectar/repetir efectos. Historial y
credenciales siguen separados; toda consulta/retry/ACK vuelve a autorizar con
NSS y objetos actuales. Ninguna propuesta activa grants ni cambia QSYSOPR.

## Componente independiente verificado

Se amplían pruebas del contrato vigente, sin cambiar comportamiento productivo:
cola llena mixta conserva respuestas/fuentes y retries tras reopen; límite
global de cantidad conserva historial y admite reply/retry con espacio en
bytes; límite de JSON codificado
rechaza antes de escribir, sin poison ni pérdida de secuencia. La sonda
--retained-capacity satura la MSGQ sintética con UID real, comprueba denegación
sin evicción, lectura no consumidora, respuesta al alcanzar límite, revocación
aun en retry, snapshot byte-idéntico y recuperación de los64 registros.
Una reply que exceda16MiB puede fallar aun si hay64/4096 registros; la prueba
no promete respuesta ilimitada al saturar bytes. No implementa sustitución,
RCVMSG, ACK ni retención operacional. Counts y CI
exacta constan en [checkpoint](../plan/resume.md); F05–F13/gates siguen abiertos.

Los *PGM CL ya compilados requieren recompilación para incorporar D05G/MONMSG;
las pruebas nuevas de capacidad no modifican esa ABI ni su lowering.

## Recomendación actual de ACK/retención

[D05J](D05J-ack-retention-recommendation.md) concreta la recomendación: confirmar
recibido conserva historial; eliminación administrativa explícita separada, sin
purga automática inicial. Decisión funcional recibida: conservar historial. Implementación ACK y límites
actuales en [D05K](D05K-attended-messages.md); eliminación administrativa requiere
su contrato de dedup/referencias antes de activar código. No se supone aprobación
por tiempo transcurrido ni se purgan datos reales.
Aridad/JSON/locking/versiones no requieren decisión del usuario.
