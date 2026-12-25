## 2026-12-23 · Hitos de integración H0–H11

[Implementación y criterios de aceptación](integracion-20261223.md). La primera
entrega reúne desarrollo, aplicación multiusuario y operación recuperable.
Incluye todos los perfiles, recuperación en otra máquina y mantenimiento
firmado con interrupción y vuelta atrás. Se conservan las familias R y los
escenarios A del plan maestro. Los controles de componente son avances parciales.
El [corte del 25 de diciembre](integracion-20261225.md) identifica el primer
par de medios con mediciones N03 y N04 verificadas sobre la misma revisión.

## 2026-11-13 — corrections after failed global lot47 review

Rust **077db2167247911229984c080c0b8a58f5ff0a4b**: **120 distinct PASS**
(48 private-PG fixture cases, including2 previously labeled scheduling injections;
72 noSQL/abstract), lib check, strict lib/tests Clippy and format PASS. Four expected
red failures preserve immediate-health defect; later public reuse already rejected.
Both administrative BEGIN constructors now fence fatal errors immediately, preserve
native causes and keep known23505 recoverable. Actual serve_connection retains both
request/close errors in a typed wrapper. Threaded marker final1 is distinguished from
separate wire0→1. [Exact scope, evidence and remaining gates](global-review-fixes-20261113.md).
Frozen a1233b79 remains intact and has NO global LGTM. New documentary candidate
requires its own final complete-lot review receipt. RetainOnly/NotRecorded/NotAttested;
Ended/retire/wire/global cleanup closed. SameCloud recovery is not external backup.
No push/Space/CI/protection retry; historical4bb1f7e remains uncertain and untouched.

## D03/D05/F05 — dispatch SQL batch real, 12/11/2026 (parcial)

[Contrato y corte candidato](sql-batch-dispatch-20261112.md): Rusta3f3e51 prueba
SBMJOB→hilo real→CLJOB1/RUNSQL→cierre→Control/WRKJOB→join/settlement,113 casos
PASS y LGTM acotado. AdmisiónCL explícita y latch de entrada real corrigen dos
fallos; sin resultado Child conservaInterrupted en vezdeLaunchError inventado.
TCPfuera del loaderUnix no se habilita para fabricar aceptación de timeout.
Dos plazos por transporte puro siguen pendientes; resultados process-free tipados,
G05/A05 y cierre global pendientes. RetainOnly, Ended/retiro/wire cerrados.

## D03/D05/F05 — SQL close real y consumidor lifecycle, 12/11/2026 (parcial)

[Contrato y evidencia](sql-lifecycle-timeouts-20261112.md): Rust800249f0 conecta
cierre real del root batch con Session/Control/WRKJOB,88 pruebas distintas PASS,
Clippy/check/formato y LGTM acotado. Dos ramas timeout ejecutadas mediante inyección
controlada de planificación con recursos PG reales; sus causas de transporte puro
siguen pendientes. No aceptación de dispatch SQL threaded/global, backend/TX desde
join, Ended/retiro/wire/cleanup. RetainOnly continúa. Este avance actualiza el
preparado histórico siguiente sin eliminar su evidencia ni promover gates completos.

## D03/D05/F05 — PostgreSQL Original/close, 12/11/2026 (preparado, no aceptado)

[Contrato pendiente y fixture real](postgres-original-lifetime-preparation-20261112.md):
Database/Job/driver aún no retienen Original; admin necesita guards por fase y
el cierre actual descarta causas/no recoge driver. Sin PostgreSQL binario/imagen
local y con nuevas credenciales excluidas, no se ejecutó SQL ni se modificó
producción. Matriz y condiciones explícitas listas para siguiente incremento;
no nuevo PASS. Migración API sled documentada con ejemplos y consumidores reales,
sin prometer compatibilidad externa. RetainOnly y gates existentes conservados.

## D03/D05/F05 — handles sled escapados con autoridad original, 12/11/2026 (parcial)

[Contrato, migración API y evidencia](sled-handle-original-lifetime-20261112.md):
Db/Tree/Iter reales comparten dueño backend/lease hasta destruirse; observación
exacta de caché valida Original antes de resolución y de latch. Clones rechazan
uso cerrado/ajeno; cierre físico observado en fixtures propios, sin inferir
quiescencia global. Rustdfa7e132dc351ad04eef6ce10e9140b040eabaab:461 pruebas
(19 nuevas/442 regresiones), check/Clippy/formato y LGTM acotado sin P1/P2.
Ruptura API Rust explícita. SQL Database/Job, raw Config offline, nativo/G05/A05,
cleanup/Ended/retiro siguen pendientes. RetainOnly, sólo commits locales.

## D02/D03/D05/F05 — Provisioner y epochs originales, 12/11/2026 (parcial)

[Contrato y evidencia](provisioner-original-authority-20261112.md): administrador y
lector metadata usan Lease original auténtica. Clones reales retienen su lock;
epochs compartidos exigen el mismo Original. Falla posterior al CAS declara efecto
parcial sin rollback/replay. Rust3d54a760d514e7056ddd6e98ab84fedeb595ddd9:442
pruebas distintas PASS (15 nuevas/427 regresiones), check/Clippy/formato y LGTM
independiente acotado. No runtime nativo/SQL/reinicio completo/atomicidad/G05/A05,
cierre global, Ended ni retiro acreditados. RetainOnly continúa; código sólo local.

## D02/D05/F05 — fábrica de embedding y Bound originales, 12/11/2026 (parcial)

[Contrato y evidencia](embedding-original-lifetime-20261112.md): prepare_embedding
verifica el original antes del callback, instala scope auténtico y Bound retiene
lease/Session/proveedor. Error/unwind no reejecutan fábrica en el mismo Job;
publicación de metadata sólo tras validar. Rust3522d4fc2b2cdaf8786121ddbfb3d8bbf2d4b6bf:
427 pruebas distintas PASS (14 nuevas/413 regresiones), check/Clippy/formato y
LGTM independiente acotado. No runtime nativo/admin/epochs/SQL, G05/A05, cierre
global, Ended ni retiro acreditados. RetainOnly continúa; nuevo código sólo local.

## D05/F05 — autoridad original de entrada directa, 12/11/2026 (parcial)

[Contrato y evidencia](direct-resource-lifetime-20261112.md): RunningJob/Active
retienen la lease original hasta destruir recursos; constructores, builders,
préstamos y aceptación verifican esa autoridad. Se conserva teardown local sin
replay tras cerrar el propietario. Rustd1de41be853e0696ae55131166a6e5a9834d2993:
413 pruebas distintas PASS (18 nuevas/395 regresiones), check/Clippy/formato,
LGTM independiente acotado y P2 de provisioning corregido. No cierra G05/A05,
Session/globales, SQL, cleanup controlado, Ended ni retiro. RetainOnly continúa.

## D05/F05 — recurso linked-Rust/noSQL activo, 12/11/2026 (parcial)

[Recurso, defecto y evidencia](active-rust-resource-finish-20261112.md): cierre real
de dos estados Rust invocados, con fallo de uno/dos destructores y reporte consumido
por WRKJOB. Se corrige contención por instancia para unwind ordinario; dev/release
panic=abort no ganan esa garantía. Rust18806c5f74fa6f05faf09370b3d8c4251f7c564c:
395 pruebas distintas PASS (8 nuevas/387 regresiones), check/Clippy/formato y LGTM
independiente acotado. Cierra el slice ordinario activo que faltaba al diagnóstico,
**no G05/A05**, cleanup controlado, Session completa ni Ended. RetainOnly continúa.

## F05/R05 — diagnóstico vivo de cierre, 12/11/2026 (parcial)

[Contrato y evidencia](lifecycle-live-diagnostic-20261112.md): WRKJOB JOB(number)
conecta Child::wait real y el último Resource finish asociado al propietario
original; no deriva hechos desde JobResult/Stage. Al retirarse Control la vista
histórica informa evidencia no disponible. No nuevo ledger ni transición.
Rust2730c08ae7d806fb9ee2e128b0fbac7c6dddfd72:367 pruebas distintas PASS,
11 nuevas y356 regresiones, check/Clippy/formato; revisión independiente acotada.
Esto aporta diagnóstico operativo y evidencia/ausencia explícita de G00/D05.
**No cierra G05/A05**, cleanup controlado, Ended, retiro ni versión
preliminar. La aceptación de cleanup nativo controlado sigue separada y pendiente.

## Reconciliación vigente del plan preliminar — 29/10/2026

[Mapa completo R01–R15/F00–F13/N01–N08/A01–A11](preliminary-reconciliation-20261029.md):
hecho acotado, probado parcial, bloqueado y faltante, con evidencia y condiciones
de cierre separadas. Incluye los límites de LLVM, Db2, contratos IBM y SLS/futuro.
La versión preliminar y sus gates globales siguen abiertos. Esta tanda corrige
un panic de setup/ayuda del depurador SEU con TDD y52 pruebas focalizadas PASS;
no acredita instalación, aceptación humana ni CI remota.

## D05DL — captura, prepublicación y conjunto externo integrados, 27/10/2026

## D05DN — coordinación operacional pura17 — 27/10/2026

Sobre `a9a2f479d314cd980445dd30e382b1177c4976ad`: propuestas conjuntas sobre el
Input existente con snapshot, sesiones, pools y catálogo; preimagen, preparación
pool/sesión conjunta y settlement de recibos. Reductores compartidos con los
métodos reales; no formato nuevo, writer/activación ni recovery/F09.
221 Rust PASS (147 core/nativos, 62 SQL abstracto, 12 TUI; 8 nuevas),
45 controles CLI y Clippy estricto PASS; formato focalizado.
[Contrato](../architecture/D05DN-joint-operational-proposals.md) y
[recibo](d05dn-coordination-evidence-20261027.json) distinguen ejecución sintética/nativa de aceptación instalada.


## D05DM — decisiones operativas puras16/17 — 27/10/2026

Sobre `b51048e3f7464d4d218b6c3a2005f3e4302cc885`: núcleo compartido de admisión,
controles pendientes, vencimiento/reserva y recibos normales de ejecución.
Conectado a métodos reales de Scheduler, probado sólo en memoria/fixtures.
Mantiene gate17, bloqueo incierto, dos fases, permisos y persistencia originales.
No activa backend17 ni ejecuta Scheduler/Manager/writers/recovery/F09.
82 Rust PASS (80 core/2 TUI, 9 nuevas), 45 controles CLI y Clippy estricto PASS;
formato limitado a módulos nuevos y métodos editados.
[Contrato](../architecture/D05DM-pure-operational-state.md) y
[recibo](d05dm-operational-evidence-20261027.json) separan código, pruebas y frontera instalada.


Captura catalogada con *USE/identidad efectiva actual, preflight puro compartido
con el publisher y conjunto externo batch observado completo (bytes y metadata)
quedan coordinados en el mismo paquete/selector. No Session, writers instalados,
recovery o F09. La CLI real permite captura y reemplazo revisado, conserva formatos
anteriores y rechaza drift, faltantes, desconocidos y degradación de alcance.
73 Rust PASS (71 core/2 TUI, 8 nuevas), 45 controles CLI PASS (10 nuevos/35 de
regresión), build y Clippy estricto core/TUI PASS; formato focalizado.
[Contrato y límites](../architecture/D05DL-complete-cohort-prepublication.md), [recibo](d05dl-cohort-evidence-20261027.json) y
[mapa consolidado R01–R15](development-blocks-20261027.md).

El manifiesto3 opcional es necesario para comprometer el inventario/blobs con
los demás componentes; Candidate/logs no cambian de formato. Es un artefacto frío,
no backend vivo17, backup global, restore de grants o prueba de quiescencia.
El siguiente código crítico requiere coordinar estados activos/inciertos con
el runtime; no retirar el gate o crear un dispatcher paralelo. Db2/DDS/PTF y
aceptación instalada conservan sus insumos/exclusiones, separados de código.
Base y 45 piezas/F09/.a.gz/únicos/reserva protegidos; nuevo delta incremental.
Sin hostsecurity, credenciales/SDK/licencias, CI/Oracle, merge/tags/deploy.

## D05DK — validador puro y consumidor17 del componente batch, 27/10/2026

Header y páginas comprometidas comparten ahora decoder/ensamblado con el lector
real. Candidate17 valida los bytes suministrados contra su asociación durable de
job/sesión y el cohort completo, sin filesystem, adopción, replay ni nuevo formato.
65 Rust PASS (63 core/2 TUI), 4 nuevas puras; Clippy estricto core/TUI y
formato focalizado PASS. [Contrato](../architecture/D05DK-committed-batch-sidecar-validation.md) y
[recibo](d05dk-sidecars-evidence-20261027.json). La conexión del lector se compila; no se ejecuta instalada.

No se modifican escritores, publicación ni verificación de páginas no referenciadas;
su código y tests operativos previos se preservan byte a byte. La validación pura
no certifica captura viva, metadata/autoridad ni coordinación durable de archivos
externos. Estas conexiones y el consumidor/mutadores instalados siguen pendientes,
separadas de la lógica de lectura ahora compartida y comprobable sin recuperación.
F09/cinco archivos, base y 44 piezas, .a.gz, únicos y reservas protegidos.
Sin instalación, recuperación, hostsecurity, Db2/SDK, CI, merge o deploy.

## D05DJ — definiciones exactas coordinadas con el cohort, 27/10/2026

El paquete existente incluye opcionalmente payloads JOBD/CLS/routing con sus
referencias exactas. Reusa los validadores y comprueba dependencias/ancestros,
colas/subsistemas y políticas de todos los jobs/cursores antes de seleccionar.
Los bytes de payload se conservan; no se inventan pins ni autoridades. El catálogo
comparte generación/selector durable; no puede omitirse silenciosamente después.
El formato anterior sin catálogo conserva sus bytes/alcance. [Contrato](../architecture/D05DJ-cohort-catalog-coordination.md)
y [recibo](d05dj-catalog-evidence-20261027.json).

61 Rust PASS (59 core/2 TUI), 7 nuevas; 35 controles CLI (10 nuevos/25 de
regresión), build y Clippy estricto core/TUI PASS; formato focalizado. Datos
propios sintéticos, distintos de catálogo
instalado. Los logs externos siguen fuera: su lector incluye historial y checking
de publicación parcial, que no se ejecuta ni se reproduce por otra ruta. Faltan
extracción/publicación instalada con metadata/autoridad, coordinación externa y
consumidor/mutadores17. No se abrió Scheduler ni se activó recovery/F09.
Base y 43 piezas, F09/.a.gz/únicos y reserva de 256 MiB protegidos; un nuevo delta.
Sin instalación, Db2, hostsecurity, CI, merge o deploy.

## D05DI — provisión y selección durable del candidato, 27/10/2026

Paquete propio de generaciones canónicas: state/sessions/pools se validan y
sincronizan antes de cambiar un selector único, con revisión+generación exactas.
El consumidor devuelve el conjunto completo/Registry validado. CLI real new,
replace e inspect; se conserva --cold-candidate. 54 Rust PASS (52 core/2 TUI),
7 nuevas; 12 controles CLI nuevos y 13 regresiones. Clippy estricto core/TUI PASS. [Contrato](../architecture/D05DI-cohort-candidate-provision.md) y
[recibo](d05di-provision-evidence-20261027.json). No journal/recovery, rollback/replay ni reapertura tras error.

Es provisión de candidatos de datos, no instalación o admisión de runtime. El
rechazo de Scheduler17 sigue intacto. Faltan consumidor instalado, mutaciones y
coordinación completa de definiciones/sidecars externos. No se confunde selección
con quiescencia/procedencia/Approval. Base y 42 piezas/F09/.a.gz/únicos protegidos y
un nuevo delta; reservas de 256 MiB/1 GiB. Sin host/Db2/instalación/merge/Actions.

