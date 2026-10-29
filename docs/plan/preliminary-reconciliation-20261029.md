# Plan preliminar reconciliado — 29/10/2026

Actualización posterior: [composición lógica entera conocida](llvm-known-logical-20261029.md).
157 Rust y47 ejecuciones nativas/92 rechazos PASS; ambos operandos prevalidados,
sin variables/estado dinámico o aceptación global. Retirada de imagen PG exacta
aprobada/ejecutada; bloque512MiB termina~5,44GiB, sin otra poda o bundle.

Actualización posterior: [PostgreSQL/SQL real acotado](pg-sql-revalidation-20261029.md).
67 Rust SQL y14 controles separados del motor PASS; no reatribuir runtime/G06
histórico ni aceptación instalada. Libre~4,13GiB <guard compilación4,5GiB; no
poda adicional. Guard existente, reservas y gates conservados.

Actualización posterior: [IF de bloque/ELSE conocido](llvm-block-else-20261029.md).
151 Rust,17 Python y consumidor actual43 ejecuciones/79 rechazos PASS. CPF y
RETURN conservados, ramas no seleccionadas prevalidadas. Retención de nuevas
copias idénticas evita acumulación; sólo50 ELF históricos específicamente
aprobados retirados. Inputs/status dinámicos y aceptación global siguen abiertos.
PostgreSQL permanece activo; no inferir el alcance actual de Db2 de notas antiguas.

Actualización posterior: [anidación IF inline cerrada](llvm-nested-if-20261029.md).
144 Rust y consumidor actual PASS, profundidad parser32 conservada. Bloques/ELSE,
inputs/status dinámicos y aceptación global siguen abiertos; próxima compilación
no iniciada por capacidad con guards vigentes. No nueva poda.

Actualización posterior: [MONMSG con IF conocido](llvm-handler-if-20261029.md).
139 Rust y consumidor privado actuales PASS; anidación, bloques, inputs/status
dinámicos y aceptación completa siguen abiertos. Sin nueva poda o rebuild.

Actualización posterior: [IF inline con enteros conocidos](llvm-closed-if-20261029.md).
F07/R09 avanzan con predicados literales y THEN simple: 135 Rust actuales PASS;
inputs/status dinámicos y control adicional/aceptación global siguen abiertos.
Sin recompilar dependencias ni podar; nuevo bloque exige presupuesto propio.

Actualización posterior: [RETURN del PGM cerrado y MONMSG](llvm-closed-return-20261029.md).
F07/F11 avanzan en LLVM según C: 129 Rust y consumidor nativo actual PASS; control
adicional, inputs/status dinámicos y aceptación global siguen abiertos. Sin poda.

Actualización posterior: [CPF0006/MONMSG conocidos y retención](llvm-cpf-monmsg-retention-20261029.md).
124 Rust, ocho Python y consumidores actuales PASS; status/inputs/control
dinámicos y aceptación global siguen abiertos. Limpieza92 específica, sin podas futuras.

Actualización posterior: [copias CHAR conocidas y LEN](llvm-char-copy-len-20261029.md).
120 Rust y tres ELF actuales PASS; runtime/inputs/control y aceptación global
siguen abiertos. Sin otra poda o cambio de dependencias; presupuesto cerrado.

Actualización posterior: [CHGVAR literal y consumidor compacto](llvm-literal-assignment-20261029.md).
113 Rust y tres ELF actuales PASS; copias, expresiones, inputs/control y gates
globales siguen abiertos. Sin otra limpieza; guards anteriores preservados.

Actualización posterior: [inicializadores CHAR conocidos y presupuesto específico](llvm-closed-character-20261029.md).
R04/R09 avanzan en un programa cerrado; mutable/inputs/control y la aceptación
global siguen pendientes. Sin otra poda, perfil o dependencia nueva.

