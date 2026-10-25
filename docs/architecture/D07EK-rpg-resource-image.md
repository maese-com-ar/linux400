# D07EK — RPG-FREE1 fuente → objeto → imagen → invocación ABI3

Corte histórico: [D07EL](D07EL-cobol-resource-image.md) añade posteriormente el
recorrido COBOL ABI3 cargado y ejecutado; sus pendientes de CLI/host instalado
siguen separados. Los límites de COBOL descritos abajo corresponden a D07EK.

## Recorrido y contrato conservado

D07EJ ejecutó procedimientos RPG enlazados estáticamente y construyó un objeto
separado que no ejecutó. Este incremento cierra ese hueco: el productor existente
compila la fuente propia a ET_REL, y un productor de imagen nuevo enlaza **ese
objeto** con el bridge C ABI3. El loader verifica y mapea la imagen resultante;
RUN/COUNT se invocan a través de sus símbolos C. La feature de esta prueba no
activa el Service RPG estático de D07EJ.

Se conserva el subconjunto procedure-only RPG-FREE1 ya implementado: globals por
instancia, procedimientos y DCL-PR fijados, character, packed, indicator, int16 y
VALUE/CONST/REFERENCE. REFERENCE sigue siendo snapshot copy-in/out; no referencia
raw, COPY_OUT puro, SQL/DCL-F directo, ABI IBM/ILE o RPG general. Los cuerpos de
procedimiento son Rust nativo emitido por el frontend del proyecto y compilado
por Rustc existente; no se evalúa un AST como sustituto del objeto cargado.

## Construcción, formatos y validación

`compiler::service::resources::rpg::image` añade Manifest/Receipt/Bundle con
configuración descriptor3/profile2, tablas de paso, paquete y módulo exactos,
rlib frontend y versión completa Rustc fijados por SHA256. El rlib se obtiene del
compiler-artifact de Cargo del perfil/feature efectivamente usados. El bridge y
el objeto deben usar ese mismo frontend/toolchain: sus constructores Rust son
internos a la imagen, nunca reinterpretados como entradas C. El bridge existente
se parametriza con ABI2 o ABI3 explícita y validadores separados.

El formato `L400RPGRIMAGE1` es distinto de C freestanding y de imágenes/paquetes
ABI2. Dos pases de construcción finitos fijan metadata y clausura runtime y
exigen que ésta no cambie. El ELF administrado existente comprueba arquitectura,
símbolos, metadata y dependencias; no se relaja el validador C freestanding.
Paquete/configuración, pins, recibo, hashes y runtime incompatible se rechazan
antes de mapear. Los hashes acreditan asociación/integridad, **no procedencia ni
seguridad de un binario**: Approval sigue siendo unsafe, sólo para fuentes,
emisión, objetos y bridge propios revisados, con staging privado controlado.

## Carga y lifecycle

`image::resources::rpg::Image` reutiliza Mapping/Resident/State y registro ABI3,
con entradas init/dispose y `l400_rpg_resources_export_N`. Sólo spans C canónicos,
callbacks y un puntero opaco de estado cruzan la frontera; Box, Vec, String,
traits y sus asignadores/destructores quedan dentro de la imagen.

Se usa el perfil administrado Rust/RPG existente: dependencias ya residentes
verificadas, RTLD_NOW/LOCAL/NODELETE y cierre **lógico**. No carga de un runtime
faltante, no sandbox y no promesa de descarga del código Rust antes de terminar
normalmente el proceso. Drain bloquea entradas nuevas; dispose retira el estado
privado de cada job/versión. Los guards del buffer se revisan antes y después de
la entrada; fallo interno inhabilita la instancia, error sticky del host impide
copy-out. No interrupción nativa, rollback compensatorio ni replay.

El carrier común conserva separados el estado nativo RPG y el proveedor Rust
que consume recursos. La llamada comparte Budget, pins de importación, A3 por
entrada y aceptación, E2, la misma Session del caller y DisplayLoan; no crea
conexión o credenciales, presupuesto por nodo ni transacción implícita al retornar.

## Prueba observable y reproducible

