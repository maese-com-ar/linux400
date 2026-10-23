# D07BF — WRITE, UPDATE y DELETE RPG en memoria

Base `0c4e6501493b42726d131f8315925e166a6b45e0`, mismo linux400 Codex Cloud,
23/10/2026. Continúa el I/O F07/R09 del [plan original](../plan/implementation_plan.md)
y el circuito de lectura D07BE. Se amplía el mismo modelo/codec de registros;
persistencia PF/LF e I/O nativo continúan separados y pendientes.

## Declaración y operaciones

```text
dcl-f Orders keyed usage(*update:*output:*delete);
chain ('A':2) Orders Row;
if %found(Orders);
    Row.AMOUNT+=1.00;
    update Orders Row;
endif;
chain ('B':1) Orders Row;
if %found(Orders); delete Orders; endif;
Row.DEPT='C'; Row.ID=3; Row.AMOUNT=4.00;
write Orders Row;
```

USAGE admite una lista explícita de *INPUT/*OUTPUT/*UPDATE/*DELETE, separados por
colon y sin repeticiones. *UPDATE y *DELETE incluyen lectura; *OUTPUT habilita
WRITE. *INPUT solo conserva lectura. El parser, el enlace y el modelo comprueban
el contrato de operación, incluso en procedimientos no alcanzados. No representa
autoridad de un objeto instalado ni modifica permisos del host.

| Operación | Subconjunto implementado |
| --- | --- |
| WRITE archivo DS | Agrega un registro completo validado, con identidad/ordinal de inserción nuevos. No trunca el archivo ni impone unicidad inexistente en el binding. |
| UPDATE archivo DS | Sustituye el registro actual adquirido por una lectura válida. Conserva su identidad; permite cambiar claves y reconstruye el índice. |
| DELETE archivo | Elimina sólo el registro actual adquirido por lectura. No usa la clave editada en el buffer como búsqueda. DELETE con argumento de búsqueda queda pendiente. |

El alias de archivo enlaza un solo formato; la DS global QUALIFIED debe tener
exactamente sus campos y tipos CHAR/PACKED. Se reutilizan RecordAdapter, L400TXT1,
coerción decimal exacta y validación del codec. No hay UPDATE parcial/%FIELDS,
importación de formatos externos o formatos múltiples en esta tanda.

## Registro actual y posición

CHAIN/READ/READE exitosos establecen elegibilidad local sobre una identidad
estable del registro, distinta de sus valores de clave. SETLL, CHAIN sin
coincidencia y lectura que alcanza EOF la invalidan. Una mutación exitosa consume
esa elegibilidad; otro UPDATE/DELETE necesita una nueva lectura. Un rechazo por
validación/capacidad conserva el estado previo. No se simula un lock PF/LF.

Los duplicados de clave siguen permitidos y ordenados por ordinal de inserción.
CHAIN selecciona el primero; UPDATE/DELETE afectan sólo a la identidad capturada.
El contador de identidades no recicla la del registro eliminado; el límite de4096
se aplica a registros vivos, no a eliminaciones acumuladas.

La posición usa una marca de acceso independiente del índice mutable: inicio,
límite inferior, o después de la clave/identidad de la última lectura. Insertar
antes de esa marca no repite el registro anterior; borrar el actual no salta el
siguiente. Cambiar una clave conserva la marca anterior: el registro reindexado
puede aparecer después si queda por delante de ella. Es el contrato explícito de
este adaptador, no una promesa de posicionamiento IBM completo.

WRITE/UPDATE conservan FOUND/EQUAL/EOF; DELETE exitoso establece FOUND. El EOF
existente continúa hasta reposición explícita. `rewind` reinicia posición,
elegibilidad y estados sobre los registros actuales; no deshace sus cambios.

## Ausencia de cambios parciales por operación

Antes del commit se valida el registro completo: cantidad/nombres, tipos,
longitudes, precisión/escala y todas las claves. El codec codifica la fila entera
y se prepara un índice candidato antes de tocar filas, posición o contadores.
También se comprueban registro actual,4096 registros vivos por archivo,16MiB
acumulados de buffers vivos y capacidad de identidad.

Un error devuelto conserva datos, índice, posición, elegibilidad y contadores
de esa operación. Los efectos de sentencias anteriores del cuerpo permanecen,
incluidas ediciones del buffer RPG; no hay rollback automático del programa.
Esta atomicidad de validación en memoria no certifica durabilidad ante caídas.
No se ejecutan ensayos de crash/recovery ni el código F09 excluido.

`InputSession::records` entrega copias propias de buffers SDK validados, en orden
del índice actual. Los nombres InputFile/InputSession se conservan por compatibilidad
del API; la sesión contiene registros de trabajo mutables desde D07BF. No escribe
archivos del host ni altera los buffers iniciales del caller. Su export/import se
prueba con el lector D07BE, sin crear respaldos o tocar un PF/LF persistente.

## Evidencia

[record_mutations.rpgle](../../rpg_frontend/examples/record_mutations.rpgle)
actualiza un duplicado, elimina otro registro, agrega uno y cambia una clave.
Con los cuatro registros sintéticos existentes deja A/2 dos veces, C/3 y D/4;
subtotal6.00 y total13.00. El SDK y PRTF real generan una página en proceso.
El ejemplo original de lectura sigue produciendo subtotal5.00/total17.50.

```sh
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --example input_records -- --mutate
cargo test --manifest-path rpg_frontend/Cargo.toml --offline --test record_mutations
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-check -- \
  --input < rpg_frontend/examples/record_mutations.rpgle
```

PASS:194 tests Rust (114 frontend,54 sesión,26 nativo),17 nuevos:14 de integración
y3 del límite del modelo. Clippy all-targets -D warnings, formato de tres crates,
core sin features y dos ejemplos PASS. Se reubicó el módulo de tests señalado
por Clippy, sin deshabilitar lints.

Se comprueban cambios de clave/duplicados, identidad frente a un buffer editado,
marcas de lectura, falta/consumo de elegibilidad, contrato USAGE, estado EOF,
presupuesto de sentencias y conservación del prefijo. Casos inválidos de fila
(incluidas claves fuera de tipo/rango y campos faltantes/extra) comparan todo
el estado antes/después. Se verifica capacidad real de4096 registros sin cambio
parcial, límite agregado por fixture de presupuesto y4100 ciclos WRITE/DELETE
sin acumular registros muertos. Exportar no presta buffers internos.

No se añadieron dependencias ni bibliotecas del host. Dos PG live ignorados;
el SQL nativo/C existente pasa su regresión pero no demuestra I/O nativo.
Pendientes originales: DELETE por clave, opciones/tipos/formatos externos y
parciales aún no implementados, I/O nativo y combinación SQL. Persistencia PF/LF,
contexto del job/autoridad, locks/aislamiento/transacciones/concurrencia y aplicación
instalada siguen sin desarrollar/calificar aquí. SQL real/Db2, ISO/full/ARM64
pendientes. Los cinco archivos F09 permanecen intactos y excluidos; libxml heredado
sin cambios y XML no calificado. Sin merge, tags, Actions o backups nuevos.

Referencias primarias consultadas en el índice público para grafías, USAGE y
registro actual: [definición libre](https://www.ibm.com/docs/en/i/7.4.0?topic=specifications-free-form-file-definition-statement),
[operaciones](https://www.ibm.com/docs/en/i/7.4.0?topic=operations-operation-codes),
[UPDATE](https://www.ibm.com/docs/es/i/7.6.0?topic=codes-update-modify-existing-record),
[DELETE](https://www.ibm.com/docs/en/i/7.4.0?topic=codes-delete-delete-record),
[%FOUND](https://www.ibm.com/docs/en/i/7.4.0?topic=functions-found-return-found-condition)
y [lectura para actualizar](https://www.ibm.com/docs/en/i/7.5.0?topic=gfc-record-locking).
No se reintentaron accesos documentales denegados; el subconjunto y sus diferencias
se especifican arriba, sin afirmar compatibilidad IBM completa o locks reales.
