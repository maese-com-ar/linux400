# D07EL — COBOL fuente → objeto → imagen → recursos ABI3

Corte histórico: [D07EM](D07EM-resource-language-cli.md) completa posteriormente
los comandos CLI de recursos RPG/COBOL. Host instalado y aceptación siguen separados.

## Recorrido cerrado y lenguaje ejecutado

El productor compila `program.cob` con el GnuCOBOL3.2.0 ya disponible, junto a
copybooks y shims generados desde contratos completos. El objeto ET_REL contiene
RESRUN/RESCOUNT reales; se enlaza en una imagen ELF administrada con entradas
COBOL ABI3. El loader verifica la imagen, la mapea y llama a esos módulos. El
host no enlaza estáticamente el fixture COBOL ni simula sus resultados mediante
un wrapper C o un intérprete.

El fixture propio tiene programas `IS INITIAL`, estado enlazado explícito y
frames por referencia. RESRUN llama a un proveedor Rust de recursos fijado y
RESCOUNT consulta el estado privado. La fuente original suma1; una revisión
explícita suma20. Objetos/imágenes construidos desde esas fuentes devuelven
COUNT0→1 y0→20, y otro job empieza en0. Esto acredita el cuerpo compilado y el
estado por job/versión, no sólo frontend o inspección ELF.

Este contrato local admite scalars character con ancho<=255, decimal canónico,
int16 e indicador, modos Value/CopyInOut/CopyOut del modelo existente y registro
completo L400TXT1. No promete ABI/ILE IBM general, layout COMP-3 nativo entre
lenguajes, COBOL arbitrario ni SQL embebido directo dentro de estos módulos.
Sólo se admiten mediante Approval programas propios revisados IS INITIAL,
cooperativos, sin recursos ocultos ni uso del contexto fuera de la entrada.

## Tipos y ownership

`FrameLayout` genera la etiqueta explícita L400COBSVC3 y la firma completa.
`VersionedHost<3>` es distinto del Host2 existente; el header
`l400_service_cobol_resources_v1.h` declara ABI3 con callbacks tipados work,
enter/leave y call con frame completo. No se convierte un Host2 ni el host C de
spans en un host COBOL. Los adaptadores ABI1/2 conservan sus formatos/entradas.

La imagen incorpora sus funciones BY REFERENCE propias. FrameLayout comprueba
alias, firma, campos y longitud; copia argumentos antes de llamar al grafo y
codifica la respuesta completa antes de aceptar el frame. Value se conserva;
CopyInOut es snapshot/copy-out, no una dirección persistente del caller. El
copy-out externo sólo se publica tras validación y A3. No hay rollback de efectos
anteriores ni replay cuando se rechaza la respuesta.

El estado es un registro de bytes privado del job/versión, prestado sólo durante
la llamada. Los programas IS INITIAL reinician su working-storage; el estado
residente declarado pertenece al host. No globals compartidos como sustituto
silencioso, retención de buffers para llamadas posteriores ni acceso raw SQL/DDS.

## Productor, paquete e imagen

`compiler::service::resources::cobol` implementa Config1/language=cobol con
descriptor3/profile2, Requirements SQL/DSPF, state/initial records, módulos,
prefijos y asociación ordenada de imports. Genera copybooks, headers y shims,
compila COBOL y C, hace enlace parcial con símbolos requeridos y valida ELF,
hashes y representación canónica. Los formatos L400COBRPKG1/L400COBRIMAGE1 son
separados de los formatos C, RPG y COBOL ABI2.

La imagen fija paquete, módulo, Config completa, plan de estado y clausura
runtime. Dos pases de construcción finitos fijan metadata y exigen la misma
clausura. El recibo/hash no prueba procedencia: Approval sigue siendo unsafe y
exige revisión de fuente, shims/copybooks y salida de los compiladores. No carga
bytes arbitrarios del catálogo ni adopta un runtime externo.

## Loader, libcob y recursos compartidos

`image::resources::cobol` reutiliza Mapping/Resident/State y Core/Lease del
Runtime existente. Sólo se enlaza la libcob ya disponible; se verifica la
clausura residente y la identidad de cob_init/cob_tidy/cob_is_initialized antes
de mapear. No descarga, instalación, preload ni búsqueda para conseguir un
runtime faltante. La generación libcob forma parte del pin del artefacto.

El dueño inicializa libcob explícitamente. Cada estado retiene su Lease; cada
entrada valida estado y módulo, evita reentrada al mismo módulo y usa el mismo
thread propietario. Los registros se validan antes/después; daño de estado se
rechaza/quarantina sin reset ni compensación. Dispose/drain/tidy son explícitos;
Drop no invoca código extranjero. Una segunda generación propia real de libcob
vuelve a invocar la misma imagen y empieza con un estado nuevo, pin diferente.

