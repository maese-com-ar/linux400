# D07AI — RETURN local en programas y módulos CL

Brecha original F07/F11 del circuito de fuentes y aplicación multilenguaje.
Base `2ffb17b284077fcd78df18d774eb1ef17a9f1d8d`, tree
`14faa5596bc979738e6fd33b3fe453ba78a33410`. Un PGM CL con `RETURN` compilaba,
pero su CALL intentaba enviarlo como comando al runtime y fallaba CPF9898.
Además, operandos como `RETURN 0` se aceptaban sin contrato de valor de retorno.
Se conservan las reproducciones negativas de Rust y del CALL nativo autenticado.

`RETURN` sin operandos es ahora una operación del compilador C: termina la
función actual mediante el mismo cierre que su ENDPGM. En PGM llama a
`l400_finish_program`; en módulo CL text-v1 devuelve `l400_last_cpf_code` al
llamador sin completar su CALL exterior. El retorno léxico funciona dentro de
IF, DOWHILE, DOUNTIL y bloques con MONMSG adyacente. Es independiente de las
etiquetas de salida por error de esos monitores. Los handlers MONMSG de comando
y programa pueden usar `EXEC(RETURN)` después de manejar el CPF; un error anterior
no manejado sigue fallando y no se borra por el RETURN que nunca se alcanza.
El llamador C puede continuar con RPC y recibe el CPF exacto del módulo fallido.

El parser rechaza operandos/RTNVAL/VALUE con CPF0006 y ubicación de fuente,
también en THEN/EXEC anidados. CRTCLPGM y CRTCLMOD conservan bytes y todos los
xattrs del objeto previo ante un reemplazo inválido. No se incorpora RTNVAL ni
una ABI de valores, LEAVE/ITERATE/GOTO, RPG, ILE/SRVPGM o funciones diferidas a v2.
Actualización 29/10: [LLVM22 califica RETURN del PGM cerrado](../plan/llvm-closed-return-20261029.md),
incluidos handlers MONMSG. [IF entero cerrado](../plan/llvm-closed-if-20261029.md)
admite THEN(RETURN); bloques/bucles y módulos continúan excluidos de LLVM.
Los resultados inferiores corresponden al circuito C histórico. CMD87, C ABI/protocolo,
scheduler16, formatos de persistencia, policy2.6 y Cargo.lock permanecen iguales.
RETURN no es un RPC ni agrega una definición al catálogo de comandos.

## Evidencia local

- PASS: 1294 tests Rust, incluidas cuatro unidades nuevas; 125 Python, formato,
  build offline, Clippy y terminal. 310 entradas Rust/Cargo congeladas; sólo tres
  archivos CL cambian y los 26 artefactos SDK ajenos a clc conservan SHA/modo.
- PASS: 38 controles del nuevo circuito nativo, incluidos ocho controles de
  retiro de PGM sintéticos de uso único. UID actual, runtime privado autenticado,
  PGM y cuatro módulos estáticos CL/C, CPF, sustitución fallida, batch, CLI y
  reinicio. DOUNTIL se comprueba nativamente además del DOWHILE de la unidad.
- PASS: 368 controles de diez regresiones y RC compuesto en 10,583 s,
  reutilizando el core congelado. Restauración nativa y fuente: resultados en `evidence/cl-return-20261021` y `FINAL-D07AI-20261021.json` del
  entorno Cloud. La repetición restaurada no se suma como casos nuevos.

El harness C generado usa stubs explícitos sólo en las unidades; el circuito
nativo usa productores y servicio reales. Sus primeras ejecuciones revelaron
una advertencia del prologue de prueba, acumulación de ocho ejecutables estáticos
que disparó el guard de capacidad y compilación prematura del llamador sin sus
módulos. Se corrigieron los fixtures, sin relajar warnings, linker, contratos,
reserva o límites de CALL. Cada PGM sintético de uso único se retira mediante
DLTOBJ sólo después del CALL síncrono; su fuente se conserva para CRTCLMOD.

## Preservación y alcance

Antes de editar se recuperaron netos 136110080 bytes de workspace y 442761216
bytes de /tmp: 54 SDK extraídos redundantes y dos nombres de una caché rlib
inactiva, todos sin uso acreditado por leases exclusivos y flock. Los 165
comprimidos previos permanecen; la caché tiene archivo exacto nuevo y restauración
independiente de un inode con dos enlaces. Se preservan código, historia, cadenas,
bases, estados Git y evidencias. El corte del fixture conservó fuentes, metadata,
logs y hashes; sus ocho PGM regenerables se retiraron con leases y journal,
recuperando otros 340979712 bytes que esa misma prueba había ocupado.

La recuperación nativa evita otra copia completa: overlay nuevo clc1 más fullBH
y ZIP D05CE obligatorios. Cinco dependencias se rehidratan fríamente del ZIP
(l400-runtime, l400cmd, c400c, libl400.a y l400-bootstrap) y forman con clc un SDK6
privado. Todos los payloads27 del ZIP se validan, pero no se afirma restauración
física completa de SDK27. Fuente por delta y nuevo worktree del almacén Git
D05CC independientemente restaurado, manteniendo objetos/refs/HEAD/índice/código
anteriores; no es un segundo clon completo. Reservas fijas 256/512 MiB.

No aceptación de ISO, ARM64 protegido/RestrictSUIDSGID, cgroups/BPF/ZFS/full,
multiUID real, PostgreSQL actual, Oracle, powerloss ni instalación/persistencia/IPL.
Los otros faltantes originales F05–F13 siguen abiertos según inventario.
No hubo /proc ni colector alternativo, permisos/credenciales/identidad nuevos,
Andrex, producción, merge, tags, release, deploy o CI manual/nuevo.
Publicación sólo en la WIP existente, PR17 draft/develop, con cuotas y remoto
revalidados; SHA y resultado exactos en el cierre Cloud.
