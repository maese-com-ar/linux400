# D07FF — COBREC1 + COBSQL2 en un cuerpo COBOL

## Perfil y productor

`COBRECSQL1` es una versión explícita de configuración para el productor genérico
`cob400c --module --record-config`. Combina las capacidades existentes de
[COBREC1](D07FE-cobol-caller-records.md) y COBSQL2: SELECT/FD, OPEN/READ/WRITE/
REWRITE/CLOSE, variables host/NULL, SQL parametrizado, cursores y control
transaccional explícito. No añade una gramática SQL nueva ni un intérprete COBOL.
El control de flujo se compila y ejecuta realmente con el GnuCOBOL existente.

Ambos precompiladores generan ediciones de la misma fuente original. Se validan
las declaraciones y los intervalos antes de combinarlos, con rechazo de
solapamientos. Se reutilizan sin reinterpretación los planes SQL, el codec
L400TXT1 de hosts y los procedimientos COBOL de pack/unpack. El resultado tiene
un único LINKAGE/PROCEDURE DIVISION, sin FILE-CONTROL/FD de disco como fallback.
El módulo inspeccionado contiene entrada, bridges de registros/SQL y confirmación
de salida. No se registra como *PGM un relocatable.

COBREC1 y COBSQL2 independientes conservan sus ABI1. Este perfil usa un contexto
**ABI2 de COBREC**, distinto del ABI2 de servicios locales y de resource3. No se
sustituye silenciosamente un contexto anterior. La entrada GnuCOBOL recibe la
dirección del puntero al Context2 opaco. Sus callbacks de registros, SQL y cierre
comparten un único estado prestado y un presupuesto conjunto de 4096 operaciones.
Cada bridge verifica versión, contrato completo fuente/configuración, callbacks,
índice y tamaño antes del despacho. Comparar contratos no acredita procedencia,
revisión técnica ni autoridad; no crea Approval ni admite código arbitrario.

Se conservan las restricciones de COBREC1 (incluido `IS INITIAL PROGRAM`, CHAR/
DECIMAL y una clave completa no nullable). SQL mantiene su DECLARE SECTION,
SQLSTATE e indicadores explícitos. Para que el namespace SQL sea inequívoco,
PROGRAM-ID es ASCII mayúscula sin mangling, hasta 12 caracteres, y genera el
prefijo `SQ<PROGRAM-ID>`. Configuraciones o fuentes de perfiles incompatibles se
rechazan; no se eliminan sentencias EXEC SQL para aparentar compatibilidad.
La confirmación de GOBACK sigue siendo explícita: el cero crudo de GnuCOBOL
INITIAL no demuestra éxito. Ambos puertos fallan después de cierre/fallo fatal.

## Una sesión, propiedad y transacciones

`cobol_records::with_combined` toma **la Session existente del caller**. Un único
`cobol::Binding` mantiene los planes y handles de cursor; el puerto de registros
presta ese mismo binding mediante una interfaz restringida de comandos. No
expone el driver mutable ni permite reemplazar/recrear la sesión. Los comandos
L400RCD se despachan por el mismo JobDriver y scope. Las instantáneas de cursores
sólo validan aliases ya poseídos: no adoptan portales del backend.

El contrato conserva el dominio compartido de
[D07ED](D07ED-borrowed-caller-resources.md) y los
[locks/cursores de D04](D04-record-cursors.md):

- BEGIN/COMMIT/ROLLBACK se ejecutan sólo al alcanzarse instrucciones explícitas,
  incluso si las solicita el callee. No se reserva COMMIT exclusivamente a la
  raíz ni se crea una transacción secundaria.
- CLOSE de un archivo no libera locks de una transacción activa. COMMIT/ROLLBACK
  invalidan selecciones y cursores WITHOUT HOLD de ese dominio. REWRITE requiere
  volver a leer después del cambio de transacción; no reutiliza un lock viejo.
- Préstamo, retorno, extracción de informes y Drop no cierran recursos, terminan
  transacciones, reconectan, reenvían ni compensan efectos. Los handles retenidos
  y resultados de cada paso se entregan explícitamente en el informe.
- Revocación y autoridad siguen siendo responsabilidad del canal/backend
  existentes. La configuración no contiene credenciales, política ni permiso.
  ABI2/A3/E2 de servicios permanece intacto.

## Errores y atomicidad

Las lecturas/escrituras de registros conservan las validaciones de D07FE.
SQL decodifica el buffer completo antes del despacho y valida todos los outputs
antes de cambiar hosts. El nuevo callback prepara además una copia completa del
buffer SQL: en fallo fatal/cancelación/estado incierto no hay copy-out nativo
parcial. Los errores SQL conocidos conservan SQLSTATE, origin/effect y resultado
en el informe del binding. El programa puede tratar los errores no fatales
cuando el backend sigue confirmando una sesión/transacción utilizable.

