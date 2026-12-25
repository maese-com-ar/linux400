# D05CC — Historiales propios visibles en CLI, 21/10/2026

D05CB permitía descubrir sesiones por clase en respuestas estructuradas. El CLI
configurado imprimía sólo código y mensaje: ocultaba tanto los IDs del inventario
como las filas de eventos. Un cliente nativo reprodujo la consulta CPF0000 sin
ID visible antes del arreglo. El circuito operativo F05/F08 quedaba incompleto.

Ahora `l400cmd L400DSPSESSIONLOG SESSION(*ALL) CLASS(*ERROR)` muestra las columnas
y filas existentes. El usuario toma un SESSION de esa salida y consulta
`l400cmd L400DSPSESSIONLOG SESSION(id) CLASS(*ERROR)`, que muestra el comando y
CPF observados. También se presentan *INFO, *INTENT, *PENDING, páginas vacías y
NULL de resultado pendiente mediante el mismo ResultTable del servicio.

El CLI formatea el resultado cacheado de una sola solicitud; no vuelve a ejecutar
el comando. Sólo la respuesta exitosa de L400DSPSESSIONLOG agrega tablas.
Denegaciones, fallos de transporte y otros comandos conservan código, mensaje,
exit status y presentación anteriores. Una respuesta de error con filas no las
publica. No hay colector, acceso a archivos locales para buscar IDs ni fallback.
La autenticación y la selección de datos siguen en el servicio, con NSS/UID/perfil,
*USE, integridad física, límites y clasificación existentes.

Sólo cambia `libl400/src/bin/l400cmd.rs` entre las 308 entradas Rust/Cargo. Las
otras 307, Cargo.lock, biblioteca, servicio, CABI, transporte 1, CMD86, historia 1/2,
scheduler 16 y policy 2.6 permanecen iguales. Los otros 26 artefactos SDK se
verifican byte/modo/SHA contra D05CB después de cada gate. No es un renderizado
global nuevo ni una pantalla TUI; la consola existente ya presenta ResultTable.

## Verificación

PASS: core completo 1281 Rust (dos nuevas), 125 Python, formato, build offline,
Clippy estricto y terminal. Las pruebas nuevas cubren IDs/CPF visibles, error con
filas previas y salida de otro comando preservada. El core queda congelado con
308 entradas; sólo difiere el archivo del CLI respecto de D05CB.

PASS: 23 controles nativos, nueve invocaciones CLI con el UID real existente y
runtime privado. El ID seleccionado se extrae de stdout, sin obtenerlo por rutas
Unix. Se verifica CPF del evento, perfil pese a USER ambiental, info, pendiente
NULL, página vacía, contrato inválido, transporte perdido sin fallback, host NULL,
CMD86 y reinicio del daemon conservando el historial. Es reinicio de daemon en
fixture, no reboot físico, otro UID o aceptación instalada.

PASS: 147 controles de cinco regresiones: clasificación e inventario anteriores,
WRKSYSSTS, metadatos y política. Los módulos COBOL, carga y contención activa de
D05CB no se repiten porque sus entradas y binarios permanecen iguales. RC
compuesto PASS en 10,571 s reutiliza el core congelado y ejecuta los checks
restantes de docs, matriz, DDS, smokes, backup y upgrade. El CLI recuperado con
el base26 repite los mismos 23 controles PASS en 0,315 s, sin rebuild. Fuente
independiente verificada en el manifiesto de cierre. Repeticiones desde respaldo califican
recuperación; no se suman como nuevos casos funcionales o pruebas Python.

## Presupuesto y recuperación por componente

El presupuesto anterior 80/720 MiB no se daba por financiado. Se fijó antes de
editar un alcance y caps verificables: test peak 192 MiB, retención 18, nuevo CLI
32 y fuente 208, más 80 de contingencia: max(192,18+32+208)+80=338 MiB de /tmp.
Se mantienen 80 MiB de workspace y reservas 256/512. El ahorro planificado de
382 MiB viene de recuperar sólo el componente cambiado, reutilizar SDK26 exactos
y seleccionar regresiones de las rutas afectadas. El core completo sí se repitió.
Cualquier cambio en otro artefacto o exceso de cap detiene el circuito.

Se recuperaron exactamente 90648576 bytes de /tmp de 49 duplicados: 19 bundles
extraídos y 30 copias extraídas de evidencia. Cada archivo se comparó con su
miembro comprimido conservado; los 30 también tienen original R con bytes/SHA
iguales, que no se modificó. Los clones conservan código, objetos Git, refs,
configuración y fsck. Antes de reutilizar sus URLs locales de fetch se rehidrata
el miembro exacto. Las 49 leases exclusivas y flock Cargo precedieron a cada
unlink; todas las operaciones registraron éxito. No hubo copias o archivos nuevos
para la limpieza. Los 159 comprimidos, bases, cadenas, historia y evidencia única
se conservaron. La caché Rust no se retiró: recuperabilidad no acreditaba por sí
sola ausencia de uso por el grafo actual.

El nuevo respaldo nativo contiene sólo l400cmd, restaurado de manera independiente.
Los otros 26 se reutilizan desde el SDK D05CB ya calificado, con SHA verificados;
la vista de prueba combina ese base con el CLI recuperado mediante enlaces en
un directorio privado. No es una segunda recuperación física de todo el SDK.
La reconstrucción completa requiere fullBH + delta27 D05CB + overlay CLI1.
La fuente se recupera desde fullbase y bundle incremental con blobs/modos/SHA,
ancestros/refs/fsck y las 35 pruebas del gestor. Manifiestos del cierre incluyen
SHA, bases y los límites realmente usados.

Sin /proc o alternativas, accesos/permisos/credenciales nuevos, Andrex, producción,
gastos, merge, tags, release, deploy o CI manual. GitHub GET PR17 HTTP401 previo
no reintentado; PATCH/push no ejecutados, doce commits previos locales conservados.
Último push confirmado 514c653b, PR17 observado draft/develop; cuotas y estado
remoto actuales desconocidos. No aceptación de retención integral, multiusuario,
recursos/cgroups, ISO/ARM64/full, Oracle/PG, hardware, power-loss o recuperación
coordinada. Métricas host siguen NULL y las excepciones de toolchain permanecen.
