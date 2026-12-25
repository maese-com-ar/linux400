# D07CH: productor RPG con bindings y enlace real

Base: `10f0c130f289e6d5192415ca09fd8dde706c4c5b` (D07CG), 23/10/2026.
R08/R09/F07: adaptar el productor a input/output y llevar bindings explícitos al
compilador. Ahora [rpg400c](../../source_tools/src/bin/rpg400c.rs) produce un ELF
final real. **No lo instala, registra ni ejecuta.** D07CG conserva su modo de
objeto de enlace; no se renombra un relocatable para presentarlo como programa.

## Biblioteca compatible: evidencia nueva

Se encontró una biblioteca real antigua en build-source/target/debug del entorno
guardado. Su staticlib de227713524 bytes declara Rust1.99.0 y no define
l400_finish_program. No se modificó ni se completó con funciones ficticias.
Su rlib también fue rechazado por el compilador real al intentar el enlace.

La construcción actual pudo hacerse **offline y sólo como biblioteca**. Antes,
`cargo build --locked` detectó el lock raíz desactualizado: faltaba únicamente la
dependencia ya declarada source_tools→sha2. Se reconcilió esa relación; ninguna
versión, paquete, checksum o dependencia registry cambió. Luego
`cargo build --locked --offline -p l400 --lib` pasó con Rust1.99.1.

Los fuentes de producción se materializaron desde Git publicado; no se copiaron
los cinco archivos F09 pendientes de otro checkout. Se revisó build.rs: sin
feature BerkeleyDB retorna antes del build nativo. No se ejecutaron tests del
core, servicio, programa generado, instalación, publicación de objetos o F09.
Los artefactos nuevos se construyeron en un target propio; el runtime del entorno
y sus bibliotecas anteriores quedaron intactos.

## Transporte L400RPGARGV1

[EntrySpec](../../source_tools/src/compiler.rs) captura perfil free/column,
prefijo, SHA256 del fuente y listas ordenadas PARAMETERS/RESULTS. Reutiliza
Bindings y Revision, sin nueva dependencia. Su formato canónico tiene ocho
líneas, END y LF final; máximo8KiB, hasta64 nombres por dirección y `-` para
lista vacía. Rechaza campos desconocidos/desordenados, duplicados, hashes/nombres
no canónicos, datos extra y límites excedidos.

prepare compara los bytes actuales del fuente por SHA256 antes de emitir.
Un cambio de igual longitud también invalida el descriptor; no se liga otra
revisión silenciosamente. Valida esquema, prefijo y nombres con el frontend
real. Errores de opciones son metadata, sin fabricar una ubicación de fuente;
los errores reales del lenguaje conservan alias/línea/columna del parser PDM.

El descriptor **no es identidad, firma o autoridad de objeto**. No contiene
paths, comandos o grants. El hash de contenido no sustituye la revisión,
atributos/record dates y autoridad del miembro autenticado. El worker instalado
todavía debe capturar/revalidar esos contratos existentes.

## Contrato del productor

`--input FILE --output NEW_FILE` son los nombres del contrato instalado actual.
El modo programa es el predeterminado y requiere además el descriptor y paths
explícitos del toolchain. La captura se usa así:

```sh
rpg400c --mode capture --input invoice.rpgle --profile free --prefix invoice \
  --parameters PRICE,QTY --results TOTAL > invoice.bindings
```

Para compilar, se suministran `--bindings`, `--frontend-rlib`,
`--frontend-dependencies`, `--frontend-sha256`, `--runtime-rlib`,
`--runtime-dependencies`, `--runtime-sha256` y opcionalmente `--rustc`.
Son paths seleccionados por el caller, no inferidos de una observación o del
fuente. Cada rlib debe ser regular, no vacío, hasta512MiB y coincidir con su pin
SHA256. El pin identifica bytes, no procedencia o confianza administrativa.
No se acredita cierre criptográfico de directorios de dependencias ni carreras
frente a cambios externos; las pruebas usan artefactos propios sin modificación.