## D05DH — entradas batch calificadas, 27/10/2026

Bootstrap, lifecycle de objetos/routing, controles y presupuestos del recorrido
usan ahora el namespace de su snapshot. Se conserva el spelling de escritores16,
la normalización histórica de controles y la exactitud17. Autoridades y pins
existentes, protección de bootstrap sólo en QSYS; perfiles permanecen en QSYS/NSS.
47 Rust PASS (45 core y 2 TUI), 4 nuevas; Clippy y formato focalizados.
[Contrato](../architecture/D05DH-qualified-batch-entrypoints.md) y [recibo](d05dh-entrypoints-evidence-20261027.json).

Código conectado y validación previa a mutaciones sobre fixtures propios; no se
activó17 ni se ejecutaron publicación/journal/controles/bootstrap instalados.
Falta el protocolo de provisión/selección del cohort17 y coordinación durable de
todos los stores/sidecars. No basta quitar el gate de Scheduler::open. Db2, DDS,
PTF y F09 conservan fronteras e insumos separados. Preservar41 piezas/base/.a.gz/
únicos y el nuevo delta, reservas256MiB/1GiB; sin instalación/merge/Actions.

## D05DG — productor/default JOBD calificado, 27/10/2026

El productor real de JOBD y su lector/contexto/consulta soportan payload local5:
cola permanente calificada con ID obligatorio y clase exacta;1–4 se conservan.
SBMJOB usa ahora el selector de namespace16/17 y pin del default antes de los
checks/admisión existentes. El cálculo de revisión preserva5; no se ejecutó su
publicación por journal ni la rama instalada de SBMJOB. 43 Rust PASS (41 core/2 TUI),
6 nuevas, Clippy y formato focalizados. Datos/archivos propios sintéticos, sin SQL.
[Contrato](../architecture/D05DG-qualified-jobd-producer.md) y [recibo](d05dg-jobd-evidence-20261027.json).

Quedan bootstrap/selección17, routing/creadores no-QSYS y coordinación durable de
sidecars, además de aceptación instalada. No F09/journal/recovery/Worker/CALL o
nuevos permisos/SDK. Preservar40 piezas/base/.a.gz/únicos y el nuevo delta;
no se activa17 ni se acredita ISO/full/ARM64/musl/XML.

## D05DF — configuración calificada compartida, 27/10/2026

Scheduler y Registry comparten ahora los escritores de settings/hold/max y la
validación de targets de presupuesto16/17. Referencias exactas, asociación fijada,
rechazo de incertidumbre y validación integral antes de sustituir el candidato.
El recorrido configuración→consulta autenticada→decoder/render TUI se ejecuta en
fixtures finitos;37 Rust y13 controles CLI PASS,5 pruebas nuevas.
[Contrato](../architecture/D05DF-qualified-configuration-writers.md) y [recibo](d05df-configuration-evidence-20261027.json).

Es desarrollo de código/en proceso; no se activa17, escribe un store instalado o
ejecuta un job. Quedan bootstrap/selección/admisión17 y productores/versionado de
JOBD/routing calificados, más coordinación/activación durable. Db2/SDK, DDS, PTF y
F09 conservan sus insumos/exclusiones. Preservar39 piezas/base/.a.gz/únicos y el
nuevo delta de este corte, reservas256MiB/1GiB; sin instalación/merge/Actions.

## D05DE — consultas y referencias calificadas, 27/10/2026

Conectados los consumidores reales de subsistemas/colas: resolución exacta de
biblioteca/OBJID, autoridades existentes, handlers L400WRKSBS/L400DSPSBS y decoder
más renderizado de consola. Homónimos entre bibliotecas permanecen separados;
legacy16 mantiene QSYS. Routing y dependencias JOBD reconocen esa referencia antigua
sin reescribir sus bytes, digests o identidades, ni refrescar políticas.
[Contrato y frontera](../architecture/D05DE-qualified-registry-consumers.md) y [recibo](d05de-registry-evidence-20261027.json).

26 Rust PASS (24 core/2 TUI),9 nuevos; Clippy y formato focalizados. Catálogo,
handlers y renderizador reales con archivos/autoridades sintéticos en raíz privada;
consola en80/132 columnas sin sockets. Runtime instalado, F09 y motor real NOT_RUN.
Sigue faltando código de escritores/admisión/bootstrap17 y creadores/versionado de
definiciones calificadas; no se activa17 ni se convierte ningún store instalado.
Preservar38 piezas anteriores/base/.a.gz/F09 y el delta de este corte. Db2, DDS,
PTF/trust y aceptación ISO/ARM64/musl conservan sus fronteras e insumos separados.

## D07FI — Context2 COBOL al grafo y embedding, 27/10/2026

Conectado el candidato propio enlazado al proveedor/admisión/Registration y
Host/JobLoan/grafo existentes. SCANSQL y EDITSQL ejecutan cuerpos GnuCOBOL reales
con el mismo caller, locks y TX; callbacks consumen presupuesto y revalidan A3/E2.
Sin otra Session o lookup de símbolos. El constructor unsafe exige revisión exacta
del build/función: metadata/hashes/configuración no crean aprobación ni admisión.
[Contrato y fronteras](../architecture/D07FI-context2-resource-graph.md) y
[recibo](d07fi-context2-evidence-20261027.json).

210 Rust PASS (148 core en un proceso y62 Session SQL/default),9 nuevos. Clippy
estricto core/tests/SQL/all-targets y tipos TUI/default PASS. Cancelación cooperativa,
A3 tardía, presupuesto, caller ajeno y resultado incierto retienen copy-out sin
replay ni rollback implícito. XML conserva su aviso y sigue NOT_RUN.

Este perfil sin parámetros enlazado queda cerrado en código/en proceso; no enlaza
un *MODULE arbitrario, crea trust, instala o ejecuta Worker/CALL. Proveer el set
propio revisado del destino y aceptar el runtime instalado sigue pendiente. La
operación calificada del registro/JOBD/routing/otros sidecars permanece como próximo
frente de código; Db2/SDK, DDS y PTF conservan insumos esenciales separados.
F09/host/futuros intactos. Preservar37 piezas/base/.a.gz y un único delta de este corte.

## D05DD — registro y sidecars coordinados, 27/10/2026

Implementado el candidato frío conjunto state17/sessions/pools: valida referencias,
OBJID, contextos, directorio y membresías antes de producir las tres salidas.
`l400-job-registry --cold-candidate` usa ese mismo código desde stdin; no abre ni
migra stores, activa formato17 o despacha jobs. Conserva IDs/versiones y rechaza
conjuntos inconsistentes; los hashes no conceden autoridad ni prueban quiescencia.
[Contrato](../architecture/D05DD-coordinated-cold-registry.md),
[plan vigente por bloques](development-blocks-20261027.md) y
[recibo de pruebas](d05dd-registry-evidence-20261027.json).

20 pruebas Rust PASS (5 nuevas),13 controles CLI reales PASS, Clippy estricto y
formato focalizado PASS. Documentos/procesos/locks son sintéticos; no motor real.
La regresión974 anterior sigue siendo evidencia histórica, no se suma ni repite.
Quedan escritores/servicios del registro, definiciones JOBD/routing/otros sidecars
y la unión Context2 al embedding revisado con presupuesto/A3E2. Db2 necesita
SDK/términos/API/plataforma verificables; DDS y PTF conservan sus insumos pendientes.
F09/instalación/host no se ejecutaron ni rodearon. Base,36 piezas,.a.gz y únicos
preservados; un único delta nuevo con reconstrucción independiente al cerrar.

## D07DT — imports acíclicos de productores Rust propios,24/10/2026

[D07DT](../architecture/D07DT-borrowed-producer-imports.md) añade descriptor2/ABI
borrowed-imports-v1, entradas nativas tipadas con contexto prestado y perfil1
incluido en el artefacto. Grafo explícito de dependencias fijadas por nombre/ID/
digest/export completo, validado antes de factories; sin ciclos/reentrada,
autoload o globals implícitos. Estado A3/E2 del manager existente, verificación
del grafo en entrada/aceptación y presupuesto cooperativo compartido de trabajo,
llamadas y profundidad durante una invocación. Agotamiento capturado no publica
salidas; revocación retiene también errores privados, efectos anteriores quedan.
Productores Rust compilados propios ejecutan raíz→intermedio→hoja y una ruta
directa a la misma hoja. PASS40 pruebas únicas (9 nuevas/31 regresiones), Clippy
estricto expandido y formato; check TUI en el recibo. No es ABI binaria IBM ni
emisión C/COBOL/RPG de este perfil: esos adaptadores/contextos siguen pendientes.
Registro17 instalado/sidecars, F09/cinco archivos, AUTL y recibos sin cambios;
sin instalación/Worker/CALL, Db2/pools físicos ni futuros diferidos.

## D05DB — registro calificado de jobs, componente en frío, 24/10/2026

[D05DB](../architecture/D05DB-qualified-job-registry.md) añade el codec de estado
calificado biblioteca/nombre+OBJID y conversión explícita16→17 en bytes. Conserva
jobs/resultados, contexto, referencias JOBD/CLS, routing, series, cursores y
presupuestos; mismos nombres en bibliotecas distintas no colisionan. Registro y
consulta exactos comparten decisiones existentes, sin reemplazo de IDs.
El formato16 se lee como QSYS sin escritura/recovery. Sólo se serializa la
conversión con estado sin claims activos o incertidumbre sin reconocer; ese
predicado NO acredita quiescencia física. El caller de estos fixtures aporta
inputs offline propios. El runtime instalado rechaza17 antes de recovery: no
migración instalada, sesiones/pools/logs externos ni dispatcher alternativo.
PASS17 pruebas únicas (5 nuevas/12 regresiones), Clippy estricto, formato y
check TUI; límites en el contrato; F09/cinco archivos intactos, AUTL y
caducidad/cuotas de recibos sin cambios, Db2/pools físicos y futuros fuera.

## D13E — inventario readonly PTF de staging, 24/10/2026

[Contrato y límite](../architecture/D13E-ptf-staging-inventory.md) conecta archives .tar.gz/.tgz del formato D13A/B
con biblioteca y pantalla de inventario. Reutiliza el verificador acotado, conserva
metadatos y muestra integridad de staging sin firma o rechazo explícito. No
extrae/instala payloads ni deduce estado instalado de un log. F6/F7 no lanzan
mantenimiento; D13C intacto.27 pruebas dirigidas PASS; Clippy estricto y formato
PASS. Imports dentro de productores siguen pendientes de
perfil de contexto explícito; no se amplía context:none ni se rodea F09.
ISO/full/ARM64/musl, firmas/instalación, Db2 y pools físicos continúan separados.

## D07DS — imports RPG desde BNDDIR local, 24/10/2026

[Contrato y frontera](../architecture/D07DS-directory-service-imports.md) conecta el consumidor RPG nativo con servicios
propios seleccionados explícitamente por firma completa y directorio fijado.
Valida tabla/registros antes de construir, revalida dependencias antes de entrar y
aceptar respuestas/errores, sin carga automática ni rollback de efectos nativos.
A3/E2 y lifecycle existentes; API con Owner autenticado, sin exponer sesiones.
Cliente compilado consume COBOL y RPG reales bajo fixtures privados.9 pruebas
focalizadas PASS (4 nuevas +5 regresiones), Clippy estricto/formato/TUI check PASS. Imports de
productores, dependencias binarias generales e integración instalada siguen
pendientes; no se ejecuta ni reformula F09/Worker/CALL. Aceptación ISO/ARM64/musl,
Db2, pools físicos y funcionalidades futuras conservan sus límites.

## D07DR — loader local COBOL/RPG y bindings SRVIMG, 24/10/2026

[Contrato y límites](../architecture/D07DR-managed-service-images.md) completa construcción/carga de artefactos propios
COBOL/RPG con ABI C, firmas completas y revisión explícita de procedencia y runtime
residente, sin autenticar por hash. Estado A3/E2, scope libcob y disposición
explícitos; cierre gestionado lógico con código residente hasta salir el proceso.
CRTSRVPGM/DSPSRVPGM y BNDDIR reconocen SRVIMG como datos y fijan imagen/paquete/
contrato sin activar código ni adoptar runtime (CMD101).82 pruebas únicas PASS; Clippy
estricto y formato de archivos afectados PASS. Fixtures compilan y
consumen procedimientos nativos propios; integración instalada y loader operativo
siguen pendientes. F09/Worker/CALL y sus cinco archivos intactos; Db2, pools
físicos, ISO/full/ARM64 y XML sin calificar. Futuros diferidos sin cambios.

## D07DQ — loader C local en proceso, 24/10/2026

[Contrato y frontera](../architecture/D07DQ-local-c-image-loader.md) añade carga real de imágenes C propias freestanding,
con recibo revisado por el host, integridad y firmas completas, estado privado
por job/versión, disposición y descarga explícitas. A3/E2 existentes; no autentica
por hash ni carga recibos externos automáticamente. Rechaza dependencias/imports,
init/fini, TLS, IFUNC y relocaciones dinámicas.69 pruebas únicas PASS en fixtures
propios; no equivale a aceptación instalada. Loader COBOL/RPG y conexión de
imagen con comandos/catálogo/BNDDIR siguen como código pendiente; no hay dispatcher
alternativo ni ejecución de F09/Worker/CALL. Otros bloqueos y futuros sin cambios.

## D07DP — paquetes SRVPGM COBOL/RPG y BNDDIR local, 24/10/2026

[Contrato y límites](../architecture/D07DP-language-service-packages-bnddir.md) completa los modos de construcción de servicios COBOL
libres y RPG del subconjunto nativo, con recetas de estado/firmas exactas y hashes.
CRTSRVPGM/DSPSRVPGM admiten sus paquetes; CRTBNDDIR/DSPBNDDIR y L400BNDSRV fijan y
revalidan referencias, OBJID, artefactos y contratos. El directorio es un *FILE/BNDDIR
local inmutable, no ABI/BNDDIR IBM general. CMD100; A3/E2 intactos.
Los fixtures consumen los objetos propios exactos preenlazados; no cargan bytes
del catálogo. Loader, imports generales y activación instalada siguen pendientes;
no se ejecutan F09, Worker/CALL, Db2 ni pools físicos. Aceptación ISO/full/ARM64
separada; funcionalidades futuras diferidas.

## D07DO — paquete SRVPGM C y catálogo local, 24/10/2026

[Paquete local](../architecture/D07DO-service-package.md) añade `c400c --srvpgm`, declaración C forzada y exigencia
de símbolos en enlace parcial. Produce un `*FILE/SRVPKG` no ejecutable, con
receta/hashes y contrato completo; CRTSRVPGM lo convierte en servicio privado
nuevo, DSPSRVPGM lo consulta y L400BNDSRV valida el contrato fijado por digest.
El fixture consume ese paquete con entradas C ya enlazadas y binder A3/E2 real;
ningún módulo del catálogo se carga ni ejecuta. CMD99, autoridades y publicación
normal existentes, sin reemplazo ni nueva recuperación/historia.
Modos SRVPGM COBOL/RPG, BNDDIR, loader e integración instalada siguen ausentes.
No ABI IBM general ni aceptación ISO/full; F09/Worker-CALL, Db2 y pools físicos
intactos. Las funcionalidades futuras siguen diferidas.

## D07DN — consumidor RPG nativo DCL-PR, 24/10/2026

