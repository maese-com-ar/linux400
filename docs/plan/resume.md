# Punto de reanudación

Revisión: 2026-10-08. Objetivo vigente: completar todo el plan, agrupar la implementación para reducir construcciones, ejecutar formato, Clippy y pruebas con cobertura, producir la ISO final y entregar documentación concisa.

## Continuación cloud — spool autenticado y writers sintéticos, 2026-10-08

Partida verificada `5dce45f3e5c7a7edb863ef2a017b8679cde3b8c5`, PR 16 OPEN/draft coincidente. Checkout único; trabajo cloud linux400, sin otro equipo ni configuración/destinos reales. Este bloque se conserva en commit local listo para revisión/publicación por el padre conforme a la delegación actual; no se hizo push nuevo ni se presupone acceso de escritura.

[D05C](../architecture/D05C-authenticated-spool.md) implementa núcleo spool privado/versionado, identidad UID/perfil/SessionId/job opcional y OUTQ estable, SHA256 e idempotencia sin resucitar cancelados. Servicio revalida NSS/biblioteca/OUTQ/ownership por operación: admisión *CHANGE, lectura propia *USE, cambios propios *CHANGE; archivos ajenos/hold de cola *ALL. L400SPOOL/WRKSPLF/DSPSPLF/hold/release/cancel y consulta/control de OUTQ; metadata F4 v16. Wrappers configurados remiten sin fallback local incluso en fallo de transporte. No importa spool local ni cambia QSYSOPR/configuración real.

Writer trusted sólo admite destino sintético explícito. Claim durable previo al efecto y receipt exacto conservado; reopen Running/Writing→Interrupted; cola incierta bloquea todos los writers. Reconcile confirma receipt o cancela, sin requeue/reprint automático. Fixture multi-proceso crea salida privada sin overwrite, pierde ack y cruza digest/claim al reconciliar sin volver a escribir. No daemon/activación remota ni prueba de impresión real/power-loss.

Cierre userspace: 516 tests Rust (12 nuevos), formato/Clippy all-targets/build congelado/scanner aprobados. Sonda spool: 56 checks, UIDs reales 1001/65534/0, rechazo de spoof/paths/overrides, aislamiento, revocación, sustitución de OUTQ, confirmación de cancel y recuperación durable; probe C verifica CPF y ausencia de fallback/filtración/mutación local al fallar transporte. Regresión mensajes/CL/C/UI/batch: 123 checks; núcleo inquiry: ocho. Runtime/toolchain/PostgreSQL: 484 checks; total nativo 671. Evidencia en `output/validation/cloud-authenticated-spool-20261008/summary.json`. Logs de primer fallo Cargo frozen por cache incompleto, borrow movido, fixture temporal liberado, dispatcher faltante y lectura errónea de handshake se conservan; corregidos sin quitar assertions ni deshabilitar tests.

Nuevo requisito de Andrés: usar últimas versiones estables de Rust/crates/paquetes/dependencias, comprobadas oficialmente. Regla durable en AGENTS.md. Rust instalado 1.99.0 coincide con stable oficial 2026-10-01. Auditoría crates identifica actualizaciones pendientes, incluidas aya-ebpf, inkwell y pin prerelease sha-crypt; se aborda como siguiente bloque coherente. Último llvm-sys 231 requiere LLVM 23, pero inkwell 0.10 publicado sólo soporta hasta LLVM 22: excepción de compatibilidad debe explicitarse y adaptarse, no fingir última integrada. Consultas oficiales Alpine/kernel/GnuCOBOL/PostgreSQL recibieron 403 en este entorno; no eludidas ni cambio de red. Evidencia URLs/versiones/errores en output/validation/cloud-authenticated-spool-20261008/.

Pendientes completos: writer autenticado con revalidación antes de cada efecto, UI spool autenticada, routing/retención/exportación/impresión y destinos reales expresamente definidos, OUTQ create/delete autenticados, MSGF/tipos/RCVMSG, data areas restantes y F05–F13. stdout no sustituye PRTF F07. Sin aceptación G05/A05–A07/full/kernel/instalación/ISO final ni merge/tag/release/deploy. Próximo bloque independiente: versiones estables y adaptación de dependencias; después continuar integración autenticada de spool/writers sintéticos.

## Continuación cloud — espera efectiva y vista WRKJOB, 2026-10-08

