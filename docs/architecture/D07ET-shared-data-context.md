# D07ET — STRSQL, PF/LF y contexto sobre la sesión del caller

**Calificación D07ET:**117 pruebas distintas PASS (7 nuevas); Clippy estricto,
formato focalizado y compilación estática TUI PASS. Recibos locales en
`evidence/d07et-shared-data-context-20261026/qualification.json`.
Sin calificación de formato global ni aceptación instalada.

## Recorrido conectado

La entrada real `execute_request_inner` selecciona `own_services::data_route` y
la ruta RUNSQL SQL deriva al mismo adaptador. STRSQL conserva sus resultados de
columnas dinámicas, texto exacto y NULL; RUNSQL BIND conserva el contrato tipado
anterior. No se exige inventar un esquema BIND para una consulta interactiva.
No se inicia STRSQL instalado ni un servidor en esta calificación.

`Job::with_sql` presta la facade retenida, tanto antes de activar un programa
como durante su residencia. `Session::execute_command` usa la extensión tipada
`CommandDriver`, sin exponer un driver mutable, sustituirlo ni construir otro
STATUS. `BorrowedJob` valida Owner, binding físico, dialecto y salud antes y
después del handoff interno. Un Session marcado como activo no puede obtener
otra facade a través de un Job desacoplado. Ningún resultado incierto permite
reconstrucción, reconexión, replay o adopción desde otro job.

El puerto `JobSession::shared_command` es interno, no serializable ni un endpoint
nuevo. Su implementación PostgreSQL llama el orquestador de comandos existente
sobre **ese mismo Job/client**. Se conserva el backend actual tras el puerto D1;
esto no implementa Db2 ni autoriza reemplazarlo por PostgreSQL como objetivo.
Providers sin esta extensión rechazan antes de enviar; no hay fallback a otra
sesión, al almacén local ni a un resultado vacío.

Se conectan los comandos existentes CRTPF/CRTLF, DSPPFM/DSPFFD/DSPFD/DSPDBR,
WRTPFM/ADDPFM/CLRPFM y L400RCD/OVRDBF/DLTOVR/DSPOVR. Reutilizan su parser,
resolución, autoridades y backend. No se amplía la gramática de registros ni se
agregan operaciones de journal, restore, autoridad o recuperación. La arbitraje
lectura/escritura del catálogo conserva el contrato anterior; STRSQL no retiene
ese lock mientras espera al motor. Resultados excesivos se rechazan completos
con CPF9898 e indicación de revisar efectos, sin volver a enviar la operación.

## Transacción, cursores y archivos

Caller y callee conservan la misma definición local de compromiso. Cualquiera
puede pedir controles explícitos; RETURN no confirma, revierte ni cierra nada.
STRSQL puede contener instrucciones explícitas de transacción, y el adaptador
no las reescribe ni infiere su efecto mediante un lexer SQL incompleto.

El acuse registra el estado efectivo y los aliases SQL todavía vivos en el
scope original. Después de una operación Active, el backend consulta
`pg_catalog.pg_cursors` mediante la misma conexión. El ledger filtra sólo sus
portales previamente registrados, nunca adopta otros. Así COMMIT; BEGIN puede
terminar Active y aun invalidar los cursores anteriores; también se observan
cierres explícitos y efectos de savepoints. Idle invalida WITHOUT HOLD; Failed
conserva el diagnóstico y exige el control explícito válido. Si no puede observar
estado/portales después del envío, el efecto queda incierto y la salud se
cuarentena; no se consulta otra conexión de trabajo ni se repite el comando.
Las consultas administrativas de metadata de transacción ya existentes no se
convierten en una segunda sesión SQL del caller.

La facade retira sólo metadata de handles que el motor ya cerró. Conserva su
Owner, generación, contador monotónico, planes y límite de64. Los aliases del
cliente no adoptan los handles nativos. Los handles de registros siguen en el
Job PostgreSQL existente, fijados a archivo/OBJID/miembro/modo al OPEN. Su token
transaccional de bloqueo y comprobación de versión originales impiden reutilizar
un current-record lock de otra transacción; COMMIT no reabre ni reasigna el
handle. No se promete SHARE/OPNSCOPE ni un ODP general de IBM i.

SQLSTATE/origen/efecto reportados se conservan. Un error de comandos cuyo backend
no acredita una fase anterior al envío se trata conservadoramente como incierto;
no se inventa NotSent a partir de su mensaje. No hay compensación ni promesa de
revertir efectos anteriores a revocación A3. ABI2 y el contrato ABI3 no cambian.

## Contexto de biblioteca

