# F05 — Matriz de DTAQ cloud, 2026-10-11

Continuación21/10/2026: [D11A](../architecture/D11A-order-close-application.md) agrega un kit de cierre de
órdenes e importador autenticado desde cuatro fuentes catalogadas. Compila C,
COBOL con copybook explícito y driver CL, ejecuta batch y publica informe decimal
exacto (63,17 + 6,32 = 69,49), con control, CPF, recibos y reparación/reintento
sin duplicar efectos. PASS1302Rust/125Python/formato/buildoffline/Clippy/terminal y
32controles nativos; 328controles de nueve regresiones y RC10,849s PASS.
Recuperación por componentes en cierre Cloud.
Nuevo importador; SDK27/CMD87/ABI/formatos/lockfile intactos. El
[mapa F05–F13](f05-f13-milestone-map-20261021.md) prioriza integración de
persistencia/recuperación tras este parcial F11/F07/F05. Dataset sintético, sin
base PF/SQL de negocio, stock transaccional, RPG/DSPF/PRTF o aceptación ISO/full.

Continuación21/10/2026: [D07AK](../architecture/D07AK-cl-inline-conditionals.md) compila IF inline recursivos
en THEN y MONMSG EXEC, conservando predicados/CPF, tipos y ámbito de transferencias.
Inventario recursivo y límite32 rechazan instrucciones ocultas inválidas antes de
reemplazar objetos. PASS1302Rust/125Python/40nativos (siete retiros de PGM sintéticos);
438controles de doce regresiones y RC11,869s PASS. Recuperación SDK6 y fuente por todos los blobs del
Git independiente más checkout sparse de dos archivos para35tests, sin otra copia
completa de fuentes. CMD87/ABI/formatos/lockfile intactos; ISO/full y CL completo pendientes.

Continuación21/10/2026: [D07AJ](../architecture/D07AJ-cl-loop-control.md) implementa LEAVE/ITERATE sin
operandos en el DOWHILE/DOUNTIL léxicamente más interno, incluidos IF/DO y MONMSG.
Ámbito/operandos inválidos se rechazan con CPF0006/línea antes de reemplazar
objetos; errores no manejados y continuidad C/módulo se conservan. PASS1298Rust,
125Python y32controles nativos (cinco retiros de PGM sintéticos),406controles de
once regresiones y RC11,101s. Recuperación por componentes en cierre Cloud; clc1+coldbase5, no SDK27 físico
adicional. CMD87/ABI/formatos/lockfile intactos. CL completo y aceptación ISO/full pendientes.

Continuación 21/10/2026: [D07AI](../architecture/D07AI-cl-return.md) implementa RETURN sin operandos como
salida local del PGM o módulo CL text-v1 actual, también en IF/bucles/MONMSG.
El llamador C continúa y conserva CPF; operandos/RTNVAL inválidos se rechazan
antes de sustituir objetos. PASS: 1294 Rust, 125 Python, 38 controles nativos
(incluidos ocho retiros de PGM sintéticos), 368 controles de diez regresiones;
RC compuesto 10,583 s; recuperación por componentes en el cierre Cloud. Sólo clc cambia: nuevo
clc1 más cinco dependencias restauradas del ZIP anterior, sin otra copia SDK27.
CMD87/ABI/formatos/lockfile intactos. CL completo, LLVM y aceptación ISO/full pendientes.

Continuación 21/10/2026: [D05CE](../architecture/D05CE-batch-quota-isolation.md) evita que un rechazo de
intent por cuota del historial, validado antes del efecto, pierda el resultado
CALL reservado y bloquee todo el supervisor batch. Sólo ese rechazo interno
conocido permite continuar; corrupción/I/O/resultado incierto mantienen el bloqueo.
C real con frontera sintética termina Failed/Exit7 y el siguiente C completa;
otra raíz corrupta sigue Interrupted. PASS: 1290 Rust, 125 Python, 19 controles
nativos, 361 controles/12 regresiones y RC 10,526 s. Recuperación por componentes
en el cierre Cloud. Cuota/CMD87/formatos/ABI/límites intactos; no aceptación ISO/full.

Continuación 21/10/2026: [D05CD](../architecture/D05CD-batch-history-pages.md) permite que trabajos batch
finitos crucen el antiguo límite de 1024 eventos: páginas inmutables enlazadas a
job/sesión, resultados reservados y consulta DSPJOBLOG con FROM/MAXENT acotados.
CMD87 exige definición actual, sin truncar ni repetir efectos. PASS: 1287 Rust,
125 Python, 25 controles nativos C520/CL/CLI y 1261 controles de 31 regresiones;
RC compuesto 10,275 s. SDK27 y recuperación fuente por componentes en cierre local;
no segundo clon completo. GitHub revalidado tras el 401 histórico; publicación sólo
a WIP draft/develop con cuotas/divergencias/SHA comprobados. Retención integral,
recursos/cgroups físicos y aceptación ISO/full continúan pendientes.

