# D07FI — Context2 COBOL en el grafo de recursos prestados

27/10/2026, sobre `675601c4b8882ddf7b85fd8c79c5684de17c57da`. R07/R08/R09/F07.
Conecta el perfil COBRECSQL1 existente con el proveedor revisado, la admisión y
el lifecycle del host. No instala ni activa una integración. No es otro CALL,
un loader, una conexión o una ruta alternativa de recuperación/historial.

## Recorrido de código

`Candidate::linked_context2` → `ReviewedServices`/`ScopedReviews` →
`ReviewedEmbedding` → admisión existente → provisión/Registration →
Host/JobLoan → aplicación resource3 → Graph → instancia COBOL → Context2 →
callbacks tipados del Context → **la misma Session del caller**.

La entrada de aplicación instalada ya usa ese Job/proveedor/Registration; esta
variante queda conectada allí en código. Las pruebas llaman esos componentes
en proceso, no arrancan `serve_connection`, Worker, CALL/main instalados o una
base real. No se introduce un dispatcher que evite las puertas existentes.

La aplicación de prueba es un caller Rust con imports completos fijados a SCANSQL
y EDITSQL. Cada módulo GnuCOBOL ejecuta su cuerpo real: cursores SQL, NULL, lecturas,
escrituras, rewrite y controles explícitos de compromiso. Se resuelve el grafo
completo antes de la primera entrada. No se cambia silenciosamente de grafo/root
ni se reconstruye el caller para llamar otro módulo. El mismo caller conserva
una sola fachada/STATUS; el callee SCAN confirma su BEGIN previo, y EDIT pide sus
propios BEGIN/ROLLBACK/COMMIT sobre ese ámbito. No hay COMMIT reservado a la raíz.

Semántica ya acordada y fuentes IBM: [D07ED](D07ED-borrowed-caller-resources.md)
(grupo caller/recursos prestados y compromiso compartido),
[D07EP](D07EP-own-service-admission.md) (revisión/admisión/ejecución separadas)
y [D07FH](D07FH-cobol-context-entry.md) (Context2 y retorno lógico). Los nombres,
framing y ABI aquí son locales; no se atribuye ABI/ILE IBM general.

## Identidad, revisión y lifecycle

El constructor es **unsafe** porque el embedding de confianza debe revisar la
función propia enlazada, su fuente, objeto/producer, dependencias y bridges como
un build exacto. El payload incluye bytes de ese build y el contrato/config,
con longitudes explícitas. Un digest no prueba que un puntero implemente esos
bytes: esa asociación y las obligaciones de memoria siguen siendo una obligación
explícita de la revisión. Ni manifest/hash/firma, bool del cliente, búsqueda de
símbolos o configuración serializada producen el valor opaco `Linked`.

`Linked` sólo entra mediante el constructor revisado; la variante privada del
Candidate conserva esa obligación al provisionarse otra vez. El contrato
valida descriptor, ABI2 de COBRECSQL1, programa SQL y firma completa. El perfil
finito admite un export sin parámetros con resultado INT16 y nombre de adaptador
`own_context2_<entry-en-minúsculas>` bajo las reglas existentes de símbolo C.
El símbolo es la identidad nominal del adaptador enlazado, no un lookup del
PROGRAM-ID ni una promesa de exponerlo por dlsym. Parámetros generales, COBREC1 o
ABI anteriores no se reinterpretan. Un retorno lógico no exitoso falla, aun si
GnuCOBOL INITIAL dejó RETURN-CODE nativo en cero.

El Runtime retenido debe ser **el mismo Core/generación/hilo** que revisó el
Candidate; provisión sin ese dueño falla. Cada residencia obtiene una Lease y
usa el guard de módulo existente para impedir reentrada. PROGRAM-ID IS INITIAL
es requerido por el frontend actual: no hay WORKING-STORAGE ambiente compartido
por jobs. El estado de binding/handles y el fallo sticky son privados del job/
versión. Todas las personas y recursos siguen pasando los derechos existentes;
no se crea autoridad, se adoptan privilegios o se modifica la política del host.

La disposición descarta sólo metadata/Lease Rust, sin SQL o C en Drop. El embedding
cierra explícitamente libcob después de disponer los estados; las funciones y
sus dependencias enlazadas siguen residentes. No se promete descarga, tidy
implícito, reinicialización tras fallo, compensación o replay.

## SQL, registros y aceptación

`sql_session::ProgramPort` y `ProgramBinding` prestan un puerto tipado y conservan
nombres declarados→handles opacos. El dispatcher de instrucciones también es el
usado por el Embedded anterior sobre Session; éste mantiene su comportamiento.
`cobol::record_step` comparte la frontera de buffers COBSQL2 entre ambos caminos.
No hay un Driver nuevo o mutable escape hatch que pueda cambiar la conexión.

Cada operación de registro, SQL, cursor y control transaccional usa el Context
existente: presupuesto compartido, requisito SQL declarado, ownership, A3/E2 y
salud del recurso antes/después. También se observa el estado de transacción
actual. Los aliases terminados/ajenos no se adoptan ni reabren. Los handles que
siguen vivos permanecen del caller; RETURN/Drop no hacen CLOSE/COMMIT/ROLLBACK.
El binding nativo conserva su mapa, incluso si debe devolver un fallo.

