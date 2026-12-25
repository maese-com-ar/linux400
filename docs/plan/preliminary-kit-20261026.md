Estado posterior: [D07EV, conjunto concreto fuera de tests](../architecture/D07EV-concrete-preliminary.md)
implementa STEP/configs/fuentes y embedding C/RPG con identidades capturadas,
y escribe la unión COBOL con Runtime real. Las recetas y carencias D07EU de
abajo conservan su fecha; no vuelven a declarar ausente ese código posterior.

# D07EU — preparación reproducible de la preliminar

Este kit fija el subconjunto **ya construido** C / RPG-FREE1 / COBOL IS INITIAL,
ABI3 `l400-service-borrowed-resources-v1`, perfil2 `borrowed-resources-v1`.
Es preparación de fuentes, artefactos como datos y bootstrap verificable; **no
es un set de despliegue admitido**. No crea Approval, credenciales, autoridades,
servicios, objetos instalados ni activación. F09 sigue excluido.

## Qué queda fijado y cómo reconstruirlo

[`sources.lock.json`](../../scripts/build/preliminary/sources.lock.json) fija el
commit base `920c03a3efc3ff8e2a95fe128dec5fe3ff876738`, su árbol Git completo y
SHA256 de35 entradas críticas: fuentes C/RPG/COBOL, configuraciones, SDK local,
shims/productores, manifiestos Cargo/lock, provisión y definición de comandos.
El commit de este kit fija además su generador, inspección y pruebas. Reproducir
ese commit preserva la capa de preparación sobre la base; no sustituir fuentes
por ramas móviles ni editar los inputs fijados. Los SHA identifican contenido,
no prueban revisión, procedencia suficiente, memoria segura ni autorización.

Herramientas **existentes calificadas en este Cloud**: Rust/Cargo1.99.0 host
`x86_64-unknown-linux-gnu`, cc/GCC14.2.0, GNU ld2.44 y GnuCOBOL3.2.0 del sysroot
privado. La identidad real de cada binario y del frontend se captura al preparar
recetas; un hash de herramienta tampoco la autoriza. No instalar ni descargar
compiladores. Este perfil GNU de desarrollo no acredita Alpine/musl o ARM64.
No se promete identidad de bytes entre toolchains/rutas/builds distintos.

Pasos de construcción independientes, dentro del presupuesto de un job y2GiB
temporales, con256MiB de reserva de workspace y512MiB en `/tmp`:

1. Revalidar el commit/lock y margen; elegir un target privado nuevo, sin reutilizar
   un directorio de otra tarea. Configurar CARGO_HOME/caches ya existentes,
   `CARGO_BUILD_JOBS=1`, `CARGO_INCREMENTAL=0`, `RUSTFLAGS=-C debuginfo=0` y TMPDIR
   privado. No activar servicios ni cambiar el host.
2. Construir sólo herramientas: `cargo build -p l400 --bin srv400c --bin l400-bootstrap
   --offline --locked`. Obtener el frontend mediante `cargo test -p l400 --lib
   --offline --locked --no-run --message-format=json`; seleccionar el único
   compiler-artifact `l400_rpg_frontend` con `.rlib` compatible panic=unwind y
   guardar ruta/hash/evento. No elegir un rlib por nombre de directorio ni usar
   el frontend panic=abort de release para este perfil.
3. Ejecutar `python3 scripts/build/preliminary_set.py --output-directory <nuevo>
   --srv400c <binario> --rustc <existente> --cobc <existente> --frontend <rlib>`.
   El comando sólo lee inputs y emite JSON; no ejecuta sus recetas ni crea el
   directorio. Rechaza input cambiado/faltante/symlink, árbol/ABI incompatible,
   herramienta ausente y destinos existentes. El árbol Git completo queda fijado;
   el chequeo de35 entradas no se presenta como auditoría de todos los sources.
