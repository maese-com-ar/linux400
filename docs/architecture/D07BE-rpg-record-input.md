# D07BE — DCL-F y lectura de registros RPG

Base `a430eaa48b9792ac9ce93305257c1d73438fe405`, mismo linux400 Codex Cloud,
23/10/2026. Incremento de I/O de F07/R09 del
[plan original](../plan/implementation_plan.md), sobre los tipos, procedimientos
y codec de registros ya existentes.

## Alcance y contrato declarativo

Antes de esta tanda no había DCL-F ni operaciones RPG de archivo: sólo bindings
estructurales de registros DSPF/PRTF y SQL separado. Se implementa un circuito
completo de entrada secuencial/por clave en proceso. Persistencia PF/LF, escritura,
SQL combinado e I/O nativo son trabajo original pendiente; no se trasladan a v2.

```text
dcl-f Orders keyed usage(*input);
dcl-ds Row qualified;
    DEPT char(1);
    ID packed(5:0);
    AMOUNT packed(8:2);
end-ds;
chain ('A':2) Orders Row;
setll ('A':2) Orders;
reade ('A':2) Orders Row;
read Orders Row;
```

`io::IoProgram::compile` es la entrada explícita. DCL-F exige USAGE(*INPUT),
KEYED opcional y nombres simples; las opciones pueden ir en cualquier orden,
una vez cada una. Se rechazan duplicados/conflictos con globals, estructuras,
procedimientos o locales. No hay declaraciones locales de archivo. El resultado
de una lectura exige una DS global QUALIFIED explícita; no se importan campos
implícitamente desde un objeto externo.

El caller enlaza cada archivo con un `RecordBinding` L400TXT1 existente, una DS
del programa y su lista ordenada de claves. Se reutilizan `RecordAdapter`,
validación de bytes y tipos/decimales del SDK. En el ejemplo el descriptor procede
del PRTF: se usa como codec lógico compartido, no como una definición PF instalada
o identidad de objeto de disco. Se admiten campos CHAR/PACKED del binding actual;
otros tipos de registro quedan fuera de este incremento.

