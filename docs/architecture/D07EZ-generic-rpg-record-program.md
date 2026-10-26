# D07EZ — productor genérico RPGREC1 para CRTRPGPGM

## Capacidad y recorrido

El productor `rpg400c` ya genera programas del perfil explícito `records` a
partir de fuente RPG-FREE1 y configuración RPGREC1. No depende de ADJUST ni de
un nombre de aplicación especial. El mismo `record_program::Build` valida la
fuente, bindings, parámetros/resultados y emite el cuerpo nativo usado tanto por
el productor como por las pruebas. La ejecución nativa usa ese cuerpo compilado,
no un intérprete sustituto.

La ruta de código es CRTRPGPGM → snapshot autorizado RCDSRCFILE/RCDSRCMBR →
descriptor ARGV1/source SHA → worker existente con `--record-config` → rpg400c →
ELF final. El miembro de configuración se lee por la misma puerta de fuente
que los otros inputs de compilación, se fija en el manifiesto y se revalida por
identidad, contenido y autoridad antes de publicar. No se crea otra puerta de
publicación ni se adopta autoridad. PDM/SEU conservan su despacho existente.
El worker instalado y la publicación de objetos no fueron ejecutados.

La entrada generada revalida contrato/argumentos y usa
`rpg_program::run_inherited`. Una única fachada cliente presta el canal
autenticado ya heredado: Session → JobDriver → RecordChannel → InheritedJob.
Esto no crea otro job, conexión de base de datos, socket o sesión física. La
ruta real de RUNSQL/BIND lleva un opcode Record acotado al mismo backend
L400RCD; SQL y registros comparten el job y dominio transaccional del caller.
Los decoders anteriores rechazan el opcode nuevo antes de efectos; no hay
fallback. ABI2, C ABI3 y los descriptores internos Native IO2/SQL2 no cambian.

## Configuración y subconjunto

RPGREC1 es JSON version1, con `sql`, `prefix`, `parameters`, `results` y `files`.
Cada archivo declara alias DCL-F, DS, destino biblioteca/objeto, miembro, nombre
privado de cursor, formato/layout y campos clave ordenados. El layout usa el
codec L400TXT1 existente sólo como representación lógica CHAR/DEC; no crea un
PRTF ni convierte una declaración en identidad/autoridad de catálogo. OPEN
comprueba el esquema y acceso del objeto realmente resuelto, incluidos overrides.

Límites:128KiB de configuración,16 archivos,64 parámetros/resultados,64KiB por
registro. Rechaza campos desconocidos, nombres/destinos no canónicos, aliases o
handles duplicados, tipos/layouts incompatibles y perfiles mezclados antes de
abrir archivos. El contrato actual admite CHAR/DEC no anulables, claves completas,
CHAIN/READ/READE/SETLL/WRITE/UPDATE/DELETE y los indicadores ya implementados.
El perfil combinado SQL admite sentencias parametrizadas y BEGIN/COMMIT/ROLLBACK
explícitos; los cursores SQL combinados siguen rechazados antes de efectos.
No implica RPG general, ABI IBM ni semántica de tipos, claves parciales o
indicadores todavía ausentes.

SETLL utiliza `L400RCD ... DETAIL(*YES)` y devuelve FOUND/EQUAL sin registro ni
lectura consumidora/bloqueo de actualización. En el backend actual una consulta
con dos EXISTS observa ambos indicadores en el mismo snapshot; el cursor sigue
posicionado antes del registro. El siguiente READ puede ver cambios concurrentes
según el aislamiento ya vigente. La respuesta predeterminada de SETLL sigue
siendo sólo STATUS00 para clientes anteriores. No se altera SETGT.

Un programa con archivos de actualización exige transacción activa antes del
OPEN; no se infiere BEGIN. COMMIT/ROLLBACK del cuerpo afectan todo el dominio
compartido, sin exclusividad artificial de la raíz. Al terminar satisfactoriamente
se cierran explícitamente los handles del programa, sin liberar locks de una
transacción activa. Un fallo conserva handles/efectos reconocidos para tratamiento
del caller: no cleanup en Drop, rollback, reconexión o replay. Incertidumbre o
respuesta malformada inutiliza el ámbito; recrear un cliente no es recuperación.

## Dos programas distintos por la misma ruta

