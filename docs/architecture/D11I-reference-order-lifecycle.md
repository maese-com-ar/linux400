# D11I — Cancelación/cierre y consolidación, Andrex22/10/2026

Continúa D11H firmado67c6ba826c8ac382171809574c423279d26aab3c y conserva D11G
9c74aa4 y D11F publicado6673044. Implementado, NO calificado. Este bloque cierra
el desarrollo acotado del ciclo OPEN→CANCELED/CLOSED; no cierra A04/F11, el batch
multilenguaje original ni recuperación coordinada. LCC conserva franja pesada.

## Entrega y reglas

finish.c/finish.clp añaden ENDPUT/ENDRUN. ORDEND por OID único conserva acción,
base/revisión final y snapshot de cliente/neto/número de líneas. Instalador optativo
l400-order-entry-demo pasa a siete fuentes3C/4CL y ocho PF;16 objetos. No modifica
put.c/clp ni master.c/clp/receive.clp ya firmados; core/ABI/manifests/locks intactos.
No migra/adopta una ORDAPP existente: nuevo kit exige nueva biblioteca.

CANCEL exige OPEN de la revisión solicitada, bloquea cabecera/detalle y registra
ORDEND, devuelve stock por SKU ordenado con predicados anti-overflow, añade
movimientos de devolución y fija CANCELED/REV+1 en la misma unidad propia. Conserva
las líneas y su NET históricos, que ya no representan reserva/venta vigente.
CLOSE fija CLOSED/REV+1 con su registro sin volver a descontar stock ni agregar
movimientos: alta/ediciones ya hicieron la salida. Ninguno repricia o depende de
maestros activos para liberar/finalizar un pedido previamente aceptado.

Repetir acción/OID/base OPEN original sólo admite éxito si estado/revisión,
registro CID/NET/contadores y detalle siguen coherentes; CANCEL comprueba además
sus movimientos de devolución retenidos, sin exigir que el balance histórico sea
el stock actual. No escribe y termina su unidad de lectura antes de REPLAY(YES).
Estado opuesto, nueva base, registro faltante/cambiado, historia futura o detalle
inconsistente fallan. No hay reapertura ni edición terminal: put.c ya exige OPEN.
No se ofrece protección criptográfica contra SQL/nativo externo autorizado.

Error antes de COMMIT revierte sólo unidad propia, preservando CPF/diagnóstico.
Unidad exterior se rechaza sin terminarla. COMMIT incierto no provoca rollback,
reconexión o retry; inspección y repetición explícita exacta pueden reconocer la
decisión retenida. No atribuir exactamente-una-vez real a esta rama simulada.

## Verificado realmente

25 métodos nuevos C/RPC PASS inicial0,093s; regresión consolidada72 métodos
(26entrada+21maestros+25terminales) PASS0,450s. Se compilan sólo tres DSOs pequeñas
con dobles de ABI; sin runtime/CL/SQL real. Incluye cancel/close/replay, revisión/
acción, comprobación de registro/historia, stock/devuelta, preservación de CPF,
COMMIT incierto y unidad exterior. C17 Wall/Wextra/Werror, formato Rust, AST Python
PASS. Dos guards CLI reales rechazan flag sin --call y evidencia preexistente
sin iniciar fixture ni borrar el archivo. No build/typecheck, Rust tests/Clippy,
nativos de aplicación, PG, concurrentes, reinicios o RC nuevos ejecutados.

## Circuito único preparado

Probe test_order_entry_database.py requiere order-entry-lifecycle-v3 y namespace
recién instalado: maestros/revisiones, stock/recepciones, alta/edición/reprecio,
unidad exterior, cancel con maestros inactivos, cierre sin doble descuento,
repeticiones sin cambios, acción/revisión opuestas y no edición terminal.
Overflow del segundo SKU durante cancelación compara snapshot completo anterior,
luego reparación explícita de stock sintético permite un único resultado. Snapshot
incluye ocho PF y16IDs; tres reaperturas requieren peer nuevo/mismo UID/GID sin
replay, comparadas con baseline final. NO se ejecutó este probe.

Nuevo --order-entry optativo en test_runtime_database.py conecta instalación
C/CL y probe al mismo laboratorio PG existente y a sus tres puntos de reapertura;
no crea otro backend/harness de servicios. Sin flag, el recorrido anterior sigue
igual. Con flag exige --call y --evidence nueva; cada fase JSON/log usa creación
exclusiva y un error aborta sin retry. No cambia servicios del host ni ejecuta el
fixture en este tramo. Se modificó el wrapper, no se hereda su calificación D11F.

Secuencia futura, cuando se libere explícitamente la franja:
1. Verificar recursos/toolchains y construir userspace/kit con jobs1, sin build
   genérico que arrastre eBPF; congelar candidato con binarios del nuevo Rust.
2. Gates rápidos obligatorios l400/clc/TUI, Clippy, formato/stubs y contratos.
3. --call --order-entry --evidence NUEVO contra fixture aislado; preservar fallos.
4. Preparar/ejecutar concurrencia: edit vs cancel/close, acciones terminales iguales
   y opuestas, pedidos/recepciones por stock compartido, revisiones/RID. Exigir
   overlap/locks observados y efecto único; esos casos aún no están implementados
   en este probe. No sustituirlos por llamadas secuenciales o aumentar límites.
5. Cortes internos COMMIT y regresiones D11F/RC según cambios reales, antes de push.

Bloque de negocio acotado implementado; faltan integración/pruebas y posibles
correcciones. Búsqueda LF, RPG/DSPF/subfiles, COBOL/PRTF y recuperación coordinada
siguen siendo desarrollo pendiente, pausado por instrucción hasta este checkpoint.
No aceptación ISO/IPL/ARM64/full/BPF/ZFS/cgroups/multiUID/Oracle/LLVM opcional.
Sin push/merge/tag/CI nuevo, servicios/seguridad/permisos/credenciales/montajes,
ni reintentos de descripción PR denegada/Actions404. Respaldos D11F/G/H intactos.
