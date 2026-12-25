# D07EM — CLI de recursos C/RPG/COBOL del perfil3

## Desarrollo cerrado

`srv400c resources` mantiene la interfaz C existente y selecciona el productor
por el campo `language` de la Config (`c`, `rpg`, `cobol`). No hay un nuevo modo
instalado ni un flag de lenguaje que retague un paquete. Los cinco comandos son
comunes: check-config, compile, inspect, build-image, inspect-image.

`compiler::service::resources::tool` concentra el despacho tipado y las
expectativas. El productor COBOL añade compile_config; la API anterior compile
con ruta de configuración delega en ella sin cambiar el formato. No se escriben
configs en padres ajenos al workspace. Todos los comandos son de artefactos:
sin catálogo/xattrs, Approval de ejecución, loader, SQL, DSPF o job instalado.

| Comando | Validación y herramientas | Resultado observable |
| --- | --- | --- |
| check-config | Config concreta deny_unknown_fields, versiones/target/recursos/contratos | JSON, sin compilador |
| compile | C: includes; COBOL: cobc explícito/includes; RPG: Rustc y frontend/hash/deps exactos | Paquete canónico en destino nuevo |
| inspect | Decoder estructural por formato; Config esperada opcional y exacta | JSON, sin compilador/carga |
| build-image | Paquete contra Config esperada antes del constructor; sólo RPG requiere herramientas Rust | Imagen bundle nueva, no cargada |
| inspect-image | Config obligatoria y exacta; framing/hashes/ELF/contratos completos | JSON, sin compilador/carga |

Los informes comparten language/kind/native_abi=3, hashes y flags explícitos de
no ejecución/resolución/procedencia. El informe C conserva sus campos. En RPG el
paquete sigue siendo un ET_REL con constructores Rust internos: su campo
C_ABI3_entry=false se conserva; la entrada C se construye en build-image.
El módulo nunca se declara ejecutado por emitirlo o inspeccionarlo.

La publicación reutiliza el staging privado existente: escritura0600, sync,
hard_link a nombre nuevo y sync del directorio. Archivos/enlaces existentes no
se reemplazan; errores de construcción no publican destino parcial. Un error de
sync posterior a publicar conserva la advertencia existente de inspeccionar el
destino. No se promete revertir efectos externos de código arbitrario: aquí sólo
se ejecutan compiladores disponibles con fuentes propias revisadas.

Firmas/alias/tipos RPG se contrastan con el frontend antes de Rustc. COBOL valida
frames/módulos declarados y símbolos fuertes; la ABI/linkage del fuente IS INITIAL
sigue siendo una asociación revisada, no prueba de seguridad de COBOL arbitrario.
Hashes, Config o un informe de inspección no crean Approval para ejecutar código.

## Uso reproducible con herramientas existentes

Las Config y fuentes propias se trazan en
[scripts/test/fixtures/resource_cli](../../scripts/test/fixtures/resource_cli/README.md).
Sus pins/IDs son sintéticos; las herramientas de construcción no los resuelven.

```sh
srv400c resources check-config --config rpg.json
srv400c resources compile --input own.rpgle --config rpg.json --output own.pkg \
  --rustc /ruta/rustc --frontend-rlib /ruta/frontend-unwind.rlib \
  --frontend-dependencies /ruta/deps --frontend-sha256 SHA256_EXACTO
srv400c resources build-image --input own.pkg --config rpg.json --output own.image \
  --rustc /ruta/rustc --frontend-rlib /ruta/frontend-unwind.rlib \
  --frontend-dependencies /ruta/deps --frontend-sha256 SHA256_EXACTO
srv400c resources inspect-image --input own.image --config rpg.json
srv400c resources compile --input own.cob --config cobol.json --output cobol.pkg \
  --cobc /ruta/existente/cobc
srv400c resources build-image --input cobol.pkg --config cobol.json --output cobol.image
```

