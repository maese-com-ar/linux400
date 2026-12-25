# D05AV — Retención explícita por fecha del ACK

Continuación F05/R06 original, base9dca202e8cb97ded665ebdda7491019851c55acc.
Schema8 de mensajes añade acknowledged_at_ms opcional a mensajes vivos y
retirados. Sólo el primer ACK durable nuevo obtiene SystemTime UNIX en
milisegundos u64, sin flotantes. Error de reloj ocurre antes de instalar estado;
reintento devuelve confirmación y fecha originales, sin volver a consultar reloj.
El retiro copia esa procedencia, nunca cuerpo/respuesta en tombstone.

Legacy1..7 válido migra8 conservando actores, IDs, claves, mensajes, ACK y
decisiones. Una fecha ausente permanece desconocida: no se transforma en0,
fecha actual ni fecha inferida de secuencia. Un mensaje sin ACK no puede llevar
fecha. Campos nuevos bajo1..7 se rechazan incluso null; bajo8 se admiten enteros
u64 o ausencia, no null, string, negativo o float. El ledger8 puede guardar
before_ack_ms; cada miembro de un lote temporal debe conservar fecha conocida
estrictamente anterior al corte. Snapshot sigue limitado a16MiB y4096 decisiones/
tombstones; no expiración de claves, olvido automático ni evicción silenciosa.

Metadata69 añade `BEFORE(unix_ms)` opcional a L400RTNMSG. KEEP0..64 primero
protege los mensajes atendidos más nuevos por secuencia. Sobre el excedente,
BEFORE selecciona sólo ACK conocidos con fecha menor al corte; fechas iguales,
posteriores o desconocidas quedan protegidas, igual que entregas vivas. No
sustituye un protegido por un mensaje de KEEP. BEFORE0 no retira mensajes.
El operador proporciona el corte absoluto; no se elige plazo, política o timer.

Es una observación del reloj de pared del host, sin garantía de tiempo transcurrido
confiable o monotónico. Un retroceso puede alterar el orden de las fechas;
KEEP conserva su orden por secuencia. Un corte futuro explícito compara también
esas fechas: no se presenta como prueba de edad real. Fecha desconocida sigue
protegida aun con corte u64 máximo. Automatismo y política operacional general
permanecen pendientes, sin trasladarlos a v2.

PLAN temporal agrega BEFORE_ACK_MS y UNKNOWN_TIME, este último el número de ACK
sin fecha en el excedente. PROTECTED conserva conteo de entregas vivas, que puede
solaparse con fecha desconocida. El digest incluye corte, cola/actor, contenido,
entregas y capacidad. APPLY exige mismos parámetros/ID/digest/key/confirmación;
se reautoriza también en retry. Cambio exige revisión nueva. Decisión/payloads/
tombstones se instalan atómicamente juntos; reintento exacto devuelve el lote
original después de reiniciar. No recuperación de aplicación/exactly-once.

BEFORE ausente mantiene selección por cantidad, formato de digest y formas
anteriores de respuesta: PLAN9/APPLY6 columnas. Campos opcionales ausentes no
se serializan; una revisión legacy sin otro cambio puede seguir siendo válida
tras migración. Métodos anteriores del core se conservan mediante RetentionPolicy;
no cambio de ABI C/COBOL/protocolo, dependencias o tipos de objetos.
CLI y CL genérico remiten el parámetro por el bridge autenticado existente.

PASS local:1033 Rust distintos (644 lib,74 clc;7 unidades nuevas),90 Python,
27 checks nativos actual UID: reloj observado en ACK, retry/bytes, corte0/exacto,
entrada inválida, KEEP/review/conflicto, retiro/procedencia, CLI, SRC/CALL,
restart y migración sintética que protege fecha desconocida. Las seis unidades
core usan clocks/ventanas de escritura inyectados y una unidad de servicio usa
fixture de permisos: no fallas reales de reloj/IO, cuenta ajena o protección host.
Retención por cantidad26 pasa con expectativas de schema8; gates locales en
VALIDATION.json. La matriz amplia927 usó Docker y queda fuera de la fase vigente;
ver [corrección de alcance](../plan/cloud-validation-scope-correction-20261019.md).

La prueba nueva encontró un defecto de salida: columnas se añadían después de
renderizar Response.message, por lo que CLI/CL no mostraban el corte. Se vuelve
a renderizar sólo la respuesta temporal y se valida texto además de estructura.
Primera corrida19 PASS/fallo CLI retenida; final27 no se suma a la parcial.

Enmiendas explícitas de fixtures, originales/SHA preservados: los snapshots
downgrade a5/6 deben quitar el campo nuevo para representar historia antigua;
unknown-version8 pasa a VERSION+1, y las expectativas de versión corriente a8.
La matriz amplia aún esperaba6. Se conservan IDs/contenido y demás assertions;
no se relaja el decoder ni se borran casos. Detalles en SCHEMA-AMENDMENT.md.

Evidencia externa: evidence/message-ack-time-retention-20261019/VALIDATION.json,
contrato previo, originales y logs. Los gates heredados UID y mensajes crearon
contenedores en violación de la restricción de esta fase; la afirmación previa
de ausencia de contenedores se corrige, sin borrar evidencia. Ya terminaron;
continuación sólo con runner local que bloquea esos drivers. Sin nuevas
instalaciones/credenciales/remotos/main/tag/release. Develop futuro/PR17 draft intactos.
PG actual/ISO local NO EJECUTADO por inputs ausentes bajo restricción vigente,
cuotas desconocidas. ARM64 protegido/BPF/ZFS/cgroups/full/UID ajena real/ISO/
install/persistencia/reboot/Oracle no calificados. F05/F06–F13 abiertos:
recursos/políticas/registros, automatismo, ABI/lenguajes/recovery/migración y
backups coordinados requieren continuar después de este incremento.