4. Tras revisar los argv, crear únicamente ese directorio privado y ejecutar
   las15 operaciones finitas: check-config, compile, inspect, build-image e
   inspect-image por lenguaje. Usar los paths propios, COBC/COB_CONFIG_DIR/
   COB_CFLAGS/L400_COBOL_LIBDIR del sysroot existente. En RPG, pasar explícitamente
   rustc, frontend, directorio de dependencias y hash. No usar shell generado.
5. Guardar reportes, argv, retorno, inputs y hashes de paquetes/imágenes, herramientas
   y dependencias. Validar lenguaje/ABI3/perfil/exports/pins y recursos exactos
   contra cada config. `inspect-image` **no carga**. La CLI sólo permite catalog-image
   C como metadata; no inferir metadata/provisión residente RPG/COBOL de ese modo.
   Retener recetas/recibos mínimos y retirar outputs regenerables tras el cierre
   verificado, sin eliminar bases/cadenas o fuentes únicas.

Se ejecutaron esas15 operaciones reales: C/cc, RPG por frontend propio/rustc y
COBOL por GnuCOBOL3.2, paquetes e imágenes enlazados e inspeccionados. No se cargó
ninguna imagen ni se emitió Approval en esta tanda. Los reportes y hashes están
en los recibos D07EU; los binarios temporales no se duplican en el workspace.

## Revisión técnica disponible y faltante

La [revisión de fuentes y obligaciones](../architecture/D07EU-preliminary-source-review.md)
registra el contenido exacto y los límites. Las fuentes/shims propios ya tienen
calificación aislada D07ES/D07ET; aquí se revisaron fuentes, contratos, construcción
y reporte de imágenes. **No existe aún una revisión nativa de despliegue** para
un set concreto de embedding ni una aprobación de su cierre residente.
No se la reemplaza por un JSON `reviewed`, un digest o la salida de este planner.

Las configuraciones conservadas son fixtures: OBJID sintéticos y pins `a…`/`b…`.
Los tres `APP/STEP` no son un servicio común: export/símbolo y modos de parámetros
difieren. El set no puede publicarse literalmente junto en APP. El mapa de
preparación separa las variantes en PRELC, PRELRPG y PRELCBL; es un mapa de nombres,
**no creación de bibliotecas ni autorización**. Cada variante necesita sus propios
OBJID, artefacto STEP, pin completo, raíz y entrada. No sustituir o admitir una
variante por compartir ABI C o un nombre de servicio.

El callback STEP y el constructor del set calificado residen en tests
(`host/tests/embedding.rs` y `resources/tests.rs`). El binario genérico no posee
un preset de producción. Falta extraer/implementar un embedding concreto propio
revisable con esas referencias y semántica elegida del subconjunto, y revisar
sus builds exactos/cierre de dependencias. Eso es código/insumo faltante, no
simplemente una prueba instalada ni algo resuelto por el planner.

## Bootstrap e instalación: secuencia preparada, no ejecutada

`l400-bootstrap --plan-preliminary` exporta las10 definiciones reales necesarias
para este circuito y schema101, sin leer/modificar la raíz. No es otro catálogo
manual. `--verify-preliminary --root <absoluto>` inspecciona bibliotecas y xattrs
de comandos mediante descriptores de sólo lectura, padres fijados y sin seguir
symlinks. Rechaza faltantes, tipo/schema/autoridad declarada/status/parámetros
incompatibles; no los repara. Un informe correcto sigue indicando
`ready_to_activate=false`: no verifica ACL efectivas, usuario, kernel, fuentes
nativas o admisión. Las autoridades del runtime siguen siendo obligatorias.

Procedimiento de instalación para una etapa futura explícitamente autorizada:

1. Conservar datos/objetos existentes y comprobar ausencia de conflicto en los
   nombres elegidos. No resetear, reemplazar servicios ni convertir registro17.
2. Revisar el plan y el catálogo. El bootstrap mutante existente
   `l400-bootstrap --root <raíz>` **no se ejecutó aquí**; requiere la etapa de
   instalación autorizada y puede crear/escribir objetos/metadata. Sus escrituras
   antiguas no se dan por buenas por el exit0: después es obligatorio el preflight
   readonly, ya que la implementación histórica puede omitir errores de xattrs.
   Ante discrepancias detenerse; el verificador no instala ni repara.
