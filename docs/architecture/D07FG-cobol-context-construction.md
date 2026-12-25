# D07FG — construcción catalogada de módulos COBRECSQL1

## Frontera y recorrido

Este bloque cierra la preparación autenticada de fuente/configuración y el
registro de construcción que faltaban en [D07FF](D07FF-cobol-shared-sql-records.md).
No implementa una nueva entrada de ejecución ni una segunda sesión SQL.

El punto de llamada real es `service/compile.rs::Toolchain::execute_inner` para
`CRTCBLMOD`. Reutiliza el catálogo de comandos, la identidad del Session del
servicio, las autoridades de biblioteca/objeto y el lector de miembros existentes.
`RCDSRCFILE(LIB/SRC)` y `RCDSRCMBR(MEMBER)` seleccionan explícitamente una
configuración **COBRECSQL1**. El snapshot se valida con el productor real, se pasa
como `--record-config records.json` junto con `--module`, y se revalida antes de
entregar diagnósticos navegables y antes de publicar mediante la ruta existente.
No se introduce otro dispatcher, una publicación alternativa o una Approval.

Ejemplo del contrato de comando (no ejecutado instalado):

```text
CRTCBLMOD MODULE(APP/SCANSQL) SRCFILE(APP/SRC) SRCMBR(SCANSQL)
          RCDSRCFILE(APP/SRC) RCDSRCMBR(SETUP) SRCFMT(*FREE)
```

No se admite `CRTCBLPGM` para este perfil, fuente fija, SQLPREFIX distinto de
*NONE, includes, reportes, ENTRY ni combinación de configuraciones. El perfil
SQL-only anterior mantiene ABI1. **Context2 es ABI2 de COBREC**, distinto de ABI2
de servicios y de resource3. La metadata de CRTCBLMOD incorpora ambos parámetros;
un catálogo instalado que conserve la definición anterior falla cerrado hasta su
revisión/bootstrap normal, que no se realiza en este bloque.

## Propiedad, procedencia y obsolescencia

El snapshot es privado del servidor. Se liga al job, QTEMP, raíz, identidad y peer
del Session existente; exige el contexto de ejecución correspondiente y vuelve a
consultar la definición y autorización actuales de CRTCBLMOD. La solicitud del
cliente sólo aporta selectores de miembros: no un UID, autoridad o resultado de
admisión. No se convierte un hash, descriptor o flag del cliente en permiso.

`source/compilation.rs` usa las mismas comprobaciones de autoridad y el mismo
lector acotado de fuente, con descriptores no-follow y comparación de identidad,
metadata y contenido antes/después de leer. Captura el OBJID y los atributos de
propietario del archivo fuente, la identidad del directorio y la revisión del
miembro, incluido ctime. Un reemplazo con iguales bytes, cambio de miembro,
configuración, propietario, OBJID o revisión invalida el préstamo de compilación.
La cancelación cooperativa impide captura/revalidación; no hay señales ni
manipulación de procesos en las pruebas nuevas. La comparación no vuelve atómica
una mutación externa concurrente posterior a la última comprobación; conserva la
frontera de publicación existente y no anuncia un bloqueo global de archivos.

El snapshot no contiene una sesión SQL, handles de registros o datos del usuario.
Es preparación de compilación, no préstamo del runtime. La identidad de sesión
permanece en memoria y no se persiste en un módulo reutilizable entre jobs.

## Descriptor y enlace

El registro de construcción agrega perfil, ABI, entrada nativa, contrato completo,
configuración canónica y procedencia/revisiones de ambos miembros. Se conservan
los fingerprints de fuente y checksum/tamaño del artefacto de la ruta existente.
El parser rechaza campos incompletos, repetidos, desconocidos, ABI/perfiles
incompatibles, fuentes ambiguas y mezcla con SQLPREFIX. El registro tiene límites
explícitos de tamaño y no contiene payload de fuentes.

