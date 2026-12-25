# D07EU — revisión de fuentes propias para preparar builds

Revisión estática de Codex en el mismo Cloud,26/10/2026. Fuentes fijadas por
[`sources.lock.json`](../../scripts/build/preliminary/sources.lock.json), base
`920c03a3efc3ff8e2a95fe128dec5fe3ff876738`. Revisión de fuente/contratos y de
construcción como datos; **no certificación formal, aprobación nativa de despliegue,
firma, admisión administrativa ni prueba de motor/host instalado**.

| Entrada revisada | Hallazgo concreto | Obligación y evidencia que falta antes de Approval de despliegue |
| --- | --- | --- |
| `compiler/service/resources/fixture.c` | Estado uint32 privado, init valida tamaño/nulidad, límite antes de incrementar; export verifica contrato y ABI3 y consume trabajo; delega sólo al import STEP fijado. No I/O, globals mutables, constructors, conexiones o retención de buffers en esta fuente. | El host debe aportar memoria válida/alineada de4bytes y buffers/aliasing según ABI; ABI matching no vuelve seguro un puntero arbitrario. Revisar el ELF exacto, shim y build/compiler ancestry, no sólo su digest. |
| `resources/image-shim.inc` y headers locales | Shim propio freestanding de comparación; declara state_ref y layout explícitos. Generación compara firmas y tipos y exige símbolos/forma ELF en productores. | Revisar la salida generada y límites completos de llamada, punteros/lifetimes y copy-out; símbolos/layout válidos no prueban el comportamiento del código. |
| `binder/rpg/resources/program.rpgle` | Subconjunto RPG-FREE1: Calls privado, RUN/COUNT, Mode VALUE, Amount y Flag por referencia, Note CONST; import STEP explícito. No archivo/socket/conexión ni acceso global al host. | No RPG general. Revisar emisión del frontend, aritmética/límites y bridge ABI3 reales. Compatibilidad del frontend panic=unwind y runtime GNU exactos, sin inferir musl/ARM. |
| `compiler/service/resources/rpg*`, `borrowed/native_bridge.inc`, puente administrado y loader RPG | Plan/imágenes fijan contratos completos y runtime needed; puentes propios rechazan firmas/layout y tienen boundaries de unwind y estado privado. | Revisión completa de closure residente, lifetimes/aliasing/concurrencia, callbacks y símbolos del build concreto; no ejecutar dependencias halladas por nombre sin esa revisión. |
| `image/resources/cobol/program.cob` | IS INITIAL, estado externo tipado por copybooks; usa getters/setters validados, trabajo finito y códigos explícitos; contador y salida no dependen de WORKING-STORAGE persistente compartido. Manejo especial Mode4 es fixture negativo, no promesa de ocultar incertidumbre: core mantiene latch sticky. | No publicar el fixture negativo como aplicación de producción sin elección/revisión explícita del subconjunto. Copybooks, módulos RESRUN/RESCOUNT, librería libcob y shims exactos requieren revisión conjunta. |
| Productor/loader COBOL y `Runtime/Lease` | Estado por job/versión; un dueño/hilo/generación libcob, dispose antes de tidy; código managed NODELETE. La aprobación RPG o C no sirve para COBOL. | Coordinar todos los usuarios libcob del host; init/tidy y cierres concretos, no tidy ni unload automático en Drop. La closure residente aún no se revisó como set de despliegue. |
| `host/tests/embedding.rs` y `resources/tests.rs` | Construyen los candidatos/STEP reales usados en calificación; callbacks Rust enlazados, manifiestos fijados, admisión y A3/E2 del producto. Las variantes tienen contratos STEP diferentes. | Son CFG(test), usan OBJID y fuentes de fixture. Falta embedding concreto fuera de tests con namespaces/referencias reales. No convertir estos helpers ni sus comentarios SAFETY en un archivo externo de trust. |
| Configuraciones `resource_cli/*.json` | ABI3/perfil2 y formas declaradas; pins a/b y OBJID deliberadamente sintéticos; no resuelven SQL/DSPF. | No aptas para admisión. Fijar metadata real, reconstruir/revisar y admitir por separado. Las15 construcciones sólo prueban el productor/inspector. |

Las inspecciones de esta tanda validan paquetes e imágenes contra configuraciones
exactas, reportes de símbolos/needed/forma e identidad de inputs/herramientas.
No cargan imágenes ni crean objetos, Runtime o Approval. Las pruebas anteriores
D07ES/D07ET ejecutaron fuentes propias en proceso con SQL sintético; esa evidencia
no sustituye una revisión de una aplicación de despliegue diferente.

No se encontró un origen seguro para un Approval automático desde el kit, ni
se añadió uno. La aprobación opaca debe seguir emitida sólo desde código de host
que cumpla las obligaciones unsafe completas para el artefacto/build/runtime
concretos. La admisión explícita posterior usa autoridades existentes; no es
una prueba de seguridad C ABI ni amplía los permisos del ejecutante.

F09 y sus cinco archivos, historial/recuperación, Worker/CALL/runtime instalados,
Db2/SDK, servicios, credenciales y seguridad del host no se ejecutan ni modifican.
