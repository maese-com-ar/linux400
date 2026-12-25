## Corte terminal — regresión final sobre fe579fa8,26/10/2026

La [matriz final](preliminary-integrated-regression-20261026.md) concilia D07FH y
D05DC con 974 casos Rust, dos módulos CLI COBOL/diez rechazos y doce controles PTF.
Entrada Context2 aislada y consultas calificadas ya están implementadas; la unión
al embedding instalado y operación/migración del registro17 siguen sin cerrar.
No se confunden con sólo falta de tests. Motor/SDK Db2, reglas DDS condicionado,
trust/firma PTF, otros desarrollos generales y aceptación instalada/plataforma
siguen separados. Sólo se corrigió el test BrokenPipe; no otro contrato/capacidad.
Las conciliaciones anteriores conservan su fecha y deben leerse como historia.

## Conciliación vigente — regresión integrada,26/10/2026

La [matriz integrada](preliminary-integrated-regression-20261026.md) contrasta
D07ET–D07FG/D13F/D04C y 944 pruebas Rust+12 controles CLI de este corte. El candidato
concreto C/RPG/COBOL y los perfiles de datos RPG/COBOL se ejecutan nativamente en
aislamiento; motor SQL/locks/datos y eventos siguen sintéticos. Adaptadores PF/LF
RPG finitos, productores genéricos y Context2 COBOL constructor/snapshot/descriptor
ya existen. Sigue **sin código** la entrada/selección instalada del perfil COBOL
combinado sobre Context2, libcob y el retorno lógico. Host/transporte/SQL compartidos
generales ya están conectados; su aceptación instalada sigue pendiente.

Continúan parciales DDS condicionado, lenguaje/ABI generales, AUTL, operación de
registro17/sidecars, pools físicos, retención/log operacional, journal/recuperación
y PTF firmado/aplicar/revertir. SDK/driver Db2 y plataforma son dependencias separadas;
F09 permanece detenido. SLS/TIMI excluidos, Code for IBM i/TN5250 futuros.
Las conciliaciones anteriores son históricas: no deben usarse para volver a
declarar inexistentes interfaces cerradas después de su fecha.

## Conciliación histórica de la preliminar — D07ET,26/10/2026

El estado vigente del recorrido está en [D07ET](../architecture/D07ET-shared-data-context.md),
que incorpora D07ED–D07ES. El código de productores/CLI/imagen C/RPG-FREE1/COBOL,
admisión revisada, residencia/host, Session única, DSPF/DSPF1 y STRSQL/PF/LF/contexto
está conectado; no debe volver a listarse como ausente. Se probó en fixtures,
con compilación estática de los puntos instalados. No hay aún aceptación instalada.

La provisión exige el set concreto de builds/revisión del embedding y bootstrap
revisado de comandos/entradas; un preset de fixture no los reemplaza. Siguen
faltando desarrollo general fuera de los subconjuntos RPG/DDS/ILE y bindings
persistentes RPG PF/LF, el driver Db2 y ciclos operativos completos PTF/journal/
recuperación. Estos últimos no se implementan por este corte ni se atribuyen
indiscriminadamente a F09. Pools/cgroups físicos y multiusuario también siguen
sin aceptación; modelos y conexiones de código existentes no son hardware probado.
SDK/hash/términos/plataforma Db2 son insumos concretos independientes. Instalación,
STRSQL/SQL-PF-LF/pantallas reales, persistencia/reinicio e ISO/full/ARM64 requieren
su aceptación real; el ensayo F09 sigue detenido. SLS/TIMI excluidos y Code for
IBM i/TN5250 futuros diferidos. Ninguna familia R01–R15 está cerrada íntegramente.

Las secciones fechadas a continuación son historia del desarrollo, no reapertura
de tareas ya completadas ni una declaración de funcionalidad total.

# Corte de desarrollo original después de D07DT, D05DB, D13E, D07DS, D07DR, D07DQ, D07DP, D07DO, D07DN, D07DM, D07DL, D07DK, D07DJ, D07DI, D07DH, D07DG, D07DF, D07DE, D07DD, D07DC y D05DA

24/10/2026. Contraste de R01–R15/F05–F13 con los cierres D07DC/D05DA, D07DD, D07DE y D07DF; D07DG precisa el bloqueo documental DDS y D07DH la frontera ABI local. Los cierres son componentes con contrato delimitado; ninguna
familia ni gate queda aceptado de punta a punta. Los párrafos históricos del plan
y `scope-cut-20261023` conservan su fecha, no vuelven a declarar ausente código
que ya fue desarrollado esta noche.

