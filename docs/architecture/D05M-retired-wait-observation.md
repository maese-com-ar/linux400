# D05M — Observación de esperas cuyo contenido fue retirado

Complementa D05L sin modificar el criterio de Andrés: ACK conserva historial y
la retirada administrativa es explícita y distinta. L400DSPWAIT JOB(number)
puede consultar una referencia durable cuyo payload fue retirado. No entrega
texto/respuesta ni reanuda/reenvía el programa.

La consulta conserva primero la autorización de job, vínculo de sesión, contexto
actual de biblioteca y MSGQ. Sobre la decisión retirada comprueba número,
queue ID, UID/perfil del remitente y tipo inquiry con reply previa. Una referencia
viva Waiting combinada con retirada falla; no se inventa una espera activa.
La sesión histórica identifica el trabajo original y no concede capacidad.

STATE=HISTORY_REMOVED y ACTIVE=NO comunican que el contenido ya no está
disponible. El intento durable conserva su estado original (por ejemplo Timeout
antes de que llegara una respuesta o Answered), actor y vínculo. Consulta,
reapertura y revocación no modifican waits.json ni adoptan otra sesión. El cliente
estricto exige vínculo, cola y número y rechaza ACTIVE=YES en este estado.

WRKJOB, pestaña Wait, muestra el estado y que no existe contenido de respuesta;
F5 reautoriza, una denegación limpia datos anteriores. No consume ni responde,
no ofrece retry automático y conserva la asociación verificada del job. No
cambio de esquema durable ni nuevos permisos predeterminados.

Pruebas: espera efectiva con timeout, reply posterior, ACK/retirada y reapertura;
la auditoría sigue Timeout y no se convierte en entrega. Decoder rechaza estado
activo o identidad incompleta. UI 80/132 no envía acciones. Transporte nativo
con job real completado prueba retirada, observación sin payload, revocación,
queue ID reemplazado y reinicio sin readmisión/adopción. Evidencia se registra
en resume al cerrar; este contrato no acepta G05 ni recuperación completa/full.

Verificación cerrada: 754 tests Rust/32 suites, tres nuevos, cero fallos/ignorados;
formato y Clippy estricto pasan. 317 checks nativos y 23 OpenSSH→TUI pasan.
Evidencia output/validation/cloud-retired-wait-observation-20261010. Ningún
gate/producción/full aceptado; remoto sin cambios. Compilación inicial de
fixture corregida sin ampliar API ni ignorar pruebas.
