# D05U — Historial durable de comandos interactivos

Extensión independiente de R05/R06/D05Q y D05P. Cada conexión autenticada
admitida por el servicio recibe historia propia, fuera de QTEMP, identificada
por SessionId generado por el servicio y UID/perfil NSS iniciales. No usa PID,
nombre de programa ni identidad suministrada por el cliente para adoptar jobs.
El historial batch D05Q permanece separado, con su autorización existente.

Antes de ejecutar un comando se persiste su intención; al retornar se registra
resultado exacto, profundidad y referencia NUMBER de SNDPGMMSG/L400SPOOL si
exitosos. Secuencia contigua e intención/resultado correlacionados, incluidos
CALL y comandos de canales privados que usan la misma Session. Se omiten
argumentos, keys, respuesta textual, cuerpos de mensajes/spool y credenciales.
Son observaciones, no recibos de efectos exactamente una vez ni job log integral.

En EOF/ConnectionReset se registra cierre; otros errores registran fallo si se
puede persistir. OPEN significa cierre no registrado, nunca prueba de liveness.
Crash/panic/persistencia incierta preservan intenciones sin inventar resultados,
sin reproducción ni readopción al reiniciar. Un fallo de log antes de ejecutar
impide efecto. Un fallo después del efecto bloquea los siguientes comandos de
esa sesión. Error de escritura marca el manager incierto y exige reinicio
explícito; no reapertura automática. No se certifica pérdida de energía.

`.interactive-logs` es privada del servicio, fijada por device/inode, con lease
exclusiva. Cabecera schema1 legacy o schema2 con páginas inmutables privadas,
sin symlink/hardlink, lectura acotada y
validación de identidad/pares y binding persistido device/inode del directorio.
Trasladar/copiar el archivo a otro catálogo no permite adoptar historia;
restore portable/quarantena de logs requiere calificación separada de F09.
Límites: 1024 sesiones conservadas, 16 páginas por sesión, 1024 eventos y
256KiB por página. Cada intención reserva su resultado; capacidad agotada
rechaza nuevo trabajo sin rotar ni borrar. El límite global de sesiones impide
nuevas conexiones al alcanzarse: retención/admin/lifecycle operacional completos
siguen abiertos; no hay TTL, purga automática ni gate de producción aceptado.

`L400DSPSESSIONLOG SESSION(*CURRENT|id) FROM(n) CLASS(*ALL|*INFO|*ERROR|*PENDING|*INTENT)`
consulta sólo historia cuyo UID/perfil coinciden con NSS actual del lector y
su contexto autenticado; root no hereda por sí sólo lectura de otro productor.
Mantiene barreras de catálogo/kernel. CLASS es clasificación del resultado
(CPF0000 informativo, otro código error, sin resultado intención pendiente),
no severidad numérica IBM. *INTENT identifica intención con resultado registrado;
*PENDING sólo intenciones cuyo request aún no tiene resultado. Consulta de la propia sesión contiene su intención
actual; el resultado se registra después de producir la tabla. Consulta
histórica no modifica la historia seleccionada, aunque registra la consulta en
la sesión lectora. FROM exige secuencia positiva; no cursor persistente. Cada
respuesta devuelve hasta 128 filas y anuncia next FROM cuando quedan coincidencias;
se continúa desde la última secuencia devuelta más uno. Detalle de publicación,
interrupciones y compatibilidad en [páginas del historial](interactive-history-pages.md).
Metadata43 añade prompting/ayuda y autoridad exacta. No fallback local.

R05 avanza con sesiones interactivas y trazabilidad/reinicio verificables.
Pendientes: log operacional integral/eventos/severidad, monitor/escape con su
decisión explícita aún pendiente, selección general de mensajes, R11 ownership/
lifecycle/rename con referencias, retención operacional y QA. No cambia F00–F13,
no acepta G05/full ni habilita impresión/exportación real, push o Actions.