| Circuito original | Desarrollo existente y cierres de esta noche | Código todavía parcial o ausente | Aceptación o insumos distintos del desarrollo |
| --- | --- | --- | --- |
| R01–R04: consola, objetos, perfiles y CL | Catálogo/miembros, autoridades NSS, comandos/F4 y navegación; integración PDM/SEU por componentes | Administración/autoridad general y coherencia de todos los flujos por rol aún parciales; un tipo AUTL no completa sus reglas | MultiUID, revocación, protección Linux directa, BPF/ARM64 y terminal instalada no certificados; no se amplían permisos |
| R05/R12: jobs, colas, recursos | D05CS/CT/CU cierran prioridad y consola JOBQ/presupuestos; D05CV–CY cierran decoder, árbol/capacidad/rutas, membresía persistente y administración lógica de pools | Provisión/join/enforcement físico no implementados; D05DB añade codec/registro calificado y conversor frío16→17 del componente de estado; registry/recursos operativos integrales y migración instalada con sidecars aún parciales | `require_physical_backend` permanece activo. No es sólo falta de tests; necesita adaptador y laboratorio autorizado |
| R06: mensajes, áreas y DTAQ | Componentes persistentes/typed/colas y selección/severidad existentes; D05CZ expone fuente y decisiones ya capturadas de mensajes vivos | Log operacional integral, contratos administrativos/retención/ABI generales aún parciales | Historial/crash F09 excluido, no se reemplaza con otro registro. No cerrar R06 por una vista de mensajes |
| R07: datos y SQL | D04E–G cierran las23 interfaces y orquestación común D1, preservando PostgreSQL; SQL parametrizado/cursores/transacciones por componentes | Driver Db2 real, frontera tipada PF/LF uniforme, atomicidad y migración integral incompletos | [Db2](db2-driver-prerequisites-20261024.md): paquete/términos/SDK y contrato verificable faltan; sin repetir403. Fixtures SQL no aceptan motor |
| R08/R09: entorno y lenguajes | Frontends y backends delimitados, referencias/debugger local y builds; D07CU/CV/CW cierran productor/módulo/contexto COBOL SQL; grupo musl de componentes aprobado y probado; D07DI núcleo residente A3/E2; D07DJ exports/firmas/binder estático formal; D07DK adaptador C nativo; D07DL servicios COBOL nativos con libcob explícita; D07DM exports RPG nativos y consumidor C real; D07DN consumidor RPG DCL-PR nativo; D07DO paquete C y ciclo CRT/DSP/enlace estático; D07DP paquetes COBOL/RPG y directorio local de pins; D07DQ loader C; D07DR loader local COBOL/RPG y SRVIMG; D07DS enlace de imports del cliente RPG desde BNDDIR; D07DT imports acíclicos dentro de productores Rust nativos propios con contexto/presupuesto compartido | Emisión/adaptadores C/COBOL/RPG del perfil de imports de productores y dependencias binarias generales, conexión instalada de imágenes, ABI/ILE general, RPG fijo tradicional y perfiles de datos instalados siguen parciales; no se inventan contratos | Código de worker/PDM/SEU/CALL ya existe. Su aceptación instalada sigue pendiente/excluida donde cruza el circuito detenido; no llamarlo código inexistente |
| R10/R11: DDS, pantalla e informe/spool | D07CX/CY conectan registros al spool; CZ crea/consulta DSPF/PRTF; DA/DB/DC completan entrada/configuración/main y productores C/COBOL/RPG nativo. D05DA añade traslado de salida pendiente entre OUTQ; D07DD/DE/DF cubren intercambio, autoridad y roles de transporte en proceso | DDS condicionado/indicadores/SFLCTL sin definición suficiente; EXFMT/WRITE general, retención y destinos operativos completos no cerrados | Subconjunto de reportes acordado cerrado en código; no seguir agregándole variantes. Main ELF sólo compilados/inspeccionados. Pantalla/impresión/Worker/CALL instalados no aceptados |
| R13/R14: journal, guardar/restaurar y PTF | Componentes de journal/backup; D13D planificación lógica de versiones; D13E conecta verificación de archives de staging con inventario/consola readonly | Consistencia/recuperación global, trust/firma, inventario instalado y apply/remove/migraciones PTF operativos ausentes o deshabilitados | No hay contrato/insumos suficientes para afirmar mantenimiento firmado. F09 denegado no se reintenta ni se reformula por otra persistencia |
| R12/R15 y F10–F13: operación/distribución | Menús/comandos, rootfs/instalador/ISO y soporte existentes por componentes | Integración operacional completa, actualización/IPL/rescate y cierre del producto siguen parciales | Autenticación→C→batch→DB→instalación→persistencia/reboot, ISO/full/ARM64/Alpine requieren aceptación real. SignOn y builds no los certifican |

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

## Actualización D07DI: aprobación y núcleo residente A3 + E2

