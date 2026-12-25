# F05–F13: inventario por circuitos,20/10/2026

Estado actualizado22/10/2026 desde D11F publicado `6673044` y D11M con32lifecycle/11carreras/18cortes/3reaperturas release locales (RC all PASS1303Rust/166,363s, sin instalación).
D11N añade búsqueda LF exacta/paginada en fuentes C/CL y flag optativo, aún sin
compilar/integrar;70pruebas Python puras y4guards/help PASS. No hereda los gates
de D11M. Todos los circuitos siguen parciales. El historial inferior conserva restricciones
y evidencias de cada fecha; el [mapa vigente](f05-f13-milestone-map-20261021.md)
distingue D11F publicado y D11G/H/I calificado nativamente en D11M, aún local.

| Circuito/fases | Desarrollo pendiente en Cloud | Prueba/aceptación externa pendiente |
| --- | --- | --- |
| Jobs y recursos (F05/F08/F11) | registry interactivo/batch completo,reconciliación operacional,políticas y cuotas agregadas,contabilidad/cgroups integrada,operación de logs | enforcement cgroups/perfil full/UIDs reales,soak/carga/powerloss y operación instalada |
| Mensajes,MSGF,MSGQ,data areas,DTAQ (F05/F09) | escape MSGF/destinos generales,cursor/selección/retención operacional completa,cuotas globales/perfil,tipos/ABI/locks/transacciones/migración;restauración de otros objetos/bibliotecas y backup coordinado del catálogo/componentes | multiusuario real,enforcement/persistencia instalada,backend/host/identidad de recuperación reales |
| Spool,writers,pantallas yreportes (F05/F07/F08/F09) | retención/routing/lifecycle operacional,destinos reales,DDS DSPF/PRTF con campos/indicadores/subfiles ypaginas/totales conducidos por programas | dispositivos/destinos autorizados,terminales yoperadores de referencia,enforcement real |
| PF/LF,SQL,commitment yjournal (F06/F09) | accesspaths/rebuild/reorganización/overrides completos,JRN/JRNRCV activo/vínculo/rotación/retención/replay/puntos de recovery,migración ytransacciones de aplicación completas; D11G/H/I implementan alta/edición/cancelación/cierre de pedidos, maestros con revisión y recepción de stock, D11M pasa32controles nativos,11carreras/18cortes/3reaperturas del modelo acotado release; recovery global pendiente | D11F ya calificó concurrencia/reaperturas en PG18.6 aislado; ORDAPP release tiene concurrencia/reinicio local D11M; faltan servicio operativo, cortes COMMIT en vuelo/powerloss y migración con datos y dominios autorizados |
| Fuentes,toolchain yapp multilenguaje (F07/F11) | operaciones de fuentes masivas/proyecto,campos editables ysecuencias,módulos/ILE/SRVPGM/binding/activación,ABI por referencia,RPG/SQL embebido/debugger, app general §8/A04; calificar D11N búsqueda LF C/CL ya implementada en fuentes; luego pantallas/informes del D11G/H/I acotado y requisitos generales | toolchains enrootfs real inclGnuCOBOL/ARM64,VM/hardware/lenguajes ygates independientes;LLVM opcional bloqueado |
| Consola yadministración integrada (F08/F12) | menús porrol/GO,ayuda con causa/recuperación,multiselección yoperaciones integradas,administración almacenamiento/red/servicios/valores yshutdown | terminal local/remota real,operadores/admin/programadores ajenos ala implementación,A01-A11 sin shell |
| Save/restore,migración yPTF (F09/F10/F11) | SAVOBJ/SAVLIB/SAVSYS/RST,consistencia coordinada catálogoFS/DB/jobs/mensajes/spool,restore selectivo/remapeo revisado,migración,PTF firmado/aplicar/remover/recovery | otra máquina/disco/boot,cortes porfase,RPO/RTO datasetreal,raíz deconfianza yfirma autorizadas;sin claves nuevas |
| ISO/instalación/IPL/rescate (F10/F11) | completar circuito autenticación→C→batch/WRKACTJOB→PG→install→persist→reboot,rescate integrado,bootstrap/migración/PTF/jobs enorden ycomponentes versionados | QEMU/ARM64 protegido/BPF/LSM/ZFS/UID/cgroups yOracle/hardware bloqueados;SignOn ytests históricos no acreditan ISO |
| Calificación,aceptación yoperación sostenida (F11/F12/F13) | integrar aplicación/matriz completa,defectos/soak/fallos,manuales porrol/soporte/licencias/retención/migración;preparar candidato inmutable | A01-A11 porroles independientes sobre mismo candidato,publicación/firmas/promoción explícitas fuera deeste encargo;GitHub REST/publicación WIP ya verificados; cuotas CI/proveedores y aceptación pendientes |