[Imports RPG](../architecture/D07DN-rpg-service-client.md) completa productor y consumidor RPG compilados sobre el
binder A3/E2: prototipos escalares explícitos, llamadas desde cuerpo/procedimientos,
retornos tipados/void y copy-out conjunto bajo guard final. Referencias externas
usan snapshots; aliases de salida se rechazan antes de despachar. No AST ni
loader. El consumidor real verifica estado por job y errores/revocación sin
revertir efectos previos del productor ni copiar respuestas rechazadas.
El subconjunto DCL-PR queda implementado; modos/comandos SRVPGM, empaquetado y
loader siguen ausentes. No RPG/ABI IBM general ni aceptación instalada. F09,
Worker-CALL, Db2 y pools físicos intactos; funcionalidades futuras diferidas.

## D07DM — procedimientos RPG nativos de servicio local, 24/10/2026

[Exports RPG](../architecture/D07DM-rpg-service-adapter.md) genera entradas directas de procedimientos y sus firmas,
con globales privados por job/versión y locales nuevos por llamada. VALUE/CONST
son entradas; referencias escalares usan COPY_IN_OUT independiente, sin alias
externos. CHAR/PACKED/IND/INT16 y retornos tipados/void se validan exactamente.
Consumidor C compilado y consumidor Rust llaman los procedimientos RPG reales
mediante el binder A3/E2; revocación tardía bloquea copy-out/diagnóstico, sin
revertir efectos nativos. No AST ni invocador de globales del main como export.
D07DN añade imports/consumidor RPG local DCL-PR; modos SRVPGM/comandos y loader
siguen sin implementar. No ABI IBM general ni aceptación instalada/ISO/ARM64/Alpine.
F09/Worker-CALL, Db2 y pools físicos intactos. Features futuras siguen diferidas.

# Linux/400: plan maestro de implementación waterfall

Fecha de línea base: 2026-10-02; revisión de alcance vigente: 2026-10-23. Los gates de este plan aún no están certificados.

Decisión vigente de Andrés (23/10/2026, Sentinel_cbb31a827b7c819195c11dc670d389eb: «guardalo como un feature futura»): **R16/R17 y A12/A13 quedan diferidos**, fuera del alcance y criterio de cierre de la versión actual. Se conserva la intención futura del **100% de Code for IBM i oficial** y **TN5250 TCP/IP real sin winax/SNA/APPC** en el [backlog futuro](future-client-features.md), con su análisis y referencias. No se desarrolla esa ampliación ahora.

PostgreSQL es el backend actual. Db2 Community queda como objetivo pendiente conforme a la instrucción vigente, sin suponer opcionalidad a partir de [D04D histórico](../architecture/D04D-db2-optional.md). El R16 futuro requeriría además contratos de Db2 **for i** consumidos por la extensión; ni PostgreSQL ni Db2 Community/LUW los satisfacen automáticamente. Esa interoperabilidad queda fuera de la versión actual.

## D07DC — reportes RPG nativos,24/10/2026

[Perfil nativo RPG PRTF](../architecture/native-rpg-reports.md) completa productor `rpg400c`, configuración
PRTFPGM2, main generado, traslado de SRC autorizado y metadata CMD97.
Reutiliza PRTF/catalogación/autoridades y spool existentes. El subconjunto free
puro calcula una cabecera DS opcional y una lista ordenada explícita de DS detalle;
no implementa WRITE dinámico, SQL/I/O de archivos, RPG general ni ABI ILE.
La configuración y PARMVAR deben coincidir; RESULTVAR no se combina con reportes.
El main recibe clave y parámetros tipados y sólo usa el canal heredado del job.
C/COBOL mantienen el esquema PRTFPGM1. Fixture nativo en proceso:4filas/2páginas,
NETSUM exacto9007199254740992.20/QTYSUM10; argumentos1.25/3 producen3.82/12.
Entradas inválidas/desbordamiento no admiten spool. Main ELF compilado e
inspeccionado, nunca ejecutado. Worker/CALL, aceptación instalada, ISO/ARM64/Alpine,
Db2 e integración transaccional SQL/PF/spool siguen pendientes; F09 intacto.

## D07DJ — exports y binder estático local, 24/10/2026

[Binder local](../architecture/D07DJ-static-service-binder.md) conecta manifiesto/artefacto autorizado, firma completa de import/export,
resolución explícita y parámetros formales VALUE/COPY_OUT/COPY_IN_OUT al Manager
A3/E2 residente. Valida tipos exactos y salida/retorno conjuntos; versiones
registradas del mismo provider coexisten sin adoptar estado. Consumidor nativo
Rust POST/READ real bajo fixtures, no un wrapper del main/global API RPG.
No carga ni ejecuta bytes del catálogo: payload completo debe coincidir con el
registro estático del host, sin atestación por hash. No ABI IBM ni adaptadores
multilenguaje/loader ELF generales; esos siguen siendo desarrollo ausente.
F09/Worker-CALL instalados, Db2 y pools físicos intactos; aceptación real aparte.
PASS focalizado: 11 pruebas nuevas del binder y regresión de las20 de residencia;
Clippy estricto de biblioteca y compilación TUI, sin aceptación instalada.

## D07DK — adaptador C de servicios, 24/10/2026

[Adaptador C](../architecture/D07DK-c-service-adapter.md) conecta productor y consumidor C reales con firmas/binder y A3/E2:
headers generados, spans formales canónicos, estado residente privado y un guard
final de autoridad antes de escribir bytes/longitudes C. No carga código del catálogo.
POST/READ nativos comparten total/contador por job; ECHO transporta decimal exacto
mayor que2^53 e indicador. Errores de contrato/capacidad/solapamiento/metadata nativa
rechazados sin copy-out ni reversión de efectos previos. Feature de fixture explícita.
PASS:8pruebas nuevas +31regresiones (39); generador ignored, no contado como producto.
En el corte D07DK faltaban COBOL/RPG de servicio; D07DL/D07DM añaden sus
productores/adaptadores locales, sin afirmar ABI IBM general. Loader/CRTSRVPGM/BNDDIR e integración instalada aún pendientes; F09 intacto.

## D07DL — servicios COBOL nativos y libcob explícita, 24/10/2026

[Adaptador COBOL](../architecture/D07DL-cobol-service-adapter.md) genera copybooks/shims formales, conserva firma completa y estado
L400TXT1 privado y conecta consumidor/procedimientos GnuCOBOL reales al binder A3/E2.
Runtime propio del hilo: init/tidy explícitos, módulos distintos anidados, sin
reentrada al mismo, tidy sólo tras disponer todas las instancias/calls; registros
viejos no adoptan otro ciclo. Sin init/cleanup nativos en Drop ni loader del catálogo.
Dos jobs y dos ciclos reales; revocación y VALUE alterado rechazan frame completo,
con efectos previos conservados.6tests nuevos +39regresiones PASS (45);2generadores
ignored. Modelos de lifecycle separados del escenario nativo. Aviso libxml212/209
conservado; XML sin validar. CHAR>255/contextos no soportados se rechazan.
Pendientes: RPG de servicio; modos SRVPGM c400c/cob400c, registro/paquetes/comandos,
loader operacional e integración instalada F09. No ABI IBM/ISO/full/ARM64/musl.

## 1. Objetivo y criterio de producto terminado

Construir una distribución Linux cuyo modo habitual de trabajar sea reconocible para un operador, administrador y programador de AS/400: ingreso al sistema, menús, comandos, bibliotecas, programas, archivos, base de datos, trabajos, mensajes, spool y mantenimiento integrados. La shell queda para desarrollo interno y rescate excepcional. La pantalla verde es una parte de esa experiencia; también deben coincidir sus reglas de operación y sus resultados.

Decisión explícita de Andrés (2026-10-10 14:25 UTC): no se exige compatibilidad binaria ni interoperabilidad IBM como requisito; se priorizan forma de trabajo, look and feel y UX coherentes. El usuario no debe necesitar conocer Linux ni ver sus detalles en flujos normales; los fallos se informan y el diagnóstico técnico queda disponible para administración autorizada. No se requiere ejecutar binarios IBM ni importar aplicaciones sin adaptación. Sí se requiere que una persona familiarizada con AS/400 pueda realizar el trabajo cotidiano con conceptos, nombres, navegación y secuencias conocidas, sin aprender administración Linux para completar los procedimientos soportados.

El producto se considerará logrado cuando pueda instalarse en una máquina vacía y operar una aplicación de negocio multiusuario completa: desarrollarla en CL/RPG/COBOL/C y SQL dentro del ambiente, usar pantallas y reportes definidos por la aplicación, ejecutar cierres batch, administrar permisos, diagnosticar fallos, respaldar, recuperar, actualizar y reiniciar conservando la consistencia de los datos.

### Relación con la documentación anterior

Este documento reemplaza la secuencia de implementación anterior. Conserva su trabajo aprovechable y sus controles de calidad, pero amplía la meta: la antigua V1 de operación básica CL/C es un antecedente y posible hito interno, no la definición de producto terminado. RPG, desarrollo integrado, datos transaccionales y aplicaciones interactivas dejan de ser un backlog indefinido.

[La visión](../KERNEL.md), [el estado del proyecto](../PROJECT.md) y [la matriz de comandos](../COMMAND_MATRIX.md) siguen siendo insumos. Sus divisiones V1/V2 y sus cierres históricos deben conciliarse en F00/F01 con este alcance. No se considera implementada una capacidad por figurar en cualquiera de esos documentos. Esta revisión del plan no certifica pruebas ni modifica el código existente.

## 2. Alcance de la distribución objetivo

### 2.1 Requisitos funcionales obligatorios

Los identificadores siguientes son estables. F01 descompone cada familia en requisitos atómicos, parámetros soportados, errores y pruebas. Ninguna familia puede trasladarse a una versión futura para declarar cumplido este objetivo.

| ID | Capacidad y mínimo exigido | Construcción principal | Aceptación |
| --- | --- | --- | --- |
| R01 | Consola local y remota, sign-on/sign-off, menús del sistema y de aplicaciones, línea de comandos, F4, ayuda contextual, opciones por fila, mensajes y navegación consistente. | F04, F07, F08 | A01, A03, A11 |
| R02 | Objetos tipados, bibliotecas, nombres calificados, búsqueda por `*LIBL`/`*CURLIB`, `QTEMP` privado por job, descripciones, miembros y dependencias. | F04 | A02, A03 |
| R03 | Perfiles, grupos, ownership, autoridades sobre objetos y datos, `*PUBLIC`, listas de autorización, autoridades especiales y auditoría. | F04 | A02, A08 |
| R04 | Comandos CL con un contrato único para consola, TUI y programas; parámetros, defaults, validación, mensajes diagnósticos/de escape y ayuda. | F04, F07 | A03, A06 |
| R05 | Jobs interactivos y batch, subsistemas, job queues, job descriptions/classes, planificación, prioridad, límites, hold/release/end y job logs persistentes. | F05 | A05, A06 |
| R06 | Mensajes de programa y operador, `QSYSOPR`, historial, mensajes que requieren respuesta, data areas y DTAQ persistentes con espera. | F05 | A05, A06 |
| R07 | Base de datos integrada: PF/LF, miembros, DDS, acceso por registro y SQL sobre los mismos datos, tipos exactos, bloqueos, transacciones, journaling y recuperación. | F06 | A04, A09 |
| R08 | Fuentes catalogadas, PDM/SEU o equivalentes con la misma forma de uso, compilación, listados, referencias, depuración y programas/servicios catalogados. | F07 | A03 |
| R09 | CL, RPG, COBOL, C y SQL en subconjuntos útiles y explícitos, llamadas entre lenguajes y acceso uniforme a datos, mensajes y jobs. | F07 | A03, A04 |
| R10 | Archivos de pantalla y de impresora: formularios, subfiles, teclas, validaciones y reportes definidos por programas; no sólo pantallas administrativas fijas. | F07 | A04, A07 |
| R11 | Output queues, spool, writers, retención, consulta, hold/release, impresión/exportación y autorización por trabajo/salida. | F05, F07 | A05, A07 |
| R12 | Operación diaria desde menús/comandos: valores del sistema, almacenamiento, red, servicios, sesiones, recursos, logs y apagado ordenado. | F08 | A01, A05, A11 |
| R13 | Guardar/restaurar objetos, bibliotecas y sistema, copia consistente con actividad controlada, validación, restauración selectiva y recuperación en otra máquina. | F09, F10 | A09 |
| R14 | Mantenimiento firmado, PTFs, dependencias, precheck, aplicación, inventario, migraciones, reversión o recuperación documentada y rescate. | F09, F10 | A10 |
| R15 | Distribución instalable, IPL, persistencia, actualización, soporte, documentación y perfiles `dev`, `degraded`, `full` observables. | F10, F13 | A01, A10, A11 |

### 2.2 Contrato mínimo de lenguajes y aplicaciones

Se preserva el modelo de programación, sin prometer compatibilidad general de fuentes IBM. La lista exacta de sentencias, operaciones, APIs y palabras clave se congela en F01; los elementos no soportados deben diagnosticarse con ubicación y explicación.

| Lenguaje o definición | Mínimo del producto objetivo |
| --- | --- |
| CL | Variables y parámetros tipados, expresiones, condiciones, bucles, procedimientos soportados, `CALL`, ejecución de comandos, `MONMSG`, mensajes, envío batch y acceso a archivos/data areas/DTAQ. |
| RPG | RPG IV en formato libre y un subconjunto fijo documentado; decimales, estructuras, indicadores necesarios, procedimientos, llamadas, `CHAIN`, `SETLL`, `READ`, `READE`, escritura/actualización/borrado, pantallas, reportes y SQL embebido. |
| COBOL | Data Division, registros y decimales exactos, control de flujo, `CALL`, acceso secuencial/indexado, integración con pantallas/reportes y SQL embebido. Evaluar reutilización de un compilador existente antes de escribir otro. |
| C | Toolchain nativo integrado mediante `c400c`, headers y ABI estables del runtime, autoridad de ejecución, acceso a objetos/datos y diagnóstico desde el entorno. |
| SQL | DDL/DML, campos tipados, claves/constraints, joins, filtros, orden, agregación, parámetros, cursores y transacciones; uso interactivo y embebido. |
| DDS | PF/LF con campos, claves compuestas/duplicadas, selección y formatos; DSPF con campos, indicadores, teclas y subfiles; PRTF con formatos, paginación y totales. |
| Modelo de programas | `*PGM`, módulos, `*SRVPGM`, directorios de enlace y firmas; contexto de llamada y ciclo de vida de recursos semejante a activation groups, con las simplificaciones publicadas. |

Un ejemplo trivial que imprime texto no valida un lenguaje. Cada uno debe participar en la aplicación de aceptación y producir errores, mensajes, datos y salida observables desde Linux/400.

### 2.3 Límites y diferencias admitidas

- Linux conserva su kernel, procesos, memoria virtual, drivers y sistema de archivos. No se implementan TIMI, almacenamiento de nivel único ni compatibilidad binaria IBM i.
- No se exige compatibilidad general EBCDIC, protocolos SNA, todo RPG histórico ni todos los comandos/APIs IBM. Encoding, ordenamiento, fechas y conversión de datos tendrán contratos explícitos.
- La referencia operacional es AS/400/IBM i de pantalla verde; IBM i 7.6 documenta la semántica elegida. Las diferencias históricas relevantes se registran por requisito.
- Se exige comportamiento de terminal familiar; un servidor TN5250 compatible con clientes IBM no es condición de cierre. Consola y acceso remoto seguro deben cubrir los mismos procedimientos y teclas.
- Alta disponibilidad entre nodos, particionamiento equivalente a LPAR, cinta/ópticos y periféricos IBM específicos quedan como ampliaciones posteriores. No se posterga la recuperación de un nodo.
- No se requiere DAX/PMEM/CXL, un fork permanente del kernel ni una cuenta de nube. Backup local y operación sin Internet son obligatorios.
- Rutas Linux, ejecutables nativos y motores de terceros pueden sostener el sistema. Deben quedar integrados detrás de los contratos de objetos, jobs, autoridad y comandos.
- Las extensiones Linux/400 se identifican como tales. En particular, el repositorio usa tipos propios `*SAVF` y `*SPLF`; no se presupone que todo tipo o comando propio sea una representación literal del catálogo IBM.

