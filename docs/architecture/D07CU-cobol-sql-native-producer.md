# D07CU — productor nativo COBSQL2 (24/10/2026)

## Requisito y brecha cerrada

R09/F07 requiere compilar COBOL/SQL y usar contratos compartidos entre lenguajes.
[D07BL](D07BL-cobol-sql-resources.md) ya tenía precompilación, cuerpo GnuCOBOL y
Session/Embedded con ABI1. Faltaba un productor para un fuente arbitrario fuera
de las fixtures de build.rs. El nuevo `cobol-sql-compile` entrega juntas las piezas
verificadas para enlazar un caller compatible. No cambia el lenguaje COBSQL2,
el contrato de sesión o las reglas de transacción, y no crea un ABI ILE general.

```sh
cargo build --manifest-path rpg_frontend/Cargo.toml --locked --offline \
  --bin cobol-sql-compile
# Herramientas existentes ya configuradas: GnuCOBOL/libcob, cc, ar, nm.
cobol-sql-compile --prefix CPROD \
  --source rpg_frontend/examples/sql_producer.cob --out-dir /tmp/cobsql-new
```

Admite --cobc/--cc/--ar/--nm; por defecto usa L400_COBOL_COMPILER/CC/AR/NM o
los nombres habituales. Rutas relativas con directorio se resuelven desde el
caller, antes de entrar al directorio de build. Hereda configuración explícita
de esas herramientas; no las instala, descarga o busca en otra máquina.

## Archivos y publicación del resultado

NEW_DIR debe ser nuevo y su padre existir. Fuente ASCII hasta64KiB, prefijo y
entry se validan antes de crear salida. Se guardan source.cob original,
program.cob generado, bridge.c, prefijo.h, prefijo_hosts.h, l400_format_v1.h y
prefijo.contract. El contrato es exactamente `L400COBSQL2|prefijo\nfuente`, sin
hash/formato de runtime nuevo. Nombres internos constantes evitan que el prefijo
SOURCE sobrescriba el original.

Se compilan program.o con GnuCOBOL y bridge.o con C11; warnings como errores.
Cada objeto debe ser un ELF64 LE relocatable del host; nm debe encontrar el símbolo
fuerte exacto del entry y del puente. ar construye libprefijo.a y su lista de
miembros debe contener esos dos objetos. Inspecciones acotadas y sin inferir
mangling, libc o firma completa a partir de un header ELF.

BUILD_OK se escribe al final, después de los checks. Es un recibo de build,
no un commit transaccional o garantía ante corte de energía. Errores de fuente
no crean salida; errores de herramientas conservan el directorio y sus logs sin
BUILD_OK. Un exit0 sin objeto no acredita éxito. No overwrite, cleanup de rutas
existentes, reintento automático, xattrs o registro de *PGM/*MODULE.

## Header del contrato existente, no otro contexto

`cobol-sql --part header` y `CobolSqlProgram::c_header()` exponen la declaración
C11 existente. El tipo común [l400_cobsql_v1.h](../../rpg_frontend/include/l400_cobsql_v1.h)
es compartido con el generador del puente para evitar layouts divergentes.

El entry toma **la dirección de un puntero al contexto**, porque LINKAGE USAGE
POINTER se pasa por referencia. El callback sql_step recibe su valor. El caller
inicializa libcob y presta el contexto sólo durante la llamada, en el mismo hilo:

```c
const l400_cobsql_context_v1 *borrowed = &context;
int result = COBSQLPRODUCER(&borrowed);
```

Con Session Rust se conserva `cobol::with_cobol` y `NativeContext::as_ptr`, con
un slot de puntero local cuyo address pasa al entry, como en las fixtures previas.
No retener/transferir/reentrar el contexto; buffers válidos y exclusivos. El
productor no fabrica contexto/conexión, no agrega commit/rollback/close ni ejecuta
el programa construido. El header no hace seguros punteros arbitrarios.

`c_entry_symbol()` conserva el spelling de un PROGRAM-ID simple de1–40 caracteres
que también sea identificador C no reservado, sin opciones o alias. Identificadores
con guiones/literales y el namespace reservado se rechazan en este productor;
la precompilación COBSQL2 previa sigue disponible para integración manual.
El símbolo real debe coincidir al compilar; no se renombran programas ni se
presenta nm como verificación completa del convenio de llamada.

## Evidencia Cloud y límites

PASS273Rust distintos:254frontend, incluidos8 nuevos, y19 regresiones nativas
COBOL SQL/recursos afectadas por el tipo C compartido. Clippy all-targets del
frontend y ambos targets nativos con -D warnings; formato. Sin herramientas
nativas configuradas,7 pruebas del productor pasan por el perfil default; el
caso nativo está habilitado explícitamente por native-cobol-producer-tests.

Caso nuevo: fuente arbitrario → productor CLI → archivo real → caller C11 →
GnuCOBOL real. COMP-3 calcula9007199254740992.13 exactamente y el callback recibe
el registro L400TXT1 real. Contrato/ABI equivocados se rechazan antes del callback.
El callback es sintético: no es ejecución SQL de motor, atomicidad de base de
datos, PostgreSQL real o validación Db2. Los19 controles anteriores vuelven a
pasar sobre Session/Embedded, incluyendo NULL/EOF/cursores y controles explícitos.

GnuCOBOL3.2.0 y toolchain GNU1.99.1 preexistentes, C/nm/ar del host, offline/unjob.
SDK privado verificado por hash/modo sin cambios. Aviso libxml212/209 preservado;
XML no calificado, sin modificar bibliotecas del host. No se amplía el grupo musl
D07CQ cerrado ni se afirma Alpine, rootfs, ARM64, ISO o full.

Falta desarrollo de integración del productor/contexto SQL en cob400c y el
worker/PDM/SEU/catalogación instalada. Parte toca el grafo F09 excluido y no se
inicia por esta capacidad. La aceptación instalada requerirá autorización y un
backend/raíz/roles definidos; el código de instalación/runtime existente no se
considera inexistente. Db2 sigue objetivo pendiente. SLS/TIMI excluidos y Code
for IBM i/TN5250 futuros diferidos. F09/cinco archivos/equivalentes intactos;
no servicios, permisos, credenciales, publicación de objetos, CALL instalado,
Andrex, PR edits, merge, tags o Actions.
