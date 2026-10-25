# D07EB — imágenes propias Rust con contexto prestado

D07EB completa el cuarto productor del perfil local de imports acíclicos:
C (D07DY), COBOL (D07DZ), RPG-FREE1 (D07EA) y Rust. No es ABI de IBM i,
aceptación instalada ni un permiso para ejecutar binarios arbitrarios.

## Fuente y asociación

`compiler::service::borrowed::native::compile_rust` recibe fuente propia revisada,
un `RustPlan` explícito (`Plan` + `Tables`) y el toolchain GNU ya disponible.
La fuente define `Service: BorrowedService`. No hay traducción de RPG para esta
entrada ni se pretende validar estáticamente toda la semántica de Rust.

La configuración valida descriptor, perfil versionado, modos VALUE/CONST/REFERENCE
y firmas completas. El objeto ET_REL y la imagen cdylib conservan los hashes de
fuente, emisión, frontend exacto, módulo, paquete, imagen y runtime. Rust tiene
productor `rust`, ABI `l400-rust-borrowed-image-v1` y carrier propio
`L400RUSTBORROWED1`; RPG conserva sus identificadores. Se rechazan asociaciones
incompatibles y el init verifica las tablas reales antes de construir el estado.

El constructor reutiliza el bridge interno de D07EA: cajas, traits, cadenas y
allocators permanecen dentro de cada imagen compilada con el mismo frontend
unwind. Sólo cruzan C ABI2, spans validados y callbacks del contexto prestado.
Una huella acredita integridad/asociación, no procedencia ni seguridad. La admisión
sigue exigiendo aprobación unsafe de fuentes y herramientas propias revisadas y
la clausura exacta del runtime residente. No es un sandbox para Rust hostil.

## Flujo y errores

El consumidor real de fixture compila imágenes propias Rust y RPG, fija referencias,
OBJID, hash y firmas, construye el grafo tipado existente y ejecuta imports en
ambos sentidos. Usa autoridades actuales A3/E2, estado privado por job/versión,
presupuesto compartido cooperativo y disposición explícita. No hay presupuesto
nuevo por nodo, globals de aplicación, ciclos/reentrada ni rollback implícito.

Una firma de importación no declarada marca el rechazo de la invocación aunque el
procedimiento capture su error. Igual ocurre con agotamiento de trabajo capturado:
ninguno permite publicar la respuesta privada. Errores ordinarios o respuestas
inválidas no deshacen efectos previos; otra invocación recibe su presupuesto propio.

Un `panic!` controlado con unwind se captura dentro de la imagen; el estado afectado
queda inutilizable y se exige retiro/dispose explícito. El fixture comprueba que
una llamada posterior no vuelve a entrar al estado fallido y que un callee conserva
sus efectos previos. Esto no cubre abort, señales, UB, código no cooperativo ni
recuperación de historial/F09. El cierre es lógico; NODELETE conserva código hasta
el fin normal del proceso.

## Calificación y fronteras

Cinco casos nuevos: resultados decimales exactos mayores que 2^53 y parámetros
CONST/referencia en ambos sentidos nativos, independencia de jobs; errores ordinarios,
transferencia inválida, firma no declarada capturada y presupuesto capturado;
unwind controlado con retiro; bucle cooperativo; codec/identidad/modos incompatibles.
Calificación final: 60 tests focalizados de núcleo (5 nuevos + 55 regresiones),
338 tests unitarios TUI, Clippy estricto y formato PASS. Un generador manual C
permanece ignorado, no ejecutado. La regresión reproduce FAIL esperado con el
bridge anterior y PASS con la corrección; logs y entradas quedan en el recibo D07EB.

No se ejecutan Worker/CALL/Session instalados, F09 ni sus equivalentes, servicios,
terminal o carga de terceros. No hay cambios AUTL ni conversión instalada del
registro17/sidecars. CLI/comandos del perfil, integración instalada y contextos
SQL/DDS necesitan su contrato/integración específicos; Db2 real sigue pendiente
SDK/términos. ISO/full, ARM64, musl y XML no quedan calificados por estos fixtures.
SLS/TIMI no implementados y TN5250/Code for IBM i siguen diferidos.

Los commits quedan locales tras el HTTP401 ya registrado; no hay reintento de
GitHub ni nueva transferencia externa. Se conserva una sola cadena de recuperación
incremental de código, verificada contra su base exacta en este mismo Cloud.