Actualización posterior: [capacidad recuperada y LLVM posicional](llvm-positional-capacity-20261029.md).
Original sincronizado, evidencias persistidas y bloque LLVM/dev supervisado;104
pruebas actuales sin nuevo cierre global. Los datos de ENOSPC inferiores son históricos.

Actualización posterior: [primer lowering LLVM literal informativo](llvm-literal-info-20261029.md)
calificado con230 pruebas focalizadas y consumidor real. Resto del plan abierto;
capacidad agotada y sincronización original/remoto pendiente. Los contadores
agregados de los checkpoints previos conservan su fecha y alcance.

El producto preliminar **no está completo**. Este corte compara el alcance
[R01–R15, F00–F13, N01–N08 y A01–A11](implementation_plan.md) con el código y
los recibos del repositorio. Actualiza el [mapa del27/10](development-blocks-20261027.md)
con los incrementos Cloud del29/10; conserva las diferencias de producto y las
dependencias originales. No convierte pruebas de componentes en aceptación de
instalación, usuarios o CI remota.

Base del corte: `38bd0ee396233d46b478a0289bce69ac9cf4028d`.
Avance funcional de esta tanda: `300a0e1`, recorte de las pantallas del depurador
SEU descrito abajo. Los requisitos se clasifican por su alcance completo:

- **Hecho**: incremento acotado implementado y comprobado con evidencia explícita.
- **Probado parcial**: existe implementación y prueba de una parte; queda trabajo
  de código, integración o calificación del requisito completo.
- **Bloqueado**: el siguiente paso concreto depende de un contrato, insumo,
  autorización o entorno ausente. No significa que el código restante exista.
- **Faltante**: no hay implementación o evidencia de cierre en este corte.

No hay aceptación global nueva de G00–G13. Los documentos históricos mantienen
sus fechas, entornos y límites; sus PASS no se atribuyen al head actual.

## Incrementos hechos y alcance de la evidencia

| Incremento acotado | Evidencia disponible | Lo que no demuestra |
| --- | --- | --- |
| Recuperación íntegra de WIP y READ COBOL por clave | [Hash/base/árbol y447 pruebas](cloud-keyed-read-validation-20261029.md); validación completa de WRITE/REWRITE conservada. | DELETE COBOL, semántica IBM general o instalación. |
| Cursores del fixture RPG y perfil de reporte nativo | [Cursores](rpg-cursor-position-evidence-20261029.json), [runner y64 pruebas relacionadas](native-rpg-report-validation-20261029.md). Productor en proceso; main sólo compilado/inspeccionado. | Borrado COBOL, motor PG real por el fixture o admisión de programas en host. |
| Revalidación ENDJOB al confirmar | [Pruebas de estado/RPC](job-end-confirmation-evidence-20261029.json);354 pruebas TUI en la regresión posterior. | Backend durable17 o control real de procesos nuevos. |
| Dependencias userspace y Aya/loader | [752 pruebas y consumidores](userspace-dependency-upgrade-20261029.md), [757 y BPF compilado](aya-loader-bpf-validation-20261029.md). | Carga BPF, verificador kernel, attach o enforcement físico. |
| Enlace y rechazo explícito del lowering LLVM ausente | [762 Rust distintas +4 Python](llvm22-bounded-qualification-20261029.md),13 locks idénticos en aquel corte. Cinco pruebas específicas LLVM; las restantes se solapan con C/frontend. | CL funcional por LLVM, módulos/CALL o migración LLVM23. |
| Depurador SEU: setup/ayuda dentro del búfer visible | `300a0e1`: dos regresiones rojas→verdes;52 pruebas de tres suites relacionadas, fmt y Clippy focalizados PASS. | A03 completo, terminal instalada o aceptación humana. |

La última regresión agregada fue la de LLVM sobre `7dffd13`:757 base +5 LLVM
distintas. En esta tanda se ejecutaron **52 pruebas**, incluidas dos nuevas,
sin recompilar la suite global. No se suman corridas repetidas como pruebas
distintas ni se presenta una regresión global nueva de764 tests.

