# D07EJ — RPG nativo con recursos del perfil3

Corte histórico: [D07EK](D07EK-rpg-resource-image.md) añade después la entrada C ABI3,
imagen administrada y loader ejecutado del objeto. Los límites de D07EJ abajo
describen ese checkpoint previo, no el desarrollo actual.

## Brecha elegida y herramientas

El frontend existente ya emite procedimientos RPG-FREE1 nativos con DCL-PR y
contexto prestado. Faltaba asociarlos explícitamente al descriptor3/perfil2 de
recursos SQL/DSPF; el adaptador previo sólo acepta descriptor2/imports-v1.
Se implementa ese enlace y su productor de módulo, sin reinterpretar ABI2.

Se usó el frontend del proyecto y Rustc GNU1.99.0 ya disponibles. GnuCOBOL3.2.0
está disponible en el sysroot existente: se verificó únicamente `cobc --version`.
La elección RPG responde a su contrato ya definido, no a una supuesta falta de
herramientas COBOL. No instalaciones, SDK, credenciales o consultas Db2.

## Adaptador y asociación de fuente

`rpg::resources::registry` acepta un Service propio estáticamente enlazado,
paquete de construcción, fuente y emisión. Verifica byte a byte la emisión
reproducida por el frontend, las firmas completas y tablas de paso, incluidos
CONST frente a VALUE aunque ambos sean entradas de contrato. Rechaza alias,
orden, tipos, modos o versiones incompatibles antes de construir una instancia.
Estas asociaciones/hashes no autentican un binario arbitrario: el host enlaza
explícitamente código propio revisado.

El carrier de estado separa programa RPG de proveedor Rust. Cada job/versión
recibe su ErasedBorrowedService propio; close/reclaim retira ese estado Rust.
No se promete descarga de código estático. Los procedimientos emitidos llaman
el mismo Bridge tipado del contexto prestado, ahora compartido dentro del módulo
RPG. El contexto de recursos conserva A3/E2, imports fijados, Budget compartido,
la misma Session SQL y el DisplayLoan del caller. No conexión nueva, callbacks
raw SQL/DDS, presupuesto nuevo por nodo, retorno transaccional implícito ni replay.

Se mantienen validadores separados. `Tables::resource_signatures` exige
descriptor3/profile2; `Tables::signatures` conserva el contrato descriptor2.
Además, el validador RPG ABI2 ahora exige profile1/context imports-v1: rechaza
el caso inválido profile2 vacío que antes podía acompañar descriptor2. No cambia
el formato ni comportamiento de paquetes ABI2 válidos.

## Productor mínimo de objeto

`compiler::service::resources::rpg` implementa Config propia versionada,
`prepare`, `compile`, Package y validación contra Config esperada. La fuente es
el subconjunto procedure-only RPG-FREE1 del frontend existente: DCL-PR,
procedimientos nativos, globals residentes y tipos character/packed/indicator/
int16 con VALUE/CONST/REFERENCE. No agrega SQL/DCL-F directo, main body, ciclos
de imports o compatibilidad RPG/ILE general. COPY_OUT puro carece de modo RPG
en ese contrato y se rechaza; REFERENCE es snapshot copy-in/out.

`prepare` compara las firmas reales del fuente con las reconstruidas del
contrato, además de sus modos. No basta comparar tablas de paso construidas
contra la propia Config. `compile` exige directorio nuevo privado, Rustc existente
y el rlib exacto del frontend/hash/dependency-dir. Emite Rust y compila un ELF
ET_REL con constructores Rust identificados por un prefijo derivado del contrato.
El decoder verifica límites, JSON canónico, target, hashes y símbolos fuertes.
El formato `L400RPGRPKG1` se distingue de los paquetes C recursos y ABI2.

El `.o` y sus constructores usan ABI Rust del toolchain/frontend fijados:
**no son entradas C ABI3**. No se fuerzan dentro del loader C freestanding ni se
relaja su política ELF para admitir runtime Rust. La representación del paquete
declara module_executed=false y C_ABI3_entry=false. No hay loader de este objeto,
instalación ni generación silenciosa de compatibilidad desde un wrapper C.

