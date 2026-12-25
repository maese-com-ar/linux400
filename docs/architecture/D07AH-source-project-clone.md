# D07AH — Copia de un proyecto SRC completo

El catálogo admitía *FILE/SRC pero CPYOBJ lo enviaba al camino de programas y
rechazaba el directorio. Ahora copia el proyecto entero a un objeto independiente;
CHKOBJINT verifica el mismo formato. Es un cierre parcial del circuito de fuentes
F07/F11, dentro del [inventario F05–F13](../plan/f05-f13-circuit-inventory-20261020.md).

## Contrato

`CPYOBJ OBJ(QGPL/PROJECT) OBJTYPE(*FILE) TOOBJ(ALT/PROJECT)` preserva todos los
nombres canónicos, bytes UTF8, tipo/texto de miembro y bytes exactos de los
registros L4SRC1. Conserva fechas conocidas y ausencia de atributos legados;
no infiere fechas ni adopta metadata. La copia tiene ID nuevo, propietario
actual, *PUBLIC EXCLUDE, directorio0700 y miembros0600. Exige *USE en fuente y
biblioteca, y *CHANGE en biblioteca destino; no exige *CHANGE en fuente ni
hereda grants. OBJID, QTEMP, colisiones y DATA(*NO) mantienen su contrato.

El snapshot abre directorio y miembros mediante FD sin seguir symlinks, valida
identidad, metadata, autoridades y formato y conserva los FD hasta revalidar la
generación completa antes de publicar. Rechaza miembros no regulares, hardlinks,
NUL, UTF8 inválido, metadata desconocida/corrupta y deriva del namespace. Límite:
1000miembros,65536bytes por miembro y16MiB agregados de contenido más claves y
valores de los atributos admitidos. El cómputo agregado incluye claves de xattrs;
no incluye nombres de miembros. Nunca trunca ni publica un subconjunto.

Un staging privado con contenido y xattrs sincronizados se publica por una sola
acción Move del journal existente. Los tests cubren replay idempotente antes y
después de esa acción. Es la garantía cooperativa del runtime, sin certificar
cortes eléctricos, corrupción física ni enforcement de kernel frente a terceros.

CHKOBJINT informa METADATA/AUTHORITIES/CONTENT, conteos y hash del proyecto, sin
mostrar texto fuente ni reparar. El hash excluye la identidad nueva del directorio;
no prueba corrección sintáctica, dependencias transitivas ni compilación.

## Circuito verificado

Fixture sintético privado de seis miembros: CMAIN,VALUE.H,COBMAIN,VALUE.CPY,
DRIVER y LEGACY. Copia completa QGPL→ALT,integridad,ID/revisiones independientes,
PDM/SEU80/132,selección explícita de headers/copybooks D07D,compilación real C/CL/
GnuCOBOL,CALL del driver mixto,edición sólo del proyecto copiado,recompilación
REPLACE(*YES),fallo sintáctico que conserva el programa válido y reinicio.
También CLI,ABI C y CL ejecutan copia/integridad; autoridad/corrupción/colisiones
fallan sin efectos. GnuCOBOL usa el sysroot ya cacheado con wrapper de desarrollo
explícito; no es calificación de su presencia en rootfs instalado.

PASS:1194Rust/125Python,fmt/build/Clippy estricto/terminal;43checks del circuito y
336regresiones (46primer miembro,49registros,54CMD,30opciones,86compilación,
37referencias,34vista de fechas). Core aprobado reutilizado sin repetirlo, según
instrucción expresa; sus seis entradas Rust y Cargo.lock coinciden por SHA con el
rescate. Sólo se corrigió adicionalmente el probe de referencias para restaurar
schema CMD capturado en vez de79; todas sus aserciones permanecen y volvió a pasar
formato,build,Clippy y37checks. El RC local compuesto pasó sus checks restantes en
9.019s:matriz,DDS,smokes,admin,loader,soporte,backup/restore y upgrade. eBPF omitido
por falta de bpf-linker; QEMU/ISO no ejecutados. No equivale al RC instalado completo.

Los fallos iniciales se conservan:tuple de bytes del unit; selección omitida de
includes; worker COBOL sin wrapper explícito; REPLACE omitido; argumento del runner
faltante; probe antiguo que restauraba schema79. Se corrigieron las causas, sin
relajar aserciones ni controles del producto. No se repitieron los gates aprobados
sin cambios de entradas.

## Recuperabilidad y pendientes

El cierre conserva historia/f168,bases y cadenas.22artefactos se restauraron por
SHA/modo desde incremento sobre fullBH. El probe corregido tiene un incremento
separado de un archivo y restauración fresca; al reconstruir el conjunto final se
elige ese probe y los otros21 del incremento principal. Ambos requieren fullBH.
No se duplicó el conjunto completo para guardar esa corrección pequeña. Fuente:
fullbase ae4 más nuevo delta,clone/fsck/blobs/modos/SHA en destino independiente.
Las evidencias y SHA externos están en el handoff del entorno Cloud.

Antes de editar, limpieza autorizada de22rmeta terceros recuperables y44copias raw
BF/BG redundantes recuperó54.2MiB netos de workspace y497.1MiB de/tmp. Se preservan
los dos fullarchives verificables,manifests,código,historia,bases,deltas y evidencia
única. Las47copias nuevas de staging también se retiraron tras recovery exacto;
no se cuentan otra vez como ganancia neta. Reserva256MiB workspace/512MiB tmp.

Metadata82,policy2.6,tipos,CABI,Cargo.lock/dependencias intactos. Continúan parciales
los demás circuitos F05–F13,edición de secuencias,migración,operaciones masivas,
RPG/SQL/ILE y backups coordinados. ARM64 protegido,CPYOBJ/RestrictSUIDSGID real,
PG actual,ISO completa y Oracle siguen sin aceptación. Todo el trabajo permanece
en este mismo Codex Cloud. GitHub suspendido por401,cuotas desconocidas;PR17 draft/
develop último verificado,PATCH pendiente no intentado. Sin publicación ni v2.
