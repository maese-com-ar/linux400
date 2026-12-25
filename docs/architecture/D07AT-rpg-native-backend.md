# D07AT — Backend nativo RPG-FREE1 mediante Rust

Incremento original F07/R09/R10 sobre D07AS. El frontend RPG y sus bindings ya
transformaban registros en memoria; faltaba compilar sus operaciones a código
nativo. SQL embebido requeriría contratos nuevos de host/cursor, por lo que se
prioriza cerrar la compilación del perfil existente. No amplía la sintaxis RPG ni
afirma cumplir todavía todo el mínimo RPG del plan de implementación (§2.2).

## Camino de compilación y ejecución

`Program::emit_rust_module` baja el AST tipado a un módulo Rust determinista.
`rpg-rust < fuente.rpgle > programa.rs` ofrece el mismo camino desde CLI, con
fuente acotada a 64 KiB y diagnósticos antes de entregar salida. El módulo exporta
`program() -> Result<native::NativeProgram, Diagnostic>`; se compila junto al crate
`l400-rpg-frontend` 0.1.0. Es un contrato de módulo Rust versión 1, sin promesa de
ABI estable C, ILE, layout packed o interoperabilidad binaria IBM.

El cuerpo generado usa locales Rust String/Decimal/bool, asignaciones, funciones
decimales comprobadas, comparaciones e IF/ELSE Rust. AND/OR usan &&/|| y mantienen
el cortocircuito. No serializa el AST, ejecuta comandos de texto ni llama al
parser/evaluador de sentencias durante la función nativa. String y nombres se
emiten como literales Rust escapados; los nombres internos son índices generados.

`native::NativeProgram` valida declaraciones estáticas y sus inicializadores,
prepara entradas canónicas y llama a una función enlazada. Cada invocación empieza
con almacenamiento nuevo. La aritmética y coerción reutilizan los helpers exactos
de D07AS, con las mismas cotas i128/escala31 y errores en la ubicación de fuente.
No se duplica un motor decimal ni se ocultan pérdidas de precisión.

Las declaraciones respetan 256 campos, 32 DS, 128 campos por DS, CHAR1–4096 y
64 KiB CHAR acumulados. Los módulos generados conservan las cotas originales de
fuente/parser; validaciones de tipos, padding y canonicalidad siguen activas.
La agrupación explícita del generador y las escrituras RPG que reemplazan defaults
requieren sólo `allow(unused_parens, unused_assignments)` dentro de su función;
no se deshabilitan globalmente lints de la implementación.

## Registros y prueba reproducible

`NativeProgram::bind_record`, `execute_records` y el mismo
`Execution::encode_record` mantienen el contrato L400TXT1: esquemas estructurales
exactos, buffers íntegros, roles duplicados rechazados y entradas intactas. Los
helpers de inicialización y decodificación ahora se comparten con el intérprete;
se regresan por ese impacto las 16 pruebas anteriores del frontend/bindings.

El crate autónomo [native_example](../../rpg_frontend/native_example/README.md)
compila sus fuentes durante build.rs, incluye los módulos en el binario nativo y
ejecuta sus funciones en proceso. Usa los componentes reales de D07AS y la misma
fuente line_amount.rpgle: rechazo de cantidad negativa, incremento de QTY,
asignación de CHAR y producto decimal de PRICE por QTY. Los buffers generados
producen dos páginas DSPF y dos PRTF, QTYSUM10000000001 y
NETSUM9999999899000000.21. Es una prueba de límites DDS; no certifica la regla
INT_MAX de ORDAPP, aplicación persistente o interfaz instalada.

Otros fuentes compilados comprueban precedencia, +/−/* y compuestas, unarios,
comparaciones mixtas de escala31, strings/comillas/espacios finales, indicadores,
ambas ramas, anidamiento y cortocircuito que evita una operación desbordante.
Errores nativos e interpretados coinciden en ubicación/mensaje para overflow,
pérdida decimal, truncamiento CHAR y entradas inválidas. La paridad comparte los
helpers aritméticos y no sustituye los asserts de resultados conocidos.

## Evidencia Cloud, 23/10/2026

PASS: 19 pruebas del frontend (16 regresiones y 3 nuevas de metadata/emisión),
7 nuevas pruebas del código nativo compilado; Clippy all-targets con -D warnings,
formato, CLI y ejemplo nativo. Dos hallazgos iniciales de Clippy fueron corregidos:
if anidado en el constructor y paréntesis duplicados del generador.

Las dependencias son seis crates locales sin registry, libl400, terminal,
PostgreSQL, libcob o XML. Se usa el toolchain privado existente, sin modificar
bibliotecas o configuración del host. El aviso COBOL libxml212/209 heredado sigue
sin resolver; no es validación de XML ni se ejecuta COBOL en esta tanda.

## Límites y pendientes originales

El backend compila sólo RPG-FREE1 a través de Rust/Cargo; no crea o instala un
objeto catalogado, ni instala un nuevo compilador del sistema. El ejemplo contiene
también el intérprete como oráculo explícito, fuera de la función generada.
No se prueba optimización release, otros targets, ARM64, ABI entre lenguajes,
listados/referencias persistibles de *PGM o depuración instalada.

Siguen pendientes formato fijo, más tipos/arrays/bucles/procedimientos, llamadas
e I/O RPG, SQL embebido y sus bindings/cursores/transacciones, integración con
compilación catalogada y aplicación multiusuario. No se los difiere a v2 ni se
atribuye su ausencia a F09. Las referencias persistibles no hacen falta para el
módulo puro: requieren diseñar y probar su integración real por separado.

El ensayo F09 previamente denegado permanece detenido y sus cinco archivos
intactos. No se ejecutan runtime instalado, CALL, jobs/historial, spool o terminal
real; tampoco se hacen ensayos de fallo ni operaciones equivalentes a la denegada.
Aceptación instalada y calificación ISO/full continúan pendientes.