La columna externa no convierte en completos los faltantes de desarrollo.
JOBPTY/RUNPTY/aging,MSGF lifecycle ysu control CMD ya implementados no se repiten.
Un checkpoint de desarrollo,SignOn aislado o una suite local no acepta ISO/F05-F13.
Sin alcance v2, claves, permisos, servicios o promoción nuevos. Andrex es ahora
el entorno de desarrollo autorizado; el transporte respondió22/10 al retomar D11G.
D11F6673044 está publicado en WIP/PR17 draft/develop. Descripción PR denegada y
Actions404 no se reintentan; no ampliar su alcance a publicación estable/CI.
D11M aporta calificación nativa release real; RC all PASS1303Rust/166,363s, sin instalación. Todo queda local
hasta revisión del checkpoint; no hay push autorizado.
No se atribuyen al nuevo código las suites de D11F. Las restricciones históricas
siguientes no sustituyen este estado ni autorizan modificar el host.

Inventario cerrado antes de editar. Capacidad elegida y completada después:
[D07AH](../architecture/D07AH-source-project-clone.md),copia completa SRC con
integridad/PDM/SEU/compilación C-CL-GnuCOBOL/edición aislada/CALL/reinicio y replay.
Ese parcial tiene43checks y336regresiones PASS;los demás pendientes de cada fila
continúan. El core aprobado se reutilizó por instrucción expresa,con entradas
verificadas;RC local restante PASS,sin aceptación ISO.

Después se completó [D05BK](../architecture/D05BK-message-definition-backup.md):
checkpoint formato2 incluye/valida las dependencias MSGF de mensajes vivos y
restore exige el catálogo independientemente restaurado.34checks nuevos y191
regresiones PASS;no recrea MSGF ni cierra el backup coordinado restante de F09.

[D05BL](../architecture/D05BL-integrated-message-restore.md) completa el parcial de
restore explícito de MSGF ausentes y mensajes por journal recuperable;44checks
nativos y244regresiones PASS. MSGQ/bibliotecas,otros objetos y coordinación con
DB/jobs/spool/sistema siguen pendientes. No equivale a restore de sistema completo.

[D05BM](../architecture/D05BM-message-queue-restore.md) completa otro parcial
coherente de F05/F09: restore optativo de MSGQ referenciadas faltantes con carrier
vacío acreditado, combinado con MSGF/mensajes, incluido historial retirado y replay.
62checks nativos y161regresiones PASS. Bibliotecas, carriers sin bytes capturados,
otros objetos y coordinación DB/jobs/spool/sistema siguen pendientes; no SAVSYS
ni migración/aceptación ISO. Las demás filas siguen abiertas.

[D05BN](../architecture/D05BN-message-library-restore.md) cierra el parcial de
bibliotecas privadas referenciadas ausentes con MSGQ/MSGF/mensajes seleccionados,
inventario staged revalidado y recovery por subárbol/archivo/componente.
52checks nativos y223regresiones PASS. Sólo envoltorios y objetos capturados:
no SAVLIB/QSYS/otros objetos/bytes no guardados, ni coordinación DB/jobs/spool o
aceptación instalada. Las otras filas siguen abiertas.

[D05BO](../architecture/D05BO-msgf-escape.md) cierra otro parcial original F05/F07:
escape MSGF1..3 de nivel actual, CPF numérico literal/expansión autorizada,
CL/C/MONMSG/CALL con CMD83/F4 y ausencia de efectos durables.42checks nativos y
237regresiones PASS. Destinos/colas de programa generales e IDs no CPF,los demás
gaps de mensajes y las otras filas siguen abiertos; sin aceptación real/ISO.

[D05BP](../architecture/D05BP-dtaq-library-restore.md) completa la dependencia de
biblioteca privada capturada ausente en restore frío de una DTAQ:cola+envoltorio
por un rename NOREPLACE,IDs/metadata/inventario/allocator/capacidades conservados,
staging inesperado preservado ypending rechazado en capture/restore.44checks
nativos y216regresiones PASS. No SAVLIB/QSYS/QTEMP/objetos no capturados,ni backup
coordinado o migración real. DTAARAbackup ylas demás filas siguen pendientes.

[D05BQ](../architecture/D05BQ-cold-data-area-component.md) cierra el componente
frío de un DTAARA CHAR/LGL/DEC:CLI/API capture/verify/restore,objeto ausente ylib
independiente exacta,codec/manifiestos/IDs/NSS/pending/NOREPLACE ystaging seguro.
42checks nativos C/CL/edición/reinicio y222regresionesPASS. NoSAVLIB,coordinación
FS/SQL/jobs/spool/writers,migración entre boots/hosts,locks oABI generales.
Se cierra localmentepor401PR17,sin retry ni publicación nueva;restodelasfilas
continúa abierto. No v2 ni aceptación ISO/full/externa por esteparcial.

[D05BR](../architecture/D05BR-data-area-library-restore.md) completa la recuperación
explícita de biblioteca privada ausente con su único DTAARA capturado, publicación
atómica de subárbol y validación de IDs/inventario/grants/pending.32checks nativos
cubren recuperación independiente CHAR/LGL/DEC, C/CL/edición/reinicio sin DTAQ
auxiliar;264regresiones y RC compuesto9.267sPASS. No SAVLIB ni otros objetos,
coordinación DB/jobs/spool/writers,
migración o aceptación real. Las demás filas continúan abiertas.

