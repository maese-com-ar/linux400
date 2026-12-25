# D04G — cierre finito de interfaces y orquestación compartida D1

## Listado cerrado para el contrato integrado actual

R07/F06 y el desacople D1 requieren que otro proveedor pueda reutilizar el
contrato observable, en vez de copiar un frontend PostgreSQL. Después de
[D04E](D04E-data-provider-boundary.md) y [D04F](D04F-data-engine-session-ports.md),
se fijó este listado finito y se completaron sus tres elementos:

| Interfaz que restaba | Resultado desarrollado |
| --- | --- |
| Modelo lógico de archivo y entradas compartidas | FileDefinition, FIRST_MEMBER, nombres y validación textual en data; Field/FieldType/Values/Error ya eran comunes. Row y reconstrucción desde PG permanecen sólo en el adaptador. |
| Operaciones que requiere el frontend actual | Operations con23 hooks obligatorios, sin defaults de éxito ni métodos omitidos. PostgreSQL implementa todos por delegación a Job existente. |
| Orquestación CL/DDS independiente del proveedor | data::commands reutiliza resolución/validación, DDS/fuentes, mensajes y resultados, y despacha mediante Operations. postgres::commands conserva su API como shim. |

Este listado queda cerrado para los23 comandos integrados existentes. No se
abre otra serie de refactors como requisito previo al driver: el siguiente
trabajo de proveedor debe implementar estos contratos y calificarlos contra
el motor real. Esto no cierra R07/F06 ni la migración o aceptación de datos.

## Inventario exhaustivo del puerto Operations

Los nombres corresponden a métodos reales del trait y a su implementación PG:

| Circuito | Métodos requeridos |
| --- | --- |
| SQL literal | sql |
| Transacción explícita | begin, commit, rollback |
| Metadata lógica | lookup |
| Autoridad existente | display_authorities, check_user_authority, change_authority |
| PF/LF y fuente DDS | create_pf, create_pf_source, create_lf, create_lf_source |
| Consulta/journal y descripción | journal_receivers, journal_entries, describe_file, database_relations, field_information |
| Miembros y registros | add_member, clear_member, read_records, write_record |
| Estado de cursores y overrides del job | execute_record, execute_overrides |

CatalogLookup, Engine y JobSession de D04E/F completan la frontera de catálogo,
apertura por UID/job, SQL nativo parametrizado y contexto/lifetime de sesión.
Operations consume tipos comunes, mapas del contrato de comandos y resultados
CommandOutput/ResultTable, sin Row, ToSql ni conexiones administrativas.

El proveedor conserva la ejecución/validación física de cursores y overrides
según sus contratos existentes, sus transacciones/bloqueos y almacenamiento
concreto de journal. Los dos hooks de cursor/override conservan el payload CL
actual; no se inventa aquí otro ABI de registros. Un driver Db2 debe implementar
esas operaciones y el mismo contrato observable; no puede omitirlas ni declarar
éxito con un mock. Los tokens físicos PG de posición/versión quedan en PG.

## Preservación y límites del desarrollo

El controlador común conserva el orden anterior de validación y operaciones,
incluida la consulta del archivo antes de ciertas validaciones de WRTPFM.
Los rechazos de parámetros, campos duplicados después de normalizar nombre,
VALUES con KEY/DATA, RRN inválido, miembro y modos LOCK siguen siendo explícitos.
Las entradas admitidas conservan NULL, vacío, texto decimal exacto y RRN i64.
No se interpola SQL ni se reinterpreta su contenido en el frontend CL.

FileDefinition conserva sus campos y nombres públicos anteriores mediante alias
`postgres::FileDefinition`. Sus campos siguen privados fuera del crate; la
visibilidad interna permite al nuevo adaptador construir metadata lógica. Un
snapshot no es una autorización: el backend mantiene sus verificaciones de
identidad, sesión y autoridad por operación. No cambia ningún grant/política.

La validación temporal compartida es la misma comprobación **léxica** anterior.
Por ejemplo, un texto de fecha bien formado aún debe pasar la validez de
calendario y las restricciones del motor. No se lo presenta como validador de
calendario completo. Proyecciones y constraints SQL temporales quedan en PG.

La comparación automática contra HEAD anterior confirma el frontend idéntico
tras sólo sustituir tipos/imports y llamadas por hooks; confirma asimismo los
helpers/modelos copiados y las operaciones SQL PG intactas.16 módulos de servicio
y backend permanecen byte a byte, incluidos conexión, registros, overrides,
journal/receivers, backup y el adaptador de sesión. El código de autoridad
operacional tampoco cambia; sólo se extrae el literal AUT conservando su mapeo; no ejecuta cambios de seguridad.

## Pruebas y aceptación pendiente

PASS52 pruebas Rust distintas,13 nuevas: frontend común de transacciones,
propagación de fallos sin rollback/replay automático, texto/NULL/decimales/RRN,
rechazos antes del hook de escritura, lectura/locks/miembros, SQL/cursor/override
opacos, schema/nombres y comprobación textual. Regresiones de los puertos,
DDS, errores/formatos, SQL parametrizado, selectores y modelo de overrides.
Clippy estricto, formato y checkCL/C/COBOL/TUI PASS. Las fixtures se identifican
como contratos; las operaciones no implementadas devuelven error explícito.
No son una implementación ni aceptación de un motor SQL.

Sin ejecutar: PostgreSQL/Db2 real, daemon/sesión/worker/CALL/catálogo instalados,
F09 o equivalentes, servicios, instalación, software/toolchains externos nuevos, ISO,
ARM64/full. El gate de historial y los cinco archivos F09 quedan intactos.
No se afirma paridad real PG por estas unidades o por pruebas históricas.

## Trabajo posterior concreto del proveedor Db2

* Implementar cliente/conexión, errores/diagnósticos y todos los métodos de
  Engine, JobSession y Operations con datos/transacciones reales. Seleccionar
  versión/cliente/API/ABI y plataforma verificados, sin instalación implícita.
* Adaptar SQL/dialecto, binding tipado y el transporte nativo hoy identificado
  PostgreSQL/job. No cambiar el nombre de ese backend para aparentar soporte.
* Implementar catálogo/PF/LF, miembros, identidad y autoridad, posiciones,
  locks/versiones, journal/receivers e integridad según el inventario anterior;
  preservar exactitud y rechazar lo que el motor no pueda representar.
* Aceptar aislamiento y efectos reales, SQL/registros sobre los mismos datos y
  migración sintética reversible, con licencia/recursos/accesos resueltos antes
  de instalación o conexiones. La operación F09 denegada y equivalentes siguen
  excluidos; estas interfaces no autorizan ejecutarlos.

Db2 Community no productivo sigue siendo objetivo pendiente, no opcional por
conveniencia. SLS/TIMI excluidos y Code for IBM i/TN5250 futuros diferidos.
