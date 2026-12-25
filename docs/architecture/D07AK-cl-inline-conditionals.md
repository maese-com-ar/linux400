# D07AK — IF inline recursivo y handlers condicionales CL

Brecha original F07/R09 del lenguaje útil y aplicación multilenguaje.
Base `cae51f9b669dd03799486d09ffbf1c0f1736ce26`, tree
`2582b2879e721106a3c19040e2c17c6e6ea9c38e`; D07AJ publicado y preservado.
IF dentro de THEN(command) o MONMSG EXEC(command) se aceptaba como un Command,
pero terminaba en el despacho de comandos y fallaba CPF9898. También podían
ocultarse operandos inválidos y transferencias sin ámbito detrás de otro IF.
Cuatro unidades y un CALL nativo conservaron el fallo anterior al arreglo.

El parser recorre los comandos embebidos, conserva la línea de origen y el ámbito
léxico de bucle, valida cada condición y construye el inventario completo de
comandos para las comprobaciones existentes de tipos, variables, dependencias y
helpers. El AST público y la gramática compartida se conservan; no se añade un
parser alternativo para la consola. Hasta32 niveles embebidos: el nivel33 falla
con CPF0006/línea. Inline no puede abrir/cerrar un bloque o declarar MONMSG;
THEN(DO) de una sentencia IF exterior conserva su funcionamiento previo.

El generador C evalúa una vez cada condición inline. Sólo ejecuta THEN si el CPF
sigue limpio y el predicado es verdadero, incluso bajo NOT. Un predicado fallido
no se convierte en una rama verdadera ni borra su CPF. MONMSG maneja el error
original antes de evaluar su handler condicional; un error del handler se propaga
sin intentar otro monitor o repetir efectos. El contexto numérico y los helpers
incluyen condiciones y asignaciones ocultas, conservando decimales exactos.
RETURN/LEAVE/ITERATE siguen siendo transferencias léxicas dentro de los IF emitidos;
el módulo devuelve CPF exacto y el llamador C continúa con RPC.

Las formas ocultas inválidas se rechazan antes de sustituir PGM/módulo y conservan
bytes/xattrs previos, aun en ramas que no se seleccionarían. Sin cambios de CMD87,
scheduler16, C ABI/protocolo, policy2.6, formatos, lockfile o límites CALL.
Actualización29/10: [LLVM22 califica IF inline entero cerrado y THEN simple](../plan/llvm-closed-if-20261029.md); [handlers IF cerrados](../plan/llvm-handler-if-20261029.md) también calificados;
[anidación inline cerrada](../plan/llvm-nested-if-20261029.md) calificada después;
[IF de bloque/ELSE conocidos](../plan/llvm-block-else-20261029.md) calificados
posteriormente con alcance de MONMSG y RETURN según C; [composición lógica de
enteros conocidos](../plan/llvm-known-logical-20261029.md) calificada después.
Predicados/estado dinámicos
siguen excluidos de LLVM. No se incorporan SELECT/DOFOR/GOTO/etiquetas o ABI de valor.

## Evidencia

PASS1302Rust (cuatro nuevas),125Python, formato/buildoffline/Clippy/terminal;
310entradas Rust/Cargo congeladas y sólo tres archivos CL cambian. SDK26 sin
cambios de bytes/modos. PASS40controles nativos, incluidos siete retiros de PGM
sintéticos de uso único: decimales9007199254740992.03→.04, ramas falsas sin efectos,
declaración oculta y predicado numérico aislado sin aritmética que aporte helpers,
IF dentro de MONMSG de comando/compuesto, error del predicado, bucles/transferencias,
dos módulos CL/C, ocho fuentes inválidas preservando reemplazos, batch/CLI/reinicio.
Unidades C usan stubs explícitos; nativos usan productores/runtime reales del UID
actual. El runner corrigió un nombre de script inexistente antes de la reproducción
válida; ningún contrato se relajó. La suite se amplió de38 a40 para aislar el caso
de inventario/helper, sin sumar ejecuciones como nuevos casos ni repetir el core.

PASS438controles de doce regresiones y RC compuesto11,869s, con core actual
congelado. Recuperación nativa/fuente con resultados exactos en el cierre
Cloud `evidence/cl-inline-conditionals-20261021` y `FINAL-D07AK-20261021.json`.
La repetición restaurada de los40 controles acredita recuperación, no casos nuevos.

## Espacio y recuperación

Antes de editar:180719616bytes /tmp recuperados de coldSDK5, clc1 anterior y una
copia de staging exacta de un archivo protegido. Siete leases exclusivos simultáneos,
dos flock Cargo, pread al descriptor, inventario y journal de cada unlink exitoso.
Los170comprimidos protegidos, cadenas, código/historia y evidencia siguen intactos;
el staging metadata.tar.xz NO era uno de esos170 y coincide byte/SHA con su copia
canónica retenida. Su MANIFEST único se mantiene. El clc1 D07AJ restaurado permanece.
Presupuesto80/528MiB y reservas fijas256/512MiB, sin permisos/señales o accesos nuevos.

Nativo: overlayclc1, fullBH y ZIPD05CE obligatorios, más cinco dependencias
rehidratadas del ZIP para el SDK6 privado; no otro SDK27 físico. Fuente: fullbase+
delta preservan todos los blobs. El almacén Git D05CC independientemente restaurado
recibe un ref nuevo; árbol/modos/IDs y SHA de todos los blobs se validan por streaming
cat-file, con fsck. Se crea un worktree nuevo sin checkout completo y sólo se
materializan scripts/dev/artifact_checkpoint.py y scripts/test/test_artifact_checkpoint.py
para ejecutar35tests. Patrones sparse sólo del worktree nuevo y opciones por comando;
config/HEAD/índice/código/refs/objetos anteriores se conservan. No se afirma otra
recuperación física completa de fuentes. Alternativa de checkout completo queda
reproducible desde fullbase+delta cuando se presupueste. Componente limitado a16MiB,
frente al anterior96MiB; contrato comprobado también con fixture Git sintético.

F05–F13 permanece parcial. No ILE/SRVPGM/ABI general, RPG/SQL/DSPF/PRTF, coordinación
backup global/migración/admin/mantenimiento firmado completos. ARM64 protegido/
RestrictSUIDSGID, PGactual/Oracle/full/BPF/ZFS/cgroups/multiUID, LLVM y circuito ISO
instalado/persistencia/IPL/soak/powerloss no ejecutados. No v2, Andrex, producción,
/proc/colector alternativo, cambios de seguridad/identidad/permisos/credenciales,
merge/tags/release/deploy o CI nuevo/manual. WIP original/PR17draft/develop sólo
tras revalidar cuotas/remoto/divergencias y SHA; resultado exacto en cierre Cloud.