## Requisitos funcionales obligatorios

| ID / estado | Implementación y prueba disponible | Pendiente para el alcance completo |
| --- | --- | --- |
| R01 — probado parcial | Consola SSH/TUI, sign-on, menús, navegación, F4/ayuda y controles probados por componentes;354 TUI en la regresión base. | Recorridos locales/remotos completos en distribución instalada y A01/A03/A11. |
| R02 — probado parcial | Objetos tipados, bibliotecas, resolución, miembros, contextos y metadata; captura y prepublicación batch D05DL. | Coherencia de dependencias/publicación instalada y aislamiento/autoridad concurrentes de A02. Un paquete externo no es instalación. |
| R03 — probado parcial | Perfiles, ownership, autoridades y comprobaciones por componentes; contratos y vistas existentes. | Lifecycle/precedencia AUTL, matriz integral, revocación y acceso Linux directo multiUID en destino. No se alteran permisos para calificarlos. |
| R04 — probado parcial | Gramática/defaults/validación compartidos y subconjunto CL C;94 pruebas C/frontend en la calificación anterior. | Cobertura de comandos y mensajes del alcance obligatorio, coherencia completa consola/TUI/programa y A03/A06. LLVM se distingue abajo. |
| R05 — probado parcial; backend17 bloqueado | JOBD/routing/colas/controles; ENDJOB confirmado; decisiones/recibos D05DM y propuestas conjuntas D05DN comparten reductores reales. | Commit durable conjunto de state/sesiones/pools/catálogo/logs/procesos y su incertidumbre. `Scheduler::open` conserva rechazo de registry17; conexión operacional/recovery fuera de esta autorización. |
| R06 — probado parcial | Mensajes, inquiry/reply, DTAQ/data areas, contratos y componentes de persistencia. | Recorrido instalado MONMSG/escape/QSYSOPR/DTAQ/contexto y durabilidad/retención global de A06. |
| R07 — probado parcial; Db2 bloqueado | PF/LF, acceso por registro/SQL, tipos exactos, locks y transacciones en perfiles sled/PG y caller-owned documentados. | Driver Db2 real, integración completa de motor/catálogo, aplicación multiusuario y journal/recuperación global. No se acredita motor real con adaptador sintético. |
| R08 — probado parcial | Fuentes/PDM/SEU, build/listados/referencias/depurador y ABI locales; corrección funcional de recorte en esta tanda. | A03 integrado en destino, listas en spool, errores/debug/cross-calls y binding incorrecto sobre objetos catalogados. |
| R09 — probado parcial; contratos concretos bloqueados | Subconjuntos CL C, RPG, GnuCOBOL, C, SQL y consumidores Context2/CHAR; productores y grafos locales documentados. | Circuitos completos entre lenguajes/datos/mensajes/jobs, RPG fijo tradicional fuera del perfil y semántica restante explícita. DELETE COBOL sigue deshabilitado; no generalizar operaciones del fixture RPG. |
| R10 — probado parcial; DDS completo bloqueado | DSPF/PRTF, bindings, paginación y totales definidos por programas en subconjuntos. | Reglas primarias de condiciones/opciones/indicadores y SFLCTL; pantallas/subfiles de aplicación y terminal instalada A04/A07. |
| R11 — probado parcial | OUTQ/spool/controles/destinos y reporte nativo probado en el perfil acotado. | Writers/destinos/retención completos, impresión/exportación real y denegación de salida ajena A07. |
| R12 — probado parcial | Menús/consultas/contratos de administración, recursos/pools lógicos y soporte. | Contabilidad/políticas completas; servicios, red, almacenamiento, recursos físicos y apagado de A11 en perfiles certificados. |
| R13 — probado parcial; recuperación global faltante/bloqueada | Herramientas frías de componentes, validaciones y paquetes D05DL; bundles del código recuperables. | Backup coherente del nodo bajo carga, restauración selectiva/dependencias y recuperación en otra máquina con datos/autoridades/journal. F09 continúa fuera del alcance autorizado. |
| R14 — probado parcial; ciclo firmado faltante | Inventario/inspección PTF y observación JRN, contratos parciales. | Envelope/algoritmo/trust/lifecycle de PTF, apply/remove, interrupción, migración y reversión global. No inferir claves o confianza desde firmas de objetos IBM. |
| R15 — probado parcial; aceptación faltante | Recetas/builds/bootstrap, documentación y perfiles dev/degraded/full observables por componentes. | ISO instalada de disco vacío, IPL/persistencia/rescate/actualización, soporte y calificación de plataformas declaradas. No se publica release con esos pendientes. |

