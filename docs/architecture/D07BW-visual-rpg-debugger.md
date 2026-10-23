# D07BW — depurador visual de fuente RPG pura

## Requisito y comparación

El plan original R08/F07 pide depuración con breakpoints/paso/variables integrada
al entorno de desarrollo. D07BN ya implementa el motor cooperativo Program::debug
y su CLI; D07BV conecta referencias SQL/I/O al navegador, pero no ofrece una
vista de depuración. Las referencias externas/multilenguaje necesitan resolución
y contratos de dependencias/prototipos más amplios. Se eligió el contrato completo
y verificable del motor existente para cerrar su adaptador visual independiente.
No se crea otro motor, una reproducción de trazas ni una variante de listado.

source_tools::debugger aporta Debugger/View, widget real y acciones de teclado.
Es un componente funcional sobre el intérprete puro existente; el host debe
proporcionar render/eventos al callback síncrono. No añade un loop de terminal,
entrada de SEU instalado o un canal de runtime. No modifica ni ejecuta F09 o una
operación equivalente, y no implementa persistencia/historial/recuperación.

## Ejecución, fuente y controles

Debugger::new recibe el buffer, tipo RPGLE, Profile::Free o Column y Options del
motor. No autodetecta perfil ni inicia ejecución. El límite de 65536 bytes se
comprueba antes de copiar; SQLRPGLE, SQL/I/O y otros lenguajes quedan rechazados.
El sitio ejecutable y su posición física proceden de Program::debug_sites.

| Estado/acción | Comportamiento |
| --- | --- |
| Ready, flechas/Pg/Home/End | Elige sitio ejecutable para inspeccionar/configurar. |
| Ready, F9 | Activa/desactiva breakpoint exacto en ese sitio, hasta128 entradas. Un breakpoint inicial de línea que cubra el sitio se retira completo al desactivarlo. |
| Ready, F5 | Devuelve Action::Start; el host llama run explícitamente. No ejecuta desde el handler de tecla. |
| Paused, F11/F10/F6/F5 | StepInto/StepOver/StepOut/Continue reales del motor, sin repetir instrucciones para simular pasos. |
| Paused, F12/F3/Esc | Command::Stop termina esa invocación del intérprete; no señal/proceso externo. |
| Ready/Finished, F12/F3/Esc | Cierra la vista. Un run terminado no vuelve a arrancar con F5. |
| Tab | Fuente, variables visibles, globales y pila. |
| Variables, izquierda/derecha | Recorre texto exacto por bytes, con inicio/fin/longitud visibles y espacios entre corchetes. |
| Stack, Enter | Muestra la sentencia llamadora; no cambia contexto de variables ni ejecuta un salto. |

run compara todo el buffer con la instantánea antes de cualquier instrucción y
lo recibe prestado durante la llamada. Usa exactamente una Program::debug con
sus Options/inputs/presupuesto. Cada pausa entrega a la vista un Stop propio del
motor; el driver renderiza/lee sus eventos y devuelve Command. Su tiempo/memoria
y retorno normal siguen siendo responsabilidad del host, como en D07BN. No hay
threads, replay, timeout/panic isolation o continuación guardada. Las opciones
se fijan al iniciar; F9 en pausa informa el límite y no simula un cambio live.

La fuente seleccionada puede ser distinta de la operación detenida; el marcador
actual y el encabezado conservan la posición real. Locales, globales ocultadas,
CONST y grupos de alias provienen del Stop, sin asignaciones/evaluación de
expresiones por inspección. Seleccionar un frame no fabrica variables de ese
ancestro: la vista de variables sigue siendo del stop actual. Tipos/decimales
usan el texto canónico del motor, sin float; los valores largos se recorren sin
perder ni recortar el dato subyacente. El viewport recorta sólo la presentación.

Completed/Stopped/Failed finaliza la vista, elimina la pila/snapshot activos y
muestra globales finales/parciales realmente alcanzadas. Report::global_variables
reutiliza la misma conversión tipada que los snapshots, incluso si no hubo una
pausa. No depende de recorrer referencias ni añade restricciones al lenguaje.
Error de configuración/input se distingue del fallo de programa y no fabrica
valores o efectos. Se requiere otra instancia explícita para una nueva ejecución;
las inspecciones finales no son una continuación reanudable ni un checkpoint.

En Failed, se muestra el diagnóstico original y se selecciona el sitio ejecutable
más cercano anterior en esa misma línea. Esto permite señalar la sentencia que
contiene un error situado dentro de una expresión, conservando la coordenada
precisa del diagnóstico. No se afirma que el sitio seleccionado sea esa expresión.

