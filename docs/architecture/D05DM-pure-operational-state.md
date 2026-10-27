# D05DM — núcleo puro de decisiones y recibos operativos16/17

27/10/2026 sobre `b51048e3f7464d4d218b6c3a2005f3e4302cc885`.
Cierra código útil del backend17 sin habilitar su apertura ni su persistencia.
No cambia formatos ni crea otro dispatcher/runtime.

## Implementado y conectado

`registry::decisions` recibe el `Snapshot` existente y prepara el documento
siguiente en **su mismo schema16 o17**. Incluye admisión ordinaria/calendario,
hold/release de pendientes, JOBPTY, cancelación, vencimientos explícitos,
selección por prioridad/aging/cuotas y estado lógico Starting. También registra
recibos suministrados de inicio, hold/release ejecutado, ending y finalización.
No obtiene por sí mismo evidencia de que esos efectos hayan ocurrido.

`Change<T>` es un valor Rust en proceso, no un formato durable nuevo, un token
de admisión, Approval o una autorización. Contiene snapshot validado, sus bytes
JSON existentes y resultado. La entrada completa se valida antes de editar una
copia; sólo se devuelve salida tras validar estado final y capacidad16MiB.
Rechazar datos o secuencia agotada no consume números ni modifica la entrada.

Los puntos de llamada **reales** `Scheduler::submit_occurrence`, `hold_pending`,
`change_pending_priority`, `cancel_pending`, `claim_next_at`, `mark_started`,
`acknowledge_hold`, `mark_ending` y `finish` reutilizan esas mismas funciones.
`Scheduler::change` comparte la preparación pura; conserva health/locks y su
write/poison/assign original. El writer sólo se compila y revisa en esta tanda.
No se ejecuta construyendo un Scheduler manualmente ni por un dispatcher alternativo.

Se mantienen nombres exactos, pins, contexto capturado, JOBD/clase/routing,
memoria declarada y límites de perfil/cola/subsistema. El perfil/UID en un
Snapshot sintético es dato, no identidad autenticada ni una concesión de acceso.
El ejecutante instalado conserva sus controles de autoridad existentes.
La validación cubre sólo invariantes del Snapshot y sus pins capturados, no
autoridad fresca del catálogo ni coherencia/liveness de sidecars externos. Esa
coordinación sigue siendo responsabilidad del backend instalado pendiente.

## Orden y fronteras conservados

- Primero se preparan vencimientos. Luego se solicita una reserva distinta.
  `claim` rechaza vencimientos sin esa fase previa. La llamada instalada conserva
  su primer commit de vencimientos antes de comprobar incertidumbre; no se
  fusionan dos commits con garantías distintas.
- Un `Interrupted` sin reconciliar bloquea la selección con WouldBlock, sin
  reconocerlo, resetearlo, adoptar procesos o volver a lanzarlo.
- Sólo perdedores elegibles obtienen crédito de aging en una reserva propuesta;
  lecturas repetidas no mutan la entrada. Una propuesta Starting no es una
  reserva durable ni habilita invocar el ejecutor.
- Recibos inválidos, PID0, finalización fuera de estado o modificación de un
  resultado terminal fallan sobre una copia. No se consulta `/proc`, señales,
  procesos del host, relojes, sesiones, red o archivos.

`Scheduler::open`, gate17, health, asociaciones de sesión, interrupt y
acknowledge_interrupted, consultas de identidad de proceso y los componentes
Manager/pools/sessions se conservaron byte por byte donde corresponde. La
función de persistencia conserva el mismo write/poison/assign; no se calificó
su ejecución, incertidumbre de I/O ni recuperación mediante estas pruebas.

## Evidencia

[Recibo](../plan/d05dm-operational-evidence-20261027.json): nueve pruebas nuevas
puras cubren ambos schemas, colas homónimas entre bibliotecas, cuotas/aging,
calendario/FIFO, rechazo atómico/tamaño, receipts normales y bloqueo incierto.
Se ejecuta regresión integrada de registro/cohort/namespace/TUI y las cuatro
CLI de paquetes sobre fixtures propios; no se ejecutan las pruebas Scheduler
que abren stores, recuperan o arrancan procesos. Los nombres/comandos/conteos
y resultados exactos están en el recibo. No calificación instalada/ISO/ARM64/musl.

## Qué sigue siendo código pendiente

No está implementada la selección de un backend durable17 en `Scheduler::open`,
ni la coordinación operacional de state/sessions/pools, catálogo y archivos
externos con admisión, launch/reap y sus puntos de commit incierto. El paquete
D05DL sigue frío: no se retira su condición para convertirlo en runtime.
El núcleo puro actual permite seguir razonando/probando funciones separables;
no prueba que una instalación haga esas transacciones de forma correcta.

La frontera de ejecución sigue siendo abrir/activar Scheduler/Manager y sus
writers/procesos/historial/recovery en una instalación. Su exclusión proviene de
las delegaciones vigentes del hilo `01a17287-0417-7612-9326-29f9b2203011`, reiterada
en el encargo D05DM. El evento original F09 (acción/target/reason exactos) no está
disponible: no se reconstruye ni reintenta. Para revisar una eventual prueba que
cruce esa frontera hacen falta ese evento y una delimitación que demuestre que
la acción nueva es independiente, además del alcance autorizado explícito.
No se propone levantar F09 en bloque ni se atribuye una denegación nueva.

Sin motor Db2, nuevas instalaciones, credenciales, hostsecurity o features
futuras. [Mapa consolidado](../plan/development-blocks-20261027.md) mantiene
separados desarrollo faltante, insumos y aceptación.
