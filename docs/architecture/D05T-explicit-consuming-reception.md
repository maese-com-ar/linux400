# D05T — Recepción consumidora explícita con historial

Extiende D05R y reutiliza la confirmación aprobada D05K y la retirada separada
D05L. RCVMSG RMV(*YES) requiere MSGKEY numérico positivo y KEY explícita;
*FIRST no consume. Consumo significa atendido con historial, no eliminación
ni cambio de respuesta. INFO/DIAG y inquiry respondida pueden confirmarse;
una inquiry pendiente exige primero SNDRPY. No hay cursor, selección automática,
TTL ni garantía de entrega exactamente una vez al programa.

Cada intento exige READ y además USE/DELETE (RemoveMessage), con library USE,
NSS y autoridad actuales. Ambas decisiones usan una misma identidad refrescada.
Se mantienen barreras de catálogo/kernel y cola UUID de D05R. Store serializa
selección/confirmación y persiste antes de devolver cuerpo: dos decisiones
competidoras no pueden confirmar el mismo registro. Actor UID/perfil y KEY
exactos pueden recuperar la confirmación desde otra sesión autenticada; otra
clave/actor se rechaza. La identidad histórica del confirmante no se reescribe.

Tabla existente de diez columnas: STATE conserva INFO/DIAGNOSTIC/ANSWERED,
ATTENDED=YES y DELIVERY=ATTENDED en la primera confirmación, REPLAY al recuperar
la misma decisión. TEXT/REPLY y origen permanecen. RMV(*NO) sigue lectura pura;
KEY con *NO se rechaza. WAIT0..30 sigue esperando llegada, no respuesta.
Tras retirada administrativa, la misma decisión comprobada devuelve REMOVED,
ATTENDED=YES y cuerpo vacío; no recrea texto ni concede otra confirmación.
Sin registro, EMPTY/TIMEOUT mantienen cuerpo vacío y no crean decisión.

Metadata42 publica contrato/autoridades. CL C añade KEY de entrada y DELIVERY
opcional de salida, despejada antes del RPC y distinta de inputs/otras salidas;
la tabla sólo se copia tras éxito. Sin fallback ni reintento automático.
Backend LLVM permanece explícitamente no implementado para RCVMSG.

R06 avanza con consumo explícito verificable. Selección general/cursor,
severidad, escape y ámbitos/propagación de monitores siguen pendientes;
log operacional/interactivo y ownership/lifecycle R11 también. No acepta G05,
full, QA operacional ni interoperabilidad binaria IBM. Sin destinos reales,
retención inventada, push, Actions ni cambios persistentes de seguridad.