El perfil administrado usa RTLD_NOW/LOCAL/NODELETE: close es **lógico**. Se retira
estado y se puede terminar el Runtime propio cuando ya no quedan leases; el
código mapeado permanece hasta la salida normal del proceso. No se promete
physical unload, interrupción de código nativo o aislamiento/sandbox C/COBOL.

Las importaciones fijadas usan el GraphContext que ya conserva recursos del
Scope. El proveedor Rust consume la misma Session<Synthetic> y DisplayLoan del
caller, con Budget compartido, identidad de job y A3/E2 existentes. No conexión,
credenciales, transacción automática al retornar o exclusividad artificial de
COMMIT en la raíz. El ensayo ejecuta BEGIN/COMMIT explícitos del caller.

## Evidencia y reproducción

8 casos nuevos ejecutan el recorrido real: CF17/CA12/cancelación, packed18 exacto
mayor que2^53, input-only/copy-out e indicador, jobs/versiones y cuerpo+20,
scopes ajenos, argumentos/budget, A3 tardío y SQL incierto capturado por el programa
sin salida parcial/replay, contratos/pins, reentrada de módulo, drain y dos
generaciones de Runtime. Otro caso verifica que construir objeto/imagen no
inicializa libcob. SQL es sintético; DSPF usa Exchange real con eventos finitos.

```sh
# Rutas a herramientas/runtime/configuración YA disponibles, no instalación.
export COBC=/ruta/existente/cobc
export L400_COBOL_LIBDIR=/ruta/existente/lib
export LD_LIBRARY_PATH="$L400_COBOL_LIBDIR"
export COB_CONFIG_DIR=/ruta/existente/gnucobol/config
export COB_CFLAGS=-I/ruta/existente/include
cargo test --offline --locked -p l400 --lib \
  --features native-service-resource-cobol-image-tests \
  service::activation::binder::image::resources::cobol::tests -- --test-threads=1
```

Calificación:58 pruebas distintas PASS,8 nuevas, regresiones COBOL ABI2/RPG/C ABI3,
recursos/paquetes/headers/frames, Clippy estricto con feature, formato focalizado
de13 archivos Rust y compilación TUI. Cuatro casos basales ignored no ejecutados:
uno de corrupción nativa deliberada y tres generadores de fixtures, no pruebas de
producto. No se suman compilaciones, generadores ni repeticiones al total.

La primera compilación detectó imports faltantes, corregidos antes del gate.
El primer constructor falló por COB_CONFIG_DIR apuntando a una ruta inexistente;
el wrapper se corrigió a la configuración del sysroot ya usada en D07DZ, sin
cambiar el host. Luego construcción PASS y primer ensayo nativo8/8PASS.
El aviso conocido «libxml212 usando209» aparece al inicializar libcob; no se
invocó XML ni se cambió ninguna biblioteca. XML sigue NOT_RUN.

## Frontera y código que falta

Sólo fuentes propias revisadas y roots temporales privados con objetos/xattrs
sintéticos. La Session local conserva database/interactive_log y gestores None.
No red/sockets/servidor, data::JobSession, Worker/CALL instalado, espera humana,
señales o caídas inducidas, historial/recuperación F09, replay, archivos personales,
credenciales nuevas, políticas o permisos del host. Cinco archivos F09 y ajenos
intactos; ningún ensayo denegado se reconstruye o reintenta.

Desarrollo todavía ausente:

- CLI de perfil3 RPG y COBOL: estos nuevos productores/paquetes/imágenes/loaders
  están expuestos por API Rust; `srv400c resources` continúa C-only.
- Host instalado: puente del JobSession autenticado al puerto SQL/Scope, provisión
  de Registry/manifiestos/configuración y registro/carga en ese circuito.
- Transporte terminal↔job, ownership/préstamo DSPF y cancelación en el servicio.

Esos son faltantes de código separados de NOT_RUN: aceptación instalada/Worker/
CALL/terminal humana, F09 y equivalentes, motor real/Db2, TUI completo, ISO/full/
ARM64/musl/XML. No aceptación de licencias, SDK o nuevas consultas Db2; hash y
terms/adquisición siguen pendientes. SLS/TIMI excluidos; Code for IBM i/TN5250
siguen como features futuras. Formato global no aprobado; reserva/base/cadena se
preservan y el nuevo respaldo es sólo un delta de código.