Partida limpia verificada en `30c6085b3f6c9b74b141c9fd60416b7148fdd1da`, publicado en PR 16 OPEN/draft; CI [37830414106](https://github.com/andrescastiglia/linux400/actions/runs/37830414106) success. Trabajo sólo cloud linux400; autorización vigente de push normal de bloques verificados, sin nueva aprobación pendiente por defecto. No se usó otro equipo ni se cambiaron credenciales/red/permisos persistentes.

El worker batch registra la espera efectiva de L400WAITMSG no inmediata, después de autorizar y validar su binding/control vivo. `.messages/waits.json` privado/versionado conserva intento, job/sesión/UID/perfil/queue ID/key y estados, sin payload. Guardia viva en memoria distingue WAITING de PENDING histórico; terminales ANSWERED/TIMEOUT/ABORTED no siguen activos. Reopen convierte Waiting en Interrupted antes de devolver store, sin adoptar/reanudar/reenviar. Fallo incierto bloquea registro/consulta hasta reapertura; límites 4096 intentos/4 MiB, sin evicción/purge. ANSWERED exige además reply durable del mensaje, incluso frente a registro JSON válido falsificado. [D05B](../architecture/D05B-inquiries.md).

L400DSPWAIT JOB(numero) consulta una observación acotada bajo identidad, visibilidad y *USE vigente de biblioteca/JOBQ/subsistema, binding y autoridad MSGQ independiente (envío para dueño, lectura para otro administrador). Cruza mensaje/queue ID/UID/perfil y no revela texto/reply. Revocación, sustitución, corrupción o incertidumbre niegan sin reparar. Metadata/F4 genérica agregada. WRKJOB tiene pestaña Wait; apertura/F5 vuelve a WRKJOB y L400DSPWAIT por sesión compartida, verifica número/SessionId y purga caché ante error. Render no hace RPC por frame; F3/Esc cierran la vista sin cancelar job/espera. No hay reenvío automático ni fallback local. [Consola](../CONSOLE.md).

Cierre: **504 tests Rust**, diez nuevos, formato/Clippy userspace-all-targets/build congelado/scanner aprobados. **123 checks nativos** mensajes/CL/C/UI/planes/batch/espera: UID 1001 append-only ve su estado sin leer cola; administrador con lectura ve sólo metadata; UID ajeno no hereda visibilidad por MSGQ; revocación de JOBQ purga UI y revocación MSGQ aborta llamada sin responder; SIGKILL sólo al daemon del contenedor descartable conserva la inquiry PENDING y recupera wait/job INTERRUPTED. Respuestas terminales y origen sobreviven a reinicio. QSYSOPR xattrs byte-idénticos en fixture. Capturas reales 80×24/132×27 renderizadas e inspeccionadas con fuente NotoSansMono existente. **615 checks nativos finales** aprobados: 484 runtime/toolchain/PostgreSQL, ocho núcleo/CL y 123 mensajes/CL/C/UI/planes/batch/espera. Publicación/CI/hash/recuperación se registran en `output/validation/cloud-job-waits-20261008/summary.json`.

Logs conservados: error inicial de inserción de metadata en tipo de slice (formato falló antes de compilar), Clippy collapsible-if corregidos y render inicial con fuente Go-Mono ausente; se usó fuente instalada sin configurar host. Tras revisión final se añadió rechazo de ANSWERED sin reply y su assertion; se ejecutó nuevamente cierre de código/tests y sondas con artefactos finales. No se quitaron assertions ni deshabilitaron tests. Los contextos unitarios son fixtures; aislamiento nativo se acredita con peers reales. Error después de reemplazo durable se inyecta sin certificar power-loss. Sin nueva cobertura instrumentada ni aceptación de gates/full/kernel/instalación/ISO final.

Preservación al cerrar: `/workspace/linux400-cloud-job-waits-20261008.bundle`, `/workspace/linux400-cloud-job-waits-evidence-20261008.tar.gz` y SHA256SUMS, verificación de bundle/clone/fsck/hashes y recuperación independiente desde GitHub. Recuperar con `git bundle verify <bundle>` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`. Copias anteriores intactas; archivo local no equivale a transferencia externa confirmada.

**Siguiente pendiente evaluado:** núcleo durable de spool autenticado/OUTQ y writers, conservando IDs de job/sesión/cola, ownership, estados, hold/release, rutas y recuperación sin duplicar salida. El spool actual conserva backend local/FFI y no constituye ese servicio. Primero contrato/máquina de estados/almacenamiento y fixtures, después endpoints/UI revalidados; stdout no sustituye PRTF de F07. No hay decisión externa indispensable para desarrollar ese núcleo sintético. Destinos reales de impresión/exportación, retención operacional y activaciones/configuración reales requieren definición/autorización antes de adoptarse; no asumirlos ni conectar producción. Gestión/edición granular y UI administrativa, MSGF/tipos/retención/RCVMSG, espera interactiva operacional, reconciliación de workers, data areas restantes y F05–F13 siguen abiertos. No QSYSOPR real, activaciones/migraciones reales, merge/tag/release/deploy.

## Continuación cloud — correlación durable job/sesión, 2026-10-08

Partida limpia verificada en `2dff8e27b934f14fbbf1e8425ce5e649bfae16cd`, publicado en PR 16 OPEN/draft; CI [37828778741](https://github.com/andrescastiglia/linux400/actions/runs/37828778741) success. Se corrigió la interpretación que dejó el bloque anterior sólo local: push normal de bloques verificados ya estaba autorizado y no hubo rechazo de herramienta ni cambio de credenciales. Recuperación independiente GitHub/fsck/hashes y bundle anteriores verificados. Trabajo exclusivamente cloud linux400; no otro equipo ni cambios de credenciales/red/permisos persistentes.

El worker persiste número de job → SessionId/cola/contexto antes del CALL, después del claim Starting y bajo read lock de catálogo con revalidación NSS/peer, biblioteca/JOBQ/subsistema, guard kernel y journal/cancelación. SessionId tipa el token aleatorio existente de 128 bits/32 hex minúsculos; no es UUID RFC ni credencial. Registro privado independiente v1 `.scheduler/sessions.json` ligado al dev/inode del directorio; no cambia esquema v2 del scheduler ni fabrica asociaciones históricas faltantes. Retry idéntico no escribe; otro vínculo/sesión duplicada/contexto distinto falla. Fallo incierto bloquea store completo hasta reapertura; valida vínculos antes de conservar intentos como Interrupted, sin relanzar ni adoptar procesos. [D05](../architecture/D05-durable-scheduler.md).

WRKJOB/WRKUSRJOB/WRKACTJOB añaden SESSION_ID opcional conservando columnas. Visibilidad original + identidad NSS vigente + *USE actual de biblioteca/cola/subsistema; revocación oculta mediante NULL sin reescribir historia. Otros UIDs no heredan visibilidad por tener permiso MSGQ. El token no permite consultar espera privada ni leer/responder cola. Asociación histórica/PENDING no prueban espera actual. [D05B](../architecture/D05B-inquiries.md).

Cierre Rust: **494 tests**, ocho nuevos; formato, Clippy userspace/all-targets, build congelado y scanner aprobados. Sonda extendida: **101 checks nativos** mensajes/CL/C/UI/planes/batch; CL ejecutado por UID real 1001 emite inquiry cuyo FROM_JOB coincide con SESSION_ID, UID ajeno con derechos MSGQ no consulta job, revocación válida de JOBQ oculta vínculo sin rebinding, reply completa batch y daemon nuevo conserva sesión histórica. QSYSOPR xattrs byte-idénticos. Contadores no incluyen polling repetido; primer log aprobado con sondeos contados se conserva y la sonda final reutiliza los mismos artefactos sin quitar assertions. **593 checks nativos** aprobados: 484 runtime/toolchain/PostgreSQL, ocho núcleo/CL y 101 mensajes/CL/C/UI/planes/batch. Fuente/artefactos, recuperación, commit y publicación/CI se registran en `output/validation/cloud-job-sessions-20261008/summary.json`. Tests unitarios usan contexto confiable; aislamiento nativo corresponde a peers reales. Fallo después de reemplazo durable es inyección real de error, no power-loss. Sin nueva cobertura instrumentada ni aceptación de gates/full/kernel/instalación/ISO final.

Preservación al cerrar: `/workspace/linux400-cloud-job-sessions-20261008.bundle`, `/workspace/linux400-cloud-job-sessions-evidence-20261008.tar.gz` y SHA256SUMS, bundle verify/clone/fsck/hashes y recuperación independiente GitHub. Recuperar con `git bundle verify <bundle>` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`. Copias anteriores intactas; los archivos locales no equivalen a transferencia externa confirmada.

Siguiente bloque: estado de espera efectivamente vinculado a sesión + consulta autenticada/revalidada y UI WRKJOB, sin deducirlo por inquiry PENDING ni exponer payload a quien sólo ve jobs. Conserva gestión granular de edición/revocación y UI administrativa, activación/rollback real con autorización separada, recuperación operacional de workers, mensajes/MSGF/retención, spool autenticado/writers, data areas restantes y F05–F13. Sin QSYSOPR real, activación/migración real, merge/tag/release/deploy.

## Continuación cloud — inspección de grants y propuestas operacionales, 2026-10-08

Partida limpia verificada en `6e26dd097f1ebbdb3704666282430cfa97a11be4`; PR 16 OPEN/draft y remoto coincidentes, CI [37823318576](https://github.com/andrescastiglia/linux400/actions/runs/37823318576) success. Trabajo exclusivamente cloud linux400, sin otro equipo ni cambios de credenciales/red/permisos persistentes. Se conserva WIP y el alcance maestro completo.

`L400DSPGRANT OBJ(biblioteca/MSGQ)` inspecciona grants legacy/granulares con bits, proyección conservadora y binding UID/GID actual. `L400AUTPLAN OBJ(...) OP(PREPARE|DISPLAY) PLAN(key)` prepara/consulta propuestas durables inmutables, identidad de objeto, autor, estado y hashes de snapshots. Exige *ALL actual sobre MSGQ y *USE sobre biblioteca; el plan conserva su autor original incluso frente a otro administrador. Usa identidad del peer/NSS revalidada, lock de catálogo y guard kernel/journal/cancelación. Retry equivalente no sobrescribe; corrupción/revocación niegan sin reparar. DISPLAY no crea almacenamiento ausente; manager compartido conserva lease/fallo incierto sin reapertura automática. Metadata/F4 genérica agregada. No expone apply/rollback ni editor/revocador de grants. [D03A](../architecture/D03A-granular-authorities.md).

Cierre: **486 tests Rust**, ocho nuevos; formato, Clippy userspace/all-targets, build congelado y scanner aprobados. **580 checks nativos** aprobados: 484 runtime/toolchain/PostgreSQL, ocho núcleo/CL y 88 mensajes/CL/C/UI/planes. Evidencia, recuperación y estado de publicación/CI se registran en `output/validation/cloud-authority-operations-20261008/summary.json`. La sonda extendida aprobó **88 checks** de mensajes/CL/C/UI/planes: UIDs reales 1001/65534 con entorno falsificado, otro administrador *ALL no adopta el plan, reinicio conserva propuesta, corrupción no sobrescribe y revocación administrativa válida impide consultar. Propuesta/lectura/retry conservan xattrs de autoridad byte-exactos; QSYSOPR no cambia. Contextos de unit tests son fixtures confiables; la autoridad nativa se acredita por peers reales. Se conserva fallo inicial Clippy por variable local que ocultaba helper de ruta, corregido sin deshabilitar tests. Sin nueva cobertura instrumentada ni certificación full/kernel/gates/instalación/ISO final.

Preservación al cerrar: `/workspace/linux400-cloud-authority-operations-20261008.bundle`, `/workspace/linux400-cloud-authority-operations-evidence-20261008.tar.gz` y SHA256SUMS. Recuperación: `git bundle verify <bundle>` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`, fsck/hash y copia independiente desde GitHub cuando se publique. Copias anteriores intactas; copia local no equivale a transferencia externa confirmada.

**Siguiente dependencia:** persistir asociación tipada entre número durable de scheduler y UUID de sesión del worker antes de vista de espera WRKJOB. Actualmente inquiries guardan UUID pero jobs no registran esa relación; no inferirla por PID/nombre/entorno ni conceder lectura de MSGQ por poder consultar un job. [D05B](../architecture/D05B-inquiries.md). Preparación/inspección no completa gestión de grants: edición/revocación granular, UI administrativa dedicada, activación/rollback real autorizados, recuperación automática de workers, mensajes/MSGF/retención, spool autenticado/writers, data areas restantes y F05–F13 siguen abiertos. Sin migración real ni cambios de QSYSOPR, merge/tag/release/deploy.

## Continuación cloud — consola autenticada de operador, 2026-10-08

Partida limpia en `cf2f1c5a5d010b04e09b0ce8257ce1316c5176b9`; remoto/PR 16 OPEN/draft coincidentes y CI [37819311318](https://github.com/andrescastiglia/linux400/actions/runs/37819311318) success. Configuración cloud real revisada; no se usó otro equipo ni credenciales/red/permisos persistentes distintos. Autorización vigente de push normal de bloques verificados.

Se eligió UI de operador por depender sólo de DSPMSG/SNDRPY ya autenticados; no necesita activar migraciones ni definir derechos nuevos. DSPMSG MSGQ y MSGKEY opcional abren una vista sobre la sesión compartida; GENERAL ofrece formulario sin cola implícita. Opt 5=detalle y 6=reply, tandas en orden, entrada/preview paginable y confirmación individual. F12 continúa desde detalle o cancela toda la tanda en entrada/confirmación; Esc cancela. Revalida número y origen UID/perfil/job/texto antes de cada operación y confirma sólo PENDING. F5 conserva número y vuelve al servicio. Decoder, límites UTF-8 y ack validado impiden resultados ambiguos o truncados. Ante revocación, sustitución, concurrencia o transporte/ack incierto vacía vista/modal/input/tanda; no reconecta ni reenvía automáticamente, ni cae a archivos locales. [D05B](../architecture/D05B-inquiries.md), [consola](../CONSOLE.md).

Cierre: **478 tests Rust**, doce nuevos; formato, Clippy userspace/all-targets, build congelado y scanner aprobados. **558 checks nativos**: 484 runtime/toolchain/PostgreSQL, ocho núcleo/CL y 66 mensajes/CL/C/UI. Peer UIDs reales 1001/65534 con perfil de entorno falsificado: sólo lectura no responde, cancelación no escribe, UI despierta espera del emisor, respuesta UTF-8 exacta, sustitución de queue ID/revocación durante confirmación niegan el envío y nueva sesión recupera la decisión tras reinicio. QSYSOPR xattrs byte-idénticos en fixture. Capturas TestBackend reales 80×24 y 132×27 renderizadas/inspeccionadas. Contextos de unit tests son fixtures de protocolo; el ejercicio de autoridad corresponde a la sonda real. Log inicial Clippy conservado: tests usaban campo Request.spec inexistente, corregido a argumentos estructurados sin debilitar assertions ni deshabilitar tests.

Evidencia/publicación/CI/recuperación: `output/validation/cloud-operator-ui-20261008/summary.json`; bundle `/workspace/linux400-cloud-operator-ui-20261008.bundle`, archivo `/workspace/linux400-cloud-operator-ui-evidence-20261008.tar.gz` y SHA256SUMS al cerrar. Recuperación soportada: `git bundle verify <bundle>` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`, fsck/hash y copia independiente desde GitHub. Copias anteriores intactas; artefactos locales no son transferencia externa confirmada.

No se modifica autoridad/cola real ni QSYSOPR; fixtures ACL/ID son sólo QSYS/FIXMSG marcado en contenedor descartable sin red. No se midió cobertura instrumentada nueva ni se acepta gate/full/kernel/instalación/ISO final. Contenido ya leído no se revoca retroactivamente en pantalla inmóvil; cada acción vuelve a comprobar autoridad y errores purgan la vista. UI de espera en WRKJOB, herramientas operacionales de grants/planes, RCVMSG/MSGF/tipos/retención, recuperación automática de workers, spool autenticado/writers y F05–F13 siguen abiertos. No hay decisión de producto o seguridad nueva necesaria para este bloque. Activación real de planes requiere autorización separada; mantener sin merge/tag/release/deploy.

## Continuación cloud — integración CL/C autenticada, 2026-10-08

Partida en `0c0e5ab778cb31cdc134e2d8432fda4afa8ddd37`, publicado en PR 16 draft; CI [37815984348](https://github.com/andrescastiglia/linux400/actions/runs/37815984348) success. Plan durable conservado en bundle, clone/fsck/hashes verificados y evidencia archivada. Autorización vigente para push normal de bloques verificados; exclusivamente cloud linux400.

Backend C de CL enlaza SNDPGMMSG(*INQ) explícito con KEYVAR y L400WAITMSG con RPY/STATE: variables limpias, número/reply/estado desde respuesta autenticada, sin fallback local ni truncación. DSPMSG/SNDRPY también van al runtime. Outputs no se envían al servicio; alias entre outputs o con entradas/parametrización inválida rechazada. ABI C `l400_result_cstring` distingue valores, NULL, ausencia, capacidad y buffer inválido, preserva CPF y exige terminador/NUL representable. Se conserva ABI de campos fijos. [D05B](../architecture/D05B-inquiries.md).

Cierre: **466 tests Rust**, seis nuevos, formato/Clippy userspace all-targets/build congelado/scanner aprobados. Sonda extendida: **47 checks nativos autenticados**, incluidos programas CL y C con UIDs reales, reply UTF-8, estado ANSWERED, sesión C vinculada pese a cambios de entorno, rechazo CL sin runtime/UID excluido y respuesta de 1100 bytes rechazada sin exponer payload parcial. La nueva variante silenciosa de keywords evita imprimir resultados antes de validar copia. Regresión final completa: **539 checks nativos** (484 runtime/toolchain/PostgreSQL, ocho núcleo/CL, 47 transporte/programas). Publicación/CI y recuperación se registran en `output/validation/cloud-cl-c-inquiries-20261008/summary.json` al cerrar. Primer intento de regresión conservado: ruta temporal GnuCOBOL inexistente; se utiliza `/workspace/.linux400-env/sysroot`, ya instalado. Fallo adicional conservado: la ABI imprimía el reply antes de validar capacidad CL; se corrigió con variante silenciosa, manteniendo ABI existente. Assertion inicial que buscaba una letra del nombre FIXMSG corregida para identificar payload repetido. Sin tests deshabilitados ni reinstalación/cambios de credenciales o permisos del host.

Límites: KEYVAR decimal Linux400 no equivale al formato binario IBM i; variables CL actuales 1024 bytes, respuesta mayor falla con CPF0006 (C dispone del límite completo del servicio). LEN general, RCVMSG, MSGF/retención/consumo, LLVM y UI/jobs siguen abiertos. No se certifica cobertura nueva instrumentada, full/kernel, instalación, gates ni ISO final. Sólo fixtures sintéticos QSYS/FIXMSG; ninguna migración real ni modificación de QSYSOPR.

Preservación al cierre: bundle `/workspace/linux400-cloud-cl-c-inquiries-20261008.bundle`, evidencia `/workspace/linux400-cloud-cl-c-inquiries-evidence-20261008.tar.gz` y SHA256SUMS; recuperación soportada con `git bundle verify <bundle>` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`, fsck/hashes y clone independiente remoto. GitHub es copia externa comprobada; archivos locales no equivalen a transferencia externa.

Siguiente bloque independiente: gestión operacional de grants/planes y vista de espera/operador; luego spool autenticado/writers y contratos restantes de F05–F13. Plan maestro íntegro; activación real requiere autorización separada, sin merge/tag/release/deploy.

## Continuación cloud — planes durables explícitos, 2026-10-08

Partida limpia verificada en `bc1d2f14d5a265d88d76f8071c5a13ae53b2802d`, remoto/PR draft coincidentes y CI 37812529522 success. Se conserva autorización de push normal de bloques verificados y todo el alcance maestro. Sólo se usó cloud linux400; no se modificaron credenciales, red, seguridad o permisos persistentes del entorno.

`MigrationPlans` guarda propuestas inmutables/versionadas/privadas y las reabre sin activar nada. Snapshot de bytes y dev/inode, ruta relativa, autor, candidato equivalente a agregados originales y checksum se validan junto a autoridad/bindings actuales. Rechaza corrupción, duplicados, cambios/revocación, rutas fuera del catálogo, directorio/aliases inseguros, plan de otro autor/catalogo y expansión incluso con checksum recalculado. Escritura incierta bloquea el dueño hasta reopen explícito. Apply/rollback siguen usando contexto autenticado, lock y journal. Dos procesos nuevos del test cargan/aplican/revierten exclusivamente fixture marcado, dejando bytes originales iguales. No hay endpoint ni migración real; QSYSOPR intacto. [D03A](../architecture/D03A-granular-authorities.md).

Cierre: **460 tests Rust**, ocho nuevos; formato, Clippy userspace/all-targets, build congelado y scanner aprobados. **44 regresiones nativas focales**: 36 mensajes multi-UID y ocho núcleo/CL, todas aprobadas. No se presenta la regresión histórica de 484 checks como ejecución nueva: el bloque no cambia handlers de comandos ni activa almacenamiento de planes al arrancar. No se midió cobertura instrumentada ni se acepta ningún gate/full/instalación. Evidencia `output/validation/cloud-durable-migration-20261008/`; publicación/CI y recuperación se registran al cerrar.

Preservación: bundle `/workspace/linux400-cloud-durable-migration-20261008.bundle`, evidencia `/workspace/linux400-cloud-durable-migration-evidence-20261008.tar.gz` y SHA256SUMS; verificar bundle/clone/fsck/hash y push normal/HEAD/CI. Reproducción de recuperación con `git bundle verify` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`. La copia externa comprobada de código es GitHub; archivos locales no son transferencia externa confirmada. Copias anteriores intactas.

Siguiente bloque independiente: CL/C de inquiries autenticadas y resultados en variables sin fallback local; después gestión operativa de planes/grants, espera en vistas de jobs, spool/writers y resto de F05–F13. Importación de planes a otro catálogo/transferencia de autor, herramientas de activación real y calificación full siguen pendientes. No requiere una decisión de producto para continuar integración CL/C. Activación de configuraciones reales requiere autorización separada.

## Continuación cloud — migración granular e inquiries autenticadas, 2026-10-08

La autorización explícita vigente cubre pushes normales de bloques verificados al PR 16 draft; no requiere otra aprobación del padre. Se publicó `f274d156523d2aa4a247fe73167c2fa0becd23a0`; remoto/PR confirmaron SHA y CI [37807210655](https://github.com/andrescastiglia/linux400/actions/runs/37807210655) terminó success. Esto supera la entrega local de la nota previa. Ante aviso de desconexión se verificó shell/GitHub operativo y se conservó el trabajo sin publicar, sin cambiar credenciales/red/seguridad ni usar otro equipo.

Se implementó documento granular opt-in MSGQ: AUTH version 4 con owner/UID, identidad persistente, usuarios ligados a UID/perfil, grupos GID/etiqueta, grants validados y proyección/manifest hash consistentes. Lectores/mutaciones legacy niegan metadata activa o desconocida; el evaluador tipado preserva agregados y precedencia. Perfil/UID o etiqueta/GID incongruentes aportan denegación, sin caer en PUBLIC permisivo. Migración prepara sin mutar, exige administración/bindings/metadata canónica y snapshot exacto; apply/rollback requieren contexto del broker y lock de catálogo, usan journal, revalidan bindings y rechazan cambios/revocación. Plan reversible en memoria y backup de acciones en audit; tooling durable de reconstrucción/rollback y calificación full permanecen pendientes. No hay activación remota/automática: cualquier activación real requiere autorización separada. Sólo se aplicaron fixtures temporales; QSYSOPR/configuraciones existentes intactas. [D03A](../architecture/D03A-granular-authorities.md).

Manager compartido de inquiries expone SNDPGMMSG(*INQ)/DSPMSG/SNDRPY y el canal específico L400WAITMSG. Envío devuelve sólo número/estado, sin lectura; operador responde con USE+ADD sin ALL. La espera consulta sólo reply de inquiry propia y exige UID/perfil de origen y envío todavía autorizado; no implementa RCVMSG general ni concede lectura de cola. Refresca NSS y revalida biblioteca/queue ID/autoridad por operación, retry y poll. Libera locks durante espera; WAIT 0..30 expresa PENDING/TIMEOUT/ANSWERED, revocación/parada/deadline/desconexión abortan sin borrar. Reinicio conserva número, reply y job histórico; no adopta ni reanuda procesos automáticamente. CL INFO sigue local y CL INQ no integrado sigue rechazado honestamente. Metadata schema 13/L2 parcial describe parámetros del servicio y help. [D05B](../architecture/D05B-inquiries.md).

Cierre agrupado: **452 tests Rust**, quince nuevos (diez autoridad/migración, cinco servicio), formato, Clippy userspace/all-targets, build congelado y scanner aprobados. La sonda nativa nueva registra 36 checks con UIDs reales 1001/65534 en contenedor descartable sin red: identidad frente a env falsificado, mínimo privilegio, respuesta concurrente, retries/revocación, reinicio, timeout y QSYSOPR byte-idéntico en xattrs. Las pruebas de migración usan contexto confiable de fixture; la ACL nativa se instala offline en QSYS/FIXMSG con marcador explícito, no acredita migración multi-UID real. Se verifica journal parcial inyectado, no power-loss. Regresión final completa: **528 checks nativos** (484 runtime: 24 compilación, 53 identidad/compiler/TUI/batch/data areas, nueve peer identity, 67 DDS, 331 PostgreSQL; ocho núcleo/CL; 36 transporte autenticado). Evidencia final y hashes de artefactos: `output/validation/cloud-authenticated-messages-20261008/`; publicación/CI del SHA nuevo se registran allí después del push. No se midió nueva cobertura instrumentada ni se usa CI previa como evidencia del nuevo commit.

Se conservan logs fallidos: formato hexadecimal incompatible con sha2 actual, orden de funciones Clippy, un caller de fixture sin parámetro de lock, intento de compartir Session no Sync entre threads (se crearon sesiones propias dentro de cada thread) y fixture de journal que restauraba un flat byte-idéntico (se corrigió para restaurar la versión anterior, manteniendo la assertion de denegación). No se deshabilitaron tests ni debilitaron resultados. Primera regresión de autoridad: 484 checks runtime + ocho núcleo/CL aprobados; la revisión final con manager/metadata recibe nuevo cierre nativo.

Preservación prevista al cierre: `/workspace/linux400-cloud-authenticated-messages-20261008.bundle`, `/workspace/linux400-cloud-authenticated-messages-evidence-20261008.tar.gz` y SHA256SUMS; verificación de bundle, clone/fsck/hash y push normal/HEAD/CI. Recuperar con `git bundle verify` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`. Copias anteriores intactas; copia local no equivale a transferencia externa. GitHub es la copia externa comprobada; Library sigue sin transferencia confirmada.

Siguiente bloque independiente: gestión de grants/planes durables y endpoints operacionales de MSGQ, programa CL/C de aceptación y vistas de espera/operador, seguido de spool autenticado/writers. Conservar tipos/MSGF/retención/consumo/recovery restantes, data areas completas, F06–F13 y gates abiertos. No se certifica full/kernel, ISO final, instalación, A06/G05 ni migración real por tests dev o CI.

## Continuación cloud — contrato granular puro, 2026-10-08

Checkout inicial limpio en `4ffd82e`, remoto leído en `cb03121`; no se usó otro equipo ni se publicaron cambios remotos en este bloque. La instrucción vigente reserva al padre la gestión de publicación. Se preservan los avances previos y PR 16 draft.

Se implementó `auth_granular`: derechos de objeto/datos versionados, envío separado de lectura/respuesta y proyección conservadora sin escalación. Mantiene la precedencia y los cuatro agregados vigentes; no conecta endpoints ni migra xattrs/permisos/QSYSOPR. Siete unit tests prueban compatibilidad exhaustiva, mínimo privilegio, revocación/EXCLUDE, grupos, decoder fail-closed y todas las proyecciones. [D03A](../architecture/D03A-granular-authorities.md) documenta formato, fuentes IBM y migración explícita propuesta; su activador todavía no existe. No se atribuye nueva aprobación del usuario ni se acepta ningún gate.

Cierre: **437 tests Rust**, siete nuevos; formato, Clippy userspace/all-targets y scanner aprobados. Ocho regresiones nativas inquiry/CL aprobadas reutilizando artefactos no afectados; no se repitieron las 484 verificaciones de runtime ni se presenta su resultado histórico como ejecución nueva. Evidencia: `output/validation/cloud-granular-contract-20261008/`. Bundle previsto `/workspace/linux400-cloud-granular-contract-20261008.bundle`, evidencia `/workspace/linux400-cloud-granular-contract-evidence-20261008.tar.gz`; recuperación mediante `git bundle verify` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`. La copia local no equivale a una transferencia externa. Siguiente bloque: validación/bindings y planes de migración sintéticos, integración autenticada de mensajes sin fallback legacy; después espera/recuperación, spool/writers y resto del alcance maestro. La evaluación pura no cierra F05, A06/G05, kernel/full ni instalación. La nota histórica siguiente conserva el razonamiento previo y no equivale a una restricción nueva sobre desarrollo independiente.

## Revisión primaria de autoridad MSGQ — 2026-10-08

La pregunta previa CHANGE/ALL versus USE/CHANGE queda superada por el contraste IBM, sin seleccionar ninguna opción ni modificar QSYSOPR. IBM distingue agregar sin leer de responder; Linux/400 sólo representa cuatro niveles agregados. La recomendación es aprobar una extensión granular de autoridades orientada a AS/400, preservando contratos vigentes y diseñando migración/proyección/eBPF; una aproximación temporal requiere aceptación explícita de su incompatibilidad. Fundamento primario y consecuencias: [D05B](../architecture/D05B-inquiries.md). Páginas IBM Docs devolvieron 403; se usó documentación IBM Support accesible, sin elusión ni cambios de credenciales/red/seguridad.

No cambia código, permisos ni endpoints. Artefactos y evidencia de cb03121 permanecen válidos; no hay recompilación ni nuevos tests por esta corrección documental. El bloqueo real del endpoint es la representación/aprobación del contrato de autoridad, no GitHub ni herramientas cloud. No bloquea en general otros componentes F05 (p. ej. data areas o scheduler); esta revisión no declara que estén completos ni implementa un bloque adicional. Alcance maestro y gates permanecen abiertos.

## Continuación cloud — núcleo de inquiries y autoridad pendiente, 2026-10-08

Partida verificada: checkout limpio y remoto en `81f3c9c0d3e20f688fd05b5f5b2042e4b3563fcf`, PR 16 draft. No se usó otro equipo ni se descartaron cambios ajenos. Se mantiene autorización de push normal de bloques verificados y alcance maestro completo.

El plan pide respuesta del operador pero no define una autoridad separada de envío/respuesta en MSGQ. Se reportó antes de implementar permisos y se presentó elección: envío CHANGE/respuesta ALL (criterio de DTAQ) o envío USE/respuesta CHANGE (envío a colas legibles). No hay respuesta registrada ni se asumió una opción. El endpoint autenticado y espera/reanudación quedan dependientes de esa decisión; no se modificaron autoridades de QSYSOPR ni se expuso una ruta parcialmente autorizada. Contrato: [D05B](../architecture/D05B-inquiries.md).

Se completó trabajo independiente: `messaging::Store` durable de inquiries, queue ID estable suministrado por caller confiable, actor UID/perfil/job histórico, números monótonos, keys por UID/cola y respuesta única inmutable. Retry idéntico conserva origen y número incluso desde otra sesión; cambio de contenido/perfil o respuesta contradictoria falla sin mutar. Snapshot privado/versionado/acotado con lease exclusiva, validación de corrupción/IDs/keys/capacidad y bloqueo completo ante persistencia incierta. Reopen conserva pendientes/respuestas, sin relanzar procesos, responder automáticamente ni prometer efectos exactamente una vez. La identidad del caller y autorización todavía deben enlazarse en el servicio.

CL SNDPGMMSG ignoraba parámetros como MSGTYPE; ahora tipos inquiry/escape/dinámicos, destinos y duplicados no implementados producen CPF0006 sin imprimir el cuerpo como enviado. Se conservan la forma informativa simple/posicional y literal MSGTYPE(*INFO). La primera corrección detectó una regresión de la forma posicional; se corrigió conservando el test existente y se guardó el log fallido, sin deshabilitar assertions.

Cierre agrupado: **430 tests Rust**, nueve nuevos (siete núcleo, dos CL), formato, Clippy userspace/all-targets, build congelado y scanner aprobados. **492 checks nativos**: 484 regresiones previas del runtime (24 compilación, 53 identidad/compiler/TUI/batch/data areas, nueve runtime identity, 67 DDS, 331 PostgreSQL) y ocho del núcleo/CL. Los ocho prueban procesos independientes, deduplicación, lease, respuesta persistida, preservación de origen/conflictos, permisos privados y CL nativo rechazando inquiry no implementado/conservando INFO. Sus actores son fixtures confiables: NO acreditan autorización de operadores, Socket IPC de mensajes ni espera/reanudación de aplicación. La última ampliación de una assertion de keys duplicadas se revalidó con los siete tests y toda la suite, sin reconstruir binarios cuyas fuentes efectivas no cambiaron.

Evidencia: `output/validation/cloud-inquiry-core-20261008/`, con logs, resumen, prueba negativa conservada y hashes de binarios. No se midió cobertura instrumentada ni se acepta A06/G05/full/instalación. Persistencia incierta se prueba por fallo inyectado después de reemplazo real, sin certificar power-loss. Capacidad acotada rechaza sin evicción; retención/purge, tipos MSGF/MSGQ completos, espera/cancelación/timeout, integración autenticada QSYSOPR y CL/FFI/TUI siguen pendientes. Spool/writers, ampliación de data areas y F06–F13 permanecen completos en el plan.

Preservación/publicación del bloque independiente: commit coherente, bundle `/workspace/linux400-cloud-inquiry-core-20261008.bundle`, evidencia `/workspace/linux400-cloud-inquiry-core-evidence-20261008.tar.gz` y `/workspace/linux400-cloud-inquiry-core-SHA256SUMS`; se verifican clone/fsck/hash, push normal/HEAD/CI y se registra resultado en evidencia. Bundles anteriores intactos. Continuar el endpoint sólo después de resolver la política reportada. La copia externa comprobada del código sigue siendo GitHub; Library sin transferencia confirmada.

## Publicación y recuperación verificadas — data areas, 2026-10-08

El bloque F05 está publicado mediante push normal en `655c07848195c199edca0f090ef1dd453850dbb3`; PR 16 OPEN/draft y remoto confirmaron ese SHA sin force ni cambios de identidad/configuración. CI `https://github.com/andrescastiglia/linux400/actions/runs/37798062758` terminó con success en Tests + smoke y Build ISO. No implica aceptación full/instalada. Checkpoint anterior publicado `89d3c6a` conserva su CI success `37794654465`.

La copia independiente desde GitHub `/workspace/linux400-remote-recovery-check-20261008` recuperó `655c078` y verificó fsck y hashes de data_area.rs, filesystem.rs, catalog.rs y resume.md. El bundle fuente `/workspace/linux400-cloud-data-areas-20261008.bundle` incluye historia completa y pasó clone/fsck/hashes en `/workspace/linux400-data-areas-bundle-recovery-check-20261008`. La evidencia y CI están en `output/validation/cloud-data-areas-complete-check-20261008/`; los intentos fallidos previos se preservan. Al cerrar se entrega también bundle completo del checkpoint documental `/workspace/linux400-cloud-data-areas-checkpoint-20261008.bundle`, archivo de evidencia y SHA256SUMS. La actualización documental no cambia fuentes ni requiere reconstrucción local de los artefactos ya verificados; su nueva publicación/CI se registra en la evidencia.

Continuación: servicios de mensajes inquiry/respuesta con espera/cancelación y persistencia por job/cola según D05/A06; spool/writers, ampliación de data areas, scheduler/classes/job descriptions y F06–F13 mantienen alcance completo. No hay bloqueo técnico ni decisión de producto pendiente para continuar un bloque independiente; G05 y los demás gates siguen abiertos. Library sigue sin transferencia confirmada; GitHub y recuperación independiente son la copia externa comprobada del código.

## Continuación cloud — data areas autenticadas, 2026-10-08

Partida verificada: HEAD/remoto `89d3c6a382199924906a9553ed535a17c8e05236`, misma rama y PR 16 OPEN/draft. Publicación/CI de ese bloque confirmados más abajo. No había cambios ajenos concurrentes; todo el desarrollo y pruebas permanecen exclusivamente en cloud linux400. La autorización vigente cubre push normal de bloques verificados, sin merge/tag/release/deploy.

Se implementó el contrato [D05A](../architecture/D05A-data-areas.md): objeto privado `*DTAARA`, CHAR ASCII imprimible de longitud fija 1–2000 bytes, creación, actualización por rango con padding, display/retrieve estructurados, autoridades por biblioteca/objeto y journal de catálogo. Rangos, overflow, truncamiento, Unicode/control, tipos y parámetros no soportados se rechazan antes de modificar. Cada operación revalida autoridad; USE no concede CHANGE. Namespace común evita colisiones con objetos filesystem y archivos PostgreSQL. Payload versionado y validado; corrupción no se convierte en vacío ni se repara mediante CHGDTAARA. RNMOBJ conserva identidad/valor y DLTOBJ exige ALL y confirmación. Metadata schema 12 describe el subconjunto L2 parcial. Nuevo tipo añadido al contrato compartido sin mover índices previos; no se acredita diferenciación kernel del prefijo DTA ni perfil full.

Siete unit tests nuevos cubren formato/bounds/padding, corrupción y entradas inválidas, persistencia, autoridades/revocación y rename/delete confirmado. Cierre agrupado: **421 tests Rust**, formato, Clippy userspace/all-targets, build congelado y scanner aprobados. **484 checks nativos**: compilación 24, compiler/TUI/FFI/batch/data-area identity 53, runtime identity nueve, DDS 67, PostgreSQL/clientes/autoridades/catálogo/COBOL/registros/DDS/CALL/crashes 331. La sonda prueba propietarios UID 1001/0, rechazo a otro UID, valor/rangos, fallo sin pérdida y lectura del propietario tras reinicio real; la sonda estructurada PostgreSQL verifica colisiones en ambas direcciones y borrado confirmado.

Evidencia aprobada: `output/validation/cloud-data-areas-complete-check-20261008/`, con logs, SHA de binarios y evidencia de publicación/CI/recuperación del bloque anterior. Se conservan los intentos previos: entorno runtime heredado en una ejecución de tests (repetidos después de quitar sólo variables de ejecución); fixture CLI que esperaba tabla sin pedir respuesta estructurada; lectura tras reinicio con identidad administrativa sin autoridad sobre el objeto privado; y falta de limpieza de la nueva data area en el fixture que espera QTEMP vacío. Se corrigieron fixtures y lifecycle; no se deshabilitaron ni debilitaron assertions ni se concedieron autoridades adicionales. Los cambios de fixture sin cambio de fuente reutilizaron binarios; la corrección de lifecycle recibió nuevo cierre completo. No se modificaron credenciales/red/seguridad/permisos persistentes del entorno.

Límites: CHAR ASCII es sólo el primer subconjunto; quedan tipos restantes/Unicode, CLVAR y ABI tipada, locks explícitos, transacciones conjuntas con SQL, copia/integridad/backup calificados y vistas dedicadas. No se acreditan power-loss ni recuperación de una operación DTAARA incompleta mediante prueba específica de caída: se usa el journal existente y se verifica reinicio ordenado. No se midió nueva cobertura instrumentada. F05, mensajes inquiry/respuesta, spool autenticado/writers y F06–F13 permanecen abiertos; no se acepta A06/G05, full, instalación ni ISO final. No hay decisión de producto que bloquee este subconjunto o la continuación independiente de mensajes.

Preservación: commit local coherente, bundle completo `/workspace/linux400-cloud-data-areas-20261008.bundle`, evidencia `/workspace/linux400-cloud-data-areas-evidence-20261008.tar.gz` y `/workspace/linux400-cloud-data-areas-SHA256SUMS`; se verifican bundle, clone/fsck/hash y posterior push normal/HEAD/CI. Copias previas intactas. Recuperación soportada: `git clone -b wip/local-recovery-2026-10-08 /workspace/linux400-cloud-data-areas-20261008.bundle <checkout-cloud-nuevo>` después de `git bundle verify`. Library sigue sin transferencia confirmada; bundle local no equivale a copia externa. La publicación se registra en evidencia al concluir; CI previa no acredita el nuevo commit.

## Publicación verificada — vistas/controles durables, 2026-10-08

El padre confirmó que la autorización de Andrés cubre la publicación normal de bloques verificados. Se verificaron checkout limpio, remoto previo `5ae1d499` y HEAD local `89d3c6a382199924906a9553ed535a17c8e05236` antes del push normal. GitHub y PR 16 OPEN/draft confirmaron ese mismo SHA. CI `https://github.com/andrescastiglia/linux400/actions/runs/37794654465` completó con success Tests + smoke y Build ISO; no acepta instalación/full. La copia independiente `/workspace/linux400-remote-recovery-check-20261008` recuperó ese commit desde origin y pasó fsck. Bundles y checksums previos intactos. La nota anterior de entrega local queda superada sólo para ese bloque por esta publicación comprobada.

## Continuación cloud — vistas y controles durables TUI/FFI, 2026-10-08

Partida verificada en este entorno exclusivamente: rama `wip/local-recovery-2026-10-08`, HEAD publicado `5ae1d499ac0bde22a4e69f9a34f48a9dff921684`, PR 16 OPEN/draft y remoto coincidente, sin cambios concurrentes ajenos. Se conserva el alcance maestro y los commits anteriores. La publicación anterior y CI success (`37788579988`) no acreditan este bloque nuevo ni aceptación operacional.

WorkManagement autenticada consulta WRKUSRJOB USER(*ALL) con visibilidad autorizada, muestra número durable/JobQ y conserva selección/acciones por identidad (número, UID/perfil, nombre, comando y cola), sin usar PID como referencia. Hold/release/end y WRKJOB comparten la sesión; cada control revalida la identidad y END requiere confirmación. Cancelar conserva el job pendiente; el acuse de fin expresa intención y no simula salida. El filtro recorre los nombres reales de subsistemas, incluidos QBATCHSBS y subsistemas adicionales. WRKJOB obtiene metadata y DSPJOBLOG del servicio, borra caché ante rechazo y no realiza RPC por frame. La pestaña spool indica explícitamente su implementación autenticada pendiente y no lee archivos locales.

La respuesta agrega SUBSYSTEM, COMMAND y STATE conservando las ocho columnas previas. JobView valida número/UID, esquema, duplicados, enum y coherencia estado/PID antes de exponer filas: Held y RunningHeld se distinguen aunque STATUS sea HELD. Un rechazo o protocolo inválido no se transforma en lista vacía exitosa. Wrappers FFI WRKACTJOB/WRKJOB/HLDJOB/RLSJOB/ENDJOB configurados remiten al servicio, guardan CPF/resultados y no buscan registry/PID local. ENDJOB exige CONFIRM(*YES), sólo elimina ese parámetro de confirmación y conserva los demás para validación autoritativa. Error local de parsing limpia el resultado previo y fija CPF0006 sin imprimir una respuesta adicional. Una sesión FFI ya vinculada sigue autenticada aunque se retire la configuración ambiental, incluidos fallos terminales.

Cierre agrupado: **414 tests Rust**, **14 nuevos**, formato y Clippy userspace/all-targets con warnings denegados, build congelado y scanner de stubs aprobados. Integración completa: **473 checks** (compilación 24, compiler/TUI/FFI/batch identity 42, runtime identity nueve, DDS 67, PostgreSQL/clientes/autoridades/catálogo/COBOL/registros/DDS/CALL/crashes 331). Después de corregir el filtro se recompiló TUI, se repitieron los 414 tests y los 42 checks de identidad con sus artefactos finales; componentes y escenarios no afectados se reutilizan. La sonda prueba controles pendientes y cancelación con UID 1001/0, persistencia de sesión FFI, número inexistente y confirmación requerida; las pruebas reales de suspensión/fin del ejecutor permanecen en la suite del manager. No se mide nueva cobertura instrumentada ni se certifica control visual de un proceso suspendido desde la pantalla.

Evidencia aprobada: `output/validation/cloud-job-controls-release-check-20261008/`, con logs, resumen y SHA de artefactos. El intento previo fallido por salida adicional FFI permanece en `output/validation/cloud-job-controls-20261008/`; no se deshabilitaron tests ni se modificaron credenciales/red/seguridad/permisos persistentes. PostgreSQL multi-UID se ejecutó en el contexto aprobado, con contenedores descartables sin datos reales. No se usó otro equipo.

Preservación al cerrar: commit local coherente y bundle completo `/workspace/linux400-cloud-job-controls-20261008.bundle`; evidencia `/workspace/linux400-cloud-job-controls-evidence-20261008.tar.gz`; checksums `/workspace/linux400-cloud-job-controls-SHA256SUMS`. Bundles/evidencias anteriores intactos. Este bloque se entrega listo para subir: no hay nueva publicación remota en esta ejecución; el padre gestiona el siguiente push autorizado y CI. El PR permanece draft/WIP en el HEAD anterior; su CI no cubre el nuevo commit. Recuperación soportada: `git bundle verify` y `git clone -b wip/local-recovery-2026-10-08 /workspace/linux400-cloud-job-controls-20261008.bundle <checkout-cloud-nuevo>`. Una copia local no es almacenamiento externo; Library sigue sin transferencia confirmada.

Continuación independiente: mensajes inquiry/respuesta y data areas autenticadas, spool/writers por número durable, luego ampliar contratos de admisión/job descriptions/classes/cgroups/ejecución larga y reconciliación según D05. Registro PID directo separado, scheduling periódico/timezones y recorridos A05–A07 siguen pendientes. F05 y F06–F13 completos permanecen abiertos; no se aceptan G02/G05, perfil full, instalación ni ISO final desde este bloque dev.

## Continuación cloud — envío batch desde TUI, 2026-10-08

Partida publicada: `41037e5bc2166292dec03c60810d33a29a4b83f9`, PR 16 OPEN/draft. SBMJOB TUI usa ahora la sesión autenticada compartida, sin proceso CLI externo ni USER proporcionado por el formulario. El usuario está fuera del ciclo de foco; CMD vacío exige entrada explícita de CALL PGM(...), JOB y JOBQ son obligatorios. Sólo la respuesta CPF0000 acredita admisión durable. Tras éxito vuelve a la pantalla anterior y conserva el número en el mensaje de sesión. CPF de rechazo mantiene el formulario; error de transporte deja la sesión terminal y no reconecta/reenvía ni ejecuta ruta local. Se corrigió también la salida CLI local no cero que antes se presentaba como job enviado.

Seis unit tests nuevos verifican conexión compartida, omisión de USER incluso ante valor de formulario falsificado, foco/ayuda, campos obligatorios/cancelación, rechazo CPF, transporte terminal y salida CLI fallida. La sonda TUI real envía jobs por UID 1001 y 0 en el contenedor descartable: verifica identidad, número durable, independencia de sesión, cola retenida, desconexión, reinicio y resultado/log del ejecutor. El secreto fixture y programas siguen aislados; sólo las copias temporales de binarios reciben modo ejecutable.

Cierre agrupado: 400 tests Rust, formato, Clippy userspace/all-targets, build congelado y scanner aprobados; 461 checks nativos (compilación 24, compiler/TUI/batch identity 30, runtime identity nueve, DDS 67, PostgreSQL/clientes/autoridades/catálogo/COBOL/registros/DDS/CALL/crashes 331). Evidencia y SHA de artefactos: `output/validation/cloud-submit-tui-20261008/`. Se reutilizan los componentes sin cambios de fuente. No se midió cobertura instrumentada nueva ni se aceptan gates operacionales/full.

Consultas/control TUI y FFI siguen pendientes de migración al número durable; el envío vuelve al menú y no lo confunde con PID del registry histórico. Se conservan límites batch de D05 (CALL, deadline 30 s, recuperación conservadora sin retry), servicios F05 restantes y F06–F13 completos. El cierre conservará nuevo commit, bundle completo y evidencia en `/workspace/linux400-cloud-submit-tui-20261008.bundle`, `/workspace/linux400-cloud-submit-tui-evidence-20261008.tar.gz` y `/workspace/linux400-cloud-submit-tui-SHA256SUMS`, verificará push normal/HEAD del PR y acompañará su CI. Bundles anteriores intactos; Library sin transferencia confirmada.

## Publicación cloud verificada — 2026-10-08

El titular agregó acpaysa como colaborador. La API oficial del mismo executor confirmó `permissions.push: true`; checkout limpio en `41037e5bc2166292dec03c60810d33a29a4b83f9`, remoto todavía en `64ebd917` y ascendencia verificada. El push normal publicó cinco commits sin force ni cambios de credenciales/configuración. PR 16 está OPEN/draft, misma rama y mismo HEAD, e incluye `02dab39`, `f6d4530`, `6bb43c1`, `7e9cfbf`, `41037e5`. Los 403 previos quedan como evidencia histórica, superados por este acceso concedido.

CI de ese HEAD: `https://github.com/andrescastiglia/linux400/actions/runs/37786349057`, completado con success en Tests + smoke y Build ISO; no acredita aceptación instalada/full. Los bundles completos anteriores se conservan y sus checksums fueron revalidados. Library sigue sin transferencia confirmada, pero los commits están respaldados en GitHub. No se atribuye recuperación instalada ni certificación full/operacional. Continuar F05 por bloques verificados, preservando el plan maestro.

## Continuación cloud linux400 — vistas autenticadas, 2026-10-08

Partida: `7e9cfbf1ecce3ea74a7ab6e9d9e9912f29467ab8`. Bloque adicional de consultas F05: WRKUSRJOB filtra por UID autenticado por defecto y acepta USER(*CURRENT|*ALL); *ALL conserva el filtro de autoridad y no otorga acceso. Otros valores USER fallan explícitamente. WRKACTJOB muestra sólo Starting/Running/RunningHeld/Ending; WRKJOB conserva consulta individual y WRKUSRJOB mantiene historial. No se migra TUI/FFI/registry histórico ni se cierra el alcance F05.

Se agregó un unit test de usuario/estado/historial y cuatro checks nativos sobre UID reales. Cierre agrupado: 394 pruebas Rust, formato, Clippy userspace/all-targets, build congelado y scanner aprobados; integración 459 checks (24 compilación, 28 compiler/batch identity, nueve runtime identity, 67 DDS, 331 PostgreSQL). Evidencia y manifest de binarios en `output/validation/cloud-job-views-20261008/`. No se deshabilitan pruebas ni se acepta ningún gate operacional/full.

Preservación Library solicitada: se leyó la skill oficial y se descargaron sus tres helpers actuales completos a un directorio privado. Dos ejecuciones del flujo oficial fallaron antes de preparar uploads: `hosted apps tools/list request failed: network`, tanto en sandbox como en contexto aprobado. No se modificaron credenciales/red/permisos ni se cambió de ruta. No hay IDs Library ni recuperación remota verificada. Los archivos locales anteriores permanecen intactos; no se presume transferencia o restauración automática en otra tarea.

Nuevo bundle completo: `/workspace/linux400-cloud-job-views-20261008.bundle`; evidencia adicional `/workspace/linux400-cloud-job-views-evidence-20261008.tar.gz`; SHA-256 en `/workspace/linux400-cloud-job-views-SHA256SUMS`. Recuperar con `git clone -b wip/local-recovery-2026-10-08 /workspace/linux400-cloud-job-views-20261008.bundle /workspace/linux400-job-views-recovered`, previa transferencia explícita y `git bundle verify`. El cierre verifica historia completa, HEAD y árbol limpio. El push 403 por acpaysa no se reintentó.

Siguen abiertos el contrato batch operacional completo, consultas/pantallas autenticadas restantes, mensajes inquiry/respuesta, data areas, spool/writers y F06–F13. Continuar según D05 y dependencias del plan; todo permanece WIP.

## Continuación cloud linux400 — ejecutor batch autenticado, 2026-10-08

Partida de este bloque: `6bb43c1` sobre los commits locales `02dab39` y `f6d4530`; se conservó el alcance maestro completo. El daemon ahora es dueño del scheduler persistente y despacha CALL nativo mediante sesión autenticada independiente con QTEMP propio, biblioteca/lista restauradas y revalidación de identidad y autoridades de programa/cola/subsistema. El envío no admite USER proporcionado por el cliente ni referencias al QTEMP del submitter. Sólo CMD(CALL PGM(...)) está conectado en esta primera ruta; otros ejecutores se rechazan explícitamente.

Colas y subsistemas gobiernan prioridad/FIFO y cupos reales. HLD/RLSJOBQ, CHGJOBQ(MAXACT), STR/ENDSBS y CHGSBSD(MAXACT) persisten decisiones; ENDSBS detiene nuevos despachos, no termina jobs existentes. HLD/RLSJOB y ENDJOB controlan grupos propiedad del ejecutor con identidad PID/boot/start, conservando el Child sin reap hasta terminar señales/limpieza. STOP se observa antes de marcar hold; fin sólo pasa a ENDED cuando se observa exit/signal. Fallos intentan restaurar control; incertidumbre bloquea despacho. Un panic del worker detiene el dueño para recuperación. Se corrigió además la limpieza de registro fallido para no señalizar un PID después de reap.

WRKJOB/DSPJOBLOG consultan número durable y restringen visibilidad/control por propietario o *ALL de cola. WRKACTJOB/WRKUSRJOB ofrecen la lista de jobs durables autorizados, incluidos terminados. Esquema v2 migra v1, conserva pendientes/resultados y registra intentos inciertos como Interrupted. RCVJOB exige *ALL y CONFIRM(*YES), no hace retry ni certifica ausencia de efectos. Logs privados persistidos; límite explícito de respuesta. La desconexión del submitter no cancela batch.

Las pruebas se desarrollaron con el código: nueve tests de manager/executor, uno de migración v1 y uno de limpieza tras registro fallido. Acreditan procesos Linux reales, resultados/logs/QTEMP, hold/release/end, permisos, cola retenida tras reapertura, revalidación de autoridad, interrupción y worker panic. La sonda Docker verifica UID 1001 y 0, política root lógico → OS nobody, privilegios del programa, envío retenido, desconexión de submitter y reinicio real del daemon antes del despacho. No se cambiaron permisos de artefactos fuente ni configuración permanente.

Evidencia: `output/validation/cloud-batch-release-check-20261008/` conserva formato, Clippy userspace/all-targets, suite Rust, build congelado, scanner, integración nativa y manifest SHA-256 de artefactos. Cierre Rust: 393 tests aprobados (11 nuevos en este bloque); integración CL/C/COBOL 24, compiler/batch identity 24, runtime identity 9, DDS 67 y PostgreSQL con clientes/autoridades/catálogo/COBOL/registros/DDS/CALL/crashes 331: total 455. No se midió cobertura instrumentada nueva. Los logs preliminares y fallos de fixture se conservan en la evidencia adicional; no se deshabilitaron pruebas. PostgreSQL se ejecuta en contexto aprobado fuera del namespace que confunde UID Docker, sin modificar el mapa ni crear cuentas host.

Límites: permanece el deadline CALL de 30 segundos (incluido hold); faltan política de jobs largos, cgroups/classes/job descriptions, admisión/comandos completos, planificación periódica/timezones y reconciliación operacional de descendientes no registrados. Registry PID directo, FFI y pantallas de jobs TUI no se migran ni se certifican por este bloque. Mensajes inquiry/respuesta, data areas, spool autenticado/writers y F06–F13 siguen pendientes conforme al plan. No se acepta D05/G02/G05, perfil full, ISO ni ningún gate operacional desde estos tests dev.

Publicación: el padre autorizó push normal de commits verificados a la misma rama draft WIP. El único intento actual fue rechazado por GitHub con HTTP 403: `Permission to andrescastiglia/linux400.git denied to acpaysa`. No se reintentó, no se modificaron credenciales/red/seguridad ni se buscó eludirlo. Lectura posterior confirmó remoto todavía en `64ebd917fa0c9b46b78a5af0751c3e4dc38691c8`. El ajuste necesario es que la conexión GitHub utilizada por este entorno tenga identidad autorizada con escritura en ese repositorio; debe gestionarlo el usuario/padre. No hubo merge, tag, release, deploy ni publicación de paquetes.

Preservación: commits locales coherentes y bundle completo `/workspace/linux400-cloud-batch-20261008.bundle`; evidencia `/workspace/linux400-cloud-batch-evidence-20261008.tar.gz`. El cierre verifica bundle y SHA-256 y reporta HEAD exacto. Recuperación soportada en otro checkout cloud:

```sh
git bundle verify /workspace/linux400-cloud-batch-20261008.bundle
git clone -b wip/local-recovery-2026-10-08 \
  /workspace/linux400-cloud-batch-20261008.bundle /workspace/linux400-batch-recovered
```

Se conservan también el bundle y evidencia anteriores (`linux400-cloud-continuation-20261008.bundle`, `linux400-cloud-evidence-20261008.tar.gz`). No se afirma que un bundle local se restaure automáticamente en una tarea nueva: el padre debe transferir/verificar estos artefactos. Siguiente bloque: ampliar el contrato batch y vistas autenticadas según D05; continuar servicios F05 independientes (mensajes con respuesta, data areas, spool/writers) respetando dependencias y alcance F06–F13.

## Cierre cloud linux400 — integración y preservación, 2026-10-08

Bloques locales previos: `02dab39` (tandas/ayuda TUI) y `f6d4530` (núcleo durable F05). Se completó además la adaptación de fixtures multiusuario al umask restrictivo: runtime/clientes usan copias temporales readonly ejecutables; la prueba del compilador ajusta sólo copias dentro de su contenedor descartable. Los artefactos fuente siguen en modo 0700. No se modificaron usuarios, credenciales, red ni permisos persistentes.

El primer intento PostgreSQL en sandbox no distinguía UID 1 de 65534: `/proc/self/uid_map` sólo tenía `1000 0 1`. La revisión automática permitió ejecutar la misma prueba descartable fuera de ese namespace. No se cambió el mapa ni se sustituyeron identidades. Esa ejecución encontró la sonda TUI histórica que esperaba revoke con un solo Enter; se adaptó al nuevo modal comprobando que el grant se mantiene antes de confirmar y preservando las aserciones originales sobre el resultado. Se agregó prueba integrada de dos revocaciones, cancelación conjunta y objeto PF reemplazado durante la confirmación.

| Evidencia final | Resultado |
| --- | --- |
| Formato y Clippy userspace; build congelado | Aprobados en bloque F05; Clippy TUI y build de la sonda repetidos tras modificarla. |
| Suite Rust userspace | 382 aprobadas, incluidas 33 unit tests nuevos (14 TUI y 19 scheduler). |
| Compilación real CL/C/COBOL | 24 comprobaciones aprobadas. |
| Identidad del compilador / sesión entre UID | 15 / 9 comprobaciones aprobadas en contenedores aislados. |
| DDS compiler | 67 comprobaciones aprobadas. |
| PostgreSQL, clientes, autoridades, catálogo, COBOL, registros, DDS, CALL y crashes | 331 comprobaciones aprobadas fuera del namespace limitado. Incluye la tanda de autoridades TUI real. |
| Scanner de stubs | Aprobado. |

Total de integración nativa: 446 comprobaciones, consolidadas desde los componentes exitosos. El orquestador inicial falló y no se presenta como un único run exitoso; sus logs y los dos intentos PostgreSQL fallidos se conservan. Informes finales en `output/validation/cloud-integration-20261008/consolidated-summary.json`, reportes JSON por componente y logs. El manifest `native-artifacts.json` identifica los binarios preconstruidos usados por SHA-256, tamaño y modo. No se volvió a compilar código sin cambios salvo variantes de dependencias resueltas por Cargo al construir la sonda.

Reproducción: activar `env.sh`, retirar las cinco variables runtime/root/run/spool como se describe abajo y usar los comandos del checkpoint. La integración completa usa `python3 scripts/test/test_runtime_toolchain.py --bin-dir target/debug --cobol-toolchain-root /workspace/.linux400-env/sysroot --evidence-dir output/validation/<directorio-nuevo>`; requiere un contexto cloud donde el servicio vea los UID Docker distintos. En el sandbox de un solo UID, sólo los cuatro primeros componentes pueden acreditarse allí y el componente `test_runtime_database.py --clients --authorities --catalog --cobol --records --dds --call` debe ejecutarse fuera de ese namespace mediante ejecución aprobada. No recrear cuentas ni cambiar permisos del host para hacerlo.

Publicación remota nueva no ejecutada. Rama WIP preservada en commits locales. Bundle completo previsto en `/workspace/linux400-cloud-continuation-20261008.bundle`; verificar con `git bundle verify` y recuperar en otro checkout cloud con `git clone -b wip/local-recovery-2026-10-08 /workspace/linux400-cloud-continuation-20261008.bundle /workspace/linux400-recovered`. Evidencia separada en `/workspace/linux400-cloud-evidence-20261008.tar.gz`. El cierre del turno verificará bundle, SHA y árbol limpio; el padre gestiona cualquier autorización de publicación.

Siguiente trabajo: integrar el dueño único del scheduler y executor autenticado siguiendo D05; los restantes servicios F05 y F06–F13 se conservan completos. La consola queda ampliada en las tres listas solicitadas, con el ciclo autenticado de perfiles y otras listas aún pendientes. Las pruebas PG/UID acreditan los recorridos citados del runtime; no convierten el núcleo de scheduler en servicio operacional. No se aceptaron D05/G02/G05 ni ningún gate, no se midió cobertura nueva y no se certificaron kernel/ZFS/full, backup consistente, instalación, ISO ni aceptación humana.

## Continuación cloud linux400 — base F05, 2026-10-08

Después del bloque de consola `02dab39`, se implementó `libl400::scheduler` y el contrato parcial [D05](../architecture/D05-durable-scheduler.md). Snapshot versionado y privado con exclusión de dueño, números de job monótonos, contexto persistido, prioridad/FIFO, hold/cancel pendientes y cupos por cola/subsistema. `Starting` se confirma antes del lanzamiento y consume cupo. Reinicio conserva pendientes/resultados y registra intentos inciertos como `Interrupted`; bloquea nuevos despachos hasta reconciliación explícita sin retry. Identidad de proceso: PID + boot ID + start ticks. Errores de persistencia de resultado incierto bloquean la instancia hasta reapertura.

Cierre userspace: 382 pruebas aprobadas, incluidas 19 nuevas del núcleo F05 y 14 nuevas TUI; formato, Clippy de todos los targets userspace, build congelado y scanner de stubs aprobados. Evidencia en `output/validation/cloud-f05-20261008/{scheduler-summary.json,workspace-tests.log,clippy.log,build.log,stubs.log}`. Se conserva también el primer log con una expectativa de recuperación anterior al bloqueo/reconciliación; se corrigió la aserción y pasó la suite completa, sin deshabilitar pruebas.

Docker pudo descargar la imagen PostgreSQL fijada y la imagen Ubuntu de identidad. La integración CL/C/COBOL local aprobó 24 verificaciones. El primer recorrido multiusuario falló porque el fixture compilado/copias de binarios conservó modo 0700 bajo el umask restrictivo cloud; el UID del worker no podía leer el ejecutable fixture. No se cambian permisos de artefactos fuente ni se relaja runtime/autoridades; el siguiente bloque corrige únicamente copias descartables del fixture y repite la integración.

El núcleo scheduler todavía NO está conectado con `SBMJOB`, daemon, CLI/FFI ni TUI. No lanza ni señaliza procesos; hold/end de jobs reclamados se rechaza explícitamente. Pendientes: dueño del store en servicio y executor con identidad autenticada, contexto/QTEMP, controles efectivos de procesos, comandos/colas/subsistemas/job descriptions/classes y reconciliación de workers. También siguen abiertos planificación periódica/timezones/omisiones, inquiry y respuestas, data areas, spool autenticado y writers, F06–F13 e ISO. No se aceptan D05/G02/G05 ni ningún gate desde estas pruebas dev.

## Continuación cloud linux400 — consola, 2026-10-08

Checkout limpio verificado en `64ebd917fa0c9b46b78a5af0751c3e4dc38691c8`, rama `wip/local-recovery-2026-10-08`; `git ls-remote` confirmó el mismo SHA remoto. PR 16 draft WIP es la partida publicada proporcionada por Andrés. La nota histórica de push rechazado abajo quedó superada por esa publicación; no se probó escritura ni se hizo push en esta continuación. No había builds/tests/runtime concurrentes. Docker responde, sin imágenes. Sólo se usó `/workspace/linux400` en este entorno cloud. `.agents` no contiene skills, únicamente workflows de compilación.

Bloque de consola: WRKACTJOB, WRKUSRPRF y DSPOBJAUT capturan las opciones y destinos en orden de fila. Confirmaciones individuales de fin, disable y revoke; cancelación/error/destino cambiado detiene la tanda. Los detalles continúan al cerrar y WRKJOB al volver. Refresh conserva identidad; auto-refresh no borra Opt aún no enviados ni cambia una confirmación. Ayuda y teclas corresponden al modal. El detalle de perfil ahora se presenta en el cuerpo. Rename local rechaza nombres inválidos y destinos existentes.

Validación: formato del workspace y Clippy de todos los targets TUI aprobados; 147 unit tests TUI y 27 tests de integración aprobados, incluidos 14 nuevos. Evidencia en `output/validation/cloud-console-20261008/{summary.json,tests.log,clippy.log}`. Nuevas pruebas de autoridades y perfiles usan objetos locales reales; jobs usan fixtures para navegación y comprueban que un registro ausente impida señalizar. Renderizado de modales/detalles en 80×24 y 132×27. No se acreditan tandas PostgreSQL, separación entre UID, control de procesos vivos, cobertura instrumentada ni perfil full. La validación previa de catálogos/compiladores permanece histórica y no se vuelve a atribuir a esta revisión.

Siguiente bloque: F05, empezando por contrato D05 y persistencia/recuperación del scheduler; conservar F06–F13 y todos los gates abiertos. El backend anterior de jobs todavía no tiene identidad de proceso robusta ni scheduler efectivo. Perfiles todavía utilizan operaciones locales y el ciclo autenticado/special authorities sigue pendiente. La validación previa de las demás partes no se ha repetido sin cambios de fuente.

## Checkpoint de Codex Cloud — 2026-10-08

Se retomó `wip/local-recovery-2026-10-08` en el commit recuperado `335b45a8a75e7dda9f999884fce8245c8f56945d`, conservando el checkout previo y un bundle de sus referencias. La continuación utiliza el checkout real; el lockfile recuperado permite builds congelados y ya no necesita la copia auxiliar preparada para main.

Se reprodujo sin root la falla paralela de CI: pruebas de spool, SQL y PDM compartían cambios de `L400_SPOOL_DIR`/`L400_ROOT`. Los fixtures que cambian configuración global se ejecutan ahora en procesos independientes, con sus aserciones originales. El helper exige que el escenario exacto ejecute una prueba y pase; no convierte un proceso sin pruebas en éxito. La suite general conserva ejecución paralela; no se modificaron permisos, autenticación ni lógica de spool.

WRKLIB y WRKOBJ envían todas las opciones de fila en orden. Continúan al regresar de pantallas hijas, confirman cada mutación, cancelan el resto ante error/cancelación y comprueban la selección original antes de una mutación. La identidad persistente de objetos y bibliotecas locales impide aplicar una opción al reemplazo con el mismo nombre. F5 conserva el destino seleccionado; F1 y el pie de pantalla siguen la entrada y confirmación activa. Los límites existentes de mutación de bibliotecas en el servicio se mantienen explícitos.

| Control en este entorno | Resultado |
| --- | --- |
| Build userspace congelado, formato y Clippy de todo userspace | Aprobados. |
| Suite userspace en serie | 349 pruebas aprobadas; incluye 18 nuevas de catálogo/TUI. |
| Suite unitaria TUI paralela | 133 aprobadas; cinco repeticiones adicionales con ocho hilos. |
| Compilación real mediante servicio autenticado | 24 verificaciones CL/C/COBOL aprobadas, incluido PDM/SEU. |
| Compilador DDS | 67 verificaciones aprobadas. |
| Scanner de stubs silenciosos | Aprobado. |
| Runtime `dev` | Inicio repetible, sesiones, catálogo y reinicio verificados. |

Evidencia en el entorno: `output/validation/cloud-20261008/summary.json`, logs y reportes de compilación/DDS. Las 18 pruebas nuevas operan el catálogo local mediante el contrato público de teclas y pantallas y revisan ambos tamaños de presentación. No certifican la misma tanda contra PostgreSQL ni entre distintos UID.

Docker responde, pero la descarga de la imagen PostgreSQL fijada por el repositorio agotó su timeout y no había imágenes precargadas. No se revalidaron integración PostgreSQL ni separación entre UID, perfil kernel/ZFS, cobertura instrumentada, ISO ni aceptación operacional. La integración nativa CL/C/COBOL no depende de ese contenedor y sí se ejecutó. La copia de archivos sigue sin acreditar backup consistente de PostgreSQL.

El push autorizado fue rechazado por GitHub: el proxy autentica como `acpaysa`, sin escritura sobre el repositorio. La API de PR también devolvió HTTP 403. Los commits y un bundle de continuación se conservan en el entorno; no se consideran subidos ni restaurados en una tarea nueva. La publicación Cloud y la restauración deben verificarse después de resolver el acceso y usar los controles de la interfaz.

### Siguiente bloque

Extender el mismo contrato de opciones múltiples y ayuda a trabajos, perfiles y autoridades. Después continuar F05 (scheduler persistente, colas/subsistemas efectivos, recuperación de jobs, mensajes con respuesta, data areas, spool autenticado y writers), F06/F07 y F08–F13 en el orden del plan completo. Esta entrega no cierra el bloque de consola completo ni ningún gate y no produce la ISO final.

### Reproducción de este checkpoint

```sh
cargo build --locked --workspace --exclude l400-ebpf --lib --bins --examples
cargo fmt --all --check
cargo clippy --locked --workspace --exclude l400-ebpf --all-targets -- -D warnings
cargo test --locked --workspace --exclude l400-ebpf --no-fail-fast -- --test-threads=1
cargo test --locked -p os400-tui --lib -- --test-threads=8
python3 scripts/test/test_service_compilation.py --bin-dir target/debug \
  --cobol-toolchain-root /workspace/.linux400-env/sysroot \
  --evidence output/validation/cloud-20261008/service-compilation.json
python3 scripts/test/test_dds_compiler.py --compiler target/debug/l400-dds \
  --evidence output/validation/cloud-20261008/dds-compiler.json
bash scripts/test/test_no_v1_silent_stubs.sh
```

En Cloud, activar `/workspace/.linux400-env/env.sh` y, antes de las pruebas, retirar `L400_RUNTIME_SOCKET`, `L400_RUNTIME_FD`, `L400_ROOT`, `L400_RUN_DIR` y `L400_SPOOL_DIR` de esa shell para que cada fixture utilice su servicio y datos propios. `start.sh` recrea el servicio autenticado `dev`; PostgreSQL se mantiene sin configurar. El sign-on interactivo sigue usando cuentas Linux/PAM; no se creó una credencial de operador.

## Evidencia histórica conservada

## Estado conservado

El trabajo anterior permanece en el árbol local. Al retomar no había procesos de construcción ni pruebas de Linux/400 activos. No se descartaron modificaciones anteriores.

Último bloque: continuación de PDM/SEU y spool local. PDM permite elegir cada archivo SRC accesible; conserva la selección al actualizar y detiene opciones pendientes si desaparece un miembro. SEU confirma el descarte al recargar o regresar, conserva el salto de línea final y reinicia Undo tras guardar/recargar. Spool consulta primero los atributos persistidos, respeta el directorio prioritario de WRKSPLF y conserva selección por ruta. El visor recarga con F5 y pagina según la altura disponible. La ayuda describe la operación activa; las listas sin Opt muestran selección y cursor.

Por instrucción del usuario, se agruparon cambios y se recompilaron únicamente TUI y sus ejemplos en el target nativo. Runtime, biblioteca, compiladores y eBPF se reutilizaron. Las correcciones detectadas por pruebas, Clippy y revisión visual se validaron incrementalmente. No se generaron nuevos artefactos de cobertura instrumentada.

| Control actual | Resultado |
| --- | --- |
| Formato del workspace y Clippy de TUI | Aprobados. |
| Pruebas de TUI, en serie por uso de entorno compartido | 142 aprobadas: 133 unitarias y nueve de integración/captura. |
| Integración real | 155 verificaciones con runtime nativo preconstruido. |
| Capturas | PDM, SEU, confirmación y spool en 80×24/132×27. |

Evidencia actual: `output/validation/pdm-resume-summary.json`, logs `pdm-resume-*.log` y `pdm-resume-display/`. Las pruebas de spool de este bloque acreditan el backend local y la presentación; no acreditan spool autenticado, writers ni retención operacional. La cobertura histórica siguiente corresponde a la revisión anterior.

El bloque previo validó presentación clásica y teclado de consola: acceso sin credenciales precargadas, F4/F9, banco F13–F24 y navegación con estado. Se eliminaron parámetros de prompting inventados y comandos de historial de demostración.

| Control | Resultado |
| --- | --- |
| Formato y Clippy de TUI | Aprobados. |
| Pruebas de TUI | 126 aprobadas, incluidas capturas completas, campos y navegación. |
| Integración real | 155 verificaciones de clientes, catálogo y autoridades aprobadas. |
| Capturas | Acceso, MAIN 80/132 y prompting renderizados y revisados. |
| Cobertura de líneas de TUI | 57,9%; teclado 100%; acceso 83,8%; subfile 92,7%. |

Evidencia: `output/validation/classic-summary.json`, logs `classic-*.log`, capturas en `classic-display/`. La cobertura selecciona ejecutables actuales y perfiles nuevos; excluye fuentes de ejemplos y pruebas de integración. La creación de recursos para la prueba de apagado fue adelantada para eliminar una carrera con las consultas de cancelación.

El bloque previo conserva su evidencia en `program-calls-summary.json`: CALL CL/C/COBOL en un mismo job y overrides por job/nivel, incluidos retorno con error, QTEMP y transacciones. Registró 310 pruebas Rust, 445 verificaciones de integración y nueve scripts funcionales. La cobertura global histórica de 51,2% requiere recalificación con ejecutables de una misma revisión; no se utiliza para cerrar gates.

## Continuación

El plan completo permanece abierto. Continuar la generalización de opciones múltiples y ayuda específica en las otras listas; PDM/SEU y spool ya tienen los comportamientos parciales documentados en CONSOLE.md. Priorizar después el scheduler persistente y los servicios F05: colas/subsistemas efectivos, recuperación de jobs, mensajes con respuesta, data areas, spool autenticado y writers. Completar las brechas F06/F07: journal operacional, DDS, RPG, archivos COBOL, SQL embebido, módulos, pantallas/reportes y aplicación de aceptación. F08–F13 requieren operación integrada, respaldo, mantenimiento, instalación y calificación. Mantener el alcance funcional completo.

No se generó la ISO final. Su construcción corresponde después de completar y corregir las capacidades requeridas. El smoke de copia de archivos no acredita respaldo consistente del servicio PostgreSQL.

## Artefactos y reproducción

Los binarios nativos están en `target/debug`; los instrumentados históricos, en `target/llvm-cov-target/debug`. Este bloque validó los nativos; los instrumentados necesitan reconstrucción antes de medir fuentes modificadas.

Validación actual sin cobertura adicional:

```sh
cargo test -p os400-tui --no-fail-fast -- --test-threads=1
cargo clippy -p os400-tui --all-targets -- -D warnings
python3 scripts/test/test_runtime_database.py --bin-dir target/debug \
  --clients --authorities --catalog \
  --evidence output/validation/pdm-resume-runtime.json
target/debug/examples/classic_capture output/validation/pdm-resume-display
python3 scripts/test/render_tui_capture.py output/validation/pdm-resume-display
```

Reproducción de la cobertura histórica, sólo cuando corresponda recalificarla:

```sh
python3 scripts/test/test_runtime_toolchain.py \
  --bin-dir target/llvm-cov-target/debug \
  --toolchain-bin-dir target/debug \
  --profile-dir target/llvm-cov-target \
  --cobol-toolchain-root /tmp/linux400-cobol-toolchain/root
python3 scripts/test/report_tui_coverage.py \
  --test-log output/validation/classic-coverage-tests.log \
  --bin-dir target/llvm-cov-target/debug \
  --profile-dir output/validation/classic-profile-raw \
  --output output/validation/classic-coverage.json
```

La instalación GnuCOBOL indicada es temporal; si desaparece, utilizar una instalación equivalente o el compilador del host. PostgreSQL y las pruebas de identidad requieren Docker. No reconstruir artefactos sin cambios de fuente o una necesidad de validación identificada.
