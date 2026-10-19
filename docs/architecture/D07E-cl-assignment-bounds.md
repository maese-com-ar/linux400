# R09/F07: copias CL sin truncamiento ni corrupción por alias

Corrección2026-10-19 desde b892336ae7be8fa66c0c463ef5cb9af320e47ddc.
El inventario original exige variables, parámetros y llamadas útiles y tipados.
Antes de ampliar la ABI, se corrigen tres fallos reproducidos con binarios de
esa base: CHGVAR VAR(&A) VALUE(&A) pierde el texto, una asignación de1024 bytes
se trunca en silencio y un argumento de1024 bytes se trunca antes de ejecutar
el cuerpo. La copia snprintf sobre buffers superpuestos no es válida en C.

## Contrato del backend C

Un helper privado del C generado comprueba el tamaño completo antes de copiar
VALUE de DCL/CHGVAR o un argumento PGM. La capacidad incluye el NUL; caben
capacity-1 bytes. En éxito memmove conserva cada byte y permite autocopia o
solapamiento. No recorta, normaliza, rellena ni interpreta números o UTF-8.
Un valor vacío es válido. El límite cuenta bytes, no caracteres.

Si el valor no cabe, devuelve CPF0006 sin modificar el destino. No deja una
cadena parcial ni destruye el valor anterior. Se conserva el tratamiento de
MONMSG por comando/programa y la propagación existente de CALL. Un error sin
monitor detiene el programa antes de comandos posteriores. DCL desbordado deja
el almacenamiento inicial vacío; no publica un valor truncado.

Los argumentos se validan al entrar, antes de ejecutar DCL o el cuerpo. Un
argumento excesivo termina con l400_finish_program y CPF0006. Los monitores
internos del programa aún no están activos para esos errores de entrada; el
llamador puede tratarlos con MONMSG de CALL. La ruta conserva el diagnóstico
inicial habitual del compilador. No deshace efectos anteriores del llamador.

El transporte de CALL mantiene64 parámetros,4096 bytes por valor y65536 bytes
totales. Esos límites no amplían el almacenamiento particular de CL. C/COBOL
siguen recibiendo sus argumentos mediante la interfaz anterior. Parámetros CL
ausentes o vacíos y argumentos adicionales conservan su comportamiento previo.

## Alcance y compatibilidad

No cambia el tamaño histórico de1024 bytes por variable, salvo destinos ya
acotados por las integraciones de recibos D05A/D05AJ. En estos últimos la misma
comprobación respeta su capacidad efectiva, incluida la terminación C. LEN de
una declaración CHAR general todavía no fija el tamaño del buffer. Tampoco se
añade enforcement decimal general de precisión/escala, inicialización correcta
de todos los parámetros tipados, coerción, aritmética ni paso por referencia.

La decisión de conservar el destino ante fallo de asignación difiere de una
recepción fallida: D05AM/los accessors vacían sus salidas antes de consultar.
Ambos contratos son explícitos. Este cambio evita introducir una cadena parcial
en comparaciones exactas; no repara datos ya truncados por programas antiguos.

No cambia metadata62, protocolo, API pública, formato de objetos, identidad,
autoridades o política operacional. Recompilar CL desde SRC con clc actualizado
para adoptar la corrección. LLVM no fue ejecutado y este contrato corresponde
al backend C. D07/F07, ABI general y aceptación instalada permanecen abiertos.

## Pruebas y recursos

Tres unidades nuevas compilan y ejecutan C con -std=c11 -Wall -Wextra -Werror:
capacidad exacta/NUL, autocopia/solapamiento/UTF-8, error sin mutación, monitores,
inicializadores y rechazo de argumentos antes de efectos. Una aserción antigua
que exigía literalmente snprintf se actualiza al helper comprobado; su primer
fallo queda registrado sin ocultarlo.

La sonda scripts/test/test_cl_assignment_bounds.py utiliza ejecutables reales,
un runtime privado sin PostgreSQL y datos sintéticos. Incluye autocopia de
texto/espacios/vacío/UTF-8 y decimal exacto, límites1023/1024 bytes, argumentos
posteriores y límite4096 del transporte, CALL catalogado/anidado, CPF/monitores,
buffer corto con padding, error desde otra variable y reinicio del runtime.
La evidencia consolidada y los resultados de regresión quedan en
evidence/cl-assignment-bounds-20261019/VALIDATION.json del entorno guardado.

PASS final: fmt/build locked-offline/Clippy estricto,940 Rust (44 clc incluidas),
89 Python, nueva sonda24, regresión numérica19 con oráculo600 y decimal52.
Terminal80x24, rechazo de peers6 y RC/DDS67/smokes/backup frío/upgrade PASS.
El oráculo y las suites repetidas por RC no se suman de nuevo. RC omite BPF
sin bpf-linker y QEMU con RUN_E2E_INSTALL=0. No se ejecuta PostgreSQL ni se
repite la calificación de otros circuitos sin cambio.

Presupuesto previo:774,8MiB disponibles, reserva256MiB, pico adicional estimado
de build200MiB, archivo65MiB y temporales600MiB en /tmp separado. Ejecución
serial sobre caché; sin otro contenedor, instalaciones, uploads, llamadas
GitHub, cambios de host o borrado de fuentes/cachés/respaldos preservados.
No se vuelve a ejecutar PGDATA en RAM ni se lo presenta como durabilidad en
disco. ISO/ARM64 protegido y el resto de las brechas originales siguen abiertos.

Continuación [D07F](D07F-cl-parameter-binding.md): los argumentos suministrados
ya no son sobrescritos por DCL; ausentes y vacíos se distinguen. Se conserva el
alcance de capacidad de este contrato, sin completar tipos/ABI generales.
