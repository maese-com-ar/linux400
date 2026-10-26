# D07EV — conjunto concreto fuera de tests

Actualización posterior: [D07EW](D07EW-concrete-native-qualification.md) calificó
la ejecución aislada C/RPG y COBOL/libcob vivo de este candidato. Los NOT_RUN
de imágenes y generación viva que figuran abajo describen el corte D07EV;
aceptación instalada, Db2 y plataformas siguen pendientes.

`service::own_services::preliminary` contiene ahora el STEP Rust, fuentes C,
RPG-FREE1 y COBOL IS INITIAL, contratos, construcción y composición del embedding.
No incluye callbacks, configuraciones o fuentes de `cfg(test)` para funcionar.
Los tests sólo aportan el catálogo privado y un driver SQL finito declarado.
No se activó el runtime instalado ni se cargaron las imágenes nativas.

## Contrato único del subconjunto

| Entrada | Firma local ABI3 | Comportamiento |
| --- | --- | --- |
| STEP | MODE int16 VALUE, AMOUNT decimal(18,2) CopyInOut → int16 |0: SQL `select 37` con salida tipada;1: COMMIT explícito;2: ROLLBACK explícito. Retorna0 si termina correctamente. Otros modos fallan sin enviar SQL; no conserva el antiguo modo de fixture que capturaba incertidumbre. |
| RUN | MODE y AMOUNT anteriores, FLAG indicador CopyInOut, NOTE char(8) VALUE/CONST → int16 | Estado contador privado del lenguaje, import STEP con la firma común y FLAG=*ON sólo al volver correctamente. NOTE no es salida. |
| COUNT | Sin parámetros → int16 | Contador propio de la instancia, no una consulta al motor ni estado global compartido. |

Los símbolos propios usan prefijo `own_prelim_*`; no utilizan el espacio reservado
`l400_*` del SDK. Cada raíz tiene referencia distinta: PRELIM/CFLOW, PRELIM/RPGFLOW
y PRELIM/CBLFLOW. Todas fijan PRELIM/STEP, el **mismo** export y sus capacidades
SQL existentes. No se agrega otra familia ABI, soporte de lenguaje general o
DSPF necesario por suposición. Este candidato no requiere pantalla, tablas del
usuario, endpoint, DSN ni credenciales; no cierra el resto del producto.

El SQL se despacha por la Session que presta el host. No hay conexión, autocommit
inventado, COMMIT exclusivo de la raíz, reconexión ni replay. El dialecto actual
JobDriver/PostgreSQL y el driver Db2 pendiente conservan su distinción: una prueba
sintética de esa solicitud no acredita SQL real o compatibilidad Db2.
Retornar o fallar no revierte el contador nativo ni SQL anterior. Las salidas
siguen staged y sujetas a A3; no se promete una transacción nativa/SQL distribuida.

## Identidades y construcción reales, sin hardcoded pins

1. `step_artifact()` produce metadata del Rust **compilado en producción**, con
   la fuente de STEP y Cargo.lock asociados. Los bytes no autorizan ejecutar.
   Su publicación corresponde al mecanismo de creación existente, no a este API.
2. `Prepared::capture(root, host_identity)` exige el STEP ya catalogado, tipo y
   atributo correctos y contenido exacto. Obtiene su OBJID de xattrs mediante
   lector/autoridades USE+Read existentes. Conserva path y dev/inode de namespace
   y biblioteca, identidad y bytes; comprueba stamps/OBJID alrededor de la lectura.
   La identidad debe venir del host; este constructor no autentica credenciales.
3. Las tres configuraciones se construyen con ese OBJID y el digest real del
   artefacto, no con ids `own-*`, `root-id`, `a…/b…` o un JSON de trust. Firma,
   capacidades, imports y versiones se comparan completos. Reemplazar el objeto,
   biblioteca, namespace o contenido exige un nuevo vínculo explícito.
4. `Prepared::compile` usa exclusivamente las tres fuentes propias constantes y
   los productores ya existentes, herramientas explícitas y staging temporal
   exclusivo. Construye/valida los tres paquetes e imágenes como datos y vuelve
   a comprobar el STEP antes de devolverlos. No los mapea ni ejecuta callbacks.
   Staging se retira normalmente; no publica parcialmente en un catálogo.
5. `Built` entrega configuraciones, paquetes, imágenes y reportes inspeccionables;
   no entrega Approval. Los reportes distinguen pins capturados de namespace
   instalado: los tests tienen UUID/OBJID auténticos **de un catálogo aislado**,
   no identidad instalada ni una autoridad nueva.

