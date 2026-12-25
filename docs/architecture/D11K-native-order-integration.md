# D11K — Integración nativa parcial, checkpoint22/10/2026

Base5c339e63264baef9e122a1f3acfda77e3acc1cf9 preservada, negocio exacto D11I
d143528973012e5032fa7efadff608aa9574fe3c. Los C/CL, instalador Rust, core,
manifests y locks no cambian. Este checkpoint NO califica aún toda la matriz:
las tres reaperturas de G/H/I/J y la matriz completa V2 siguen pendientes.
Sin push/merge/tag/CI nuevo ni cambios de seguridad/servicios del host.

## Controles realmente ejecutados

| Control | Resultado |
| --- | --- |
| Userspace offline/locked, workspace excluyendo eBPF, lib/bins/examples, jobs1 | PASS9,045s; instalador nuevo compilado/tipado. |
| Gate rápido Rust l400/clc/TUI, un hilo | PASS1276,103,478s. |
| Clippy l400/TUI all-targets | PASS10,682s. |
| Auditoría oficial de dependencias/Rust | PASS8,271s; LLVM opcional conserva excepción, no se actualiza ni califica. |
| Offline Python/C inicial/final | PASS321 inicialmente;323 finales tras dos validadores V2 nuevos,1,626s. No sumar repeticiones. |
| Formato/stubs/AST/diff y terminal PTY real | PASS; PTY SignOn no acredita autenticación instalada/ISO. |
| RC all prebuilt, jobs1 | PASS67,182s:1303Rust, DDS/smokes/backup/restore/metadata y compilación eBPF opcional. QEMU/install omitidos; sin carga BPF/full. |
| SDK |13 archivos copiados a native-sdk, SHA256/modes conservados; hashes siguen idénticos después del RC. |
| Lifecycle C/CL/PostgreSQL18.6 |32 controles PASS en sequential2 y faults1/2, namespaces nuevos. No tres reaperturas calificadas aún. |
| Carreras nativas (faults1) |11 PASS: dos procesos/backends/CURRENT/UID propio, grafo a lock propio y efecto único de ocho PF. |
| Cortes nativos (faults1) |16 PASS:9BEFORE+7AFTER. AFTER cancel no pasó y AFTER close no se ejecutó; no sumar otros intentos como una matriz completa. |
| Variantes diagnósticas nuevas |32 validadores offline y C17 Wall/Wextra/Werror de9 variantes PASS; cambios diagnósticos aún no probados nativamente. |

Todos los PG son fixtures nuevos/cacheados por digest, sin puertos públicos ni
servicios/datos operativos. UID1000 solamente. Docker del sandbox no conectó al
daemon; lectura por mecanismo normal de aprobación pasó. SonarQube ajeno observado
se dejó intacto. No permisos/montajes/credenciales/servicios del sistema cambiados.

## Qué corrigió este bloque

El manifiesto preparado pedía libl400.so, pero Cargo declara staticlib/rlib y
produce libl400.a: se corrige sólo el harness/documentación. Primera ejecución
sequential1 terminó por timeout global120s tras20 controles. Se conservan logs y
recibo fallido; presupuesto agregado ahora600s de lifecycle/900s de40workers,
con job30s, SQL/lock, WAIT10 y contención1,5s intactos. JSON propio reservado con
creación exclusiva se actualiza como FAIL parcial hasta el cierre; no acepta PASS
prematuro ni concatena documentos tras checkpoints.

sequential2 pasó32 controles pero el wrapper reutilizó una conexión inactiva y
recibió BrokenPipe. El servidor tiene read_timeout300s; el harness cierra unidades
vacías/observadores antes de la fase larga y conecta nuevos después, exigiendo
exactamente el mismo SO_PEERCRED. Es refresh de observación, no prueba de reinicio.
No se aumentó el timeout del servicio. faults1 y faults2 ya avanzaron después de
esa fase sin ese BrokenPipe.