La prueba compila exclusivamente `rpg/resources/program.rpgle`, más una revisión
explícita con Calls inicializado en20. En un mismo proceso, las imágenes devuelven
COUNT0→1 y COUNT20→21, y otro job empieza en20. Esto demuestra ejecución del objeto
producido y aislamiento de versiones, además del rechazo de la referencia vieja.

La imagen llama por import fijado a un proveedor Rust real que usa
Session<Synthetic> y Exchange/DisplayLoan reales con eventos finitos. Se prueban
CF17, CA12 y cancelación, packed18 mayor que2^53, indicador/CONST/REFERENCE,
transacción explícita del caller, tipos/scopes/budget, revocación tardía y estado
SQL incierto sin salida parcial ni repetición. Se comprueban drain/dispose/cierre
lógico, bundles canónicos y rechazo pre-mapping. SQL sintético no acredita Db2 ni
ningún motor real.

```sh
cargo test --offline --locked -p l400 --lib \
  --features native-service-resource-rpg-image-tests \
  service::activation::binder::image::resources::rpg::tests \
  --no-run --message-format=json
# Seleccionar exactamente el .rlib de l400_rpg_frontend del compiler-artifact.
L400_RESOURCE_RPG_FRONTEND=/ruta/exacta/libl400_rpg_frontend-HASH.rlib \
  cargo test --offline --locked -p l400 --lib \
  --features native-service-resource-rpg-image-tests \
  service::activation::binder::image::resources::rpg::tests -- --test-threads=1
```

El fixture ABI2 anterior exigía libm residente sin derivarlo del ELF producido.
La regresión inicial falló2/7PASS y5/7FAIL por esa precondición, antes de invocar.
Ahora captura exactamente los SONAME declarados por su propia imagen; no carga
libm ni cambia la admisión del loader. La imagen root se verifica contra la misma
aprobación. La feature permite esa regresión sin habilitar los ensayos COBOL.

## Frontera y desarrollo todavía ausente

Sólo fixtures propios revisados y roots temporales privados con objetos/xattrs
sintéticos. Session local tiene database/interactive_log/batch/messages/toolchain/
writer_channel=None. No red, sockets, servidor, data::JobSession, Worker/CALL
instalados, canal humano, señales, caídas inducidas, historial, recuperación F09,
replay, archivos personales o cambios de cuentas/permisos/políticas del host.
Los cinco archivos F09 y trabajos ajenos permanecen intactos.

Código todavía ausente, distinto de pruebas excluidas:

- CLI perfil3 RPG: el productor/empaquetador/loader nuevo se usa por API Rust;
  `srv400c resources` sigue siendo C-only. Falta su selección y comandos RPG.
- COBOL ABI3: host/frames/copybooks/shims, asociación de módulos y lifecycle libcob
  con recursos. GnuCOBOL disponible queda como siguiente bloque; no programa COBOL
  compilado/ejecutado ni soporte inferido desde C/RPG en esta tanda.
- Host instalado perfil3: conexión del JobSession autenticado con puerto SQL/Scope,
  provisión Registry/manifiestos/configuración de productor y registro/carga de
  objetos en ese circuito. El loader en proceso no lo implementa automáticamente.
- Transporte terminal↔job, préstamo/ownership DSPF y cancelación dentro del servicio
  instalado. El Exchange finito no implementa espera humana ni suspensión del job.

NOT_RUN: integración instalada/Worker/CALL/terminal, F09 y equivalentes, motor real/
Db2, ISO/full/ARM64/musl/XML y TUI completo. Db2 sigue separado con adquisición,
hash y términos pendientes, sin SDK/instalación/consultas nuevas. Formato global
no aprobado; no reformateo ajeno. SLS/TIMI excluidos, TN5250/Code for IBM i futuros.

Calificación final:42 pruebas distintas (5 nuevas RPG image,7 ABI2 image,7 C ABI3
image,12 recursos,6 RPG ABI2 y5 paquetes), Clippy estricto con feature, formato de
los9 Rust modificados y compilación TUI PASS. No se suman repeticiones ni
compilaciones/generación como tests nuevos.