## Evidencia de lenguaje, recursos y lifecycle

El fixture `program.rpgle` se traduce con el `rpg-rust --borrowed-service` existente.
La emisión `native.inc` se compara con esa salida exacta y se compila con Rustc
en el host de pruebas. Sus cuerpos nativos RUN/COUNT realmente se invocan; no
hay intérprete de AST ni C usado como sustituto de RPG. La misma fuente también
se compila a objeto y paquete real. El objeto empaquetado se inspecciona,
**no se carga/ejecuta**; no se atribuye su ejecución a la del Service enlazado.

Los tests usan Session<Synthetic> explícita y Exchange/DisplayLoan reales con
dos eventos DSPF finitos. Verifican CF/CA/cancelación, decimal exacto mayor que
2^53, referencia/indicador/CONST, estado entre llamadas, aislamiento de jobs y
versiones, referencia obsoleta y reclaim; tipos/scopes/budget, A3 tardío y SQL
incierto rechazan salida parcial y replay. Los roots/sesiones/objetos/xattrs son
sintéticos. Ningún servidor, socket, JobSession de motor, Worker/CALL instalado,
espera humana, F09/historial/recuperación, señales o cambios al host.

El frontend rlib se selecciona del mensaje compiler-artifact que Cargo produce
con la misma feature y perfil del test. Si existen varias variantes no se elige
la más nueva ni por orden de directorio. El hash exacto se verifica al construir.
La feature `native-service-resource-rpg-tests` separa estos tests de compilador
de los tests que no requieren esa asociación explícita.

```sh
# Primera fase: compilar sin ejecutar y obtener el rlib de compiler-artifact.
cargo test --offline --locked -p l400 --lib \
  --features native-service-resource-rpg-tests \
  service::activation::binder::rpg::resources::tests --no-run --message-format=json
# Usar en la variable la ruta .rlib exacta informada para l400_rpg_frontend.
L400_RESOURCE_RPG_FRONTEND=/ruta/exacta/libl400_rpg_frontend-HASH.rlib \
  cargo test --offline --locked -p l400 --lib \
  --features native-service-resource-rpg-tests \
  service::activation::binder::rpg::resources::tests -- --test-threads=1
```

## Código aún faltante frente al host instalado

- RPG: thunk/entrada C ABI3, imagen con cierre de runtime Rust y loader/asociación
  correspondientes; este paquete de objeto y el Service estático no los sustituyen.
- COBOL perfil3: host/frames/copybooks y shims propios, asociación de módulos y
  lifecycle libcob con recursos. Ningún programa COBOL se compiló o ejecutó aquí.
- Perfil3 instalado: conexión del JobSession autenticado al puerto SQL/Scope,
  provisión de Registry/manifest/configuración al host y registro/carga de objetos
  propios en ese circuito. Los comandos y perfiles anteriores no implican este enlace.
- Transporte terminal↔job instalado, préstamo DSPF, cancelación y ownership dentro
  del servicio. El canal finito de fixture no implementa ese transporte.

Estos son faltantes de implementación, distintos de las pruebas excluidas de
instalación/Worker/CALL/terminal humana y de F09 que no se ejecutan ni reformulan.
Db2 real sigue pendiente de driver/adquisición/términos e integración, sin cambiar
plataforma/motor. ISO/full/ARM64/musl/XML no se califican; formato global no aprobado.
SLS/TIMI excluidos y TN5250/Code for IBM i futuros diferidos.

Calificación final:31 pruebas distintas/8 nuevas (8 RPG perfil3,6 RPG ABI2,12
recursos y5 paquetes), Clippy estricto con feature, formato focalizado y compilación
TUI PASS. Primer ensayo:0/8, selección de rlib ambigua y comparación de firmas
incompleta; correcciones verificadas antes del ensayo final8/8. No se suman
repeticiones ni generación de Rust/objeto. El formato global sigue no aprobado.
