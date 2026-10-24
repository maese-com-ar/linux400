# D04E — contratos de datos independientes del proveedor

## Requisito y criterio de cierre de esta tanda

R07/F06 exige datos y tipos coherentes con los lenguajes y el catálogo. PostgreSQL
es el soporte actual; Db2 Community no productivo sigue siendo objetivo pendiente,
según el [plan vigente](../plan/implementation_plan.md) y la
[revisión de su decisión](../plan/db2-decision-source-review-20261023.md).
Este incremento cierra una primera frontera del desacople D1: tipos, errores y
consulta de colisiones de nombres, usados por consumidores reales. No completa
D1 entero ni implementa un driver Db2.

## Desarrollo implementado

* `libl400::data` contiene Field, FieldType y Values. Conserva nombres/forma JSON,
  NULL frente a vacío, valores decimales textuales, precisión hasta63 y límites
  anteriores. La validación lógica no contiene nombres SQL ni reduce precisión
  a lo que soporte un proveedor. El adaptador debe rechazar explícitamente lo
  que no pueda representar exactamente.
* El dialecto de FieldType permanece en `postgres/data_contracts.rs`: varchar,
  numeric, bigint y los tipos temporales anteriores. No se modifica SQL/DDL,
  esquema, catálogo, transacciones, roles ni conexión. DDS importa los tipos
  comunes; los nombres públicos anteriores `postgres::{Field,FieldType,Values}`
  reexportan los mismos tipos, sin conversión de datos.
* Error/Result son comunes. BackendFailure conserva proveedor, causa nativa y
  diagnóstico de servidor opcional, sin exponer un tipo Rust de PostgreSQL.
  La conversión desde el error nativo queda en el adaptador PG. Display/detail,
  SQLSTATE y mensaje se conservan; un error sin diagnóstico no adquiere estado
  SQL inventado. El puente SQL conserva ServerReported frente a Unknown/NotSent.
* `CatalogLookup` sólo presta la consulta de ocupación del namespace de la
  sesión actual. Áreas de datos, archivos de mensajes y fuentes ya reciben
  ese puerto, sin depender de Job PostgreSQL. El servicio presta su mismo Job;
  su implementación llama a la consulta existente con su scope actual. Los
  errores se propagan antes del efecto, sin tomar un fallo por catálogo vacío.
  El puerto no autoriza lecturas, reserva nombres ni abre sesiones.
* Catálogo e integridad importan Error/Result comunes; sus operaciones completas
  todavía usan Job PG. No se presenta ese acoplamiento restante como eliminado.

La ruta Rust `postgres::Error` sigue siendo un alias del error común. **El payload
público de Error::Database cambia** de postgres::Error a BackendFailure: un
consumidor Rust que inspeccionaba directamente el tipo nativo debe usar
`diagnostic()` o la cadena estándar `source()`. Las interfaces C/CL/COBOL, CPF,
JSON de datos y wire de comandos no cambian. No se añade ninguna dependencia.

## Verificación y límites

PASS39 pruebas Rust distintas,11 nuevas: contratos de tipos/serialización,
colisiones/fallos sin fallback, cadena de causas/diagnósticos, dialecto PG, DDS,
Session/driver SQL y codecs puros de áreas decimales y mensajes. Incluye un error
de configuración del driver PG real, producido mediante parseo sin conexión.
El diagnóstico de servidor usado para23505 es una fixture explícita; no demuestra
respuesta de un motor. Clippy estricto de la biblioteca y formato PASS; check
CL/C/COBOL/TUI PASS. No se repitieron suites nativas o musl sin impacto.

No se ejecutaron servidor SQL, endpoint, daemon, worker/CALL, catálogo instalado,
historial F09, recuperación, servicios, rootfs, ISO, ARM64 ni aceptación full.
F09 y sus cinco archivos pendientes permanecen intactos y fuera de las pruebas.
Los resultados de esta tanda son desarrollo y contratos en proceso; la aceptación
PG del cambio sigue pendiente. No certifica que Db2 esté operativo.

## Desarrollo y decisiones que faltan

1. D1 restante: puertos de sesión/motor para SQL, registros, catálogo y journal;
   sacar Row/ToSql y administración concreta de esas fronteras conservando
   contexto, autoridad, identidad y transacción. No sustituirlo con otro store.
2. Adaptador Db2: elegir versión/edición de laboratorio y API/ABI de cliente con
   contrato verificable de parámetros, NULL/DEC, diagnósticos, estado transaccional,
   cursores y resultado incierto. El wire nativo actual usa PostgreSQL/job y sus
   casts/placeholders; no se renombra para aparentar compatibilidad Db2.
3. Antes de instalar/usar cliente o servidor: calificar plataforma/libc/arquitectura,
   licencia y distribución, recursos y alcance autorizado. Esta tanda no descarga,
   instala ni acepta términos. No se crea ninguna conexión o credencial.
4. Después, aceptación real de SQL/PF/LF sobre la misma sesión/datos y migración
   sintética reversible. Atomicidad, journal y recuperación no se deducen de estas
   pruebas; las operaciones F09 denegadas y equivalentes permanecen excluidas.

No se alteran SLS/TIMI excluidos ni Code for IBM i/TN5250 diferidos. La siguiente
capacidad original debe elegirse entre el desacople restante y jobs/recursos/PTF
con contrato suficiente, separando desarrollo permitido de aceptación instalada.
