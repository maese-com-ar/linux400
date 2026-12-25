# D07DQ — loader C local en proceso

24/10/2026. Primer loader sobre A3/E2: imagen propia C freestanding, firmas
completas, construcción/disposición de estado y descarga explícitas. **No es
loader general, autenticación por hash ni aceptación instalada.** El código no
llama a Session, Worker, CALL ni al historial/circuito F09, y no crea un dispatcher
alternativo. No se conecta al daemon ni instala servicios.

## Autenticidad, integridad y firmas

La raíz de confianza sigue siendo el host explícito del binder. Debe revisar el
origen de su fuente y herramientas y conservar el recibo de su propia compilación
fuera de los datos que quiere cargar. `Approval::reviewed_project_build` es unsafe,
no deserializable: expresa esa obligación, no descubre identidades ni otorga
credenciales. **Un recibo JSON y sus hashes no prueban autoría ni constituyen una
firma criptográfica.** No se admite autoaprobar recibos del cliente o del catálogo.
No hay PKI, llaves nuevas ni cambio de políticas del host. La automatización de
proveniencia/carga instalada requerirá un contrato y autorización distintos.

`compiler::service::image::build` enlaza un paquete C1 propio con shims de imagen.
Exige los dos callbacks de estado y todos los exports, sin símbolos externos sin
resolver. El recibo fija el paquete completo, módulo, descriptor/target completos,
layout del estado y SHA256 de la imagen final. El bloque `.l400.service` readonly
incluye esa metadata canónica. El loader exige igualdad exacta antes de dlopen.
Las firmas son las **firmas de procedimientos** del ABI C local existente, no
firmas digitales ni ABI/ILE IBM general.

Se verifica un perfil ELF64 little-endian del target Linux actual: ET_DYN sin
entrada de programa, límites de archivo/segmentos/tablas, correspondencia entre
mapeos y offsets, metadata readonly, symtab/dynstr efectivos y exports FUNC globales
exactos. Rechaza imports/dependencias ELF, RPATH/RUNPATH, init/fini, TLS, IFUNC,
relocaciones dinámicas y segmentos simultáneamente W/X. No implementa un verificador
general ni demuestra seguridad de memoria/comportamiento de C arbitrario.

El espacio de staging debe ser absoluto, real, privado y del usuario efectivo,
bajo control exclusivo del host durante toda la carga. Se materializan sólo los
bytes aprobados en un archivo nuevo modo600 dentro de un subdirectorio privado.
No hay búsqueda ambiental de imágenes, ni rutas /proc ni alternativas a accesos
denegados. Se usa `RTLD_NOW|RTLD_LOCAL`, después dlsym y dladdr comprueban que cada
entrada pertenece al objeto esperado y a la dirección ELF declarada. El proceso
y sus escritores del mismo UID se consideran de confianza: **esto no es sandbox
ni una garantía de carga atómica por fd frente a escritores hostiles del mismo UID**.

## Estado, autoridad y ciclo de vida

El header `l400_service_image_v1.h` declara dos callbacks reservados opcionales del
perfil C1; el compilador fuerza sus prototipos. Un C1 estático que no los implementa
sigue siendo utilizable por su registro anterior; el constructor de imagen lo
rechaza para carga. Ambos callbacks reciben un buffer privado y longitud uint32:

- `l400_service_state_init_v1(void *, uint32_t)` construye sobre memoria alineada,
  inicialmente cero; retorna0 al completar.
- `l400_service_state_dispose_v1(void *, uint32_t)` dispone de ese estado; retorna0
  sólo cuando no necesita más limpieza nativa. No libera la memoria del host.

El plan fija1..65536 bytes y alineación potencia de dos hasta64, revisados contra
el código propio. No se infiere layout de una función C. El constructor nativo
puede rechazar el tamaño; compilar símbolos no demuestra esa semántica. No se
permiten punteros retenidos, unwind ni globals compartidos ocultos en el proveedor.
Los thunks entregan sólo el buffer, nunca la representación Rust del estado.