## Uso reproducible y evidencia

```sh
cargo test --locked --offline --manifest-path source_tools/Cargo.toml
cargo test --locked --offline --manifest-path rpg_frontend/Cargo.toml
cargo clippy --locked --offline --manifest-path source_tools/Cargo.toml --all-targets -- -D warnings
cargo clippy --locked --offline --manifest-path rpg_frontend/Cargo.toml --all-targets -- -D warnings
cargo run --locked --offline --manifest-path source_tools/Cargo.toml --example debugger_preview
```

Usar un target propio y dependencias ya bloqueadas/en caché. No cambios en
manifiestos/locks/toolchain/host. El widget requiere72×14; bajo ese tamaño muestra
el requisito y sigue admitiendo salida. Fuente/variables/globals/stack usan el
viewport real, páginas y clamps, sin tocar otra región del Buffer.

El ejemplo compone intérprete real y Frame de Ratatui/TestBackend sobre el fixture
debug_values.rpgle. Configura12:5, inicia explícitamente y usa step/next/out/continue:
pausas5→12→13→6. En COMPUTE muestra PRICE=9007199254740992.03, Arg/N comparten alias
y la pila tiene dos invocaciones. Al completar: N=3 y TOTAL=9007199254740992.05;
no queda snapshot activo. El backend de pantalla y los datos son sintéticos;
las operaciones RPG y los valores son realmente ejecutados, no resultados mock.

PASS: 252 pruebas Rust (47 source_tools y205 frontend), 14 nuevas. Clippy
all-targets -D warnings, formato de ambos y ejemplo PASS. Se probaron breakpoints
exactos/línea/límite, pasos y out con frames reales, cancelación sin completar,
CONST/alias/ocultación, pila sin cambiar variables, scroll de CHAR con espacios,
columnas físicas, source snapshot/input inválidos, ejecución sin pausas, errores,
presupuesto y valores parciales, páginas/tamaños/clipping y fin sin replay.

Se reprodujo un fallo real de la vista: un error en expresión de línea4 dejaba
seleccionada línea3. La corrección de selección descrita pasa la reproducción y
la regresión completa. También se corrigieron imports/advertencias Clippy y una
expectativa inicial que omitía el propio nombre del grupo de alias. No se cambió
el motor para satisfacer esas expectativas ni se ocultaron diagnósticos.

Los grafos no contienen l400/libl400; root TUI/F09, SQL/Db2 real, ejecutables
nativos, ARM64, ISO/full, rootfs o reinicio no se calificaron. Suites nativas/COBOL
sin cambios no se repitieron ni sumaron; el warning libxml/XML previo no se revalidó.
F09/cinco archivos intactos, sin equivalente. SLS/TIMI excluidos y Db2 pendiente.
Fuentes DDS denegadas siguen sin reintento ni semántica supuesta.

## Qué cubre y qué resta para R08/G07

| Circuito original | Estado después de esta entrega |
| --- | --- |
| Depuración fuente/paso/variables | Motor D07BN más adaptador visual D07BW completos en el subconjunto puro en proceso declarado. No depuración de ELF/ILE. |
| Edición/navegación | Navegador D07BP/BV y componentes conservados; debugger nuevo no tiene todavía entrada/driver en SEU instalado. No se presenta una revisión de interfaz como integración hecha. |
| Depuración instalada y autoridad | Faltan selección de programa/revisión compilada, enlace con editor/toolchain/autoridad y aceptación PDM/SEU. La ejecución que use el circuito F09 sigue excluida, sin extraer otra ruta. |
| Otros lenguajes/SQL/I/O | Falta instrumentación y contrato de depuración de SQL/I/O y nativo/multilenguaje; no se deduce de los tests del intérprete. |
| Referencias y dependencias | SQL/I/O directo y bindings existentes tienen componentes; quedan referencias externas/multilenguaje/transitivas y resolución de programas/servicios instalados/versiones. No todo depende de F09. |
| G07 del plan | Sigue abierto: crear/compilar/depurar/ejecutar desde fuentes catalogadas sin shell, llamadas entre lenguajes, mismo PF/SQL y listados/spool de punta a punta no están certificados. |

El siguiente trabajo debe elegir otro contrato original verificable de esa tabla;
no ampliar demos o variantes cosméticas. Integración instalada, DDS/contrato y
Db2 conservan sus bloqueos/dependencias concretas; el proyecto no se declara
completo por este componente ni por recuentos históricos de tests.
