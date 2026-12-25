# D07FA — cursores SQL y registros en el mismo cuerpo RPG

## Capacidad cerrada del perfil

RPGREC1 admite ahora DECLARE/OPEN/FETCH INTO/CLOSE SQL junto con DCL-F y las
operaciones de registros ya implementadas. El productor genérico es el mismo
CRTRPGPGM/rpg400c de [D07EZ](D07EZ-generic-rpg-record-program.md); no una aplicación
especial ni otro dispatcher. El cuerpo generado se compila y ejecuta nativamente
en las pruebas aisladas. El flujo instalado permanece sin ejecutar.

`CallerRecords` mantiene la relación entre nombres declarados y handles opacos
creados por la misma Session del caller. Declarar es metadata. OPEN captura los
parámetros actuales una sola vez, exige transacción activa y recibe un handle
perteneciente a esa Session. FETCH y CLOSE comprueban pertenencia y vigencia;
duplicados, handles cerrados, de otro caller o vencidos por transacción fallan
sin avanzar el cursor. No adopta portales por nombre, no reabre ni retransmite.

El adaptador de Context usa las mismas puertas A3/E2 de recursos, incluidas las
nuevas conexiones `fetch_into` y `owns_cursor`, con autoridad/budget/identidad y
revalidación existentes. No crea permisos, conexión o estado transaccional nuevo.
SQL y registros comparten locks y decisiones explícitas del caller. No hay
CLOSE/COMMIT/ROLLBACK en Drop, compensación ni replay después de un fallo.
Los ejemplos cierran sus cursores explícitamente en la ruta satisfactoria.

Se corrigió un defecto del wire existente: DECLARE CURSOR no conoce su INTO en
OPEN y envía columns0. JobDriver rechazaba cualquier ancho real mayor que cero.
Ahora acepta la cantidad positiva observada dentro del límite solicitado; un
ancho explícito distinto sigue rechazado, y FETCH valida el ancho del INTO
contra el cursor abierto antes de consumir filas. El backend PostgreSQL ya
soportaba esa observación. La corrección se prueba con Server/JobDriver reales
y un backend sintético; no certifica ejecución sobre PostgreSQL ni Db2.

## NULL y tipos explícitos

La configuración tiene un opt-in `sqlstate` que referencia un CHAR(5) global
realmente declarado. No se sintetiza SQLCA ni variable de estado. Debe ser
compatible y no solapar un output/indicador; se valida antes de abrir archivos.
DECLARE no modifica ese host; OPEN/CLOSE y sentencias satisfactorias actualizan
00000 y FETCH sin fila actualiza02000 sin modificar datos/indicadores. Un fallo
interrumpe el cuerpo y conserva su diagnóstico; no se vuelve éxito por actualizar
SQLSTATE. No se añade MONITOR/resume de excepciones.

Se reutiliza el binding SQL tipado existente: `:dato:indicador`, con indicador
signed INT(5), negativo para NULL, cero para no NULL. En un FETCH NULL se conserva
el valor previo del dato y se actualiza el indicador; el programa debe consultar
ese indicador antes de usarlo. Sin indicador, SQLSTATE22002 y hosts intactos.
La asignación de una fila se prepara atómicamente: un error de tipo, precisión,
escala o longitud no publica prefijos de la fila. DEC conserva exactitud, INT(5)
usa rango signed16 y CHAR rechaza truncamiento/no ASCII del perfil; no NaN,
infinito, redondeo o sustitución de NULL por cero/cadena vacía.

Esto completa NULL **SQL** en el perfil combinado, no registros PF/LF anulables.
El buffer de registros actual sigue siendo CHAR/DEC no NULL. OPEN de un esquema
nullable se rechaza expresamente; falta un contrato de indicador de registro
antes de ampliar ese formato. No se presenta ese código faltante como prueba
pendiente ni se transporta NULL silenciosamente por un buffer no nullable.

## Dos aplicaciones por el productor genérico