CHGCURLIB/CHGLIBL/ADDLIBLE/RMVLIBLE preparan y validan el contexto con las mismas
autoridades USE y reglas de nombres existentes antes de mutarlo. El contexto
retenido y la biblioteca del transport se cambian juntos; se rechaza un cambio
si el préstamo ya es incierto o pertenece a otro Owner. DSPLIBL consulta la
metadata existente. No se emiten instrucciones SQL de limpieza al cambiarla.

Las operaciones siguientes toman el contexto TLS del caller para *CURLIB/*LIBL,
y el motor aplica su search_path existente al enviar la siguiente instrucción.
Los portales y handles abiertos siguen fijados a los objetos originales; no se
reinterpretan con la biblioteca nueva. Un nombre inválido o una biblioteca sin
USE no cambia el contexto ni envía SQL. Esto no introduce autoridad adoptada.

## Referencia y pruebas

Se conserva la correspondencia primaria IBM ya leída y citada en
[D07ED](D07ED-borrowed-caller-resources.md): ACTGRP(*CALLER), préstamo explícito
de recursos y compromiso compartido; compartir grupo por sí solo no comparte
ODP. El contrato local de scopes sigue siendo acotado, no ABI/ILE IBM general.

Los fixtures usan Session, Server, host/admisión y parser de comandos reales;
el puerto SQL y las tablas PF/LF son **sintéticos en memoria**. El recorrido
crea PF y LF, escribe valores exactos, consulta la vista, intercala SQL dinámico
y una entrada Rust propia, comparte COMMIT del callee y mantiene un solo STATUS.
Otros casos prueban cambio de biblioteca antes/durante residencia, denegación
sin mutación, cursores externos/nativos tras un ciclo transaccional, SQLSTATE
Failed/ROLLBACK, acuse ajeno/perdido, aislamiento entre jobs, ruta desacoplada y
límite de respuesta. El ledger se prueba también con portales de dos scopes y
portales ajenos, sin operaciones de cierre. La regresión nativa C/RPG-FREE1/
IS INITIAL COBOL del embedding se ejecuta separadamente con sus compiladores
existentes; no sustituye el puerto sintético por un motor real.

La compilación cubre las llamadas reales del backend y de la entrada instalada;
**no las ejecuta instaladas**. No se prueban pg_cursors, locks PF/LF, DDL ni
atomicidad sobre PostgreSQL real en este bloque. No se arranca STRSQL interactivo,
serve_connection, Worker/CALL o JobSession instalados, sockets/espera humana,
F09/journal/historial/recovery, motor Db2, ISO/full/ARM64/musl/XML ni seguridad
del host. El aviso libxml212/209 sigue sin convertir XML en un gate aprobado.

## Camino de la preliminar al cierre de este bloque

| Clase | Estado real y siguiente insumo |
| --- | --- |
| Código de este recorrido | Conectados fuente/CLI → artefactos propios C/RPG/COBOL ABI3 → revisión/admisión → registro/residencia → Scope → SQL y DSPF/DSPF1 → respuesta; STRSQL/PF/LF/contexto ya no quedan fuera de la facade. Los puntos instalados están escritos/compilados; aceptación integrada no ejecutada. |
| Provisión de builds revisados | El embedding requiere suministrar el set concreto de builds y revisiones de despliegue. El binario genérico no tiene un archivo/flag que emita Approval. Presets de fixtures no son un set instalado. Bootstrap/definiciones CALL/L400BNDSRV y entradas resource3 necesitan provisión revisada instalada. |
| Código general todavía parcial | RPG/DDS/ABI/ILE fuera de los subconjuntos explícitos; el I/O RPG `L400TXT1`/memoria no es un binding persistente PF/LF ABI3 por tener ahora comandos compartidos. Ciclos operativos completos de mantenimiento PTF, journal/recuperación y otras brechas del inventario original siguen parciales. No se desarrollan por inferencia en este cierre. |
| Motor objetivo | D1/puertos no son un driver Db2. Faltan SDK/headers/libdb2, hash y LI/LA/notices del paquete exacto, API completa y plataforma soportada; después implementación y aceptación reales. Véase [insumos Db2](../plan/db2-driver-prerequisites-20261024.md). No descarga, licencia, conexión ni motor nuevo aquí. |
| Instalación/aceptación | Falta ejecutar el circuito instalado con dataset sintético autorizado, bootstrap/provisión, SQL/PF/LF y pantallas reales, luego rootfs/ISO, persistencia/reinicio, ARM64/full y controles físicos. Código existente sin esa aceptación no es código ausente, ni los fixtures la reemplazan. F09 sigue detenido y no se reconstruye el ensayo denegado. |

SLS/TIMI siguen excluidos; Code for IBM i/TN5250, futuros diferidos. No se inicia
otro frente, una instalación o una aceptación por este inventario.
