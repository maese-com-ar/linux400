# D07O — Publicación segura de salida C/400

Partida f6b0b690153af13b38796680cedc3298694f5433. FAIL real previo: programa C usable retorna7; compilación posterior con símbolo irresuelto retorna1 y elimina destino. Fuentes/ELF/logs/hashes en BASELINE.json. Continuación original F07: fallo de compilación debe conservar programa anterior.

Alinear c400c directo y artifact-only con no-clobber de cob400c: destino nuevo solamente; archivo/directorio/symlink incluso dangling o hardlink existente se rechaza antes de invocar compilador. Reemplazo controlado sigue en servicio CRTPGM REPLACE(*YES), cuyo output temporal es nuevo; no nuevo flag CLI de reemplazo. Documentar cambio de compatibilidad para uso directo que antes sobreescribía.

Compilar en directorio privado0700 en filesystem del destino. Input e includes canónicos; salida temporal regular de un link y sin bits SUID/SGID antes de catalogar. Metadata/manifest de modo directo se completan antes de publicar; artifact-only exact1 no los asigna. fsync archivo, hard_link atómico sin reemplazo, fsync parent; error previo deja target ausente/previo intacto. Competidor que crea target durante build gana sin ser sobreescrito. Error de sync tras publicación conserva target y comunica estado incierto, sin falso rollback. Borde de confianza de productor/parent de CLI conserva el de COBOL; no aceptación de filesystem host adversario/UIDroot/LSM/ARM64/power-loss.

Nueva dependencia directa tempfile3.27.0 ya fijada/cacheada/compilada en workspace. Agregar sólo edge c400c en Cargo.lock, conservar todos los paquetes/versiones/sources/checksums y fijar --locked --offline. No instalaciones ni descarga/auditoría de versiones remotas. Protocolo, metadata75, formatos9/1/3, ABI y permisos de servicio sin cambio.

Verificar con C nativo real: éxito directo y artifact-only con y sin espacios, fallo sintaxis/link nuevo no deja parcial, destino existente/aliases preservados antes de producer, carrera de publicación (wrapper de prueba ejecuta compilador real), producer sintético alias rechazado si se prueba como tal. Runtime propio: compile/failed REPLACE conserva ELF/metadata/programa usable y successful REPLACE funciona, sin duplicar PR. Fullcore/fmt/build/Clippy/Python/terminal/RC, nuevo checkpoint restaurado. Fixture privado únicamente; sin repetir batch35s/restores anteriores.

Sin red/GitHub/cuotas/upload/contenedores nuevos/instalación/host/seguridad/credenciales/main/tag/release; PG/ISO/full/ARM64/foreignUID/Oracle no aceptados. Todo F05–F13 original abierto, PostgreSQL actual/Db2 futuro.


PASS local1113 Rust (conteo sin unidades nuevas),90Python/fmt/build/Clippy/
terminal80x24/RC,18 checks nativos y5 del helper C/GnuCOBOL/glibc cacheado.
Pruebas nativas reales cubren directo/artifact-only, manifest/checksum/size/source,
fallos de sintaxis/link sin parcial, programas existentes/aliases/directorio,
paths con espacios/leadingdash y carrera determinista cuyo wrapper ejecuta CC
real. Productores de ELF incorrecto/symlink/hardlink/missing son sintéticos y se
reportan como tales. Runtime propio prueba creación, failed REPLACE con ELF/
xattrs/ejecución anteriores intactos y successful REPLACE que ejecuta nuevo C.

Baseline FAIL f6b0b69 conserva fuente válida/inválida, ELF usable7, logs/hashes,
linker error y destino eliminado. Corregido por rechazo previo de existente y
staging nuevo. Primer native nuevo:1PASS, compilación standalone exit0, luego
fixture asumió manifiesto JSON; formato existente es líneas key=value. Se corrigió
lector y se fortaleció checksum/size/source sin tocar producto ni relajar tests;
log/report inicial conservados. Rerun18/RC no se suman a Rust1113.

Cargo.lock sólo añade edge c400c→tempfile3.27.0; inventario completo de paquetes,
versiones/sources/checksums idéntico. Nuevo SHA e45b7d6de941ce0c25bd8c277a9e5e1e9d43138eab031d787290b4fa14aed0a2;
--locked --offline PASS. Auditoría de releases oficiales NOT_EXECUTED por fase
sin red, no afirmar upgrade de dependencias ni cuota disponible.

Helper usa cache/buildtree glibc; su texto interno installed no certifica Alpine/
rootfs/ISO/GnuCOBOL instalado. ELF magic es sanity check, no calificación ABI/
firma/LSM; fsync fault real/powerloss y protección root0/ARM64 siguen sin ejecutar.
El error postpub preserva destino y lo declara; no rollback prometido. Checkpoint
nuevo se restaura/registra separadamente con toda la historia/fuentes preservadas.