El detalle de dependencias y límites de cada circuito permanece en el
[mapa consolidado27/10](development-blocks-20261027.md), D05DL/DM/DN y los
contratos D04/D07 enlazados allí. Ninguna familia R01–R15 se difiere por conveniencia.

## Frentes que deben mantenerse separados

| Frente | Estado exacto | Paso pendiente y condición |
| --- | --- | --- |
| LLVM lowering | **Probado parcial**: LLVM22.1.8 enlazado, vacío, MSG literal, inicializadores, asignaciones, copias CHAR conocidas y capacidad LEN calificados. **Faltante**: errores/status dinámicos, expresiones/inputs/control, mensajes fuera del perfil, CALL/módulos. | MSG literal ya probado según contrato C. Preparar recursos antes del siguiente bloque semántico del contrato existente; no compilar más con el volumen lleno. Migración ABI23/llvm-sys231 sigue excepción, no PASS opcional completo. C continúa predeterminado. |
| Db2 | **Bloqueado y driver faltante**; puertos/modelos de23 hooks no son implementación Db2. PG/sled se califican aparte. | Resolver [SDK/headers/API, hashes, términos y plataforma](db2-driver-prerequisites-20261024.md), después preparar el motor autorizado y escribir/calificar los hooks. No descargar/aceptar términos o conectar por inferencia. |
| Contratos IBM incompletos | **Bloqueados** DELETE COBOL y DDS fuera del subconjunto; reglas completas no recuperadas. | [Revisión DELETE](../architecture/cobol-delete-review-20261028.md) y [D07DG](../architecture/D07DG-dds-conditions-sflctl-spec.md). No repetir403/502 sin evidencia material nueva; fragmentos indexados no bastan. |
| SLS / LIC / TIMI / direcciones persistentes | Análisis/futuro; **faltante como implementación y fuera del mínimo actual**, que conserva kernel/procesos/VM/filesystem Linux. | No confundir metadata/paquetes de objetos con SLS real. No hay autorización para iniciar esa arquitectura ni compatibilidad binaria IBM exigida en este corte. |
| Objetos y lenguajes actuales | Tipos/objetos catalogados, MODULE/SRVPGM/BNDDIR y ABI tienen subconjuntos existentes. **Probado parcial**, no se difieren con SLS. | Cerrar contratos y aceptación R02/R08/R09 actuales; no añadir tipos nuevos ni asumir ILE completo para cerrar la tabla. |
| Code for IBM i / TN5250 | R16/A12 y R17/A13 son alcance **futuro diferido explícito**, no implementado/calificado completo. | Conservar [100% de funciones requerido](client-compatibility-requirements-20261023.md) y [contrato TN5250](../architecture/TN5250-requirement-and-gaps.md). TUI SSH no sustituye TN5250. No son gates de cierre preliminar actuales. |

## Fases y gates

