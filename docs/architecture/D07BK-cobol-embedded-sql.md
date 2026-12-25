# D07BK — primer perfil COBOL SQL compilado

Perfil histórico COBSQL1; [D07BL](D07BL-cobol-sql-resources.md) amplía recursos
y define el contrato vigente COBSQL2. Los límites y resultados de abajo son los
verificados en este cierre inicial.

23/10/2026, linux400 Codex Cloud; base
`f40d22b8d29fc34b2054e527420021a4eb6ec251` (D07BJ). Requisito original R09/F07,
COBOL con SQL embebido, identificado como ausente en el corte R01–R15. Se reutilizan
los contratos tipados de SQL/NULL/SQLSTATE y Session ya implementados; no se
infiere RPG D tradicional ni compatibilidad completa IBM/Db2. No cambia F09.

## Contrato COBSQL1

`cobol_sql::CobolSqlProgram::precompile(source, prefix)` y `cobol-sql` producen
COBOL libre y un puente C. GnuCOBOL compila el cuerpo: MOVE, IF, ADD, PERFORM y
GOBACK se ejecutan como COBOL nativo. No se interpreta ese cuerpo en Rust ni se
sustituye el resultado de sus operaciones por un fixture. Cada EXEC SQL se
reemplaza por un PERFORM que despacha una sentencia precompilada a la misma
Session del caller. Los dos ejemplos incluyen las cuatro operaciones soportadas:
SELECT INTO, INSERT, UPDATE y DELETE. La sesión elige placeholders/dialecto.

Un programa, WORKING-STORAGE, PROCEDURE DIVISION sin USING original, END PROGRAM
y GOBACK explícitos. Una sección BEGIN/END DECLARE SECTION en WORKING-STORAGE:

| Host escalar nivel01 | Contrato |
| --- | --- |
| `PIC X(n)` | ASCII fijo, 1–255, padding con espacios |
| `PIC S9(a) COMP-3` o `PIC S9(a)V9(b) COMP-3` | a/b explícitos y positivos, precisión total hasta31; decimal exacto sin float |
| `PIC S9(4) COMP-5` | entero lógico firmado -32768..32767; indicador NULL |
| `SQLSTATE PIC X(5)` | obligatorio; diagnóstico de salida reservado |

Hasta128 hosts, 256 sentencias, fuente ASCII de64KiB, salida COBOL hasta4MiB.
Prefijo COBOL mayúsculo de hasta14 caracteres; su namespace generado queda
reservado. Sólo `PREFIX-STATUS` puede consultarse en el cuerpo original. No hay
VALUE/USAGE alternativo, grupos/arrays, hosts cualificados/subscriptados,
REDEFINES/RENAMES/OCCURS/BASED, COPY/REPLACE/directivas, LINKAGE original,
SQLCA/SQLCODE/WHENEVER/INCLUDE, cursores o control transaccional en este perfil.
Se rechazan explícitamente; el compilador COBOL sigue comprobando el resto del
lenguaje. END-EXEC termina SQL fuera de literales/comentarios; no admite `;` SQL
externo ni múltiples sentencias en un bloque. SQL fuera del subconjunto y
construcciones del motor siguen sujetos al contrato/dialecto de Session.

Los nombres COBOL con guiones se enlazan a slots internos H0..H127, conservando
el SQL original y sus posiciones; los valores nunca se interpolan en el query.
El scanner SQL existente conserva su terminación RPG por `;` y añade la entrada
COBOL END-EXEC. La regresión RPG se ejecutó por ese impacto compartido.

## Enlace compilado y errores

El codec L400TXT1 de RecordBinding se reutiliza como transporte de hosts. El
schema Printer/HOSTS es sólo un mecanismo del codec, no un objeto PRTF ni un
informe. La generación usa sus helpers COBOL y conversiones decimales editadas;
no expone ni reinterpreta bytes packed o layout COMP-5 desde Rust.

