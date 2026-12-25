# D07AU — Argumentos C para RPG nativo, en proceso

Incremento original F07/R09 sobre D07AT. El siguiente enlace útil es C a las
funciones RPG compiladas, aprovechando tipos existentes en lugar de inventar un
segundo layout decimal. La ABI local v1 permitirá reutilizar representaciones
explícitas al diseñar bindings host SQL; no implementa SQL ni DCL-PI por analogía.

## Artefactos y contrato

`Program::c_header(prefix)` genera metadata, búsqueda de IDs y declaración C11.
`emit_c_module(prefix)` emite el cuerpo nativo Rust y `<prefix>_invoke` extern C.
CLI: `rpg-c-bindgen --prefix nombre --part header|rust < fuente.rpgle`.
Ambos artefactos provienen del mismo frontend tipado; prefijos deben respetar el
namespace C explícito del SDK, sin insertar código desde nombres del usuario.

Header común: [l400_rpg_v1.h](../../rpg_frontend/include/l400_rpg_v1.h).
El consumidor entrega Call, arrays de Input/Output y diagnóstico opcional.
Todos los contadores/IDs/tamaños son uint32_t nativos; punteros usan la ABI C del
mismo host/target. No es formato de red ni compatibilidad entre arquitecturas.
Máximo 256 argumentos de entrada y 256 salidas. Counts cero admiten arrays NULL.

Cada ID identifica una variable/subcampo global del perfil RPG-FREE1, en orden
canónico de nombre. El header permite buscarlos por nombre ASCII mayúsculo;
no aplana A.B y A_B al mismo nombre. Entradas omitidas usan INZ/defaults y cada
invocación tiene almacenamiento nuevo. Se puede solicitar un subconjunto de
salidas. No son parámetros formales RPG ni una frontera de encapsulación/autoridad.

Valores como bytes sin NUL final: CHAR ASCII, PACKED decimal canónico exacto,
IND *ON o *OFF. CHAR de salida conserva padding a n, sin truncamiento. No hay
conversión a double, packed/zoned de memoria, dirección retenida o ownership
transferido. PACKED(31:31) negativo necesita hasta 34 bytes, probado desde C.
Un span NULL con longitud cero puede representar texto vacío, nunca SQL NULL.
La canonicalidad se valida antes de llamar al código RPG compilado.

La firma L400RPGCALL1 contiene todos los IDs/nombres/tipos/longitudes/p/s. Se
compara completa con el layout enlazado antes de ejecutar. No es digest del
cuerpo, identidad de *PGM ni autorización. Recompilar el header es obligatorio
al cambiar layout; cambiar INZ/cuerpo conserva su compatibilidad estructural.

## Resultados y errores

El caller conserva spans válidos y alineados durante la llamada. Call,
descriptores, contrato y diagnóstico deben ser disjuntos de los demás spans.
Los datos de entrada pueden compartir almacenamiento con salidas: se copian
antes de ejecutar. Rangos escritos de salidas diferentes no pueden solaparse.
La API no puede validar accesibilidad de una dirección arbitraria de C.

Se calculan y validan todas las salidas antes de copiarlas. Ante un retorno no
cero, datos de salida y campos length quedan intactos; sólo se actualiza el
diagnóstico opcional. En éxito se escribe length y se preservan bytes posteriores.
Es atomicidad de buffers en una llamada pura, no transacción externa ni recovery.
El diagnóstico incluye línea/columna de fuente cuando corresponda, ID si se
conoce y mensaje de hasta 255 bytes con terminador adicional. No se deja que un
panic Rust cruce extern C; no se hacen ensayos deliberados de panic/caída.

| Código | Significado |
| --- | --- |
| 0 | OK; outputs comprometidos. |
| 1 | Argumento/count/span/ID/duplicado/solapamiento inválido. |
| 2 | Contrato de layout diferente. |
| 3 | Valor de entrada inválido para su tipo. |
| 4 | Capacidad de alguna salida insuficiente. |
| 5 | Error del programa/coerción/aritmética, ubicado en fuente. |
| 6 | Error interno al preparar/ejecutar el módulo nativo. |

## Evidencia y reproducción Cloud, 23/10/2026

El [ejemplo autónomo](../../rpg_frontend/native_example/README.md) genera tres
exports C (registros, aritmética y programa vacío), compila el caller real C11
con -Wall -Wextra -Werror -pedantic y lo enlaza con RPG en un proceso. El test Rust
recibe 934 bytes de registros producidos por C; el SDK los decodifica y los
renderizadores reales entregan dos páginas DSPF/PRTF y NET9999999899000000.21.
El fixture contiene 88 asserts C: decimales mayores que binary64, escala31,
padding/indicadores, rechazo de contrato/IDs/duplicados, capacidades y errores
sin cambios parciales, alias in/out soportado y datos sobrantes preservados.

Un driver C separado también enlaza con la staticlib Rust y ejecuta la llamada
directa y los 88 asserts. No es un mock del retorno RPG: invoca los exports que
llaman las funciones generadas desde los fuentes RPG reales del ejemplo.
PASS: 30 tests Rust (4 nuevos y 26 regresiones afectadas), CLI/API idénticos,
Clippy all-targets -D warnings de ambos crates, formato y compilación/enlace C.
Un comentario C inicialmente rechazado por -Werror se corrigió antes del cierre.

Grafo offline de seis crates locales. No libl400, servicio, libcob/XML o conexión
PostgreSQL. Sin cambios a bibliotecas del host. Aviso COBOL libxml212/209 heredado
sin resolver; XML no validado. No se ejecuta la operación F09 detenida ni sus
cinco archivos, que mantienen su estado separado.

## Pendientes originales y decisiones aún abiertas

SQL embebido sigue pendiente de desarrollo: análisis/precompilación, variables
host con direcciones y nulabilidad explícitas, cursores/resultados, SQLSTATE y
semántica transaccional sobre PF/LF/SQL existentes. IND de RPG es booleano y no
se lo trata como indicador SQL NULL. Esta tanda no selecciona un dialecto nuevo,
no finge un motor y no prueba consultas contra datos simulados como si fueran PG.

También quedan firmas de procedimientos, llamadas de RPG a C/COBOL y ABI por
referencia general, soporte de SQL en los otros lenguajes y resto del frontend.
La integración debe resolver esas decisiones con requisitos y backend reales;
no se postergan a v2 ni se atribuyen automáticamente a F09.

No acredita compilación/registro de *PGM, CALL instalado, bindings de autoridad,
ABI IBM/ILE, optimización release, otros targets/ARM64, terminal/jobs/historial/
spool instalado o aceptación ISO/full. No requiere referencias persistibles de
programa para esta llamada enlazada; catálogo/instalación se califican aparte.
