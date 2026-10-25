# D07EE — el snapshot PRTF debe corresponder al archivo pedido

Corrección finita de R09/R10/R11/F07, sobre D07ED. El recorrido de una aplicación
no debe aceptar la definición de otro informe sólo porque su manifiesto es válido.
`CatalogedPrinter::resolve_with` comprobaba la coherencia interna del snapshot
(nombre, manifiesto, OBJID/hash) pero no su asociación a la referencia solicitada.
Se reprodujo: pedir `ORDAPP/REPORT` aceptaba un snapshot canónico de `OTHER/REPORT`,
con su manifiesto/hash correctos. No se trataba de corrupción de DDS o de cuota.

## Contrato conservado y arreglo

El lector ahora comprueba la referencia pedida antes de construir el printer y
prestar un contexto al productor. Biblioteca y objeto explícitos deben coincidir;
un nombre no calificado fija el objeto y conserva la selección LIBL del servidor.
Mayúsculas/minúsculas ASCII y espacios alrededor de componentes siguen la regla
existente de [`object::resolve_object_path`](../../libl400/src/object.rs).
No se modifica el pedido enviado ni se replica/descubre la LIBL en el cliente.
El error local explícito no inventa un CPF ni cambia autoridades o credenciales.

No se alteran protocolo, manifiesto, ABI, sumas, políticas OUTQ, admisión, dedup,
intento único o revalidación de PRTF al envío. El snapshot no se transforma en una
capacidad. La Session, el transporte y la autorización actuales se conservan.
El formato global sigue **no aprobado** por el límite ya registrado en D07ED;
no se reformatearon fuentes ajenas ni se volvió a intentar ese control.

## Verificación funcional

Antes: prueba nueva FAIL, con evidencia de la aceptación errónea. Después: casos
de biblioteca/nombre distintos rechazados y casos válidos calificados/no
calificados/case/espacios aceptados. Un fixture de aplicación usa un PRTF creado
por CRTPRTF y un snapshot del handler real, deliberadamente enrutado a otro pedido:
se detiene tras una lectura, sin entrar al productor, sin enviar L400PRTF y con
WRKSPLF vacío. No se inicia un writer ni un proceso de producto.

La regresión válida conserva crear→consultar→renderizar→admitir→DSPSPLF por handlers
reales, dos páginas y total decimal9007199254740992.20. El fixture es privado y
sintético; no es dispatcher instalado, ejecución Worker/CALL, prueba de terminal,
recuperación F09 ni aceptación de un motor SQL. Se usan herramientas ya existentes.
La calificación y comandos precisos se registran en el recibo Cloud de D07EE.

## Frontera hacia una versión preliminar

Se cierra una corrección de integridad de referencia del flujo de informe, no
una nueva familia de capacidades. Permanecen separados el adaptador instalado
JobSession/host del perfil de recursos, transporte interactivo, Worker/CALL y
la aceptación de una aplicación instalada; esas acciones continúan excluidas.
Para cruzar esa frontera hace falta delimitar la operación instalada y resolver
la revisión original F09 con acción/target/reason exactos por el mecanismo normal
cuando corresponda. Aquí no se dispone de ese evento completo y no se lo inventa,
reintenta ni rodea con otro runtime. Su riesgo es entrar al lifecycle/historial de
ejecución actualmente excluido; no basta ampliar una autorización genérica.

Db2 permanece objetivo pendiente de los [insumos definidos](../plan/db2-driver-prerequisites-20261024.md),
no sustituido por PostgreSQL. DDS condicionado/fijo tradicional aún requieren sus
fuentes/contratos faltantes; PTF y retención sus decisiones explícitas. Adaptación
nativa del perfil3 sigue como código ausente, distinta de aceptación instalada.
SLS/TIMI y futuros Code for IBM i/TN5250 conservan su exclusión/diferimiento.

Calificación final: **28 pruebas distintas PASS**,3 nuevas; Clippy estricto,
formato focalizado y compilación TUI PASS. GNU Rust1.99.0 persistente, offline/locked,
un trabajo; no nuevo toolchain ni calificación ISO/ARM64/musl/XML.