### 2.4 Backlog futuro fuera de la versión actual

La instrucción posterior del usuario difiere ambos features; no cancela la meta
futura ni permite reducir su 100%. Los IDs quedan reservados. No son obligaciones
actuales de F01–F13/G07/G11/G12/G13 ni A01–A11. Antes de retomarlos se decide
versión/arquitectura/seguridad y se actualiza la referencia del cliente.

| ID futuro | Capacidad conservada | Análisis | Aceptación futura |
| --- | --- | --- | --- |
| R16 | 100% de funcionalidad de VS Code con la extensión oficial Code for IBM i contra Linux/400; sin subconjunto o mocks para afirmar aceptación. | [Inventario/pin/brechas](client-compatibility-requirements-20261023.md) | A12, diferida |
| R17 | TN5250 real sobre TCP/IP con cliente interoperable, sin winax/SNA/APPC; distinto de TUI SSH. | [Protocolo/matriz](../architecture/TN5250-requirement-and-gaps.md) | A13, diferida |

## 3. Punto de partida y tratamiento de lo existente

Inspección documental y de código al 2026-10-02, sobre el árbol de trabajo, incluyendo modificaciones locales previas. No es una certificación de ejecución. La evaluación distingue conservar, adaptar y someter a prueba antes de elegir una arquitectura.

| Área / evidencia en el repositorio | Base aprovechable | Brecha que condiciona el plan | Tratamiento |
| --- | --- | --- | --- |
| `libl400/src/object.rs`, `bootstrap.rs`, `storage.rs`, `runtime.rs` | Objetos/xattrs, metadata, bibliotecas, resolución y estado de sesión. | Identidad física por ruta/nombre; `QTEMP` aparece en bootstrap común. Faltan pruebas de aislamiento por job, colisiones por tipo y durabilidad conjunta. | Conservar APIs útiles; rediseñar identidad, contexto y persistencia donde lo exija F02. |
| `l400-ebpf-common/src/lib.rs` | Tipos compartidos, incluidos `*SAVF`, `*MSGQ`, `*SBSD`, `*AUTL` y `*SPLF`. | Reconocer el tipo no implementa su ciclo de vida. Los prefijos de cuatro bytes no deben confundir tipos nuevos. | Mantener contrato `no_std`; versionar y probar todos los consumidores. |
| `auth.rs`, `usrprf.rs`, `audit.rs`, eBPF/loader | Autoridades básicas, manifiesto, perfiles y hooks. | Identidad de sesión, UID y entorno deben converger en una frontera confiable; la cobertura kernel es parcial. | Conservar componentes; completar autenticación, autoridad uniforme y protección de metadata. |
| `db.rs`, `dtaq.rs`, `bdb_native.rs` | PF/LF/miembros/DTAQ y SQL inicial; `sled` por defecto, Berkeley DB opt-in. | `write_rcd` actualiza PF e índices por pasos; `insert_idx`/`setll` no acreditan duplicados/cursores completos; SQL se centra en KEY/DATA. | No congelar el motor por inercia. Probar transacciones, SQL, multiproceso y recuperación en F02. |
| `cgroup.rs`, `bin/sbmjob.rs` | Registros de jobs, ejecución batch y cgroups. | Cambiar metadata de estado no demuestra suspensión, scheduling durable ni recuperación tras caída del scheduler. | Reutilizar adaptadores; completar gestor de trabajos con estados verificables. |
| `cmd.rs`, `ffi_commands.rs`, `bin/l400cmd.rs` | Catálogo, dispatcher y rutas funcionales de objetos. | Persisten rutas no implementadas en autoridad, PF/LF/DTAQ y desarrollo; TUI y FFI no siempre usan el mismo servicio. | Unificar contratos y eliminar divergencias; conservar el rechazo visible de stubs. |
| `cl_compiler/clc`, `c400_compiler` | CL con AST/backends y C nativo catalogado. | Sin frontend RPG/COBOL integrado ni ABI completa entre lenguajes; cobertura CL parcial. | Ampliar después de fijar runtime, datos y ABI; decidir qué compiladores reutilizar. |
| `os400-tui/src/screens` | Sign-on, menús, F4, objetos, jobs, PDM/SEU, SQL y vistas administrativas. | Pantallas existentes no garantizan backend integrado; falta runtime de pantallas de aplicaciones DSPF. | Conservar navegación/componentes y conectarlos al servicio común. |
| `backup.rs`, `ptf.rs`, crates PTF, scripts de runtime/build | Prototipos de backup/PTF, rootfs Alpine, ISO, instalación, migración y soporte. | Contratos de consistencia, destinos, integridad, firma, reversión e instalación requieren calificación. | Reutilizar tras pruebas; resolver base de distribución y empaquetado en F02. |
| `scripts/test`, tests de TUI | Demos y gates útiles para regresión. | `test_l400_backup_restore.sh` prueba `rsync -aX`; algunos smoke TUI sustituyen `l400cmd`; `test_full_profile.sh` incluye comprobaciones estáticas. | Conservar como pruebas de su alcance; añadir aceptación real sin sustitutos. |

Las fases 0 y 1 del plan anterior registraban avances de matriz, stubs visibles, objetos, tipos y library list. Se trasladan como evidencia candidata para F00/F04, no se borran ni se dan por inexistentes. Sus checks no certifican automáticamente los nuevos requisitos.

También se deben conciliar afirmaciones desactualizadas entre [BACKUP_RESTORE.md](../BACKUP_RESTORE.md), [PTF_FORMAT.md](../PTF_FORMAT.md), PROJECT y código: un comando descrito no equivale a un comando ejecutable.

## 4. Método waterfall y gobierno del alcance

### 4.1 Secuencia y gates

Requisitos y diseño se cierran antes de la construcción productiva. F02 admite prototipos acotados para reducir riesgos; no habilita desarrollar funcionalidades con contratos sin decidir. F04–F10 son paquetes de construcción ordenados. Dentro de una fase se puede trabajar en paralelo sobre interfaces congeladas.

| Fase | Resultado exigido | Entrada | Gate de salida / responsable principal |
| --- | --- | --- | --- |
| F00 | Inventario y diagnóstico reproducibles. | Árbol actual. | G00: diagnóstico aceptado / líder técnico y QA. |
| F01 | Requisitos, alcance y experiencia de referencia. | G00. | G01: requisitos fijados / responsable de producto y referente AS/400. |
| F02 | Arquitectura elegida y riesgos estructurales resueltos. | G01. | G02: arquitectura viable / arquitectura, datos, seguridad y plataforma. |
| F03 | Diseño detallado, contratos y plan de pruebas. | G02. | G03: construcción autorizada por diseño / líder técnico y QA. |
| F04 | Núcleo de objetos, seguridad y comandos. | G03. | G04: base operacional / runtime y seguridad. |
| F05 | Jobs, mensajes, DTAQ y spool. | G04. | G05: operación concurrente / runtime y operación. |
| F06 | Base de datos transaccional e integrada. | G05. | G06: datos confiables / responsable de datos y QA. |
| F07 | Lenguajes, herramientas y aplicaciones interactivas. | G06. | G07: desarrollo completo / toolchain y experiencia. |
| F08 | Consola y administración cotidiana completas. | G07. | G08: procedimientos sin shell / experiencia y operación. |
| F09 | Respaldo, recuperación lógica y mantenimiento. | G08. | G09: estado recuperable / plataforma, datos y seguridad. |
| F10 | Distribución, instalación, IPL y rescate. | G09. | G10: sistema instalable / plataforma. |
| F11 | Integración y calificación del sistema. | G10. | G11: candidato técnicamente apto / QA independiente. |
| F12 | Aceptación de usuarios y fidelidad operacional. | G11. | G12: objetivo de producto aceptado / producto y usuarios de referencia. |
| F13 | Publicación y transferencia a operación. | G12. | G13: release soportable / release y operación. |

La dependencia es `G00 → G01 → … → G13`. Cada gate requiere todos los anteriores vigentes. Una corrección que cambie un contrato reabre el primer gate afectado y sus verificaciones dependientes; no se transforma silenciosamente el waterfall en acumulación de features.

### 4.2 Evidencia, responsables y control de cambios

- Cada fase tiene un responsable nominal, revisor técnico y verificador. Los roles pueden compartir personas en un equipo pequeño; el riesgo de autoaceptación debe quedar registrado. La aceptación F12 necesita usuarios externos al desarrollo del flujo.
- Registro mínimo de gate: versión/commit y diff del árbol probado, perfil/hardware, requisitos cubiertos, pruebas y resultados, artefactos, defectos abiertos, decisión, fecha y responsables.
- Estados de fase: pendiente, en ejecución, en verificación, aceptada o reabierta. El estado inicial de todas las fases nuevas es pendiente; no se hereda un porcentaje de avance.
- No cierra un gate con pérdida de datos, escalada de autoridad, inconsistencia transaccional, recuperación fallida o incumplimiento de un requisito obligatorio. Defectos menores sólo con impacto, responsable y fecha de resolución; no pueden ocultar una capacidad ausente.
- Un cambio de alcance registra motivo, requisitos afectados, impacto en datos/ABI/comandos, costo, plazo y gates que deben repetirse. Quitar una familia R01–R15 cambia el objetivo y requiere una decisión explícita de producto.
- F03 construye la WBS estimada por paquete, con esfuerzo optimista/probable/pesimista, capacidad real del equipo y reserva por riesgos. No se fijan fechas confiables antes de resolver motor de datos, compiladores y distribución.
- No usar cantidad de archivos, pantallas o comandos como porcentaje de producto. Medir requisitos aceptados y escenarios completos.

### 4.3 Madurez de funciones y entregas internas

Se conservan L0 `planned`, L1 `stub-visible`, L2 `partial`, L3 `operational`, L4 `ibmi-shaped` y L5 `release-gated` de la matriz actual. L4 significa conformidad con el contrato Linux/400 de referencia elegido, no compatibilidad IBM certificada. L5 debe enlazar evidencia ejecutada; aparecer en un script no basta.

Un comando `stable` debe alcanzar L3. Toda ruta y parámetro del alcance final debe alcanzar L5; un error honesto de «no implementado» mejora L1, pero no satisface un requisito obligatorio. Los parámetros fuera del subconjunto publicado se rechazan antes de modificar estado.

Pueden emitirse imágenes internas después de G05, G07 o G10 para inspección. Se etiquetan como incompletas; sólo G13 constituye el producto objetivo. Las antiguas etiquetas V1/V1.1/V2 no permiten rebajar los gates.

## 5. Decisiones arquitectónicas obligatorias antes de construir

F02 cierra cada decisión en un ADR con alternativas, prueba, selección, consecuencias y migración. Esta tabla define preguntas y restricciones, no da por aprobada la tecnología actual.

| ADR | Decisión y prueba obligatoria |
| --- | --- |
| D01: catálogo y almacenamiento | Identidad `(biblioteca, nombre, tipo)`, atributos/subtipos, nombres y colisiones; `QTEMP` por job; relación catálogo/xattrs/datos; operaciones atómicas de crear, renombrar, copiar y borrar. Definir qué fuente resuelve cada conflicto y cómo se recupera. |
| D02: frontera de ejecución | Servicio dueño del estado y clientes TUI/CL/FFI; IPC autenticado, identidad no falsificable por `L400_USER`, herencia de contexto, concurrencia multiproceso y comportamiento ante caída del servicio. Evitar abrir bases incompatibles desde cada proceso. |
| D03: seguridad efectiva | Correspondencia perfil/UID/grupos, evaluación de autoridad, credenciales, mínimo privilegio y protección de xattrs/contenido frente a acceso Linux directo. `user.l400.objtype` identifica el tipo, pero una etiqueta modificable no es por sí sola un límite de seguridad. |
| D04: motor de datos | Comparar mantener/extender backend actual con integrar un motor transaccional existente. Prototipo: dos jobs actualizan dos PF y sus LF, leen por SQL y registro, sufren caída y recuperan sin divergencia. Medir costo de miembros, RRN, decimales, claves duplicadas, locks, journal y migración. Elegir un motor antes de G02. |
| D05: modelo de jobs | Scheduler, persistencia, estados, límites, mapping a procesos/cgroups, cierre ordenado, recuperación de trabajos pendientes y política para trabajos interrumpidos. No reejecutar automáticamente efectos externos sin contrato de idempotencia. |
| D06: comandos y mensajes | Gramática común de invocaciones y esquema `*CMD`; semántica de CL sobre esos comandos; resultado estructurado, mensajes y pila de llamadas. TUI, FFI y compilador no mantienen implementaciones divergentes. |
| D07: lenguajes y ABI | Reutilizar/adaptar o construir frontends RPG/COBOL; contratos de tipos, decimales, parámetros, errores, binding, servicios y contexto de ejecución. Prototipo CL→RPG/COBOL→runtime con datos y mensaje de error. |
| D08: terminal y archivos externos | Consola local/remota, modelo DSPF/PRTF, subfiles, teclas/ayuda y automatización de terminal; nombres y opciones Linux/400 frente a IBM. Prototipo de formulario y subfile conducidos por un programa. |
| D09: distribución y mantenimiento | Evaluar base Alpine existente, libc/toolchains, init, arquitectura inicial, kernel, eBPF, ZFS y formatos de paquetes. Prototipo mínimo de instalación/arranque/persistencia/recuperación. Inventario de licencias y redistribución de componentes. |
| D10: durabilidad y recuperación | Límites transaccionales entre metadata, DB, jobs y spool; backup consistente, journal, checkpoints, versiones de datos/ABI, migraciones y política de downgrade. No confundir WAL del motor, journal visible y auditoría de seguridad. |

El código de prototipo sólo entra al producto después de pasar los criterios del diseño. Si una prueba esencial falla, se cambia la solución y se repite G02 antes de multiplicar funcionalidades sobre ella.

### Decisiones futuras D11/D12 (diferidas, no gates actuales)

| ID reservado | Decisión cuando se retome el feature futuro |
| --- | --- |
| D11: interoperabilidad Code for IBM i (R16) | Resolver endpoint SSH exec/SFTP/PASE y autoridad frente al perfil interactivo restringido; QSYS/IFS/CCSID, Mapepire/JDBC/servicios Db2 for i, CL/toolchains/diagnósticos y debug. Fijar versión oficial e inventario semántico completo; A12 exige 100% real, no una fachada de respuestas ni un subconjunto. Cambios de acceso/licencias/seguridad requieren aprobación específica. |
| D12: TN5250 TCP/IP (R17) | Definir codec Telnet/TN, modelo de pantalla/campos/AIDs, encodings/capacidades y sesión; interoperar con cliente real y el lanzado por Code for IBM i. TLS/auth/listeners separados de protocolo y sujetos a diseño/aprobación; sin winax/SNA/APPC, SLS/TIMI o rutas equivalentes F09. |

Estas decisiones no autorizan actividad sobre SSH/auth/puertos/licencias ni F09/SLS/TIMI. Véase [prioridad vigente](future-client-features.md).

## 6. Fases de ejecución

