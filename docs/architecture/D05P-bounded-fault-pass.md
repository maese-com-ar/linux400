# D05P — Pasada acotada de fallos F05

Partida a1f430d; sólo cuatro escenarios nuevos, elegidos por riesgo de efecto
repetido o estado incorrecto. No se reiteran como casos nuevos las pruebas de
spool de output preexistente, ACK perdido, revocación post-claim, panic de
worker o state.json fallido ya cubiertas en D05C/N/O.

| Ventana | Inyección y comprobación |
| --- | --- |
| Antes del thread | Factory devuelve EAGAIN sin ejecutar la tarea: Failed/LaunchError durable, ningún proceso/binding/efecto, otro job Queued y reapertura sin reintento. |
| Binding antes de CALL | Escritura inicial de sessions.json obstaculizada por directorio: cero efectos, store bloqueado y reapertura Interrupted sin inventar asociación ni ejecutar pendiente. |
| Efecto terminado, log perdido | Programa sintético agrega una línea; ruta del job log es un directorio: efecto exactamente una vez, Interrupted y error de join, reapertura sin replay. |
| Reserva/publicación concurrente | Ocho ticks coordinados y cupo uno, worker retenido antes de ejecutar: un Starting/handle y siete Queued; liberar ejecuta una sola línea/Completed. |

La fixture de efecto es un *PGM de prueba en catálogo temporal que ejecuta un
append sobre un archivo de ese mismo directorio sintético. No imprime/exporta,
no toca datos reales ni representa acceso shell del producto/SSH.

Correcciones: Builder::spawn retorna error tratable en vez de panic al crear el
thread. Reserva/registro se serializan con otros ticks/joins; fallo confirmado
sin ejecución queda LaunchError, y log/persistencia inciertos interrumpen y
bloquean. Pérdida del log después del efecto activa la barrera de D05O aun si
la clasificación Interrupted pudo persistirse. No requeue/replay, ACK automático,
cambio de autoridad/permisos ni política nueva de retención.

## Evidencia cloud

765 tests Rust/32 suites, cero fallos/ignorados; formato y Clippy estricto de
seis crates pasan. 125 checks nativos PASS de mensajes autenticados, UI,
sesiones batch/esperas y revocación con fixtures offline. Build agrupado;
no repetición del conjunto de 1125 checks ni del SSH sin cambio de contrato.
Logs iniciales de Clippy y fixture de binding fallida conservados; fixture
corregida conforme creación lazy de sessions.json, sin suppressions.
Evidencia: output/validation/cloud-f05-bounded-faults-20261010.

## Lista finita al cerrar esta pasada

Posible en cloud, dentro del alcance maestro ya existente:

1. Consolidar trazabilidad R05/R06/R11 y recorridos A05/A06 de los contratos
   implementados, correlacionando job, sesión, log, mensajes y spool en fixtures
   sintéticas. Señalar funcionalidades faltantes, no rellenar un gate con counts.
2. Completar funcionalidades F05 pendientes documentadas de job logs y mensajes
   de escape/recepción, con contratos/pruebas y vistas correspondientes. No
   sustituirlas por estas cuatro inyecciones ni abrir pruebas sin caso definido.
3. Implementar/verificar contratos de drivers de salida mediante mocks o destinos
   sintéticos y las operaciones R11 restantes. Prueba de destino real queda
   separada; retención automática/olvido aún sin decisión y sin TTL inventado.

Aceptación externa G05:

1. Gates previos G00–G04 vigentes y revisión QA/operacional de A05/A06 y R11;
   aplicación/reportes PRTF y A07 completos dependen también de F07.
2. Plataforma instalada y perfil full: aislamiento/políticas eBPF/ZFS y recursos
   efectivos, con capacidades autorizadas; dev fixtures no los certifican.
3. Power-loss/durabilidad del almacenamiento real, efectos/descendientes o
   procesos desconocidos y procedimientos de reconciliación/recuperación.
4. Destinos reales autorizados, impresión/exportación de extremo a extremo y
   decisión operacional de retención. ISO fiel/boot instalado sigue bloqueado
   por CDN oficial CONNECT403; no búsqueda de bypass ni Actions/push.

Esta pasada termina con evidencia y checkpoint: no amplía escenarios para
mantener actividad ni convierte aceptación externa en más tests sintéticos.
