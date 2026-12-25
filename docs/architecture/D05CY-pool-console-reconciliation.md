# D05CY — consola de pools y revisión conjunta de metadata

24/10/2026. R05/R12, F05/F08. Continúa D05CW/D05CX, sin rediseñar
jerarquía, capacidad o decoder. Cierra administración **lógica** desde consola;
no cierra recursos físicos, recuperación general ni aceptación instalada.

`WRKPOOL`, GO CMDSYS/GENERAL opción8 y F4 comparten metadata CMD92.
ACTION(*DSP) consulta sin crear configuración ni escribir el scheduler.
Muestra árbol, generaciones, caps y capacidad aún no asignada a hijos, rutas
JOBQ/SBS con identidades y unión de jobs/membresías. Caps son configuración;
MEMBER_JOBS cuenta asociaciones, no pids.current ni memoria utilizada.

La TUI proyecta cada campo en líneas de hasta78 columnas, conserva REVIEW
completo y permite Page Up/Down. F4 reabre parámetros sin ejecutar. Los errores
no conservan un resultado anterior como revisión válida. La respuesta estructurada
permanece disponible para clientes del servicio; no se requiere un terminal real
para probar estas funciones de presentación.

## Cambios explícitos y autoridades existentes

*CRT crea raíz o hijo; *CHG reemplaza todos los límites explícitos; *RMV exige
nodo drenado y sin dependencias. *ROUTE/*UNROUTE administran la asociación
con una cola registrada. Se conservan referencias nombre+generación y reglas
originales contra sobreasignación, cambios sobre ocupados o adopción de otro ID.
No hay defaults de capacidad: CPUUS por período100000us, MEMMB/HIGHMB en MiB,
PIDS como tareas, CPUWGT/IOWGT explícitos y acotados. Parámetros inaplicables,
enteros no canónicos, overflow y límites incompatibles se rechazan antes de efectos.

Cada operación usa la identidad NSS actual del peer, root del servicio, *USE del
CMD y *ALL de **todas** las JOBQ/SBSD registradas, con IDs de catálogo actuales.
La administración global del árbol no recibe nuevas cuentas, roles o grants.
REVIEW es SHA256 con dominio propio de los dos snapshots y el actor autenticado;
no concede autoridad. Toda mutación exige revisión actual y CONFIRM(*YES),
bajo el mismo orden de locks scheduler→pools. Cambiar cualquiera de los stores
invalida una revisión previa. El preflight de una raíz inicial se hace en memoria
antes de crear FileBackend; ese backend nunca sustituye al persistente.

## Reconciliación finita, sin inferir terminación

*RECONCILE JOB(n) retira **una** asociación sólo si existe el mismo job y conserva
contexto y binding exactos, catálogo actual, estado Failed, LaunchError registrado
y process=None. Reutiliza release_launch_failure. El scheduler permanece byte a
byte sin cambios. Repetir sobre una asociación ya retirada falla; no relanza nada.

Claim sin asociación, job ausente, identidad discordante, Interrupted y cualquier
recibo con proceso se muestran como RETAIN y se conservan. Ni una observación de
PID ni un proceso aparentemente ausente autorizan liberación. No se adjuntan
claims retrospectivamente ni se reintenta un resultado incierto de FileBackend.
No es una transacción de recuperación de dos stores: un error persistente incierto
sigue bloqueando al owner según D05CX. No hay replay, cortes, crash o reap físico.

`require_physical_backend` queda intacto antes del claim: toda configuración
presente, incluso sin nodos, continúa bloqueando dispatch sin adaptador físico.
Estas operaciones no lo instalan, activan o simulan. El primer *CRT no debe
confundirse con habilitar workers; provisión/join/enforcement siguen ausentes.

## Evidencia y límites

63 tests Rust distintos PASS,12 nuevos:14 del servicio autenticado,16 del
manager/persistencia,3 de metadata,20 de command entry,8 de menús y2 del
proyector. Clippy estricto de core/TUI, rustfmt y check de TUI completo.
JSON/catálogo/autoridades y operaciones de metadata son reales en roots privados;
recibos/ProcessIdentity son sintéticos. La imagen C de admisión se compila pero
no se ejecuta. TUI con TestBackend en proceso, sin terminal ni servicio instalado.
Los errores iniciales de compilación se conservan en evidencia; las entradas
corregidas pasan. Ningún ensayo F09 ni sus cinco archivos son ejecutados/editados.
No musl adicional, SDK/Db2, host/cgroups/procesos de producto/servicios, permisos,
ISO/ARM64/full o activación. No se equipara esta evidencia a esos gates.

## Corte de desarrollo original después de este bloque

Fuente: [R01–R15 y F05–F13](../plan/implementation_plan.md),
[matriz F05](../plan/f05-dtaq-cloud-acceptance-20261011.md) y cierres enlazados
por [resume](../plan/resume.md). No es un porcentaje de completitud.

| Circuito | Desarrollo que existe | Desarrollo original aún parcial o ausente | Aceptación / dependencia separada |
| --- | --- | --- | --- |
| Jobs, colas, pools R05/R12 | Scheduler durable, prioridades, presupuestos, consola JOBQ, árbol/rutas/membresías persistentes, hooks y esta consola | Adaptador físico de provisión, join y enforcement todavía ausente; operación general de recursos no cerrada | Gate físico activo. Requiere laboratorio delegado autorizado; fixture no acredita límites efectivos ni reap real |
| Datos R07 | PF/LF/SQL con PostgreSQL, modelos compartidos y23 puertos de sesión D1 cerrados | Driver Db2 real aún ausente; migración/contrato común integral no cerrado | [Lista única Db2](../plan/db2-driver-prerequisites-20261024.md): paquete/términos/SDK y APIs verificables faltan. Db2 es objetivo pendiente, no opcional. Sin reintentar403 |
| Lenguajes/desarrollo R08/R09 | CL/C, GnuCOBOL y productor COBOL SQL/contexto; RPG libre/subconjunto fijo, nativo/SQL/I/O, referencias y debugger local; productor/build musl por componentes | ABI/ILE general, partes de formato fijo no especificadas, datos/SQL/I/O instalado y depuración nativa/externa siguen parciales | Hay código de worker/PDM/SEU/CALL e instalador: no se declara inexistente. Flujo catalogado/instalado no aceptado; F09 excluido donde depende de ese circuito |
| Pantallas/salida R10/R11 | Modelos/parser DSPF/PRTF, subfiles, reportes/paginación/totales, bindings C/COBOL/RPG y validación de respuestas | DDS condicionado/indicadores/SFLCTL aún sin contrato suficiente; integración operacional completa con pantalla/spool/writers no cerrada | Fuentes denegadas sin reintento. Pruebas en proceso no certifican terminal, impresión o persistencia/reinicio |
| Mensajes/objetos/seguridad R02/R03/R06 | Objetos y catálogo, NSS/grupos, ownership y autoridades; mensajes/colas/áreas/DTAQ, retención y logs por componentes | Log operacional integral/eventos/severidad y semántica administrativa completa siguen parciales; un tipo *AUTL declarado no implementa por sí solo todas las autoridades especiales/listas | Diferenciar estos huecos de pruebas multiUID/eBPF/ARM64 reales aún pendientes. No habilitar permisos para calificarlos |
| Journal, save/restore y mantenimiento R07/R13/R14 | Componentes de journal/backup/restauración; PTF staging/integridad/plan de versiones | Consistencia y recuperación integral catálogo/DB/servicios parcial. Firma/trust, inventario instalado, dependencias generales y apply/remove/migración/reversión PTF operativos ausentes o deshabilitados por D13C | Ensayo de historial F09 expresamente denegado: no reintentar ni crear equivalente. Tampoco probar recuperación general por sustitución. Paquetes/firma necesitan contrato/autoridad definidos |
| Distribución/operación R01/R12/R15 | Consola, sign-on, SSH directo propuesto/probado por componentes, instalador/rootfs y perfiles en código | Integración diaria, administración completa e IPL/actualización no cerrados como producto | ISO completa con autenticación/compilación/jobs/DB/instalación/persistencia/reboot, full y protección CPYOBJ ARM64 pendientes; no son todos código inexistente |

Trabajo independiente a delimitar como próximo frente: log operacional de
programa/operador (eventos/severidad, R06/F05) sobre contratos existentes, sin
historial interactivo F09. ABI/ILE general, DDS no especificado, Db2 y PTF trust
requieren antes resolver sus contratos/insumos. No seguir refinando pools lógicos
para presentar como resuelto su adaptador físico ausente. SLS/TIMI excluidos;
Code for IBM i100% y TN5250 continúan en backlog futuro fuera del cierre actual.
