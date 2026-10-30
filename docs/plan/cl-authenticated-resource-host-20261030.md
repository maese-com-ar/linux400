# Host CL autenticado dentro del préstamo Resource — 30/10/2026

Actualización posterior: tras el retiro exacto de los 20 temporales aprobado,
se completaron rlib y daemon del código final, con 37 comprobaciones sin DB.
Ver [cierre del enlace final](cl-final-link-only-20261030.md). El corte de
capacidad narrado abajo queda como evidencia de la primera etapa, sin cambiarla.

El productor Resource revisado ya puede invocar un cuerpo **CLJOB1 existente,
sin parámetros**, mediante `Context::call_cl("LIB/PGM")`. Selecciona el objeto
real por catálogo, valida bytes/OBJID/toolchain y conserva las comprobaciones
de CALL, STRSQL y SNDPGMMSG. No acepta una aprobación nativa desde datos ni
ejecuta ELF como alternativa. La ruta CALL de clientes sigue rechazando PARM
y el compilador continúa rechazando PGM PARM para CLJOB1.

## Un solo Job, Session y puerto SQL

La entrada Resource toma temporalmente el mismo Box DB del campo de la Session
y lo devuelve mediante un guard de préstamo. Eso permite prestar la Session
original de forma inmutable para autorización mientras su DB real está en la
fachada SQL retenida. No se clona Session, no se construye otro driver/sesión
SQL ni se inicializa otra conexión. El guard devuelve el mismo Box ante éxito,
error o unwind y no ejecuta SQL desde Drop.

La autorización del Host es una capacidad prestada, interna al servicio, que
sólo se instala desde el JobView autenticado. Un Scope construido por la API
genérica no obtiene esa capacidad por un flag o bytes de cliente. El Host
reutiliza Selected::check y el catálogo Arc del llamador antes y después de
cada efecto y al aceptar el cuerpo. Comprueba la autoridad de cada comando y
la declaración SQL del productor; un cambio de OBJID o revocación posterior a
SQL retiene la respuesta sin repetir ni deshacer ese efecto.

RUNSQL usa la fachada y el scope de cursores/transacción que ya pertenecían al
Job. Instala el contexto de ejecución del llamador alrededor de la operación
física y restaura el contexto anterior al volver. SNDPGMMSG mantiene la misma
normalización, truncado UTF-8 y límite de salida de 128 KiB del Host anterior.
Los errores se conservan estructurados en la API Rust; la barrera compartida
puede retener la respuesta nativa si un productor captura el fallo e intenta
retornar éxito. No se agregó un mapeo general CPF/MCH/SQLSTATE de parámetros.

Se cobra el mismo presupuesto Resource de trabajo/calls/depth, sin reiniciarlo
ni reembolsar consumos. Este helper ejecuta un cuerpo local dentro de la
invocación Resource existente; no acredita CALL/ILE general ni una ABI nueva
de parámetros. Los límites y rechazos del motor anterior siguen vigentes.

## Pruebas y correcciones

La selección pertinente del core actual pasó **162 tests Rust distintos**:
149 de regresión previa, ocho consumidores autenticados nuevos y cinco del
canal compartido. El registro completo tiene 1474 entradas; no se ejecutaron
todas. Los ocho consumidores prueban:

- mismo Job, transacción exterior, cursor y Box DB retenidos;
- revocación de programa, CALL, STRSQL y SNDPGMMSG antes de su efecto;
- reemplazo de OBJID después de SQL, sin replay;
- fallo SQL capturado que no puede publicar copy-out ni provocar rollback;
- límites compartidos de calls y trabajo antes de SQL;
- resultado SQL incierto, salud inutilizable y siguiente intento sin replay;
- pánico del productor capturado por el wrapper Rust, con el mismo Box devuelto
  y sin inventar SQL/cleanup o envenenar una fachada sin resultado incierto;
- contexto físico SQL del llamador correcto y contexto anterior restaurado.

