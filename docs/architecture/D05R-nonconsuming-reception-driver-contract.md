# D05R — Recepción no destructiva y contrato de driver sintético

Continuación independiente de D05Q/D05P, dentro de R06/R11. No requiere política
nueva de retención: lectura, confirmación de recibido con historial, respuesta
y retirada administrativa siguen operaciones distintas.

## RCVMSG autenticado

MSGQ es obligatorio; MSGKEY acepta *FIRST (predeterminado, primer registro
retenido en orden de admisión) o número durable positivo. RMV admite sólo *NO;
WAIT0..30 espera llegada de mensaje, no respuesta de inquiry. Devuelve un único
registro con NUMBER, STATE, TYPE, FROM_UID, FROM_PROFILE, FROM_JOB, TEXT, REPLY,
ATTENDED y DELIVERY. Recepción inmediata informa RECEIVED; ausencia sin espera
informa EMPTY y al vencer la espera TIMEOUT, con payload/identidad vacíos. Una
inquiry pendiente se entrega inmediatamente como PENDING, no como ANSWERED.
Repetir lectura retorna el mismo registro; no existe cursor ni consumo implícito.

Read exige OBJOPR+READ y library USE actuales. Cada poll refresca NSS/autoridad y
fija la identidad del objeto; cola sustituida, autoridad revocada, cancelación,
catálogo pendiente o kernel no válido abortan. No se mantienen locks durante
espera. Número específico retirado se rechaza sin recrear contenido ni esperar
su reutilización. *FIRST no muestra tombstones. Ninguna lectura altera snapshot,
ACK, reply, dedup o número. Se conserva ausencia de fallback local.

Metadata40 y el catálogo compartido permiten formulario/ayuda. El backend CL C
admite salidas opcionales KEYVAR, STATE, MSG y RPY, variables distintas de inputs
y entre sí; las limpia antes de RPC y copia resultados sólo si tuvo éxito. FFI
usa el transporte genérico existente. LLVM rechaza este lowering explícitamente.
No se afirma formato binario/interoperabilidad IBM ni recepción consumidora,
selección por tipo/severidad, cursor, cola propia de llamada o escape/monitores.

## Interfaz privada de salida

OutputDriver es una interfaz in-process confiable: recibe Receipt/claim exacta,
actor revalidado y contenido y retorna Receipt confirmada o error incierto.
Autorización, fixture sintética explícita, cancelación, claim durable, estados,
routing y revalidación inmediatamente antes de emitir permanecen en el servicio,
fuera del driver. El driver no recibe Session ni acceso al Store. Core compara
Receipt con la claim; otro writer/digest no puede dar Delivered. Error posterior
al efecto da Interrupted, nunca permiso de reintentar.

Sólo SyntheticDriver se selecciona en runtime; conserva la escritura exclusiva,
sync, archivo privado y prueba exacta existente para reconciliación. La interfaz
no abre configuración de plugins, comando shell, red, pathname, impresión ni
exportación. Mocks registran únicamente efectos en memoria; un recibo de mock
es una prueba del contrato, no entrega operacional ni comprobante persistente.

## Trazabilidad acotada

| Requisito | Evidencia cloud | Límite pendiente |
| --- | --- | --- |
| R05/A05 job/session/log | D05Q: intenciones/resultados/referencias y reinicio | Jobs interactivos y log operacional integral |
| R06/A06 mensajes | RCVMSG, ACK/reply separados, espera/revocación/cancelación, CL nativo | Consumo general, escape y ámbitos de monitores |
| R11 salida | Driver privado, claim/actor/contenido, recibo incompatible/incertidumbre, hold/autoridad | Drivers/destinos reales autorizados y QA operacional |

Ningún conteo acepta G05/A05/A06. Perfil full, aislamiento/cgroups efectivos,
power-loss/almacenamiento, procedimientos reales y F07/PRTF siguen separados.
No hay TTL, eliminación automática, push/Actions ni elusión de CDN403.
778 tests Rust/32 suites, cero fallos/ignorados; formato/Clippy estricto pasan.
89 checks nativos de mensajes/CL y173 de writers PASS. Evidencia en
output/validation/cloud-f05-receive-driver-20261010 y resume.