KEYED requiere1–16 campos distintos del registro, con claves completas. La
operación acepta una expresión escalar o una lista parentizada separada por colon.
Aridad y clases se comprueban al enlazar, también en procedimientos/ramas no
alcanzados. La conversión de cada componente es exacta, anterior al cambio de
posición/estado. Los locales y llamadas en expresiones conservan su ámbito y
presupuesto. No se admiten claves parciales, %KDS, *LOVAL/*HIVAL, descendentes,
RRN o extensores de operación en este perfil.

## Operaciones y estados

| Operación | Comportamiento del perfil |
| --- | --- |
| CHAIN | Busca igualdad de clave completa; devuelve el primer duplicado y deja la próxima lectura después de él. Actualiza %FOUND. |
| SETLL | Posiciona antes del primer registro con clave mayor o igual. %FOUND indica que existe ese registro; %EQUAL indica igualdad exacta. No transfiere datos. |
| READ | Obtiene el siguiente registro en el orden del archivo; ausencia activa %EOF. |
| READE | Obtiene el siguiente sólo si su clave completa es igual; ausencia o límite de grupo activa %EOF. |

%FOUND/%EQUAL/%EOF requieren nombre de archivo explícito. READ/READE no sustituyen
el último estado FOUND/EQUAL. Una lectura sin datos o CHAIN sin coincidencia
conserva el buffer. CHAIN/SETLL exitosos desactivan EOF; fallidos no lo cambian.
%EQUAL se admite sólo sobre KEYED en este perfil.

Después de EOF o de CHAIN sin coincidencia el perfil exige un CHAIN/SETLL exitoso
antes de otra lectura. Así no expone una posición posterior al fallo o al límite
de grupo como garantía IBM. `InputSession::rewind` es un reset explícito del
snapshot por el caller Rust. Ejecutar otra vez el cuerpo conserva sus posiciones;
no se modelan OPEN/CLOSE, LR, activation groups o ciclo de vida de archivos instalado.

## Adaptador de entrada

`InputFile::from_records` decodifica y valida todos los registros antes de crear
el snapshot; no conserva préstamos de los buffers del caller. `bind_inputs`
exige exactamente una entrada por DCL-F y comprueba todos los formatos destino
antes de ejecutar el cuerpo. Límites:16 archivos,4096 registros por archivo y
16MiB de bytes de entrada acumulados, además de las cotas RPG existentes.

El adaptador contiene registros reales provistos por el caller y ejecuta búsquedas
y posicionamiento genéricos; no devuelve resultados guionados por caso. Para
KEYED construye un índice ascendente: CHAR ASCII de longitud fija y coeficientes
decimales del mismo tipo/escala, sin comparación lexical de números o binary64.
Los duplicados desempatan por ordinal de entrada. Un archivo no keyed conserva
el orden de entrada. Cada archivo tiene posición y estados independientes.

El cuerpo interpretado ejecuta las operaciones desde main, bucles y procedimientos.
Los límites se comprueban antes de cada sentencia y conservan frame/posición del
prefijo ya ejecutado al agotarse. Una conversión de clave fallida no cambia la
posición/estado de esa operación; los efectos previos de evaluar argumentos
permanecen.
Todo esto ocurre en memoria. No se abrió un PF/LF, conexión, catálogo, job o runtime.

```sh
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-check -- \
  --input < rpg_frontend/examples/record_input.rpgle
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --example input_records
cargo test --manifest-path rpg_frontend/Cargo.toml --offline --test record_input
```

`Program::compile` y el perfil SQL rechazan DCL-F. El emisor nativo también lo
rechaza, incluso si el archivo está sin uso; no se emite un programa parcial.

## Evidencia y pendientes

[Fuente RPG](../../rpg_frontend/examples/record_input.rpgle),
[layout compartido](../../rpg_frontend/examples/record_input.dds) y ejemplo
`input_records`: cuatro registros sintéticos desordenados. CHAIN encuentra1.25;
READE suma dos duplicados a5.00; READ recorre cuatro registros y suma17.50. Los
totales calculados por RPG se codifican por el SDK y renderizan en una página
PRTF real en proceso. No hay spool ni archivo instalado.

PASS:177 tests Rust (97 frontend,54 sesión,26 nativo),16 nuevos. Clippy all-targets
-D warnings, formato de tres crates, core sin features y ejemplo PASS. Se corrigió
la aceptación accidental de KEYED duplicado encontrada por la prueba de rechazo.
También se reprodujo/corrigió la confusión entre una clave escalar parentizada
y una lista: sólo colon al nivel exterior marca tupla; operadores después del
paréntesis y argumentos internos separados por colon conservan su semántica.
Incluye negativos/decimales fraccionarios, estados/EOF/reposición, duplicados,
dos archivos independientes, formatos/claves antes de efectos, buffers corruptos,
scope local, prefijo de límites y checker CLI. La regresión conserva SQL nativo
de D07BD y caller C existentes; no implica I/O de archivos compilado.

Pendientes de desarrollo: WRITE/UPDATE/DELETE y uso de actualización/salida,
declaraciones/formatos externos y más tipos/opciones, backend I/O nativo y
combinación con SQL. Pendientes de integración/prueba: adaptador PF/LF persistente,
autoridades y contexto del job, locks/aislamiento/transacciones, concurrencia,
motor SQL/Db2, aplicación instalada e ISO/full/ARM64. Dos PG live ignorados.
No todo depende de F09; sus cinco archivos y ensayos continúan intactos/excluidos.
Sin cambios de bibliotecas host; libxml heredado/XML no calificado.

Referencias primarias consultadas para grafías y comportamiento básico:
[CHAIN](https://www.ibm.com/docs/en/i/7.4.0?topic=codes-chain-random-retrieval-from-file),
[SETLL](https://www.ibm.com/docs/en/i/7.4.0?topic=codes-setll-set-lower-limit),
[READ](https://www.ibm.com/docs/en/i/7.4.0?topic=codes-read-read-record),
[READE](https://www.ibm.com/docs/en/i/7.5.0?topic=codes-reade-read-equal-key),
[%EQUAL](https://www.ibm.com/docs/en/i/7.6.0?topic=functions-equal-return-exact-match-condition)
y [%EOF](https://www.ibm.com/docs/en/i/7.4.0?topic=functions-eof-return-end-beginning-file-condition).
Se consultó el índice público de estas entradas nuevas; no se reintentaron lecturas
documentales anteriormente denegadas. Las restricciones propias se indican arriba;
no se afirma compatibilidad IBM completa.