Son consumidores con handler, catálogo, manager, Session y fachada reales en
proceso; sólo el puerto físico de datos es sintético. No prueban PostgreSQL real.
TDD comenzó con la API ausente. La revisión agregó otra regresión que reprodujo
la falta del contexto de ejecución en SQL; se corrigió antes de publicar y
pasó GREEN. La expectativa inicial de envenenar SQL por un pánico ya capturado
sin efecto SQL se corrigió según el wrapper existente; no se cambió su política.
Los fallos y sus logs quedaron conservados.

El core actual y su metadata Clippy se construyeron con Rust 1.99.1 directo,
default/opt0/debug0/strip=debuginfo y el grafo e2 calificado existente.
Clippy de producción PASS. El primer enlace de biblioteca/daemon pasó antes de
la corrección final de contexto SQL; su reenlace final no terminó, como se
detalla abajo. Se reutilizaron los slots del candidato; dependencias,
lockfiles, fingerprints y baseline no se regeneraron o alteraron.
No es PASS de Cargo global, root-default, release ni la variante RPG pendiente.

## Daemon sin DB previo a la corrección final y límites de aceptación

El daemon anterior a la corrección final de contexto SQL pasó **37
comprobaciones con el UID real del kernel**:
publicación/selección/CALL, UTF-8, RETURN, IF/ELSE y lógica conocidos, enteros y
aritmética, DOWHILE cero/tres vueltas, SQL no seleccionado, retorno desde bucle,
reapertura e identidad del objeto, y rechazo de PARM/fuente parametrizada sin
reemplazar bytes/OBJID/autoridades. SQL seleccionado sin adaptador sigue fallando.
Dos procesos terminaron con exit0 y cierre durable del job; sockets y fixture
propios se retiraron. No se configuró DB ni se crearon credenciales.

Ese binario acredita el subconjunto cerrado sin DB de aquella revisión; **no
acredita el código final corregido**. El puente final está probado en el core
en proceso con el puerto sintético; no se le atribuye aceptación en daemon,
contra PG real o a través de G06. G06 sigue parcial y
cerrada; no se abrió otra tanda. CI remota, Cargo global, instalación y perfiles
full/BPF/ZFS/cgroups/cross-UID siguen pendientes.

Se conservaron las guardas inicial 5,5 GiB, piso final 5 GiB, reserva 2 GiB,
umbral de crecimiento total 512 MiB y ejecución acumulada máxima 300 s. La
continuación para la regresión de contexto conservó los contadores y el espacio
inicial del primer bloque; no reinició límites. Hubo una desconexión transitoria
del executor: se verificó el resultado del proceso existente antes de seguir.
La guarda detuvo el reenlace final al detectar 562.946.048 B (536,9 MiB) de
crecimiento muestreado frente al umbral de 512 MiB; el muestreo alcanzó a
observar un exceso de 24,9 MiB antes de terminar rustc. El piso de espacio se
conservó, con aproximadamente 5,79 GiB libres. No se reinició el presupuesto ni
se intentó otro daemon después del corte. La biblioteca y runtime anteriores
conservaron sus hashes; quedaron temporales de compilación que no se borraron.
Los hashes de 693 archivos protegidos y SDK permanecen intactos; no hubo otra
poda, PG, credenciales o cambios persistentes de permisos/seguridad. El baseline
4d2e18e permanece recuperable junto con el candidato nuevo, sin copias de SDK
o bundles completos adicionales.

Siguiente paso: resolver el pico/temporales mediante una propuesta verificable,
sin nuevas podas ni reiniciar esta etapa fallida para forzar el enlace, y
completar biblioteca/daemon del código final. Después calificar el backend real mediante
una tanda explícita autorizada, definir y calificar productor/ABI de parámetros
antes de abrir su gate, y completar los restantes bloques del preliminar. No
se declara completa la versión ni se fusiona o despliega PR17.
