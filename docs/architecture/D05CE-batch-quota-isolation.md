# D05CE — Aislar el rechazo de cuota del historial batch

El límite de historial es una política de admisión de F05. Rechazar un nuevo
intent antes de ejecutar el comando no equivale a una persistencia incierta.
Antes, `Manager::command_event` marcaba el control y el supervisor completo como
fallidos ante cualquier error. Una cuota llena dejaba el CALL exterior sin su
resultado reservado, convertía su salida conocida en Interrupted y bloqueaba
los demás trabajos en cola. Se reprodujo en Rust y con programas C autenticados.
D05CD permite cruzar el antiguo límite de una página; no resolvía este fallo al
alcanzar la cuota absoluta de 16 páginas.

El escritor ahora devuelve un error interno tipado sólo cuando ha leído y
validado completamente el historial y el nuevo intent excede la cuota antes de
cualquier escritura. El supervisor evita marcar incertidumbre únicamente para
ese tipo y una llamada de intent sin request previo ni response. No identifica
rechazos por texto o ErrorKind y nunca limpia una marca de fallo ya existente.

El rechazo sigue devolviendo CPF9898 antes del efecto y no crea un intent ficticio.
El programa puede decidir su salida. En el fixture C elige Exit7: el resultado
CPF0001 del CALL exterior ocupa su espacio reservado, el scheduler observa Failed
y el siguiente trabajo puede ejecutarse sin RCVJOB. No se garantiza éxito del
programa ni se reintenta un comando rechazado.

Un error de resultado, identidad, mutex, historial corrupto o almacenamiento
sigue marcando incertidumbre y bloqueando el supervisor. ENOSPC, EDQUOT y EIO no
son rechazos seguros de cuota del historial. Un mensaje idéntico al rechazo no
adquiere el tipo interno. Una página alterada conserva su contenido y encabezado;
no se repara ni devuelve un historial parcial.

La prueba nativa usa runtime privado y UID existente, con límites CALL normales.
Un programa C anuncia una barrera privada después del intent CALL real. El
fixture instala un historial válido sintético con 8190 pares resueltos para
alcanzar la frontera sin ejecutar miles de comandos ni ampliar límites. Tras
liberar la barrera, el C ejecuta el último DSPLIBL permitido y obtiene CPF9898 al
intentar CRTLIB. Se verifica ausencia de la biblioteca, resultado exterior,
secuencia/request/CPF, páginas inmutables, siguiente C con getters/NULL, CLI y
reinicio sin replay. Los pares sembrados son sintéticos, no una prueba de carga.
Otra raíz privada altera una página y verifica Interrupted y bloqueo del siguiente
trabajo. Los resultados y los fallos originales están en el cierre Cloud D05CE.

Cuota 16x1024, history1/2, scheduler16, CMD87, C ABI, protocolo y policy2.6 no cambian.
Tampoco cambian límites de tiempo/CPU, permisos del host o workflows. Retención
integral, recursos físicos, registry completo y aceptación F05–F13 siguen pendientes.
No se acredita ARM64 protegido, ISO instalada, full/cgroups, multiUID físico,
PostgreSQL actual, Oracle ni powerloss por estas pruebas locales.