Las entradas y responsables de cada fase son los de la tabla anterior. Las pruebas de salida se agregan a la regresión permanente.

### F00 — Auditoría del punto de partida

**Propósito:** establecer qué sirve y qué debe adaptarse o sustituirse.

**Trabajo:**

- Inventariar rutas reales desde comando, TUI, FFI y compilador hasta almacenamiento; incluir binarios/symlinks y operaciones privilegiadas.
- Reconciliar las fases 0/1 anteriores, PROJECT y COMMAND_MATRIX con el árbol actual, preservando las modificaciones locales y su procedencia.
- Ejecutar gates de desarrollo disponibles en entornos aislados. Registrar los bloqueos de host y los fallos preexistentes por separado.
- Clasificar tests como unitarios, integración real, simulados, estáticos o manuales; identificar cuáles verifican efectos y persistencia, no sólo texto/exit code.
- Catalogar formatos persistidos, APIs públicas, datos existentes y requisitos de migración; inventariar dependencias y licencias.

**Entregables:** inventario técnico, matriz de madurez revisada, mapa de datos/interfaces, resultados iniciales y lista de reutilización/adaptación/reemplazo con evidencia.

**G00:** cada familia R01–R15 tiene evidencia o ausencia explícita; ningún cierre previo depende únicamente de documentación, mocks o presencia de tipos. Los riesgos estructurales tienen dueño.

### F01 — Requisitos y especificación de experiencia

**Propósito:** transformar «que apenas se note que no es un AS/400» en comportamientos comprobables.

**Trabajo:**

- Definir tareas y permisos de operador, administrador de seguridad, programador, usuario de aplicación y soporte.
- Especificar menús, pantallas, teclas, ayudas, mensajes, secuencias de recuperación y vocabulario; distinguir uso tradicional y extensiones Linux/400.
- Descomponer R01–R15, cerrar subconjuntos de lenguajes/DDS/SQL/comandos y casos explícitamente no soportados.
- Especificar la aplicación de aceptación de ventas/inventario de la sección 8 antes de desarrollar sus capacidades.
- Acordar hardware, carga, tiempos, persistencia, seguridad, objetivos de recuperación y fidelidad de las secciones 7/8.
- Reconciliar KERNEL, PROJECT, README y documentación operativa con la meta completa; conservar las notas históricas como tales.

**Entregables:** especificación de requisitos, catálogo de tareas, mapa de pantallas, catálogo de comandos/semántica, matriz de diferencias, escenarios de aceptación y umbrales congelados.

**G01:** cada requisito tiene prioridad obligatoria/opcional, fuente, comportamiento observable, error esperado, fase y prueba. Las capacidades esenciales no figuran como «V2 por definir». Producto y referente AS/400 aceptan el alcance.

### F02 — Arquitectura y pruebas de viabilidad

**Propósito:** resolver las decisiones caras antes de implementar el producto.

**Trabajo:**

- Cerrar D01–D10 mediante prototipos acotados y comparación de alternativas.
- Definir límites de confianza, procesos privilegiados, autenticación de sesión, ownership del almacenamiento y recuperación de cada servicio.
- Probar el motor con concurrencia y caída, interoperabilidad de lenguajes, formulario/subfile y arranque de una imagen mínima.
- Elegir el modelo físico y el plan de migración de los objetos y datos actuales; mantener los contratos `PF_MEMBER`, `LF_IDX_<name>` y `DTAQ` o migrarlos explícitamente.
- Definir perfiles soportados y la matriz de kernel/toolchain/filesystem; eBPF y ZFS se prueban en laboratorio preparado, no se infieren por versión de kernel.

**Entregables:** ADRs, arquitectura de servicios/datos, modelo de amenazas, prototipos reproducibles, informe de viabilidad y registro de riesgos actualizado.

**G02:** todas las decisiones D01–D10 están cerradas; los prototipos prueban los riesgos esenciales con resultados. No quedan elecciones de motor, identidad, ABI o base de distribución abiertas para la construcción.

### F03 — Diseño detallado y preparación de verificación

**Propósito:** dar a implementación y QA contratos suficientes para trabajar sin inventar semántica sobre la marcha.

**Trabajo:**

- Especificar schemas/versiones, IPC/FFI, tipos, layout de registros, reglas de autoridad y códigos de mensaje.
- Definir máquinas de estado de sesión, job, subsistema, spool, backup y PTF, incluyendo cancelación, timeout, caída y reinicio.
- Diseñar parser/metadata de comandos, reglas de resolución, fuentes/miembros, pantallas, SQL/registro y compilación/binding.
- Diseñar migración, backup consistente, recovery y actualización con sus puntos de interrupción.
- Preparar fixtures, corpus de lenguajes/DDS, datos esperados, harness de terminal y plan de inyección de fallos.
- Estimar y asignar paquetes de F04–F13, dependencias, capacidad y reservas; acordar ambientes de CI y laboratorio `full`.

**Entregables:** diseño detallado, contratos versionados, WBS y calendario basado en capacidad, plan de pruebas y trazabilidad completa.

**G03:** cada requisito tiene diseño, responsable y prueba prevista; ninguna interfaz esencial queda ambigua. QA puede especificar resultados sin consultar la implementación futura.

### F04 — Objetos, perfiles, autoridad y núcleo de comandos

**Trabajo:**

- Implementar primero el contexto mínimo de job/sesión y la infraestructura de persistencia transaccional elegida en D01/D04/D10. F05 añade scheduling; F06 construye la semántica PF/LF/SQL sobre esta base.
- Implementar el catálogo y bootstrap idempotente; bibliotecas del sistema/usuario, identidad por tipo, metadata, dependencias y operaciones de objetos.
- Resolver `LIB/OBJ`, `*LIBL`, `*CURLIB`, `*ALL`, `*ALLUSR` y contexto heredado; implementar `QTEMP` aislado, su vida útil y limpieza al terminar el job.
- Completar autenticación, credenciales, bloqueo/cambio de contraseña, grupos, perfiles iniciales, menú/programa inicial y cierre de sesión.
- Template implementado, ocho fixtures PTY y E2E OpenSSH/TUI real offline (23 comprobaciones) verificados; login posterior de perfil/runtime, integración ISO y deployment SSH pendientes. Requisito explícito (Andrés, 2026-10-10 14:26 UTC): SSH entra directamente a la terminal del producto, con experiencia tipo5250 sin exigir interoperabilidad5250. Exit/fallo nunca devuelve bash/sh; cierra conexión o permanece en flujo del producto. Diseñar identidad/sesión y política de administración/mantenimiento explícita antes de aplicar configuración: no implica autorización de cambiar sshd, shells, permisos o accesos reales ni crear entradas alternativas.
- Completar `CRT/CHG/DLT/DSP/WRKUSRPRF`, ownership, `GRTOBJAUT`, `RVKOBJAUT`, `DSPOBJAUT`, `CHKOBJAUT` y `*AUTL`; especificar `*ALLOBJ`, `*SECADM`, `*JOBCTL`, `*SPLCTL`, `*SAVSYS`, `*SERVICE`, `*AUDIT` y `*IOSYSCFG` con sus límites, sin tratarlas como sinónimos de root.
- Implementar el evaluador único de autoridad; acceso por biblioteca, objeto y operación, precedencia de grants/denegaciones y autoridad adoptada sólo bajo contrato explícito y verificable.
- Unificar invocación de comandos, metadata `*CMD`, validación, mensajes estructurados y auditoría. F4 y ayuda usan el mismo catálogo.
- Proteger almacenamiento y xattrs; implementar el contrato eBPF/loader aprobado y pruebas de accesos directos, rename/unlink, modificación de metadata y ejecución. No ejecutar la sesión ordinaria como root.
- Integrar `CRTLIB`, `WRKLIB`, `WRKOBJ`, `DSPOBJD`, `CHGOBJD`, `CPYOBJ`, `RNMOBJ`, `DLTOBJ`, `CHKOBJINT` y library list con TUI y programas.

**Entregables:** servicios de identidad/objetos/autoridad/comandos, catálogo de mensajes base, APIs y pruebas de contratos.

**G04:** dos sesiones y dos jobs no comparten `QTEMP`; identidad manipulada por entorno no eleva permisos; todas las entradas de una operación producen la misma decisión. Creación/copia/borrado interrumpidos dejan estado recuperable y auditado. Cada tipo añadido actualiza runtime, contrato compartido, bootstrap, inventario y requisitos de save/restore.

### F05 — Trabajos, mensajes, colas y salida

D05DA (24/10/2026) cierra [routing de spool pendiente](../architecture/D05DA-spool-routing.md)
entre OUTQ autorizadas, conservando admisión original y hold; CMD98/CHGSPLFA.
Es operación ordinaria del store existente, sin writer/historial/recovery/F09.
El [corte reconciliado](development-cut-20261024.md) separa código y aceptación.


D05CZ (24/10/2026) añade [detalle de decisiones vigentes](../architecture/D05CZ-message-decision-detail.md):
L400DSPMDE/F8 muestra Source MSGF y actores de reply/ACK ya capturados, con SEV
original; Read vigente y snapshot único sin persistencia adicional. Severidad y
selección ya existían: el log operacional integral no se declara terminado. F09
historial/recovery sigue excluido; no se consulta retirado ni se ejecuta recuperación.


D05CY (24/10/2026) cierra [consola lógica de pools y revisión conjunta](../architecture/D05CY-pool-console-reconciliation.md):
WRKPOOL/F4/menú, caps/rutas/generaciones, autoridad actual y review de ambos stores.
Retiro explícito sólo de LaunchError sin proceso coincidente; incertidumbre retenida.
63Rust/12nuevos,Clippy core/TUI/formato/checkTUI PASS; fixtures, no ejecución física.
require_physical_backend sigue bloqueando antes de claim; no es recuperación general.
El documento consolida huecos de desarrollo originales versus aceptación, para
cambiar de frente después de este cierre lógico sin declarar F05 completo.


D05CX (24/10/2026) conecta [pools persistentes al batch autenticado](../architecture/D05CX-persistent-authenticated-pools.md):
store v1, admisión/cursor antes de secuencia, asociación de worker y settlement
con recibo del owner.22Rust/10nuevos,Clippy/rustfmt/checkTUI PASS; fixtures de
servicio/archivos con executor sintético. El gate previo a claim exige backend
físico aún no implementado; no se acepta enforcement/instalación/reboot ni F09.

D05CW (24/10/2026) implementa [gestión de pools conectada al scheduler](../architecture/D05CW-pool-hierarchy-membership.md):
árbol y capacidad configurada, rutas con IDs JOBQ/SBS, membresía de claims sin
proceso y retiro por fallo conocido, sobre backend atómico en memoria. No
configura el kernel ni modifica admisión/JSON; persistencia y runtime físico
siguen pendientes. Gestión funcional bajo fixture no acepta pools reales.
PASS16Rust/12nuevos,Clippy estricto/rustfmt/checkTUI; ningún host activado.

D05CV (24/10/2026) añade el [contrato físico de pools y decoder](../architecture/D05CV-physical-pool-contract.md)
con validación acotada integrada al prototipo y lectura `io.weight` correcta sin
defaults inventados.15Rust/9nuevos,Clippy estricto/formato/checkTUI/SBMJOB PASS;
tests sólo buffers/archivos privados.
No se activan cgroups/host ni se certifica enforcement, membresía de jobs,
capacidad, pools completos o integración autenticada. La separación frente a
presupuestos AS declarados y RLIMIT por programa queda documentada.

D05CU (24/10/2026) completa el circuito original de
[presupuesto declarado de JOBQ en WRKJOBQ](../architecture/D05CU-jobq-declared-as-console.md):
consulta y cambio confirmado por los comandos existentes, con ID fijado y sin
reenvíos.32Rust/13nuevos,Clippy/core/TUI,formato/checkTUI PASS; admisión y JSON de
scheduler real en fixtures, sin ejecutores. No memoria física/pools ni aceptación
instalada. D1 cerrado; [Db2 requiere CLI/SDK y contrato verificable](db2-driver-prerequisites-20261024.md),
no se implementa con mocks ni se reintentan las3API oficiales HTTP403.


**Trabajo:**

- Implementar scheduler persistente, jobs interactivos/batch y descripciones `*JOBD`, `*CLS`, `*SBSD`, `*JOBQ`; asociación de colas, prioridades, límites y cgroups según perfil.
- Completar `SBMJOB`, `WRKACTJOB`, `WRKJOB`, `WRKUSRJOB`, `WRKJOBQ`, hold/release/end; control de subsistemas y planificación periódica con zona horaria y política de ejecuciones omitidas.
- D05AD separa WRKACTJOB activo de historial TUI y añade observación de proceso ligada a boot/start/PID, con recorrido PostgreSQL cloud real; recursos agregados/registry completo siguen pendientes. Preservar número/usuario/nombre de job, contexto, library list y recursos; distinguir proceso vivo, estado persistido y resultado final. D05N/D05O añaden supervisión de joins, barrera de fallo batch/conexión y clasificación conservadora de divergencias; D05P verifica cuatro ventanas acotadas de lanzamiento/binding/log/concurrencia y conserva una lista finita cloud/aceptación externa; no equivalen a reconciliación operacional/G05 completos.
- Implementar `*MSGF`/`*MSGQ`, `QSYSOPR`, historial, job logs (D05Q añade secuencia durable de comandos batch y referencias a mensajes/spool; D05U extiende observaciones a sesiones interactivas autenticadas y consulta histórica propia; log operacional integral/eventos/severidad sigue pendiente), mensajes informativos/diagnósticos/de escape/inquiry y respuesta del operador. Confirmación no destructiva aprobada e implementada en D05K (atendido con historial); eliminación administrativa separada implementada en D05L con decisiones acotadas, dedup y referencias de entrega viva, sin automatismo ni plazo inventado. D05M permite observación histórica inactiva y reautorizada de waits tras retirada; retención operacional completa sigue pendiente. D05R añade recepción no destructiva con espera/reautorización y CL C; D05T añade consumo explícito por MSGKEY/KEY mediante confirmación con historial, reintento y retirada separados. D05V añade selección retenida por tipo/atención no consumidora. D05X añade escape CL C con precedencia aprobada y propagación CPF entre CALL; cursor/selecciones restantes, escape/MSGF/colas generales y retención operacional continúan pendientes. Esto no acepta G05 ni recorta el alcance restante.
- D05Z añade DTAQ keyed sled con EQ, read/peek, persistencia y consumidores concurrentes; D05AA añade vista keyed conservando filtro e identidad; D05AB implementa las seis comparaciones y resultado con clave elegida; D05AC integra operadores en TUI y documenta matriz cloud; colación IBM equivalente, ABI y otros backends siguen pendientes. Completar data areas y DTAQ: crear/cambiar/mostrar, FIFO y claves en el subconjunto aprobado, espera/cancelación, límites y semántica ante caída de emisor/receptor. Documentar si la recepción consume el mensaje; no prometer entrega exactamente una vez sin protocolo.
- D05AJ/D05AL añaden recibo FIFO binario y espera finita cooperativa por servicio, con identidad/autoridad por intento, cancelación y catálogo libre durante vacío. No aceptan ABI general, registro operacional, fairness ni exactly-once.
- D05BF añade MAXLEN opcional por entrada y D05BG capacidad lógica MAXENTRIES compartida entre claves/productores en DTAQ sled existente. Límites persistentes/canónicos, rechazo antes de efecto, legado sin adopción y backup de componente conservado; cuotas globales/perfil/físicas, otros backends, transacciones y aceptación instalada siguen pendientes. Son porciones del requisito de límites, no cierre de F05/G05.
- D05BH añade presupuesto lógico MAXBYTES de payload vivo por DTAQ sled, compartido entre claves/productores y acotado por MAXENTRIES explícito. Conteo derivado bajo lock, rechazo antes de efecto, liberación al consumir y preservación en backup de componente; no cuota física/global/perfil, migración ni cierre F05/G05.
- Completar `*OUTQ`, spool y writers; estados, ownership, routing, retención, hold/release, consulta y exportación/impresión. D05S añade selector JOB durable y vista Spool de WRKJOB, correlacionados con sesión/productor. D05R fija interfaz privada de driver sintético con mocks y recibos exactos/inciertos; D05W añade rename journaled de OUTQ sin registro durable, preservando ownership y rechazando detachment. D05Y añade CHGOBJOWN directo para OUTQ sintética y renombre de registro vacío conservando referencias mediante journal conjunta; el actor de writer permanece inmutable. Ownership y lifecycle generales siguen pendientes; no habilita destinos reales. Capturar stdout no sustituye el contrato de reportes PRTF de F07.

