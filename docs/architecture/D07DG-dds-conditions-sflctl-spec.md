# D07DG — especificación de decisión DDS condicionado / SFLCTL

24/10/2026, R10/F07. Estado: **contrato parcial, implementación no habilitada**.
Revisión independiente de F09. No se modifica parser, Session, ABI, catálogo,
transporte o runtime para dar por implementada una semántica no sustentada.
La integración instalada DSPF sigue detenida en la frontera documentada en D07DF.

## Evidencia primaria y acceso

| ID | Fuente primaria | Evidencia disponible y límite |
| --- | --- | --- |
| E1 | [IBM i 7.5, Condition, posiciones 7–16](https://www.ibm.com/docs/en/i/7.5.0?topic=44-condition-display-files-positions-7-through-16) | El índice oficial identifica esa zona y números de indicador de dos dígitos 01…99. Apertura nueva: HTTP403; contenido completo no leído. No se repite ni se busca otra versión/API/PDF de esa página. |
| E2 | [IBM i 7.5, SFLCTL](https://www.ibm.com/docs/en/i/7.5.0?topic=80-sflctl-subfile-control-keyword-display-files) | El índice lo describe como keyword de formato de control y menciona orden inmediato. Apertura nueva: HTTP403; no se dispone de sus reglas completas. |
| E3 | [IBM i 7.4, SFL](https://www.ibm.com/docs/en/i/7.4.0?topic=s-sfl) | Sólo índice: el formato de subfile con sus campos precede inmediatamente al control. No apertura directa ni detalle de layout/I/O aceptado. |
| E4 | [IBM, Programming DDS Concepts](https://www.ibm.com/docs/ssw_ibm_i_72/dds/rbafppdf.pdf) | Sólo índice ya obtenido en la búsqueda: marcadores A/O/blanco en columna 7 y condicionamiento en 8–16, sobre la línea o las siguientes. Manual histórico 7.2; no se abrió como ruta alternativa tras los403. No demuestra precedencia, negación o alcance completo. |
| E5 | SFLSIZ/SFLPAG/SFLDSP/SFLDSPCTL | Las cuatro páginas 7.4 devolvieron403 en D07BU. No se solicitan de nuevo, ni por otra versión o PDF. Los extractos anteriores no fijan su semántica operacional. |

No se usan tutoriales de terceros como autoridad. El índice es evidencia parcial,
no lectura completa o aceptación de IBM i. La denegación documental no demuestra
una cuota agotada ni se atribuye a F09. No se descargó código propietario.

## Contrato actual: qué existe y por qué no basta

| Código real | Contrato existente | Trabajo sustantivo que aún falta |
| --- | --- | --- |
| `dspf_compiler/src/parser.rs` y `prtf_compiler/src/parser.rs` | ASCII, columnas fijas, formatos/campos/CF/CA delimitados. El parser compartido rechaza bytes no blancos en 7–16 y keywords SFL/SFLCTL. | Gramática de condiciones con alcance y diagnóstico, atributos de rol y relación de formatos. No basta borrar columnas antes de delegar al parser. |
| `DisplayFile` / `RecordFormat` | Formatos indexados por BTreeMap, campos tipados y tabla de teclas. | Conservar orden físico/procedencia para validar la relación SFL/control. El orden alfabético actual no prueba adyacencia de fuente. |
| `DisplayPlan` / `SubfilePlan` y `Session::new` | El caller elige formato principal, formato de fila distinto, origen local, página y capacidad 1…4096; se comprueba geometría/solapamiento. | Derivación desde DDS, reglas de asociación y coordenadas de subfile. No renombrar esos parámetros como SFLPAG/SFLSIZ IBM. |
| `Session` | Foco, edición, validación y render sobre todos los campos del modelo; IDs estables y selección en memoria. | Visibilidad/editabilidad/validación condicionadas, evaluación al hacer I/O y lifecycle de un subfile. No implementar «ocultar» como sustituto de la semántica faltante. |
| `FunctionResponse::indicator` | Resultado de una operación: sólo el indicador opcional CF/CA está activo. | Estado de indicadores de opción del programa, dirección, ownership, inicialización y actualización. No es un banco general *IN ni INDARA. |
| `format_bindings` / `format_file` | Layouts tipados de campos con nombre, respuestas completas y manifiesto fuente/modelo canónico. | Decidir y comprobar relación entre un campo no seleccionado y el buffer del programa; versionar contratos si cambia el layout/comportamiento. |

No hay un documento primario completo ya materializado en `docs/` o en la evidencia
de este proyecto que resuelva esas reglas. No se exploran otros repositorios,
recursos denegados o el host para obtenerlo.

## Gramática: fijado frente a abierto

Notación de especificación, **no una nueva sintaxis aceptada por el compilador**:

```text
indicator-id       := dos dígitos decimales cuyo valor está entre 01 y 99  [E1]
condition-region   := columnas físicas 7…16 de una entrada DDS          [E1]
logic-marker       := A | O | blanco en columna 7                       [E4, índice]
record-role        := ordinario | subfile | control                     [E2/E3, conceptual]

condition-region -> expresión booleana : ABIERTO
negación y límites de cada slot        : ABIERTO
continuaciones y herencia de condición : ABIERTO
record-role -> declaración exacta      : ABIERTO
SFLCTL(parámetro) -> referencia válida : ABIERTO
```

El texto `SFLCTL(ROW)` ya aparece como construcción **rechazada** en las pruebas
locales. Eso acredita la intención del fixture, no la gramática completa de IBM.
No se fija por memoria una posición de N, número de slots, precedencia A/O,
combinación de líneas o tratamiento de un blanco. E4 por sí sola no lo decide.
La gramática actual sigue rechazando todo ese condicionamiento y SFLCTL.

## Indicadores y evaluación: propuesta local, no semántica aceptada

Un diseño candidato para revisar, sin código de ejecución:

```text
OptionSnapshot = banco explícito de 99 valores booleanos provisto por el caller
Condition      = Literal(indicator-id, polaridad) | All(Condition*) | Any(Condition*)
Evaluate       = función pura Condition × OptionSnapshot -> boolean
```

Este árbol es una representación interna propuesta. No afirma que DDS use esa
precedencia o agrupación: el lowering de columnas/líneas queda bloqueado hasta
leer sus reglas. No se utiliza una lista vacía como true/false implícito ni se
inventa un default para indicadores ausentes. También queda por especificar el
momento del snapshot y si persiste entre operaciones. No se toma el estado global
de RPG ni se modifica `FunctionResponse` para crear ese banco por conveniencia.

La implementación, cuando exista contrato, deberá decidir de forma conjunta:

- Qué se selecciona: campo, keyword o formato; y cómo se compone una condición
  heredada con una local y con continuaciones.
- Qué ocurre con un campo no seleccionado: presentación, teclado/foco, validación,
  copy-in/copy-out y valor/buffer. La API actual exige todos los campos; no se
  supone que borrarlos del mapa o ignorar su error sea correcto.
- Cómo se separan indicadores de opción de los de respuesta CF/CA y otras clases.
  `indicator(91)` del resultado actual no concede estado de opción persistente.
- Cómo validar antes de modificar registros/selección/render para que un fallo
  local no deje cambios parciales. Es una exigencia de calidad del proyecto,
  no una equivalencia de atomicidad o CPF de IBM.

## Relación control/subfile: invariantes y reglas pendientes

E2/E3 permiten identificar dos roles y la necesidad de conservar la relación de
orden en fuente, incluyendo los campos del subfile. No autorizan a asociar dos
formatos arbitrarios del BTreeMap, inferir el control por nombre o usar el primer
formato con filas. Debe preservarse además la referencia explícita cuando su
sintaxis y restricciones queden leídas.

El metamodelo candidato tendría `FormatRole`, `SourceOrder` y una asociación
`Control -> Subfile`, con procedencia de cada keyword/condición. No se agregan
ahora a los modelos públicos ni a los manifiestos: sin reglas no hay lowering o
consumidor correcto que puedan calificarse. Tampoco se asigna una cardinalidad
1:1/n:1 no comprobada o un número máximo de pares por archivo.

Antes de derivar un DisplayPlan hacen falta reglas explícitas para:

| Aspecto | Dependencia exacta |
| --- | --- |
| SFLPAG/SFLSIZ | Dominio y relación de parámetros; casos iguales/diferentes; expansión/capacidad; restricciones de campos condicionados. La capacidad local 4096 no demuestra esos dominios. |
| Posición de filas | Coordenadas de los campos SFL, altura por registro, origen, distribución de página y condiciones que afectan al layout. El origen local del SubfilePlan actual no certifica equivalencia. |
| SFLDSP/SFLDSPCTL | Selección en output e input, combinación de ambos, subfile vacío y controles visibles. Frame vacío 0/0 no especifica un resultado de I/O IBM. |
| SFLCLR/SFLINZ | Alcance y momento de limpiar/inicializar; relación con display y buffers. No se sustituye por Vec::clear/reset de Session. |
| Carga y lectura | RRN, registros modificados, elección de página y estado entre WRITE/READ/EXFMT. IDs locales no se renombran RRN y no se deriva READC de la selección visible. |
| Errores | Rechazo de fuente frente a error local de operación; CPF sólo donde haya evidencia explícita y ruta existente. No generar CPF por analogía. |

## Matriz fuente → regla → prueba futura

Son **criterios pendientes**, no pruebas implementadas, ejecutadas o PASS:

| Fuente necesaria | Regla a fijar | Prueba observable que habilitará |
| --- | --- | --- |
| Detalle completo de E1/E4 | Slots, polaridad, A/O y continuidad | Fuentes mínimas por columna, tabla de verdad completa por expresión, errores en la posición original; ninguna columna descartada |
| Semántica completa de condicionamiento | Campo no seleccionado y momento de evaluación | Mismo programa con snapshots on/off: imagen, foco, validación y buffers según el contrato, sin escrituras parciales |
| E2/E3 completos | Gramática SFL/control, orden y referencias | Par válido con orden no alfabético, control huérfano, referencia errónea, adyacencia inválida y combinaciones no admitidas |
| SFLSIZ/SFLPAG completos | Dominio, igualdad/desigualdad, layout/capacidad | Subfile vacío, una página y varias páginas; límites/campos condicionados; comparación con resultados esperados documentados |
| SFLDSP/SFLDSPCTL/SFLCLR completos | Operaciones, visibilidad y lifecycle | Cargar → controlar/display → recibir → limpiar, con registros/indicadores/errores observables antes y después |
| Contrato de indicador/binding | Ownership y persistencia | Consumidor real C/COBOL/RPG sin banco global inventado, paridad del modelo y roundtrip de manifiesto |

Las pruebas de Session/Exchange/transporte ya aprobadas conservan su alcance
anterior. No suman aceptación DDS condicionado/SFLCTL por ser de pantallas.

## Preguntas concretas que desbloquean implementación

1. ¿Puede aportarse una copia autorizada y legible de las secciones completas de
   DDS de pantalla sobre posiciones 7–16/continuaciones, SFL/SFLCTL y los keywords
   de la tabla, con versión y procedencia? No requiere cambiar credenciales ni
   habilitar acceso; una exportación oficial ya disponible basta para revisión.
2. ¿Cuáles son los slots y las reglas completas de negación, A/O/blanco y
   continuidad/alcance? ¿Qué cambia en lectura, validación y buffers cuando no
   se selecciona un campo? Son respuestas que debe aportar la fuente, no una
   preferencia que el programador pueda suplir.
3. ¿Cuáles son las combinaciones legales y los efectos de cada operación con
   SFLPAG/SFLSIZ iguales o distintos, display/control/clear e indicadores? ¿Cómo
   se conserva y devuelve el estado de registros modificados? Hace falta la
   sección normativa o ejemplos oficiales completos con resultado verificable.

Las decisiones locales razonables siguen separadas: primero un consumidor real
Session en proceso, representación interna explícita y diagnósticos con posición;
sin ABI INDARA, nuevo estado global o instalación por inferencia. No se pide una
aprobación nueva para esas decisiones dentro del alcance ya autorizado. El insumo
faltante es la semántica verificable que deberán representar.

No es una solicitud de ampliar acceso, reintentar403 o activar servicios.
Hasta resolver esas dependencias, el resultado útil es este contrato de decisión
y su trazabilidad, sin wrappers vacíos, parser que simule éxito o casos esperados
inventados. Sin nuevos tests de implementación ni recompilación por este cambio
documental; validación de enlaces locales, evidencia y diff sí corresponde.

F09/cinco archivos, transporte instalado, Worker/CALL, pools físicos y Db2 siguen
intactos/excluidos. Code for IBM i/TN5250 futuros, SLS/TIMI fuera. No aceptación
instalada/ISO/full/ARM64/Alpine, cambios al host, permisos, credenciales o servicios.