3. Crear/publicar sólo artefactos exactos propios por los comandos existentes,
   con las autoridades de creación requeridas. Identificar OBJID reales de STEP
   y DSPF, regenerar configs/pins y reconstruir raíces; revisión por build antes
   de formar el set de confianza. No usar fixtures sintéticos como objetos instalados.
4. Incorporar el embedding concreto revisado al host mediante la API existente,
   coordinando libcob por hilo/generación y reteniendo dueño/leases/NODELETE hasta
   el cierre explícito. No añadir un flag trusted ni desactivar gates. El proveedor
   nace sin admitir. Esta etapa **no está implementada como preset concreto ni
   ejecutada** por este kit.
5. Publicación y admisión son puertas distintas. En el catálogo existente,
   `CRTSRVPGM SRVPGM(lib/servicio) FROMFILE(lib/metadata)` sólo publica metadata;
   después el administrador usa `L400BNDSRV SRVPGM(lib/servicio)
   CONTRACT(digest_completo) ACTION(*ADMIT)`. Revisar con DSPSRVPGM/*CHECK y crear
   entrada mediante ACTION(*PGM) con PGM/EXPORT/DISPLAY exactos. Son formas del
   contrato actual, **no comandos generados/ejecutados aquí**. Hash/firma/publicación
   no emiten Approval ni conceden USE. No adopted authority.
6. Con los insumos Db2/plataforma y la etapa de runtime aceptados, comprobar la
   aplicación con dataset sintético: selección → misma sesión SQL/PF-LF → pantalla
   CF/CA/cancelación → respuesta, autoridades y persistencia/reinicio. Worker/CALL,
   espera humana, F09 e integración instalada siguen fuera del ensayo actual;
   no crear un dispatcher alternativo para evitar la exclusión.

## Matriz de entrega

| Frente | Listo en código | Probado aquí/aislado | Pendiente real |
| --- | --- | --- | --- |
| Productores/ABI3/CLI | C/RPG-FREE1/COBOL, firmas/pins/recursos y rechazo de incompatibles existentes |15 operaciones reales de construcción/enlace/inspección, sin carga | Builds de despliegue, revisión nativa y dependencias residentes exactas |
| Bootstrap | Plan desde definiciones reales; preflight readonly fail-closed |4 unidades Rust y2 casos CLI con catálogos privados; modo mutante no ejecutado | Provisión instalada y autoridades efectivas; exit0 del bootstrap antiguo no basta |
| Recetas/fuentes | Árbol/commit fijado,35 hashes críticos, argv finitos e identidad de herramientas |4 pruebas Python de rechazo, recetas reales verificadas | STEP/embedding concretos fuera de tests y nombres/OBJID definitivos; pins fixtures bloquean instalación |
| Recorrido de aplicación | Host/admisión/residencia, SQL/PF-LF/contexto y DSPF1 conectados D07ES/D07ET | Evidencia previa en proceso, no repetida sin cambios | Set revisado y aceptación instalada; ningún preset trusted automático |
| Db2/plataforma | Puertos D1 y backend PostgreSQL actual | No Db2 ni cambio de motor | SDK/libdb2/hash/LI-LA-notices/API y driver; GNU no acredita Alpine/ARM64 |
| Sistema | Instalador/rootfs/ISO/circuitos parciales existentes | No aceptación nueva | Runtime instalado, datos/locks/DB reales, multiusuario/full/ARM64, persistencia/reinicio y F09 según sus límites |

**Mínimo paso siguiente de desarrollo:** convertir una variante concreta del
STEP/constructor de test en embedding de producción revisable, con referencias
separadas y builds/runtime closure exactos, usando las APIs ya existentes. No
requiere activar el runtime para escribir/revisar ese código; sí requiere revisión
nativa específica antes de emitir las aprobaciones opacas. Instalar/activar antes
de hacerlo no cierra la carencia. Los insumos Db2/plataforma son otro frente;
este kit no los descarga, acepta ni sustituye.
