# D07BJ — Frontend RPG-COLUMN1

Base `fec49106c75424d613bafc31d854662e85af4688`, mismo linux400 Codex Cloud,
23/10/2026. Continúa R09/F07 del corte de alcance: falta un subconjunto fijo
explícito. Este incremento implementa cálculos C de columnas con declaraciones
y otras sentencias libres limitadas a columnas. No declara RPG fijo completo ni
inventa semántica D tradicional ante referencias detalladas no acreditadas.

## Contrato admitido

Entrada explícita `Program::compile_fixed`, `rpg-check --fixed` o
`rpg-rust --fixed`. No hay detección automática ni fallback. El perfil se llama
RPG-COLUMN1 para distinguirlo de **FREE y del compilador IBM completo.

| Área | Comportamiento del perfil |
| --- | --- |
| 1–5 | Área de secuencia/comentario; no ejecutable, no ordena registros. |
| 6–7 en una línea libre | Ambas deben estar en blanco; el código ocupa8–80. |
| 7 con `*` | Comentario de registro, tras validar ASCII/límites. |
| C en6 | Especificación fija C; no distingue mayúsculas. |
| C7–25 | Deben estar en blanco; sin niveles de control, indicadores o factor1. |
| C26–35 | Opcode empieza exactamente en26, sin extenders. |
| C36–80 | Expresión existente o vacío según opcode; una operación por línea, sin `;` fuera de strings/comentarios. |
| Después de80 | Sólo blancos; otros bytes se rechazan, nunca se truncan. |

C admite EVAL de asignación tipada (=,+=,-=,*=), IF/ELSE/ENDIF,
DOW/DOU/ENDDO, LEAVE/ITER y RETURN sin valor. Las operaciones de condición
requieren expresión; las de bloque/control restantes rechazan operandos. EVAL
no puede esconder una llamada void, RETURN u otra sentencia. Strings con `;`
y comentarios `//` se conservan; una segunda sentencia C no se acepta.

Las líneas libres8–80 usan el contrato RPG-FREE1 ordinario existente: tipos,
DCL-S/DS/procedimientos, inicialización, expresiones, bloques y llamadas; también
pueden continuar sentencias entre filas. El ejemplo usa DS libres y cálculos C.
Las declaraciones D tradicionales, H/F/I/O/P, /FREE, /COPY y demás directivas,
continuaciones C, ciclo/indicadores implícitos, opcodes/extenders restantes,
SQL y DCL-F quedan explícitamente fuera del perfil y se rechazan. Las variantes
--fixed con --sql/--input son inválidas; no se ejecuta parcialmente la fuente.

ASCII imprimible, sin tabs/controles; CRLF admitido. Máximo65536bytes y8192tokens,
además de los límites de tipos/símbolos/bloques/pasos/profundidad ya existentes.
Una entrada vacía o sólo de comentarios da error, no un programa silenciosamente
vacío. Esto es un subconjunto propio publicado; no compatibilidad IBM general.

## Implementación y diagnósticos

El frontend forma tokens a partir de fragmentos acotados con el lexer existente;
conserva la línea física y suma la columna original al token/diagnóstico. No
compila una fuente reformateada con ubicaciones ficticias. El mismo parser tipado
recibe tokens de ambos frontends; el backend e intérprete no se duplican.

El módulo Rust generado lleva los sitios de error y presupuesto originales.
EVAL apunta al destino/expresión de columna36; los controles conservan su sitio
de opcode/condición. Errores léxicos, tipos, variables, overflow y límites tienen
coordenadas físicas. La función nativa generada no analiza fuente ni interpreta
AST durante su ejecución. No altera la ABI C o bindings existentes.

## Evidencia

```sh
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-check -- \
  --fixed < rpg_frontend/examples/column_records.rpgle
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-rust -- \
  --fixed < rpg_frontend/examples/column_records.rpgle > /tmp/column_records.rs
cargo test --manifest-path rpg_frontend/native_example/Cargo.toml --offline --test columns
```

PASS229 tests Rust:129frontend,54sesión,46nativo. Once nuevos: ocho frontend/CLI
y tres de ejecución compilada. Clippy all-targets -D warnings/formato de los tres
crates y sesión sin default-features PASS. Dos PostgreSQL live ignorados. Grafos
locales sin libl400, Cargo offline, sin cambios de dependencias/bibliotecas host.

El build genera/compila dos fuentes del perfil. Registros reales del modelo,
SDK/DSPF/PRTF conservan QTY10000000001/NET9999999899000000.21 y dos páginas,
con resultado idéntico al intérprete del fuente libre. Bucles DOW/DOU, LEAVE/ITER,
RETURN, strings y diez presupuestos concuerdan; overflow señala línea22/columna36.
Los tests rechazan columnas reservadas, especificaciones/opcodes/operandos,
extensiones, sentencias ocultas, controles/Unicode/tabs, cola después de80,
fuente/tokens excesivos y mezclas de flags. Hay comprobación de CRLF, comentarios,
secuencias, continuaciones libres y llamada tipada desde EVAL a un procedimiento.
No hubo fallos finales; las comprobaciones exploratorias también pasaron.

## Referencias y bloqueo de detalle

Se consultaron índices públicos IBM: [entradas comunes](https://www.ibm.com/docs/en/i/7.6.0?topic=specifications-common-entries),
[extended factor2](https://www.ibm.com/docs/en/i/7.5.0?topic=specifications-extended-factor-2-syntax)
y [columnas36–80](https://www.ibm.com/docs/en/i/7.6.0?topic=syntax-positions-36-80-extended-factor-2).
La página [tipo de definición](https://www.ibm.com/docs/en/i/7.6.0?topic=statement-positions-24-25-definition-type)
pudo leerse. Varias aperturas de detalle devolvieron HTTP403; no se reintentaron,
no se cambió identidad ni se recurrió a mirrors. Un topic inicial de factor2 no
existía; el índice proporcionó su dirección canónica, cuya apertura devolvió403.
Targets/resultados exactos quedan en reference-access.json. No se afirma haber
validado tablas completas de definición D ni excepciones IBM con esos índices.
Por eso D tradicional y demás semántica ajena al perfil siguen sin implementar.

## Pendientes conservados

RPG fijo general y R09/G07 siguen parciales; faltan D tradicionales, otros tipos,
especificaciones y operaciones, además de COBOL SQL/ABI/ILE/debugger e integración
instalada. Este incremento no ejecuta SQL real/Db2, F09, catálogo/CALL, jobs,
historial, spool, terminal instalada o ISO/full/ARM64. No implementa persistencia
o recuperación alternativa. Los cinco archivos F09 permanecen intactos.

Publicar sólo en la misma WIP/PR17 draft/develop sin editar PR, merge, tags o
Actions. Recuperabilidad por blobs remotos verificados; sin bundles/backups
nuevos. Retirar sólo target propio regenerable tras completar Cargo y tomar lock,
con reservas256MiB workspace/512MiB tmp conservadas.
