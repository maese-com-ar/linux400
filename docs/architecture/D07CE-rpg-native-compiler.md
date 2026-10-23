# D07CE: compilador de artefactos nativos RPG

Base: `634402e4b7dd3cbb7ce011cd805b25a94fbdd77c` (D07CD), 23/10/2026.
Requisito original R09/F07: poder construir un programa fuente, además de
emitir texto Rust/C o recompilar los ejemplos fijos de Cargo. El nuevo
[rpg-compile](../../rpg_frontend/src/bin/rpg-compile.rs) produce una biblioteca
estática y el header del mismo fuente usando el backend y
[ABI C existentes](D07AU-rpg-c-abi.md). No añade semántica al lenguaje.

## Revisión de PF/LF persistentes

La revisión fue de código, sin ejecutar el runtime ni la tarea F09 excluida.
[db.rs](../../libl400/src/db.rs) ya tiene PhysicalFile sobre sled/BDB y CRUD
con autoridades, objetos, catálogo y miembros. Es incorrecto atribuir todo ese
CRUD a F09 o decir que sólo existe el modelo en memoria. PostgreSQL es otra
ruta de servicio; Db2 continúa pendiente del objetivo.

El puente RPG/PF no tiene aún un contrato completo para implementarlo aquí:

- PfSchema conserva nombre/tipo/longitud/texto; no define la escala decimal y
  codificación general de la fila tipada. validate_write valida KEY/DATA;
  no equivale al codec estructurado L400TXT1 con claves compuestas de RPG.
- write_rcd modifica y hace flush del PF antes de borrar/agregar las entradas LF.
  Falta definir atomicidad de datos/índices y la migración del formato. Su
  recuperación requiere decisiones y no se ensayó ni se sustituyó por otro store.
- Crear/abrir/escribir depende de autoridad/contexto, catálogo y xattrs existentes.
  storage también comparte contexto de backups/quiesce. No se extrajeron rutas
  que quitaran esos controles para probar persistencia aislada.

Por esas dependencias se eligió el compilador independiente. No se implementó
persistencia alternativa, ni se tocó o reformuló el circuito F09 denegado. El
inventario conserva PF/LF persistentes tipados como integración pendiente,
separada de la calificación de registros de trabajo en memoria de D07CD.

## Contrato del driver

`--profile free|column` es obligatorio y explícito: RPG-FREE1 o RPG-COLUMN1,
sin inferir formato ni afirmar RPG/IBM i completo. El fuente es UTF-8 de hasta
65536 bytes. Se compila/valida el cuerpo completo y el prefijo/layout C antes de
crear el directorio de salida. SQL e I/O necesitan sus contextos propios y se
rechazan aquí; no se emite un cuerpo parcial que parezca correcto.

El caller proporciona Rustc de confianza, un `.rlib` ya construido de
l400-rpg-frontend y su directorio de dependencias con la misma toolchain/host.
El driver no descarga ni instala compiladores. Pasa rutas/argumentos directamente
al compilador, sin shell. La versión/compatibilidad binaria sigue el contrato
Rustc; el driver no certifica por sí solo la procedencia de herramientas o rlibs.

`--out-dir` debe ser nuevo y su padre existir. Nunca reemplaza archivos o
directorios previos. Escribe NAME.rs, NAME.h, l400_rpg_v1.h, libNAME.a y logs
rustc.stdout/rustc.stderr. Usa staticlib, edición 2024, optimización 2 y sin debug
del host; los diagnósticos RPG conservan sus ubicaciones explícitas. Rustc reporta
las bibliotecas nativas requeridas para el linker C en rustc.stderr.

Exit 0 sólo después de un compilador exitoso, archivo de biblioteca no vacío y
BUILD_OK. El marcador L400RPGSTATIC1 declara perfil/prefijo/ABI/tamaño y
BUILT_NOT_INSTALLED; **no es firma, identidad de objeto, autoridad ni un manifiesto
de instalación**. Errores devuelven 2. Argumentos/fuente/layout/dependencias
inválidos no crean salida; un fallo del compilador conserva la salida parcial y
sus logs, sin BUILD_OK ni mensaje de éxito. No reintenta ni limpia archivos del
caller. Tampoco ejecuta el programa generado.

## Uso reproducible

Ejecutar desde el repositorio; escoger un directorio target con espacio y dos
directorios de salida que no existan. Se necesita la toolchain estable y las
dependencias del lock disponibles localmente. No hay descarga en estos comandos.

```sh
export CARGO_TARGET_DIR=/tmp/l400-rpg-driver-target
export CARGO_INCREMENTAL=0
export RUSTFLAGS='-C debuginfo=0'
cargo build --locked --offline --manifest-path rpg_frontend/Cargo.toml --lib --bins
"$CARGO_TARGET_DIR/debug/rpg-compile" --profile free --prefix invoice \
  --source rpg_frontend/examples/compiler_invoice.rpgle \
  --runtime-rlib "$CARGO_TARGET_DIR/debug/libl400_rpg_frontend.rlib" \
  --dependency-dir "$CARGO_TARGET_DIR/debug/deps" \
  --out-dir /tmp/l400-invoice --rustc rustc
python3 rpg_frontend/tests/native_compiler/check.py \
  --compiler "$CARGO_TARGET_DIR/debug/rpg-compile" \
  --runtime-rlib "$CARGO_TARGET_DIR/debug/libl400_rpg_frontend.rlib" \
  --dependency-dir "$CARGO_TARGET_DIR/debug/deps" --rustc rustc \
  --out-dir /tmp/l400-rpg-driver-check
```

El [harness](../../rpg_frontend/tests/native_compiler/check.py) usa el driver real
y Rustc, obtiene sus flags native-static-libs, compila los callers C11 con
warnings como errores y los ejecuta. Sus subprocess reciben argv, nunca shell.
Sus archivos/resultados pertenecen exclusivamente al nuevo out-dir.

## Evidencia y límites

22 verificaciones de argumentos/fuentes/dependencias, salida existente, fallo
real de Rustc y dos circuitos completos compilador→linker→caller C. El fuente
libre incluye procedimiento tipado y DS local: 25.00 y, más allá de binary64,
18014398509481984.06. Entrada decimal no canónica y overflow retornan códigos
tipados sin cambiar bytes/longitudes de salida. El perfil de columnas conserva
loops/ITER/LEAVE/RETURN, total 0.40, N6 y diagnóstico físico en línea22.
Regresión: 220 tests Rust del frontend; Clippy all-targets -D warnings y formato.
Un warning inicial de Clippy sobre chunks_exact se corrigió usando as_chunks.
Dependencias y locks sin cambios; build/test offline, sin l400/libl400 en el grafo.

Estos son artefactos nativos **reales del host**, con datos sintéticos. No es un
*PGM/*MODULE instalado, ni binding ILE general, CALL, autoridad/revisión de objeto
PDM/SEU, debugger nativo, SQL real/Db2, PF/LF persistentes, spool, historial,
ISO/full/ARM64 o durabilidad aceptados. No se calificó enlazar múltiples archivos
staticlib Rust en una misma aplicación. F09/cinco archivos se preservan intactos;
SLS/TIMI excluidos, Code for IBM i/TN5250 futuros y fuera del cierre actual.
