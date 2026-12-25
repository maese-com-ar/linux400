# D05CA — WRKSYSSTS autenticado en el servicio, 21/10/2026

`WRKSYSSTS` figuraba en el catálogo, pero faltaba su manejador en el servicio.
CLI configurado y C genérico recibían CPF9898. El símbolo exportado usado por CL
podía ejecutar el colector local aunque existiera un runtime configurado.
SystemPanel abría un CLI mediante el entorno en vez de usar su cliente ligado.

Se reprodujo CPF9898 antes del cambio con una prueba Rust y un cliente nativo
autenticado. Ambas fallaron en el despacho, antes de ejecutar el colector local.
El diagnóstico del colector se hizo leyendo código; no se ejecutó ni se leyó
`/proc` o una fuente alternativa de las mismas métricas.

## Vista disponible

El comando sin parámetros devuelve configuración efectiva del servicio, contexto
del pedido, límite de CALL y conteos de estados persistidos de jobs autorizados.
Se conservan NO_PARAMS, CMD86, historia 1/2, scheduler 16, transporte 1, CABI y
kernel policy 2.6. La ayuda del runtime describe la vista; la definición legacy
persistida no cambia. No hay dependencia, migración o parámetro nuevo.

La tabla SETTING/VALUE/MEANING identifica AUTHENTICATED_RUNTIME, visibilidad,
límite de admisión batch, límite de CALL, fallo observado por el supervisor y
presencia de guard configurado. Los límites batch 41 e interactivo 30 del fixture
pueden coexistir: no se modifican para igualarlos. STORED_STATE/COUNT distingue
once estados, incluidos Held y RunningHeld. Running describe un registro guardado;
no certifica un proceso vivo. La consulta no hace claim, join/reap, liberación de
reservas, reparación ni replay. El bit de fallo describe esta instancia; false
no acredita salud global.

HOST_CPU_LOAD, HOST_MEMORY_TOTAL_BYTES, HOST_MEMORY_AVAILABLE_BYTES y
HOST_UPTIME_SECONDS son NULL explícitos; el texto muestra UNAVAILABLE. No se
inventan valores ni se buscan por sysinfo, sysfs, cgroups u otra vía. Se cierra
el despacho autenticado y la consulta de estado del runtime, con métricas del
host y WRKSYSSTS/G08 completos todavía pendientes.

Se mantienen los guards comunes de catálogo, kernel y recuperación pendiente.
Se exigen definición compilada vigente y *USE, con NSS/grupos actuales al entrar
y antes de publicar. Bajo catálogo→store se verifican bindings, identidades y
*USE actuales de JOBQ/SBS. Se cuenta al dueño con UID/perfil actual o al usuario
con JOBQ *ALL; los registros sin binding o autorización actuales se excluyen sin
revelar un total oculto. Fallo de identidad, store, definición o cancelación no
publica tablas parciales. No se muestrean PIDs ni procesos.

## Entradas y fallos

C genérico y CLI configurado usan el manejador del servicio. `l400_wrksyssts`
reenvía una vez cuando hay runtime configurado, imprime el resultado cacheado y
conserva el CPF incluso si falla el transporte. No pasa al colector legacy tras
ese resultado. Los getters conservan tablas y NULL sin una segunda solicitud.
La rama legacy sin configuración permanece y no se ejecutó en esta aceptación.

SystemPanel ligado usa su cliente autenticado y conserva identidad/contexto.
F5 revalida; un error elimina datos previos y conserva el CPF real. No ejecuta
CLI ni colector local en esa rama. Una prueba nueva detectó CPF2204 oculto tras
CPF9898 en el primer cambio; se corrigió el producto y se conservó el FAIL.
La rama TUI sin cliente ligado no se calificó como parte de esta corrección.

## Validación y recuperación

PASS: 1276 pruebas Rust (ocho nuevas incluidas), 125 Python, formato, build offline,
Clippy estricto y terminal. El core final se repitió por la corrección TUI y quedó
congelado con 308 entradas Rust/Cargo. No se suman ejecuciones repetidas como casos.

