# D11D — Evidencia de proceso nuevo y concurrencia del cierre

Estado actual: [D11F](D11F-concurrency-batch-rc.md) acredita contención de dos
backends reales y reapertura de los jobs. Las secciones D11D/E de abajo son historia.

Actualización21–22/10: [D11E](D11E-andrex-native-integration.md) ejecutó el cierre
secuencial y tres reaperturas reales. La concurrencia falló (Queued/Starting,
sin Running/PID observado); los apartados siguientes conservan el estado D11D
anterior y no acreditan ese caso.

Después de [D11C](D11C-order-close-pf-input.md), se revisaron las dependencias
reales del mapa F05–F13 y las pruebas preparadas de A04/A05/A09. No se añadió otra
semántica de negocio encima de un bloque todavía sin integración nativa. Siguen
pendientes clientes/artículos, cabecera/detalle/stock generales, RPG, DSPF/PRTF,
recuperación coordinada y los demás circuitos originales. Esto no cierra F11.

## Defecto corregido en la prueba preparada

`--verify-restart` comparaba snapshots después de reconectar y podía decir
«restart» sin que cambiara el proceso servidor. D11C no ejecutó esa prueba contra
PostgreSQL; no se invalida ni se inventa una calificación real anterior.

El contrato de evidencia pasa a `order-close-pf-v2`. La prueba registra PID/UID/GID
del servidor mediante SO_PEERCRED del socket Unix. La comparación posterior exige
un PID diferente y el mismo UID/GID; credenciales ausentes, malformadas o inaccesibles
fallan sin consultar /proc, usar otro colector o reintentar. Un PID idéntico no
acredita proceso nuevo, aunque exista un snapshot idéntico o el operador declare
que reinició. Un PID reutilizado puede producir rechazo conservador.

La observación demuestra cambio del proceso peer dentro del dominio observado,
no reboot/IPL del host, reinicio de PostgreSQL, identidad entre namespaces/boots,
soak o powerloss. El test no inicia/detiene servicios: tras un reinicio externo
autorizado del runtime dedicado, compara stock, órdenes, ledger, spool/productores,
control e identidades de catálogo sin CALL, SBMJOB, retry o mutación de aplicación.
Si la evidencia inicial incluye concurrencia PASS, también relee WRKJOB y exige
los mismos estados terminales, resultados, UID, sesión productora, comando y
contexto PostgreSQL; no compara métricas transitorias ni vuelve a ejecutar jobs.
La evidencia v1 sin observación de peer se rechaza; no hay adopción automática.

## Caso concurrente preparado, todavía no ejecutado

`--concurrency` es una fase optativa mutante del ensayo inicial; no puede combinarse
con `--verify-restart`, que sigue siendo de sólo lectura. Sólo en el runtime de
prueba dedicado y con dos slots batch existentes disponibles. QBATCH y su
subsistema de bootstrap tienen un slot predeterminado; para este caso el fixture
puede crear/registrar otros objetos nuevos en su propia raíz privada y pasarlos
con `--concurrency-jobq ORDTESTQ`. El probe sólo selecciona esa cola, no modifica
QBATCH ni reconfigura límites existentes:

1. Copia explícitamente las tres entradas B01 a B06 y captura estado previo.
2. Otra sesión autenticada propia retiene un lock de lectura/actualización sobre
   el stock NUT mediante su unidad de compromiso; no cambia cantidades.
3. Somete dos jobs nativos distintos para cerrar B06. Debe observar ambos Running,
   con PID distintos/current, UID propio y DATABASE_CONTEXT=POSTGRESQL, antes de liberar su lock.
4. Libera únicamente su transacción con ROLLBACK. No cambia cuotas, colas, límites
   ni timeouts del servicio. La ventana de observación es 1,5 segundos para respetar
   el lock_timeout existente; si el entorno no permite observar solapamiento,
   el caso falla, no se cuenta como concurrencia serializada aprobada.