**Entregables:** gestor de trabajos, servicios de mensajes/DTAQ/data areas/spool, comandos y vistas operativas.

Consolidación cloud 2026-10-10: [cobertura parcial, pendientes y decisión de
rename registrado](f05-closure-20261010.md). Esa revisión es histórica: el criterio IBM aprobado 2026-10-11 y [D05Y](../architecture/D05Y-ibm-outq-ownership-rename.md) resuelven propiedad de OUTQ sintética y rename registrado vacío. El actor del writer permanece inmutable y la administración general sigue pendiente.
La matriz no sustituye ninguna línea de trabajo o aceptación de este plan.

Continuación aprobada: [D05X](../architecture/D05X-cl-escape-propagation.md)
añade *ESCAPE* al nivel CL C actual, monitores de comando antes de programa y
propagación CPF exacta entre CALL sin replay. Resuelve esa decisión de precedencia;
MSGF/colas/destinos generales de escape y aceptación G05/A06 siguen abiertos.

**G05:** una cola retenida no inicia jobs; sus límites se respetan con envíos concurrentes; hold/end producen el efecto diseñado sobre procesos. Reiniciar scheduler no pierde jobs pendientes ni duplica ejecuciones en curso. Job logs y spool sobreviven al fin del proceso. Un mensaje que requiere respuesta detiene y reanuda el flujo correcto.

### F06 — Base de datos integrada y transaccional

D04G (24/10/2026) cierra el listado finito de
[interfaces y orquestación compartida D1](../architecture/D04G-shared-data-orchestration.md):
modelo lógico/texto,23 operaciones obligatorias y frontend CL/DDS reutilizable,
con implementación PG delegada y consultas existentes preservadas.
52Rust/13nuevos,Clippy/formato/checkCL/C/COBOL/TUI PASS. El siguiente desarrollo de
Db2 debe implementar ese inventario, dialecto/binding y cliente real; no otra
serie indefinida de refactors. R07/F06 y aceptación/migración no se cierran;
F09 y sus cinco archivos siguen intactos y fuera de ejecución.


D04F (24/10/2026) conecta la frontera del servicio a
[puertos Engine/JobSession](../architecture/D04F-data-engine-session-ports.md),
con adaptador delegado PostgreSQL, propiedad por job y23 rutas conservadas.
37Rust/6nuevos,Clippy/formato y checkCL/C/COBOL/TUI PASS; sin motor real/instalación.
La orquestación/modelos dentro del proveedor siguen parciales para D1; Db2 real,
wire/dialecto y aceptación aún pendientes. F09 permanece excluido e intacto.


D04E (24/10/2026) implementa la primera frontera D1 de desacople del proveedor:
[tipos, errores y puerto de colisiones](../architecture/D04E-data-provider-boundary.md),
con consumidores reales DDS/fuentes/áreas/mensajes y adaptador PostgreSQL existente.
39Rust/11nuevos,Clippy/formato y checkCL/C/COBOL/TUI PASS. No cambia SQL/DDL ni
conecta motores. D1 completo, driver Db2 y aceptación real aún pendientes;
no se renombra PostgreSQL/job como Db2 ni se entra a F09 excluido.


**Trabajo:**

- Completar sobre la persistencia de F04 la capa de datos del motor elegido, con catálogo común a PF/LF, DDS y SQL; miembros, formatos, campos, tipos, nulos, fechas y decimales exactos.
- Completar acceso por registro: RRN, secuencia de llegada, claves simples/compuestas/duplicadas, límites de búsqueda, cursores, lectura y actualización con locks y timeouts.
- Implementar PF/LF y access paths según el alcance DDS: selección/proyección, mantenimiento de índices, rebuild y diagnóstico. Una LF no puede quedar desfasada de su PF tras un commit.
- Completar comandos de archivos/miembros, `DSPFD`, `DSPFFD`, `DSPDBR`, reorganización y overrides (`OVRDBF`/`DLTOVR`) con ámbito de job/llamada definido.
- Implementar SQL interactivo y API para SQL embebido: DDL/DML, joins, constraints, parámetros, cursores y diagnósticos formales. Las autoridades son las mismas que para acceso por registro.
- Implementar commitment control (`STRCMTCTL`, `COMMIT`, `ROLLBACK` y cierre), aislamiento, locks, conflictos/deadlocks y rollback por caída del job.
- Implementar `*JRN`/`*JRNRCV` y administración del journal: vínculo a archivos, rotación, retención, replay y puntos de recuperación. El journal de datos no reemplaza la auditoría de seguridad.
  D04C valida todo el lookahead y el envelope compartido CLI/consola, sin cambiar
  autoridad ni aceptar motor/instalación; ver D04C en arquitectura.
  D04A añade observación acotada; D04B añade receivers sellados por PF y retención
  manual con nombre/ID revisados, sin purgar el origen. Objetos JRN/JRNRCV,
  vínculo activo/rotación, retención segura del origen y recovery siguen abiertos;
  estos incrementos no aceptan R07/G06 ni constituyen backup consistente.
  D04C añade backup lógico consistente sólo del componente PostgreSQL y restore
  verificado en base vacía del mismo dominio vivo de identidad. Filesystem,
  servicios, identidad entre boots/hosts y replay siguen pendientes; G09 permanece
  abierto y no se aceptan RPO/RTO por el fixture pequeño.
- Añadir migración desde formatos actuales y consultas/informes de integridad; no crear una copia SQL independiente de los PF.

**Entregables:** base de datos y APIs productivas, DDS de datos, SQL, journal/commitment control, migrador y herramientas de diagnóstico.

**G06:** operaciones SQL y nativas ven los mismos registros confirmados; una transacción modifica varios PF/LF o ninguno; duplicados y decimales conservan resultados exactos. Pruebas concurrentes y de caída verifican aislamiento, recuperación y ausencia de índices huérfanos. La migración compara registros, claves, metadata y autoridades.

### F07 — Lenguajes, desarrollo y runtime de aplicaciones

D07DI (24/10/2026) implementa [residencia A3 + E2 aprobada](../architecture/D07DI-service-residence-a3-e2.md):
permisos en entrada/copy-out, estados privados por job/versión, construcción única,
contención y reclamación explícita en proceso. Consumidor RPG nativo real bajo
fixture de catálogo/NSS; sin loader/binder de exports o ejecución instalada.
A3/E2 dejan de ser una decisión pendiente; el resto de fronteras sigue vigente.

D07DH (24/10/2026) fija [propuesta finita de ABI local de servicios](../architecture/D07DH-local-service-abi-proposal.md):
representación/firma/versiones/referencia-copy-out/contexto y decisiones de
seguridad/activación separadas, sin implementar binder o simular ILE. Corrige la
igualdad source/input_0_source del descriptor CRTCLMOD existente, con reproducción
antes y8 pruebas de decoder/binding PASS después; sin Worker/CALL o cambio de ABI.

D07DG (24/10/2026) documenta [contrato DDS condicionado/SFLCTL pendiente](../architecture/D07DG-dds-conditions-sflctl-spec.md):
gramática/evaluación/asociación y pruebas requeridas contrastadas con código real.
Condition7–16/SFLCTL nuevas fuentes HTTP403; sin reintento ni implementación por
extractos. Necesita texto oficial completo; no se cierran R10/G07 ni se atribuye
a F09 ese bloqueo documental. Sin cambios de parser/modelos o pruebas ejecutadas.

D07DF (24/10/2026) añade [protocolo DSPF de bytes](../architecture/D07DF-dspf-byte-transport.md)
con roles Job/Terminal, framing previo acotado, correlación y cierre explícitos,
sin activar canal/servicio. Exchange y consumidor RPG reales bajo fixture de
bytes; 15 pruebas nuevas. Provisión autenticada, event loop y cancelación
asíncrona instalados siguen ausentes; su unión al servicio toca F09 excluido.
No dispatcher sin historial, Worker/CALL ni compatibilidad TN5250 inferida.

D07DE (24/10/2026) conecta [autoridad/lifecycle DSPF en proceso](../architecture/D07DE-dspf-authority-lifecycle.md):
L400DSPDSP vigente en cada frontera, owner/definición fijados y staging aceptado
sólo tras revalidar. Mapping de errores respaldado por el envelope actual, no
por supuestas equivalencias IBM. Operación de un uso sin cleanup/reconexión.
Consumidor RPG interpretado real bajo fixture, sin Worker/CALL/terminal/F09;
transporte/contexto/CPF instalados y aceptación general permanecen separados.

D07DD (24/10/2026) define e implementa [intercambio síncrono DSPF en proceso](../architecture/D07DD-dspf-program-exchange.md):
programa propietario de registros, driver present/read explícito, stage privado,
copia completa Enter/CF y preservación en CA/cancel/EOF/error; wire previo intacto.
Fuentes primarias indexadas/limitaciones y decisiones locales trazadas a pruebas.
24 Rust/11 nuevos y44 controles C reales PASS; ningún transporte de job/terminal,
CPF instalado, Worker/CALL o F09 se implementa por inferencia. No cierra G07/A07.


D07DB (24/10/2026) cierra [configuración/main PRTF C/COBOL](../architecture/D07DB-prtf-program-main.md):
RPTSRCFILE/RPTSRCMBR autorizados, manifest/hashes/revalidación, frontends con
--prtf-config, bindings, main y contexto PRTFPGM1 sobre canal heredado. Código
conectado; main ELF compilados/no ejecutados. Productores del mismo build a
handlers de catálogo/spool en proceso,60 Rust/14 nuevos y checks/builds GNU PASS.
Worker/CALL/instalado/terminal/impresión/ISO/ARM64 no aceptados. RPG nativo PRTF y
transacciones SQL/PF/spool generales siguen fuera de este perfil, no simulados.

D07DA (24/10/2026) añade [preparación de entrada PRTF y enlace](../architecture/D07DA-report-program-entry.md):
preflight estructural antes de ejecutar productor, entrada nativa SDK sobre el
snapshot PRTF y helper C incorporado en libl400.a. Pruebas C/COBOL contra ese
archivo real,65 Rust/6 nuevos y gates estáticos/build GNU PASS. No cierra el main
instalado: faltan su configuración PRTF/registro de contexto y conexión de job,
versiones/dependencias y aceptación Worker/CALL/terminal/impresión. Sin F09.

D07CZ (24/10/2026) cierra crear/consultar/consumir DSPF/PRTF bajo fixture:
[creadores catalogados](../architecture/D07CZ-format-creators.md) desde miembros SRC,
validación DDS, autoridades y namespace actuales, *FILE privado sin reemplazo;
DSPOBJD/L400DSPDSP y consumo PRTF→spool/DSPF→sesión en memoria reales.
PASS26 Rust/6 nuevos y controles estáticos; C/COBOL nativos, RPG interpretado.
No cierra instalación, Worker/CALL/glue, terminal real, ISO/ARM64, recovery,
compatibilidad DDS completa o Db2. F09 y pools intactos.

D07CY (24/10/2026) añade [productores y PRTF catalogado](../architecture/D07CY-language-prtf-catalog.md):
colector/contexto C/COBOL prestado y puente RPG, lectura de payload canónico de
*FILE con autoridades actuales y revisión ID/digest al admitir al spool existente.
C/COBOL nativos y RPG interpretado ejecutados hasta consulta exacta de salida bajo
fixture; no ABI general o runtime instalado. Creadores/lifecycle y entrada/glue
instalados siguen desarrollo pendiente, no sólo aceptación. F09 intacto.


D07CX (24/10/2026) conecta [PRTF tipado al spool existente](../architecture/D07CX-prtf-spool-integration.md):
preparación completa con bindings/renderer reales, envío por sesión prestada y
recibo de OUTQ verificado. Fixture recorre informe→admisión→consulta de bytes,
con páginas/decimales exactos y sin worker/historial/recovery. API Rust/glue, no
ABI multilenguaje general o aceptación instalada; límites y pendientes explícitos.


**Trabajo:**

- Completar source physical files, miembros, tipo/fecha/texto, copy/delete/change y controles de edición; integrar PDM/SEU con búsqueda, comandos de línea, edición por columnas para formatos fijos, opciones de compilación y navegación a errores.
- Completar CL y C conforme al contrato, e incorporar RPG y COBOL mediante los frontends elegidos en F02. No mantener un parser de comandos distinto dentro de cada lenguaje.
- Implementar ABI, convenciones de tipos/parámetros, stack de llamadas, mensajes, módulos, service programs, binding y contexto de activación; registrar dependencias/versiones de cada programa.
- Integrar SQL embebido/precompilación y acceso nativo a registros, DTAQ, data areas, mensajes y reportes.
- Implementar DDS DSPF y PRTF, comandos de creación, formatos, campos protegidos/editables, teclas, indicadores, subfiles, errores de validación y paginación. Las pantallas las conduce el programa, no una pantalla Rust creada para cada demo.
- Integrar compilación desde miembros, listados en spool, referencias cruzadas, diagnóstico con línea/columna, depuración con breakpoints/paso/variables y autoridad correspondiente.
- Construir la aplicación de aceptación: transacciones de negocio, menú/pantallas, reportes, jobs CL y módulos RPG/COBOL/C, con fuentes y datos de prueba incluidos.

**Entregables:** toolchains instalables, runtime de pantallas/reportes, entorno de desarrollo, catálogo de diferencias de lenguajes y aplicación demostradora completa.

**G07:** un programador crea, compila, depura y ejecuta la aplicación desde fuentes catalogadas sin shell. Hay llamadas entre lenguajes, SQL y acceso nativo sobre el mismo PF, errores capturados por CL, subfiles y reporte PRTF en spool. Un error de compilación conserva el programa anterior utilizable y produce diagnóstico navegable.

Progreso original R09/F07 D07CC (23/10/2026): [estructuras calificadas locales](../architecture/D07CC-rpg-local-structures.md) con activaciones privadas, referencias por ámbito y generación nativa coherente;286 Rust/11 nuevos, SQL sintético. No cierra G07/aceptación instalada. R16/R17 siguen diferidos y no condicionan el cierre actual.

Progreso R09/F07 D07CD (23/10/2026): [buffers locales para I/O por registro](../architecture/D07CD-rpg-local-record-buffers.md), schema/ámbito explícitos, siete operaciones y coherencia interpretada/nativa con posiciones compartidas y buffers privados;290 Rust/12 nuevos. Sólo memoria; SQL sintético, sin aceptación PF/LF/Db2/instalada o cierre G07. R16/R17 siguen diferidos.

