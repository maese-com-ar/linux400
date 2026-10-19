# R09/F07: preservar argumentos CL durante DCL

Corrección2026-10-19 desde bd4778e57786652734e937929ca68a8b6f5c56c4.
Tres programas reales de esa base demostraron que DCL sobrescribía argumentos
ya copiados desde argv: *DEC sin VALUE imponía0, VALUE explícito reemplazaba
texto suministrado y un argumento vacío perdía su identidad frente al default.
Esto contradice el transporte de cadenas de [CALL](D07-program-calls.md).

## Contrato del backend C

Los argumentos mantienen posición y copia acotada de [D07E](D07E-cl-assignment-bounds.md).
Cada variable tiene un índice de parámetro constante en el C generado:1..n
para PGM PARM,0 para locales. Un DCL ejecuta su inicializador sólo si no es
parámetro o si ese argumento está ausente según argc. Si fue suministrado,
conserva todos sus bytes, incluso cadena vacía, espacios, apóstrofos y UTF-8.
No confunde un texto vacío con falta de argumento.

Los argumentos se copian antes de cualquier DCL. Un inicializador local que
lee un parámetro ve el valor suministrado, aunque las declaraciones estén en
otro orden. Las asignaciones CHGVAR del cuerpo siguen ejecutándose normalmente.
Un default no usado no se evalúa ni produce overflow por su tamaño; cuando
falta el argumento, el mismo default sigue sujeto a D07E.

Se conserva el comportamiento existente para argumentos ausentes: *DEC/*INT
sin VALUE inicializan0, VALUE explícito se copia y CHAR sin VALUE permanece
vacío. Parámetros sin DCL mantienen la copia textual/ausencia vacía anteriores.
No se establece un parámetro obligatorio, default nuevo ni coerción implícita.

Antes de generar artefactos se rechazan firmas ambiguas: varias sentencias
PGM, otros parámetros PGM fuera del PARM opcional, entradas PARM que no sean
variables, duplicados o aliases al mismo identificador de almacenamiento, varias
declaraciones del mismo parámetro, alias de declaración y keywords duplicadas
en la declaración asociada. El parser conserva sus rechazos anteriores de
keywords duplicadas. Una firma inválida no desplaza posiciones ni reemplaza
el artefacto anterior. PARM vacío y programas sin parámetros siguen admitidos.

## Límites

Es el contrato de argumentos de texto del backend C de CL, no ABI IBM ni paso
por referencia. No cambia metadata62, protocolo, C/COBOL, almacenamiento1024
bytes, límites de CALL, formato de objetos o contexto/autoridades del job.
No implementa LEN CHAR general ni precisión/escala/validación de tipo en toda
entrada. Texto inválido para un *DEC puede entrar; una condición numérica lo
rechaza con CPF0006 según D07B. No se atribuye ese control a la entrada PGM.

Un argumento excesivo sigue fallando antes de inicialización/cuerpo con CPF0006
según D07E; el llamador puede monitorizar CALL. Esta corrección no hace COMMIT,
ROLLBACK ni reintenta llamadas. Los programas existentes deben recompilarse
desde SRC con clc actualizado. LLVM no fue ejecutado ni queda calificado.

## Verificación y recursos

Tres unidades nuevas compilan/ejecutan C o verifican rechazo de firma. La sonda
test_cl_assignment_bounds.py conserva sus24 comprobaciones y añade recepción
decimal mayor que2^53, defaults, vacíos, texto UTF-8, declaraciones en otro
orden, copia local, CHGVAR, preservación de artefacto, CALL catalogado/anidado y
reinicio del runtime privado. No utiliza PostgreSQL ni contenedores.

La primera prueba de firmas intentó unwrap de una fuente que el parser ya
rechazaba por PARM duplicado; se corrigió el test para aceptar ese CPF0006
temprano. El fallo y la repetición final permanecen en la evidencia.
Resultados consolidados: evidence/cl-parameter-binding-20261019/VALIDATION.json
del entorno guardado. Las unidades repetidas por RC no se suman al total.

PASS final: fmt/build locked-offline/Clippy estricto,943 Rust (47 clc incluidas),
89 Python, sonda nativa49 (24 anteriores más25 nuevas), regresión numérica19
con oráculo600 y decimal52. Terminal80x24, rechazo de peers6 y RC/DDS67/smokes/
backup frío/upgrade PASS. BPF sin bpf-linker y QEMU con RUN_E2E_INSTALL=0 se
omiten por RC. No se ejecuta PostgreSQL ni se suma dos veces el oráculo.

Presupuesto previo720,3MiB disponibles, reserva256MiB, compilación adicional
256MiB y checkpoint65MiB, temporales600MiB en /tmp separado. Trabajo serial
sin borrar fuentes/cachés/respaldos, instalar, subir archivos, tocar GitHub o
cambiar host/seguridad. PostgreSQL continúa actual y Db2 opcional según D04D.
No se certifica persistencia en disco, ISO/instalación/reinicio, protección
ARM64, ABI general ni cierre de F07.