5. Espera resultados terminales acotados. Exige al menos un Completed; Interrupted,
   cancelaciones y otros resultados inciertos no pasan. Un Failed sólo se admite
   con SQLSTATE(23505) o SQLSTATE(55P03) observado en su joblog, conservado completo.
   Cualquier otro error requiere investigación, aunque las cantidades coincidan.
6. El oráculo verifica inputs B06 exactos, catálogo y efectos anteriores intactos,
   un único descuento 2 NUT/7 TAPE/3 WIDGET, un intent, un spool y el recibo enlazado
   al UID y job productor originales, contenido/digest/estado y LASTRUN correctos.
   Un reintento explícito posterior debe conservar todo ese estado.

Timeout o fallo conserva números de jobs y respuestas. No hay resubmit automático,
ENDJOB, kill o limpieza. Cerrar la conexión del bloqueador propio libera cualquier
lock no confirmado, sin detener los jobs sometidos; un ensayo fallido requiere
inspección del estado final antes de otra acción. No se simula aquí una caída real.

## Chequeos ejecutados y trabajo siguiente

41 pruebas Python offline de los observadores/oráculos PASS y AST/diff check.
No abren sockets reales, no construyen Session ni servicios, no compilan y no
acreditan concurrencia o reinicio. Los 44 métodos C de D11C permanecen evidencia
anterior del puente con transporte simulado; no se reejecutaron ni se suman a
PostgreSQL o a la suite Rust histórica. Ningún binario productivo cambia en D11D.

Para este circuito, la dependencia inmediata útil es integrar D11C antes de
ampliar de nuevo el modelo de aplicación. Esto no significa que desaparezcan los
faltantes de desarrollo F05–F13. Orden de trabajo/calificación cuando termine la
franja de compilación de RENT:

| Orden | Acción pendiente | Evidencia exigida |
| --- | --- | --- |
| 1 | Resolver toolchain Rust fijada/GnuCOBOL disponibles y auditoría oficial pendiente; no instalar o cambiar red automáticamente. | Versiones y resolución real, sin presentar el FAIL DNS como actualización aceptada. |
| 2 | Build userspace seleccionado y congelado, excluyendo eBPF; compilar el kit C/CL/COBOL del mismo candidato. | Manifiesto de binarios/fuentes, resultado real y errores preservados. |
| 3 | Gate rápido de AGENTS/plan §7.3: formato global, l400, clc, os400-tui, Clippy l400 y scanner de stubs. | Todos los controles obligatorios del candidato; un check ligero no los sustituye. |
| 4 | D11A predeterminado y D11B/C DB contra el servicio PostgreSQL autorizado disponible, en namespace dedicado nuevo. | Oráculos decimales, stock, rollback, reparación, recibos y productores reales; no una base alternativa para eludir disponibilidad. |
| 5 | Fase optativa `--concurrency` y comparación `--verify-restart` después de reinicio externo autorizado. | Solapamiento observado, resultados conocidos, efecto único, peer distinto y snapshot idéntico. |
| 6 | Completar y ejecutar fixtures de cortes reales en carga/COMMIT/spool/recibo y caída DB. | Distinguir no aplicado, confirmado e incierto; los mocks existentes no son esta prueba. |
| 7 | Regresiones userspace/TUI, RC existente y después gates de instalación/perfil cuando haya laboratorio autorizado. | No atribuir ISO instalada, ARM64/full/BPF/ZFS/cgroups/multiUID/Oracle desde dev. |
| 8 | Revalidar publicación WIP/PR17 draft: remoto real, divergencias, worktrees, workflows al SHA y cuotas/admisión pertinentes. | Push ordinario sólo después de tareas probadas y controles mínimos; no merge/tag/promoción/CI nuevo. |

En esta franja no se ejecutaron builds pesados, PostgreSQL ni suites integrales.
El push queda aplazado porque falta el gate rápido obligatorio y la integración
afectada; no es una denegación de publicación ni se sustituye por CI automático.
