# D05AP — Retención explícita de historial por cantidad

Continuación posterior [D05AV](D05AV-ack-time-retention.md): schema8 añade fecha
del primer ACK nuevo y corte temporal optativo BEFORE. Sin BEFORE conserva el
contrato por cantidad descrito aquí; la historia sin fecha no adquiere una edad
inventada. El automatismo sigue pendiente.

Continuación original F05/R06, baseccd3e0bcff58a08f65f17c4c6bc2b20754c540e0.
L400RTNMSG conserva KEEP(0..64) mensajes atendidos más recientes según secuencia
de la cola. No interpreta secuencia como edad, usa relojes, inventa un plazo ni
programa purga automática. Mensajes sin ACK/inquiries pendientes permanecen.
Entregas vivas protegen excedentes; nunca se reemplazan por un mensaje del KEEP.

El operador usa `OP(*PLAN) MSGQ(...) KEEP(...) OBJID(...)`. Obtiene hash, números,
conteo atendido/protegido y capacidad de tombstones, sin contenido/respuesta/keys.
La consulta requiere *ALL actual de cola y *USE de biblioteca; NSS y queueID se
revalidan bajo catálogo. No crea una política automática ni cambia autoridades.
`OP(*APPLY)` exige los mismos queueID/KEEP, `PLAN(hash) KEY(token) CONFIRM(*YES)`.
El digest vincula identidad UID/perfil, contenido/decisiones actuales de la cola,
KEEP, entregas vivas y capacidad global disponible. Cambios exigen nuevo plan.

Store y deliveries permanecen bloqueados durante selección/aplicación. Todos los
payloads seleccionados, sus tombstones y una decisión de lote se instalan en una
única escritura atómica. El lote conserva actor/job original, clave, hash, KEEP y
números; nunca cuerpo/respuesta. Límites:4096 tombstones,4096 lotes y16MiB globales.
Saturación falla antes de efectos; no retiro parcial, expiración ni evicción de
claves. Un apply vacío devuelve NO_CHANGE sin nueva decisión. No exactly-once.

Snapshot7 incorpora ledger estricto: miembros únicos/ordenados, clave por cola/
UID única, referencias concordantes a tombstones/actor/clave y hash válido. Legacy
1..6 conserva contenido/IDs/estados al migrar7; la presencia del campo en schema
anterior se rechaza incluso vacío/null. ACK y retiro individual conservan7.
Error de escritura deja poison; reopen observa snapshot anterior o completo.
Reintento exacto reautorizado devuelve la decisión original, también en otra
sesión/restart; conflicto falla, sin replay ni readmisión de mensajes retirados.

Metadata65 documenta el comando, accesible por CLI/prompt/F4. CL C usa el bridge
autenticado genérico; LLVM lo rechaza explícitamente. No tipo de objeto, ABI ni
protocolo nuevos. No pantalla dedicada de retirada masiva ni operación periódica.

PASS Cloud:981 Rust (607 lib,59 clc, resto incluido TUI),89 Python,26 checks
nativos, formato/Clippy/build, terminal80x24, negativos UID6 y RC/DDS67/smokes/
backup frío/upgrade. Core prueba KEEP0/1/64, entregas protegidas, cambios de review,
capacidad sin parcial, ledger corrupto/legacy, retry y ventanas sintéticas antes/
después de escritura atómica. Servicio prueba grants/revocación/ID y lease vivo.
Nativo usa UID real y QSYSOPR exclusivamente de un root descartable: envío/ACK,
planes/confirmación, CL compilado plan/apply, stale/conflicto/restart, no payload
en respuesta y startup con schema adulterado rechazado/restaurado. No cambios de
seguridad, identidades, herramientas, dependencias, contenedores ni infraestructura.

Evidencia externa al árbol: `evidence/message-cardinality-retention-20261019/VALIDATION.json`.
Fallos iniciales conservados: constructor de schema6 en ACK/retiro corregido;
fixture usó Session.id en vez de job_id; primer nativo confirmó CRTMSGQ ausente,
luego se usó cola de bootstrap sin fabricar creación; diagnóstico del gestor
CPF0001 difiere del de definiciones CPF9898 y la sonda conserva el real.

Retención operacional por edad/automatismo, completo registro de eventos/políticas,
recursos/cgroups y demás aceptación original siguen pendientes. CRTMSGQ de servicio
es el siguiente desarrollo independiente; el recorrido nativo no lo certifica.
Sin ARM64/BPF/ZFS/ISO instalado/PG nuevo/otraUID positiva/cuotas/remotos. Develop
es destino futuro; PR17 draft intacto, sin main/tag/release. Continuar tras checkpoint.
