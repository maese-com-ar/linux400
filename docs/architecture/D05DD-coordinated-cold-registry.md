# D05DD — candidato en frío del registro y sus sidecars

27/10/2026. R02/R05/F05. Desarrollo sobre `56efe90c0ea8519761befa6131e86d9d6efc8964`.
Completa el componente coordinado state/sessions/pools que faltaba en
[D05DB](D05DB-qualified-job-registry.md). No activa el formato17 ni completa
la migración instalada del scheduler. No es una vista administrativa nueva.

## Flujo implementado

`registry::cohort::Candidate::convert` recibe los tres documentos completos como
strings JSON y la identidad de directorio esperada (`domain`, device, inode).
Usa Snapshot/Registry y los codecs/validadores tipados de sesiones y pools del
producto. El validador de sesiones se separó de su envoltorio de filesystem;
el envoltorio conserva su comprobación de directorio antes de usarlo.

Primero valida versión/esquema/capacidad y miembros JSON únicos de cada entrada.
El registro conserva además el rechazo de claves numéricas ambiguas. Se validan
las sesiones contra número/contexto/cola/estado del job, y rutas/membresías de
pools contra las asociaciones exactas y OBJID admitidos del registro. Domain de
pools y device/inode de sesiones deben coincidir con el directorio proporcionado.
Ninguno de esos números o strings acredita origen, autorización o quiescencia.

Sólo después produce state17, sesiones1/2 y pools1 coordinados. Convierte las
referencias bare16 a QSYS/nombre según el contrato ya acordado; no busca LIBL,
pliega nombres, reasigna OBJID o adopta reemplazos. Un conjunto17 ya calificado
conserva APPA/WORK y APPB/WORK independientes y es idempotente. Pools se serializan
por su orden canónico existente; se conservan semánticamente políticas, revisión,
generaciones, topología, membresías y contexto. Sessions conservan versión,
IDs, database_context (incluida su ausencia legacy), device e inode. Jobs conservan
comandos/contextos/resultados y recibos de proceso como datos, sin observar PIDs.

Todos los stores se validan antes y después de transformar las referencias.
Starting/Running/RunningHeld/Ending e Interrupted no reconocido impiden generar
el candidato conforme a `Registry::encode_cold`; no se altera su estado para
hacerlos pasar. Cada documento mantiene el límite16MiB. No se infiere un sidecar
vacío al faltar una entrada. Se calculan digests SHA256 de entradas exactas y
salidas canónicas para comparación; no son firma, procedencia, admisión ni trust.

## Consumidor real

`l400-job-registry --cold-candidate < input.json > candidate.json` usa ese mismo
componente. El envelope contiene `directory` y los tres campos string
`scheduler`, `sessions`, `pools`. Sólo lee stdin y escribe stdout una vez terminada
la validación completa y serialización; los errores de validación salen por
stderr con rc2 y stdout vacío. Un error del dispositivo stdout todavía puede
dejar un stream truncado: el consumidor debe comprobar status y JSON completo.
No acepta rutas de entrada/salida, abre Scheduler, adquiere locks de stores ni
escribe archivos. `--help` informa el contrato y sus límites; otros argumentos
fallan antes de leer el contenido. El envelope también está acotado.

El resultado es un candidato de datos para el dueño offline, no un instalador ni
un artefacto que el runtime adopte. Conservar el input original completo es parte
del procedimiento. La identidad de directorio no se retargetea a otro destino.
No incluye una promesa de consistencia física de una captura tomada en vivo.

## Alcance y aceptación separados

Las pruebas usan documentos sintéticos de jobs, sesiones y pools; las asociaciones,
validadores, conversión y herramienta ejecutadas son código real. Incluyen un
consumidor Registry→JobQueueView→tabla→decoder y presupuesto calificado, sin
transporte ni ejecución de jobs. Se conservan cursores de calendario, políticas,
reservas y recibos sintéticos existentes, sin ejecutar sus comandos.

Todavía falta coordinar definiciones JOBD/routing catalogadas, sus revisiones y
bindings externos de logs/otros sidecars, y conectar escritores/servicios para
el namespace calificado. El candidato de tres componentes no afirma cubrirlos.
El scheduler instalado mantiene16 y rechaza17 antes de su apertura operacional;
no se cambió su lector/writer, recuperación ni selección. No se migraron stores.

Context2 sigue necesitando adaptación de callbacks COBOL al presupuesto y A3/E2
del grafo y su set de builds revisado; el préstamo aislado anterior no basta para
registrar punteros o autorizaciones a partir de descriptores. No se implementó
un atajo a esa unión en esta tanda.

Referencia semántica existente: [D05DB](D05DB-qualified-job-registry.md) y nombres
calificados/objetos de R02/R05 del [plan](../plan/implementation_plan.md). El formato
17 y este envelope son contratos locales Linux/400; no son formatos de migración
o compatibilidad de IBM i. Se preserva su criterio de biblioteca/objeto e identidad.
No se buscaron de nuevo fuentes denegadas ni se inventaron reglas DDS/PTF.

F09/cinco archivos, AUTL, runtime instalado, Worker/CALL, motor real/Db2, host,
cgroups, servicios, credenciales, permisos y dependencias permanecen fuera. No
instalación, aceptación ISO/ARM64/musl/XML ni funciones futuras por estos ensayos.

## Verificación del cierre

PASS:20 pruebas Rust (cinco nuevas),13 controles de CLI real, Clippy estricto
core/tests/bin y formato focalizado. [Recibo](../plan/d05dd-registry-evidence-20261027.json).
Los primeros dos fallos fueron expectativas de fixture (orden canónico y routing
copiado); el intento de usar un helper Response privado fue corregido en tests.
No se ocultaron ni reintentaron operaciones denegadas. La suite elegida incluye
el rechazo previo de Scheduler::open sobre un documento17 sintético antes de
recuperación/creación de sidecars; no abre una instalación o scheduler operativo.

Reproducción offline con las herramientas existentes:

```sh
cargo test --offline --locked -p l400 --lib --features native-cobol-record-tests,native-rpg-record-program-tests,native-service-resource-cobol-image-tests -- --test-threads=1 scheduler::registry:: service::job_queue_view::tests:: service::job_queue_budget_view::tests::
cargo build --offline --locked -p l400 --bin l400-job-registry
python3 scripts/test/test_job_registry_cold.py --binary <target>/debug/l400-job-registry --evidence <directorio-nuevo>
```

El script versionado usa `libl400/tests/fixtures/job-registry-cohort.json`, sólo
datos propios sintéticos; los comandos y PIDs que contiene nunca se ejecutan.
La CLI se prueba desde un directorio temporal privado y debe dejarlo vacío.
No suite global, aceptación instalada, enforcement físico o motor real por estos
resultados. Presupuesto:8MiB workspace/640MiB tmp, reservas256MiB/1GiB.
