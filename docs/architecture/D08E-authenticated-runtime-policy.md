# D08E — Consulta autenticada de la configuración del runtime

DSPPOLICY `SCOPE(*RUNTIME)` reemplaza el stub del backend. La pantalla anterior
leía `read_loader_status` desde variables ambientales, infería salud con QHST y
usaba expected eBPF v1.0 y una lista fija de tipos. Ahora consulta la sesión
runtime ligada al App; no atribuye protección a un archivo elegido por la CLI.
No implementa nuevas políticas ni certifica enforcement agregado o aceptación full.

## Configuración y límites observables

Metadata73, definición QSYS/DSPPOLICY `*CMD` estricta y `*USE`, NSS/UID/grupos frescos.
Sólo SCOPE(*RUNTIME); requiere manager vivo. CLI/CL conservan la ruta genérica;
la API C void existente envía la consulta default y mantiene CPF. Sin servicio
configurado, error explícito y ningún fallback a loader/QHST/administración host.

La tabla SETTING/VALUE/MEANING y texto multilínea muestran el techo batch actual,
el capturado por el job cuando existe y los límites que aplica CALL al programa:
elapsed min(host capturado,clase) para batch, CPU/AS/FSIZE/NOFILE, nice objetivo
o INHERIT. Constantes y funciones puras se comparten con CALL; valores, orden de
admisión/efectos y reglas de no elevar nice se conservan. Son límites por programa,
no cuotas CPU/RSS del árbol de procesos. El presupuesto agregado se identifica
como DECLARED_CLASS_AS_ONLY; no certifica cgroup. La representación de autoridad
QSYS se etiqueta por objeto, sin inferir un grant global. Las definiciones
capturadas de clase/JOBD y binding se revalidan antes de describirlas.

El guard opcional del servidor se propaga a la conexión, worker batch y snapshot
de writer sin cambios de protocolo/estado persistido. `KernelGuard.current`
reutiliza el mismo trusted reader y validate; `check` mantiene cancelación y
semántica anterior. La consulta no elige un statuspath por ambiente. Sin guard:
NOT_CONFIGURED y hechos loader UNKNOWN. Con guard: estado actual ligado al mismo
loader/runtime/catálogo y hechos explícitamente loader-reported, con comparación
de hooks esperados. No convierte esa metadata en aceptación instalada/full.
Versión/hooks esperados vienen de constantes compartidas v2.5 y se etiquetan
como expectativas, nunca como attachments observados.

DspPolicy conserva constructor público para llamadores legacy y usa la vista
administrativa ligada a SessionContext. App/main menu/command line pasan sesión
y parámetros; F4 conserva consulta, F5 refresca, ayuda describe el alcance.
Desaparecen las inferencias QHST, filtros ficticios de enforcement y lista fija
de tipos; la vista no ejecuta cambios en el host. Error de transporte no invoca
CLI ambiental. El error sin servicio sigue visible para constructores legacy.

## Pruebas y límites

Cuatro unidades nuevas de reporte/autorización/identidad/clase stale y una de
propagación del guard a writer, además de reemplazar el viejo test de lista fija
por un prompt con alcance. El fixture de guard es sintético y sólo prueba
propagación/rechazo de status ausente; no simula un loader root0 vivo.

El recorrido nativo usa runtime privado real con techo45, C/CL desde SRC y C con
getrlimit/getpriority/getuid: defaults y clase3s/256MiB/timeout5/RUNPTY99. Verifica
soft/hard CPU/AS/FSIZE/NOFILE y nice19 efectivamente aplicados, vista de captura45
frente a configuración45 y elapsed5, sin repetir el batch35s ya acreditado.
CLI/TUI132/80 con perfil/root/run_dir forjados y status full propio no aceptado,
F4/F5, dead socket sin canaryCLI, schema anterior y reinicio sin replay. Esa clase
finaliza rápido; su consulta no prueba nuevamente el vencimiento del timeout5.

Fuentes originales y contrato previo en evidence/runtime-policy-view-20261019.
Fallo inicial de compilación: tests privados de otro módulo; corregido con fixture
independiente, sin ampliar visibilidad de runtime. Validación final y conteos en
VALIDATION.json:1077Rust/90Python, fmt/build/Clippy/terminal/RC;21checks nativos,
31audit/29catálogo/44jobs/30prioridad/36aging PASS. Binarios finales coinciden
con hashes de todas las corridas; no rerun aditivo. Fixtures estrictas de catálogo/jobs/audit cambian sólo el esperado
actual72→73; los casos stale permanecen negativos. Sin cambio ABI/protocolo,
scheduler/mensajes/formatos/lock/deps. PostgreSQL vigente; Db2 futuro solamente.

Pendientes originales: política/recursos agregados, seguridad/logs/retención,
F05/F08 completos y resto F06–F13, guard real root0/ARM64/full/cgroups/otra UID,
PostgreSQL actual/ISO instalada/reinicio/power-loss/Oracle. No contenedores,
instalación, cambios host/seguridad/credenciales/infra/red/GitHub/uploads/main/tag
ni release en esta fase; cuotas actuales desconocidas. Continuar tras checkpoint.