faults1 pasó11 carreras y16 cortes, luego rechazó AFTER cancel39 porque al último
WRKJOB ya era Failed/Exit(1), con NOT_APPLICABLE. Antes había sido Running/CURRENT,
evento AFTER/backend345/XID0. ENDJOB39 NO se envió. No es permiso denegado, ni corte
aceptado, ni se presenta ese exit como Signal9. Había24RPC de snapshot completo y
un checkpoint grande dentro del WAIT10; se reduce esa observación crítica.

Contrato faults-v2: sólo anuncio de etapa/PID/UID/backend, WRKJOB actual, XID y
última identidad/control confirmado dentro de la barrera. Snapshots íntegros de
ocho PF/16IDs antes y después, fuera de esa espera. No se afirma snapshot de datos
simultáneo dentro del gate. Reapertura sigue exigiendo datos/IDs,40jobs/logs, hashes,
cobertura/cadena completas y cada peer nuevo respecto de todos los anteriores.
Los límites operativos y el gate no cambian. Los cortes son antes de envío COMMIT
y después de retorno confirmado antes del ack de aplicación, nunca in-flight.

faults2 (V2) pasó la primera carrera pero no alcanzó READY2 en8s al empezar edit3/4:
la cola READY permaneció0. El predicado anterior sólo consultaba WRKJOB al tener
READY2, por lo que no guardó estados de esos jobs. Causa de arranque NO demostrada;
no atribuir a permisos, hardware o una falla del negocio. No se canceló/reenvió
esos jobs. Se añade observación incondicional como D11F, salida temprana ante
terminal, estados/logs/colas al fallar y diagnóstico acotado de RPC/gate sin token.
No aumenta startup8, WAIT10 o job30. Esa captura nueva aún requiere ensayo real.

## Evidencia y continuación

output/d11k-6dozauon conserva todos los intentos, no sobrescritos:
userspace-build/quick-rust-gates/clippy/dependency-audit/light-checks/rc-all,
sdk-before-native.json, order-entry-sequential1/2 y order-entry-faults1/2 con sus
subreportes/JSON/logs. native-replay-ack-review.json confirma en cancel-twice y
close-twice un ack REPLAY(NO) y otro YES por jobs distintos. Primer grafo real
215→217→218 (218 propio), nativos639651/639652. No garantiza otras identidades.
LOG_DIR nuevo rc-test-logs evita truncar el log eBPF anterior de D11F.

Respaldo de trabajo/runner/estado en el punto D11B/integration-9b20aaf/
d11k-20261022T-native-qualification, active-checkpoint.json y checkpoint-readable.txt.
Bundles D11F/G/H/I/J permanecen intactos. No se presenta el fixture temporal ya
limpiado como sistema recuperable; snapshots/estados observados están serializados.

Siguiente: nuevo fixture y mismo SDK/candidato, capturar arranque real antes de
interpretar otra falla; completar11/18 y3reaperturas con nuevos peers. Si falla,
conservar estados/diagnósticos antes de repetir; no ampliar políticas, reintentar
denegaciones o matar procesos ajenos. No publicar ni afirmar A04/F11 completos.
Búsqueda/RPG/DSPF/COBOL/PRTF/recovery más amplio siguen pausados por instrucción.
La franja se coordina con LCC pendiente de retest; el estado externo indica proceso
actual, no se infiere liveness de este documento estático.

Última coordinación de este checkpoint: franja pesada liberada para el retest de
LCC; no hay procesos propios de build/integración activos. Sólo cierre/backup
ligeros. El siguiente ensayo nativo esperará nueva asignación. No mezclar como
una matriz completa los prefijos de distintos intentos/fixtures. El problema
READY0 no tiene causa demostrada; la nueva captura diagnóstica no equivale a fix
nativo confirmado. Sin push y sin declaración de fin del bloque integrado.
