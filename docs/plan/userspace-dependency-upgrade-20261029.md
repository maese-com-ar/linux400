# Dependencias userspace coherentes — 29/10/2026

Checkpoint histórico. La [tanda posterior Aya/loader/BPF](aya-loader-bpf-validation-20261029.md)
resuelve el desfase directo Aya y repite la base; LLVM y kernel siguen pendientes.

La prioridad 1 se implementa sobre `ad84cb7cd282449cc6e618c4ce33d25a58a6c45c`
en el commit `a2be4c2a43d50392576f81c26237d9cefeef364b`. No cambia código de
producto: se actualizan tres manifests y cuatro lockfiles. La validación mide
ese commit; el recibo posterior sólo añade documentación.

## Diferencias y fuentes primarias

| Paquete | Antes → después | Revisión de compatibilidad |
| --- | --- | --- |
| cc | 1.9.0 → 1.10.0 | [Changelog oficial](https://github.com/rust-lang/cc-rs/blob/8d06fcb73f6938c35c9bc59edbdcb9fb56f04d71/CHANGELOG.md): soporte inicial libtool, diagnóstico del modo paralelo y target wasm. API usada `cc::Build` conservada; compilación C predeterminada y productor RPG validados. MSRV 1.65.0. |
| rustix | 1.1.5 → 1.1.6 | [Historial oficial entre los commits publicados](https://github.com/bytecodealliance/rustix/compare/287214b889865d8e1406a0ee71cc409b6f6191c8...4a563ad698b2c20ff848515821023d2265a788d0): las lecturas de xattrs con buffer vacío ya no consultan el tamaño; se agregan `*_query`. Incluye correcciones de flags y UID/GID de 32 bits. El CHANGES distribuido describe principalmente la migración 0.38→1, por eso se revisaron también historial y delta de fuente exactos. MSRV 1.65. |
| xattr | 1.6.1 → 1.7.0 | [Release oficial](https://github.com/Stebalien/xattr/releases/tag/v1.7.0): adapta el cambio de rustix. La fuente usa `fgetxattr_query`/`flistxattr_query` y variantes por path; exige rustix ≥1.1.6. Ambos se actualizan juntos. MSRV 1.65. |
| unicode-width | 0.2.2 → 0.2.3 | [Historial oficial](https://github.com/unicode-rs/unicode-width/compare/v0.2.2...f8c8b20d0ef0102dc4c136bcd5a1b39d2aef8a69): Unicode 17→18, corrección de marcas katakana de medio ancho, funciones para iteradores y reorganización de tablas. `UnicodeWidthChar`/`UnicodeWidthStr` conservados; las medidas pueden cambiar para caracteres afectados. MSRV 1.66. |

Se verificaron los cuatro archivos `.crate` contra SHA256 oficial de crates.io,
revisión VCS incluida en cada paquete, estado no yanked y licencias. Rust1.99.1
supera los cuatro MSRV. Los checksums se conservan en los locks y el
[recibo](userspace-dependency-upgrade-20261029.json).

`libl400` declara cc/rustix/xattr; `l400-loader`, xattr; `os400-tui`, unicode-width.
Los locks de raíz, CL, DSPF TUI y source_tools se regeneran mediante Cargo offline
con actualizaciones precisas. La raíz sólo cambia las cuatro versiones/hashes;
DSPF/source_tools cambian rustix/unicode-width. El lock CL estaba atrasado
respecto de los manifests locales: Cargo incorpora siete paquetes path y siete
paquetes registry de su cierre ya existentes en el lock raíz. No cambia otras
versiones registry preexistentes; los nuevos nombres/versiones/checksums se
contrastaron con raíz. No se editaron hashes manualmente.

## Validación del mismo commit

| Selección | Pruebas PASS distintas |
| --- | ---: |
| RPG completo, incluido informe nativo | 29 |
| Caller COBOL / SQL embebido | 14 / 21 |
| Frontend completo / vistas de jobs | 48 / 8 |
| Compilador CL | 94 |
| Biblioteca TUI completa | 354 |
| Catálogo / autoridad / entradas privadas de backup | 10 / 7 / 3 |
| Captura por descriptor y metadata en fixtures | 6 |
| Loader userspace: unitarias y lifecycle dev | 14 |
| DSPF TUI / herramientas de fuente | 18 / 126 |
| **Total Rust distinto** | **752** |

Se repiten las 568 regresiones anteriores con las dependencias nuevas y se
agregan 184 pruebas consumidoras distintas. CL también pasa sus 94 casos desde
el workspace independiente, validando su lock actualizado; esa repetición no se
suma al total. El focal RPG está incluido en29. Ninguna selección falló ni tuvo
ignorados. El test del layout BTF tiene una rama condicional según disponibilidad;
no se interpreta como aceptación kernel.

También PASS: cuatro tests Python del auditor, formato focalizado de todos los
Rust cambiados desde la recuperación, auditor estático COBOL con cuatro
comprobaciones C syntax-only, y Clippy estricto (`-D warnings`) de frontend,
core, TUI, CL, loader, DSPF TUI y source_tools. Los cinco locks observados
(incluido frontend intacto) y el checkout se mantuvieron idénticos durante las
corridas. No se habilitaron features LLVM/BPF opcionales.

TUI verifica layouts/ancho Unicode existentes; DSPF cubre imágenes 80×24 y
132×27. Las pruebas de xattrs/catálogo y captura ejercitan atributos vacíos,
metadata por descriptor, rechazo de aliases/cambios de identidad y preservación
de bytes. Loader usa catálogo temporal y su fallback dev: no adjunta BPF.
Los cambios de UID/GID específicos de arquitecturas de32 bits mencionados por
upstream no se califican en esta máquina x86_64.

## Alcance y pendientes

La auditoría oficial posterior consulta 29 crates y Rust: sólo **Aya** permanece
en `unresolved`; el proceso devuelve 1 y el gate global sigue **FAIL**.
Aya0.14.0→0.16.0 exige adaptación y validación loader/BPF separada. Los tests del
loader de esta tanda siguen usando Aya0.14.0 y fixtures/dev fallback; no aceptan
el perfil kernel. LLVM opcional conserva ABI22/llvm-sys221.1.1 frente a231.0.1,
con excepción explícita pendiente, sin instalar ni calificar LLVM23/BPF.
[Metadata oficial posterior](dependency-audit-userspace-20261029.json).

La regresión es userspace y de fixtures privados: no equivale al gate de release
completo ni a aceptación instalada. DELETE sigue deshabilitado; los bloqueos
primarios IBM/Db2 y backend durable17 del plan anterior permanecen abiertos.
No se reintentó editar la descripción del PR17; sigue draft hacia develop.

## Reproducción y rollback por commits

Usar Rust1.99.1 y caché de los lockfiles, `--locked --offline`, sin features
opcionales. El recibo enumera selecciones y resultados; el runner
`scripts/dev/validate_rpg_report_candidate.py` prepara los artefactos nativos
RPG y exige checkout limpio/directorio nuevo de evidencia. TUI requiere el
mecanismo temporal autorizado para sockets Unix del fixture en este entorno.

Rollback del bloque de dependencias: `git revert a2be4c2a43d50392576f81c26237d9cefeef364b`
en una revisión posterior sobre la WIP, validar de nuevo y publicar fast-forward.
Ese único commit revierte juntos los tres manifests y cuatro locks, incluido
el cierre CL; no separar rustix de xattr. Si se revierte también el recibo,
revertir primero el commit de documentación que lo incorpora y luego el bloque
de dependencias. No reset/force push ni cambios de develop/testing/main.