Estos son **datos de construcción**, no prueba de seguridad de memoria, firma,
revisión técnica, autenticación de red ni admisión. El parser por sí solo tampoco
certifica que unos bytes externos ejecuten ese contrato. La captura catalogada
existente conserva sus comprobaciones de autoridad y checksum. El enlace como
programa estático rechaza expresamente Context2: no se usa `run_v1`/ABI1 para
simular una integración instalada.

## Prueba aislada y límites

Las pruebas construyen únicamente un catálogo temporal privado. Session::create
resuelve la cuenta real del proceso por el mecanismo existente, con database=None
e interactive_log=None; no se inventan UID/perfiles o concesiones. Esto **no**
califica SignOn, SO_PEERCRED ni autorización entre usuarios. El propietario tiene
All en la política actual: el ensayo de metadatos faltantes no se presenta como
una revocación de permisos por otra identidad.

Se ejercitan sesión/contexto incorrectos, cancelación, cambio de fuente/config,
reemplazo con iguales bytes, procedencia obsoleta, propietario faltante y catálogo
de comandos obsoleto. Un ensayo adicional toma las fuentes propias SCANSQL/SETUP
capturadas, ejecuta el `cob400c` existente con GnuCOBOL3.2, lee el ET_REL producido
y valida el descriptor de Context2. No invoca el cuerpo, Toolchain::run/execute,
publicación de objetos, Worker, CALL o entrada instalada. Los ensayos nativos de
cuerpo SQL+registros de D07FF se mantienen como regresión separada, con backend
SQL/almacenamiento/locks sintético explícito.

```sh
cargo test --offline --locked -p l400 --lib --features native-cobol-record-tests \
  service::compile::cobol_records -- --test-threads=1
```

Para el ensayo de artefacto, `L400_COB400C` debe apuntar al productor existente y
las variables COBC/COB_CONFIG_DIR/COB_CFLAGS al GnuCOBOL ya disponible; no se instala
software. La evidencia conserva tamaños/checksums observados y comandos.

## Código y aceptación que restan

Queda por implementar la entrada del perfil combinado sobre el préstamo retenido
del job, libcob y el resultado lógico, sin nueva Session, y su selección/configuración
instaladas. Debe conservar ownership de cursores/archivos, locks y transacciones
explícitas caller/callee y fallar ante incertidumbre sin replay. Este bloque no
escribe ni ejecuta esa entrada ni una alternativa a la operación F09 detenida.
La relación exacta con el evento denegado sigue sin acreditarse: no se reconstruye
ni se reintenta ese evento.

La ejecución del worker/compilador instalado, publicación de objetos, main/CALL,
espera humana, historial/recovery/F09, motor real/Db2, ISO/full, ARM64, musl y XML
son NOT_RUN. Se conserva el aviso libcob/libxml212/209, sin cambiar bibliotecas.
Las referencias IBM i y la semántica de recursos/transacción ya contrastadas en
[D07ED](D07ED-borrowed-caller-resources.md) y D07FF siguen vigentes; no se consultan
otra vez fuentes 403 ni se afirma compatibilidad COBOL/ILE general.

## Cierre local

34 pruebas focalizadas PASS (ocho nuevas y 26 regresiones): snapshot/descriptor,
COBOL nativo combinado y anterior, constructor SQL-only, inputs y binding previos,
y metadata compartida. Clippy `-D warnings` de core/lib/tests con el feature nativo,
formato sólo de archivos tocados y compilación TUI PASS. No suite completa del
producto ni repetición de suites frontend/SQL sin cambios. Se conserva la reserva
256MiB, las29 piezas previas/base/F09/.a.gz y los checkouts ajenos, sin limpieza;
se agrega un único delta fuente y se verifica reconstrucción independiente de
los inputs calificados. Publicación normal en la WIP de PR17 draft/develop; no
merge, tags, deploy, Actions ni Oracle.