| Fase | Estado de trabajo y evidencia | Cierre pendiente |
| --- | --- | --- |
| F00 inventario | Hecho el inventario documental de este corte; probado parcial como diagnóstico histórico de componentes. | Conciliación formal G00 con todos los responsables; este informe no la otorga. |
| F01 alcance/experiencia | Plan y mínimos explícitos disponibles. Probado parcial el desglose por contratos. | Guiones/teclas, presupuesto y aceptación de alcance G01. |
| F02 arquitectura | D01–D10 documentan decisiones y dependencias; probado parcial en código. | Decisiones pendientes de motor/durabilidad/plataforma y aceptación G02. |
| F03 diseño/laboratorio | Contratos, tests y perfiles Cloud acotados disponibles. Probado parcial. | Laboratorio integral, plan de prueba completo y G03. |
| F04 objetos/seguridad/comandos | Probado parcial R02/R03/R04. | Cerrar integración/autoridad y G04, sin sustituir pruebas de host. |
| F05 jobs/mensajes/spool | Probado parcial R05/R06/R11;17 instalado bloqueado. | Backend durable y operación concurrente integrada G05. |
| F06 datos | Probado parcial R07; Db2 y journal global pendientes. | Motor seleccionado, confiabilidad y A04/A09/G06. |
| F07 lenguajes/herramientas/aplicación | Probado parcial R08/R09/R10; fix SEU actual hecho. | Aplicación completa con contratos faltantes y G07. |
| F08 administración/UX | Probado parcial R01/R12. | Procedimientos completos sin shell G08. |
| F09 recuperación/mantenimiento | Componentes fríos probados parcialmente; operación global bloqueada/faltante. | Diseño/implementación y ensayo autorizado de consistencia/recuperación/PTF, G09. |
| F10 distribución/IPL | Recetas y gates parciales. | Instalación/rescate/arranque en destino G10, no ejecutados aquí. |
| F11 integración/calificación | Pruebas locales parciales; CI remota sin resultados en los últimos heads. | Suite de sistema, fallos/durabilidad/carga/perfiles y QA independiente G11. |
| F12 aceptación humana | Evidencia de cierre **faltante**. | Usuarios AS/400, guiones, mediciones y G12. |
| F13 publicación/operación | Evidencia de release/handover **faltante**; no deploy autorizado. | G12 previo, artefactos soportables, transferencia y G13. |

## No funcionales y aceptación

| ID | Estado y evidencia pendiente |
| --- | --- |
| N01 integridad | Probado parcial en transacciones/fixtures de componentes. Falta crash/reinicio/errores de sincronización del perfil certificado, sin pérdida de commits ni efectos parciales. |
| N02 seguridad | Probado parcial de decisiones/rechazos. Falta matriz integral aprobada, revocación, multiUID y rutas directas en destino. BPF compilado no prueba enforcement. |
| N03 carga | Calificación faltante:4vCPU/8GiB,20 sesiones,10 batch,1 millón de registros y1000 spool con dataset/versiones registrados. |
| N04 respuesta | Medición faltante bajo N03: p95 navegación≤100ms, consulta/listado≤1s; remoto separado. |
| N05 estabilidad | Soak24h y presupuesto de recursos aceptado faltantes; no se deducen de tests cortos. |
| N06 recuperación | Calificación faltante: RPO0 proceso, desastre≤15min/RTO≤60min sobre10GiB y medio perdido. Requiere R13/F09, no bundles del código. |
| N07 familiaridad | Evidencia faltante:≥3 usuarios de referencia,≥90% sin asistencia y100% críticos sin shell. |
| N08 mantenibilidad | Probado parcial: contratos/recibos, procedencia, locks y rollback por commits. Falta trazabilidad/responsables completa y migración/restore entre versiones compatibles. |

