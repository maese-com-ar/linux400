# D07BI — Registros compartidos COBOL/C → RPG nativo

Base `7ad3e52ec764296dffe42b169ec2319e4a03805c`, mismo linux400 Codex Cloud,
23/10/2026. El [corte original R01–R15](../plan/scope-cut-20261023.md) encuentra
F05–F13 parciales y prioriza este enlace R09/R10/F07: compartir lógica RPG desde
COBOL mediante registros de pantalla/informe existentes. No amplía sintaxis SQL,
almacenamiento, catálogo ni operación de recuperación F09.

## Desarrollo

`Program::c_record_header(prefix, &input_adapter, &output_adapter)` genera un
header C11 autocontenido para una DS de entrada y una DS de salida. Valida ambos
RecordAdapter contra el programa y los namespaces generados; incluye el header
C RPG existente y los headers SDK de ambos registros. Usa el formato L400TXT1 y
la ABI L400RPGCALL1 sin cambiar ninguno de sus contratos o exports Rust.

El caller enlaza `emit_c_module(prefix)` compilado para el mismo target. La
función generada `prefix_records(input, input_length, output, output_capacity,
written, diagnostic)` comprueba spans/capacidad/schema, obtiene campos con los
getters SDK, construye los descriptores tipados e invoca `prefix_invoke`. Reconstruye
el registro de salida con setters SDK sobre staging local y sólo entonces copia
al caller. No hay offsets, IDs de variables ni conversiones manuales del consumidor.

El adaptador devuelve los estados RPG v1. Cualquier error conserva los bytes de
salida y `*written`; input/output pueden compartir almacenamiento válido. El caller
suministra memoria válida y contadores/diagnóstico disjuntos/alineados conforme
al contrato C existente. No valida direcciones arbitrarias ni retiene punteros.
Los errores de preflight del adaptador no escriben diagnóstico; una invocación
nativa conserva la semántica diagnóstica v1. No es una nueva ABI binaria IBM/ILE.

Sólo se importa/exporta la DS elegida en cada dirección; las demás variables
arrancan con INZ/default en cada llamada. Para devolver flags/escalares adicionales
se conserva la ABI de argumentos C existente; el adaptador no convierte un flag
RPG de negocio en un error. La identidad del export enlazado pertenece al caller;
el contrato C es de layout, no una firma/autorización o identidad del programa.

## Circuito nativo verificable

`native_example/tests/cobol/check.sh` usa únicamente target privado, Cargo offline,
C11 y un GnuCOBOL existente. Genera header/COPY/inputs en un directorio nuevo, rechaza
reemplazar un fixture previo, compila COBOL con -Wall/-Wextra/-Werror y enlaza el
C driver con la staticlib RPG. Las bibliotecas de enlace se toman del reporte
`rustc --print=native-static-libs`, sin eval ni flags de otro target. El caller
COBOL hace CALL STATIC al puente C, que delega directamente al adaptador generado.
No reimplementa los descriptores ni el cálculo RPG.

El fuente real line_amount.rpgle incrementa cantidad y calcula importe decimal.
Dos registros dan QTY2/9999999999 y AMOUNT0.20/9999999899000000.01. SDK comprueba
cada byte contra la ejecución interpretada; los renderizadores DSPF y PRTF reales
producen dos páginas y QTY10000000001/NET9999999899000000.21. La identidad de fila
DSPF elimina sólo el relleno CHAR final; el registro conserva todos sus espacios.

## Evidencia

PASS218 tests Rust:121 frontend,54 sesión,43 nativo; cuatro nuevos: tres de
generación/enlace de contratos y uno de transferencia C real. Este último ejecuta
38 controles C: resultados, schema, tipos, longitud/capacidad, errores con salida
intacta y alias input/output. El driver GnuCOBOL real pasa otros13, incluyendo
error de registro/overflow con salida intacta. Son51 controles nuevos, separados
de las95 comprobaciones C de regresión ya existentes.

Clippy all-targets -D warnings y formato de tres crates, sesión sin features y
sintaxis del script PASS. Grafos locales sin libl400, sin nuevas dependencias ni
bibliotecas host. Dos PostgreSQL live ignorados. GnuCOBOL3.2/glibc/x86_64 del
sysroot privado existente; Rust estable1.99.1. Se conserva el aviso heredado
libxml212/209; XML no probado ni bibliotecas modificadas.

Correcciones de fixture conservadas en logs: vida del modelo DSPF en el ejemplo
Rust; separación de ID lógico frente al campo CHAR rellenado; y test que asumía
DS vacía aunque el perfil existente la rechaza. No se amplió el parser. El primer
intento de corregir ese test no encontró el texto tras rustfmt y no lo modificó;
se corrigió la función por su nombre antes de la batería final. No se atribuyen
esas fallas de fixture al runtime instalado.

## Límites

Este incremento completa el enlace de registros C/COBOL→RPG dentro de su perfil
estático en proceso. R09/R10/G07 generales siguen parciales: no CALL/catalogación,
ILE, activation groups, jobs, mensajes, PF/LF persistente, SQL, terminal/spool
instalados, debugger o aplicación completa. No ejecuta motor SQL/Db2, ISO/full,
ARM64, GnuCOBOL rootfs ni aceptación humana. No toca los cinco archivos F09 ni
implementa una vía equivalente. No se ejecuta código de la tarea detenida.

El código se publica sólo en la WIP de PR17 draft/develop. Recuperabilidad por
blobs del remoto verificados, sin backups/bundles nuevos; limpiar sólo el target
propio regenerable una vez finalizada toda prueba y obtenido el lock Cargo.
