# D05CB — diagnóstico de historiales interactivos propios, 21/10/2026

El inventario `L400DSPSESSIONLOG SESSION(*ALL)` permitía descubrir sesiones, pero
rechazaba CLASS distinto de *ALL. Para localizar errores o resultados pendientes
había que abrir cada historial por ID, aunque esas clasificaciones ya existían
en la consulta individual. Tres pruebas Rust y un cliente nativo autenticado
reprodujeron la limitación antes del cambio.

## Circuito y contrato

El inventario acepta ahora los cinco valores CLASS existentes. El operador
localiza historiales propios que contienen la clase, selecciona un SESSION y
consulta los mismos eventos con ese filtro. Un único clasificador se usa en las
dos vistas:

| CLASS | Observación seleccionada |
| --- | --- |
| *ALL | Todos los eventos; incluye historiales vacíos en el inventario |
| *INFO | Resultado CPF0000 |
| *ERROR | Resultado con otro código; no es severidad numérica IBM |
| *INTENT | Intención que tiene resultado observado |
| *PENDING | Intención sin resultado observado |

Se mantienen las seis primeras columnas SESSION/UID/PROFILE/CLOSURE/EVENTS/PENDING.
Se agregan CLASS y MATCHES: filtro aplicado y cantidad total de eventos de esa
clase en cada historial. EVENTS y PENDING siguen describiendo el historial
completo, no sólo la clase seleccionada. MATCHES cuenta observaciones, no efectos
confirmados. *ALL muestra también el historial vacío con MATCHES=0.

La clasificación se aplica antes de FROM. En inventario, FROM es el ordinal
positivo entre historiales propios que califican, ordenados por SESSION, con
128 filas por página. Cada pedido es una vista fresca: no se garantiza snapshot
entre páginas ni orden cronológico de IDs. En consulta individual, FROM continúa
siendo secuencia de evento. No se añade parámetro o valor CLASS, ni cambia el
formato persistido, CMD86, transporte 1, CABI, scheduler 16 o policy 2.6. La ayuda
autenticada y sus ejemplos describen las dos formas sin cambiar la definición
compilada persistida.

## Identidad e integridad

La consulta conserva NSS/UID/perfil actuales, definición compilada y *USE al
entrar y antes de publicar. El filtro no permite indicar otro usuario, incluir
un total oculto o saltarse validación física. El inventario mantiene sus límites
de 1024 sesiones, 16 páginas de hasta 1024 eventos y respuesta de 128 filas;
verifica nombres, ownership, enlaces, headers y páginas antes de usar sus datos.
Un dato inseguro o error de identidad/definición/cancelación no publica filas
parciales. El mutex mantiene estable la vista local frente a starts/events/closure.

PENDING no infiere resultado, falta de efecto o necesidad de replay. OPEN sólo
indica que no se guardó un cierre; no certifica proceso vivo. La consulta del
usuario mantiene el registro de su propia intención, que puede aparecer como
pendiente durante ese mismo pedido. No se ejecuta, repara, purga o reintenta nada
por descubrir un historial. La consulta histórica preserva sus bytes.

## Validación local

PASS: 1279 Rust (tres nuevas), 125 Python, formato, build offline, Clippy estricto
y terminal. Las nuevas pruebas comparan todas las clases de descubrimiento con
la selección exacta, excluyen dueño sintético distinto, verifican paginado de
130 historiales calificados intercalados con 130 no calificados y clasificación
cuando intención y resultado cruzan una página archivada. El core quedó congelado
con 308 entradas Rust/Cargo.

PASS: 28 controles nativos con el UID real existente. Cubren triage de error,
selección exacta, información, intenciones resueltas y pendientes, columnas,
contratos inválidos, C con getters cacheados, CL compilado, CLI autenticado,
CMD obsoleto sin reparación, archivo inseguro sin tabla parcial y reinicio del
daemon. OPEN pendiente y dueño almacenado distinto son fixtures sintéticos;
no aceptación de caída física ni ejecución con otra cuenta.

El primer fixture esperaba dos intenciones resueltas y omitía el saludo SESSION
que realiza el cliente antes de los dos comandos explícitos. Se corrigió a tres
según la respuesta y el helper, conservando el FAIL. No cambió producto, límites
o timeout. PASS: 657 controles de 15 regresiones, incluidos 36 de catálogo/C activo y
26 de WRKSYSSTS con host NULL. RC compuesto PASS en 11,027 s, reutilizando el
core congelado y ejecutando docs, matriz, DDS, smokes, backup/upgrade restantes.
Los 27 artefactos restaurados con bytes/modos/SHA repitieron los mismos
28 controles PASS en 8,793 s, sin reconstruir. La recuperación fuente verifica
blobs/modos/SHA, ancestros/refs/fsck y 35 pruebas del gestor; manifiesto de cierre
local con SHA y resultado final. Las repeticiones de respaldo no se suman como casos funcionales.

## Capacidad y conservación

Antes de compilar se recuperaron exactamente 467423232 bytes de /tmp de 33
archivos duplicados y sin uso: 27 artefactos SDK D05CA restaurados, tres bundles
fullbase extraídos y tres bundles delta extraídos. Sus 157 comprimidos de origen
se verificaron por SHA; el contenido de cada miembro se comparó en bytes/modo/SHA.
Los clones conservaron código, objetos, refs, configuración y fsck autónomos.
Antes de reutilizar el fetch local de esos clones hay que rehidratar el miembro
exacto desde su archivo comprimido conservado, sin cambiar configuración.

Se obtuvieron las 33 leases exclusivas sobre FDs de sólo lectura y flock Cargo
antes del primer unlink; todas las operaciones devolvieron éxito registrado.
No se crearon copias o archivos comprimidos para esta limpieza. No se retiró
ninguna base, delta comprimido, fuente, historia Git o evidencia única.
Presupuesto 80 MiB workspace/720 MiB tmp financiado antes del producto; reservas
256/512 MiB intactas. El nuevo cierre usa respaldo incremental con verificación
de fuentes y SDK independientes, conservando sus bases y cadenas.

Sólo este Cloud. No se consultaron /proc, métricas host o fuentes alternativas,
ni se cambiaron permisos o accesos. WRKSYSSTS conserva sus campos host NULL.
Sin solicitud GitHub: GET PR17 HTTP401 previo no reintentado; PATCH/push no
ejecutados. Once commits previos locales conservados; esta tanda agrega otro
cierre local. Último push confirmado 514c653b; PR17 observado draft/develop.
Cuotas y estado remoto actuales desconocidos. Sin Andrex, producción, gastos,
credenciales nuevas, merge, tags, release, deploy o CI manual.

Siguen pendientes retención/purga operacional, registro multiusuario completo,
recursos/cgroups, ISO instalada, ARM64 real CPYOBJ/RestrictSUIDSGID, full BPF/ZFS,
Oracle/PostgreSQL real, hardware, power-loss y recuperación coordinada. Este
circuito parcial de F05/F08 no acepta el conjunto F05–F13 o G05/G08.
