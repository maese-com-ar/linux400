# D05CX — persistencia de pools y conexiones del servicio autenticado

## Flujo de producto conectado

R05/F05 y R12/F08: la configuración D05CW ya no queda aislada del servicio.
`service::batch::Manager` abre su store de pools si existe y conecta los hooks
en SBMJOB, materialización de cursores, asociación previa a CALL y settlement
del worker. No crea configuración por defecto ni habilita enforcement.

1. SBMJOB conserva sus comprobaciones actuales de NSS, *USE de JOBQ/SBS,
   catálogo y programa. Antes de consumir número, pools exige la ruta/hoja
   vigente para el binding y contexto capturados. Funciona para los planes
   simple/recurrente/cursor, sin otra política de permisos.
2. Cursores vuelven a comprobar la ruta después de reautorizar al admitido
   original, antes de avanzar posición/número. Ruta ausente deja la posición
   intacta y permite revisar otros cursores; error de integridad se propaga.
3. La asociación del worker valida otra vez NSS, contexto capturado, autoridades
   existentes y ambos IDs, y persiste la membresía antes de bind_session/CALL.
   No se convierte una membresía lógica en confirmación de join físico.
4. El settlement pasa el resultado del executor al scheduler existente. El hook
   de pools exige estado terminal, grupos del executor vacíos y primaria
   coincidente; conserva contexto/binding al retirar membresía. El recibo es
   interno del owner de Child, no un parámetro de usuario ni una lectura de PID.
   Estado incierto/interrumpido no se libera automáticamente. Un fallo de hilo
   anterior a asociación no inventa una membresía que haya que eliminar.

El orden de locks permanece catálogo→scheduler→pools. Los recibos de grupos se
capturan antes de entrar al scheduler, conservando el orden del Control existente.
Un error de settlement sigue deteniendo al supervisor. No se cambia el resultado
del programa, el protocolo, CMD91, ABI o schema16 del scheduler.

## Persistencia implementada

`FileBackend` guarda sólo metadata de pools en `.scheduler/pools/state.json`.
Sobre v1 explícita codifica revisión, dominio, nodos, rutas y membresías. Los
inventarios son listas y se rechazan duplicados al reconstruir los mapas;
campos desconocidos, versión no soportada, caps/contextos inválidos y tamaño
superior a16MiB se rechazan sin reemplazar datos. No hay formato aceptado por
omisión, migración implícita o inicialización silenciosa de un directorio antiguo
sin metadata. Persistencia del scheduler y store de pools siguen siendo distintos.

Reutiliza lock del proyecto, archivos privados del owner, lectura acotada y
`persistence::atomic_write` (write/sync/rename/sync de directorio). Cada CAS revisa
la revisión y contenido del owner; una modificación externa no se adopta. Un
error durante commit puede ocurrir después del rename: el backend bloquea acceso
posterior y no continúa desde la caché, no reintenta ni afirma «sin cambios».
No se implementa aquí reconciliación de un resultado incierto.

Dos adaptaciones concretas de D05CW fueron necesarias, conservando las APIs
anteriores: PoolManager puede poseer Scheduler o tomar un préstamo del owner
Arc/Mutex ya existente; Backend admite error incierto si bloquea el uso posterior.
FixtureBackend mantiene su garantía anterior de error sin cambios. La jerarquía,
capacidad y decoder D05CV no se rediseñan. Sólo se añade el soporte serde de los
tipos incluidos en el envelope, con validación estricta.

Configuración se escribe mediante la API interna confiable de PoolManager, como
el scheduler existente. No se agrega otro rol, cuenta, credencial, grant o CMD
de administración instalado. Administración completa de pools desde consola y
su contrato de operación aún quedan pendientes; esta tanda conecta la ruta
autenticada de jobs con una configuración persistente ya revisada.

## Punto físico exacto aún pendiente

`batch::pools::require_physical_backend`, llamado antes de `store.claim_next`,
rechaza el despacho si hay configuración pero aún falta backend físico de
join/enforcement. El job puede estar admitido en cola y seguir pendiente; no
se consume el claim ni se lanza un worker por una asociación de metadata.
No hay variable/flag que habilite un bypass de fixture en producción.

Falta implementar y aceptar el adaptador que aprovisione/verifique el grupo
delegado y confirme pertenencia antes de efectos del programa, con identidad
del grupo y manejo de errores parciales. La aceptación requiere laboratorio
delegado autorizado: límites/join efectivos, Child real y reap/cleanup sin
confundir PID reciclado o metadata con pertenencia. Ninguna operación de ese
laboratorio se ejecuta aquí. Tampoco se acepta reboot o recuperación conjunta
de ambos stores; membresías persistidas se conservan, no se reejecutan/reconcilian.

## Evidencia aislada

Los tests recorren SBMJOB y los mismos hooks, con autoridades/NSS actuales y
catálogo/JSON reales privados. Se compila una imagen C sólo para admisión ELF;
jamás se ejecuta. Executor success usa ProcessIdentity/resultado explícitamente
sintéticos, sin ProcessIdentity::read, procesos de producto, señales o wait.
Otro circuito termina como LaunchError conocido sin proceso. Apertura posterior
de la metadata verifica nodos/rutas/membresías sin reabrir scheduler activo.

Rechazos: contexto falsificado, catálogo reemplazado, ruta ausente sin número,
cursores sin ruta sin avance, recibo no vacío/primaria diferente, metadata
duplicada/desconocida/incompatible y owner bloqueado tras modificación externa.
El fixture inicial de cursor ya llenaba WINDOW(1); se corrigió liberando ese
pendiente mediante cancel_pending antes de probar materialización. No se cambió
el contrato de cursores para acomodar el test. También se creó el directorio
idle `.catalog-pending` vacío sólo en el root nuevo de fixture; no se invocó
filesystem::recover ni se borraron registros. Logs previos quedan conservados.

**PASS22 Rust distintos,10 nuevos**, Clippy estricto, rustfmt y check del binario
TUI.4 tests de persistencia,6 del servicio y12 regresiones del manager/capacidad.

No se invocan tick/execute_request/CALL/historial completos o los cinco archivos
F09 excluidos; no ensayos de crash o rutas equivalentes. No cgroups/host/servicios,
permisos nuevos, cuentas, SDK/Db2/403, ISO/ARM64/full o musl. D1 cerrado,
SLS/TIMI excluidos y features futuros diferidos. Sólo este Cloud, sin Andrex,
Space, merge, tags, deploy o CI manual; reservas y limpieza propia conservadas.
