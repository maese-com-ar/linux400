# D07BQ — teclas CF/CA declaradas por el programa

## Brecha original independiente

R10/F07 exige DDS con teclas e indicadores para formularios conducidos por el
programa. D07AM sólo aceptaba F1/F3/F12 fijas y rechazaba las declaraciones CF/CA.
Este incremento incorpora esa parte pendiente en el parser y la sesión DSPF
existentes. No añade otra variante de SEU ni ejecuta su integración completa,
que permanece pendiente por la exclusión recibida. Los cinco grafos de pruebas
son independientes de libl400/F09, sin terminal, jobs, historial o persistencia.

## Subconjunto y respuesta

Se admiten CF01..CF24 y CA01..CA24 en el registro principal, en la línea R o en
una línea de continuación dedicada, desde columna45. Ejemplo incluido:

```text
     A          R FORM                      CF17(91 'Check amount')
     A                                      CA12(12 'Back')
     A            NUMBER          18S 2I  2  4
```

Cada línea contiene una tecla, indicador opcional de dos dígitos01..99 y texto
documental opcional de1..50ASCII imprimibles. Apóstrofes se duplican. CF17 y
CF17(91) son válidos; una etiqueta requiere indicador. No se dibuja esa etiqueta
automáticamente ni se le atribuye una acción de negocio como guardar/refrescar.
Una tecla no puede ser CF y CA en el mismo archivo, ni declararse dos veces en
el mismo formato. El parser conserva las posiciones de los diagnósticos después
de las continuaciones; no descarta columnas condicionadas o campos desconocidos.

`RecordFormat::function_keys` expone las definiciones compiladas.
`Session::event(Function(n))` las usa cuando el formato principal tiene teclas
declaradas. En ese caso sólo sus teclas son válidas, incluidas F1/F3/F12 si están
declaradas; una no declarada falla sin cambiar datos/estado. Formatos sin tabla
mantienen el comportamiento previo de F1ayuda/F3salir/F12cancelar. Enter conserva
su entrega habitual. Sólo la tabla del formato principal gobierna la sesión:
una definición en formato de subfile se rechaza al preparar el plan.

| Tipo | Comportamiento observable |
| --- | --- |
| CF | Valida todos los datos editables, incluidas filas de páginas no visibles. Devuelve `Outcome::Function` con `FunctionResponse.data=Some(Submission)` completo y cierra. Si falla, conserva borradores, devuelve errores de campo y enfoca el primer rechazo, sin respuesta ni datos parciales. |
| CA | Devuelve `Outcome::Function` con `data=None`, incluso con borradores inválidos. Descarta los borradores locales y cierra; no transmite datos ni ejecuta validación de campos/aplicación. |

`Session::function_with(n, validator)` permite validación pura de aplicación
para CF antes del cierre, mediante el mismo mecanismo de `submit_with`. Rechazo
de campos o error de aplicación conserva la sesión abierta. CA no llama a ese
validador. Una sesión cerrada no admite una segunda respuesta. La respuesta
contiene tecla/clase/texto/indicador; `indicator(1..99)` devuelve encendido sólo
para su indicador opcional y apagado para los demás. Índices fuera de rango
fallan. Es el resultado de una operación, no una matriz *IN global mutable.

El adaptador de teclado existente traduce F1..F24 y Shift+F1..F12; el modelo
decide si están declaradas. Repeticiones y releases no despachan acciones. El
ejemplo ORDAPP fijo conserva sus acciones y rechaza en preflight tablas para
las que no tiene handler, en lugar de atribuirles éxito o un significado nuevo.
Los manifiestos existentes conservan fuente/modelo/teclas al recargarse; los
contratos L400TXT1 siguen describiendo el layout del registro, no identidad ni
comportamiento completo de un objeto instalado. No cambian locks o dependencias.

## Evidencia

```sh
cargo test --locked --offline --manifest-path dspf_compiler/Cargo.toml
cargo test --locked --offline --manifest-path dspf_tui/Cargo.toml
cargo test --locked --offline --manifest-path format_bindings/Cargo.toml
cargo test --locked --offline --manifest-path format_file/Cargo.toml
cargo test --locked --offline --manifest-path examples/order_entry_memory/Cargo.toml
cargo run --locked --offline --manifest-path dspf_compiler/Cargo.toml --example function_keys_preview
```

PASS137Rust:52DSPF,18adaptador,28bindings,23archivos compilados,16ORDAPP;
21tests nuevos. Clippy all-targets -D warnings y formato de los cinco crates PASS.
El ejemplo devuelve CF17/indicador91/NUMBER9007199254740992.03 exacto y
CA12/indicador12 sin datos. La integración carga el manifiesto real, decodifica
Shift+F5, valida el valor incorrecto, pinta el error en Buffer Ratatui, corrige
y recibe el dato exacto del modelo. No mock de validación/render/respuesta.

El primer recorrido conservó un fallo de regresión: una expectativa anterior
rechazaba Shift+F3 al decodificar; ahora corresponde F15. Se corrigió para
comprobar el rechazo de F15 no declarada en el modelo y la conservación de los
datos/etapa de ORDAPP. La batería posterior pasa completa. No se oculta el fallo.
También se cubren todos los números/indicadores, sintaxis y duplicados, ámbito
de formato, posiciones, cancelación con datos inválidos, filas fuera de página,
validación de aplicación y cierre, roundtrip y compatibilidad del flujo existente.
Suites RPG/sesión SQL/nativo/PRTF sin cambio no repetidas ni sumadas.

## Fuentes y límites

La información oficial indexada recuperada antes de las denegaciones describe
CF como devolución de datos modificados y CA como devolución sin datos de entrada,
con indicador opcional: [IBM CFnn](https://www.ibm.com/docs/en/i/7.4.0?topic=c-cfnn),
[IBM CAnn](https://www.ibm.com/docs/en/i/7.4.0?topic=c-cann).
Las aperturas directas de [CF7.6](https://www.ibm.com/docs/en/i/7.6.0?topic=80-cfnn-command-function-keyword-display-files)
y [CA7.6](https://www.ibm.com/docs/en/i/7.6.0?topic=80-cann-command-attention-keyword-display-files)
devolvieron403. No se reintentaron ni se buscaron rutas alternativas después.
El contrato anterior es un subconjunto Linux/400 explícito con las diferencias
de API indicadas; no acredita compatibilidad completa DDS/IBM i.

Quedan claves a nivel de archivo, condicionamiento de opciones/campos, indicadores
de salida generales, SFLCTL/RETKEY/SFLENTER, terminal/protocolo5250, EXFMT/WRITE
instalados y bindings de respuesta a lenguajes. Esos pendientes no se declaran
resueltos ni se atribuyen todos a F09: algunos requieren más especificación/modelo
y otros integración autorizada. PDM/SEU completo, CALL/job/historial/spool y
persistencia/recuperación dependientes del circuito excluido siguen sin ejecutar.
No R10/F07 general, motor SQL/Db2, ARM64, ISO/full o aceptación instalada.
F09/cinco archivos intactos, sin equivalentes; SLS/TIMI excluidos; Db2 objetivo
pendiente y PostgreSQL soporte actual. Todo en Cloud, sin Andrex, backups nuevos,
host/credenciales/permisos, cambios al PR, merge, tags, Actions o despliegue.
