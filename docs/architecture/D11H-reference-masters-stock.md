# D11H — Clientes, artículos y recepción, Andrex22/10/2026

Continúa D11G firmado9c74aa4173fee9631343eb1b26970863ff8884c5 y preserva D11F
publicado6673044. Desarrollo original §8/A04; implementado, NO calificado.
No se reclama A04/F11 ni aceptación de infraestructura por estos contratos.

## Bloque coherente

examples/order_entry/master.c implementa C/A mantenimiento de maestros con
revisión y R recepción. master.clp expone MASTRUN, receive.clp RECEIVE. Instalador
l400-order-entry-demo importa cinco fuentes y compila ambos C y tres CL sobre
runtime/PF/SQL existentes; siete PF. Añade REV a CUSTOMER/ARTICLES y STKMOVE con
RID único. Es instalación nueva, no migración/overwrite/adopción de ORDAPP instalado.
El cambio de esquema no se aplicó a ningún runtime en este tramo.

Alta y edición verifican identidad/revisión bajo bloqueo; las ediciones avanzan
REV y los maestros se desactivan/reactivan sin borrar referencias. Precio artículo
DEC8:2 exacto, cliente precio0.00, nombre ASCII imprimible1–64 con quoting de SQL.
Nueva A crea stock0 en la misma unidad; ninguna edición cambia cantidad ni
precios guardados en pedidos. Pedido explícitamente editado toma precios actuales.

La recepción exige artículo activo, RID/SKU y entero positivo. Primero admite
RID único, luego incrementa stock con predicados de rango y registra balance en
la misma unidad. Repetir RID no reaplica ni se considera éxito. Un conflicto único
real debe revertir; sólo se probó la rama de error con RPC simulado. BALANCE de
recepción es histórico; movimientos de pedidos posteriores no lo reescriben.
Semillas100 siguen identificadas como datos sintéticos iniciales, no trazabilidad
completa de existencias. Sin ajustes negativos/proveedores/contabilidad nuevos.

Mantiene unidad propia, rechazo de transacción exterior sin terminarla, CPF y
diagnóstico antes de rollback, COMMIT incierto sin rollback/retry. Master y stock
se bloquean en el mismo orden artículo→stock utilizado por pedidos; esto no es
una prueba real de concurrencia/deadlocks. No FKs/triggers/seguridad ni protección
frente a SQL/nativo autorizado externo. No nuevos comandos ni cambios al core/ABI,
versiones/manifests/locks. D11G put.c/clp y D11F permanecen intactos.

## Evidencia ejecutada y preparada

21 métodos pequeños C17/RPC PASS (0,124s primer pase), compilación DSO mínima:
quoting, altas/ediciones/stock0, precio, revisión, recepción/registro, duplicado,
rango, errores tras escrituras, CPF tras rollback incierto, COMMIT incierto sin
retry, unidad exterior y ausencia de fallback. No es motor SQL ni durabilidad.
26 métodos del pedido se conservan como regresión ligera, sin recontar subcasos.
Formato Rust, AST Python, C17 Wall/Wextra/Werror y diff son controles ligeros;
no sustituyen typecheck, Clippy, Rust tests ni instalación real del kit.

Probe test_order_entry_database.py preparado cambia contrato a
order-entry-masters-v2; no adopta reportes v1. Incluye alta C3/BOLT, recepción10,
duplicado/overflow, pedidos/reprecio, desactivación/reactivación y revisiones
obsoletas; compara maestros con REV, STKMOVE y negocio/IDs de13 objetos. Reapertura
sigue sólo lectura y requiere peer PID nuevo/misma identidad. NO ejecutado contra
PG ni CL; no inicia/configura servicios. D11F conserva su evidencia separada.

## Lo que falta de desarrollo y lo que falta probar

Desarrollo: cancelación y ciclo de cierre del nuevo pedido con liberación/consumo
coherente, búsqueda LF/DSPF/subfiles y flujo RPG/SQL, batch COBOL/reporte PRTF del
nuevo modelo, administración/diagnósticos de instalación parcial y recovery
coordinado catálogo/DB/jobs/spool/journal. D11F no puede consumir de nuevo este
stock. La aplicación general y F05–F13 no están terminadas; estos son pendientes
de código, no sólo disponibilidad de hardware. No introducir alcance diferido v2.

Pruebas pendientes del código ya escrito: build targeted jobs1; gates rápidos
l400/clc/TUI/Clippy/formato/stubs; instalación nueva C/CL/PG y probe secuencial;
maestros editados simultáneamente, pedidos/recepciones concurrentes con stock
compartido/RID/revisión y rollback real; orderly/runtime-kill/PG-kill con snapshots;
cortes internos de COMMIT, regresiones afectadas/RC. Dos roles/DSPF, instalación/
ISO/IPL, ARM64/full/BPF/ZFS/cgroups/multiUID/Oracle tienen aceptación separada.

LCC conserva franja pesada: no build/check/suite pesada ni PostgreSQL real en
este bloque. No cambios servicios/seguridad/credenciales/permisos/montajes ni datos
reales. Commit local recuperable permitido, push retenido por gates pendientes;
no merge/tag/CI nuevo, descripción PR denegada ni Actions404 reintentados.