La entrega de HostFrame/buffer está staged: si falla una aceptación tardía no
copia datos, aunque el motor ya haya procesado una operación. Guardar la respuesta
no revierte esos efectos. El error SQL tipado original se conserva cuando falla
además una observación posterior. Una aceptación de guardia indeterminada no
inventa SQLSTATE/CPF ni afirma NotSent; se informa localmente y se bloquea la
instancia. Cancelación cooperativa usa el contrato57014 existente, se observa
antes de entrar, en callbacks y al retornar, y conserva la diferencia entre
petición no enviada y operación ya reconocida. No interrumpe código nativo ni
manda señales. Tras fallo/resultado incierto no se recrea el estado ni repite el
módulo al restaurar presupuesto/derechos o terminar el scope de cancelación.

Un record handle retenido o un retorno lógico fallido se entrega como diagnóstico
sin éxito artificial; el caller conserva los efectos y debe decidir sus acciones
explícitas. SQLSTATE, origen y efecto no se convierten en una equivalencia CPF
no respaldada. La admisión administrativa de objetos usa el proveedor y las
autoridades existentes; no autentica la seguridad de memoria del código unsafe.

## Evidencia y frontera

Pruebas nuevas ejecutan SCANSQL/EDITSQL exactos enlazados por build.rs desde fuentes
propias, con GnuCOBOL3.2/libcob reales. Root/catalog/xattrs, objeto y eventos son
sintéticos privados; el puerto SQL/almacenamiento/locks/recibos es sintético, no
PostgreSQL o Db2 real. El cuerpo COBOL no se reemplaza por el resultado de un mock.

Casos: dos módulos vía revisión→admisión→grafo y caller único; rechazo de firma/
Runtime ausente, reemplazo de OBJID y binding de otro job; cancelación SQL y
cooperativa antes/después del efecto; resultado incierto/tipo inválido; A3 tardía;
presupuesto agotado tras OPEN sin FETCH/replay/rollback. Tests SQL adicionales
verifican copy-out retenido después de FETCH reconocido y la no adopción de
cursores ajenos/terminados. Los fallos iniciales de construcción de fixtures
(símbolo reservado y root incompleto) permanecen en evidencia; no se relajan gates.

No se cierra el lenguaje COBOL general ni el enlace automático de un *MODULE
arbitrario del catálogo. El embedding debe aportar funciones/builds **propios
revisados** y admisión explícita; compilar un módulo no lo vuelve ejecutable.
El selector directo D07FH y sus permisos de *MODULE siguen separados del servicio
ya enlazado. SQLPREFIX/run_v1 ABI1, servicios ABI2 y resource3 siguen separados.

La provisión/buildset del destino y aceptación instalada permanecen pendientes:
JobSession/Worker/CALL/main instalados, transporte humano, motor real/Db2/SDK,
F09/historial/crash/recovery, host/cgroups, instalación/ISO/ARM64/musl/XML no se
ensayan ni reformulan. El aviso libxml212/209 se conserva; XML NOT_RUN. Fuentes403
no reintentadas; sin dependencias nuevas, credenciales o cambios de seguridad.

## Calificación del corte

**210 pruebas Rust PASS**:148 core en un único proceso con las features nativas
combinadas y62 del paquete Session SQL completo/default. Nueve casos nuevos
(siete de grafo nativo, dos del puerto SQL); cero fallos finales/ignorados en esas
selecciones. [Recibo con comandos, hashes y los148 nombres exactos](../plan/d07fi-context2-evidence-20261027.json).
Clippy estricto core/tests y Session/all-targets PASS; check TUI/default PASS.
Los errores iniciales se conservan, incluido un descriptor de fixture fuera de
las reglas existentes y una aplicación que debía declarar sus dos imports antes
de entrar al grafo. Se corrigieron consumidores/metadata, sin relajar gates.
Formato focalizado, sin fmt global. Un job/hilo, offline/locked, caché y herramientas
existentes. Presupuesto12MiB workspace/768MiB tmp, reservas256MiB/1GiB. Base y37
piezas previas/.a.gz/F09/únicos se preservan; un delta fuente nuevo al cerrar,
con reconstrucción independiente, no un backup nuevo de runtime o historial.

```sh
cargo test --offline --locked --manifest-path sql_session/Cargo.toml -- --test-threads=1
cargo test --offline --locked -p l400 --lib --features native-cobol-record-tests,native-rpg-record-program-tests,native-service-resource-cobol-image-tests -- --test-threads=1 rpg_records::tests:: cobol_records::tests:: service::compile::modules:: service::compile::cobol_records::tests:: service::own_services::preliminary::tests:: service::activation::binder::imports::resources::
```

No se suman210 a los974 históricos como una calificación de versión. El perfil
enlazado queda implementado y probado en proceso; builds/revisión/admisión del
destino y aceptación instalada siguen siendo puertas separadas.
