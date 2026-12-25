# Revisión DELETE y paquete de validación del READ — 28/10/2026

## Estado de evidencia

READ por clave está escrito en `be537d39d436b44ec5c5a978b45d692b40eb1ce6`,
revisado por código y con dos regresiones Rust escritas. **No fue compilado ni
ejecutado en Rust.** La declaración anterior no cambia por los controles
estáticos nuevos. Se preservan su código y fixtures byte a byte.

El auditor [audit_cobol_record_candidate.py](../../scripts/dev/audit_cobol_record_candidate.py)
se ejecutó con Python y el `cc` ya disponible, sin red ni instalación:

- Cuatro pares fuente/configuración — SCANREC, EDITREC, SCANSQL y EDITSQL —
  coinciden en SELECT, FD/PIC, orden DDS, clave no nullable e indicadores.
  Sus buffers son25 bytes FD y5 de flags. Son cuatro fixtures, no cuatro
  ejecuciones COBOL ni una prueba del precompilador Rust.
- Las declaraciones Rust `repr(C)` de Context/Context2 y el bridge C son
  idénticos a la base publicada737bbdc8. Es comparación de fuente: no se midió
  el layout compilado de Rust ni se ejecutaron callbacks.
- Cuatro instanciaciones de las plantillas C reales pasaron
  `cc -std=c11 -Wall -Wextra -Werror -pedantic -fsyntax-only`.
  Entradas/ABI/tamaños provienen de fixtures; contrato y cardinalidad/tamaño SQL
  son valores sintéticos explícitos. No se ejecutó el generador Rust, ni se
  produjo un objeto, enlace, módulo o ejecutable.

La evidencia JSON registra hashes de los cuatro archivos Rust revisados,
fixtures, plantillas materializadas y los comandos exactos. El resultado se
llama `STATIC_CHECKS_OK`, con `rust_compiled=false`, `rust_tests_executed=false`,
`modules_produced=false`, `modules_executed=false`. No es PASS de READ.

## Revisión del recorrido DELETE: existente y faltante

| Capa | Código observado | Cambio candidato todavía no implementado |
| --- | --- | --- |
| Parser COBREC1 | `mod.rs` prohíbe DELETE globalmente y emite operaciones1–7. WRITE/REWRITE usan operandos de registro mediante `op >=6`. | Reconocer sólo `DELETE archivo RECORD END-DELETE`, ACCESS SEQUENTIAL, sin INVALID KEY/FROM/FORMAT ni acceso dinámico en este corte. El operando debe ser el archivo, no el FD; cambiar el criterio `op >=6` por operaciones explícitas antes de añadir8. |
| Bridge y contexto | C rechaza `op>7`; Context ABI1 y Context2 ABI2 comparten callback. | Mantener ambas estructuras y sus tamaños; admitir8 sólo bajo contrato exacto del módulo. No cambiar A3/E2/ABI3 ni aceptar módulos históricos con otro contrato. |
| Callback Rust | READ por clave ahora decodifica sólo la clave;6/7 decodifican FD/flags completos. | DELETE no debe decodificar ningún campo ni indicador; sí debe validar spans ABI, presupuesto y estado fallido/completado. Un resultado con datos es un acuse inválido; no copiar FD/flags ni reintentar. |
| Adaptador COBOL | `libl400/src/cobol_records.rs` administra handle, I-O, current/current_key, EOF y sesión prestada; admite1–7. | Traducir8 a `L400RCD OP(DELETE) ID(cursor)` sin VALUES/KEYS/BEGIN/COMMIT/ROLLBACK; exigir estado/capacidad del caller y lectura previa elegible. Definir con evidencia primaria la invalidación tras otras E/S, incluso fallidas. |
| Backend existente | `postgres/records.rs::cursor_current` verifica modo update, current, identidad de transacción y xmin/ctid; vuelve a adquirir el lock `FOR UPDATE`. DELETE exige PF y usa miembro+RRN; limpia current y conserva Position. | Reutilizarlo. No eliminar restricciones PF ni inferirlas del nombre configurado. No agregar conexión, job o dispatcher paralelo. Esta revisión de fuente no califica PostgreSQL ni Db2 reales. |
| Fixture COBOL | `cobol_records/tests.rs::command` sólo admite WRITE/UPDATE después de READ/CHAIN. `Cursor.next` es un índice sobre una lista reconstruida de claves. | Añadir el comportamiento DELETE al fixture explícito y corregir su modelo de continuación: borrar una fila anterior reduce la lista y puede saltar la siguiente si se conserva el índice. No copiar ese índice al runtime. |
| Fixture RPG | Ya admite DELETE y borra la fila, pero usa igualmente posición por índice en su colección reconstruida. El test existente hace CHAIN después del borrado. | Añadir un caso READ→DELETE→READ que observe la continuación sin reposicionar; el CHAIN actual no acredita esta propiedad. No confundir un cambio al fixture con un arreglo demostrado del backend. |

La revisión de `postgres/records.rs` muestra que Position se guarda como claves
y RRN, separada de current; DELETE no la sustituye por un índice de lista.
Esto explica por qué un fixture de índice ingenuo no representa esa frontera.
Es una inferencia del código, no una ejecución del motor.

La evaluación de READ también mantiene un límite: sus regresiones llaman al
callback Rust con bytes deliberadamente inválidos. El COBOL generado mueve los
indicadores antes de invocar el callback; sin ejecutar el productor GnuCOBOL no
se afirma cómo trata ese MOVE una representación numérica inválida.

## Contrato IBM i: lo accesible y los bloqueos

No se reabrieron las URLs de DELETE/READ/START/Sequential Access Mode/FILE STATUS
que ya devolvieron403, ni se intentaron otras rutas para obtener el contenido
denegado. Las búsquedas oficiales nuevas permitieron identificar referencias:

