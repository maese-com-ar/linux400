# D05O — Fallos de workers y barrera de recuperación

Complementa D05/D05N. No cambia autoridad ni define retención automática.
El supervisor batch conserva un latch de fallo durante su vida: panic al unir
un worker o error al registrar finalización impiden todo tick posterior. Se
comprueba antes del trabajo de scheduling y bajo el mutex del scheduler antes
de claim. Un fallo de persistencia publica el latch antes de liberar ese mutex.
No desaparece porque el handle fallido ya se haya retirado.

El join final une todos los workers y devuelve Result. Una admisión todavía en
Starting/Running/RunningHeld/Ending después de unir se persiste Interrupted;
conserva número, proceso conocido y contexto. No interpreta ausencia de proceso
como éxito, no señaliza PID histórico ni relanza. Un error de persistencia deja
store bloqueado. Reopen conserva recuperación conservadora; RCVJOB mantiene
*ALL vigente, CONFIRM explícito y rechazo de identidad conocida aún presente.

Workers de conexiones terminados también se unen, sin descartarlos con retain.
Panic provoca cierre conservador del runtime; el contador de cupo se libera por
Drop incluso al hacer unwind. Errores ordinarios de transporte/conexión siguen
su contrato existente y no se reinterpretan como éxito de una operación.
Shutdown cierra canales, une conexiones, batch y spool, y propaga errores;
limpia los demás ámbitos aunque falle uno. No devuelve cierre exitoso si un
panic o finalización incierta se ocultaban en un join.

Fault injection: repetir tick tras consumir panic; admisión sin resultado y
reopen conservando pendientes; reemplazo temporal del archivo de estado por un
directorio mientras un proceso sintético está activo, cancelación de ese Child
propio y recuperación de snapshot original; conexión que hace panic mientras
otra permanece viva. Se comprueban identidades, barreras, cupos y ausencia de
reenvío. No manipulación de procesos ajenos ni pruebas contra producción.

Esto amplía consistencia del runtime cloud; no acredita power-loss, eBPF/ZFS,
cgroups/full, impresoras/exportación real ni G05. Logs, efectos externos y
procesos desconocidos todavía requieren revisión operacional antes de RCVJOB;
no se sustituye esa revisión por reconocimiento automático.

## Lo que falta para G05

| Ámbito | Trabajo posible en cloud aislado | Evidencia/aceptación externa pendiente |
| --- | --- | --- |
| Workers/recuperación | Más fallos en fronteras de lanzamiento, binding, logs y efectos; carga concurrente de varias colas/subsistemas; revisión de casos RCVJOB y procesos desconocidos. | Revisión operacional de efectos/descendientes desconocidos; aceptación integral A05–A07. |
| Persistencia | Fault injection de escrituras, reinicios, integridad y correlación de job/log/spool/mensajes. | Power-loss y garantías del almacenamiento instalado, ZFS/eBPF/perfil full; fixtures dev no las certifican. |
| Recursos/seguridad | Contratos, tests de límites, identidad/autoridad actual y decoders; código de integración y mocks. | Políticas efectivas y privilegios especiales en plataforma full autorizada, QA de aislamiento/recursos reales. |
| Salida | Driver/contratos con destinos sintéticos, exactitud de proof y gestión manual de incertidumbre. | Destinos reales autorizados e idempotencia/impresión/exportación de extremo a extremo; PRTF y A07 completos. |
| Retención | Límites actuales, auditoría y retirada manual explícita; otras correcciones independientes. | Política operacional de retención/olvido aún sin decidir. No se inventa TTL ni se condiciona este trabajo a esa decisión. |
| Distribución | Código y fixtures, herramientas ISO existentes. | ISO fiel y boot instalado; CDN oficial CONNECT403 sigue bloqueado, sin buscar bypass. Gates anteriores y QA/usuarios siguen abiertos. |

Ninguno de estos requisitos se marca aceptado por el volumen de tests. El
alcance maestro R05/R06/R11 y F00–F13 permanece íntegro.

Verificación: 761 Rust/32 suites, cero fallos/ignorados, formato y Clippy estricto;
1125 checks nativos y 23 OpenSSH→TUI pasan. Evidencia
output/validation/cloud-batch-worker-failure-20261010. WIP local, producción
intacta; ni volumen de pruebas ni recuperación sintética aceptan G05/full.