PASS: 26 controles nativos con el UID real existente, runtime privado, C genérico,
FFI, CL generado y CLI. Cubren NULL, lectura sin efectos, límites/contextos,
cola retenida, C batch finito con otro job pendiente, cancelación, reinicio del
daemon, transporte configurado fallido y CMD obsoleto sin reparación. El primer
fixture esperaba 41 para CALL interactivo; se corrigió a 30 según el helper
existente, conservando el FAIL sin cambiar límites del producto. DTAQ WAIT usa
el contrato hexadecimal de un byte existente, sin permisos nuevos.

PASS: 631 controles de 14 regresiones, incluidos los 36 de catálogo/C activo
D05BY. RC compuesto PASS en 10,273 s: reutiliza el core congelado y ejecuta docs,
matriz, DDS, smokes, backup y upgrade. No se ejecutaron eBPF, QEMU o instalación.

Los 27 artefactos SDK se restauraron con bytes, modos y SHA verificados. Los
mismos 26 controles pasaron desde esa copia en 16,271 s, sin recompilar. La
recuperación fuente usa base y bundle incremental; verifica blobs, modos,
ancestros, refs, fsck y 35 pruebas del gestor. El resultado final y los SHA se
consignan en el manifiesto local de cierre. Estas repeticiones califican respaldo;
no agregan casos funcionales ni pruebas Python al conteo anterior.

## Capacidad y conservación

Antes de compilar se recuperaron 519413760 bytes de `/tmp`: 27 copias SDK D05BZ y
cuatro bundles extraídos de clones íntegros, con 31 leases y flock Cargo.
Después se liberaron 285515776 bytes de workspace de una caché estática histórica
con dos nombres del mismo inode. Se archivó en 30312048 bytes y se restauró una
copia exacta, verificando SHA, bytes y modo antes de retirar ambos nombres y la
copia nueva bajo leases y locks Cargo. El archivo ocupa 30314496 bytes en `/tmp`;
el ahorro neto inicial allí fue 489099264 bytes. La caché es opcional para las
fuentes y el SDK actuales; el manifiesto permite reponer los dos nombres como
hardlinks bajo lock. Se conservan traces, fingerprints y evidencia.

Los 154 comprimidos previos y la nueva caché opcional quedaron verificados antes
de crear los respaldos actuales. No se retiró ninguna base, delta, historia,
objeto Git o evidencia única. Los clones conservan objetos, refs, configuración
y fsck; deben rehidratar el miembro exacto de la base antes de reutilizar su URL
local de fetch. Sólo FileNotFoundError de las dos rutas retiradas autoriza su
verificación archivada; una denegación no activa otra vía.

Reservas: 256 MiB de workspace y 512 MiB de `/tmp`. Presupuesto previo: 80/720 MiB;
el reparto de `/tmp` es max(512 pruebas, 96 retenidos + 320 SDK + 224 fuentes) +
80 de contingencia. No se bajaron reservas ni se inspeccionaron procesos ajenos.

Diez commits locales previos se conservan; esta tanda agrega un cierre local.
No hubo solicitud GitHub: GET de PR17 HTTP401 del 21/10 a las 03:07 no se reintentó;
PATCH y push de esta tanda no se ejecutaron. Último push confirmado: 514c653b a
las 03:05:29; última observación de PR17: draft contra develop. Estado remoto y
cuotas actuales desconocidos. Cuerpo de PR congelado conservado.

No ejecutado o aceptado: métricas/colector host, ISO completa, ARM64 real para
CPYOBJ/RestrictSUIDSGID, full BPF/ZFS/cgroups, multiUID real, Oracle/PostgreSQL,
hardware, reboot/power-loss físico, recuperación coordinada y F05–F13 completos.
Persisten las excepciones de toolchain anteriores sin actualización remota.
Sin Andrex, producción, accesos/credenciales/permisos nuevos, gastos, merge, tags,
release, deploy o CI manual.