Continuación 21/10/2026: [D05CC](../architecture/D05CC-interactive-history-cli.md)
muestra tablas de historial en CLI para descubrir ID→seleccionar→leer CPF/eventos.
Respuesta cacheada sin replay; errores sin filas, otros comandos iguales. PASS:
1281 Rust, 125 Python, 23 controles nativos, 147 de cinco regresiones y RC
en 10,571 s; recuperación
CLI1 con base26 reutilizado y fuente en cierre local. Sin cambios de servicio,
CMD86/ABI o aceptación instalada. Presupuesto previo 80/338, reservas 256/512 intactas.

Continuación 21/10/2026: [D05CB](../architecture/D05CB-interactive-history-triage.md)
completa descubrimiento propio por CLASS→selección de ID→consulta clasificada.
Filtros existentes antes del paginado, clasificador común, CLASS/MATCHES añadidos,
primeras seis columnas y CMD86 intactos. Identidad, autoridad, integridad física
y límites conservados; PENDING/OPEN no prueban efecto o liveness. PASS: 1279 Rust,
125 Python, 28 controles nativos C/CL/CLI, 657 de 15 regresiones y RC en 11,027 s;
SDK restaurado con mismos 28 PASS; recuperación fuente en cierre local.
Sin retención automática, métricas host, multiUID real o aceptación ISO/full.

Continuación 21/10/2026: [D05CA](../architecture/D05CA-native-system-status.md)
corrige CPF9898 del despacho `WRKSYSSTS` nativo. Informa configuración y estados
persistidos autorizados. C/CL configurado y TUI ligado conservan CPF sin fallback
al colector local. Las cuatro métricas del host son NULL; no hay muestreo ni fuente
alternativa. PASS: 1276 Rust, 125 Python, 26 controles nativos, 631 controles de
14 regresiones y RC en 10,273 s. SDK restaurado: mismos 26 PASS; fuentes verificadas
en el cierre local. CMD86/NO_PARAMS, formatos y CABI intactos. G08 completo,
métricas host, ISO y full siguen sin aceptación.

Continuación21/10/2026: [D05BZ](../architecture/D05BZ-interactive-session-inventory.md)
completa descubrimiento→selección→consulta del historial interactivo propio sin
conocer IDs porfilesystem.SESSION(*ALL) lista128filas propias con ordinal fresco;
OPEN/CLOSED/FAILED yEVENTS/PENDING son observaciones,no procesos/recibos.CMD86,
bootstrap explícito IDpreservado yautoridad/identidadactual;datos inseguros sin
filas parciales.Historia1/2/scheduler16/CABI/policy sin cambio.PASS1268Rust,
125Python,28nativos,1121checks26regresiones/RC10.523s; SDK27restaurados
con mismo28PASS, cierre fuente independiente.Sin purga,registry
completo,multiUID/full/cgroups/ISO oaceptación total.

Continuación21/10/2026: [D05BY](../architecture/D05BY-active-catalog-contention.md)
reproduce CPF3202 en CWAIT10 con CPYOBJ64miembros y corrige adquisición antes de
efectos: WAIT único, asociación+CALL bajo host/CLS capturado y escrituras con
arbitraje1s. Freshchecks tras guard, poison/cancel/timeout cerrados, sin repetir
efectos o respuestas inciertas. PASS1263Rust/125Python/36nativos/771regresiones,
17suites; CMD85/scheduler16/CABI/policy/lockfile intactos. D05BX conserva su alcance
idle y su FAIL histórico; no se reescribe evidencia. RC10.525s y SDK27 restaurados con el mismo36PASS;
cierre fuente independiente. Concurrencia integral/fairness/cgroups/full/ISO todavía abiertos.

Continuación21/10/2026: [D05BX](../architecture/D05BX-idle-catalog-dispatch.md)
corrige sondeo batch que accedía innecesariamente al catálogo sin candidato.
Chequeo previo sólo lectura, claim con reloj/identidad/caps frescos, vencimientos
y aging preservados. PASS1252Rust/125Python/35nativos,442regresiones/RC9.771s;
metadata85/scheduler16
intactos. Se conserva el FAIL de contención con C activo, fuera de la corrección
de sondeo idle: no cierre de concurrencia integral/full/ISO.

