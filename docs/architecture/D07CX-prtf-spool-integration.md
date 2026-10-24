# D07CX — registros PRTF a la OUTQ existente

24/10/2026. R09/R10/R11, F07/F05. Integración finita del camino de reporte;
no un nuevo backend de spool ni semántica WRITE/PRTF general de IBM i.

## Flujo incompleto y frontera

Los parsers DSPF/PRTF, CompiledFile, bindings L400TXT1 y renderer exacto ya
existían; ORDAPP en memoria terminaba en Report.text(). El spool autenticado
existente aceptaba L400SPOOL TEXT, incluidos LF/TAB/form-feed. Faltaba código
que tomara registros de programa tipados, completara el reporte y lo entregara
con un recibo comprobado a esa OUTQ. `git grep l400_prtf/l400-format-file` sobre
libl400/src/Cargo.toml no encontró ese adaptador antes de editar.

Se añade `l400::report_spool::PreparedReport`. Reutiliza los componentes reales;
no reemplaza renderizado por un string mock ni crea objetos de catálogo PRTF.
CompiledFile es un modelo del caller, no un handle catalogado ni una capacidad.
La autoridad de salida sigue en el servicio de spool, con su Session/NSS y OUTQ
actuales. No hay nuevo CMD, rol, identidad, conexión, wire o permiso.

## Preparación completa antes del envío

`prepare(file, plan, header_buffer, detail_buffers)` exige CompiledFile PRTF,
header explícito acorde al plan y buffers L400TXT1 del formato correspondiente.
Decodifica todos los registros, usa el ReportPlan existente para encabezado,
paginación y sumas y renderiza con l400_prtf real. Un registro final inválido,
layout incompatible, suma fuera de precisión o capacidad excedida falla antes
de poder enviar una parte del informe.

Límites del adaptador:10000 detalles y4MiB de buffers codificados; el renderer
mantiene sus límites existentes de páginas/celdas. Payload final1..65536bytes,
igual al spool actual. No trunca ni divide en archivos parciales. Conserva el
texto exacto Report.text(): cada página termina en LF y las separa FF+LF.
Totales conservan decimales exactos; no pasan por float/JSON numérico.

El objeto expone texto, cantidad de páginas/filas y totales de sólo lectura.
No puede construirse con contenido arbitrario saltando los bindings/renderizado.
Se agregan dos dependencias **locales ya resueltas** al core; Cargo.lock sólo
cambia esos edges de l400, sin nuevas versiones, paquetes remotos o descargas.

## Envío por la sesión prestada y confirmación

`submit(&mut RuntimeSession, outq, key, name)` usa la sesión que proveyó el caller
y el único comando estructurado L400SPOOL existente. No crea otra RuntimeSession,
descubre endpoints, usa paths de salida local ni cambia de job/usuario. La primera
conexión normal de una RuntimeSession nueva sigue bajo responsabilidad del caller.
La OUTQ debe ser library/name explícito; la key estable y el nombre son explícitos.
CL quoting y su validador existentes preservan apóstrofes, paréntesis y páginas.

Cada PreparedReport admite un único intento. Parámetros inválidos fallan antes
de consumirlo; se marca intentado inmediatamente antes del transporte. Error de
transporte, negativa del servidor o recibo ambiguo no causan reenvío/reconexión.
El caller debe revisar cola/key y decidir de forma explícita si crea otro intento.
No se promete una transacción distribuida ni exactly-once por este estado local.

El recibo exige una sola fila/once columnas del contrato actual: número positivo,
nombre, UID/perfil, job opcional y SessionId válidos, OUTQ exacta, ID de cola,
Ready/Held, longitud y SHA256 del contenido. Si se incluye SessionInfo también
ha de coincidir. No se acepta sólo CPF0000 como confirmación del informe correcto.
Una key antigua puede referir a un archivo movido/retirado/avanzado: un recibo no
coincidente requiere revisión explícita. La key/idempotencia del servidor no cambia.
El recibo acredita admisión observada, no impresión, writer o recuperación.

Uso del API en glue Rust del programa, con buffers de los bindings existentes:

```rust,ignore
use l400::report_spool::PreparedReport;
let mut report = PreparedReport::prepare(&file, &plan, Some(&header), &details)?;
let receipt = report.submit(&mut existing_session,
                            "QGPL/REPORTQ", "stable-caller-key", "ORDERPRT")?;
// receipt.number selecciona las vistas existentes WRKSPLF/DSPSPLF.
```

La API es Rust/glue de programa y consume el formato compartido C/COBOL/RPG.
No incorpora una nueva ABI C ni invocación directa instalada desde todos esos
lenguajes, ABI ILE general o programa catalogado aceptado.

## Circuito calificado y límites

PASS8 pruebas Rust nuevas:6 API y2 integración de spool, sin fallos.
Clippy estricto core,rustfmt y check completo TUI/binario PASS.

El test integrado construye buffers con el binding real, compila el modelo DDS,
renderiza páginas/totales y llama a Manager de spool real en un root nuevo con
NSS/Session/OUTQ actuales. Verifica Ready y Held según política existente,
actor/session del caller, WRKSPLF y contenido/digest devuelto por DSPSPLF.
Cuatro registros producen dos páginas y total9007199254740992.20 exacto,
QTYSUM10; FF y el header con apóstrofe/paréntesis sobreviven al parser CL.
Una identidad NSS discordante rechaza antes de crear el store.

Otro test usa submit público y RuntimeSession reales contra un peer Unix privado
de protocolo: comprueba una sola Request estructurada y los bytes completos.
Ese peer es fixture de transporte, no un servicio instalado/autenticado de producto.
Los dos ensayos se complementan: no se llama execute_request/global historian,
CALL, worker/writer o filesystem::recover para unirlos en un runtime alternativo.
No se usa el fixture antiguo de spool que inicia recuperación de catálogo.

Se conservan store/schema de spool, modelos/decoder/renderers y sus reglas,
retención, journal/backup, autoridades y los cinco archivos F09 sin cambios.
El core de spool no cambia en producción: sólo agrega el módulo de pruebas.
Ningún proceso de producto, instalador, host, cgroup, impresora o destino real
se ejecuta. TUI se compila como consumidor; consola instalada/paginación visual
no se declara aceptada por la devolución de bytes de DSPSPLF.

## Qué queda

Este puente cierra registros→reporte→admisión/consulta de salida bajo fixture,
no R09/R10/R11 completos. CRTDSPF/CRTPRTF catalogados, uso de programa instalado,
WRITE/EXFMT generales, DDS condicionado/SFLCTL sin contrato suficiente,
PF/LF/SQL instalado, writers/destinos físicos, retención operacional y gates
ISO/ARM64/full siguen parciales o pendientes. Los pasos dependientes de F09
continúan excluidos; no se implementa una vía equivalente de recuperación.
Db2 espera insumos, pools no se reabren. Code for IBM i/TN5250 futuros diferidos,
SLS/TIMI fuera; no se resuelven por este puente. No merge/tags/Actions/deploy/Space.