El puente C comprueba versión1, contrato exacto (prefijo+fuente completa), índice
y longitud. Es una comprobación de compatibilidad, sin significado de identidad
o autorización. `sql_session::cobol::with_cobol` presta un contexto opaco y la
misma sesión física exclusivamente durante el cierre. ABI local mismo target,
mismo hilo, buffers válidos exclusivos; el foreign caller no retiene punteros,
no reentra ni transfiere contexto entre hilos. El entry recibe por referencia
un campo USAGE POINTER; las llamadas internas pasan su valor al puente C.

`PREFIX-STATUS`: 0 sentencia completada (incluido02000), 1 Failure de Session,
2 error local de packing/entrada antes del despacho, 3 incompatibilidad del
puente o conversión interna. El programa decide su control de flujo a partir de
STATUS/SQLSTATE. Report.steps retiene Completion/Failure original, backend,
Origin y Effect; local_errors se conserva aparte. No se añade connect, commit,
rollback, reconexión, retry, cierre ni replay. Completed no significa commit.
El código extranjero debe inspeccionar STATUS; no se simula SQL exitoso tras error.

Resultado tipado antes de copiar hosts de salida; NULL conserva el host y escribe
indicador-1, no NULL pone0; fin de datos conserva hosts y devuelve02000. Un
SQLSTATE conocido actualiza la declaración explícita; si el driver no tiene
SQLSTATE, se conserva el previo y Failure.state sigue None. Los temporales COBOL
se convierten todos antes de copiar resultados. FFI contiene unwinds Rust para
no propagarlos por C y deja la sesión indisponible; no implementa recuperación
ni se ejecutaron ensayos de crash/recovery.

## Reproducción y evidencia

```sh
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin cobol-sql -- \
  --prefix CSQL --part cobol < rpg_frontend/examples/sql_hosts.cob > sql_hosts.cob
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin cobol-sql -- \
  --prefix CSQL --part c < rpg_frontend/examples/sql_hosts.cob > sql_hosts_bridge.c
cargo test --manifest-path rpg_frontend/native_example/Cargo.toml --offline \
  --features cobol-sql-native --test cobol_sql
```

El feature es opt-in: necesita GnuCOBOL/libcob, cc y ar; sin él no introduce esa
dependencia al build normal. `L400_COBOL_COMPILER` y `L400_COBOL_LIBDIR` permiten
usar el compilador/librería existentes; no instala ni modifica el host. En Cloud
se usó GnuCOBOL3.2 privado existente y C11/GnuCOBOL con -Wall -Wextra -Werror
(C también -pedantic). Persiste advertencia libxml212/209 del entorno; XML no
calificado ni bibliotecas del host cambiadas.

PASS248Rust:138frontend,55sesión,55nativo;19 tests nuevos (9frontend/CLI,
1sesión,9COBOL compilado). Clippy all-targets -D warnings/formato de tres crates
y sesión sin features PASS. Dos tests PG live ignorados. Los ensayos nativos
comprueban control de flujo COBOL real, SELECT→ADD→UPDATE exacto
9007199254740992.03→9007199254740992.05, NULL conservando777.77,
02000 sin DML, INSERT/DELETE, decimal negativo, parámetros separados de literales,
Failure/SQLSTATE originales, atomicidad de hosts, contrato distinto sin despacho.

SQL usa únicamente un Driver de protocolo sintético explícito; no hay motor
PostgreSQL ni Db2 validado por estos tests. Pendientes COBOL SQL: cursores,
transacciones explícitas de su frontend, más tipos/perfiles, driver/semántica
Db2 y binding/ejecución instalada. No se cierran R09/F07 ni A03/A04/ISO/full.
F09/cinco archivos, catálogo/CALL/jobs/historial/spool y recuperación quedan
intactos/excluidos. No fuentes denegadas reintentadas, nuevos endpoints,
credenciales, permisos, bibliotecas, backups, merge, tags o Actions.