La construcción está calificada en GNUx86-64 con herramientas existentes. Un nuevo
namespace de despliegue producirá sus OBJID/configs/artefactos correspondientes;
los de un ensayo no se copian ciegamente como pins instalados. Las recetas son
reproducibles por commit/inputs/herramientas; no se promete identidad de bytes
entre rutas/toolchains distintos ni se duplican builds completos en el workspace.

## Revisión opaca y embedding C/RPG

`Reviews` acepta las aprobaciones técnicas opacas C, RPG y del cierre residente
RPG **ya emitidas por revisión del host**. No tiene Deserialize ni constructor
por hash, receipt, bool o pedido del cliente. Ningún código de producción nuevo
llama `Approval::reviewed_project_build` o convierte un reporte en aprobación.

`Built::declarations` contrasta esos testigos con los builds exactos y produce
metadata STEP/C/RPG, sin mapear imágenes. Después de la publicación explícita
correspondiente, `into_host_set` captura también los OBJID/contenidos reales de
CFLOW/RPGFLOW. Devuelve los programas RSPGM3 con esos pins y un **factory concreto**
ReviewedEmbedding de C+RPG+STEP; se conecta al punto Service::with_reviewed_embedding
existente. El binario genérico no adquiere un flag trusted ni otro dispatcher.

Cada apertura revalida los tres objetos antes de construir candidatos. El set
queda limitado al path/dev/inode de su namespace. No puede configurarse en otro
root copiando sus bytes/ids. Las aprobaciones C/RPG se retienen por Arc privado:
es el mismo testigo opaco y build, no una aprobación recreada desde un hash. Las
API públicas Candidate anteriores y ABI2 permanecen; la admisión y autoridades
de cada job siguen separadas y vigentes. Compartir un testigo técnico no admite.

Las pruebas verifican provider nuevo sin admitir, admisión explícita mediante
ALL/Admin existentes en el catálogo privado, epochs y revocación compartidos y
otra apertura con el mismo set. No se llama start/provision ni se mapea/ejecuta
una imagen. Publicar metadata, configurar el factory y administrar epochs no
significan aceptación del host instalado.

## COBOL: código conectado, generación no simulada

Las fuentes productivas usan program-id **LP1RUN/LP1COUNT**, separados/versionados
frente a RESRUN/RESCOUNT de los fixtures. Estado COUNT caller-owned y copybooks
se generan desde la misma forma DDS; errores de STEP se propagan y no se capturan
como falso éxito. El objeto e imagen se construyeron con GnuCOBOL3.2 existente.
Los imports `cob_*` sin DT_NEEDED **no** significan imagen freestanding: necesitan
el libcob residente y callbacks/ops del host revisados.

`cobol_declaration` recibe testigos opacos y el Runtime **real ya vivo** y valida
su generación/hilo/closure. `into_cobol_scope` conecta ese build, los OBJID exactos,
STEP y ScopedReviews con el dueño Runtime retenido, sin init/tidy/map/ejecución.
Si falla preflight devuelve `CobolScopeFailure` con el Runtime al caller para
conservar su ownership y permitir un cierre explícito apropiado; no lo recrea ni
hace cleanup automático. libcob/NODELETE y coordinación de todos sus usuarios
siguen siendo obligaciones del host, no garantías por compartir ABI C.

Este camino está escrito y compilado; **no ejecutado** aquí: no se inicializó
Runtime ni se fabricó una generación para declarar un objeto COBOL. La evidencia
D07ES de fixtures no se reasigna al nuevo build LP1RUN/LP1COUNT. Antes de admitir
esta variante falta revisar el cierre libcob/host específico y calificar esa
composición con un dueño real en la etapa permitida.

## Revisión técnica de estos builds

Se examinaron fuentes propias, headers/shims generados por productores existentes,
contratos y la construcción en staging exclusivo. `readelf -hW -dW -rW -Ws` y
los inspectores del proyecto cubren ELF/símbolos/relocaciones/needed, no sólo hashes:

- C: ELF64 DYN x86-64, cuatro exports SDK esperados (init/dispose/RUN/COUNT), sin
  DT_NEEDED ni relocaciones. Estado4bytes/alineación4; loops numéricos máximo5,
  contador limitado a32767, buffers de salida con capacidad comprobada. El host
  debe proporcionar punteros válidos, alineación, no aliasing y lifetime correctos;
  matching de firma no vuelve seguro un puntero arbitrario. No sandbox C.
