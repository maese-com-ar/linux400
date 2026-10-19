# D07N — Expresiones lógicas en VALUE de CL C

Continuación R09/F07 original, based21bf49b9374fa6177d3cccbeab16f75bbb35298.
DCL VALUE y CHGVAR VALUE/VAL aceptan las expresiones lógicas de COND cuando el
destino tiene declaración explícita *LGL. Reutiliza seis relaciones y aliases,
comparación numérica exacta o CHAR lexical según los operandos, bare variables
*LGL, *NOT/*AND/*OR, grupos, precedencia y cortocircuito. Límites vigentes:
32 niveles de grupos/unarios y256 tokens. No nueva función, sentencia, coerción
de destino ni aritmética dentro de un operando relacional.

El frontend distingue composición/relaciones de la aritmética VALUE existente.
Un escalar o texto entre comillas que contenga palabras de operadores conserva
su tratamiento anterior. Destino CHAR/DEC/INT/legacy para expresión lógica,
bare operand sin *LGL, símbolo desconocido, operador inválido, expresión incompleta
o exceso falla con CPF0006/ubicación antes de artefactos o reemplazo. Se conserva
el catálogo104 con las dos enmiendas existentes S06/S08, sin nueva enmienda.

El backend usa el mismo lowering de condiciones. Calcula una vez un int temporal
y asigna0/1 sólo si el CPF continúa en0; no modifica el destino ante error. Bajo
NOT/OR un CPF inválido no se convierte en resultado válido; el cortocircuito
omite operandos que no necesita. Autorreferencia lee el valor anterior antes
de copiar. DCL conserva posición léxica y un parámetro suministrado válido omite
todo el default; un argumento inválido sigue fallando al entrar antes del cuerpo.

MONMSG adyacente/global mantiene prioridad y una sola ejecución de su handler.
Su EXEC recibe el contexto estático numérico del programa también para VALUE;
así1.00 EQ1 conserva semántica exacta en vez de comparación textual. Un handler
fallido propaga el CPF y no prueba otro monitor. No cambio del alcance global
de un MONMSG declarado en la sección inicial PGM/DCL.

No nueva ABI mutable/binaria/por referencia, metadata68, dependencia, protocolo
o schema. Los programas existentes requieren recompilarse para usar esta sintaxis.
LLVM rechaza explícitamente la ruta; su ausencia no se presenta como éxito.

PASS local:1026 Rust distintos (637 lib,74 clc;6 unidades nuevas),90 Python,
30 checks nativos con96 asignaciones frente a oráculo Python independiente,
exactitud más allá de2^53/CHAR/UTF8, errores sin mutación/NOT/OR/shortcircuit,
default/parámetros/autorreferencia, handlers, rechazo situado antes de artifacts,
SRC/CRTCLPGM/CALL/CPF/reemplazo fallido y reinicio. Las unidades de C generado
usan stubs explícitos de estado/salida y Werror; el recorrido nativo enlaza la
biblioteca y usa runtime privado con UID real para el circuito catalogado.
Regresiones escalares/lógicas/aritméticas/keyed y gates en VALIDATION.json.

Fallos iniciales conservados: al pasar contexto al generador se usó el nombre
incorrecto numeric_variables dentro de generate_statements (su argumento es
numeric); compilación falló antes de pruebas. Dos fixtures fallaban: sustitución
global renombraba también DCL, y se esperaba un monitor adyacente cuando la
posición inicial lo convierte en global. Se corrigieron los fixtures sin cambiar
semántica de declaración/monitor. La corrida final74 reemplaza72/2, no se suma.

Evidencia externa: evidence/cl-logical-value-20261019/VALIDATION.json, contrato
previo y logs retenidos. Sin instalaciones/host/seguridad/contenedores/credenciales/
red/uploads/GitHub. Develop futuro/PR17 draft intactos, sin main/tag/release.
PG actual sin binarios/instancia e ISO sin imagen/herramientas locales siguen
NO EJECUTADO bajo restricción vigente; no fallas de cuota inventadas. ARM64
protegido/BPF/ZFS/cgroups/full/otraUID real/ISO/install/reboot/Oracle/cuotas no
calificados. F05/F06–F13 y demás lenguajes/ABI/recursos/políticas/registros/
retención/recovery/migración/backups integrados continúan abiertos.
