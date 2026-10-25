# D07EI — loader ABI3 propio y ensayo SQL/DSPF aislado

## Frontera antes de ejecutar

Continúa la imagen y el preflight D07EH. La restricción conservadora de no cargar
ninguna imagen fue sustituida expresamente por el coordinador sólo para este
ensayo de desarrollo propio. No se levantó F09, su operación denegada desconocida
no se reconstruyó ni reintentó, y el runtime instalado continúa fuera.

Antes del primer ensayo se revisaron el diff de código completo, hashes de
fuentes/dependencias de fixture y el call graph. El recibo local de auditoría
registra Cargo offline/locked, feature nueva vacía (sin activar otros productores),
un solo hilo, un trabajo, presupuesto temporal2GiB y reservas. También verifica
que los cinco archivos únicos F09 y los worktrees ajenos siguen intactos.

Las imágenes admitidas por los tests se compilan de la copia exacta de
`compiler/service/resources/fixture.c`, `image-shim.inc`, el generador de shim
revisado D07EH y los tres headers propios. No se abre un artefacto recibido ni
se aprueba procedencia a partir de un hash. La admisión ELF sigue rechazando
dependencias dinámicas, inicializadores/finalizadores, TLS y perfiles ajenos.

Los fixtures usan roots nuevos privados bajo TMPDIR, catálogos/xattrs sintéticos,
identidad del proceso y NSS `files` verificado. No cuentas nuevas, secretos,
archivos personales, cambios de permisos/políticas del host, sockets o red.
La Session de fixture se crea con engine=None y se comprueba que database,
interactive_log, batch, messages, toolchain y writer_channel son None. No hay
`data::JobSession`, servidor, Worker/CALL, espera humana, señales o caídas
inducidas; tampoco historial, recuperación ni replay. Las pruebas de autoridad
sólo alteran datos `user.l400` del root sintético.

## Código de loader

`image::resources::Approval` es la afirmación unsafe explícita del host sobre
código propio revisado y sus buffers/ABI; no se deserializa del catálogo y no
concede identidad o autoridad. `Image::open` vuelve a comprobar Bundle, Config
esperada y recibo fijado, verifica antes del mapping la representación completa
de registro, y reutiliza el mapper existente con RTLD_NOW/LOCAL y control del
origen de cada símbolo. Sólo entonces asocia funciones ABI3 a entradas tipadas.
No hay descubrimiento de paths/dependencias, cast desde ABI2 ni autoaprobación.

Se reutilizan Resident/State, el layout y lifecycle existente: un buffer nativo
privado por instancia job/versión, límite de instancias, leases de llamadas,
drain, dispose y close explícitos. Drop no ejecuta callbacks. Un cierre con
instancias vivas queda Draining/Busy, rechaza llamadas nuevas y permite la
disposición explícita; no interrumpe C, promete reversión ni fuerza un unload.
La identidad del artefacto incluye recibo/hash de imagen final y paquete entero.

`Provider<H>` mantiene separados el buffer nativo y el estado Rust de proveedores
propios. El carrier Host(H) no se pasa a C. El carrier Native usa el estado con
prefijo repr(C) acordado y valida su allocation antes/después de invocar. Los
imports ABI3 usan el mismo Bridge tipado con contexto de grafo genérico; no se
agregan callbacks raw SQL/DDS, nueva conexión, credenciales o commit implícito.
Las autoridades A3/E2, contratos fijados y presupuesto compartido permanecen
responsabilidad de Binder/Graph/Scope existentes.

## Ensayo finito

```sh
cargo test --offline --locked -p l400 --lib \
  --features native-service-resource-image-tests \
  service::activation::binder::image::resources::execution_tests -- --test-threads=1
```

El test compila y enlaza cada imagen propia dentro de su root, conserva el
recibo directo del productor y carga sólo esos bytes. ROOT nativo incrementa su
contador privado e invoca STEP fijado, un procedimiento Rust propio que consume
la misma `sql_session::Session<Synthetic>` y CatalogedExchange/DisplayLoan reales
del caller. El driver SQL devuelve datos sintéticos explícitos; Screen tiene dos
eventos y luego EndOfInput. No hay motor SQL ni terminal instalados.

Casos de cierre: SQL+DSPF con edición CF, CA que conserva el registro y cancelación;
aislamiento de contadores entre jobs y residencia entre llamadas; drain/dispose/
unload explícitos; dos versiones de imagen conservan buffers distintos y la
referencia antigua falla tras reemplazar el artefacto sintético; rechazo de
Config/recibo/staging incompatibles antes del mapping;
Scope ajeno, argumentos inválidos y presupuesto agotado sin salida parcial; A3
tardío y SQL incierto conservan efectos previos y rechazan copy-out, sin replay.
Un BEGIN/COMMIT es explícito del caller, no limpieza al retornar de C.

Esto califica sólo ese circuito en proceso con imágenes C propias. No afirma
ABI IBM/ILE general, COBOL/RPG ABI3, Db2, instalación, ISO/full, ARM64/musl o XML.
No se instala ni conecta el loader a JobSession/Worker/CALL/terminal. La CLI
build-image/inspect-image continúa siendo sólo construcción/inspección de datos.
SLS/TIMI excluidos, TN5250/Code for IBM i futuros; Db2 separado sin consultas
nuevas, descarga de SDK, términos o sustitución de motor/plataforma.

Calificación:34 pruebas distintas/7 nuevas (7 ejecución de imagen,7 imagen/datos,
5 paquete,12 recursos y3 puente), Clippy estricto con feature, formato focalizado
y compilación TUI PASS. La primera compilación falló por privacidad de un helper
de test y se corrigió antes de ejecutar; la matriz nativa final pasa. Los casos
repetidos durante el desarrollo y compilaciones no se suman. El formato global
permanece no aprobado; no se ejecutó TUI completo, instalación ni ISO/ARM64/musl.

Queda código de asociación/configuración al host instalado, carga/registro de
objetos instalados, transporte interactivo y adaptadores COBOL/RPG ABI3; no se
presentan como código terminado pendiente sólo de una prueba. El loader C en
proceso y el consumidor propio descrito aquí sí están implementados y ejecutados.
