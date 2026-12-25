# D11G — Alta/edición de pedidos, Andrex22/10/2026

Incremento de desarrollo sobre D11F `6673044bea45410d68eb02d0b83f30625018113c`.
Requisito original: implementation_plan §8/A04, clientes/artículos/pedidos/stock/
movimientos y consistencia transaccional cabecera-detalle-stock. Implementado,
**sin calificación integrada todavía**. No es cierre F11 ni aceptación A04.

## Entrega

- examples/order_entry/put.c: operación C con OID/CID/revisión/1–8 líneas.
- examples/order_entry/put.clp: driver ORDRUN que transmite parámetros CHAR.
- libl400/src/bin/l400-order-entry-demo.rs: instalador optativo en nueva ORDAPP,
  fuentes C/CL catalogadas, seis PF tipados/únicos, semillas sintéticas explícitas,
  compilación C/CL por el runtime y driver publicado al final.
- scripts/test/test_order_entry_contract.py:26 métodos ligeros C/RPC con oráculo
  decimal Python y compilación DSO mínima; no almacén simulado de aceptación.
- scripts/test/test_order_entry_database.py: probe PG preparado, alta/edición/
  precio/stock/movimientos, error tras escritura, revisión, unidad exterior,
  SQL/PF compartidos y reapertura sólo lectura con peer distinto; NO ejecutado.
- examples/order_entry/README.md: uso, límites y operación tras resultado incierto.

ORDAPP inicia la aplicación general dentro del mismo catálogo/runtime/PF/SQL.
ORDDEMO mantiene el cierre D11F calificado: no se comparte inventario ni se descuenta
otra vez. El nuevo bloque no cambia core/ABI/manifests/locks ni introduce backend,
autoridad, comandos, framework o servicio. No requiere PostgreSQL real para editar
fuentes; su calificación sí lo requiere. El namespace no se adopta ni sobrescribe:
CRTLIB exige nuevo y los parciales del instalador se conservan para inspección.

## Contrato de consistencia

REV0 crea; revisión positiva exige cabecera OPEN de esa revisión. La cabecera se
bloquea al editar; una creación se serializa por su clave única antes de efectos de
stock. Se valida detalle anterior acotado y su NET. Historial retenido impide
reutilizar OID sin cabecera; no se promete auditoría completa de toda su historia.
Customer/artículos activos y precios actuales se leen FOR SHARE. Cada edición
repricia todas sus líneas explícitamente; precio DEC8:2, importes/neto DEC18:2 en
centavos enteros sin float. Rango/overflow se rechazan antes de escrituras.

La unión de SKU retirados/actuales se procesa en orden ASCII; stock suma la
cantidad anterior menos la nueva bajo predicados de rango0..INT_MAX. Se devuelven
retiradas y consumen aumentos, se conservan movimientos no nulos por OID/REV/SKU,
se reemplaza detalle y se actualiza cabecera con revisión comprobada. Todo dentro
de la misma unidad propia. Ningún error previo a COMMIT confirma efectos;
ROLLBACK sólo se intenta sobre unidad propia y conserva CPF/diagnóstico anterior.
Una unidad exterior se rechaza sin terminarla. COMMIT incierto no se reenvía ni se
revierte: hay que inspeccionar estado. Un fallo de stdout después de COMMIT no
prueba ausencia del efecto. Es necesario validar este contrato en PostgreSQL real.

Las reglas son de aplicación; SQL/nativo autorizado externo puede alterarlas.
No se añadieron FKs/triggers ni protección contra ese administrador. Tampoco hay
ciclo completo de clientes/artículos/cancelación/cierre/facturación, impuestos,
monedas, RPG/DSPF/subfiles/PRTF o enlace al batch COBOL general. Una cabecera OPEN
no constituye reserva/cancelación/despacho completos. A04 requiere dos usuarios
independientes y pantallas: el nuevo CALL es sólo su primer incremento funcional.

## Verificación y continuación

PASS26 métodos C con RPC simulado. Incluyen alta, edición/reprecio/retiradas,
padding CL, conflictos, maestros inválidos, stock/rango, error después de cada
escritura, CPF tras rollback fallido, COMMIT incierto sin retry, unidad exterior,
consistencia de detalle/neto, overflow y exactitud más allá de binary64.
No son pruebas de atomicidad/durabilidad/concurrencia del backend. C17 Wall/Wextra/
Werror, AST Python y formato Rust se revisan sin builds pesados. Rustfmt analiza
sintaxis, no tipos: instalador nuevo aún no compilado ni ejecutado.

Orden cuando se libere franja:1 build targeted jobs1 y controles rápidos exigidos
(Rust l400/clc/TUI, formato/Clippy/stubs y contratos afectados);2 nuevo runtime/PG
aislado, instalar desde fuentes y ejecutar probe secuencial con C/CL reales;
3 dos sesiones con misma revisión/creación y órdenes distintas/stock compartido,
observar backends/locks/resultados y efecto único sin ampliar límites;
4 reabrir tras orderly/runtime-kill/PG-kill y comparar maestros/negocio/IDs;
5 cortes antes/durante COMMIT y regresión del cierre D11F/RC según cambios reales.
Ninguno de2–5 se ejecutó en este tramo. No detener procesos ajenos ni modificar
servicios/seguridad/datos operativos. LCC conserva franja pesada.

La matriz F05–F13 fue reconciliada: D11F nativo/PG/RC ya no figura como pendiente;
D11G permanece implementado sin calificar. F06/F09 requieren código de checkpoint/
journal/replay coordinado además de aceptación; F07/F08/F12/F13 aún tienen
lenguajes/interfaz/registry/retención/operación pendientes. No son sólo hardware.
Sin ISO instalada/ARM64/full/cgroups/multiUID global/Oracle/LLVM opcional probados.
Sin push de este incremento antes de controles obligatorios, merge/tag/CI nuevo;
no reintentar descripción PR denegada ni Actions404. D11F y sus bundles se preservan.
