# D05H — Próximo contrato de mensajes: propuesta pendiente

2026-10-10. Propuesta para F05/R06, no contrato aprobado ni función habilitada.
Fuentes accesibles: [D05B](D05B-inquiries.md), [D05F](D05F-message-files.md),
[D03A](D03A-granular-authorities.md), messaging.rs y auth_granular.rs.
No se reintenta ni elude el HTTP403 de IBM; no se atribuye compatibilidad IBM.
La demo ISO+PostgreSQL sigue pendiente de la aprobación específica de /dev/null;
esta propuesta no la resuelve ni cambia ese patch.

| Requisito | Base vigente | Decisión que falta / propuesta mínima |
| --- | --- | --- |
| Sustitución MSGF | Texto literal inmutable, catálogo v1; schema3 copia tipo/texto y Source estable. | Elegir un subconjunto Linux400 explícito de parámetros *CHAR UTF-8 frente a MSGDTA binario compatible IBM. Recomiendo primero *CHAR UTF-8 acotado, parámetros declarados y separados, sin conversiones implícitas; definir aridad, longitudes y sintaxis/escape antes de codificar. |
| Recepción/ACK | DSPMSG y L400WAITMSG no consumen; Read exige OBJOPR+READ y RemoveMessage ya exige USE+DELETE. | Definir si ACK marca entrega/consumo conservando historial o elimina payload. Recomiendo separar lectura no destructiva y ACK revisado por queue ID+número; conservar una decisión durable/idempotente y negar ACK obsoleto. Definir pendientes/answered, waits y dedup antes del endpoint; no prometer exactly-once. |
| Retención | Todos los estados ocupan64 registros/cola,4096 globales y16MiB JSON; no evicción/purge. No hay timestamps de mensaje. | Definir elegibilidad, duración/reloj, referencias vivas y horizonte de deduplicación. Recomiendo ninguna purga automática inicial; política explícita sobre terminales y tombstones antes de liberar capacidad. No deducir edad de mtime, número o UUID de job. |

Recomiendo elegir **sustitución *CHAR UTF-8 explícita** como próximo contrato:
no destruye historial ni necesita reloj/ACK. Si se adopta, detallar primero
formato de definición versionado, delimitadores/escape,1–N parámetros tipados,
límites de entrada y resultado (sin truncar), rechazo de campos dinámicos o
sobrantes, migración del catálogo v1 y representación durable de argumentos.
Retry debe comparar argumentos y origen además del texto expandido; de otro
modo dos entradas diferentes que producen el mismo texto se confundirían.
La expansión usa la definición ya autorizada bajo el mismo lock/identidad,
no abre un catálogo desde el programa ni hace fallback literal.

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
