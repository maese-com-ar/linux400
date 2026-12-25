# D07DR — imágenes locales COBOL/RPG y asociación catalogada

24/10/2026. Extiende el loader C de D07DQ bajo el contrato local A3/E2 aprobado.
No es ABI/ILE IBM general ni un loader operativo del sistema instalado.

## Flujo implementado

Los productores reciben nuestros paquetes revisados SRVPKG y construyen un
ELF compartido con firmas completas, estado y metadata readonly. COBOL conserva
el objeto GnuCOBOL real y su record L400TXT1; RPG enlaza el objeto nativo con el
frontend exacto fijado por hash y un bridge `cdylib`. El host sólo cruza la ABI C:
los valores Rust y su Box se crean, usan y destruyen dentro de esa misma imagen.
El frame escalar y el copy-out se validan antes de aceptar la respuesta.

`Image::open_managed` exige dos revisiones explícitas del host de confianza:
el código propio/proceso de construcción y los runtimes ya residentes. Un recibo,
un hash o una captura de módulos NO acredita procedencia. No se aceptan recibos
del catálogo como autorización automática y no se busca ni carga otra biblioteca.
La captura usa `dl_iterate_phdr` del proceso propio, con nombres explícitos;
recorre una clausura residente acotada y verifica path, SONAME, digest, base e
imports resueltos. El contrato excluye escritores nativos hostiles y cambios
concurrentes de los runtimes. Esto no es un sandbox.

El perfil gestionado admite únicamente los imports y dependencias declarados,
exports exactos y las relocaciones soportadas. Se rechazan IFUNC, RELR y perfiles
incompatibles. El perfil C freestanding anterior permanece separado. El runtime
RPG probado es GNU x86_64, con CRT/TLS generados por la toolchain existente; no
certifica Alpine/musl ni ARM64. GnuCOBOL genera un único inicializador privado
`gc_module_so_init`: el artefacto revisado sólo llama `cob_check_version`.
Se inspeccionó su código; el nombre del símbolo por sí solo no demuestra ese
comportamiento. No se promete ausencia de inicialización automática del ELF.

COBOL exige además un scope libcob propio, listo y del hilo actual, con entradas
init/tidy idénticas al runtime revisado. Las instancias conservan su lease y
serializan el acceso al módulo existente. El cierre drena primero y rechaza
nuevas llamadas; tidy espera a que se dispongan las instancias. La generación
anterior no adopta un runtime nuevo. El callback tipado COBOL de frames ya
existente se permite sólo por aprobación explícita y dirección exacta; el export
del ejecutable de pruebas se habilita exclusivamente por la feature de fixtures.
No incorpora Worker, CALL instalado ni descubrimiento de contextos.

## Residencia y errores

Estado privado por job y versión, límite32 instancias por imagen, firmas y tipos
exactos, permisos en cada entrada y antes de copy-out (A3), estado E2. Un error o
revocación no deshace efectos previos del procedimiento. No hay replay ni rollback
implícito. Fallos de disposición/estado ponen la imagen en cuarentena; Drop no
llama código nativo. Si se abandona estado COBOL sin disposición, también se
retiene su lease: no se habilita tidy de un runtime con instancias en cuarentena.
El host debe cerrar binder, disponer proveedores y cerrar
explícitamente imagen y scope.

Las imágenes gestionadas usan `RTLD_NODELETE`: cerrar libera estado y cierra la
admisión lógica, pero el código queda residente hasta salir el proceso por TLS y
cachés de runtime. No se presenta como descarga física. La imagen C freestanding
conserva su cierre/descarga anterior. No se altera el runtime del host.

## Catálogo y BNDDIR: sólo datos

`*FILE/SRVIMG` contiene el binding de artefacto, recibo final y paquete. El formato
C `L400CIMAGE1` sigue vigente; `L400MIMAGE1` añade pins explícitos de runtime y,
para COBOL, generación. El decoder acotado comprueba descriptor/receta/paquete y
consistencia del recibo; no prueba que ese runtime siga vivo ni carga su ELF.
El ELF se entrega aparte al loader de confianza y su digest queda asociado.

