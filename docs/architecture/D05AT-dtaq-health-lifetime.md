# D05AT: persistencia incierta de DTAQ entre llamadas

El registro de salud conservaba referencias débiles. La caché de sled retenía la
base, pero el último `DataQueue` podía desaparecer al terminar un request. Tras
una falla de persistencia/acuse, una apertura posterior en el mismo runtime
creaba otra salud limpia sobre la misma base cacheada. La unidad anterior FIFO
permitía reiniciar la salud descartando todos los handles; ese límite no sirve
para la integración del servicio, que usa handles temporales por llamada/poll.

La regresión nueva reproduce el caso con eliminación real y flush exitoso de
sled, seguido de un error de acuse inyectado: desaparece la primera entrada,
permanece la segunda, se descarta el handle y la reapertura debe seguir bloqueada.
Falló sobre el comportamiento anterior y pasa con la corrección. El primer
intento del fixture tuvo un error de tipos; ambos logs se conservan separados.
No es una falla real de disco, cuota, hardware o energía.

El registro ahora conserva la salud hasta el cierre explícito de la caché. Un
handle se registra antes de adquirir la base: el cierre ve también constructores
en progreso. El cierre toma caché y gate de salud, rechaza handles vivos y mantiene
excluidos registros nuevos mientras flush/eviction terminan. Sólo después del
éxito retira la salud correspondiente. Un error no la limpia. Un registro con
mutex inválido falla cerrado; no se recupera silenciosamente con `into_inner`.
Las operaciones de otras colas permanecen independientes.

No hay comando nuevo de reset ni reintento automático. La recuperación normal
requiere detener/reabrir el runtime y revisar su estado durable; el cierre interno
quiescente también es la frontera usada por la administración de namespace
journaled. No se deben usar movimientos/eliminaciones para adivinar el resultado
de un receive incierto. No se reinsertan datos ni se repite la operación original.
Un proceso nuevo sigue recuperando el backend; esto no añade un marcador durable
de poison ni exactly-once para aplicaciones tras una respuesta perdida.

Cuatro regresiones nuevas prueban retiro FIFO y send keyed inciertos al perder
el último handle, otras colas, cierre con handles activos/constructor, recuperación
quiescente, recreación limpia y fallo del registro privado. La unidad FIFO previa
se enmienda explícitamente para exigir cierre de caché, como la prueba keyed de
recuperación. Se conserva su fuente original/SHA en la evidencia. Recorridos
nativos C/COBOL/CL, FIFO/esperas y keyed validan que la operación ordinaria y el
reinicio siguen funcionando; no inyectan fallas de IO reales.

Sin formato persistente, metadata de comandos, tipos de objetos, ABI C/protocolo,
dependencias o cambios de host. Sled es el backend probado. No introduce una
cuota global: el límite operativo de la caché continúa pendiente. Llamadas directas
legadas deben quiescer sus usuarios para administración de namespace; no se
certifican alias arbitrarios o handles retenidos fuera de ese contrato. BerkeleyDB,
power-loss, BPF/ZFS/full, ARM64 protegido y aceptación ISO siguen sin calificar.
La recepción keyed con MAXLEN y sus waits cooperativos es el siguiente incremento.