El frontend RPG debe ser el rlib **panic=unwind** compatible, seleccionado del
compiler-artifact de `cargo test --no-run --message-format=json` del perfil
correspondiente. El frontend de cargo build usa panic=abort en este repositorio:
no es intercambiable; el linker lo rechaza. No elegir la variante más nueva ni
por orden de directorio. Rustc/rlib/hash/dependencies deben coincidir con los del
paquete al construir la imagen. COBOL usa GnuCOBOL3.2.0 ya disponible y su
COB_CONFIG_DIR/COB_CFLAGS existentes; no descargas ni instalaciones.

## Calificación de este bloque

31 pruebas distintas PASS:9 casos de comandos RPG/COBOL reales,13 C existentes,
4 parsers y5 paquetes.10 son nuevos (9 Python y1 parser). Dos preparadores de
fixtures basales permanecen ignored. Clippy estricto de biblioteca/bin/tests,
formato focalizado y compilación TUI PASS. No se cuentan builds, casos de setup,
compilaciones ni iteraciones como nuevas pruebas.

La matriz construye paquetes/imágenes con fuentes propias, comprueba hashes y
Config, inspecciona con PATH vacío, rechaza formatos cruzados/corrupción,
herramientas/firmas/pins/recursos incompatibles, conserva archivos/enlaces y
verifica que no quedan stagings tras errores. Los flags de ejecutar/instalar/
activar/cargar siguen sin existir. No xattrs Linux/400 en los artefactos.

Fallos iniciales de setup: Path.parent tratado como función; luego frontend
panic=abort seleccionado del build binario. Corregidos con propiedad Path.parent
y compiler-artifact unwind de cargo test, y ayuda explícita. El segundo fallo
ocurrió al enlazar, sin publicar imagen. La matriz final9/9PASS. No fue un fallo
de autorización ni requirió cambiar herramientas o configuración del host.

No se cargaron imágenes en esta tanda. La ejecución aislada de C/RPG/COBOL está
calificada por D07EI/D07EK/D07EL, como evidencia anterior separada. No se repitió
ni se presenta la inspección de CLI como aquella ejecución. ABI2 permanece
separada; la matriz C ejecuta también construcción/inspección ABI2 existente.

## Contrato pendiente del host instalado: código y aceptación separados

### JobSession ↔ Scope y sesión del caller

El [JobSession](../../libl400/src/data/session.rs) actual es un puerto interno
Send del motor, guardado en service::Session.database y creado con UID/job del
canal autenticado. No es l400_sql_session::Session<D> y no implementa Driver.
[Scope::new](../../libl400/src/service/activation/binder/imports/resources.rs)
recibe una referencia mutable a la Session del caller, el mismo Owner/Job del
Binder y un DisplayLoan con sesión/UID/perfil idénticos. Scope no autentica un
Driver arbitrario ni abre un motor.

El contrato a implementar conserva una Session de recursos por contexto caller,
prestada a todas sus entradas/callees, sin recrearla por invocación. Owner sale de
las partes autenticadas existentes, no del JSON CLI. Debe mantener los scopes de
SQL/cursor y su generación; Unknown no se reinicia por crear otro adaptador.
COMMIT/ROLLBACK explícitos de caller o callee siguen compartiendo ese ámbito;
retorno/error/revocación no causan acciones automáticas, replay o compensación.

[JobDriver/Transport](../../libl400/src/embedded_sql/driver.rs) y RUNSQL BIND ya
alcanzan el JobSession autenticado por el canal heredado, sin socket/conexión
nueva. Un adaptador en proceso puede prestar ese mismo puerto. Debe conservar
identidad, biblioteca actual, scope y estado de Envelope, sin emitir commands de
texto para fingir operaciones tipadas. El driver actual fija BACKEND
PostgreSQL/job y placeholders PostgreSQL; **no es un driver neutral ni Db2**.
El puente debe despachar el driver del motor ya configurado y rechazar uno no
soportado, sin elegir PG como reemplazo de Db2. Db2 sigue objetivo pendiente.