Cancelación, resultado desconocido, transacción Failed/Unknown o error de bridge
terminan la invocación, conservando recursos y efectos anteriores. Un recibo
incierto no se convierte en éxito ni se corrige creando otra Session. Una
operación que pudo aplicarse no se reenvía ni se presenta como revertida.
FILE STATUS y SQLSTATE son canales distintos; no se inventan equivalencias CPF.

## Ensayo propio realmente ejecutado

Dos fuentes distintas pasan por el productor genérico y el GnuCOBOL real:

- **SCANSQL:** cursor SQL y LF recorren los mismos registros/NULL; compara los
  valores y suma exactamente 18014398509481984.06, observa EOF de ambos, cierra
  explícitamente y ejecuta COMMIT sobre la transacción iniciada por el caller.
- **EDITSQL:** inicia compromiso explícito; cruza SELECT/UPDATE parametrizados
  con READ/WRITE/REWRITE, clave ausente, duplicado y NULL. Un rollback descarta
  cambios de ambos puertos; una nueva TX exige READ antes de REWRITE. Confirma
  después un cambio que SQL y registros observan por la misma sesión.

El circuito probado es fuente COBOL → traducción → objetos propios enlazados →
entrada nativa → Context2 → Binding/Session/JobDriver/Server. **El backend de
almacenamiento, SQL, locks y recibos es sintético y finito**, no un motor validado.
También se ejercitan tipo inválido, cancelación, transacción fallida y recibos
inciertos después de SQL o registros, sin replay/rollback automático, y rechazo
ABI1/ABI2 sin despacho. No se ejecuta main de un programa instalado.

```sh
L400_TOOLCHAIN_ARTIFACT_ONLY=1 cob400c --module \
  --input cob400_compiler/tests/record_programs/scansql.cob \
  --record-config cob400_compiler/tests/record_programs/scansql.json \
  --output /ruta/privada/nueva/scansql.o
cargo test --offline --locked -p l400 --lib --features native-cobol-record-tests \
  cobol_records -- --test-threads=1
```

## Embedding: código existente y código ausente

La inspección fue de sólo lectura. No se arrancaron servidores, Worker/CALL,
JobSession instalado, espera humana, historial/recovery/F09 ni motor real.

| Conexión | Estado real |
|---|---|
| Productor y bridges combinados | Implementados y ejecutados con artefactos propios en proceso |
| Préstamo de Session y handles | Implementado por with_combined; ejercitado por fuentes nativas |
| Entrada SQL anterior | `embedded_sql/entry.rs` sigue ABI1 SQL-only; no admite Context2 |
| Opción autenticada del compilador | `compiler/cobol_sql.rs` y `service/compile.rs` pasan SQLPREFIX; falta snapshot/config y descriptor de COBRECSQL1 |
| Configuración de registros catalogada | `service/compile/records.rs` sólo cubre CRTRPGPGM/RPGREC1, no este COBOL |
| Enlace de módulos instalado | `service/compile/modules/cobol.rs` exige caller de contexto para COBSQL2; falta contrato explícito de este módulo combinado |
| Entrada/retorno instalados | Falta conectar Context2 a la sesión retenida del job, libcob y el resultado lógico; no reutilizar run_v1 ni crear una facade/dispatcher alternativos |

El siguiente gap sustantivo **de desarrollo** es snapshot/configuración revisada,
descriptor/argumentos del compilador y entrada del perfil combinado sobre el
préstamo instalado existente. La ejecución instalada y su aceptación se mantienen
separadas y excluidas; no se da por autorizada ninguna ruta equivalente a F09.
Db2/SDK/plataforma siguen pendientes por separado. No SLS/TIMI, TN5250 ni Code for
IBM i en este bloque.

## Calificación del bloque

377 pruebas Rust PASS: frontend completo293, sesión SQL completa60 y runtime
focalizado24 (11 de COBOL combinado/legacy y 13 regresiones de registros RPG).
Dos programas nuevos GnuCOBOL ejecutados y dos anteriores conservados en
regresión. La CLI construye/inspecciona los dos módulos combinados y rechaza diez
casos sin sobrescribir outputs. Clippy estricto frontend/sesión/core/productor,
formato focalizado y compilación TUI PASS. No es la suite completa del producto.

El lock autónomo de sql_session estaba atrasado: se reconciliaron las aristas de
serde/serde_json ya requeridas y 11 entradas de registro existentes en el lock
raíz, con las mismas versiones/checksums y dependencias resueltas. No se cambió
ningún manifiesto ni versión previamente presente; resolución offline sin
descargas. El aviso libcob/libxml212/209 sigue visible: no se validó XML ni se
modificaron bibliotecas del host.

Se conserva la reserva256MiB y la base exacta con 28 piezas previas/F09/.a.gz;
un único delta fuente nuevo verifica reconstrucción independiente. No limpieza,
instalación, main instalado, motor/SDK Db2, F09, ISO/full, ARM64, musl, acciones
Oracle, merge, tags, deploy ni ejecución Actions en este bloque.