Progreso R09/F07 D07CE (23/10/2026): [driver de compilación nativa](../architecture/D07CE-rpg-native-compiler.md) de fuente FREE1/COLUMN1 arbitraria a staticlib + header C, sin editar Cargo ni instalar objetos.22 controles reales Rustc/C y220 Rust, Clippy/formato. R07 PF/LF persistentes se revisó sólo en código: formato tipado/autoridad y atomicidad/migración/recuperación pendientes; no store alternativo ni F09. Sin cierre G07, Db2/ISO/full/ARM64 aún pendientes; R16/R17 futuros.

Progreso R08/F07 D07CF (23/10/2026): [circuito local de diagnóstico y corrección](../architecture/D07CF-rpg-compile-diagnostics.md), formato compatible con el parser PDM/SEU y Enter al error en el F21 existente; fallo real6:7, edición localizada, compilación/caller C y conservación del artefacto ante recompilación inválida.223 frontend/98source_tools y8 pasos reales PASS. No instala RPG ni cierra G07/A03: faltan artefacto/entrada ELF, registro y flujo autenticado de catálogo/revisión/autoridad/CALL; F09 excluido y R16/R17 futuros.

Progreso R08/R09/F07 D07CG (23/10/2026): [entrada y objeto ELF RPG](../architecture/D07CG-rpg-entry-object.md) con argv/resultados explícitos y FFI existentes, sin reconstruir contexto. ELF ET_REL real inspeccionado, no enlazado/ejecutado ni catalogado;231 Rust/17 controles objeto/22 archive PASS. Registro RPG/metadata/PDM permanece desactivado hasta completar productor ELF final/input-output y validar contexto/autoridad/versiones/CALL sin depender de F09 excluido. No cierra G07/A03; R16/R17 futuros.

Progreso R08/R09/F07 D07CH (23/10/2026): [productor input/output y enlace real](../architecture/D07CH-rpg-compiler-producer.md), bindings source-SHA256, FFI del runtime reconstruido offline y ELF finales inspeccionados sin ejecutar/instalar.231 frontend/103 source_tools y15 controles productor PASS; lock raíz sólo agrega relación ya declarada source_tools→sha2. Biblioteca/enlace resueltos; falta integrar Toolchain/worker/metadata/PDM y validar publicación/CALL/contexto con autoridades/versiones existentes sin entrar a F09 excluido. No cierra G07/A03; R16/R17 futuros.

### F08 — Experiencia de operación y administración integral

**Trabajo:**

- Cerrar menús por rol y menús de aplicaciones (`GO`/objetos de menú según diseño); línea de comandos y F4/ayuda disponibles donde corresponda.
- Unificar F1 ayuda, F3 salida, F4 prompt, F5 refresco, F9 recuperación de comandos y F12 retorno/cancelación según contrato de pantalla. Mostrar las teclas válidas y resolver variantes de terminal sin perder funcionalidad.
- Completar listas con filtros, posicionamiento, paginado, selección múltiple, opciones por fila, detalles y confirmaciones de acciones destructivas.
- Integrar sistema, usuarios, autoridades, jobs/subsistemas, mensajes, datos, fuentes, spool, política y auditoría; sin datos demo silenciosos ni invocaciones que requieran conocer rutas Unix.
- Administrar almacenamiento/cuotas/capacidad, fecha/zona horaria, red/DNS, acceso remoto, servicios y valores del sistema desde comandos/pantallas. Aplicar cambios con autoridad, validación y recuperación de errores.
- Completar `WRKSYSSTS`, `WRKSYSVAL`/cambios soportados, logs, soporte, arranque/parada de servicios y apagado ordenado.
- Documentar ayuda breve por campo y segundo nivel de mensajes con causa/recuperación; ocultar detalles internos del motor salvo en vistas de soporte.

**Entregables:** consola operativa completa, ayuda integrada, procedimientos de administración y pruebas de terminal local/remota.

**G08:** todos los procedimientos de F01 asignados a F04–F08 se completan mediante el entorno; backup/PTF e instalación/rescate se aceptan en G09/G10, y el conjunto en G11/G12. Cancelación y errores no dejan cambios parciales. La misma tarea local/remota conserva contexto, autoridad y mensajes. Las sesiones pequeñas o desconectadas se manejan conforme al contrato.

### F09 — Backup, restore, migraciones y PTFs

D13D (24/10/2026) desarrolla el componente puro de
[planificación de versiones PTF](../architecture/D13D-ptf-version-planning.md):
cadena de orígenes/destinos exactos, IDs activos únicos, retiro inverso y revisión
obsoleta rechazada.15Rust/11nuevos,Clippy/formato/checkTUI/consumidor PTF PASS.
No inventario instalado ni apply/remove de archivos/datos; D13C sigue rechazando
antes de efectos. Firma, dependencias generales, recuperación y aceptación real
siguen pendientes originales. Ensayo F09 excluido/cinco archivos intactos.

**Trabajo:**

- Completar save files y `SAVOBJ`, `SAVLIB`, `SAVSYS`, `RSTOBJ`, `RSTLIB` y recuperación del sistema bajo nombres/semántica Linux/400 documentados.
- Versionar formato: inventario, relaciones, contenido, miembros, xattrs, autoridades, propietarios, checksums, journal/checkpoint y opciones de spool/colas. Definir qué estado es transitorio y cómo se reconcilia al restaurar.
- Garantizar consistencia de catálogo, DB y servicios mediante checkpoint/quiesce coordinado o snapshot consistente; un snapshot de filesystem aislado no acredita consistencia de aplicación.
- Implementar restore selectivo y de sistema, preflight, staging, detección de corrupción, conflictos/destinos, remapeo controlado de identidad y validación posterior. No sustituir datos válidos con una restauración inválida.
- Completar PTF create/server/runtime y `LODPTF`, `APYPTF`, `RMVPTF`, `DSPPTF`: firma/verificación, destinos permitidos, versiones, dependencias, espacio y mantenimiento inmediato/diferido al IPL.
- Implementar recuperación de aplicación interrumpida, reversión de archivos/metadata/kernel-eBPF y política de migraciones de datos. Una migración irreversible exige backup restaurable y explicación previa; no prometer rollback de binarios sobre datos incompatibles.
- Integrar respaldo local y transferencia remota opcional, menús, auditoría, soporte y procedimientos. Cloud y mega.io no son dependencias obligatorias.

**Entregables:** comandos/pantallas de backup y mantenimiento, formatos publicados, migraciones y pruebas de recuperación lógica sobre instalación de laboratorio.

**G09:** una copia tomada bajo carga restaura un estado consistente; se detecta corrupción; restore selectivo conserva objetos ajenos. PTF inválido se rechaza antes de modificar el sistema, y cortes en cada etapa dejan estado anterior o nuevo recuperable. Se verifica inventario real después de apply/remove/reboot.

### F10 — Distribución, instalación, IPL y rescate

**Trabajo:**

- Producir paquetes/rootfs/imagen con componentes y versiones fijadas; separar estado persistente, configuración y archivos reemplazables.
- Completar instalador con selección validada de discos, almacenamiento, red, perfiles y credencial inicial; advertir y confirmar operaciones destructivas. No dejar contraseñas comunes ni autologin administrativo en instalación productiva.
- Implementar primer IPL idempotente y posteriores: montar estado, comprobar formato/integridad, migrar, recuperar journal/jobs/PTFs, iniciar subsistemas y habilitar sign-on en orden.
- Instalar en VM y hardware de referencia; comprobar arranque soportado, acceso local/remoto, reinicio, apagado y persistencia funcional.
- Completar rescue desde medio independiente: diagnosticar, montar, recuperar backup, revertir mantenimiento y restablecer arranque mediante menús; shell disponible sólo como recurso excepcional.
- Integrar reporte de soporte, inventario, estado efectivo de seguridad, últimos backup/PTF, dependencias y errores de plataforma.

**Entregables:** imágenes instalables, entorno de rescate, instalación/upgrade reproducibles y manuales operativos.

**G10:** se instala en disco vacío sin checkout ni herramientas de desarrollo externas; un IPL repetido no borra datos ni duplica bootstrap. Un sistema se reconstruye en otro disco/máquina desde medios y backup. QEMU valida estado de la aplicación, usuarios, autoridades y datos, no sólo presencia del login.

### F11 — Integración y calificación técnica

**Trabajo:**

- Ejecutar la matriz completa en perfiles/entornos soportados, con binarios reales y datos persistentes. Integrar no significa empezar aquí a conectar componentes: cada paquete anterior ya debe probar sus dependencias.
- Probar concurrencia, rendimiento, soak, disco lleno, falta de inodos/espacio, pérdida de sesión, caída de procesos, reinicio forzado, corrupción y fallos durante backup/PTF/migración.
- Verificar todos los caminos de autoridad y acceso Linux directo; paridad runtime/kernel sólo para reglas expresables por ambos, con pruebas del límite aprobado en D03.
- Ejecutar instalación, upgrade desde cada versión soportada, migración de datos existentes y restauración en máquina limpia.
- Verificar trazabilidad R→diseño→implementación→test→evidencia, documentación y diferencias conocidas.

**Entregables:** informe de calificación, resultados por perfil, cobertura de requisitos, defectos y candidato inmutable para F12.

**G11:** se cumplen los umbrales de F01; no hay defectos críticos/altos ni capacidad obligatoria pendiente. Un skip de host no pasa una prueba requerida. `full` sólo se certifica con enforcement real probado.

### F12 — Aceptación operacional y de familiaridad

**Trabajo:**

- Ejecutar A01–A11 sobre el mismo candidato, por operador, administrador y programador que no hayan implementado esos recorridos.
- Medir autonomía, reconocimiento de conceptos/teclas, pasos inesperados, errores y consultas de ayuda; recoger diferencias que obligan a pensar como administrador Linux.
- Probar una jornada normal y una jornada con fallos: job bloqueado, permiso denegado, error de aplicación, pérdida de datos recuperable y mantenimiento fallido.
- Corregir defectos y repetir las pruebas afectadas; un cambio de contrato vuelve al gate de diseño correspondiente.

**Entregables:** actas de aceptación por rol, métricas de fidelidad, manual de diferencias y aceptación explícita del objetivo.

**G12:** todos los recorridos críticos se completan sin shell; se alcanza la autonomía acordada; los usuarios de referencia reconocen el modo de trabajo y no encuentran huecos funcionales obligatorios. La apariencia visual sola no permite aprobar.

### F13 — Release y operación sostenida

**Trabajo:**

- Promover exactamente los artefactos aceptados en G12, con sus hashes y procedencia. Si se recompila y cambian bytes o dependencias, repetir la calificación y aceptación afectadas antes de publicar; compartir commit no demuestra equivalencia.
- Publicar imágenes/paquetes con firma, checksums, inventario de componentes/licencias, notas, requisitos y matriz de perfiles certificados.
- Entregar manuales por rol, instalación, respaldo/restore, PTF, soporte y rescate; incluir fuentes de la aplicación de aceptación.
- Definir responsables y procedimientos de soporte, actualizaciones de seguridad, rotación de claves, retención de backups/journals/logs y ensayo periódico de restauración.
- Incorporar todos los gates a la política de siguientes releases y acordar ventana de soporte/migración entre versiones.

**Entregables:** distribución soportable, evidencia de aceptación, documentación y transferencia a operación.

**G13:** un operador distinto del equipo constructor instala, ejecuta los procedimientos y recupera el sistema usando sólo la entrega publicada. Se declara logrado el objetivo con sus subconjuntos y diferencias documentados; las ampliaciones futuras no sustituyen obligaciones pendientes.

## 7. Calidad, perfiles y verificación

### 7.1 Requisitos no funcionales

Estos son objetivos iniciales de planificación, no resultados medidos. F01 debe ratificarlos o reemplazarlos con valores concretos antes de G01; después sólo cambian mediante control de cambios.

| ID | Objetivo inicial verificable |
| --- | --- |
| N01: integridad | Ninguna transacción confirmada se pierde tras caída de proceso/reinicio en el perfil de durabilidad certificado; ninguna transacción incompleta aparece parcialmente. Probar también errores de sincronización y almacenamiento conforme a sus garantías. |
| N02: seguridad | Cero operaciones no autorizadas en la matriz de amenazas aprobada; credenciales y secretos ausentes de logs/reportes; revocación efectiva y auditable. Root del host es parte de la base de confianza, no un adversario neutralizado por una etiqueta xattr. |
| N03: carga | Referencia inicial: VM x86_64, 4 vCPU, 8 GiB RAM, SSD; 20 sesiones, 10 jobs batch activos, 1 millón de registros distribuidos y 1.000 spool files. Medir con dataset, almacenamiento y versión registrados. |
| N04: respuesta | En N03, eco/navegación local p95 ≤100 ms y listado/consulta indexada de referencia p95 ≤1 s; procesos largos informan estado y permiten cancelación según contrato. Informar latencia remota por separado. |
| N05: estabilidad | 24 horas de carga mixta sin pérdida/corrupción, jobs duplicados, bloqueos permanentes ni crecimiento sostenido no explicado de recursos; presupuestos de memoria/disco fijados en F01. |
| N06: recuperación | Caída de servicio: RPO 0 para commits confirmados del alcance N01. Desastre: medir la antigüedad del último commit recuperable; objetivo inicial RPO ≤15 min mediante backup y journal disponibles fuera del medio fallado. RTO ≤60 min para dataset de aceptación de 10 GiB sobre hardware de referencia. Verificar pérdida del medio y recuperación, no sólo replay local. |
| N07: familiaridad | Al menos tres usuarios de referencia cubren operación, seguridad y programación, con experiencia AS/400/IBM i relevante para cada rol; una persona puede cubrir varios roles. ≥90% de tareas sin asistencia del desarrollador y 100% de recorridos críticos sin shell, frente a guiones/teclas fijados en F01. Ayuda integrada permitida; registrar tiempo y pasos. |
| N08: mantenibilidad | Cada requisito obligatorio enlaza pruebas reproducibles, documentación y responsable; build/paquetes fijan dependencias y procedencia. Una release nueva mantiene migración/restore de versiones declaradas compatibles. |

### 7.2 Perfiles y límites

| Perfil | Qué debe verificarse |
| --- | --- |
| `dev` | Toda lógica de negocio probada sin root/BPF/ZFS; aislamiento de datos de pruebas; capacidades ausentes explícitas. No acredita seguridad del sistema instalado. |
| `degraded` | Sistema instalado con runtime de autoridad, protección por servicios/permisos y funciones soportadas; falta de refuerzo kernel claramente visible y delimitada. No convierte pérdida de datos ni controles de autorización omitidos en excepciones aceptables. |
| `full` | Kernel y artefacto eBPF validados, hooks activos, BTF/cgroups y filesystem conforme al contrato, `/l400` persistente; pruebas negativas reales y recuperación de loader/política. ZFS con `xattr=sa` es la base preferida actual, su matriz se cierra en F02. |

La pérdida de una capacidad nunca conserva un indicador falso `full`. Si el contrato de seguridad instalado exige esa capacidad, se bloquean las operaciones afectadas o se entra a rescate; la transición a `degraded` sigue una política explícita y auditada. El objetivo final requiere evidencia de los tres perfiles; el laboratorio `full` debe reservarse en F03.

### 7.3 Gates existentes que se conservan

Ejecutar desde la raíz y con los requisitos de cada entorno. Estos comandos son infraestructura existente; esta edición documental no los ejecutó ni afirma que actualmente pasen.

Gate rápido:

```bash
cargo fmt --all --check
cargo test -p l400 -- --test-threads=1
cargo test -p clc
cargo test -p os400-tui
cargo clippy -p l400 --all-targets -- -D warnings
./scripts/test/test_no_v1_silent_stubs.sh
```

Regresión y release de laboratorio:

