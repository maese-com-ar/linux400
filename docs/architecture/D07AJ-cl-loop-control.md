# D07AJ — LEAVE e ITERATE en bucles CL

Brecha original F07/R09 del subconjunto útil CL y de la aplicación multilenguaje.
Base `c6dde2a5a62e6fac86b3d87fd8ec8be5ab9fe652`, tree
`43b9a6db0e38601e12f27c22ac8e41f984c7aae3`; D07AI publicado y preservado.
LEAVE/ITERATE compilaban pero se despachaban como comandos no disponibles,
fallando CPF9898. El parser aceptaba además transferencias fuera de un bucle.
Cuatro unidades y un CALL nativo reprodujeron el fallo antes del cambio.

Sin operandos, LEAVE sale del DOWHILE/DOUNTIL léxicamente más interno;
ITERATE omite el resto de su cuerpo y vuelve a evaluar su condición existente.
El generador usa break/continue dentro de los bucles C ya emitidos, incluso si
el control aparece en IF/DO, un comando monitoreado o un handler MONMSG adyacente
a un bloque compuesto. No son RPCs ni comandos nuevos del catálogo. No se cambia
la semántica previa de evaluación de DOUNTIL, ni se añade DOFOR/GOTO o etiquetas.

El parser exige un bucle léxicamente abierto al leer la sentencia directa,
THEN(command) o EXEC(command), y rechaza operandos/CMDLBL con CPF0006 y línea.
Un DO común o IF no crea un bucle; después de ENDDO ya no existe ese ámbito.
Un MONMSG de programa declarado fuera del bucle no puede contener LEAVE/ITERATE,
aunque su handler pudiera ser generado en otro lugar. No se elige un bucle
según el stack dinámico. IF/ELSE/bloques anidados conservan su contexto exterior.
Reemplazos de PGM/módulo con fuente inválida conservan bytes y todos los xattrs.

MONMSG maneja el CPF antes de ejecutar su transferencia; un error no manejado
antes del control sigue fallando. El módulo text-v1 termina según RETURN/ENDPGM
y devuelve el CPF exacto; LEAVE no sale del módulo y el llamador C continúa
con RPC. Sin cambio de C ABI/protocolo, CMD87, scheduler16, policy2.6, formatos,
Cargo.lock o límites de CALL. LLVM opcional rechaza estas transferencias;
no se certifica su build/lowering en este entorno.

## Evidencia

PASS: 1298 Rust (cuatro nuevas), 125 Python, formato/build offline/Clippy/terminal;
310 entradas Rust/Cargo congeladas y sólo tres archivos CL cambian. Los otros26
artefactos SDK mantienen sus SHA/modos. PASS: 32 controles nativos, cinco de retiro
de PGM sintéticos de uso único: bucles numéricos anidados con total exacto22,
ITERATE exterior y LEAVE interior, DOUNTIL, MONMSG de comando/compuesto para ambas
transferencias, CPF no manejado, dos módulos CL ligados desde C y continuación,
seis fuentes rechazadas sin reemplazo, batch/CLI y reinicio sin perder identidades.
Unidades C con stubs explícitos cubren además el camino de comparación CHAR;
las pruebas nativas usan el servicio y los productores reales del UID actual.

PASS: 406 controles de once regresiones y RC compuesto en11,101s, reutilizando
el core actual congelado. Restauración nativa/fuente con resultado exacto
en `evidence/cl-loop-control-20261021` y `FINAL-D07AJ-20261021.json` del Cloud.
La repetición del mismo circuito restaurado no aumenta los casos funcionales.
No se repiten suites históricas no afectadas para presentarlas como aceptación.

## Espacio y recuperación

Antes de editar se retiraron cinco archivos SDK fríamente restaurados y dos
nombres de una caché rlib inactiva: seis inodes con leases exclusivos simultáneos,
dos flock Cargo, nombres/inodes/SHA/modos revalidados y journal intent/success.
Se recuperaron realmente 311865344 bytes /tmp, manteniendo los168 comprimidos,
bases/cadenas, código/historia, evidencia y el clc1 anterior restaurado. Los bytes
retirados se verificaron por streaming contra sus archivos exactos conservados;
la receta incluye modos, dependencias y reconstrucción de los dos hardlinks.

El primer helper abrió por nombre un inode recién leased y recibió su propia
ruptura SIGIO: terminó antes de crear el journal de unlink. Se comprobaron los12
nombres intactos. Se corrigió la lectura con pread sobre el descriptor ya leased,
sin modificar señales/permisos ni enviar señales a otros procesos. La segunda
ejecución validó otra vez el estado y cada unlink devolvió éxito; sin resultados
inciertos ni repetición de limpieza ejecutada. Evidencia del fallo conservada.

Presupuesto80/528MiB, reservas fijas256/512MiB. Overlayclc1 más fullBH y ZIPD05CE
obligatorios; cinco dependencias necesarias se restauran de ese ZIP y forman con
clc un SDK6 privado. No otra copia física SDK27. Fuente por delta y nuevo worktree
del almacén Git D05CC independientemente restaurado: preservar almacén/base/deltas,
objetos/refs/HEAD/índice/código anteriores; no es un segundo clon completo.

F05–F13 sigue parcial. No RTNVAL/ABI de valor, ILE/SRVPGM general, RPG/SQL/DSPF/PRTF,
backup coordinado global, migración, admin o mantenimiento firmado completos.
ARM64 protegido/RestrictSUIDSGID, PGactual/Oracle, LLVM, BPF/ZFS/cgroups/multiUID/full,
ISO instalada/persistencia/IPL/soak/powerloss no ejecutados en este cierre. No v2,
Andrex, producción, /proc/colector alternativo, cambios de permisos/credenciales/
identidad/seguridad, merge/tags/release/deploy o CI nuevo/manual.
Publicación sólo en WIP original y PR17 draft/develop, tras revalidar cuota/remoto.
