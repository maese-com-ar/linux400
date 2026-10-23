# D07CF: diagnosticar, localizar, corregir y compilar RPG

Base publicada: `6a25ea231d94682067b81c3d86240dc35e81eeff` (D07CE).
Requisito R08/F07: errores de compilación navegables, corrección y conservación
del resultado utilizable. Esta entrega conecta el diagnóstico del
[driver nativo](D07CE-rpg-native-compiler.md) con contratos existentes de PDM/SEU,
y completa ese circuito **local**, sin registrar ni ejecutar objetos instalados.

## Límites de integración encontrados

La revisión de código encontró estas dependencias concretas, sin ejecutar el
runtime ni el circuito F09 excluido:

- [source_compile](../../os400-tui/src/screens/source_compile.rs) despacha
  C/CL/COBOL/PF/LF y valida opciones/revisión mediante runtime autenticado.
  No registra ni despacha un compilador RPG. No se añadió un fallback local.
- El [importador de compiladores](../../libl400/src/compiler.rs) espera ELF de
  programa o módulo ET_REL. La staticlib `.a` de rpg-compile no satisface ese
  contrato; no se renombró como ELF ni se declaró *PGM/*MODULE.
- CALL instalado y la ABI C local L400RPGCALL1 son contratos distintos. Faltan
  entrada/argumentos/contexto del programa RPG instalado y su enlace antes de
  poder importar y llamar ese resultado. No se infirieron por nombres o hashes.
- PDM/SEU ya tiene diagnósticos con siete columnas, selección de fuente y hash;
  STRSEU ya aloja RpgReferences en F21 y procesa Action::Locate. Eso permite
  completar presentación/navegación sin tocar compilación instalada, historial,
  catálogo, autoridad, jobs o recuperación.

No se atribuyen todas las brechas a F09: el formato de artefacto y el contrato
de invocación instalado siguen pendientes propios. La operación de historial/
recuperación denegada y sus cinco archivos permanecen intactos, sin equivalente.
PF/LF tipados, autoridades y atomicidad conservan el diagnóstico D07CE; no se
inventó un formato ni se agregó otra persistencia.

## Diagnóstico del driver compatible

`Diagnostic::compiler_output(alias)` representa una observación como:

```text
source.rpgle:6:7: error: Expected an expression
```

`rpg-compile` usa ese formato para errores del fuente, sin anteponer un texto que
impida reconocer el alias. Los demás errores mantienen el prefijo rpg-compile.
El mensaje y posición proceden del frontend real; no se analiza de nuevo su
texto Display para adivinar coordenadas. El alias explícito no concede acceso:
ningún lector abre archivos a partir de esa línea.

Se rechazan aliases vacíos/con controles o mayores de4096 bytes y posiciones
fuera de1..65537. El mensaje se limita a2048 bytes sin cortar UTF-8 y sustituye
controles por espacios. Si el alias no admite ese formato, el driver entrega un
error humano sin convertirlo en una observación localizada. Exit2, stdout vacío
y ausencia de out-dir en fallos de fuente se conservan; no se lanza Rustc.

Las pruebas compilan el [parser puro existente](../../libl400/src/compiler/diagnostics.rs)
con adaptadores de su tabla de datos y SHA256, sin incluir el servicio ni acciones
de spool. Reconoce los errores emitidos, conserva SOURCE/FILE_ID/SOURCE_SHA256/
LINE/COLUMN/LEVEL/MESSAGE y rechaza aliases no declarados. Etiquetas locales de
la prueba no son objetos ni autoridad autenticados. No se simula un endpoint,
una sesión, instalación ni aceptación de PDM/SEU.

## F21 existente: localizar errores del frontend

La fase de error de RpgReferences retiene la posición tipada además del mensaje.
Enter verifica el snapshot completo contra el buffer actual antes de devolver
Action::Locate, el mismo contrato que ya procesa STRSEU. No entrega referencias
parciales tras un fallo, no guarda fuente, no elige otro perfil ni ejecuta SQL/I/O.
Si el buffer cambió, incluso con igual longitud, deshabilita el salto hasta
reabrir/reanalizar. F4, cancelación y eventos release conservan su comportamiento.

Para errores se aplica la política conservadora de STRSEU: fila física y columna
ASCII sin tabs; una línea Unicode/tabulada o columna inválida salta al inicio de
la línea, sin inventar una unidad visual. El widget muestra que Enter puede
localizar; tras invalidarse el snapshot quita esa indicación. La única edición
en STRSEU es el texto de estado: ahora dice posición de fuente, que incluye tanto
símbolos como diagnósticos. No se cambió su ruta de ejecución ni autenticación.

## Circuito funcional verificado

[check.py](../../source_tools/tests/compiler_workflow/check.py) usa una fuente
de negocio real del perfil declarado con el error `Total=;`. Invoca el driver,
captura stderr y comprueba que no haya salida ni artefacto falso. El
[preview](../../source_tools/examples/compile_diagnostic_preview.rs) compara esa
observación con el frontend y usa el widget/Frame reales con TestBackend, sin
abrir terminal. Devuelve6:7/offset190 y comprueba rechazo del buffer cambiado.

El script inserta la expresión correcta en la posición localizada; exige que
los bytes resultantes sean exactamente los del ejemplo original. Compila la
fuente corregida con Rustc, enlaza el caller C11 real con warnings como errores
y lo ejecuta. El resultado exacto es18014398509481984.06. Reintenta luego la
compilación inválida contra el destino existente y verifica hashes idénticos
de biblioteca/header/módulo/marker/caller; el caller anterior continúa pasando.
La navegación rechaza también intentar usar el error anterior sobre la fuente
corregida. Son ocho pasos reales de diagnóstico/build/navegación/link/llamada,
con datos sintéticos, sin jobs ni CALL instalado.

```sh
# Compilar ambos componentes offline al mismo target con espacio suficiente.
export CARGO_TARGET_DIR=/tmp/l400-rpg-diagnostics-target
export CARGO_INCREMENTAL=0
export RUSTFLAGS='-C debuginfo=0'
cargo build --locked --offline --manifest-path rpg_frontend/Cargo.toml --lib --bins
cargo build --locked --offline --manifest-path source_tools/Cargo.toml \
  --example compile_diagnostic_preview
python3 source_tools/tests/compiler_workflow/check.py \
  --compiler "$CARGO_TARGET_DIR/debug/rpg-compile" \
  --preview "$CARGO_TARGET_DIR/debug/examples/compile_diagnostic_preview" \
  --runtime-rlib "$CARGO_TARGET_DIR/debug/libl400_rpg_frontend.rlib" \
  --dependency-dir "$CARGO_TARGET_DIR/debug/deps" --rustc rustc \
  --out-dir /tmp/l400-rpg-diagnostic-check
```

out-dir debe ser nuevo. Herramientas/rlib/deps son explícitos y de confianza,
con la misma toolchain/host; no se descargan ni instalan. Los recibos/hashes no
prueban procedencia, autoridad, causalidad completa de build o reproducibilidad
binaria. No se calificó la carrera entre modificaciones externas de archivos.

PASS:223 tests del frontend y98 de source_tools; ocho tests nuevos, más dos tests
existentes del parser incluido. También22 controles del driver anterior, el
circuito de ocho pasos, Clippy all-targets -D warnings y formato en ambos crates.
Dependencias/locks sin cambios. Dos expectativas antiguas «Enter no hace nada
en error» se actualizaron para comprobar la nueva localización sin referencias
parciales; los fallos y resultados posteriores permanecen en evidencia.

## Próximo hito funcional y dependencias

El circuito local **error→posición→corrección→artefacto nativo→caller C**, con
resultado anterior conservado ante error, queda cubierto. No cierra G07.
El próximo hito de producto es **compilar y llamar RPG desde un miembro catalogado
en PDM/SEU, sin shell**, con error navegable y programa anterior utilizable.
Requiere, en este orden:

1. Definir el artefacto ELF y la entrada/argumentos/contexto RPG compatibles con
   los contratos instalados; reutilizar el ABI local no resuelve esa diferencia.
2. Registrar compilador/metadata y conectar captura de miembro/revisión,
   validación de opciones, catálogo/versión/autoridades y diagnóstico existentes.
3. Validar publicación del programa y CALL/listados con el runtime autorizado.
   Cualquier paso que comparta la operación F09 excluida queda detenido; no se
   habilita otra ruta para suplirlo ni se declara ese permiso adquirido.
4. Integrar PF/SQL, pantallas/reportes y el resto de A03/G07 conforme a sus
   contratos; PF/LF tipados/atomicidad y Db2 real siguen sin aceptación aquí.

No se ejecutó PDM/SEU instalado, importación, CALL, spool, F09, Db2 real,
ISO/full/ARM64 o multiusuario/reinicio. SLS/TIMI excluidos. Code for IBM i y
TN5250 permanecen futuros fuera del cierre actual. Sin merge/tags/Actions,
nuevos backups, credenciales, permisos, bibliotecas host, servicios o Andrex.
