# D07DD — contrato de intercambio DSPF síncrono en proceso

24/10/2026. R09/R10/F07. Cierra una pieza concreta: registros del programa →
presentación del formato → eventos/validación → respuesta y copia de datos al
programa. Reutiliza `Session`, `DisplayPlan`, L400TXT1 y L4DRSP1. No añade sintaxis
RPG EXFMT, SFLCTL, un protocolo de job o una ABI IBM/ILE general.

## Referencia funcional y evidencia disponible

Referencias primarias IBM consultadas el24/10/2026:

- [EXFMT, IBM i7.5](https://www.ibm.com/docs/en/i/7.5.0?topic=codes-exfmt-writethen-read-format):
  el resultado oficial indexado describe escritura seguida de lectura del mismo
  formato WORKSTN. La página directa devolvió403; no se reintentó.
- [WORKSTN externo, IBM i7.5](https://www.ibm.com/docs/en/i/7.5.0?topic=files-using-externally-described-workstn):
  el resultado oficial indexado distingue CA: retorna indicador sin alterar el
  registro del programa. El fetch directo no entregó contenido y no se repitió.
- [CFnn](https://www.ibm.com/docs/en/i/7.4.0?topic=c-cfnn) y
  [CAnn](https://www.ibm.com/docs/en/i/7.4.0?topic=c-cann), IBM i7.4: los resultados
  oficiales indexados distinguen transferencia de datos modificados por CF y
  ausencia de datos de entrada por CA; el indicador de respuesta CA es01..99.
  No se solicitó la página directa ni se amplió esa información por inferencia.
- [Application Display Programming, archivo histórico V5R3 de IBM](https://public.dhe.ibm.com/systems/power/docs/systemi/v5r3/ja_JP/sc415715.pdf):
  el texto indexado distingue campos de salida enviados del programa al display.
  El documento completo respondió502; no se reintentó. Es referencia histórica,
  no prueba de comportamiento actual7.6. El PDF7.6 identificado tampoco pudo
  leerse (403); no se usa para justificar nueva semántica.

La evidencia primaria disponible es **indexada**, no lectura completa de esos
manuales. Sustenta sólo las distinciones anteriores. No se copió código IBM.
Ownership Rust, transporte, cancelación y errores siguientes son decisiones
explícitas de Linux/400 apoyadas en sus contratos ya implementados; no se atribuyen
a IBM. No se infieren comportamiento de SFLCTL, ODP/INVITE/NOWAIT, indicadores
globales, MDT, overlays, CCSID/EBCDIC, excepciones RPG o compatibilidad TN5250.

## Perfil finito y decisiones técnicas

`response::exchange::Exchange` es una API Rust segura, sin raw pointers o exports
FFI nuevos. Recibe un `ResponseBinding` compilado y `DisplayPlan` explícito del
mismo formato/fila/capacidad, más un límite de1..10000 lecturas de eventos. El
binding exige CF/CA declaradas, como antes. El host conserva la responsabilidad
de seleccionar un DSPF autorizado; aquí no se abre catálogo ni se concede identidad.

El programa es dueño de `ProgramData { values, rows }`. Durante `run` presta un
`&mut` exclusivo, pero la implementación opera sobre copias privadas. Todos los
registros iniciales y el plan se comprueban antes de presentar o leer. El driver
recibe un Frame prestado, sin retener la Session; `present` precede cada `read`.
Los eventos son el `Event` existente. `Input::Cancel` es cancelación explícita del
controlador en proceso; `EndOfInput` indica que no hay más entrada. No son señales
de proceso, teclas CA fabricadas ni solicitudes al servicio.

Enter y CF ejecutan la validación tipada y la validación pura del programa. Errores
de campo dejan los borradores internos editables y se presentan en el Frame
siguiente. Sólo al completar con éxito se reemplaza `ProgramData` entero. CF además
codifica la respuesta L4DRSP1 completa **antes** de copiar al programa. Enter
retorna `Submission` tipado; no se inventa un número CF o un wire Enter en L4DRSP1.
Las teclas se resuelven por la tabla CF/CA declarada: CA12 no se confunde con
Input::Cancel, y F3 no declarada es un error, no salida implícita.
CA no invoca al validador, retorna su respuesta sin datos y conserva exactamente
los registros prestados, incluso si el borrador interno era inválido.

Cancelación, EOF, errores del driver/modelo/codec/validador y límite de eventos
conservan los registros del programa. Ninguna operación reconecta, repite una
lectura fallida, reconstruye historial o publica un cambio parcial. El render ya
mostrado no se puede deshacer: esta propiedad no promete rollback de terminal,
callbacks nativos, base de datos ni otros efectos de una aplicación; validadores
puros conservan el contrato previo. Cada `run` crea una Session nueva; no persiste
foco, borradores o selección de otro intercambio. Filas e IDs siguen el modelo
actual y no se presentan como RRN/SFLCTL IBM.

`Completion` separa Enter, Function(CF/CA), Cancelled, EndOfInput y Exited del
modelo. `ExchangeError` distingue preflight, sesión, binding, transporte y límite.
No escribe CPF, no llama finish_program, no crea job/transacción ni transforma
una desconexión en CA12. El programa decide su flujo usando esos resultados.
Los consumidores C/COBOL siguen usando los buffers caller-owned y lectores
L4DRSP1 existentes. Un export de **fixture** sirve sólo para probar un caller C
real; no es API de runtime Linux/400 ni instalación de un servicio.

## Matriz fuente → comportamiento → prueba observable

| Fuente / decisión | Comportamiento del perfil | Prueba / consumidor |
| --- | --- | --- |
| IBM EXFMT indexado + Session/render | Presentar los valores del programa antes de solicitar respuesta del mismo formato | driver registra orden present/read y Frame inicial; caller C aporta el registro inicial |
| IBM WORKSTN/CA indexados + FunctionResponse | CA entrega control/indicador sin copy-out de datos | borrador inválido, CA12, validador no llamado y ProgramData idéntico; C confirma wire28bytes |
| IBM CF indexado + Session.function_with | CF tipada válida vuelve al programa; errores no finalizan | CF17 inválida y corregida, Frame con error, resultado decimal exacto; C lee el wire real |
| Session.submit_with + decisión de API | Enter devuelve datos sin fabricar una tecla CF | validación/copy-out Enter, respuesta tipada sin wire inventado |
| RecordBinding/ResponseBinding existentes | Datos y contrato principal/fila/capacidad deben coincidir antes de efectos | plan/fila/capacidad erróneos, registro inicial inválido, IDs/filas/capacidad comprobados sin driver |
| Decisión ownership Rust | Stage privado y reemplazo completo al final | errores de validador/codec/driver no modifican ningún registro externo |
| Decisión cancelación en proceso | Cancel/EOF/error son distintos de CA; sin reintento | recibos distintos, conteo exacto de present/read y caller data intactos |
| Decisión de recursos | Presupuesto explícito, sin loop infinito | límite agotado tras número exacto de eventos, sin publicación |
| Plan/subfile y validación existentes | Navegación y errores usan filas/modelo reales | varios registros, selección y validación off-page; no simular SFLCTL |
| L4DRSP1/L400TXT1 existentes | Consumidor nativo usa la respuesta auténtica y conserva precisión | caller C → registro SDK → Exchange/Session → CF wire → lector C y cálculo exacto sintético |

## Decisiones separadas: no implementadas aquí

Transporte terminal↔job instalado (correlación, reentrancia, reconexión, timeout),
autenticación y reautorización del display, mapping CPF/%STATUS y lifecycle con
Worker/CALL necesitan un contrato operacional separado. Este perfil no autoriza
esos accesos ni los resuelve con otro runtime. No se instala/activa terminal o
servicio, abre puertos, cambia permisos/host/credenciales, ejecuta Worker/CALL o
reformula el ensayo F09 denegado. Sus cinco archivos siguen intactos.

DDS condicionado/SFLCTL y ABI/ILE general siguen pendientes de especificación
respaldada. Db2 sin SDK, pools físicos y writers no cambian. SLS/TIMI excluidos;
Code for IBM i100% y TN5250 futuros. Este intercambio en proceso no certifica
aceptación instalada, ISO/full/ARM64/Alpine ni compatibilidad completa IBM i.

## Reproducción de componentes

Desde la raíz, con Rust estable y cc existentes, sin instalar ni descargar:

```sh
export CARGO_TARGET_DIR=/tmp/l400-exchange-check
cargo test --offline --locked --manifest-path format_bindings/Cargo.toml --test exchange
cargo build --offline --locked --manifest-path format_bindings/Cargo.toml --example exchange_fixture --example exchange_codegen
"$CARGO_TARGET_DIR/debug/examples/exchange_codegen" "$CARGO_TARGET_DIR/exchange-new-fixture"
cc -std=c11 -Wall -Wextra -Werror -I "$CARGO_TARGET_DIR/exchange-new-fixture" -I format_bindings/include format_bindings/tests/exchange_native/driver.c "$CARGO_TARGET_DIR/debug/examples/libexchange_fixture.a" -ldl -lpthread -lm -o "$CARGO_TARGET_DIR/exchange-new-fixture/consumer"
"$CARGO_TARGET_DIR/exchange-new-fixture/consumer"
```

El directorio exchange-new-fixture debe ser nuevo; el codegen rechaza uno ya
existente. Los exports `fixture_*` pertenecen sólo al ejemplo de prueba, no al
runtime distribuido. Ejecución ordinaria del consumidor C, nunca Worker/CALL.
Calificación GNU/x86_64 en Cloud:24 Rust distintos PASS (11 nuevos),44 controles
C reales, Clippy estricto del componente/core, formato y check TUI PASS. Las13
regresiones de respuestas comprueban el wire previo sin cambiarlo. No se suman
las baterías históricas de validadores/lenguajes ni se declara aceptación instalada.
El grafo del consumidor contiene sólo format-bindings/dspf/prtf, sin libl400 o
su código de historial. Registros, filas, teclas y validación son datos sintéticos;
las respuestas y frames provienen de las implementaciones reales.
