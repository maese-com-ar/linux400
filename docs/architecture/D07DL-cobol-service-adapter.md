# D07DL — procedimientos de servicio GnuCOBOL y lifecycle explícito

Actualización D07DN: [consumidor RPG local DCL-PR](D07DN-rpg-service-client.md) implementado para el subconjunto escalar. Las referencias históricas a imports ausentes no incluyen ese nuevo perfil; drivers/comandos/loader siguen pendientes.

Actualización D07DM: [productor de procedimientos RPG local y consumidor C](D07DM-rpg-service-adapter.md) implementados; las menciones históricas a RPG pendiente no incluyen ese nuevo subconjunto. Imports DCL-PR, modos/comandos SRVPGM y loader siguen ausentes.

24/10/2026, R08/R09/F07. Continúa [D07DK](D07DK-c-service-adapter.md): productor y
consumidor **GnuCOBOL nativos** sobre firmas/binder A3/E2, sin sustituirlos por un
main/global RPG o sólo otro wrapper. Runtime, copybooks, shims, estado y errores
se ejecutan en el proceso de pruebas con herramientas ya disponibles en Cloud.
No ABI IBM/ILE general, instalación, carga de código del catálogo o Worker/CALL.

## Perfil implementado y fuentes

El contrato funcional es local, mismo host/compiler/libcob compatible y ASCII:
VALUE inmutable, COPY_OUT, COPY_IN_OUT, retorno void o scalar; DECIMAL canónico
exacto, INT16, IND y CHAR. El adaptador inicial limita CHAR a255bytes porque
reutiliza el parser/modelo de registros existente; CHAR256–4096 se rechaza,
no se trunca ni se declara cubierto por el perfil C más amplio.

Se leyó el manual oficial **instalado GnuCOBOL**, nodo `Main C program` de
`/workspace/.linux400-env/sysroot/usr/share/info/gnucobol.info.gz`, y los prototipos
`cob_is_initialized`, `cob_init`, `cob_tidy` de `libcob/common.h`. El manual exige
init antes de módulos y permite secuencias explícitas init/módulos/tidy repetidas.
Los hashes de esas fuentes y versiones reales quedan en el recibo. No se infiere
thread-safety general: el perfil local adopta un propietario de proceso/hilo y
coordina todos sus usuarios. No consulta otra URL denegada ni instala software.

Los módulos registrados deben seguir los shims generados, declarar su identidad
nativa explícita y usar `IS INITIAL` con estado persistente sólo en el record
prestado. En el fixture una variable de WORKING-STORAGE devuelve1 en cada entrada,
mientras COUNT/TOTAL del record sobreviven: comportamiento observado del compilador
instalado, no promesa sobre globals ocultos de COBOL arbitrario. ENTRY/recursión,
módulos externos no coordinados, contextos SQL y referencias vivas no se aceptan
como implementados por esta calificación.

## Generador, records y productor

`FrameLayout` reutiliza `RecordBinding`/L400TXT1 y sus generadores C/COBOL. Mantiene
un draft CHAR por formal/retorno, IDs P0…Pn y RESULT en orden declarado; el tipo
real se valida contra Export antes de ejecutar y antes de aceptar resultados.
Esto permite COPY_OUT inicialmente ausente sin confundirlo con NULL SQL.

El frame contiene la **firma completa L400EXPORT1** en un prefijo versionado,
seguida del record existente. No basta coincidir en tamaño, offset o hash: otro
modo/tipo/símbolo/versión/contexto se rechaza aunque tenga el mismo layout físico.
El prefijo de copia COBOL lleva constantes hex exactas; los records anidados usan
niveles válidos 05/10/15. Frames y estado≤65536bytes, estado≤32campos. Se conservan
los límites previos de descriptor/argumentos y registro de providers.

`FrameLayout::sources` produce linkage/frame, storage, paragraphs y shim C estático:

- FRAME-INIT escribe el contrato y utiliza INIT de L400TXT1.
- GET/SET existentes manipulan drafts propios; CALL pasa por referencia un campo
  POINTER del host, el frame y una longitud BINARY-LONG UNSIGNED.
- El shim del productor compara la firma completa del Call C, crea el frame,
  toma snapshots de entradas y llama el símbolo COBOL **declarado explícitamente**
  con records BY REFERENCE. No deduce mangling de nombres o descubre bibliotecas.
