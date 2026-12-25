# D07DE — autoridad y lifecycle del intercambio DSPF en proceso

24/10/2026, R03/R09/R10/F07. Añade `display_exchange::CatalogedExchange` al
runtime, sobre el intercambio D07DD y el comando **existente** L400DSPDSP.
No añade comandos, credenciales, grants, esquema de objeto o protocolo de job.
CMD98 y los bytes L400TXT1/L4DRSP1 siguen iguales. No semántica CPF/EXFMT IBM inferida.

## Preparación, ownership y cierre

`prepare(&mut catalog, "ORDAPP/DISPLAY", plan, max_events)` exige nombre
LIB/DSPF explícito, no QTEMP, y una respuesta canónica actual del catálogo. Valida
versión de protocolo/CPF, SessionInfo, una tabla DSPF/OBJID/SHA256/MANIFEST,
clase/nombre, manifiesto canónico acotado, ID y hash. Compila el binding y la API
Exchange existentes con ese contenido/plan. No crea o registra un recurso remoto.

Fija el ID/contenido del DSPF y el **job_id, UID y perfil observados**. Son datos de
correlación, no credenciales o una nueva prueba de identidad. El canal debe ser
el autenticado confiable existente. `CatalogSession` permite inyectar ese canal
sin crear uno; su implementación RuntimeSession usa structured/L400DSPDSP y su
política previa de fallo terminal. El módulo no construye otro RuntimeSession,
consulta env para descubrir rutas, reconecta ni adopta otra identidad.

El objeto preparado no implementa Clone/Serialize y `run(self, ...)` lo consume
en éxito o error. El programa conserva su canal, driver y registros. Drop no
hace una operación de catálogo, cierre de job, cancelación de proceso o RPC de
cleanup. Volver a preparar es una decisión explícita del caller; no es replay.

## Revalidación con el sistema actual

Antes de **cada** presentación y lectura, el wrapper vuelve a consultar el DSPF
por el mismo nombre explícito. L400DSPDSP reutiliza: comando QSYS vigente y *USE,
NSS actual y comparación de grupos de la sesión, biblioteca *USE, objeto *USE y
operación Read, guard si existe y controles de catálogo/namespace existentes.
No sustituye esa política por un allowlist local, un token propio o autoridad
capturada. El plan y el contenido fijados no cambian al recibir otra definición.

Job/UID/perfil diferentes causan OwnerChanged. ID/hash/manifiesto diferentes,
aunque el nuevo objeto sea válido y legible, causan DefinitionChanged. Bibliotecas
actuales/lista de bibliotecas de SessionInfo no son identidad fijada: el DSPF es
explícito y los cambios legítimos de contexto no seleccionan otro archivo.

Antes del staging se validan el layout de los registros, la capacidad de filas y
los IDs distintos y acotados del modelo existente. No se clona un conjunto de
registros inválido antes de ese preflight. D07DD recibe un **staging privado**
de los registros del programa. Después de una
respuesta Enter o Function (incluida CA) se vuelve a revalidar antes de entregarla.
Si falla, se descartan staging y wire: el caller no obtiene una respuesta aceptada
ni copia parcial. Sólo Enter/CF con datos copian al programa tras ese último check.
CA mantiene los registros. Cancel/EOF/Exited no aceptan datos y no hacen otro RPC
final. Errores del driver/componente detienen el flujo sin otra lectura/reintento.

No se mantiene un lock de catálogo a través del driver ni se añade un lease
persistente. Son comprobaciones en fronteras, no vigilancia continua o eliminación
de datos que ya fueron mostrados. La última revalidación observa la autoridad en
ese punto; no impide una revocación posterior. Los efectos de un driver o un
validador ajeno no se revierten: sigue requerido un validador puro. No se abre
una transacción de DB ni se reconstruye historial para sostener el intercambio.

## Mapeo explícito de errores

Respaldo: [status.rs](../../libl400/src/status.rs) define la forma CPF aceptada;
[service/mod.rs](../../libl400/src/service/mod.rs), rama messages/spool de
execute_request_inner, envuelve los errores del handler como **CPF0001** y añade
SessionInfo. [printer.rs](../../libl400/src/service/spool/printer.rs) y
[command_catalog.rs](../../libl400/src/service/command_catalog.rs) aplican la
política vigente. Se leyó su código, no se ejecutó el dispatcher/historiador.