Continuación21/10/2026: [D05BW](../architecture/D05BW-profile-active-attempt-limit.md)
completa MAXACTIVE batch por perfil entre JOBQ/SBS, independiente de AS libre.
Control explícito/UID/OBJID/*ALL, hold e incertidumbre reservan, reconocimiento
libera y reducción bajo activos no escribe. PASS1247Rust/125Python/33nativos,
1085regresiones/25suites yRC compuesto11.029s;
Scheduler16/CMD85, transporte/CABI/policy intactos. Frontera fría y otro UID
sintéticos; recursos físicos, sesiones interactivas, multiUID/full/ISO abiertos.

Continuación21/10/2026: [D05BV](../architecture/D05BV-profile-resource-budget.md)
completa el presupuesto agregado lógico de AS batch por perfil entre JOBQ/SBS.
Perfil NSS/UID/OBJID actuales y*ALL, confirmación/UID revisados, reserva durable
activa/held/incierta, espera pendiente y clase capturada inmutable; controles CL
compilados y programas C reales en runtime privado. Scheduler15/CMD84, ABI/policy
sin cambios. PASS1242Rust/125Python/24nativos/1085regresiones/RC compuesto.
El otro UID y la frontera de crash son sintéticos: no aceptación física cgroups,
RSS/CPU, multiUID, ARM64 o ISO. Recursos completos y coordinación siguen abiertos.

WIP. Esta matriz consolida D05Z/D05AA/D05AB/D05AC y únicamente sus recorridos
cloud con datos sintéticos; no aceptación G05 ni producto completo. La evidencia
nativa usa peers Linux reales y rendering TestBackend, no certifica terminal,
operador independiente, IBM remoto, sistema instalado o kernel full.

Continuación2026-10-18: [D05AJ](../architecture/D05AJ-fifo-binary-receive.md)
añade recibo FIFO binario acotado y proyección hexadecimal CL. La matriz no
certifica ABI general, exactamente una entrega ni aceptación instalada.

| Recorrido | Evidencia cloud | Límite pendiente |
| --- | --- | --- |
| FIFO binario vacío/NUL/noUTF8 y límite | Core/C/COBOL/CL, MAXLEN antes del efecto, resize del cache, respuesta perdida sin replay | Sled/WAIT0; pérdida de ACK incierta, sin deduplicación ni ABI CL general |
| EQ/NE/LT/LE/GT/GE, menor calificante/FIFO iguales | Core unit y nativo D05AB; seis operadores vía F8 en D05AC | Colación IBM equivalente no demostrada; bytes propios definidos |
| Peek/view no consumen; read retira sólo primera | Secuencia/clave pre-peek ausente después; conteo restante esperado, clave ajena intacta | ACK durable de aplicación/exactly-once no prometidos |
| LE IBM y restaurar umbral | Ejemplo core, reinicio nativo, TUI repiteLE después de devolverAAA | ABI CL key-data mutable general pendiente; API/tabla distingue ambos keys |
| Vista multiclave y orden | Clave real por fila, pares clave/secuencia, IDs de secuencia únicos, bounded sin consumir | Quotas globales/escala y otros backends pendientes |
| Consulta/efectos preservan contexto | Echo de filtro, OBJID, umbral y operador capturados, send a clave exacta | No sustitución por fila seleccionada ni destino inferido |
| Edición/cancel/recepción | Invalid hex, Tab/Shift-Tab, F12 sin efecto; Enter consume primera actual | Modal no congela productores/consumidores |
| Candidata cambia antes de Enter | Nueva clave inferior: recibo informa seleccionada actual, umbral no se sobrescribe | No snapshot de selección garantizado entre pantalla y efecto |
| Revocación/ID reemplazado | Pausa de confirmación, cambio real de grant/ID, denegación y datos intactos | Enforcement full/LSM y cuentas reales no calificados por fixture |
| ACK/respuesta incoherente | Unit de schema, predicado/ID/umbral/PEEK incoherentes: purga sin replay | Recuperación de efecto desconocido operacional pendiente |
| Recovery/concurrencia | Reapertura, 8consumidores/100entradas, reinicio tras efectos, sin resurrección | Power-loss, migración/restore y transacciones conjuntas no certificados |
| UX80×24/132×27 | Capturas del selector/confirmación/resultado y recorridos auténticos | QA humana/SSH instalado y accesibilidad integral permanecen |

Evidencia del cierre actual: output/validation/cloud-f05-keyed-tui-orders-20261011.
Resultados exactos, limpieza regenerable y respaldo en resume.md. No se suman
conteos históricos ni duplicados; D05AB/D05AA siguen disponibles como evidencia
anterior. Contrato de selección y fuentes primarias en D05AB; no se reinterpretan
las pruebas Java de un candidato como prueba de orden multiclave.

D05AK añade data areas decimales exactas y pruebas nativas/autoridades, sin
cerrar ABI general, migración/backups ni aceptación instalada de esta matriz.

D05AL completa espera FIFO binaria finita por servicio y programas C/COBOL/CL,
con revocación viva, cancelación y catálogo libre entre vacíos. No acredita
registro operacional de waits, fairness o exactly-once.

Continuación19/10: D05AT conserva poison entre requests hasta cierre quiescente;
D05AU añade MAXLEN/HEX keyed y espera cooperativa finita con NSS/permisos/ID por
poll. D07M proyecta el recibo keyed en HEXVAR/KEYVAR/LENVAR locales CL con staging,
sin ABI mutable general. D05AV registra fecha del primer ACK de mensajes y permite
corte BEFORE explícito con KEEP/review; legacy sin fecha se protege en ese modo.
No timer automático, migración/backups DTAQ integrados ni aceptación instalada.

D05AY añade backup físico quiescente de una DTAQ sled0.34.7-default, FIFO1/keyed2,
y restore fresco en el mismo dominio de identidad/NSS/plataforma/boot. Preserva
allocator aun vacía, binarios/secuencias/orden, rechaza locks/poison y no replay.
47 checks CLI/C/CL/reinicio y unidades de blobs/límites; no backup coordinado,
migración entre hosts/versiones, power-loss ni aceptación instalada. El pendiente
integral de la matriz permanece abierto; ver [contrato](../architecture/D05AY-quiescent-dtaq-backup.md).

D05BF (20/10) añade CRTDTAQ MAXLEN opcional1..64512 por entrada sobre FIFO1/keyed2
sled. Es distinto de MAXLEN de recepción. Rechaza antes de allocator/inserción,
conserva legado sin atributo/adopción, anuncia el límite en DSPDTAQ/TUI y lo
valida/preserva en backup manifest1/restore fresco mismo dominio. Metadata80;
69checks nuevos y435regresiones locales PASS, core1169Rust/90Python. Las cuotas
agregadas/globales, número de entradas, fairness, otros backends, transacciones y
aceptación instalada permanecen pendientes; [contrato](../architecture/D05BF-dtaq-entry-limit.md).

D05BG (20/10) añade MAXENTRIES opcional1..4096 por DTAQ sled, compartido entre
claves/productores. Límite lógico separado de MAXLEN; rechaza llena antes de
allocator/efecto sin poison/evicción; sólo consumo libera lugar. Legado no se
adopta. Metadata81, DSPDTAQ/TUI y backupmanifest1 validan/preservan capacidad.
PASS1176Rust/90Python,73checks nuevos y216regresiones, incluido8peers/160envíos/
7lugares. Cuotas globales/perfil/bytes, otros backends, fairness, transacciones y
aceptación instalada siguen pendientes; [contrato](../architecture/D05BG-dtaq-capacity.md).

D05BH(20/10) añade MAXBYTES opcional de payload vivo por DTAQ sled, compartido
entre claves/productores y emparejado con MAXENTRIES explícito para conteo acotado.
Rechaza antes de allocator/efecto, libera sólo al consumir, conserva legado sin
adopción y límites en backupmanifest1/restore fresco. Metadata82/TUI80/132.
PASS1183Rust/90Python,75checks nuevos y216regresiones;8peers/160envíos de2bytes
bajo10bytes admiten5/rechazan155 sin gaps. Cuotas físicas/globales/perfil, otros
backends/transacciones y aceptación instalada siguen pendientes;
[contrato](../architecture/D05BH-dtaq-byte-capacity.md).

## Lo que aún impide cerrar F05

D05BU(21/10) añade opción explícita para contenedores de biblioteca privada
referenciados ausentes con sólo las OUTQ capturadas y spool quiescente. Journal
existente, metadatos/identidades exactos y writers detenidos. PASS1235Rust/
125Python/31checks nativos. Sin QSYS ausente, SAVLIB ni recuperación instalada;
[contrato](../architecture/D05BU-spool-library-restore.md).

D05BT(21/10) recupera OUTQ ausentes capturadas junto al spool quiescente por
opción explícita yjournal Move existente,con bibliotecas iguales independientes.
PASS1231Rust/125Python,27checks nativos,544regresiones yRC. Catálogo clonado ywriter
sintético privado;no root instalado,efectos externos ni recuperación coordinada.
Ver [contrato](../architecture/D05BT-spool-queue-restore.md).

No queda solamente aceptación externa G05. El maestro continúa exigiendo:

- Scheduler/job registry, recursos agregados/cgroups por perfil y políticas/recuperación operacionales completas.
- Mensajería de programa/colas, logging/eventos/severidad, retención y contratos completos.
- Data areas/tipos/ABI generales y DTAQ con backends/quotas/transacciones/migración/backup y operación instalados.
- OUTQ/writers/routing/destinos reales/retención y reconciliación integrada; PRTF depende de F07.
- Gates previos vigentes, instalación/full y QA/operadores independientes A05/A06/A07.

Sólo los recorridos acotados de la tabla tienen evidencia cloud. No ensayar
producción ni crear destino, permiso especial o política para fingir aceptación.