[D05BS](../architecture/D05BS-spool-publication-boundary.md) corrige el backup
frío spool/writers con catálogo pending y endurece publicación por generación,
bytes exactos, FDs/nombres e inventario.24checks nativos recorren historial,
writer explícito y reinicio sin replay;14fallas de frontera preservan staging.
297regresiones y RC compuesto9.519sPASS; la fixture DTAQ evita otro clon y
verifica su catálogo exacto.
No restauración de catálogo/efectos externos/migración o checkpoint coordinado;
las demás brechas de cada circuito siguen abiertas.

[D05CD](../architecture/D05CD-batch-history-pages.md) cierra otro parcial original
F05/F08: batch de más de 1024 eventos con páginas conservadas y consulta acotada
DSPJOBLOG FROM/MAXENT. C520 completa bajo límites predeterminados; CMD87 vigente,
integridad física, propiedad y resultados reservados. PASS1287Rust/125Python,
25controles nativos y1261regresiones/31suites;RC10,275s. Retención integral,
registry/recursos físicos y aceptación instalada siguen abiertos. GitHub revalidado
15:13UTC21/10: el401 previo es histórico; publicación WIP/develop sólo tras cierre
probado y recuperación, con refs/cuotas/SHA verificados y sin CI adicional.

[D05CE](../architecture/D05CE-batch-quota-isolation.md) corrige el aislamiento del
rechazo de cuota batch: antes del efecto no marca incertidumbre global y conserva
el resultado exterior reservado y el siguiente job. Corrupción/I/O/resultados
inciertos mantienen la barrera. PASS1290Rust/125Python/19nativos y361regresiones/12suites,
RC10,526s. Frontera de historial sintética con C real, sin afirmar carga16k/ISO/full.
Cuota/formatos/CMD87 intactos; retención integral, recursos y registry siguen abiertos.

[D07AI](../architecture/D07AI-cl-return.md) cierra otro parcial original F07/R09:
RETURN local en PGM/módulos CL text-v1, IF/bucles/MONMSG, continuidad del llamador C
y CPF exacto; operandos inválidos no reemplazan objetos. PASS1294Rust/125Python,
38controles nativos (incluye8retiros de PGM sintéticos) y368regresiones/10suites.
RC10,583s y recuperación por componentes en cierre Cloud, nuevoclc1+coldbase5, no SDK27
completo. No RTNVAL/ILE general/LLVM/RPG/SQL/DSPF/PRTF o aceptación instalada;
CL completo y el resto de las filas continúan pendientes. Cuotas/remoto se
revalidan antes de publicar la WIP draft/develop; sin promoción o CI adicional.

[D07AJ](../architecture/D07AJ-cl-loop-control.md) completa LEAVE/ITERATE sin
operandos al bucle CL más interno, con IF/DO/MONMSG, diagnósticos de ámbito y
preservación de reemplazos fallidos, CPF y llamador C. PASS1298Rust/125Python y
32nativos (cinco retiros de PGM sintéticos),406regresiones/11suites yRC11,101s
PASS; recuperación en cierre Cloud. No etiquetas/DOFOR/GOTO/ILEgeneral o aceptación instalada; CL completo y
las otras brechas originales de la fila F07/R09 permanecen abiertas.

[D07AK](../architecture/D07AK-cl-inline-conditionals.md) cierra otro parcial F07/R09:
IF inline recursivo en THEN/MONMSG, predicados/CPF y tipos/helpers/ámbito de controles
validados a toda profundidad con tope32. PASS1302Rust/125Python/40nativos (siete
retiros de PGM sintéticos),438regresiones/12suites yRC11,869s PASS. Respaldo SDK6 y fuente
por blobs de Git independiente más sparse2/35tests, sin otro checkout físico
completo. No nuevo ELSE/SELECT/ILEgeneral, CL completo o aceptación ISO/full.

[D11A](../architecture/D11A-order-close-application.md) integra un cierre de órdenes
C/COBOL/CL desde cuatro fuentes catalogadas, batch y spool con informe decimal,
control, recibos, fallo parcial/reparación/reintento y reinicio. PASS32nativos y
core1302Rust/125Python;328controles/nueve regresiones yRC10,849s PASS,
restauración en cierre Cloud. El
[mapa actualizado](f05-f13-milestone-map-20261021.md) compara los nueve circuitos
y prioriza persistencia/recuperación tras este kit. Subconjunto de aplicación
F11, no PF/SQL de negocio, stock transaccional, RPG/DSPF/PRTF ni aceptación ISO/full.

[D11N](../architecture/D11N-reference-lf-search.md) ya calificado en Cloud release:
SEARCH/FINDRUN C/CL con tres LF/PG17.11, once casos de páginas y tres reaperturas
quiescentes,8PF/21IDs y siete artefactos congelados.1303Rust/378offline/RC compuesto
PASS; sin recontar carreras/cortes D11M18.6 ni afirmar ISO/full. La carrera de cierre
de historial del fixture quedó explicitada; crash durante su publicación continúa
como brecha F09. Código GitHub prioritario, sin nuevo bundle repetitivo.
