# D07AS — Frontend RPG libre para registros

Parcial original F07/R09/R10. No había frontend RPG en el árbol. SQL existente
ofrece comandos y acceso a resultados por el servicio, pero no un precompilador
embebido independiente. Se implementa primero la base RPG que puede usar los
registros DSPF/PRTF actuales sin servicio, contexto de job o historial.

## Perfil RPG-FREE1

El crate aislado `rpg_frontend/l400-rpg-frontend` compila a AST tipado y lo evalúa
en proceso; no emite código máquina ni un objeto *PGM. Es un subconjunto Linux/400
publicado, no compatibilidad completa con el compilador IBM. Las grafías de
declaraciones siguen RPG libre convencional; las limitaciones y semántica actuales
se especifican aquí y los demás requisitos RPG continúan abiertos.

| Construcción | Comportamiento actual |
| --- | --- |
| `**free` | Primera línea obligatoria, fuente ASCII; comentarios `//`. |
| `dcl-s` | Variable con CHAR(n), PACKED(p:s) o IND; opcional INZ(literal). |
| `dcl-ds ... qualified; ... end-ds;` | Subcampos tipados y referencias DS.CAMPO. |
| CHAR | 1–4096 caracteres ASCII, longitud fija con espacios, sin truncamiento. |
| PACKED | Precisión 1–31, escala 0–p, coeficiente exacto; no layout binario packed. |
| IND | Booleano, literales *ON/*OFF; inicializa *OFF. |
| `=`, `+=`, `-=`, `*=` | Asignación tipada; compuestas sólo numéricas. |
| `+`, `-`, `*`, unarios, paréntesis | Precedencia convencional y operaciones comprobadas. |
| Comparaciones | =/<> y orden numérico/textual; indicadores sólo igualdad/desigualdad. |
| AND/OR/NOT | Condiciones booleanas, AND/OR con cortocircuito. |
| IF/ELSE/ENDIF | Bloques anidados y condición booleana obligatoria. |

Nombres ASCII de 1–32 letras/dígitos/underscore, empezando por letra; no distingue
mayúsculas/minúsculas. Palabras reservadas no pueden usarse como nombres. Strings
usan comilla simple duplicada, preservan su contenido y no expanden escapes. Las
comparaciones CHAR ignoran espacios finales bajo colación ASCII, sin alterar los
datos almacenados. Cada ejecución usa almacenamiento nuevo con INZ/defaults:
no representa activation groups ni persistencia de variables entre CALLs.

No se soportan todavía formato fijo, INT/fechas/arrays, FOR/DO, procedimientos,
CALL, CHAIN/SETLL/READ/READE/WRITE/UPDATE/DELETE, EXFMT, builtins o EXEC SQL.
Estos son pendientes originales; no se los mueve a v2 ni se simula su ejecución.
Tampoco se soportan división, concatenación, redondeo o truncamiento implícito.

## Decimales y diagnósticos

Se expone `l400_prtf::DecimalType` para reutilizar el codec canónico existente;
no cambia el comportamiento de los campos/renderizadores anteriores. El frontend
lo usa para validar entradas, inicializadores y resultados PACKED. Los literales
de fuente normalizan ceros iniciales; los datos de entrada siguen la canonicalidad
del SDK. Cambio de escala sólo si es exacto; desbordamiento o dígitos perdidos dan
error con línea/columna. No hay conversión a binary64.

Los intermedios usan i128 comprobado y escala máxima 31, después de reducir ceros
fraccionarios no significativos. Esto puede rechazar expresiones que un motor
RPG de mayor precisión resolvería: no se afirma aritmética RPG general. Las
comparaciones de magnitudes evitan multiplicaciones de escala que podrían
desbordar al comparar números legales con escalas muy diferentes.

El lexer y el comprobador de tipos producen ubicación uno-based de errores.
No se salta una sentencia desconocida ni se transforma en comando del sistema.
`rpg-check < fuente.rpgle` valida fuente/AST y devuelve código 2 por error;
no evalúa el programa ni produce un ejecutable.

Límites: fuente 65536 bytes, 8192 tokens, 256 variables/subcampos, 32 estructuras,
128 subcampos por estructura, 65536 bytes CHAR acumulados, strings 4096,
2048 sentencias y profundidad 32 de bloques/expresiones. No hay bucles o llamadas
que eludan esas cotas. Un fallo descarta la evaluación local y conserva las
entradas del llamador; no es una prueba de recuperación tras caída.

## Binding con DSPF/PRTF

`Program::bind_record` compara nombres, cantidad de campos y tipos/longitudes/
precisión/escala exactos de una DS con el RecordBinding existente. El adaptador
conserva el contrato L400TXT1 y valida sus bytes completos al importar. No es una
ABI nativa, descriptor de autoridad o identidad de objeto catalogado.

`execute_records` valida todos los registros de entrada, rechaza roles duplicados
y evalúa sus valores. `Execution::encode_record` comprueba la estructura y entrega
un buffer nuevo validado por el SDK. CHAR fija produce todos sus espacios hasta n;
no conserva la longitud variable original como metadata oculta. Los registros
resultantes siguen siendo válidos para los demás consumidores L400TXT1.

Los bindings se usan por nombre de campo, no por un supuesto layout packed RPG.
No requieren persistir referencias de *PGM para esta evaluación; registro y
metadata persistible del programa siguen pendientes de la integración real.

## Caso y evidencia Cloud, 23/10/2026

[Fuente RPG completa](../../rpg_frontend/examples/line_amount.rpgle) y
[reproducción](../../rpg_frontend/README.md). El programa define Item/Detail,
marca Rejected para QTY negativo y, en otro caso, incrementa QTY y calcula AMOUNT.
Las operaciones están en el fuente RPG, no codificadas por caso en el evaluador.

Dos registros sintéticos: precio0.10/QTY1 y precio999999.99/QTY9999999998. El RPG
produce QTY2/9999999999 e importes0.20/9999999899000000.01. Los buffers se validan
por SDK y los modelos reales muestran dos páginas DSPF y dos PRTF, con
QTYSUM10000000001/NETSUM9999999899000000.21. Son límites del tipo DDS, no aceptación
de la regla de negocio INT_MAX de ORDAPP ni un programa RPG instalado.

PASS: 16 pruebas nuevas del frontend/bindings y 3 del descriptor decimal
compartido; Clippy all-targets de RPG/PRTF con -D warnings, formato, CLI y ejemplo.
Incluyen precisión, escala/overflow, padding, condiciones, entradas intactas,
esquema/tipos/duplicados, errores posicionados y cotas de parser/almacenamiento.
No se repitieron suites cerradas sin cambios: el codec anterior sólo se expone
mediante un descriptor adicional; el recorrido nuevo cubre el impacto del binding.

No hay libl400, backend terminal, libcob o XML en el grafo de esta prueba. El aviso
libxml212/209 del toolchain COBOL de D07AR permanece sin resolver; no se modifican
bibliotecas del host ni se considera XML validado. No se ejecutaron servicio,
Linux/400 CALL/jobs/historial, spool, terminal instalada, PostgreSQL o ISO/full.

Referencia primaria para grafías declarativas:
[RPG libre, IBM Developer](https://developer.ibm.com/articles/i-ibmi-rpg-support/).
No se reintentaron los accesos documentales 403 previos ni se presume semántica
de construcciones ajenas a este perfil.

## Pendientes originales

Desarrollo separable: ampliar frontend/control de flujo/procedimientos y backend
nativo RPG; precompilación SQL y bindings tipados de host; adaptadores de I/O
cuando sus contratos puedan verificarse independientemente. Revisar dependencias
reales antes de elegir el próximo incremento.

Integración pendiente: fuentes/programas catalogados, referencias persistibles,
CRTDSPF/CRTPRTF y frontend instalado, CALL con contexto, PF/LF/SQL concurrentes,
aplicación persistente y spool. El ensayo F09 específico sigue detenido con sus
cinco archivos intactos. Sólo los pasos que entren a ese circuito quedan
excluidos; el resto de los faltantes no se atribuye automáticamente a él.
