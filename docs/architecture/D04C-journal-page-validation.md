# D04C — páginas de observación JRN completas y validadas

R07/F06,26/10/2026. Se aplica el contrato ya fijado en
[D04A](D04A-journal-observation.md) y [D04B](D04B-journal-receivers.md), sin inventar
administración IBM DSPJRN/JRNRCV, retención o recuperación. No hay migración ni
cambio de autorización, conexión de datos o protocolo de servicio.

## Defecto y corrección

`postgres/journal.rs` obtenía MAXENT+1 filas para decidir HAS_MORE, pero validaba
sólo `.take(MAXENT)`. Una fila adicional con miembro/operación/actor u otra
metadata inválida podía anunciar continuación después de entregar un prefijo
válido. D04A exige rechazo de metadata malformada sin resultados parciales.

La reproducción unitaria extrajo esa iteración previa: una fila visible válida y
una adicional con miembro ausente **no** devolvían error. El recibo conserva el
FAIL esperado previo; no fue una prueba contra PostgreSQL ni una corrupción de
un motor. La corrección valida todo el resultado acotado antes de truncar la
página. La prueba original pasa después, junto con orden/identidad/campos de la
fila adicional. No se repite la reproducción ni se induce caída/señal alguna.

`l400::journal::Page::from_observed` se conecta al punto real de consulta existente.
Se conservan el PF permanente, autoridad *ALL, revalidación del binding y snapshot
administrativo read-only/repeatable-read. No toca la sesión SQL restringida ni la
transacción del job. La consulta y sus CASE acotados permanecen iguales; todas las
filas pasan a un modelo puro antes de devolver tablas. El commit continúa siendo
sólo del snapshot administrativo de lectura, nunca del compromiso del caller.
**Esa consulta no se ejecutó contra un motor en este bloque.**

## Envelope y consumidores

La página conserva las dos tablas D04A con las mismas columnas y valores de
paginación. El decoder compartido comprueba esquema exacto, longitud/count,
MAXENT1..128, enteros canónicos, orden estricto, mismo objeto/binding, campos
acotados y operación INSERT/UPDATE/DELETE. Rechaza imágenes/columnas adicionales,
metadata ausente, mezcla de objetos y consistencia/continuación incompatibles.
El timestamp sigue siendo texto acotado producido por el formatter existente;
no se convierte en fecha de commit ni se anuncia una validación temporal nueva.

Con más filas, NEXT_FROMSEQ sigue siendo **última secuencia visible +1**, no la
secuencia del lookahead. Se admiten huecos de asignación y snapshots posteriores
con commits antes invisibles debajo de ese número. HAS_MORE NO tampoco demuestra
completitud. No se fusionan snapshots ni se crea un watermark, cursor de
replicación, checkpoint o nuevo requisito de orden global de commits.

El modelo es sólo metadata de presentación: sus Binding/ObservedEntry no son
handles, pruebas de PF, permisos o una identidad autenticada. Un actor SQL
almacenado no se resuelve mediante NSS ni se convierte en un usuario Unix.
Una página vacía del wire no inventa un binding que las tablas no contienen.

CLI `l400cmd` utiliza el decoder antes de presentar un éxito L400DSPJRN; un envelope
inválido produce error/exit1, y una respuesta fallida no muestra filas. La salida
de los demás comandos, incluido historial, conserva su implementación anterior.
En consola, la misma respuesta pasa al pager ya existente: PageUp/PageDown muestran
los campos completos y F4 recupera la consulta original para prompting. Se conserva
la advertencia sobre secuencia/actor/nombres actuales. Un error elimina la página
vieja; no se muestra texto de éxito arbitrario del response como validación.
No se agrega otro dispatcher o un modo offline que evite las autoridades del
servicio. No se envían consultas automáticas al mover páginas.

## Evidencia y frontera de ejecución

Una única fixture del envelope D04A alimenta modelo, CLI y consola. El modelo
compara la salida del productor de tablas con esa fixture, prueba lookahead,
límites/i64MAX, página vacía, huecos y commits tardíos; prueba además tablas,
campos/identidades/orden/continuaciones inconsistentes. Los dos formateadores
consumen realmente ese decoder, sin mocks de sus resultados.

```sh
cargo test --offline --locked -p l400 --lib journal:: -- --test-threads=1
cargo test --offline --locked -p l400 --bin l400cmd journal_cli_tests \
  -- --test-threads=1
cargo test --offline --locked -p os400-tui --lib journal_view_tests \
  -- --test-threads=1
```

Se ejecuta el **formateador CLI en su test binario**, no main/IPC instalado.
La consola usa estado UI local, un cliente nunca conectado y TestBackend80/132;
no llama execute_command/execute_runtime, SignOn ni un servidor. No son pruebas
de autenticación/autoridad/aislamiento entre usuarios ni de PostgreSQL/Db2 real.
Los puntos de llamada reales de backend/main/consola están conectados y compilados;
la aceptación de esos recorridos instalados sigue NOT_RUN.

PTF no tenía algoritmo/envelope/trust metadata especificados: D13A–F sólo definen
staging unsigned. No se eligió criptografía ni se fabricaron estados UNKNOWNKEY,
REVOKED o EXPIRED sin esa semántica. La referencia IBM ya revisada en [D07EP](D07EP-own-service-admission.md) sobre firmas de
objetos distingue procedencia/integridad de ejecución, pero no fija el envelope de
estos archives Linux/400. Ese diseño pendiente no bloquea este contrato JRN ya
existente. AUTL, firma/trust persistente, keys y políticas no se modifican.

Siguen fuera: objetos JRN/JRNRCV activos/rotación/retención/replay/recovery,
F09/historial detenido y sus cinco archivos, Worker/CALL/runtime instalado,
motor/SDK Db2, hostsecurity, nuevas credenciales, ISO/full/ARM64/musl y Oracle.
No se reintentan fuentes IBM403. No se declaran auditoría de seguridad o journal
operacional completos por validar páginas de observación.

## Cierre local

14 pruebas focalizadas PASS (nueve core/modelo/backend, dos del formateador CLI
y tres de consola;13 nuevas), con el fallo unitario previo conservado. Clippy
core/CLI/TUI lib+tests `-D warnings`, formato sólo de archivos tocados y build
del CLI PASS. No suite completa del producto. Reserva256MiB y31 piezas previas,
base/F09/.a.gz/checkouts ajenos preservados, sin limpieza de cachés; un único
delta fuente nuevo verifica reconstrucción independiente. Publicación normal
en WIP/PR17 draft/develop; sin merge, tags, deploy, Actions u Oracle.
