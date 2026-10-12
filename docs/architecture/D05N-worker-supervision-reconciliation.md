# D05N — Reconciliación entre supervisor y writer durable

Extiende D05C exclusivamente con destinos sintéticos. No crea drivers reales,
servicio independiente ni política/TTL de retención. El estado durable y el
registro de workers vivos son fuentes distintas; nunca se adopta un worker
histórico ni se reproduce un efecto al reconciliarlas.

Antes de start, dispatch único, end o reconciliación se revalidan autoridad,
owner UID/perfil, NSS, biblioteca, OUTQ/ID, binding y marker existentes. Un
worker terminado se une antes de decidir; Running sin supervisor se persiste
Interrupted. Start no se vuelve idempotente si durable no es Running, si el
handle terminó o si está detenido. Reconciliación/dispatch único no pueden
alterar un writer aún supervisado, aun con durable Interrupted/Stopped.

Shutdown conserva nombres/sesiones en un registro transitorio de joins antes
de retirar handles. La vista muestra STOPPING con WORKER_SESSION original;
start/dispatch/reconcile y otro shutdown del mismo ámbito fallan hasta terminar
los joins y comprobar el store. Cuenta hacia el límite de 64 workers. Orden de
locks: store → workers → joining; shutdown libera workers/joining antes de unir,
y toma store sólo después. Un join terminado no concede autoridad a su sesión.

Después de los joins, Running residual se persiste Interrupted, incluso en
shutdown de una sesión. Panic/error no se presenta como cierre exitoso; claim
incierto sigue Interrupted y exige decisión explícita DELIVERED con prueba
exacta o CANCEL. No autorreplay, reparación de permisos ni reapertura del store
poisoned. Persistencia incierta mantiene bloqueo hasta recovery/reapertura.
Una consulta denegada no reconcilia ni modifica snapshots.

Fault injection: worker vivo con estado divergente, Running sin supervisor y
revocación, panic posterior a claim, join bloqueado con comandos concurrentes;
se revisan bytes, ausencia de salida y recuperación explícita. Prueba nativa:
UIDs reales, snapshot inmóvil bajo cola retenida, rechazo de reconcile/run con
loop vivo y SIGKILL/reinicio del daemon sintético con autoridad revalidada.

Esto corrige consistencia del subconjunto synthetic/session-owned; no acepta
G05, power-loss, destinos reales, perfil full ni producción. Batch y el cierre
integral del supervisor se revisan en bloques siguientes, sin reducir alcance.
