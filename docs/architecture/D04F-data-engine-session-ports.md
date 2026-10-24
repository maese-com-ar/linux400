# D04F — puertos internos de motor y sesión integrada

## Cierre del bloque original R07/F06

Continúa el desacople D1 iniciado en [D04E](D04E-data-provider-boundary.md).
El servicio deja de almacenar Database/Job concretos de PostgreSQL: usa Engine y
JobSession internos, con un adaptador PostgreSQL que delega en la implementación
existente. Se cierra la frontera entre servicio y proveedor para el recorrido
actual integrado. No se declara D1 entero ni Db2 operativo.

## Lógica conectada

* Engine conserva un único proveedor configurado. Su apertura recibe el mismo
  UID del peer autenticado y job_id del servicio. La función común de apertura
  conserva ausencia explícita del motor y propaga el fallo del proveedor una
  sola vez, sin reconexión, reintento o selección de otro motor.
* JobSession es una sesión propietaria por job, no una conexión por comando.
  Recibe comandos CL/de registro, SQL nativo parametrizado, consulta de colisiones,
  catálogo, copias, modificaciones, integridad y ámbitos de llamada existentes.
  No cruzan Row, ToSql, conexiones administrativas o handles de driver.
* Sesiones interactivas y servicios de batch transportan Arc<dyn Engine>; cada
  sesión conserva Box<dyn JobSession>. Los handlers de catálogo/integridad usan
  préstamos acotados del mismo objeto. La primera compilación detectó un préstamo
  demasiado largo del trait object; se corrigió mediante reborrow explícito, sin
  extender ownership ni vida de recursos. El fallo y la compilación posterior
  se conservan en evidencia.
* La selección conserva exactamente los23 comandos y el orden anterior: en los
  cuatro comandos de autoridad se consulta primero al proveedor existente; luego
  se comprueba el comando soportado. Un error de ejecución sigue devolviéndose,
  sin pasar a otro handler. RUNSQL mantiene su adaptación previa a STRSQL/BIND.
* CatalogRow y CopyTarget pertenecen al contrato común. Conservan columnas y
  logical object IDs i64 actuales; no son identificadores físicos de otro motor
  ni un ABI general. CPYOBJ selecciona el proveedor por el marcador declarado
  por su sesión, actualmente `postgresql`, conservando los resultados anteriores.
* La integridad devuelve CommandOutput común; su verificador PG y el contenido
  del informe no cambian. Los ámbitos de llamada delegan en enter_call/leave_call
  existentes; no se ejecutó CALL durante esta tanda.

Service::with_database sigue construyendo únicamente el PostgreSQL configurado
por la ruta anterior. No hay selector nuevo, inyección pública de motores,
configuración adicional, aceptación de licencia, software instalado o conexión
de prueba. La sesión PG conserva su constructor, SQL/DDL, ámbito QTEMP,
transacciones, autoridad y Drop anteriores. El cierre nativo mantiene sus efectos
previos; el puerto no añade commit, rollback, cleanup, replay ni recuperación.

## Pruebas y evidencia

PASS37 pruebas Rust distintas,6 nuevas: apertura opcional y fallo sin fallback,
conservación de UID/job y sesiones distintas, lifetime/Drop del objeto prestado,
rutas de comandos y propagación de errores; regresiones de tipos/errores comunes,
DDS, SQL parametrizado y selectores de catálogo. Las seis pruebas nuevas usan
un proveedor fixture claramente identificado; no ejecutan SQL, catálogo instalado
ni CALL, y sus operaciones no previstas fallan explícitamente. No implementan
ni califican un motor simulado como Db2.

Clippy estricto de biblioteca, formato y checkCL/C/COBOL/TUI PASS. Se comprobó por
comparación de fuentes que las operaciones PG de apertura/conexión, SQL, registros,
transacciones, autoridad, journal y Drop no cambian. Sólo se mueve CopyTarget,
se registra el adaptador y se delegan llamadas. Esto es preservación de código y
contratos, no aceptación de comportamiento contra PostgreSQL real.

Sin ejecutar: motor PostgreSQL/Db2, sesiones/daemon/worker/CALL/catálogo instalados,
F09 o equivalentes, servicios, ISO/rootfs/ARM64/full o nuevos comandos musl.
El gate execute_request y los cinco archivos F09 pendientes se mantienen intactos.
No se usa Andrex, Space ni CI externo.

## D1 y objetivo Db2 todavía pendientes

La frontera del servicio ya usa puertos. La implementación PG conserva todavía
orquestación de comandos y semántica de catálogo/archivos/journal junto a su
SQL concreto. Separar esas piezas compartibles requiere mantener el contrato
observable; no basta con duplicar el parser para otro motor o cambiar su nombre.
Los contratos wire SQL actuales siguen usando PostgreSQL/job, casts y placeholders
PG. Ningún motor nuevo puede anunciar soporte hasta implementar esas diferencias.

Db2 Community no productivo sigue como objetivo pendiente. Faltan el adaptador
real, elección/calificación de cliente/API/ABI y plataforma, precisión/NULL,
diagnósticos, transacciones/cursores y migración reversible. Instalación, licencia,
conexiones y aceptación real no se infieren de estas pruebas. Los requisitos
pendientes que dependan de F09 permanecen excluidos; SLS/TIMI fuera del alcance y
Code for IBM i/TN5250 futuros diferidos.