- Rechaza cambios del prefijo/record y del parámetro VALUE original; sólo obtiene
  COPY_OUT/COPY_IN_OUT y retorno. La validación scalar y metadatos usa el adaptador
  C real de D07DK. Un fallo posterior no revierte el estado ya modificado.

`StateLayout` usa un record tipado existente con iniciales explícitos y válidos.
La factory incorpora ese record y los module keys en los bytes de receta del
artefacto asociado, además del payload del productor. Cambiar estado inicial/
esquema o mapa de módulos cambia la imagen fijada para E2. No se usa el digest
como atestación del código o concesión de autoridad.

Cada instancia es dueña de su buffer de estado; el header C sólo presta data/length
al shim durante la llamada. Se comprueban pointer/length originales y el record
tipado antes/después, sin seguir un puntero alterado. Estado corrupto queda
inutilizable para nuevas entradas, conservado para reclamación explícita; no se
reconstruye, migra o restaura silenciosamente. Ese chequeo de memoria/records no
es una recuperación de historial ni otra vía F09.

## Propietario de libcob

`Runtime::initialize(RuntimeOps)` es una acción **explícita del host**, unsafe
porque requiere ops de la misma libcob y coordinación de todos sus usuarios.
No es llamada por una firma, factory, entrada o Drop. Rechaza una libcob ya
inicializada por alguien externo; no la adopta ni la termina.

El Runtime es !Send/!Sync; factories guardan una referencia interna al propietario,
no una credencial. Instancias/calls comprueban generación/hilo/estado activo. Hay
un único scope gestionado de proceso, máximo1024instancias y32módulos anidados.
Módulos distintos del mismo hilo pueden anidarse (consumidor→proveedor); el mismo
module key activo se rechaza Busy para evitar reentrada no soportada. El host debe
declarar keys correctos: no se inspecciona código arbitrario para probarlo.

Close inicia drenaje y rechaza nuevas entradas. Busy mantiene la propiedad hasta
que terminen llamadas y el host disponga todas las instancias devueltas por
reclaim/close de jobs. Retirar una instancia del Manager no equivale a disponerla:
si el host aún conserva su handle de estado, sigue bloqueando tidy.

Sólo con cero instancias/calls se llama cob_tidy; deben coincidir rc0 y flag de
inicialización0. Después puede abrirse **otro scope explícito**, con generación
nueva; factories/handles viejos no lo adoptan. Código nativo/libcob permanecen
ligados durante toda la vida del proceso: no dlclose/unload/cob_cancel/cob_stop_run.

Drop sólo cambia contadores/estado Rust, sin llamadas C/SQL/RPC/commit/rollback.
Init/tidy fallidos, mutex inutilizable o abandono no provocan compensación,
reintento o reinicialización implícitos: el scope queda cerrado/inutilizable o en
cuarentena. No se ensayan fallos de proceso/panic/señales para aparentar recovery.
Este perfil no coordina mágicamente otros usuarios de libcob ajenos al contrato.

## Consumidor, autoridad y copy-out

`with_host` presta un descriptor sólo durante la llamada del host y sólo para un
Owner/job/procedimiento/frame compatibles. `l400_service_cobol_call_v1` es el shim
BY REFERENCE: no crea Session/identidad, busca endpoints, inicia libcob o concede
grants. Punteros y spans válidos/disjuntos/alineados, mismo hilo y ausencia de
retención/unwind siguen siendo precondiciones unsafe; no es sandbox de COBOL.

El callback toma snapshot del frame, valida contrato y entradas scalars y delega
al binder real. Tras Reply forma un frame completo nuevo y usa **Manager::accept**
para revisar de nuevo NSS/owner/autoridad/imagen/cierre justo antes de copiar todo
el frame. Error deja todos sus bytes intactos. VALUE no se copia desde el callee.

A3 bloquea entrada y entrega tras revocación observada, sin interrupción nativa ni
reversión de efectos previos/SQL/archivos o de una entrega ya aceptada. Contexto
sigue siendo `none`; errores C locales de D07DK, sin CPF inventados o estado FFI
global. Runtime cerrado/inutilizable se rechaza, no reproduce la llamada.

## Circuito nativo y evidencia