La emisión linked usa **imports de las funciones del crate l400 real**, sin
declaraciones sustitutas ni implementaciones nuevas de contexto/estado/retorno.
Rustc recibe ambos extern y directorios de dependencias; verifica compiler/crate
metadata, arquitectura y firmas. Se usa panic=abort, coherente con el perfil
nativo instalado del core. No se desactiva ninguna comprobación del compilador.

El productor valida todo antes de crear su workspace privado nuevo. Emite Rust,
descriptor y logs allí, llama Rustc mediante argv sin shell y comprueba el ELF
final con el predicate compartido. Exige archivo ordinario, una sola referencia,
sin setid, ejecutable y hasta128MiB. No asigna xattrs, catálogo o autoridad.

Nunca reemplaza output existente. El resultado se enlaza al nuevo nombre sin
overwrite; después se retiran sólo sus intermediarios propios. Un fallo de
Rustc conserva el workspace nuevo y logs, sin output falso. Si falla limpieza o
sync tras existir output, informa ese estado para inspección y no reintenta.
El guardado de bytes de compilador es distinto de publicación catalogada.

## Reproducción sin ejecutar los programas

Con toolchain estable y dependencias existentes en caché:

```sh
export CARGO_INCREMENTAL=0
export RUSTFLAGS='-C debuginfo=0'
cargo build --locked --offline -p l400 --lib --target-dir /tmp/l400-core-build
export CARGO_TARGET_DIR=/tmp/l400-rpg-build
cargo build --locked --offline --manifest-path rpg_frontend/Cargo.toml --lib --bins
cargo build --locked --offline --manifest-path source_tools/Cargo.toml --bin rpg400c
python3 source_tools/tests/native_producer/check.py \
  --compiler "$CARGO_TARGET_DIR/debug/rpg400c" \
  --frontend-rlib "$CARGO_TARGET_DIR/debug/libl400_rpg_frontend.rlib" \
  --frontend-dependencies "$CARGO_TARGET_DIR/debug/deps" \
  --runtime-rlib /tmp/l400-core-build/debug/libl400.rlib \
  --runtime-dependencies /tmp/l400-core-build/debug/deps \
  --rustc rustc --out-dir /tmp/l400-rpg-producer-check
```

El harness calcula los pins y sólo inspecciona los programas con readelf/nm;
no usa ldd ni invoca sus entradas. Capture/link/rechazos son reales, no mocks.
Los directorios de comprobación deben ser nuevos.

## Resultado y frontera vigente

PASS:231 tests frontend y103 source_tools, cinco nuevos de transporte/diagnóstico;
Clippy all-targets -D warnings y formato.15 controles del productor enlazan
FREE1862280/COLUMN1871048 bytes x86_64, entrypoint no nulo y las cuatro FFI reales
definidas. Sin atributos de catálogo ni hardlinks temporales restantes. Verifican
salida existente intacta, fuente obsoleta, pin incorrecto, diagnóstico real6:7 y
rechazo del runtime anterior sin output.17 regresiones de objeto y22 de archive
con callers C puros también pasan; esos callers no son ejecución del ELF nuevo.
Un warning de Clippy se corrigió sin cambiar el comportamiento del productor.

La biblioteca compatible, el enlace y el productor dejaron de ser el bloqueo
anterior. Sigue pendiente **integración de código** en Toolchain/compile worker:
configurar y validar paths/pins confiables, transportar el descriptor desde el
miembro autorizado, agregar los argumentos privados y registrar metadata/comando
y despacho PDM/SEU. Esas rutas siguen sin cambios; no hay compilador operativo
registrado por esta entrega.

Después corresponde la **aceptación instalada**: revisión/autoridad/versiones,
publicación, listados, CALL, contexto/CPF y conservación del programa anterior
bajo las validaciones existentes. No se ejecutó nada de ese circuito ni se
infirió permiso para F09. Sus cinco archivos/ensayo siguen intactos, sin
equivalente. No hay aceptación G07/A03, PF/LF tipados, Db2, ISO/full/ARM64,
multiusuario o reinicio por este enlace. SLS/TIMI excluidos; Code for IBM i y
TN5250 continúan futuros fuera del cierre actual.