| Origen observado | Resultado local | `Error::cpf()` | Efecto |
| --- | --- | --- | --- |
| Respuesta de comando válida no exitosa | Command con código/mensaje originales | Exactamente el CPF recibido | No UI posterior ni copy-out; no se reclasifica autoridad como CPF2204 |
| Handler rechaza comando, biblioteca, DSPF o contexto NSS en el envelope actual | Command/CPF0001 | CPF0001 | Es el mapping real de esta ruta, no equivalencia general IBM |
| Error I/O del canal | Channel, conservando io::Error | None | No reconexión ni fallback/CPF9898 inventado |
| Versión, estado no canónico, metadata o payload inválidos | Protocol | None | No adopción o normalización silenciosa |
| Job/UID/perfil distintos | OwnerChanged | None | Operación consumida; no nuevo contexto |
| ID/contenido revisado distintos | DefinitionChanged | None | Se requiere nueva revisión explícita, no recompilación/adopción automática |
| Referencia o perfil/binding/plan no admitidos | Configuration/Binding/Exchange con su clase original | None | Preflight sin UI; no CPF0006 por suposición |
| Validación, driver o presupuesto de D07DD | Exchange con el error original | None | Registros intactos, sin disfrazar error local como comando remoto |
| CA/cancel/EOF | Completion distinto según el evento | No error/CPF nuevo | No set_status, finish_program, log o señal de proceso |

El módulo no escribe el CPF global ni la caché FFI. Tampoco usa
command_status/normalize_cpf para convertir un código desconocido en uno genérico.
Una prueba de wire sintético verifica que CPF1234 canónico se conserva; no afirma
que sea un CPF generado por la autoridad del fixture. Los errores reales de ese
handler prueban CPF0001. El mapping de una futura entrada instalada sigue separado.

## Flujo consumidor y evidencia

El fixture crea un DSPF real mediante CRTDSPF desde SRC, con catálogo/cmds/roles
privados y el NSS del peer actual. El adaptador de comando invoca el handler
L400DSPDSP real y añade el mismo envelope/status que la rama actual del servicio.
No invoca execute_request global, filesystem::recover, historial o Worker/CALL.
Las mutaciones de roles/ID/payload durante los eventos son datos del fixture, sin
modificar usuarios, grupos, permisos del host o credenciales. No es multiUID real.

Un programa RPG **interpretado real**, usando sus bindings DDS existentes,
consume el wire autorizado y calcula 9007199254740992.04 desde 9007199254740992.03.
No se presenta como RPG nativo/instalado. Frames/eventos/modelos son reales en
proceso; el driver sustituye sólo la entrada física. Las alteraciones de SessionInfo,
versiones, hashes y estados del envelope se etiquetan como wire sintético.

La secuencia de dos eventos usa 6 consultas: preparación, presentación/lectura
por evento y aceptación final. Las pruebas comprueban denegación inicial y tras
prepare, revocación entre present/read, antes del frame siguiente y después de
leer el reply, cambios de ID/contenido y job/UID/perfil, errores remotos/locales,
CA/cancel/EOF/Drop sin cleanup implícito y Enter con o sin revocación final.

## Calificación focalizada

PASS: 13 pruebas nuevas en `service::spool::display_exchange_tests`, 11
regresiones de `format_bindings/tests/exchange.rs` y 44 comprobaciones del
consumidor C standalone sobre el Session/driver real de D07DD. El consumidor C
regresa el componente afectado; no prueba el canal autenticado instalado.
Clippy estricto pasó para el componente y la biblioteca del runtime; también
`cargo check -p os400-tui --bin os400-tui`, formato y `git diff --check`.

No se ejecutaron el dispatcher global, la suite de historial/F09, Worker/CALL,
main instalado, transporte físico ni la batería ISO/full. Estos resultados
califican el incremento en proceso y no la aceptación instalada del producto.

## Frontera conservada

No hay transporte terminal↔job instalado, opcode RPG EXFMT, contexto ABI nativo
nuevo, activación, mapping CPF instalado, Worker/CALL, writer, pools físicos,
Db2 o cambio de host/seguridad. F09 y sus cinco archivos siguen intactos; no se
reformula su operación ni se ensaya crash/recovery por otra vía. Ninguna URL
denegada se vuelve a consultar. Fuentes y límites de D07DD permanecen vigentes.
No aceptación ISO/full/ARM64/Alpine o DDS/ABI general; futuros Code for IBM i/TN5250
y SLS/TIMI fuera del alcance actual.