- [Sequential Access Mode, IBM i7.5](https://www.ibm.com/docs/en/i/7.5.0?topic=statement-sequential-access-mode): el extracto indexado menciona el registro recuperado y su eliminación lógica. No ofrece las reglas completas de elegibilidad.
- [Processing Logical File as Indexed Files](https://www.ibm.com/docs/en/i/7.5.0?topic=files-processing-logical-file-as-indexed): el extracto advierte reglas FORMAT/DUPLICATES para RANDOM/DYNAMIC. No se extrapolan a SEQUENTIAL ni se habilita LF por analogía.
- [Using Commitment Control](https://www.ibm.com/docs/en/i/7.5.0?topic=files-using-commitment-control): el extracto menciona locks de cambios/borrados hasta COMMIT/ROLLBACK. No se usa como calificación del backend local.

Se intentó una lectura de las dos últimas páginas independientes; ambas
devolvieron403. No se reintentaron. Sólo sus extractos de búsqueda se leyeron;
**no** se atribuye lectura del cuerpo de las páginas. No se transfirió semántica
de Enterprise COBOL z/OS/Linux ni de GnuCOBOL a IBM i.

Quedan por verificar en fuente primaria accesible: sintaxis exacta aceptada en
el corte; último READ exitoso y cómo otras E/S fallidas afectan su elegibilidad;
FILE STATUS aplicables a cada condición; contenido del área y posición tras
borrar; restricciones de LF/FORMAT y bloqueo/compromiso. La propuesta local no
es por sí misma ese contrato. Por eso DELETE continúa rechazado en producción.

## Matriz necesaria para el próximo incremento

| Caso | Aserción requerida sobre el circuito real con almacenamiento sintético |
| --- | --- |
| Operando/sintaxis/acceso | Archivo configurado exacto; RECORD/END-DELETE exigidos; rechazo de otro archivo, FD como operando, frases no soportadas y DYNAMIC. Sin fallback a disco. |
| Elegibilidad | I-O y READ exitoso; sin READ, después de EOF, INPUT, archivo cerrado y TX inactiva no envían DELETE. Status definitivos pendientes del contrato primario. |
| FD/flags ajenos | Key/campos/indicadores inválidos no se decodifican para DELETE; spans de longitud incorrecta sí se rechazan. Bytes se conservan tras el acuse sin registro. |
| Iteración | Tres filas mínimo, READ→DELETE→READ→DELETE→READ, sin CHAIN/reposición; comprobar que ninguna fila se salta. También orden inverso del LF para lecturas, sin conceder borrado LF. |
| Compromiso/rollback | Ningún BEGIN/COMMIT/ROLLBACK implícito. Borrado visible en la unidad sintética actual; rollback explícito restaura la fila; el viejo current no se reutiliza en una generación nueva. |
| Miembros/jobs | Misma clave en M1/M2 y dos sesiones/jobs propios: sólo el miembro y caller originales cambian; no se adoptan cursores ni locks ajenos. |
| Cancelación/incertidumbre | 57014, TX fallida o efecto Unknown terminan o bloquean el alcance según contrato existente; un solo intento, cero reconexión/cleanup/replay. No se simula una recuperación instalada. |
| Acuse/ABI | ABI1 y ABI2 válidos; contrato/versión/span falsos, datos inesperados, status no admitidos y repetición tras finalizar no llegan a un segundo efecto. |

Estos casos son un paquete de trabajo revisado, **no tests escritos ni corridos**
de DELETE. La matriz identifica qué deberá observar una prueba, sin sustituir
el backend ni asumir que sus garantías ya están demostradas.

## Validación pendiente en el entorno autorizado

El runner [validate_cobol_keyed_read_candidate.sh](../../scripts/dev/validate_cobol_keyed_read_candidate.sh)
requiere un checkout limpio que contenga737bbdc8 y herramientas/cachés ya
configuradas por la tarea independiente `01a18023-8773-7730-99a5-29a93fe2c028`.
No configura ese entorno. Todo Cargo usa `--offline --locked --no-default-features`;
no se seleccionan features nativas. Registra SHA, versiones, comandos, logs y
salida de cada paso en un directorio nuevo, y se detiene ante el primer fallo.

```sh
bash scripts/dev/validate_cobol_keyed_read_candidate.sh /workspace/validacion-read-nueva
```

Pasos exactos: auditor Python/CC; rustfmt de los tres archivos cambiados;
`cargo test --manifest-path rpg_frontend/Cargo.toml --lib --no-default-features --locked --offline cobol_records -- --test-threads=1`;
`cargo test --manifest-path Cargo.toml -p l400 --lib --no-default-features --locked --offline cobol_records::tests -- --test-threads=1`;
Clippy de lib/tests de esos dos paquetes, con `-D warnings` y las mismas
restricciones. Las pruebas caller seleccionadas usan Session/JobDriver/Server con
almacenamiento y recibos sintéticos, sin features GnuCOBOL ni runtime instalado.

Aquí sólo se comprobó sintaxis del runner mediante `bash -n`; **no se ejecutó**
ese runner ni sus pasos Rust. Un éxito futuro del runner se llama
`FOCUSED_CHECKS_OK`: no completa el gate TUI/sistema, el plan, compatibilidad IBM i,
ejecución nativa ni aceptación instalada, y no autoriza publicación automática.
Si falta una dependencia offline, se entrega ese bloqueo a la tarea de
configuración; no se quita `--offline` ni se reintenta una descarga denegada.

No se modificó READ después del commit local previo. No se habilitaron DELETE,
backend durable17, DDS/SFLCTL, PTF o políticas nuevas. Sin publicación, módulos
nativos, F09, instalación, Db2 real, Oracle, software factory, CI ni despliegue.