CRTSRVPGM crea sin reemplazo `*SRVPGM/SRVIMG`, DSPSRVPGM muestra construcción e
IMAGE_SHA256, y BNDDIR fija OBJID, bytes y contrato completos. SRVPKG mantiene el
flujo previo. L400BNDSRV revalida sin adoptar runtime ni activar código. Autoridades
actuales y captura de catálogo se reutilizan; CMD101 refleja la metadata nueva.
No cambia el conjunto de tipos de objeto del kernel. En el fixture, las imágenes
propias revisadas ya se cargaron explícitamente antes de catalogar el binding;
el binder sólo acepta la asociación exacta. No hay carga disparada por comandos.

## Evidencia y frontera

Las pruebas focalizadas compilan/cargan nuestros procedimientos GnuCOBOL3.2 y
RPG nativos: decimales mayores que double, buffers y retornos exactos, estado
separado por job, rechazo de políticas/contratos/runtime, orden de tidy y cierre,
y crear/consultar/enlazar/consumir ambos servicios bajo un catálogo privado real.
Registros corruptos no crean objetos; cambios de identidad invalidan BNDDIR.
También se conservan las regresiones C/A3/E2. Resultado final:82 pruebas únicas
PASS (74 activación +7 transporte/metadata +1 aislamiento de lease). La batería
normal omite3 generadores y ese caso de lease, que se ejecuta solo; Clippy estricto
--lib --tests con fixtures gestionados y formato de archivos afectados PASS. Los siete hallazgos Clippy previos
se corrigen mecánicamente (posición de Drop y borrows de tests), sin supresiones.
Los recibos externos registran comandos y resultados, incluidos fallos iniciales
corregidos; no se cuentan varias ejecuciones del mismo test como capacidad nueva.

Faltan integración del host instalado, política de procedencia/actualización
operativa, imports de servicios dinámicos generales y aceptación instalada.
F09 y sus cinco archivos siguen excluidos; no hay ruta equivalente ni ejecución
Session/Worker/CALL, servicios del host, Db2 o pools físicos. XML no está validado:
se conserva el aviso libxml212/209. ISO/full/ARM64 y multiusuario real siguen sin
calificar. Code for IBM i y TN5250 continúan diferidos; SLS/TIMI no implementados.

## Referencias técnicas

- [Rust Reference: linkage](https://doc.rust-lang.org/reference/linkage.html): cdylib para consumidores de otros lenguajes; no ABI Rust estable entre bibliotecas arbitrarias.
- [Rustonomicon: FFI](https://doc.rust-lang.org/nomicon/ffi.html): representación/ownership y límites de unwind. Los panics del bridge se contienen dentro de la imagen.
- [Linux dlopen](https://man7.org/linux/man-pages/man3/dlopen.3.html): RTLD_NODELETE y residencia. No garantiza aislamiento ni procedencia.
- Manual GnuCOBOL existente `gnucobol.info`, nodo Main C program, y `libcob/common.h`: lifecycle explícito. Sin instalar ni ejecutar software nuevo.

### Corrección de lease detectada al cierre

Una prueba aislada reprodujo que Drop ponía la imagen en cuarentena y retenía
el buffer, pero liberaba el lease COBOL, permitiendo scope.close/tidy antes de
disponer esa instancia. Se conserva ahora también el lease; close devuelve Busy
y libcob permanece inicializada. No hay limpieza nativa en Drop ni recuperación
automática. El caso se corre solo porque deliberadamente conserva estado hasta
el final normal de su proceso de pruebas. Es lifecycle de este loader propio,
sin jobs, historial, terminación por señales ni ensayo F09. La reproducción
anterior a la corrección figura FAIL y no se oculta entre los resultados PASS.
