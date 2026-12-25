# D08D — Historial autenticado de cambios de catálogo completados

Implementa la consulta pendiente DSPAUD del registro `.catalog-audit` que ya
producen las operaciones autenticadas de namespace. `SCOPE(*CATALOG)` es el único
ámbito disponible. No certifica auditoría de denegaciones, cambios de usuarios,
journal de datos, retención, inmutabilidad criptográfica ni F05/F08 integral.

## Contrato de consulta

Metadata72: `SCOPE(*CATALOG) USER(*CURRENT) CMD(*ALL) LIMIT(20)` y `BEFORE` opcional.
`USER(*CURRENT)` compara el UID real del peer con `actor_uid`; el perfil grabado
es informativo. `USER(*ALL)` requiere autoridad actual QSYS `*ALL`. Ambos
revalidan NSS/grupos completos y definición QSYS/DSPAUD `*CMD`, identidad,
atributos, schema y autoridad `*USE`, mediante el mismo lector de DSPCMD/WRKCMD.
No autoriza el acceso mediante nombres o variables ambientales forjados.

CMD acepta una etiqueta exacta, LIMIT1..64 y BEFORE segundos:id32hex es cursor
exclusivo, orden descendente por timestamp/ID canónico. Hex mayúscula funciona
para la consola. MORE/NEXT_BEFORE consideran sólo filas autorizadas/seleccionadas;
no cuentan registros de otra UID. Los dos resultsets contienen filas de metadatos
y alcance/página; el texto CLI es multilínea para lectura en80 columnas.

El lector acepta exclusivamente Operation v1 completadas, nombre/ID coincidentes,
sesión y perfil válidos, acciones conocidas y rutas relativas. Proyecta fecha,
ID, UID, perfil, sesión, comando, cantidad de acciones y objetivos lógicos LIB/OBJ.
Mapea stage/trash por identidad histórica hacia el nombre público, sin consultar
el objeto actual: su eliminación no borra la historia. No devuelve valores ni
before-images xattr, contenido, dev/inode, rutas de staging ni miembros físicos.
Nunca llama apply/resume/commit/recovery ni repara registros.

## Límites y confianza

4096 archivos,8MiB por escaneo y1MiB por registro. Directorio privado del daemon;
openat anclado, NOFOLLOW/NONBLOCK/CLOEXEC, archivo regular privado singlelink y
propietario actual. Inventario/metadatos estables, formato estricto e IDs canónicos
sin duplicados; corrupción, archivo parcial/público/enlazado/inesperado falla toda
la consulta.8192 bytes de objetivos por registro y128KiB por página para mantener
la respuesta duplicada texto/tablas por debajo del frame1MiB. No hace reparación
ni entrega filas parciales. Mantiene guardas existentes de kernel, pending y
read lock del catálogo. El snapshot es cooperativo; el UID del daemon sigue
siendo parte de la confianza. No inventa un ledger inviolable ni rotación.

La API void C existente despacha la consulta default a la sesión autenticada;
sin runtime da CPF9898. CLI/CL conservan parámetros y errores. El menú pasa
DSPAUD explícito; el refresco administrativo usa SessionContext ligado al runtime,
sin invocar una CLI ambiental si hay error de transporte. F4 conserva filtros y
cursor en CommandPrompt; F5 repite la consulta, ayuda y footer reflejan alcance.
Vistas administrativas legacy conservan su camino sin sesión runtime.

## Validación y límites de aceptación

Siete unidades nuevas de proyección/cursores/UID, staging/trash, consultas inválidas,
archivos corruptos/aliases, autorización fresca y límites de escaneo/proyección,
con FIFO no bloqueante y archivo de1MiB/1byte de exceso. Dos unidades de navegación/help.
`test_catalog_audit_view.py` ejecuta31 checks locales — ver conteo autoritativo
en VALIDATION.json; no sumar duplicados focused/RC. Crea cambios reales same UID,
recorre páginas, prueba CLI con ambiente forjado, C/CL, TUI132/80 ligado a sesión,
F4/F5 y canary de fallback no ejecutado, archivos inválidos, schema viejo,
restart sin replay y objetivo eliminado. Una fila foreign es metadato sintético,
no proceso de otra UID. Las fixtures anteriores sólo actualizan esperado71→72,
con original y enmienda conservados; no relajan checks de jobs/catálogo.

Core1072Rust (668lib/74clc/9creador),90Python, fmt/build/Clippy/terminal yRC PASS.
Regresiones catálogo/usuario29 ymetadata/jobs44 PASS; no sumar focused/RC/reruns.
Resultados exactos yhashes se registran en `evidence/catalog-audit-view-20261019`. PostgreSQL actual, ISO
completa, ARM64 protegido, cgroups, otra UID y operación instalada no ejecutados.
No nuevos contenedores/install/host/seguridad/credenciales/infra/red/GitHub/uploads,
main/tag/release. No cambios de ABI/protocolo/scheduler/mensajes/lock/deps.
La continuación original F05–F13 sigue abierta después del checkpoint.
