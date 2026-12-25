# D05L — Retirada administrativa explícita de historial

Complementa el criterio de Andrés el 2026-10-10T15:14:16.343068+00:00: confirmar
conserva historial; eliminación administrativa distinta, sin plazo inventado ni
purga automática. Implementación/tests sólo sobre fixtures sintéticas. No se
ejecuta retirada contra datos reales ni se acepta retención operacional/G05.

L400DLTMSG MSGQ(...) MSGKEY(...) KEY(...) requiere autoridad actual *ALL sobre
cola y *USE de biblioteca. UI 4 Delete history revisa una acción distinta de
UI 7 Confirm receipt; tiene confirmación explícita y no se ejecuta al leer/ACK.
Sólo mensajes atendidos; inquiries deben tener respuesta previa. Una espera
viva de entrega bloquea retirada, también en sesiones interactivas sin job
durable del scheduler. Registro vivo protegido bajo el mismo mutex del store;
liberar guard no interpreta una respuesta ni consume mensaje.

Retirada reemplaza payload por tombstone en la misma escritura atómica. El
registro conserva número/queue ID, sender/clave, tipo, huella SHA256 canónica
de texto/source/argumentos, auditoría de reply sin su texto, confirmación y
actor/clave de retirada. No conserva texto/argumentos/respuesta en claro.
No equivale a borrado seguro de bloques, copias, logs de aplicación o backups.

Reintentos de envío reautorizan catálogo/cola y comparan origen/argumentos,
perfil/tipo/texto contra huella antes de devolver NUMBER/STATE=REMOVED. Nunca
admiten otra vez el mensaje ni adoptan job. Retry exacto de reply devuelve su
decisión previa sin fabricar reply nueva; ACK conserva ATTENDED original.
La espera propia no inventa ANSWERED si payload retirado: comunica que historial/
respuesta ya no están disponibles. Retirada repetida requiere UID/perfil/clave
originales y autoridad administrativa vigente; conflicto o queue ID nuevo falla.

No expiración ni olvido automático de claves. Números nunca se reutilizan.
Máximo 4096 tombstones independiente de 4096 payloads vivos y 64/cola; presupuesto
JSON global 16 MiB permanece. Tombstones no ocupan slots vivos de cola. Al llenar
su límite o bytes se rechaza retirada sin perder historial/dedup ni modificar
snapshot. Esto libera capacidad viva, pero no promete operación ilimitada ni
retención completa; una futura política de olvido exige contrato explícito.

Snapshot 6 migra1..5 válidos conservando payload/ACK; esquemas anteriores con
campo retired incluso vacío/null fallan. Validación cruza IDs y claves entre
payloads/tombstones, huellas y actores, límites y secuencia global. Persistencia
incierta bloquea store; recovery/retry conserva actor/clave/auditoría iniciales.
No default que convierta retirada en envío nuevo ni reparaciones de permisos.

Plan de pruebas: lifecycle INFO/DIAG/INQ, rechazo pendiente/no atendido/vivo,
dedup de MSGF con vectores diferentes que renderizan igual, claves/actor/cola
obsoletos, migración/corrupción, límite de tombstones y fallo incierto; transporte
con UIDs reales, revocación *ALL y UI cancel/revisión en 80/132; reinicio conserva
retirada y libera sólo el slot previsto. Metadata/comando CL se actualizan
juntos; LLVM mantiene rechazo explícito de forma no soportada.

Límite del checkpoint inicial: L400DSPWAIT exigía el mensaje vivo para
reconstruir la observación y fallaba tras retirada. D05M añade observación
HISTORY_REMOVED, inactiva y reautorizada, sin borrar/reactivar intentos ni
contenido. No se certifica recuperación operacional completa mediante estos
subconjuntos.

Verificación cerrada: 751 tests Rust/32 suites, 15 nuevos, cero fallos/ignorados;
formato y Clippy estricto pasan. 268 checks nativos y 23 OpenSSH→TUI pasan.
Evidencia: output/validation/cloud-administrative-message-removal-20261010.
Compilación/sonda iniciales fallidas se conservan; no suppressions. Remoto
sin cambios, producción intacta, retención operacional/G05/full abiertos.
