# D07P — Publicación segura de salida CL

Partida d42a8ec6e266ed2493a113ac0651eb90d0b72bc4. FAIL real previo: CL válido usable; enlace real posterior con biblioteca runtime sintética incompleta retorna1 y elimina ejecutable/cambia objeto vecino. No biblioteca instalada alterada; fuentes/ELF/logs/hashes guardados. Pendiente original F07 compilación fallida debe preservar programa.

CLI clc directo/artifact-only exige salida nueva, coherente con COBOL y D07O C. Preservar prioridad de diagnóstico situado: leer/parsear/validar fuente una sola vez antes de rechazo por destino existente; CPF0006 de lenguaje debe conservar línea/columna y no crear C/objeto. Separar preparación AST de emisión mediante helper interno, conservar Compiler::compile y comportamiento de sus pruebas. No cambio de lenguaje, tipos/outputs/monitores, ABI o metadata75.

Validado el AST, rechazar cualquier destino existente por symlink_metadata sin seguir alias; luego todos los intermedios y ELF se construyen dentro de0700 temporal en filesystem de destino. No tocar sidecars previos del llamador ni publicar .o/.tmp.c vecinos. Código generado conserva source_path/banner original. Compiler facade mantiene API de objeto para callers actuales; CLI usa AST preparado y objeto privado. LLVM sigue opcional/no ejecutado, sin prometer validación nueva.

Catalog/manifest/marker legacy manifest:v1 (constructor, no firma de confianza) se completan antes de publicar salvo artifact-only exact1. Verificar salida regular con un único enlace y sin bits SUID/SGID y sanity ELF magic, fsync, hard_link atómico sin reemplazo, sync parent. Concurrencia de target existente gana sin overwrite; error postsync conserva destino y declara incertidumbre, no rollback inventado. Padre/productor conserva trust boundary standalone como COBOL/C; no aceptación adversaria host/sameUID/root0/ARM64/LSM/powerloss. Servicio CRTCLPGM REPLACE(*YES) sigue con output temporal nuevo y publicación controlada.

Único nuevo edge clc→tempfile3.27 ya cacheado/fijado, sin paquetes/versiones/sources/checksums nuevos; Cargo.lock antes e45b7d6de941ce0c25bd8c277a9e5e1e9d43138eab031d787290b4fa14aed0a2. --locked --offline obligatorio, auditoría remota NOT_EXECUTED. No instalaciones/descargas.

Pruebas: CLI nativo directo/artifact-only/nueva ruta, preservación existentes/aliases y sidecars propios, fallos sintácticos situados con target previo, linker real con librería sintética incompleta y target fresco sin parcial, carrera con CC real y productor final sintético calificado, paths con espacios, runtime creación/failed y successful REPLACE. Regresión logical-scalars para prioridad de diagnóstico y typed receipts ya existentes. Fullcore/fmt/build/Clippy/Python/terminal/RC/helper cache y nuevo checkpoint restaurado. No repetir35s/restores anteriores.

Sin red/GitHub/cuotas/upload/contenedores nuevos/instalación/host/seguridad/credenciales/main/tag/release. Disponibilidad local PG/ISO revalidada23:09 en LOCAL-PG-ISO-AVAILABILITY-2308-20261019.json, no tools/procesos PG/ISO/KVM; GnuCOBOL sólo cacheglibc. F05–F13 íntegros abiertos; PostgreSQL actual/Db2 futuro; no ARM64/full/foreignUID/Oracle aceptados.


PASS1113 Rust (694lib/76clc/9creator dentro total, sin unidades espejo nuevas),
90Python/fmt/build/Clippy/terminal80x24/RC;22 native publicación CL,59 native
lógicos/diagnósticos/recibos tipados,5 helper C/GnuCOBOL/glibc cacheado. Native
prueba éxito directo/artifact-only/metadata/checksum/marker legado, prioridad
CPF0006 situada antes de Output exists, aliases/directorio/sidecars del usuario
intactos, fallo real con runtime incompleto privado, paths con espacios/banner,
carrera que ejecuta CC real y productores finales sintéticos calificados.
Runtime propio conserva ELF/xattrs/ejecución ante failed REPLACE y permite el
successful REPLACE. Tests de este incremento no fallaron; baseline FAIL separado.

Inventario de Cargo.lock exactamente anterior más edge clc→tempfile3.27.0,
sin versiones/sources/checksums/paquetes nuevos. SHA actual d976c613a3c52013916869b1716302a2c02edacced71c2437544f925b25500c7;
--locked --offline PASS; auditoría oficial remota NOT_EXECUTED por fase sin red.
Helper interno installed refiere sólo cache/buildtree glibc, no Alpine/rootfs/ISO.

Legacy manifest:v1 se conserva como marker de constructor, nunca firma confiable.
Magic ELF es sanity, no validación ABI/LSM o root0/ARM64. LLVM y powerloss/fsync
fault reales no ejecutados. Protocolo/metadata75/formatos9/1/3/tipos/monitores/
permisos de servicio sin cambios. Checkpoint/restore nuevo registrado fuera de
fuentes, anteriores intactos; ninguna promoción/release ni aceptación F07 integral.
