# D07FH — entrada Context2 COBOL sobre el caller retenido

R07/R08/R09, continuación del constructor [D07FG](D07FG-cobol-context-construction.md).
Se implementa selección y entrada **en proceso** de COBRECSQL1, sin otra sesión,
loader, comando, conexión, autoridad o dispatcher instalado. ABI1 SQL-only/
COBREC1, ABI2 de servicios y carriers ABI3 permanecen separados.

## Descriptor, propiedad y ejecución

`service::compile::CobolContext2::select` recibe el Session existente, referencia
permanente/OBJID del módulo, Program preparado por el embedding y préstamo del
Runtime libcob vivo. Reutiliza captura/autoridades existentes: `*MODULE/CBL`,
archivo regular acotado sin setid/hardlinks, manifiesto CRTCBLMOD y checksum.
El descriptor debe declarar Context2 ABI2 y coincidir en entrada, contrato completo
fuente+config y configuración canónica con el Program suministrado. Se fijan
también descriptor entero por su digest existente, bytes, OBJID, metadata/inode/
ctime y ownership. La selección pertenece al job, peer, identidad, QTEMP y
namespace del Session; se consulta la identidad actual, sin datos de autoridad
aportados por el cliente. El objeto compilado no adquiere una dependencia de sus
fuentes vivas ni exige permisos de compilación en cada ejecución.

`unsafe invoke_linked` exige una función **propia ya enlazada y revisada**,
correspondiente al objeto exacto. El embedding conserva la obligación de revisar
fuentes/productor/objeto/dependencias, ABI, lifetimes/spans y ejecución síncrona
en el hilo del Runtime, sin retención, reentrada, aliasing, unwind o usuarios
libcob no coordinados. Un puntero no se obtiene ni certifica desde el descriptor,
hashes, flags o bytes del catálogo. Este API interno no sustituye revisión,
admisión ni autoridad del programa; no inventa una Approval.

El flujo es `Runtime::run` → **Job::with_sql** → `cobol_records::with_combined` →
función GnuCOBOL propia. Presta la fachada retenida tanto para L400RCD como para
SQL, conservando archivos, miembros, cursores, locks y TX. El Runtime permanece
prestado y su guard impide reentrada al mismo módulo o uso después de cierre.
Select/invoke no inicializan/adoptan libcob, y Drop no hace tidy.

El resultado utiliza la confirmación lógica del puente, no sólo el entero que
GnuCOBOL IS INITIAL puede borrar al salir. Confirmación ausente/no cero o fallo
fatal no produce éxito. El report válido conserva retorno nativo, SQL y handles.
Un fallo que alcanzó al caller invalida la selección, sin reejecución automática.
La revisión A3 al devolver retiene el report completo si cambió job, catálogo,
ownership o cancelación, sin deshacer efectos ni COMMIT explícitos anteriores.
Unknown permanece en la fachada/health del caller. No hay reconexión, replay,
COMMIT/ROLLBACK, cierre de recursos o compensación al retornar o cerrar la
selección. `close` sólo impide nuevas entradas; el dueño cierra Runtime explícitamente.

## Ejecución nativa y regresión

Se usaron SCANSQL y EDITSQL propios de D07FF. `build.rs` conserva los paths de
los **mismos module.o enlazados al binario de prueba**, producidos por GnuCOBOL 3.2
y sus bridges. Se copian esos bytes al catálogo temporal y se construye el
descriptor desde snapshots auténticos de miembros propios/cuenta real. No se
cargan bytes del catálogo ni se ejecuta Toolchain::run/execute.

La fixture adapta el backend finito previo a `data::JobSession`; Job/JobDriver/
Server/Session y GnuCOBOL son reales. SQL/almacenamiento/locks/recibos son
**sintéticos**. Las operaciones de CALL, catálogo instalado, copia y autoridad
fallan expresamente en ese puerto. No se simulan resultados de los programas.

Cinco casos nuevos comprueban:

1. Ambos programas y retorno lógico 0, SQL antes/después, una sola petición Status
   para crear la fachada y sólo TX explícitas escritas en sus fuentes.
2. Descriptor modificado, ownership faltante, reemplazo con iguales bytes y OBJID
   diferente rechazados antes de prestar SQL o entrar en COBOL.
3. Contrato/programa distinto, Session extranjero y cancelación cooperativa sin
   Status/SQL ni adopción de otro job.
4. Cancelación SQL, tipo inválido y recibo Unknown con error lógico explícito,
   repetición impedida y ningún cleanup/replay. Unknown conserva la escritura
   sintética previa y el caller no puede obtener otra fachada usable.
5. Ownership cambiado durante SQL: se retiene el report después de retornar,
   permanece el efecto ya confirmado por el programa y no se repite el intento.

La primera fixture no tenía `.catalog-pending` y fue rechazada. Se creó únicamente
el directorio privado vacío requerido, sin recovery/historial ni relajar el gate.
La aserción inicial dejó Runtime abandonado/Busy para los demás casos del mismo
proceso, según su cuarentena; el siguiente ensayo completo pasó. Se corrigieron
también errores de API/visibilidad del harness sin ampliar privacidad del Session.

Regresión: 105 casos únicos de COBOL/contexto/descriptores y recursos. Pasaron 104
inicialmente; el fallo restante era el path del frontend RPG omitido en el harness
de embedding. Se verificó el SHA del artefacto Cargo ya calificado, se configuró
explícitamente y pasó ese único caso, sin repetir los 104 no afectados. Los cinco
nuevos están incluidos; no se suman repeticiones ni se declara suite global.

```sh
cargo test --offline --locked -p l400 --lib --features native-cobol-record-tests,native-rpg-record-program-tests,native-service-resource-cobol-image-tests -- --test-threads=1 cobol_records::tests:: service::compile::modules:: service::activation::binder::imports::resources::
```

Usar el ambiente GNU/GnuCOBOL existente de D07FG/EW, `L400_COB400C` actual y
`L400_RESOURCE_RPG_FRONTEND` fijado por artefacto Cargo y digest. La evidencia local
conserva fallos iniciales y resultados corregidos. El aviso libcob/libxml212/209
sigue visible; XML NOT_RUN. Clippy estricto de biblioteca/tests con el perfil nativo, formato focalizado y
compilación estática de os400-tui PASS. No hay bibliotecas nuevas ni cambios del host.

## Frontera instalada

El API está en código de producción y se compila con core/consola; los tests usan
ese mismo selector y entrada. **No se registró ni activó** una ruta que convierta
cualquier módulo en llamada nativa. Sigue faltando la unión del perfil al conjunto
concreto de entradas propias revisadas/provistas del embedding de destino y su
selección desde la entrada instalada bajo las puertas vigentes. No basta el
descriptor para obtener un puntero ni se crea un dispatcher alternativo.
Worker/CALL/JobSession instalados, publicación/instalación, F09, espera humana y
motor real/Db2/SDK siguen excluidos. Desarrollo aislado y aceptación son distintos.

Se conserva la semántica ya contrastada en [D07ED](D07ED-borrowed-caller-resources.md)
y [D07FF](D07FF-cobol-shared-sql-records.md): recursos del caller y TX explícitas
caller/callee, sin COMMIT exclusivo de la raíz. No COBOL/ILE general, SLS/TIMI
ni funcionalidades futuras diferidas por este bloque.
