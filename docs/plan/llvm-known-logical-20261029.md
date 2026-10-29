# LLVM22: composición de predicados enteros conocidos — 29/10/2026

`fe72aec` incorpora *NOT/*AND/*OR sobre las hojas relacionales enteras literales
ya calificadas. [Recibo](llvm-known-logical-20261029.json). Completa el
[TDD anterior](capacity-logical-continuation-20261029.md) para ese subconjunto,
según el C existente/[D07L](../architecture/D07L-cl-logical-scalars.md) y los
scopes de [D07AK](../architecture/D07AK-cl-inline-conditionals.md). No es soporte
de *LGL, predicados variables, inputs/status dinámicos o lenguaje LLVM completo.

## Contrato y TDD

Se conserva parser/gramática/precedencia y sus límites32 grupos/unary y256 tokens.
El planner valida ambos operandos antes de plegar un booleano; el cortocircuito
del host no puede ocultar una variable, decimal o entero excesivo. La ejecución
de efectos sigue sólo la rama conocida. Las hojas mantienen los18 alias y hasta
15 dígitos con signo, sin floats, exponentes o coerción de valores quoted.

Para AST construido directamente, el recorrido tiene coste canónico máximo256:
tres por relación, uno por combinador. Acota el recorrido sin rechazar una
cadena izquierda de64 hojas por confundirla con32 grupos;65 hojas raw fallan.
Los delimitadores de grupos siguen siendo responsabilidad del parser existente.
El gate previo de composición sólo deja pasar el programa si el planner cerrado
completo lo valida. Preflight de ambas vistas, descendientes y código no alcanzado
permanece anterior a IR/output; no una exención global del gate.

Seis unidades nuevas: decisiones/efectos, emisión por Compiler, operandos
saltados/efectos ocultos, handler fallido único, coste raw y acuerdo de vistas/
límites parser. Red2 PASS/4 FAIL; después157 PASS/0 FAIL (94 C/frontend +63 LLVM).
Formato de tres archivos y Clippy llvm-backend/dev all-targets estricto PASS.
No se reejecutaron suites Rust globales o SQL sin cambios.

[G01/G02](../../cl_compiler/clc/tests/fixtures/known-logical/cases.json) compactan
18 decisiones de verdad/precedencia/grupos/aliases/límites, asignación, overflow
omitido, monitor de compuesto con IF lógico y RETURN anidado; segundo programa
falla en su handler y no reintenta/cae en otro monitor. Dos C preparados una vez,
reproducidos por identidad y comparados con dos LLVM recién compilados/ejecutados:
cuatro ejecuciones y13 rechazos CLI. La preparación inicial C no se suma de nuevo.

Regresión de ocho suites:47 ejecuciones nativas,31 exit0 y16 exit1 esperados;
92 rechazos y23 replays C. Negativos de composición ahora admitida migran a
hojas decimales/dinámicas excluidas; siguen cubiertos módulos, *LGL, CALL,
RETURN/operandos inválidos, profundidad y output anterior conservado. No catálogo,
admisión/CALL instalado, nueva ABI, aceptación del preliminar o CI remota.

## Retención y espacio aprobados

Antes del bloque se revalidó el manifiesto SHA256
`4d0482399c5b50b8b0e5ed1630c16daa50892128ea2830bdf9a9c15d09e24348`:
única imagen PG nueva, cero contenedores/volúmenes/build cache. La aprobación
específica se aplicó sólo a esa imagen por ID mediante Docker, sin force/prune.
Retirada/readback correctos: ganancia física1.601.187.840B, libre6.032.080.896B.
No acceso interno a vfs, nuevas credenciales o limpieza adicional. Repetir PG
requerirá adquirir nuevamente el mismo digest oficial; datos/código/evidencia
SQL anterior intactos. Esta aprobación no cubre otra retirada futura.

Supervisor más restrictivo independiente: mínimo inicial5,5GiB, techo512MiB y
final mínimo5GiB; guard anterior4,5GiB/reserva2/stop3 intactos. Mismo Rust1.99.1,
SDK22.1.8, CL/dev, locked/offline/un job/sin incremental. Inicio6.032.056.320B,
pico252.764.160B, mínimo5.779.292.160B y final5.841.670.144B (~5,44GiB).
Sin stop o rebuild de dependencias; supera el final mínimo aprobado.

Índice de17 hashes incorporó B01 antes de la regresión. Tras compilar/ejecutar
se retiraron23 duplicados de trabajo nuevos (1.381.729.048B lógicos), sin modificar
copias canónicas o crear hardlinks. Se conservan dos C nuevos y el LLVM distinto
G01; el siguiente índice de18 hashes ya incorpora éste. No copiar CLI/test/ELF
por checkpoint. No se retiraron los cinco duplicados históricos inventariados.

13 locks,22 bundles, seis dependencias calificadas,401 nodos del grafo y guards
previos conservan hash. CLI estable calificado por SHA/fuentes; recuperación
por fetch de objetos/ref al Git independiente, sin otra copia/bundle, seguido de
verificación de árbol/blobs/fsck. Rollback funcional: revertir `fe72aec`.
PR17 draft, cuerpo/permanentes intactos; sin merge/deploy o dispatch CI.

El preliminar sigue parcial. PostgreSQL/SQL67 y motor14 anteriores no se
recuentan aquí; aceptación integrada del runtime/PF/SQL sigue pendiente de
binarios del head y fixture conforme a sus contratos. LLVM23, otros tipos,
inputs/status dinámicos, registry17 e instalación/recuperación global no pasan
por esta tanda. Cualquier nuevo bloque requiere presupuesto propio; no hay
autorización de podar o adquirir otra imagen por inercia.