`source_tools/tests/record_programs/cursor_total.{rpgle,json}` lee un LF M1 y
recorre un cursor SQL con una fila decimal y una NULL. Devuelve total71.25,
un NULL y el importe2.50 leído del LF, sobre el mismo caller.
`cursor_apply.{rpgle,json}` lee con bloqueo un PF M2 y obtiene el ajuste de un
cursor SQL parametrizado. Con delta0.75 escribe72.00; con NULL conserva71.25,
devuelve indicador−1 y no envía SQL aritmético ni UPDATE. MODE1/2 son
COMMIT/ROLLBACK explícitos; MODE0 deja el ámbito activo para el caller.
Los nombres/tablas de consulta son fixtures sintéticos declarados, no un esquema
instalado ni una fuente productiva de datos.

Además de las rutas satisfactorias se prueban cursor duplicado/cerrado/foreign,
fin transaccional, ausencia de indicador NULL, datos inválidos, cancelación
sintética57014 y recibo FETCH incierto. Cancelar es un evento finito del backend
de prueba, sin señales ni manipulación de procesos. Al fallar no se envían
UPDATE, CLOSE, rollback o replay añadidos. Locks y efectos previos permanecen;
Failed/Unknown impiden continuar por la misma entrada de actualización.

## Frontera del main y calificación

El main enlazado requiere `L400_RUNTIME_FD` y `InheritedJob` usa
`ffi::execute_inherited_command` → RuntimeSession del canal autenticado. Su
retorno CPF puede usar L400RETURNCPF por ese mismo canal. Una ejecución
satisfactoria del main exige comunicación con el job instalado, fuera del ensayo
autorizado; no se fabrica un descriptor, socket, daemon ni dispatcher alternativo.

Sí se califica el rechazo local del main propio en modo artifact-only, con todas
las variables de canal/socket ausentes: se detiene antes de InheritedJob y el
finish sin descriptor no envía retorno. Este resultado no equivale a ejecutar
satisfactoriamente el programa instalado. Los cuerpos nativos usan fuentes y
productor reales con Session/JobDriver/Server en proceso y motor/almacenamiento/
locks sintéticos, sin red ni runtime instalado.

Los recibos y conteos finales están en
`evidence/d07fa-rpg-cursor-record-profile-20261026/qualification.json`, incluidos
fallo OPEN inicial, corrección, pruebas, Clippy, build/inspección CLI, rechazo
local del main y preservación/restauración. No formato global aprobado.

## Pendientes separados

Desarrollo del perfil aún parcial: buffers de registros nullable, tipos/claves
parciales y lenguaje fuera del subconjunto; no RPG general ni ABI IBM. El modelo
de cursores es forward-only WITHOUT HOLD existente. No se agrega scroll/HOLD,
transacción independiente por servicio, reconexión ni compensación de efectos.

Código genérico y rutas del caller conectados; provisión/aceptación instalada,
motor real/Db2/SDK/plataforma e ISO/full/ARM64/musl/XML siguen pendientes. No se
instala software ni se ejecuta JobSession/Worker/CALL instalado, F09, historial,
journal/recuperación, espera humana o señales. F09 y cambios ajenos intactos;
ABI2 y C ABI3 conservan su contrato. SLS/TIMI excluidos y TN5250/Code for IBM i
siguen futuros. Se reutilizan los contratos/fuentes IBM ya verificados en
[D07ED](D07ED-borrowed-caller-resources.md) y [D04](D04-record-cursors.md), sin
reintentar fuentes403 ni descargar SDK.

Calificación final:327 pruebas seleccionadas PASS, cero ignored; Clippy estricto
core/tests y frontend/source_tools, tipos/compilación TUI y formato focalizado
PASS. CLI real enlaza e inspecciona ambos programas nuevos, rechaza5 entradas
inválidas y ejecuta2 rechazos artifact-only del main propio. Main positivo
NOT_RUN. No representa una ISO ni persistencia real.
