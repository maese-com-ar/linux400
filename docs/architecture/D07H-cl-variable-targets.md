# R04/R09/F07: targets válidos de DCL/CHGVAR

Corrección2026-10-19 desdef4ac40156371951870b62bd84e1ba96a6191638f,
seleccionada por el [inventario estático](../plan/cl-abi-static-review-20261019.md).
El código ya exigía VAR(&NOMBRE), pero ante un target ausente, literal o lista
sólo imprimía un aviso y continuaba. También aceptaba un nombre vacío. Siete
programas de la base compilaron y ejecutaron la sentencia posterior.

El parser exige un VAR que sea una única variable no vacía para DCL y CHGVAR.
Ausencia, literal/identificador sin &, lista, VAR vacío o & sin nombre fallan
con CPF0006 y ubicación de sentencia antes de emitir C o tocar artefactos.
Aplica a sentencias directas, IF inline, cuerpos de bucle y MONMSG EXEC. La
defensa del generador C también fija CPF0006 ante un AST interno inválido.

No cambia TYPE/LEN, VALUE/VAL, defaults, símbolos/scopes, política de nombres
completa, coerción o ABI. CHGVAR sin VALUE conserva el comportamiento anterior;
una variable no declarada no se convierte en declaración implícita. Las reglas
declarativas generales siguen pendientes según el inventario.

El circuito prueba rechazo antes de reemplazar artefactos, diagnóstico con
línea/columna, compilación SRC autenticada, ID/checksum del programa anterior,
ausencia de efectos de la fuente inválida y CALL tras rechazo/reinicio. No se
acepta el programa por alcanzar un MONMSG o una rama que no llegue a ese target.
En CRTCLPGM, el envoltorio existente informa CPF0001 por fallo de compilación;
su mensaje contiene el diagnóstico del parser CPF0006 con ubicación. Se conserva
esa distinción: no se cambia el código público del servicio a partir del texto.

No modifica metadata62, protocolo, ABI pública, formatos en disco, identidad o
autoridades. No instala ni agrega dependencias, contenedores, uploads, GitHub,
cambios del host o borrado de datos preservados. LLVM no se ejecuta; la revisión
no certifica ABI general, rootfs/ISO/ARM64 o persistencia en disco.

Resultados: evidence/cl-abi-static-review-20261019/VALIDATION.json del entorno.
El paquete nuevo respalda código ejecutable modificado y el inventario juntos.

PASS final: fmt/build locked-offline/Clippy estricto,948 Rust (52 clc incluidas),
89 Python y70 comprobaciones nativas (49 previas más21 nuevas). Terminal80x24
y rechazo de peers6 PASS. Las siete fallas de la base están separadas de los
resultados finales; no son fallos de validación del incremento.
RC/DDS67/smokes/backup frío/upgrade PASS; no se suman repeticiones internas.
BPF sin linker y QEMU con RUN_E2E_INSTALL=0 permanecen omitidos.
