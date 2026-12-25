# D07FB — buffers nullable de registros RPG

El productor genérico CRTRPGPGM/rpg400c admite un mapa `nulls` en cada archivo
RPGREC1, por ejemplo `"nulls":{"AMOUNT":"AMOUNT_NULL"}`. AMOUNT es un campo
del layout de datos y AMOUNT_NULL un miembro INT(5) del mismo DS. El esquema
real devuelto por OPEN debe declarar ese campo nullable. Nombres canónicos,
miembros distintos, tipos y todos los sitios de I/O se validan antes del cuerpo;
las claves nullable siguen rechazadas. No se agrega sintaxis RPG/ABI IBM general.

El indicador de este perfil usa exactamente−1 para NULL y0 para valor presente.
Otro valor falla antes de WRITE/UPDATE. Al leer NULL, el campo del dato conserva
su valor anterior y el indicador pasa a−1; una lectura no NULL copia el dato
tipado y pone0. Un registro no encontrado/EOF no modifica datos ni indicadores.
No hay conversión de NULL a cero, espacios o cadena vacía en el programa.

`NullableRequest/NullableReply` transportan bytes y una máscara explícita. Los
slots enmascarados son internos/no significativos; se validan y se excluyen de
la copia al dato RPG. El codec necesita slots sintácticamente válidos, pero sus
ceros/espacios internos no son valores de NULL ni se publican al dato. Una
máscara desconocida, un esquema incompatible o un campo no NULL inválido falla
antes de copiar cualquier campo/indicador del registro. El puerto marca como
incierta una respuesta malformada; no se repite la operación.

WRITE/UPDATE envían valores `None` reales por el L400RCD existente para los campos
enmascarados. Las demás columnas siguen la validación CHAR/DEC exacta existente,
sin truncamiento/redondeo. El adaptador de la misma Session conserva miembros,
PF/LF, overrides, autoridades y locks del caller. SQL y registros nullable pueden
compartir el mismo cuerpo y transacción; no hay otra conexión, cambio de permisos,
COMMIT/ROLLBACK automático, limpieza en Drop o replay.

El puerto anterior conserva sus tipos Request/Reply y falla explícitamente si se
le entrega un buffer nullable sin la nueva capacidad. Los buffers/snapshots
planos y `encode_record` rechazan bindings nullable porque no tienen máscara.
El contrato de bytes L400TXT1 sólo describe datos; los indicadores no pasan a
ser columnas PF/LF. La configuración y su snapshot siguen ligados al manifiesto
source/config y a la revalidación autorizada de CRTRPGPGM ya existente.

Dos fuentes propias se construyen por el productor genérico:

- `nullable_scan`: lectura LF M1 en orden descendente, primero NULL y después
  decimal presente. Conserva99.25 al leer NULL y luego copia9007199254740992.03
  exactamente, actualizando los indicadores.
- `nullable_write`: SQL parametrizado y WRITE/UPDATE PF M2. MODE0 inserta; los
  demás modos actualizan por CHAIN. Alterna NULL/no NULL/NULL y relee por el
  mismo caller. ACTUAL con indicador−1 es el dato anterior del DS, no un valor
  persistido en lugar de NULL. La decisión transaccional permanece en el caller; se prueban
  rollback de inserción y commit NULL seguido de actualización con rollback.

Fuentes/configuraciones: `source_tools/tests/record_programs/nullable_*`.
Las pruebas ejecutan cuerpos RPG generados y compilados, Session/JobDriver/Server
y el wire reales, con almacenamiento/SQL/locks/recibos **sintéticos**. Se prueban
NULL/no NULL, flags inválidos sin escritura, tipo incorrecto sin copia parcial,
máscara inválida y rechazo de indicadores/clave/schema incompatibles. CHAR
nullable tiene prueba de lectura tipada en proceso; DEC tiene lectura/escritura/
actualización nativa. No se acredita persistencia sobre motor real.

Recibos y conteo final:
`evidence/d07fb-nullable-record-buffers-20261026/qualification.json`.
Los fallos iniciales de validación del DS destino y slots canónicos del codec
se conservaron y corrigieron; no se ocultaron sustituyendo el runtime.
Se reutilizan los contratos IBM ya verificados en [D04](D04-record-cursors.md),
[D07EX](D07EX-rpg-caller-records.md) y
[D07FA](D07FA-rpg-shared-sql-cursors.md). La máscara y miembros del DS son una
representación local explícita, no formato IBM ni implementación completa de
ALWNULL/%NULLIND. No se reintentaron fuentes403.

Quedan fuera de este bloque claves nullable/parciales, otros tipos y RPG fuera
del perfil; Db2/SDK/plataforma, motor real e instalación/ISO/full/ARM64/musl/XML.
No se vuelve a ejecutar main instalado, Worker/CALL, F09, historial/journal/
recuperación, señales ni acceso Oracle. ABI2 y C ABI3 no cambian; los módulos
Rust se reconstruyen con metadata del mismo frontend/runtime. No merge,
instalación o Actions; TN5250/Code for IBM i siguen futuros y SLS/TIMI excluidos.

Calificación final:333 pruebas seleccionadas PASS, cero ignored; Clippy estricto
core/tests, frontend/source_tools, formato focalizado y compilación TUI PASS.
CLI real captura/enlaza/inspecciona los dos programas nullable distintos y
rechaza5 entradas inválidas sin sustituir outputs. No ejecución de sus main ni
calificación de formato global, motor real o instalación.