| Aceptación | Estado al cierre de esta tanda |
| --- | --- |
| A01 instalar/IPL/signon | Faltante aceptación integrada en disco vacío; recetas/tests parciales no son ese recorrido. |
| A02 objetos/autoridad dos sesiones | Probado parcial por componentes; falta recorrido concurrente instalado y revocación integral. |
| A03 desarrollar/depurar/cross-call | Probado parcial; fix SEU actual y productores locales no cierran el flujo catalogado completo. |
| A04 pedidos multiusuario | Probado parcial de tipos/SQL/records; falta aplicación DSPF/subfiles y rollback cabecera/detalle/stock con dos usuarios. |
| A05 cierre batch y reinicio | Probado parcial de colas/decisiones/ENDJOB; falta durable17 y ausencia de repetición de efectos tras reinicio. |
| A06 mensajes/DTAQ/contexto | Probado parcial de contratos/componentes; falta guion instalado completo. |
| A07 reporte/spool/writer/retención | Reporte paginado local probado parcial; falta operación/destino/retención/denegación completa. |
| A08 denegación por todas las rutas | Probado parcial; host/multiUID/revocación integral pendientes. |
| A09 backup bajo carga y otra máquina | Componentes fríos parciales; recuperación global faltante/bloqueada por F09. |
| A10 PTF/interrupción/migrar/revertir | Inventario parcial; ciclo firmado y aceptación global faltantes. |
| A11 jornada y perfiles | Vistas/procedimientos parciales; jornada completa y perfiles certificados faltantes. |

## Avance funcional elegido y recursos

R08/A03: `Panel::Format` y `Panel::Help` escribían usando el Rect solicitado
sin intersectarlo con el búfer real. Un área parcialmente externa o disjunta
provocaba panic; los otros widgets ya recortaban. Se intersecta una vez y se
retorna si el área efectiva está vacía. Las dos pruebas nuevas comprueban setup
y ayuda, origen no cero, borde derecho/inferior, área disjunta/vacía, conservación
de celdas ajenas y texto imprimible. Las suites existentes cubren ejecución única,
EOF, pasos/breakpoints, estado final, referencias y geometría normal del depurador.

TDD: dos fallos originales por índices `(83,20)` y `(500,500)` fuera del búfer;
después52 PASS (`browser`24, `debug_dialog`14, `visual_debugger`14), sin ignorados.
Se ajustó el ancho de la primera aserción de título para que el texto buscado
quepa en el área recortada. Clippy lib + test debug_dialog con `-D warnings`,
fmt de source_tools y diff-check PASS. Cargo locked/offline, un job, incremental
desactivado; sin LLVM/BPF ni enlaces nativos externos. No cambian dependencias
ni los13 locks. Rollback del fix mediante revert de `300a0e1`.
[Recibo focalizado y hashes de logs/locks](seu-debugger-viewport-20261029.json).

Espacio observado:1,5GiB inicial, aproximadamente1,1GiB después. No se inicia
otra compilación pesada y **no se borra nada**. El target compartido ocupa22GiB;
SDK LLVM22 extraído1,5GiB y archivo original1,9GiB; Clang23 extraído1,2GiB y
archivo original1,2GiB. Los dos SDK tienen consumidores calificados distintos.
La solución preferida para continuar lowering/builds es ampliar el volumen Cloud.
Si eso no es posible, preparar un manifiesto exacto de artefactos Cargo
reconstruibles, hashes y tamaños, preservar ejecutables/recibos/bundles/ref y
pedir aprobación específica antes de cualquier limpieza. No proponer borrar
SDK, archives oficiales, fuente o backups como efecto implícito del desarrollo.

Siguiente trabajo funcional pequeño posible: revisar otro defecto reproducible
en las herramientas de fuente ya contratadas, con test focalizado y presupuesto
previo. Los frentes grandes mantienen sus acciones concretas de la tabla;
no se elige una semántica IBM nueva para sortear contratos bloqueados.

Publicación sólo por fast-forward de la WIP existente, PR17 draft hacia develop.
Sin cambio de cuerpo PR denegado, ramas permanentes, workflows, permisos o deploy.
La verificación de refs/checks posterior se conserva en el recibo de publicación;
ausencia de CI no se informa como PASS.