Falta código de propiedad/lifetime del contexto caller y su adaptador de motor,
no sólo autorización para una prueba. Se puede escribir/revisar y probar con
Transport/Driver sintéticos sin abrir un motor ni ejecutar el JobSession real.
El root puede construir su facade una vez sobre su canal existente; las entradas
de servicio reciben el préstamo de esa facade. El camino de entrada/root y la
asociación al job deben ser explícitos, sin contextos globales o reconstrucción
por callee. Los snapshots de Session de writers no deben adquirir residencia
nativa ni transferir leases libcob entre threads.

### Configuración, registro y admisión de código

El [catálogo de servicios](../../libl400/src/service/service_program.rs) reconoce
hoy Construction::Package del formato estático y Binding SRVIMG existente; no
admite por inferencia las familias de recursos3. Faltan decoders/manifest y
adaptación de registro para esos formatos, con expectativa completa de lenguaje,
ABI/target, OBJID/versión, hashes, firmas, pins y Requirements. No retag de ABI2,
no cambios de autoridades/AUTL ni formatos instalados implícitos.

Falta una residencia/registry de host que conserve los carriers de C/RPG/COBOL,
las importaciones y Scope. El mixed existente usa marcadores/contexto ABI2 y no
acredita esa composición ABI3. Las APIs nuevas por lenguaje no lo completan
solas. Deben conservar A3/E2, presupuesto, lifecycle y thread de libcob; las
mutaciones de catálogo no cambian silenciosamente una versión ya fijada.

Esto permite desarrollo puro de decoder/plan/registro y composición con fixtures
propios, sin instalar o activar. El loader requiere además Approval de procedencia
revisada: no se puede implementar su obtención como `hash correcto ⇒ trusted` o
un booleano del cliente. Falta integrar la procedencia admitida del toolchain/host
con ese parámetro opaco, usando los controles existentes. Si requiere una política
nueva, deberá delimitarse antes de implementarla; CLI no crea tal política.

### Terminal ↔ job

[CatalogedExchange](../../libl400/src/display_exchange.rs) ya comprueba snapshot y
ownership DSPF. [DSPF1](../../libl400/src/display_transport.rs) ya implementa
JobTransport/TerminalTransport sobre Read+Write, Route(job,operation), secuencias,
Present/Input/Closed y cierre Accepted/Cancelled/EndOfInput/Failed. Route es
correlación, no credencial; el canal debe pertenecer al job autenticado.

Falta conectarlo al host y al frontend terminal reales: seleccionar/prestar el
canal actual, asignar operación nueva sin reconnect, mantener ownership del
DisplayLoan, validar eventos antes de aceptar CF y distinguir CA/cancelación,
propagar cierre/error una sola vez. No duplicar el codec ni convertir un nuevo
socket/historial en alternativa al circuito excluido. Los adaptadores y máquinas
de estado se pueden escribir/revisar con flujos finitos en memoria; espera humana,
suspensión y su enlace al worker son aceptación instalada aún no ejecutada.

### Pruebas excluidas, no ausencia automática de implementación

No se ejecuta aquí JobSession real, Worker/CALL instalado, registro/activación
instalada, canal humano, F09/historial/recuperación o equivalentes, Db2/motor real,
ISO/full/ARM64/musl/XML o TUI completo. Esos límites no impiden desarrollar los
puertos/registros/adaptadores independientes descritos, pero no autorizan a
probarlos por rutas alternativas ni a reconstruir la denegación F09 desconocida.
Los cinco archivos F09, únicos, base y cadena se conservan. No red/credenciales,
servicios, permisos o seguridad nuevos; SLS/TIMI excluidos y Code for IBM i/TN5250
siguen futuros. Formato global no aprobado; no reformateo ajeno.