`Image::registry()` entrega un registro fijo al binder existente. Su artefacto
`L400SERVICE1` contiene una receta `L400CIMAGE1` que fija también imagen final y
layout: no se reutiliza estado de otro plan/versión por compartir el relocatable.
El host de fixture registra ese artefacto en su catálogo temporal y usa Owner y
jobs autenticados existentes. A3 comprueba permisos al entrar y antes de copy-out;
E2 conserva estado privado por job/versión. No se inventa atomicidad SQL ni se
promete revertir efectos previos por revocación.

La imagen controla hasta32 instancias. Reserva construcción y uso antes de llamar
código nativo; la reserva impide descargar durante un callback. `Image::close()`
inicia drain: bloquea entradas/construcciones nuevas y retorna Busy mientras haya
instancias/callbacks. Las operaciones ya reservadas pueden terminar; drain no es
cancelación ni interrupción del código. El cierre de jobs y la revocación siguen
las reglas A3/E2 existentes para respuestas.

Tras `Binder.close/reclaim`, el host debe llamar `Provider::dispose()` sobre cada
estado retirado. Sólo entonces se libera su buffer y puede completarse dlclose.
Registros/handles antiguos no reconstruyen estados tras cerrar la imagen.

**Drop no llama código nativo ni repite limpieza.** Un init/dispose no exitoso,
o abandonar una instancia sin disposición, pone la imagen en cuarentena, conserva
buffer/mapeo y bloquea nuevos usos/descarga. Un efecto nativo previo puede existir;
no hay compensación automática ni promesa de rollback. No se reintenta una descarga
fallida. Esto exige una política operativa futura para procesos instalados; los
fixtures que ejercitan esos errores son procesos aislados que terminan normalmente.

## Evidencia y código aún pendiente

La feature explícita `native-service-image-tests` compila únicamente la fuente
propia `binder/image/fixture.c` con las herramientas existentes y la carga de verdad;
no usa un proveedor preenlazado para representar dlopen. Prueba llamadas `2→5`,
copy-out, estado separado por job, revocación/errores, cambio de plan, máximo de
instancias, drain, disposición, descarga y cuarentena. También verifica que
constructores ELF, TLS, imports, callbacks ausentes/incompatibles, recibos alterados,
rutas no privadas y ELF/tablas inconsistentes se rechacen sin ejecutarlos.

Cierre: **69 pruebas únicas PASS** (11 nuevas de imagen y 58 regresiones A3/E2,
incluidos consumidores C/RPG ya existentes);3 generadores ignored no califican
producto. El fixture COBOL nativo opcional no se ejecuta en esta tanda. No se
repiten suites DDS/SQL no afectadas; se comprueba compilación de consola. Clippy
estricto de la biblioteca y formato PASS. La ampliación Clippy `--tests` queda
**FAIL por7 hallazgos existentes** en `postgres/connection.rs`, mensajes/details
 y spool/language_report_tests, verificados sin cambios frente al SHA inicial;
no se silencian ni se presenta ese gate completo como aprobado. Los fallos iniciales de whitelist DT_SYMBOLIC y la suposición
de umask del fixture fueron corregidos, con logs conservados.

Sigue faltando **código** para loader COBOL/RPG, dependencias/imports/relocaciones,
ABI de runtime Rust/libcob, automatización de proveniencia y comando/catálogo/BNDDIR
para el artefacto de imagen. Los comandos de D07DP manejan sus paquetes estáticos;
no se presentan como autoload de `L400CIMAGE1`. La integración instalada y su
aceptación siguen separadas y donde crucen F09 no se intentan ni reformulan.
Db2, pools físicos, ISO/full/ARM64/Alpine y XML no se califican aquí. Code for IBM i
y TN5250 permanecen futuros; SLS/TIMI excluidos.

## Fuentes primarias

- [Linux man-pages: dlopen/dlclose](https://man7.org/linux/man-pages/man3/dlopen.3.html):
  flags, resolución de dependencias y efectos de inicializadores/finalizadores.
- [System V gABI: Dynamic Linking](https://gabi.xinuos.com/elf/08-dynamic.html):
  PT_DYNAMIC, DT_* y correspondencia con el mapeo ELF.
- Contratos locales: [D07DP](D07DP-language-service-packages-bnddir.md),
  [adaptador C](D07DK-c-service-adapter.md) y [A3/E2](D07DI-service-residence-a3-e2.md).
