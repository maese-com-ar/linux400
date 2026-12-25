# D07EG — productor, paquete y CLI C del perfil3

Continúa D07EF hacia un artefacto nativo construible y verificable. Se implementa
un paquete de **módulo relocatable**, no un programa instalado o imagen cargable.
El compilador/inspector nunca carga ni ejecuta las entradas producidas.

## Contrato explícito

`compiler::service::resources::Config` usa config_version1, language `c`,
descriptor3, profile2/context `borrowed-resources-v1`, Requirements SQL/DSPF de
D07ED y el Plan de estado existente. Todo se valida antes de invocar compilador:
firmas/tipos/modos, target local, imports fijados por alias/referencia/OBJID/hash,
requisitos completos y tamaño/alineación. Un capability no es autoridad ni
resolución del catálogo. Cambios de motor, credenciales o conexiones no se infieren.

Los prefijos generados `res_export_N` y `res_import_N` corresponden al orden
explícito de exports/imports. Sus headers son los generadores ABI3 de D07EF, con
firma completa; el productor fuerza ese header y sus prototypes al compilar.
Captura el fuente regular acotado y copia el SDK propio existente a un directorio
privado nuevo. C11 con warnings como errores y `ld -r --require-defined` producen
un ELF ET_REL con todos los exports y callbacks INIT/DISPOSE del estado existente.
No hay nuevo SDK descargado, dependencia, herramienta, instalador o runtime.

El formato separado **L400CRPKG1** contiene descriptor, recipe/configuración
canónica, hashes de fuente, header contractual, SDK y módulo. El decoder comprueba
coherencia exacta, límites, JSON canónico y perfil ELF64 little-endian del target;
verifica tablas/strings y que cada símbolo prometido sea una función global fuerte,
definida en sección ejecutable y con rango válido. No es verificador ELF/ABI general,
prueba de memoria segura o de procedencia; los includes externos siguen siendo
responsabilidad del host que revisa el fuente. Un hash no autoriza ejecución.

`validate_against` compara el contrato completo esperado, incluidos requisitos,
pins y estado, sin buscar recursos o convertir diferencias en compatibilidad.
La inspección marca explícitamente resources_resolved, provenance_verified,
module_executed y runtime_activated como false.

## Flujo de desarrollo

```sh
srv400c resources check-config --config resource.json
srv400c resources compile --input own.c --config resource.json --output own.pkg
srv400c resources inspect --input own.pkg --config resource.json
```

La configuración es un JSON de `Config` completo, no una variante de la antigua
construction ABI2. La preparación reproducible del fixture propio genera uno
para el target actual y un fuente compilable que importa STEP:

```sh
L400_RESOURCE_CLI_FIXTURES=/tmp/own-resource-project \
  cargo test --offline --locked -p l400 --lib \
  compiler::service::resources::tests::prepare_resource_cli_sources -- --ignored --exact
srv400c resources compile --input /tmp/own-resource-project/own.c \
  --config /tmp/own-resource-project/config.json --output /tmp/own-resource.pkg
srv400c resources inspect --input /tmp/own-resource.pkg \
  --config /tmp/own-resource-project/config.json
```

El ejemplo se conserva en `libl400/src/compiler/service/resources/fixture.c`.
Usa los bindings auto-incluidos y callbacks de estado, pero sólo se compila en
esta tanda. STEP y SCREEN son referencias sintéticas declaradas, no servicios
instalados encontrados por el compilador. `check-config` no usa cc ni runtime.

La CLI publica sólo un archivo nuevo modo0600, sin xattrs de catálogo, con sync
antes de hard-link sin reemplazo y sync del padre. Un error anterior al envío
final no crea salida parcial; fallos posteriores al link informan que el archivo
existe y debe preservarse/inspeccionarse. Se conserva todo destino previo, incluso
links. Los temporales privados se retiran al terminar. Esto es publicación de
artefacto local, no catalogación/instalación.

## ABI2 y alcance de verificación

Los paquetes/CLI `borrowed` existentes permanecen separados. Se corrige una
omisión en sus validadores: descriptor2 ahora exige también profile1/context
borrowed-imports-v1; Profile2 vacío no puede etiquetarse como ABI2. Se conservan
los formatos, headers y productores válidos anteriores. El nuevo comando rechaza
paquetes ABI2; el anterior rechaza el nuevo paquete y configuraciones cruzadas.
No se inventa soporte perfil3 para COBOL/RPG/Rust ni se cambia su versión.

Las pruebas compilan y parcialmente enlazan fuente C real, decodifican el paquete,
alteran metadata/ELF, validan expectativas distintas y usan la CLI real. Cubren
callback/export ausente, firma C incorrecta, errores de compilación y conservación
de outputs/links; no sustituyen esas operaciones por respuestas prefabricadas.
Ningún módulo/imagen resultante se ejecuta. La aceptación runtime aislada de la
entrada C de D07EF conserva su evidencia anterior, sin repetirla aquí.

## Pendiente separado

Faltan imágenes/loaders perfil3, asociación de un paquete construido con el host
revisado, adaptadores COBOL/RPG y el registro del host con JobSession/Worker/CALL
instalados. Este paquete ET_REL no se registra como *PGM/SRVPGM aceptado ni como
loader; la CLI no tiene --run/--load/--install/--activate o --emit image.
Terminal humana, F09 y equivalentes siguen fuera; sus cinco archivos intactos.
Los hashes/capacidades no reemplazan controles A3/E2, procedencia o recursos reales.

Db2 se mantiene separado: candidato CLI12.1.5.0 aportado por el hilo coordinador,
hash/LI/LA/notices pendientes y adquisición inaccesible sin causa especificada.
No se reintentan sus rutas ni se atribuye login; no se descarga SDK ni se cambia
plataforma/motor. Compatibilidad x86 GNU no acredita Alpine/ARM. ISO/full/ARM64/
musl/XML y formato global siguen sin aprobar. SLS/TIMI excluidos y Code for IBM i/
TN5250 futuros diferidos. Ningún gate instalado se hereda de este paquete.

## Calificación de este incremento

PASS:5 pruebas Rust del paquete,2 de CLI (incluida una regresión anterior) y8
Python contra el ejecutable real:15 distintas/14 nuevas. El generador explícito
de datos del fixture no se cuenta como prueba funcional. Clippy estricto de
lib/bin/tests, formato focalizado y compilación del consumidor TUI pasan. El
formato global conserva su estado anterior no aprobado; no se repitió ni se
reformatearon ajenos. La suite TUI completa y los gates instalados no se ejecutaron.

Los primeros ensayos fallaron por prefijos generados reservados y por un include
`<stddef.h>` ausente en el fixture de regresión ABI2. Se corrigieron el prefijo
local y el fixture, sin debilitar namespaces ni contratos; la matriz final pasa.
No se repiten las60 pruebas nativas D07EF sin cambio de su runtime: su evidencia
pertenece a aquel cierre, no a un supuesto ensayo nuevo de este paquete.
