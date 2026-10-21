# D05BU — Biblioteca referenciada,OUTQ yspool,21/10/2026

Brecha original F05/F09: D05BT recuperaba las OUTQ ausentes del componente frío,
pero todavía exigía que otra operación hubiese restaurado sus bibliotecas.
La opción adicional `l400-spool-backup restore --restore-queues --restore-libraries`
yAPI `spool::backup::restore_with_libraries` recuperan contenedores privados
capturados ausentes con únicamente las OUTQ referenciadas yel spool quiescente.

El default yla opción de sólo colas conservan su contrato anterior. Las
bibliotecas/colas existentes deben coincidir exactamente; nunca se adoptan,
reparan ni sobrescriben. QSYS ausente nunca se crea. No es SAVLIB ni backup
completo de biblioteca: otros objetos de la fuente están fuera del paquete y
no se inventan al recuperar. El operador debe preservar sus respaldos propios.

## Publicación yrecuperación

Hasta128entradas ausentes combinadas,bibliotecas0700/carriers vacíos0600,
UID/GID actuales,sólo xattrs user.l400,IDs durables32hex minúsculas únicos,
metadata/authorities canónicos y*ALL actual. Se ligan NSS/boot/plataforma y
observaciones de grantees,sin remap/chown. El SHA esperado debe revisarse por
canal confiable; no es firma. El lease de raíz fría yguard pending impiden
runtime o recuperación concurrentes cooperantes. Se revalida el catálogo
existente,ausencia/IDs,FDs/nombres,inventarios ybytes antes del intent durable.

Se reutiliza el publicador yjournal1 de D05BT. Una biblioteca ausente se prepara
con todas sus colas capturadas yse publica como un solo Move NOREPLACE; colas
faltantes en bibliotecas existentes conservan Moves propios. El componente
`.spool` siempre va al final. Sus anclas físicas se rebindan conservando inode
del staging; historial,sesiones,recibos,dedup ycontadores lógicos quedan exactos.
La etiqueta de auditoría RSTSPOOL conserva UID/NSS real yjob offline nulo.
CMD83/policy2.6/ABI C/paqueteJSON1 no cambian.

Si la biblioteca se publicó antes de una interrupción,el replay reconoce ese
mismo inode sin reemplazarla. Colisiones retienen el intent yambos materiales;
no reintentar adoptando el destino. Un staging no aceptado con objetos no
capturados se preserva fuera de limpieza automática,con ruta en el error.
Directorio inseguro o intent previo se rechazan sin reparación de permisos ni
replay desde el CLI. El arranque normal recupera intents antes de abrir spool.
Un sync incierto conserva el destino. El lease es cooperativo yno protege contra
un operador que lo ignore.

Writers permanecen Stopped yno se reproduce ninguna entrega. Este circuito no
coordina mensajes/jobs/scheduler/PG,ni incluye efectos externos,destinos reales,
retención operacional,migración entre dominios/boots o recuperación instalada.

## Evidencia ylímites

Cuatro unidades nuevas: dos colas en biblioteca ausente con historial/dedup y
objeto fuente no capturado excluido;negativas QSYS/alias/pending/contenedor
existente cambiado;interrupción después de Move de biblioteca,replay next=0 y
colisión preservada;material inesperado en biblioteca staged conservado aun
tras recovery. Son inyecciones sintéticas,no powerloss físico.

La fixture nativa omite sólo su clon vacío de BACKLIB ysu OUTQ capturada. Verifica
opciones explícitas,metadata/ID/modes exactos,biblioteca sólo con esa cola,
auditoría ordenada yrecorrido autenticado Delivered/Held/Pending,writer detenido,
dedup/sesión,despacho pendiente explícito yreinicio sin replay. Los mismos checks
con binarios recuperados independientemente califican el respaldo,sin sumarse
como nuevos casos funcionales. QSYS sigue siendo un clon sintético.

Los logs finales,gates,cantidades,capacidad ypruebas de restauración se registran
en `evidence/spool-library-restore-20261021` fuera del repositorio. Las suites
locales no aceptan ISO/ARM64/full/UID ajeno/PG/Oracle/hardware ni F05–F13 completo.

PASS1235Rust,125Python,fmt/build/Clippy estricto/terminal,31checks nativos,
571regresiones yRC compuesto10.032s con el core actual reutilizado. El primer
smoke falló tras13checks por asumir que QGPL del bootstrap estaba vacía; se
preservó ycorrigió sólo la fixture con BACKLIB creada por CRTLIB autenticado.
El guard192MiB detuvo un build propio antes de los tests; se retomó con el pico
320 ya presupuestado, sin bajar reservas. Los logs se conservan; no se suman
intentos parciales ni repeticiones independientes al total de casos.