La feature explícita `native-service-cobol-tests` compila con GnuCOBOL ya existente
los tres programas del fixture, con Wall/Wextra/Werror y objetos PIC. Shims C
generados y objetos COBOL se ligan estáticamente al binario ordinario de unit
tests, usando la libcob existente. Se inspeccionan objetos/símbolos, inputs de
construcción y headers/copybooks exactos; no se ejecutan main ELF de producto.
El build default no incorpora ni inicializa ese runtime nativo.

| Operación ejecutada | Resultado observado |
| --- | --- |
| COBE2CLIENT→shim→binder→COBE2POST/READ | Dos sumas0.01 sobre9007199254740992.03 devuelven `.04`, `.05`, COUNT1/2 y nota uppercase; READ ve `.05` |
| Local frente a E2 | LOCAL de WORKING-STORAGE vuelve a1 por entrada IS INITIAL; el record COUNT/TOTAL conserva estado privado |
| Segundo job | Mismos módulos, otra instancia: COUNT2/total`.05`, sin compartir el estado del primero |
| Contrato/número inválidos | Status2/3, frame completo intacto y sin entrada al procedimiento |
| Revocación tras el efecto | El proveedor actualiza COUNT3/`.06` y revoca metadata lógica del objeto sintético; status6, frame intacto; READ autorizado ve`.06` |
| VALUE modificado por el proveedor | Status5, frame intacto; COUNT4/`.07` permanece, READ ve`.07`; no rollback ficticio |
| Drenaje y disposición | Close Busy no llama tidy mientras sobreviven instancias, incluso ya retiradas del job; nuevas llamadas rechazadas sin copy-out |
| Segundo ciclo explícito | tidy deja flag0; init nuevo, registro viejo rechazado y otra instancia empieza de cero, COUNT2/`.05`; tidy final flag0 |

La traza JSON del recibo contiene esos valores obtenidos de las instancias reales.
No son resultados simulados por un MemoryProvider. Se ejecuta **1escenario nativo
COBOL compuesto**; otros tests nuevos cubren frame/estado/generación y **2modelos
sintéticos de lifecycle** (thread/reentrada/drenaje y runtime externo). Esos modelos
no sustituyen las dos secuencias reales de init/tidy.

PASS focalizado:6pruebas nuevas +39regresiones previas =45;2generadores ignored
(pasos explícitos de preparación, no tests de producto). Perfil default, Clippy
estricto de biblioteca, TUI/formato/diff y recuperación de código por separado.
Los primeros gates estrictos detectaron nivel de record, terminadores y tamaños
numéricos del fuente y un if colapsable; se corrigieron sin bajar warnings.

Se conserva el aviso real **`program compiled against libxml 212 using older 209`**
de libcob. XML no se ejecutó ni se valida; no se sustituyen bibliotecas del host
para ocultarlo. No se atribuye a cuota ni invalida por inferencia el circuito
numérico probado. Alcance calificado: GNU/x86_64 y GnuCOBOL/libcob disponibles;
no ARM64/musl, multiUID/kernel, instalación/ISO/full o ABI IBM general.

```sh
# Con las rutas explícitas a las herramientas/libcob ya configuradas:
cargo test --offline --locked -p l400 --lib --features native-service-cobol-tests \
  service::activation:: -- --test-threads=1
```

Regenerar snapshots sólo deliberadamente, en un directorio privado ya creado con
L400_SERVICE_COBOL_GENERATE, ejecutando el generador ignored por nombre exacto.
Comparar/copiar antes de construir el fixture; el build no reescribe fuentes.

## Pendientes exactos

- **RPG de servicio:** generar exports reales de procedimientos y thunks formales
  C, con parámetros/retornos y E2; no renombrar main/global API o perder aliases
  vivos. No añadido en este bloque.
- **Herramientas/comandos:** modos *SRVPGM de c400c/cob400c y su registro/empaquetado
  automáticos, CRTSRVPGM/directorios de enlace y provisión de artefactos nativos
  aceptados siguen ausentes. El productor COBOL calificado es la API + compilación
  estática explícita, no un comando instalado completo.
- **Loader/integración:** loader operacional, Session/Worker/CALL/lifecycle
  instalados y contextos SQL/referencia ampliados siguen sin completar. F09 no se
  toca ni se reemplaza con otro dispatcher.
- Db2/SDK, pools físicos y aceptación real mantienen sus insumos/exclusiones.
  SLS/TIMI fuera; TN5250 y Code for IBM i futuros. Sin nuevos accesos, credenciales,
  software/seguridad del host, merge/tags/Actions o despliegue.
