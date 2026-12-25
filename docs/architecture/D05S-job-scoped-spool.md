# D05S — Spool correlacionado por job durable

Continuación R05/R11 y recorridos A05/A06 sintéticos de D05P/Q/R. WRKSPLF
admite JOB(número positivo), combinable con OUTQ/SPLF. El selector no cambia la
identidad de admisión ni admite PID/nombre como identidad. Scheduler es requerido.

Antes de abrir o leer spool, se resuelve el job mediante wait_target: NSS actual,
propietario o JOBQ ALL para otro usuario, JOBQ/SBSD USE, library USE y binding
actual de objetos. Se filtra cada archivo por número, SessionId de la asociación
durable, UID y perfil históricos exactos del productor. OUTQ mantiene su propia
autorización actual. Un job sin asociación ofrece lista vacía autorizada, nunca
adopta spool de sesión interactiva, otro job o nombre igual. JOB desconocido,
inválido, autoridad revocada o binding sustituido se rechaza aun sin storage spool.

WRKJOB/Spool consulta WRKJOB y WRKSPLF JOB con la misma sesión y verifica otra
vez número/UID/perfil/SessionId de las filas. Sólo muestra metadatos. Error de
CPF/transporte/origen vacía caché, no escanea rutas locales ni revela payload.
SpoolView general conserva el selector al refrescar/revalidar objetivos y rechaza
filas de otro job. Metadata41 alimenta formulario/ayuda compartidos. No cambia
la ruta local explícita de PID ni el contrato de ownership/routing/control/driver.

## Cobertura integrada

- Fixture core con cuatro fuentes: job/session exactos, mismo número pero otra
  sesión, otro job sin binding y sesión interactiva. Sólo la primera pertenece;
  UID distinto y JOB inválido/binding reemplazado fallan, reopen conserva origen.
- Decoder UI rechaza número/session/UID/perfil ajenos y asociación ausente;
  error de consulta no habilita fallback. Legacy listing sin JOB permanece igual.
- Sonda nativa --batch-spool ejecuta dos *PGM CL batch con el mismo nombre y
  keys distintas. Correlaciona job, session, productor, INFO, log y spool por servicio;
  UI80/132 muestra metadata sin report payload. Revocación de JOBQ purga vista.
  Writer sintético da Delivered con origen conservado; restart mantiene salida y
  asociación. El actor del writer puede diferir del productor y no lo sustituye.

La deduplicación ya vigente de spool es por cola/UID/perfil/key: reenviar la
misma key puede devolver un spool de origen histórico. Este selector no adopta
esa salida para otro job ni altera dedup. Estado Delivered aquí prueba salida
sintética, no impresión/exportación real, F07/PRTF ni aceptación G05.

Pendientes cloud de D05P: job log operacional completo/jobs interactivos,
recepción consumidora/escape con ámbitos de monitores, operaciones R11 pendientes
y más contratos de drivers mediante fixtures si están especificados. Retención
automática aún sin decisión, sin TTL. G05 conserva aceptación QA/operacional,
gates previos, full/aislamiento/recursos, durabilidad/power-loss y destinos reales
autorizados. Sin push/Actions ni elusión del CDN oficial403.

781 tests Rust/32 suites, cero fallos/ignorados; formato/Clippy estricto pasan.
147 checks nativos PASS. Evidencia output/validation/cloud-f05-job-spool-20261010
y checkpoint actualizado en resume.
