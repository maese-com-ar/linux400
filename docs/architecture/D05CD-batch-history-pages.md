# D05CD — Historial batch paginado y consulta acotada

F05 necesita conservar observaciones operativas de trabajos finitos y F08
consultarlas desde el runtime. Antes, CALL más 511 comandos anidados agotaban
1024 eventos: el siguiente intent fallaba antes de ejecutar el comando. La
reproducción Rust falla por capacidad y el programa C de 520 DSPLIBL termina
Interrupted, con historial de resultado incierto. Los logs originales se conservan.

El historial batch ahora admite 16 páginas de 1024 eventos, incluyendo una página
activa. Cada intent reserva espacio para su resultado, incluso con CALL anidado;
al alcanzar la cuota se rechaza un nuevo intent antes del efecto. No se trunca el
historial. No cambia el límite de tiempo, CPU, recursos o salida nativa de CALL.
El límite de bytes sigue siendo 256 KiB por archivo, con validación física de
propietario, modo privado, archivo regular, enlace único y NOFOLLOW.

Los archivos history1 existentes se leen sin escribirlos. El primer desborde
publica una página inmutable enlazada al número de trabajo, sesión e índice,
con SHA256 guardado en el pequeño encabezado history2. Se publica con NOREPLACE,
sync de archivo y directorio antes del reemplazo atómico del encabezado, único
punto de commit. Una página publicada justo antes de interrumpirse el commit
sólo se tolera si es copia exacta del prefijo completo ya comprometido; permanece
inerte hasta un append válido. No se adopta una cola no comprometida. Página
ajena, alterada, insegura, inesperada o sin encabezado válido produce error sin
reparación, replay ni respuesta parcial. Se validan todas las páginas aunque la
consulta elija sólo la cola. El runtime anterior no lee history2: no degradar
archivos paginados ni volver a un binario anterior sin una revisión de recuperación.

`DSPJOBLOG JOB(n) FROM(1) MAXENT(1024)` conserva las seis columnas SEQUENCE,
REQUEST, COMMAND, DEPTH, CODE y REFERENCE. FROM es secuencia inclusiva positiva;
MAXENT admite 1..1024, por defecto 1024. Si hay más eventos se informa el siguiente
FROM. El texto nativo conserva su límite independiente de 256 KiB y no se pagina.
Una secuencia posterior al final produce cero filas. Para historiales anteriores
que caben en una respuesta se conserva el contenido predeterminado.

Los parámetros nuevos requieren CMD87 y bootstrap explícito de definiciones
compiladas conservando IDs. DSPJOBLOG exige definición actual y CMD USE, además
de identidad NSS actual, propiedad UID/perfil o JOBQ ALL y vínculos del scheduler.
Una definición obsoleta se rechaza sin actualizarla automáticamente. Las pruebas
positivas del catálogo se ajustan a CMD87 y los casos obsoletos siguen negativos.
C ABI, protocolo, scheduler16 y policy2.6 permanecen iguales.

El circuito nativo usa el UID existente, runtime privado y fuente sintética C:
520 comandos con límites predeterminados, selección que cruza la página,
getters C/NULL, CL compilado, CLI, rechazo de entradas inválidas, corrupción fuera
de la selección, hardlink y CMD obsoleto, y reinicio sin repetir el trabajo.
Los resultados, conteos y SHA finales quedan en el cierre local D05CD y resume.

La recuperación usa SDK27 nuevo reconstruido desde fullBH más delta. La fuente
se restaura en un worktree nuevo del almacén Git D05CC, restaurado previamente
desde archivos independientes; conserva HEAD, índice, código, refs y objetos
anteriores de ese almacén. No representa un segundo clon completo. El fullbase
y delta fuente siguen disponibles para un clon autónomo cuando haya presupuesto.

No se certifica retención/purga integral, exactly-once, corte de energía real,
multiUID físico, cgroups/full, ARM64 ni instalación/ISO. Las métricas host siguen
NULL cuando su fuente no está disponible. No se usa /proc ni un colector alternativo.