- RPG: emisión propia/bridge ABI3 con límites, estado por instancia y unwind
  boundary existentes. Dependencias residentes capturadas **sin dlopen ni /proc**,
  sólo nombres explícitos y sus dependencias: ld-linux-x86-64.so.2, libc.so.6 y
  libgcc_s.so.1. En este ensayo sus paths son `/usr/lib/x86_64-linux-gnu/` y SHA256
  exactos constan en reviewed-rpg-runtime.json. Se verificaron SONAME, cierre,
  origen GNU existente y compatibilidad con las importaciones producidas; el
  testigo exige que permanezcan residentes/inmutables en ese proceso.
- COBOL: fuente/copybooks/contrato y ELF inspeccionados; falta la revisión y
  calificación específicas de la composición viva descrita arriba. No se emite
  aquí Approval COBOL para el nuevo build ni se inicializa libcob para obtenerla.

Las aprobaciones C/RPG del ensayo aislado se emiten explícitamente tras esa
revisión en el test host para esos builds, usando la API unsafe original con
obligaciones documentadas. No son una autorización serializada reutilizable ni
un permiso para cargar otro archivo. El factory de producción sólo **recibe**
esos testigos; sus validaciones de integridad no sustituyen la revisión.
Los módulos GNU existentes no se redistribuyen ni se declaran auditados formalmente
por un digest. Otra plataforma/proceso/build exige su evidencia y revisión.

## Calificación y mínimo siguiente

Once pruebas PASS (seis nuevas y cinco regresiones del canal compartido).
Se ejecutó el STEP de producción mediante Registry/Binder/Scope y Session reales,
con driver SQL finito explícitamente sintético: consulta, COMMIT/ROLLBACK compartidos,
error de modo sin envío, incertidumbre sticky y ausencia de copy-out/replay/cleanup.
Se construyeron e inspeccionaron los tres lenguajes; el factory C/RPG sólo produjo
metadata y provider sin estados nativos. No se ejecutaron sus RUN/COUNT nativos.

| Frente | Estado |
| --- | --- |
| STEP/contratos/fuentes/configs | Fuera de fixtures, code path de producción, pins capturados y firma común |
| C/RPG build/review/factory/programas | Construidos/inspeccionados, revisión y constructor calificados en aislamiento; no imagen ejecutada ni root instalado |
| COBOL build y constructor de scope | Build propio inspeccionado y unión de código compilada; runtime/closure/generación y ejecución no calificados para este build |
| Admisión | Separada, explícita y probada sólo en metadata de catálogo privado; no admisión instalada |
| SDK/Db2/plataforma | Driver/SDK/hash/términos/API y aceptación Db2 pendientes; GNU no acredita Alpine/musl/ARM64 |
| Sistema instalado | Provisión/bootstrap y dataset/SQL/PF-LF/pantallas/locks/reinicio/ISO/full aún pendientes; F09 permanece detenido |

El mínimo siguiente ya no es extraer STEP de tests ni agregar otro wrapper.
Para C/RPG corresponde la provisión revisada del namespace real y, cuando se
permita, calificar ejecución aislada de estas imágenes concretas antes de
aceptación instalada. Para COBOL el paso exacto pendiente es un dueño
`cobol::Runtime::initialize` con ops libcob existentes revisadas, declaración de
su generación y `into_cobol_scope`; **no se ejecuta** bajo la restricción actual.
Nada de esto autoriza activar serve_connection/Worker/CALL, motores reales,
espera humana, F09, cambiar seguridad/credenciales, descargar SDK o aceptar
licencias. SLS/TIMI excluidos y Code for IBM i/TN5250 futuros, sin cambio de alcance.

## Reproducir la calificación aislada

Con las herramientas existentes y el artefacto exacto del frontend RPG:

```sh
cargo test -p l400 --lib --offline --locked --features native-service-resource-cobol-image-tests own_services::preliminary::tests:: -- --test-threads=1
cargo test -p l400 --lib --offline --locked host::tests::shared_channel:: -- --test-threads=1
```

La primera prueba de construcción exige RUSTC, COBC y
L400_RESOURCE_RPG_FRONTEND explícitos, el sysroot/include/config GnuCOBOL existente,
y un target/TMPDIR privados. Seleccionar el rlib del frontend desde el evento
compiler-artifact de Cargo y comprobar su digest antes de usarlo; no elegir un
archivo por orden de glob ni descargar una herramienta. La feature sólo hace
visible esa prueba de artefactos: el filtro evita ejecutar otras pruebas nativas.
El test no llama Image::open, Runtime::initialize o start/provision. El segundo
comando usa exclusivamente los cinco casos finitos del canal compartido. Los
comandos y ambiente exactos están en la evidencia local de D07EV. Sin la feature,
las cinco unidades de contrato/STEP no requieren toolchains nativos externos.
