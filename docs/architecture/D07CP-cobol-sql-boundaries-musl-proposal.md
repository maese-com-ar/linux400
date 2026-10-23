# D07CP — límites de sentencia COBOL SQL y propuesta musl agrupada

Se cerró un defecto del perfil existente R09/F07 COBSQL2, sin añadir operaciones
SQL: los comentarios de bloque son separadores, pero el scanner sólo reconocía
`END-EXEC` después de un byte de espacio. Por ejemplo, `select 1/**/end-exec`
no terminaba. La reproducción anterior conserva el error «EXEC SQL requires
END-EXEC»; exactamente la misma entrada se precompila tras la corrección.

El scanner conserva un estado de separación léxica actualizado por espacios y
comentarios. No cambia las consultas, hosts, indicadores ni el terminador RPG
`;`. Conserva comentarios anidados y texto entre comillas sin interpretar su
contenido como terminador. Nombres como `END-EXECUTE`/`END-EXEC_1`/`END-EXEC-NO`
y el texto adyacente a otro token no se aceptan como terminadores. El ejemplo
SELECT/UPDATE usa ahora comentarios contiguos antes de sus dos terminadores;
se compila y ejecuta mediante los puentes reales GnuCOBOL/C existentes.

PASS: **322 Rust** (246 frontend,19 GnuCOBOL/recursos,57 Session),4 pruebas nuevas,
Clippy frontend y fixtures nativas, formato. Antes:1 fallo reproducido; una
expectativa de fixture dejó de retirar DECLARE SECTION tras cambiar el ejemplo,
se corrigió conservando esa sección sin alteraciones y la regresión completa
pasó. No se ocultaron fallos ni se añadieron ignorados. La compilación/control
de flujo GnuCOBOL y el enlace C son reales; **SQL sólo protocolo sintético**.
Sigue la advertencia de libxml: compilado contra212/usando209; XML no calificado,
sin cambios de bibliotecas del host. Rust1.99.1 usado para estas pruebas es el
**GNU anterior**, no la toolchain musl nueva.

## Autorización agrupada pendiente

La [propuesta concreta](../plan/native-musl-qualification-proposal-20261023.json)
sustituye la [sonda metadata-only](../plan/native-musl-next-probe-20261023.json)
como solicitud pendiente. Abarca lanzadores privados, metadata, enlace
self-contained de fixtures propios, inspección ELF y ejecución de sus pruebas,
y revisión del grafo Cargo fijado/offline antes de pruebas de componentes
independientes. Un job y un hilo de tests; hasta2GiB adicionales en `/tmp` y32MiB
en workspace; reservas512/256MiB. Se mide entre componentes y no se inicia otro
si no entra. No se afirma imponer límites de memoria/cgroup al host ni se usan
señales para imponer un tiempo de ejecución.

No se ejecutó esta propuesta, ningún compilador/linker nuevo ni una tercera
invocación de la toolchain musl. Sigue vigente sólo la aprobación ya cumplida
para ensamblar y ejecutar los dos comandos de versión de D07CO. Los archivos,
hashes, firmas y links privados se conservan; no se instala software del sistema.

F09 y sus cinco archivos/ensayos, equivalentes de la operación denegada,
instalación/activación administrativa, catálogo/CALL/worker/ELF instalado,
auditoría/historial interactivos y lecturas denegadas quedan **fuera** de esta
solicitud. No son alternativas para calificar la toolchain. Las acciones antes
denegadas no se reintentan; instalación/accesos adicionales carecen de aprobación.

## Frontera de desarrollo y aceptación

La corrección completa un caso válido del contrato COBSQL2 ya declarado; no
cierra R09 general. La siguiente calificación independiente útil es compilar y
enlazar ese desarrollo con la toolchain musl real mediante la propuesta anterior.
PDM/SEU/CALL instalado sigue separado por su grafo de ejecución excluido. PF/LF
tipado/atomicidad e ILE general requieren contratos aún no definidos; DDS
condicionado/fijo tradicional mantiene fuentes detalladas denegadas. No se
inventaron tipos, almacenamiento ni otra ruta de recuperación.

Db2 es objetivo pendiente, PostgreSQL soporte actual; no motor real nuevo,
rootfs/ARM64/ISO/full, aceptación instalada ni release aprobados por estas pruebas.
Code for IBM i/TN5250 futuros y SLS/TIMI continúan fuera. Sólo Cloud, misma WIP y
PR17 draft/develop, sin modificar el PR, merge/tags/Actions/despliegue o backups.
