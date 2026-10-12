# D05V — Selección de mensajes retenidos sin cursor

Extiende recepción D05R/T: RCVMSG RMV(*NO) admite MSGTYPE(*ALL|*INFO|*DIAG|*INQ)
y ATTENDED(*ALL|*YES|*NO). *FIRST selecciona el registro retenido más antiguo que
cumple ambos filtros; un número explícito se entrega sólo si también coincide.
Valores predeterminados *ALL conservan el comportamiento anterior. Repetir
lectura no avanza cursor ni modifica reply/ACK/dedup/snapshot.

WAIT0..30 espera llegada/coincidencia, no respuesta de inquiry. Un registro
no coincidente no impide esperar otro; libera catálogo/store durante espera y
reautoriza NSS, READ/library USE y UUID en cada poll, como D05R. Ausencia da
EMPTY/TIMEOUT con cuerpo vacío. Una inquiry pendiente seleccionada conserva
PENDING, nunca se vuelve ANSWERED por recepción. Registro retirado sigue el
contrato separado D05L/T, sin recreación ni reutilización.

RMV(*YES) con filtros distintos de *ALL se rechaza antes de confirmar:
consumo D05T conserva selector explícito MSGKEY/KEY y decisión histórica.
No hay elección consumidora automática por filtros, filtros de texto privado,
severidad numérica, *ESCAPE, cursor durable ni nueva retención.

Metadata43 publica parámetros y CL C los envía al servicio, con sus salidas
separadas/limpias y rechazo de alias entre selección y output. El lowering LLVM
sigue rechazando RCVMSG. Las pruebas nativas usan mensajes sintéticos y UID real
en el contenedor offline; no acreditan IBM binario ni gates/QA/full.
