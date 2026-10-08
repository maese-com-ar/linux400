# D05B — Inquiries autenticadas: subconjunto WIP

Estado: núcleo durable, autoridades granulares opt-in y transporte autenticado de envío/listado/respuesta/espera implementados. No acepta A06/G05 ni reemplaza el alcance maestro F05.

## Autoridad

La pregunta histórica CHANGE/ALL versus USE/CHANGE quedó superada por el contrato granular. Es dirección técnica dentro del alcance solicitado; no se atribuye una aprobación nueva de Andrés. IBM distingue agregar mediante OBJOPR+ADD, responder mediante USE+ADD y retirar mediante USE+DLT; su guía propone CHANGE para operadores. Fuente primaria: [IBM Support, Restricting Users to the QSYSOPR Message Queue](https://www.ibm.com/support/pages/restricting-users-qsysopr-message-queue), modificada 2019-12-18, verificada 2026-10-08. No se eludieron los 403 de IBM Docs.

[D03A](D03A-granular-authorities.md) define derechos, precedencia, documento activo versionado, proyección conservadora y migración explícita. Un remitente append-only no tiene lectura/ejecución/update/delete/admin ni respuesta de operador; su proyección coarse es EXCLUDE. CHANGE permite responder sin ALL. Las autoridades legacy se preservan como agregados; no se cambió QSYSOPR ni su política pública. No hay migración automática ni comando remoto de activación. Configuraciones reales requieren autorización separada; pruebas sólo en fixtures sintéticos.

## Transporte disponible

| Comando del servicio | Parámetros / resultado | Autoridad |
| --- | --- | --- |
| SNDPGMMSG | TOMSGQ, MSGTYPE(*INQ), MSG, KEY; devuelve NUMBER/STATE | OBJOPR+ADD |
| DSPMSG | MSGQ, MSGKEY opcional; número, estado, origen histórico, texto/reply | OBJOPR+READ |
| SNDRPY | MSGQ, MSGKEY, RPY, KEY; respuesta única, NUMBER/STATE | USE+ADD |
| L400WAITMSG | MSGQ, MSGKEY, WAIT(0..30); NUMBER/STATE/REPLY de inquiry propia | OBJOPR+ADD vigente **y** UID/perfil del emisor |

L400WAITMSG es una consulta del resultado privado de un envío propio, no RCVMSG ni lectura de MSGQ. No devuelve texto de inquiry, otros registros ni metadata de operadores. Otro UID/perfil, incluso con permiso de lectura/respuesta de la cola, no recibe este canal propio. WAIT(0) devuelve PENDING; espera sin respuesta devuelve TIMEOUT sin borrar ni responder. ANSWERED contiene la decisión persistida y puede consultarse nuevamente sin consumo. No se promete recepción exactamente una vez ni reanudación automática de proceso.

El peer del socket fija UID/GID y Session; cuerpo/env no seleccionan USER/grupos/job. En cada operación/retry/poll se refresca NSS, se confirma perfil/UID original de sesión, se resuelve biblioteca/MSGQ y se revalida biblioteca USE, grant vigente e identidad estable de cola. Una cola reemplazada, corrupta o sin ID persistente falla. Un catálogo con operación pendiente bloquea; revocación, cancelación, desconexión, parada o deadline CALL abortan sin borrar la inquiry. Espera libera locks de catálogo/store entre polls; escritor de catálogo y respuesta de otra sesión pueden progresar. Contención durante espera se reintenta de forma acotada, sin reutilizar un permiso positivo. Deadline del padre no se amplía.

Manager compartido por sesiones y batch; una CALL conserva Session y broker. Un Mutex serializa el Store, sin mantenerlo durante espera. Respuestas del servicio se limitan a MAX_FRAME; DSPMSG demasiado grande exige MSGKEY, sin truncar ni fingir lista vacía. Metadata schema 13 describe este subconjunto L2 parcial y el canal específico L400WAITMSG. No se añadió RCVMSG/MSGF ni una pantalla dedicada.

## Persistencia, retries y recuperación

`messaging::Store` sigue siendo núcleo confiable, no autenticador por sí mismo. El servicio suministra actor UID/perfil/job derivado de sesión y queue ID persistente después de autorizar. Conserva 64 registros por cola/4096 globales, snapshot de 16 MiB; cuerpo UTF-8 hasta 4096 bytes y reply hasta 2048, sin controles salvo newline/tab. Tokens/key ASCII imprimibles de 1–128 bytes. Capacidad llena rechaza sin evicción automática.

Misma cola/UID/key más mismo perfil/cuerpo conserva número y job original; otra sesión autorizada puede repetir. Contenido/perfil contradictorio falla. Reply es única/inmutable; mismo operador UID/perfil/key/cuerpo admite retry y conserva job de respuesta original. La deduplicación ocurre después de revalidar permisos: no evita una revocación. Se conserva metadata histórica sin adoptar ni relanzar procesos.

Directorio privado 0700, snapshot 0600, dueño del servicio, archivos regulares sin symlinks/hardlinks, JSON acotado/versionado/validado y lease exclusiva. Escritura usa fsync archivo, rename y fsync directorio. Corrupción no se transforma en vacío. Escritura incierta envenena lecturas/retries; reopen valida snapshot, no da reply automática. La prueba del núcleo inyecta fallo después del reemplazo real; no certifica power-loss. Planes de migración y journal se describen en D03A; no se migró un sistema real.

## CL y límites

El backend C de CL conserva SNDPGMMSG simple/posicional y *INFO local. La forma explícita `SNDPGMMSG MSG(...) MSGTYPE(*INQ) TOMSGQ(...) KEY(...) KEYVAR(&NUMBER)` envía por sesión autenticada y copia el número decimal al output opcional. `L400WAITMSG MSGQ(...) MSGKEY(&NUMBER) WAIT(...) RPY(&REPLY) STATE(&STATE)` devuelve reply y PENDING/TIMEOUT/ANSWERED en variables distintas y separadas de las entradas. La variante `l400_command_keywords_silent` conserva resultados sin imprimirlos; las inquiries y esperas de CL la usan para copiar/validar antes de exponer salida. KEYVAR/RPY/STATE no se envían como parámetros del servicio. Se limpian antes del request; fallo de copia cambia CPF a CPF0006 sin truncar. Las variables actuales tienen buffer de 1024 bytes: respuestas mayores requieren la ABI C y no se certifica LEN general. KEYVAR decimal es contrato Linux400, no equivalencia binaria IBM i.

SNDRPY/DSPMSG también usan el transporte autenticado. Ausencia de runtime, autoridad insuficiente, parámetros duplicados/desconocidos y outputs inválidos no producen éxito local. Tipos dinámicos/*ESCAPE, RCVMSG general, cola propia de programa y UI dedicada siguen pendientes. El backend LLVM rechaza esta integración explícitamente; no fue calificado. `l400_result_cstring` ofrece UTF-8 terminado en NUL, distingue NULL/ausente/capacidad/buffer inválido y no modifica CPF ni consulta red. Capacidad incluye terminador; bytes requeridos lo excluyen. Rechaza NUL embebido y no escribe resultados parciales. La ABI existente de campos de longitud fija se conserva.

Pendientes completos: MSGF/MSGQ y otros tipos/retención/purge, consumo/ACK, espera y estado operacional en vistas de jobs, recuperación incierta específica del endpoint, gestión de grants granulares, herramientas operacionales de activación de planes durables/rollback, spool/writers, data areas restantes y F06–F13. Kernel/full, instalación, ISO final y gates permanecen abiertos.

## Evidencia

Además de los siete tests del núcleo y siete del contrato puro, el bloque agrega diez tests de autoridad/migración y cinco del servicio. Prueban envío sin lectura/reply, canal propio, respuesta/retries/revocación, espera concurrente, lock liberado, timeout, entradas inválidas y cancelación. Contextos unitarios son fixtures confiables.

La sonda `test_authenticated_messages.py` usa peers reales UID 1001/65534 en contenedor descartable sin red, ACLs offline sintéticas con marcador explícito y únicamente QSYS/FIXMSG. Verifica identidad pese a env falsificado, emisor sin lectura/reply, operador CHANGE, espera concurrente, retry/reply inmutable, reinicio con job nuevo y origen histórico preservado, timeout, revocación durante espera/retries y QSYSOPR byte-idéntico en sus xattrs. La opción `--program-probes` compila y ejecuta aplicaciones CL/C: respuestas UTF-8 en variables/buffers, identidad real, sesión C vinculada pese a cambios de entorno y rechazo CL sin runtime o con UID excluido. No es migración nativa de producción ni aceptación completa CL. Evidencia y cifras vigentes: [resume](../plan/resume.md).

## Consola de operador WIP

DSPMSG dirige a una pantalla dedicada sobre SessionContext/RuntimeSession compartidos. Requiere cola explícita, o formulario sin default; fija biblioteca/cola calificada para evitar que un cambio de contexto redirija una tanda. MSGKEY opcional restringe la vista. Decoder acotado verifica schema, columnas únicas, NULL, IDs/números/estado y capacidad. Opciones 5=detalle y 6=respuesta se procesan en orden: antes de abrir y confirmar, vuelve a DSPMSG por número y compara UID/perfil/job/texto inmutables. Cambios de estado admiten detalle actual; ANSWERED impide preparar o confirmar otra respuesta. El servicio sigue resolviendo queue ID y derechos actuales bajo lock; no se agrega autoridad ni ruta local.

Reply de 1..2048 bytes UTF-8, sin truncar ni convertir mayúsculas, entra como valor quoted y key propia por intento. Vista previa paginable y confirmación separada; outputs no exponen éxito hasta ack válido de número/ANSWERED. Antes de responder se revalida lectura; SNDRPY revalida autoridad propia, incluyendo revocación entre ambos requests. Cache/modal/input/tanda se vacían ante error o identidad cambiada. Falta de ack/transporte se comunica incierta y no reconecta/reenvía automáticamente. F5 revalida detalle/entrada; actualización conserva número. No se afirma borrado retroactivo de contenido ya leído ni revocación instantánea en una pantalla inmóvil.

Doce unit tests nuevos cubren decoder corrupto, múltiples opciones y continuación, cancelación, quoting/identidad, revocaciones de lectura y respuesta, transporte/ack incierto, cambio de origen, concurrencia, capacidad UTF-8, selección, recuperación y ausencia de runtime. Sonda nativa usa sólo QSYS/FIXMSG marcado, UIDs reales y entorno de perfil falsificado: sólo lectura no responde, UI cancelada no escribe, respuesta despierta la espera propia, cambio de queue ID/revocación durante confirmación detienen el envío y una sesión nueva recupera la respuesta tras restart. Capturas reales de TestBackend 80×24 y 132×27 se guardan en evidencia. No es gestión de grants/planes ni migración/activación real; UI de espera en WRKJOB y aceptación completa siguen abiertas.

## Dependencia de la vista de espera de jobs

El origen persistido contiene el token Session de 128 bits. El worker ahora persiste una asociación tipada e inmutable con el número durable del scheduler antes del CALL, bajo identidad/autoridad actuales; [D05](D05-durable-scheduler.md) detalla almacenamiento y recuperación. WRKJOB expone SESSION_ID opcional sujeto a visibilidad y acceso vigente de cola/subsistema; NULL no permite inferir ausencia histórica. PID, nombre, entorno o semejanza textual no son evidencia de la relación. Consultar un job no concede lectura de MSGQ ni el canal privado de otro emisor. La vista de espera permanece pendiente: PENDING del mensaje y correlación histórica no prueban que el proceso esté esperando ahora. Se requiere estado de espera vinculado a la sesión y revalidación de mensaje/cola antes de exponerlo, sin reenvío de envío o respuesta.
