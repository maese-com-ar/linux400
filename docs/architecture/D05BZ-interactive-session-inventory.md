# D05BZ — Descubrimiento del historial interactivo propio,21/10/2026

El circuito original F05/F08 de registros operativos permitía leer observaciones
interactivas anteriores sólo conociendo su ID exacto. Tras reconectar no había
un comando para encontrar esos IDs: hacía falta acceso al filesystem o conservar
el saludo anterior. Este incremento completa descubrimiento→selección→consulta
histórica propia usando el servicio autenticado y los formatos existentes.

```
L400DSPSESSIONLOG SESSION(*ALL)
L400DSPSESSIONLOG SESSION(*ALL) FROM(129)
L400DSPSESSIONLOG SESSION(id_devuelto) FROM(1) CLASS(*ERROR)
```

`SESSION(*ALL)` lista únicamente el UID/perfil NSS autenticado actual; no todos
los usuarios y no una excepción de operador. El guard de catálogo/kernel/pending
sigue vigente. El modo nuevo exige la definición compilada vigente y *USE con
identidad/grupos frescos, al entrar y antes de devolver. Se rechazan reemplazos,
metadatos obsoletos o datos inseguros sin publicar una tabla parcial ni reparar.
El estado físico del contenedor se revalida bajo el mutex local existente.

Columnas: SESSION, UID, PROFILE, CLOSURE, EVENTS, PENDING. SESSION usa el ID
canónico; orden lexical estable dentro de una consulta. CLOSURE es lo grabado:
OPEN, CLOSED o FAILED. OPEN no prueba vida de proceso; no se añade PID, proceso
activo, binding, reserva, job batch o resultado supuesto. EVENTS cuenta todo el
historial validado, incluidas páginas; PENDING cuenta intenciones sin resultado
correspondiente. Cerrar una sesión no resuelve ni repite esas intenciones.
Como antes, consultar se registra como comando en el historial de la sesión
actual; el inventario no modifica los historiales seleccionados. Los conteos
del propio query pueden incluir su intención todavía abierta.

La respuesta se acota a128 filas y las mismas capacidades de1024 sesiones y16 páginas
por historial. Se valida nombre canónico, inventario de páginas/headers, ownership
físico y bytes/hash/identidad de las páginas leídas. Un archivo extraño, symlink,
hardlink, corrupción, cancelación o página sin header impide devolver la vista.
El armado procesa un historial por vez y conserva sólo las filas acotadas.
No borra nada ni adopta material no reconocido para hacer espacio.

En inventario, FROM es un ordinal positivo entre los historiales propios, luego
del filtro de propietario; no filtra por IDs ajenos. Cada página es una vista
fresca, sin snapshot entre pedidos: nuevas sesiones pueden desplazar ordinales.
La respuesta indica next FROM cuando hay más. CLASS debe ser*ALL en inventario;
para clase de eventos se selecciona un ID. SESSION omitido/*CURRENT o ID exacto
conserva el modo de eventos y FROM como secuencia, incluido el límite128previo.
No se agrega filtro de usuario arbitrario ni paginación que prometa snapshot.

CMD86 documenta el nuevo valor SESSION y la doble semántica FROM. El bootstrap
explícito actualiza los metadatos preservando ID de *CMD; el inventario rechaza
schema85 sin reparar automáticamente. Las26suites con afirmaciones positivas de
schema se actualizan juntas, manteniendo intactos los valores negativos antiguos.
No cambia el formato de historia1/2, scheduler16, transporte1, CABI, policy2.6,
Cargo.lock ni dependencias. No se agrega migración/adopción histórica implícita.

Dos pruebas nuevas fallaron antes del arreglo por Invalid runtime session
identifier al usar*ALL. El core final pasa1268 Rust (cinco nuevas),125 Python,
fmt/build offline/Clippy estricto y terminal. Las nuevas pruebas cubren ownership,
131filas propias con página128+3, cierre/intención sin resolver, identidad/CMD
obsoletos, páginas archivadas corruptas, cancelación y entradas inesperadas.
Los28 checks nativos usan el UID real existente y fixtures privados: descubrimiento,
C llamando al nuevo inventario al depth1, cierre/reconexión/bootstrap/reinicio,
selección histórica, ausencia de payload, tabla acotada/contratos inválidos,
OPEN frío sintético, otro propietario almacenado sintético y hardlink inseguro.
Los dos últimos no son ejecución de otro UID ni crash/powerloss reales.

Se conservan fallos de preparación del fixture: SNDPGMMSG incompleto produjo
CExit7, sin CPF exacto capturado; WRKSYSSTS produjo CExit7/NATIVE_RPC9898 porque
no está disponible en el servicio; el fixture final llama el nuevo inventario.
Un assert negativo esperaba tables=[] aunque el wire omite tablas vacías: se
corrigió para exigir ausencia de filas, sin aceptar una tabla parcial. No cambian
producto o timeouts por esos ajustes. El stdout sintético C no aparece en las
observaciones durables. No se declara implementado WRKSYSSTS por este circuito.

Antes de editar código se recuperaron463302656 bytes/tmp de30 copias exactas
archivadas/en desuso:27SDK recuperados de D05BY y3history.bundle extraídos de
restauraciones completas. Se verificaron152 comprimidos, clones autosuficientes,
bytes/modos/SHA y30 leases exclusivas antes del primer unlink con lock Cargo.
Las fuentes/Gitobjects/refs/historia/config y bases/cadenas quedan. Para futuro
fetch de esos clones, rehidratar el miembro de la base fuente al path de entrada
retirado; no se cambia su config ni se elimina historia. Reservas256/512MiB y
presupuesto80/720 financiados. Ninguna copia nueva para esa limpieza.

PASS1121 checks en26 suites de regresión, incluidas25afectadas porCMD86 y el
circuito activo36checksD05BY. Las18suites completas no se repitieron tras corregir
dos strings JSON85 restantes de named_user_jobs; se conserva ese fallo de fixture.
RC compuesto10.523sPASS reutiliza307entradas core inalteradas y ejecuta docs,
matriz, smokes y backup/upgrade restantes. SDK27 restaurados bytes/modos/SHA y
el mismo circuito28PASS en4.327s sin rebuild; no otros28casos funcionales.
La restauración fuente/base/delta/HEAD/tree/fsck y35tests del gestor se documenta
en el cierre local D05BZ. No son backup coordinado operativo.
No hay retención/purga automática ni integración completa de registry interactivo/
batch, recursos reales o G05. No se certifica ISO, ARM64 real, full BPF/ZFS/cgroups,
multiUID, Oracle/PG/hardware, reboot/powerloss, migración o aceptación F05–F13.
Toolchain1.99.0 y excepciones previas no se declaran actualizadas sin consulta.

Los9commits locales previos se preservan. GETPR17HTTP40121Oct03:07 no se reintenta;
PATCH/push de esta tanda no se ejecutan. Último push confirmado514c653b03:05:29,
PR17última observación draft/develop, remoto/cuotas actuales desconocidos. Cuerpo
PR congelado intacto. Sólo Codex Cloud; sin Andrex,producción,credenciales/accesos
nuevos,permisos del host,gastos,merge,tags,release,deploy niCI manual.