Las fuentes y configuraciones reproducibles están en
`source_tools/tests/record_programs/`:

- `scan`: LF QGPL/VIEW, miembro M1, clave DEPT/ID descendente. SETLL, %EQUAL,
  READ hasta EOF y totales decimales; recibe START y devuelve COUNT/TOTAL/EQUAL.
- `adjust`: PF QGPL/STORE, miembro M2, clave completa. SETLL/READ, SELECT
  parametrizado exacto y UPDATE; recibe IDENT/DELTA/MODE y devuelve NEXT/EQUAL.
  MODE1/2 ejecutan COMMIT/ROLLBACK explícitos; el valor calculado no es recibo
  de persistencia. Los demás valores de MODE no deciden la transacción.

Ejemplo de captura, sin instalar ni ejecutar el programa:

```sh
rpg400c --mode capture --input source_tools/tests/record_programs/scan.rpgle \
  --profile records --prefix rpgentry --parameters START \
  --results COUNT,TOTAL,EQUAL > scan.bindings
```

La compilación usa `--input`, un `--output` nuevo, `--bindings scan.bindings`,
`--record-config .../scan.json`, `--frontend-rlib/--frontend-dependencies/--frontend-sha256`,
`--runtime-rlib/--runtime-dependencies/--runtime-sha256` y `--rustc` explícitos.
Las bibliotecas deben provenir del mismo build/toolchain y coincidir por metadata
Rust además del hash; un hash no acredita procedencia ni admisión administrativa.
Para CRTRPGPGM se usan RCDSRCFILE(LIB/SRC) RCDSRCMBR(CONFIG), con PARMVAR/RESULTVAR
iguales a la configuración y SRCFMT(*FREE), sin mezclar report/includes/modules.

## Evidencia y límites

PASS:315 pruebas distintas seleccionadas (271 frontend,14 puerto/cuerpos nativos,
2 productor,2 posicionamiento,3 protocolo Record,1 selección de snapshot,
17 wire SQL previo y5 rutas de datos compartidos). Incluye exactitud decimal,
miembros/acceso LF, locks hasta decisión del caller, ausencia de actualización
sin lectura bloqueante, indicadores, COMMIT/ROLLBACK explícitos y resultado
incierto sin reenvío. Se ejecutan los cuerpos generados de ambos programas con
Session, JobDriver, wire serializado y Server reales; **SQL, almacenamiento,
recibos y locks son sintéticos**. No es prueba de persistencia PF/LF sobre motor.

PASS: CLI real captura y enlaza dos ELFs x86-64 distintos; ambos se inspeccionan,
no se ejecuta su main. Cinco casos negativos conservan outputs existentes y
rechazan configuración ausente/incompatible, mezcla de perfiles y fuente
modificada. Clippy estricto core/tests, frontend y source_tools, compilación
estática TUI y formato focalizado PASS. No formato global aprobado.

Recibos locales: `evidence/d07ez-generic-rpg-record-producer-20261026/`:
`qualification.json`, `cli-artifacts.json`, pins de bibliotecas, comandos,
stdout/stderr y pruebas de preservación/restauración. Dependencias serde ya
presentes en caché/lock; compilación offline/locked, sin descarga de software.

Referencia: contratos de [D04](D04-record-cursors.md),
[D07EX](D07EX-rpg-caller-records.md),
[D07EY](D07EY-rpg-shared-record-application.md) y ámbito caller de
[D07ED](D07ED-borrowed-caller-resources.md), basados en las fuentes IBM ya leídas.
La representación JSON/wire y política de cierre son decisiones locales
explícitas del subconjunto; no se reintentaron fuentes403 ni se infirió una ABI IBM.

Desarrollo que continúa parcial: cursores SQL combinados, NULL/otros tipos,
claves parciales, operaciones/indicadores y lenguaje RPG fuera del perfil.
Código de compilación/entrada ya conectado, con toolchain configurado existente;
provisión de destino y aceptación instalada siguen pendientes de ejecución.
Db2/SDK/plataforma, motor real, ISO/full/ARM64/musl/XML no se califican. No se
arrancó Worker/CALL/JobSession instalado, red o espera humana ni se ejecutó F09,
historial, señales, journal o recuperación. Los cinco archivos F09 quedan
intactos. SLS/TIMI excluidos; TN5250 y Code for IBM i siguen diferidos.