La decisión de Andrés del24/10 a las13:42:30UTC destrabó [D07DI](../architecture/D07DI-service-residence-a3-e2.md):
residencia de provider por job/versión, autoridad actual antes de ejecutar/devolver,
Busy/reentrada y cierre en drenaje explícito, con consumidor nativo y fixtures.
No sigue pendiente elegir A3/E2. Faltan todavía firmas/exports/binder y loader,
asociación de artefactos y lifecycle instalado; no se presentan como simples tests
pendientes ni se atribuye validez del provider sólo a su hash. El cierre anterior
D07DH de «no otro circuito con contrato» queda superado para este frente por la
aprobación nueva; el inventario de fuentes/SDK/laboratorio conserva sus límites.

## Actualización D07DH: propuesta ABI de servicios y fix del descriptor CL

Cierre posterior de opciones en el mismo documento: A1/A2/A3 y E1/E2/E3,
recomendación **A3 + E2 todavía no adoptada en ese corte histórico**, con efectos de revocación, aislamiento,
estado y reclamación explícitos. La revisión de frentes independientes no
identificó otro circuito con contrato suficiente para cerrarlo bajo las exclusiones
actuales; la matriz indica fuentes, SDK, políticas o laboratorio faltantes.
No se añade código, otro modelo aislado o una nueva calificación por este cierre.

[D07DH](../architecture/D07DH-local-service-abi-proposal.md) separa el enlace
estático y puente de buffers ya existentes de exports de procedimientos, firmas,
referencias vivas y activación aún ausentes. Propone etapas finitas y decisiones
explícitas de autoridad/lifecycle; no implementa esas decisiones o un binder por
este documento. El único código cambiado exige coherencia source/input_0_source
del descriptor CL administrado, con test antes/después y regresiones focalizadas.
No nueva ABI/SDK/loader, aceptación instalada o relajación del objetivo original.

## Actualización D07DG: contrato DDS condicionado/SFLCTL pendiente

[D07DG](../architecture/D07DG-dds-conditions-sflctl-spec.md) no añade desarrollo
funcional: fija qué reglas faltan para una gramática/evaluación y asociación de
subfile correctas. El modelo actual necesita orden físico, condiciones/roles,
estado de indicadores y reglas de I/O/buffer; no basta quitar columnas o renombrar
SubfilePlan. Las aperturas nuevas Condition y SFLCTL dieron403, sin reintentos;
las cuatro fuentes SFL anteriores tampoco se vuelven a solicitar. Insumo mínimo:
secciones oficiales completas autorizadas, con versión, sobre condiciones,
continuidad y operaciones SFL. No se declara subsanado con extractos indexados,
fixtures esperados inventados o la calificación previa de Exchange/transporte.
La frontera instalada/F09 se mantiene detenida separadamente.

## Actualización D07DF: roles del transporte, frontera instalada

[D07DF](../architecture/D07DF-dspf-byte-transport.md) implementa el protocolo de
bytes entre roles de job/terminal, con ruta/secuencia, imagen/eventos originales,
cancel/EOF y cierre explícito, probado con Exchange y RPG reales en proceso.
No es sólo una especificación, pero tampoco es el event loop instalado. Falta
provisión autenticada/asignación de operation, integración del frontend y
cancelación/deadlines asíncronos. La conexión existente del servicio entra a
historial F09; esa parte no se modifica ni se reemplaza con otra ruta. Código
separable cerrado; integración/ejecución instalada continúan excluidas.

## Actualización D07DE: autoridad/lifecycle del intercambio

[D07DE](../architecture/D07DE-dspf-authority-lifecycle.md) completa el wrapper en
proceso sobre catálogo/autoridades actuales: preparado consumido, owner observado
fijado, revalidación de definición y autoridad en present/read/accept y staging
sin copy-out tras revocación. Preserva sólo el CPF remoto efectivamente recibido;
no inventa un mapping local ni cambia el estado FFI. El consumidor RPG real usa
el wire aceptado. No es transporte terminal↔job instalado, correlación de requests
asíncronos, ABI/contexto nativo de entrada o aceptación Worker/CALL. Esas piezas
siguen pendientes de diseño/integración, además de pruebas reales.

## Actualización D07DD: intercambio DSPF en proceso

[D07DD](../architecture/D07DD-dspf-program-exchange.md) aporta el contrato finito
antes faltante de ownership/buffers, transporte explícito de eventos y estado
para un intercambio del programa con Session. API y consumidor C reales bajo
fixture, no sólo otro codec o mock. Con copia sólo en Enter/CF válidos, CA/cancel/
EOF/error sin mutación del programa y sin reintento. Sustento primario indexado y
decisiones locales separados; sin semántica SFLCTL o ABI/ILE inferida.
El protocolo instalado terminal↔job, correlación, autenticación/reautorización,
CPF/lifecycle y Worker/CALL siguen pendientes de contrato/integración, además
de aceptación. No se declaran implementados por esta API segura en proceso.