```bash
cargo clippy -p os400-tui --all-targets -- -D warnings
./scripts/test/test_phase1_object_core.sh
./scripts/test/test_objects_v1_demo.sh
./scripts/test/test_toolchain_v1_demo.sh
./scripts/test/test_workload_demo.sh
./scripts/test/test_admin_data_demo.sh
./scripts/test/test_loader_modes.sh
./scripts/test/test_l400_backup_restore.sh
./scripts/test/test_l400_upgrade_metadata.sh
./scripts/test/test_console_login_flow.sh
./scripts/test/test_release_rc.sh
RUN_E2E_INSTALL=1 ./scripts/test/test_release_rc.sh
```

El gate futuro debe incorporar paquetes y suites de compiladores nuevos, contrato compartido, loader y mantenimiento según F03. No usar `cargo build` genérico como sustituto: el workspace incluye el target eBPF. Los tests privilegiados/instalación se ejecutan sólo en laboratorio descartable preparado.

Las suites de aceptación por requisitos, concurrencia/crash, DSPF/PRTF, lenguajes y recuperación completa son entregables por construir. No se presentan nombres de scripts futuros como si ya existieran. Un scanner de stubs complementa, pero no reemplaza, las pruebas de comportamiento.

## 8. Aplicación y recorridos de aceptación

La aplicación de referencia es una gestión pequeña de clientes, artículos, pedidos, existencias y movimientos. Incluye búsqueda mediante LF/subfile, alta/modificación de pedidos, validación de existencias, decimales monetarios, transacción entre cabecera/detalle/stock, reporte y cierre batch. Debe instalarse desde fuentes y datos reproducibles.

El reparto mínimo prueba integración: CL controla compilación/ejecución/cierre y mensajes; RPG implementa interacción y registros; COBOL un proceso batch de negocio; C un servicio llamado por los otros lenguajes; SQL consultas y operaciones embebidas. Los resultados esperados se fijan antes de implementar. No se exige que fuentes IBM ajenas compilen sin cambios.

| ID | Recorrido y resultado observable |
| --- | --- |
| A01 | Instalar en disco vacío, configurar red/fecha, crear credencial, completar IPL y entrar local/remotamente. Todos los servicios requeridos y el perfil efectivo son visibles; no se necesita checkout ni shell. |
| A02 | Crear perfiles/grupos y biblioteca de aplicación; resolver objetos homónimos por tipo/biblioteca, alterar library list y comprobar `QTEMP` aislado. Otorgar/revocar autoridad y verificar decisiones/auditoría en dos sesiones. |
| A03 | Crear fuente/miembros, editar CL/RPG/COBOL/C/DDS/SQL, compilar, navegar un error, corregir, depurar y ejecutar. Listados en spool y programas catalogados; probar llamada entre lenguajes y binding incorrecto. |
| A04 | Dos usuarios operan pedidos simultáneos por DSPF/subfiles; SQL y acceso nativo comparten datos. Verificar decimales, claves duplicadas, locks y rollback al fallar entre cabecera, detalle y stock. |
| A05 | Enviar cierre batch, retener/liberar cola y job, limitar concurrencia, cambiar prioridad, terminar un job y revisar su resultado. Reiniciar scheduler y comprobar pendientes, logs, spool y ausencia de repetición silenciosa de efectos. |
| A06 | Provocar un error de aplicación capturado con `MONMSG`, mensaje de escape no capturado y consulta a operador; responder desde `QSYSOPR`. Enviar/recibir DTAQ con espera y timeout; verificar data area y contextos de job. |
| A07 | Generar reporte PRTF paginado con totales; retener/liberar, cambiar output queue, visualizar, imprimir/exportar, aplicar retención y denegar acceso de otro usuario sin autoridad. |
| A08 | Intentar acceso por comando, programa, SQL, TUI y acceso Linux directo sin autorización; manipular identidad/metadata dentro del modelo de amenaza. Verificar denegación y auditoría, incluso tras revocación y cambio de perfil. |
| A09 | Guardar bajo carga consistente, borrar un objeto de prueba, restaurarlo selectivamente y comparar. Corromper una copia y comprobar rechazo. Recuperar en máquina limpia y validar journal, datos, autoridades y recursos dependientes. |
| A10 | Cargar/aplicar PTF válido, rechazar firma/requisito inválido, interrumpir apply, recuperar o revertir y reiniciar. Migrar una versión anterior, probar la política de vuelta atrás y verificar inventario/servicios/datos. |
| A11 | Operar una jornada usando estado del sistema, mensajes, valores, almacenamiento, servicios, soporte y apagado. Repetir recorridos críticos en perfiles certificados; fallos de capacidad se muestran con causa y acción de recuperación. |

F11 verifica automáticamente donde sea posible y F12 repite desde la experiencia humana. Se conservan sesiones/logs y comparaciones de datos, no sólo capturas de pantalla. Los porcentajes de autonomía no excusan el fracaso de ningún recorrido crítico.

### A12/A13 — aceptación futura diferida

Fuera de A01–A11 y del cierre de la versión actual. Se conserva la definición
para cuando se retomen R16/R17; hoy **NOT_EXECUTED** y sin implementación protocolaria.

| ID futuro | Recorrido futuro conservado, sin obligación actual |
| --- | --- |
| A12 | Ejecutar el **100% de las funciones de Code for IBM i oficial** con VS Code real contra Linux/400: todos los comandos, providers, configuraciones, acciones, APIs, deployment, debug y terminal en sus modos/condiciones, verificando UI y estado remoto independiente. Referencia/inventario versionados y cierre semántico/runtime; sin mocks, features omitidas o sólo tests en proceso. Véase [R16 y matriz](client-compatibility-requirements-20261023.md). |
| A13 | Cliente TN5250 real conecta por TCP/IP, negocia Telnet/BINARY/EOR/TTYPE y opera flujo de datos 5250, campos/teclas/modelos/encoding/sesión/aplicación; también desde el cliente lanzado por Code for IBM i. Captura de protocolo y resultados, sin winax/SNA/APPC ni sustitución por TUI SSH. [Contrato y matriz](../architecture/TN5250-requirement-and-gaps.md). |

## 9. Riesgos y acciones tempranas

| Riesgo | Consecuencia | Acción y gate límite | Responsable |
| --- | --- | --- | --- |
| Conservar un motor que no sostiene transacciones/SQL/miembros | Reescritura tardía y pérdida de consistencia. | Prototipo D04 y elección/migración antes de G02. | Datos. |
| Confundir xattrs, variables de entorno o marca de compilador con autoridad confiable | Escalada o bypass por rutas nativas. | D02/D03, identidad autenticada, protección de metadata y pruebas negativas G04/G11. | Seguridad/runtime. |
| Construir RPG/COBOL y DSPF sin medir viabilidad | Mayor cuello de botella de esfuerzo y fidelidad. | Corpus de aceptación y prototipos D07/D08 antes de G02; recursos especializados en F03. | Toolchain. |
| Multiplicar comandos sobre contratos inconsistentes | UI familiar con comportamiento distinto entre entradas. | Esquema único y contratos G03; pruebas cruzadas permanentes. | Runtime/experiencia. |
| Jobs reiniciados duplican efectos o backup combina estados incompatibles | Datos de negocio incorrectos al recuperar. | D05/D10, puntos de consistencia y fallos inyectados G05/G09. | Runtime/datos. |
| Incompatibilidades de libc, kernel, eBPF, ZFS o empaquetado | No se obtiene una distribución instalable. | Instalación mínima D09 antes de G02; laboratorio reservado G03. | Plataforma. |
| Aceptar mocks y skips como evidencia del producto | Release aparente sin flujos reales. | Inventario de pruebas F00; suites reales G11 y aceptación independiente G12. | QA. |
| Alcance mayor que la capacidad del equipo | Plan sin ejecución sostenible. | Estimación por paquetes G03; hitos internos explícitos y control formal de cambios. | Producto/líder técnico. |

## 10. Trazabilidad y documentos de trabajo

Los siguientes documentos son entregables previstos, no archivos cuya existencia se afirme en esta revisión. Pueden agruparse para evitar burocracia, pero deben conservar IDs y evidencia:

| Artefacto previsto | Fase responsable | Contenido mínimo |
| --- | --- | --- |
| `docs/plan/baseline.md` | F00 | Inventario, evidencia actual, diferencias docs/código, reutilización y pruebas pendientes. |
| `docs/plan/requirements.md` | F01 | Requisitos atómicos, subconjuntos, NFR, tareas por rol y diferencias respecto de referencia. |
| `docs/architecture/` | F02/F03 | ADR D01–D10, contratos, esquemas, versiones, máquinas de estado y amenazas. |
| `docs/plan/verification_matrix.md` | F03–F13 | Requisito → referencia → decisión → implementación → prueba → perfil → resultado → evidencia → gate. |
| `docs/plan/work_packages.md` | F03 | Paquetes, responsables, dependencias, estimación, recursos y calendario. |
| `docs/plan/gates/` | Cada fase | Actas de revisión, defectos, versión evaluada y decisión de avance/reapertura. |
| `docs/COMMAND_MATRIX.md` | F00–F13 | Comando/parámetro/ruta, madurez real, autoridad, ayuda, referencia, delta, pruebas y perfil. |

El próximo paso ejecutable es F00. Su resultado permite cerrar requisitos y decisiones con evidencia, sin descartar automáticamente lo construido ni perpetuar decisiones que no sirven al objetivo.

## 11. Referencias de semántica

La documentación IBM sirve para definir comportamiento observable. Las decisiones de implementación son propias de Linux/400. Cada requisito deberá citar la página específica, versión consultada, resumen propio, semántica adoptada, diferencias y pruebas; no basta enlazar el portal general ni copiar documentación extensa.

Referencias consultadas para esta revisión; la trazabilidad detallada se completa en F01/F03. Algunas páginas de IBM sólo fueron accesibles mediante su contenido indexado oficial; los contratos de cada feature deben contrastarse con la documentación completa al fijar sus requisitos.

| Dominio | Fuente oficial | Uso en el plan |
| --- | --- | --- |
| Bibliotecas y contexto | [Library lists — IBM i 7.6](https://www.ibm.com/docs/en/i/7.6.0?topic=libraries-library-lists) | R02; resolución y contexto de trabajo. |
| Comandos | [IBM i commands — 7.6](https://www.ibm.com/docs/en/i/7.6.0?topic=concepts-i-commands) | R01/R04; sintaxis, prompting y ayuda. |
| Seguridad | [Special authorities — IBM i 7.6](https://www.ibm.com/docs/en/i/7.6.0?topic=authority-special-authorities) | R03; separar capacidades de administración y acceso a objetos. |
| Mensajes | [Messages — IBM i 7.6](https://www.ibm.com/docs/en/i/7.6.0?topic=concepts-messages) | R06; mensajería integrada y operador. |
| Work management | [Work management — IBM i 7.6](https://www.ibm.com/docs/en/i/7.6.0?topic=management-work) | R05; entrada, ejecución y terminación de trabajos. |
| Archivos | [File types — IBM i 7.6](https://www.ibm.com/docs/en/i/7.6.0?topic=management-file-types) | R07/R10; archivos de datos, pantalla, impresora y save. |
| Catálogo de datos | [SYSFILES — IBM i 7.6](https://www.ibm.com/docs/en/i/7.6.0?topic=services-sysfiles-view) | R07; relación entre PF/LF y objetos SQL. |
| Transacciones | [Commitment control — IBM i 7.6](https://www.ibm.com/docs/en/i/7.6.0?topic=integrity-commitment-control) | R07; commit/rollback, ámbitos y journaling. |
| Pantallas | [DDS for display files — IBM i 7.6](https://www.ibm.com/docs/en/i/7.6.0?topic=dds-display-files) | R10; descripción externa de aplicaciones. |
| Programas y servicios | [ILE Concepts — IBM i 7.6, PDF](https://www.ibm.com/docs/en/ssw_ibm_i_76/pdf/sc415606.pdf) | R08/R09; módulos, binding y contexto de ejecución. |
| RPG | [ILE RPG Programmer’s Guide — IBM i 7.6, PDF](https://www.ibm.com/docs/en/ssw_ibm_i_76/pdf/sc092507.pdf) | R09; subconjunto de lenguaje, archivos, compilación y depuración. |
| COBOL | [ILE COBOL Programmer’s Guide — IBM i 7.6](https://www.ibm.com/docs/en/i/7.6.0?topic=cobol-ile-programmers-guide) | R09; lenguaje, I/O, llamadas y excepciones. |
| Spool | [Work with Spooled Files — IBM i 7.6](https://www.ibm.com/docs/en/i/7.6.0?topic=w-work-spooled-files) | R11; contrato operativo independiente del backend. |
| Save files y tipos | [QUSCRTUI, extended attributes — IBM i 7.6](https://www.ibm.com/docs/en/i/7.6.0?topic=q-create-user-index-quscrtui) | D01; distingue tipo `*FILE` de atributos como SAVF/DSPF/PF/LF. |
| Diferencia de spool | [QSPL Physical File Damage — IBM Support](https://www.ibm.com/support/pages/node/644699) | D01; no confundir `*SPLF` propio con la representación interna IBM. |
| Respaldo operacional | [GO SAVE menu options — IBM i 7.6](https://www.ibm.com/docs/en/i/7.6?topic=command-go-save-menu-options) | R13; alcance y condiciones de los procedimientos de guardado. |
| Instalación y actualización | [Installing, upgrading, or deleting IBM i and related software — 7.6, PDF](https://www.ibm.com/docs/en/ssw_ibm_i_76/pdf/sc415120.pdf) | R14/R15; ciclo de mantenimiento e instalación integrada. |
| Correcciones/PTFs | [Recommended fixes — IBM Support](https://www.ibm.com/support/pages/ibm-i-support-recommended-fixes) | R14; inventario y organización del mantenimiento, no paquetes binarios para Linux/400. |

| Cliente oficial IDE | [Code for IBM i 3.0.13, commit371833c](https://github.com/codefori/vscode-ibmi/tree/371833c4322563f109beb7003ad96aa32127f48f) | R16/A12 **futuros, diferidos**; [pin, inventario, brechas y criterio100%](client-compatibility-requirements-20261023.md). |
| TN5250 TCP/IP | [RFC1205](https://www.rfc-editor.org/rfc/rfc1205.html), [RFC4777](https://www.rfc-editor.org/rfc/rfc4777.html) y [contrato/manual de flujo5250](../architecture/TN5250-requirement-and-gaps.md) | R17/A13 **futuros, diferidos**; negociación Telnet y datos5250 con cliente real, sin winax/SNA/APPC. |

Progreso F05/R05 D05AE (2026-10-11): causas de interrupción separadas, procesos
acotados y recuperación terminal comprobados; timeout cliente/sesión distinguido
respecto al runner. No se amplió TIMEOUT1..30. Falta definir presupuesto persistente
para duración prolongada y su relación con hold, reinicio, steps y recursos agregados;
ver [D05AE](../architecture/D05AE-bounded-call-lifecycle.md). Gates maestros siguen abiertos.

F05/R05 D05AF (2026-10-12): presupuesto finito del host capturado para job/serie/
cursor, default intacto y configuración optativa de integración; seguimiento desde
otra sesión, cancelación inmediata de SQL y recuperación sin replay. La adaptación
no mapea CPUTIME/MAXTMPSTG a límites Linux ni sustituye recursos agregados o su gate
full. Clase explícita sigue reduciendo TIMEOUT; caminos con presupuesto lógico AS
que requieren clase no se declaran habilitados para >30s. Ver
[D05AF](../architecture/D05AF-finite-batch-host-budget.md) y evidencia en resume.