## Bloque independiente D05DA elegido y cerrado

R11 exige routing de salidas. Antes de D05DA, `Store` separaba `admission_queue`
de `queue`, pero no tenía operación de traslado y `CHGSPLFA` admitía sólo STATUS.
[D05DA](../architecture/D05DA-spool-routing.md) completa esa operación ordinaria
para Ready/Held con ambos OUTQ autorizados, conservando la identidad de admisión
y el payload. Usa el store/decisión atómica existentes; no añade historial,
recuperación, worker, proceso, nuevo destino o permisos. Código y fixtures se
pueden cerrar sin Db2 ni pools físicos y sin reproducir F09.

## Fronteras para elegir otro bloque

Los siguientes hitos útiles no se resuelven con más ejemplos de reportes:
aceptación instalada de las entradas ya producidas; adaptador físico de recursos;
contrato/SDK y driver Db2; contrato DDS condicionado o RPG fijo respaldado;
ABI/ILE general; contrato de trust/inventario/apply PTF; y administración/retención
general aún por descomponer. Cada frente exige verificar su definición y frontera
propia. No se afirma que todo dependa de F09 ni que esos desarrollos estén hechos.

SLS/TIMI siguen excluidos. Code for IBM i100% y TN5250 siguen futuros diferidos,
fuera del cierre de la versión actual. No servicios/instalación/host/credenciales,
merge, tags, releases o Actions por este corte.

## Actualización D07DR

Loader COBOL/RPG local y asociación de imágenes SRVIMG con catálogo/BNDDIR ya
implementados y probados con procedimientos propios en proceso. Sustituye la
mención de loader COBOL/RPG ausente en cortes anteriores. No cierra el loader
operativo instalado ni autoriza artefactos externos; quedan imports generales,
integración del host instalado y política operacional de procedencia. Cierre
lógico y estado privado no equivalen a descarga física ni aceptación instalada.
F09, Db2, pools físicos, DDS condicionado sin fuentes, ISO/full/ARM64 y futuros
conservan sus límites. [Detalle](../architecture/D07DR-managed-service-images.md).

## Actualización D07DS

Cerrado el enlace del consumidor RPG nativo con varios servicios propios mediante
selecciones exactas y BNDDIR fijado, con guardas de dependencia antes de entrar y
antes de aceptar. El flujo probado usa READ COBOL y POST/COUNTER RPG reales.
No significa imports dentro de productores de servicio, ABI/ILE general ni
integración instalada; esos códigos/fronteras siguen pendientes según el
[contrato](../architecture/D07DS-directory-service-imports.md). No se añaden
variantes al loader D07DR ni se cambia F09.

## Actualización D13E

Inventario de staging PTF y su lectura en consola ya consumen el formato canónico
con integridad comprobada y rechazos explícitos. Esto no implementa firma,
inventario instalado, apply/remove o recuperación. Se retiró la falsa inferencia
de APPLIED por texto de log y no se lanzan procesos desde F6/F7. El writer/proc y
F09 no se ejecutan. Los imports de productores todavía requieren contrato
versionado de contexto, distinto del consumidor D07DS; no se usa contexto implícito.
[Detalle](../architecture/D13E-ptf-staging-inventory.md).

## Actualización D05DB

[Registro calificado](../architecture/D05DB-qualified-job-registry.md) cierra el
componente de estado y su conversión en frío con biblioteca/nombre+OBJID, lectura
compatible16 como QSYS, registro/consulta exactos y conservación de todos los
campos históricos/referencias internos. No despacha ni reinterpreta comandos.
El runtime sigue16 y rechaza17: convertir/activar una instalación todavía exige
coordinación de sessions.json, pools, definiciones de catálogo y logs externos.
No basta copiar el candidato sobre state.json. Ese código de integración no se
declara completo ni se ejecuta; F09 sigue detenido, no se crea ruta equivalente.
Imports acíclicos son el próximo bloque técnico seleccionado; AUTL necesita
aprobación específica, recibos no caducan y PTF operativo queda sin habilitar.

## Actualización D07DT

[Perfil prestado](../architecture/D07DT-borrowed-producer-imports.md) cierra un
primer flujo completo de productores Rust nativos propios que importan otros
productores del mismo perfil. Reutiliza residencia/autoridades A3/E2 y guarda
receta/imports explícitos en el artefacto; no es un loader o dispatcher instalado.
C/COBOL/RPG conservan context:none y necesitan adaptadores/emisión y presupuesto
prestado explícitos para participar. No declararlos implementados por el perfil
Rust. Registro17 sigue sólo componente frío; sidecars/integración instalada no
migrados. F09 permanece detenido sin evento original exacto, AUTL sin aprobación
semántica y recibos no caducan ni cambian cuota. Futuros y bloqueos sin cambios.
