# Construcción y pruebas

Los scripts de `build/` producen los componentes y medios de instalación. `runtime/` contiene instalación, sesión, migración y soporte. `test/` conserva las verificaciones de componentes e integración.

## Construcción de usuario

```sh
cargo build --locked --workspace --exclude l400-ebpf --lib --bins --examples
```

Los scripts funcionales comparten los artefactos de `target/debug`. Para utilizarlos sin nuevas construcciones, establecer `L400_TEST_PREBUILT=1`. La revisión fuente debe corresponder a los binarios utilizados.

`build/build_userspace.sh` construye y empaqueta todos los componentes en una invocación Cargo. El target predeterminado es `x86_64-unknown-linux-musl`. `ARTIFACT_PROFILE` admite `dev`, `degraded` y `full`; el último exige el bytecode eBPF.

## Auditoría de dependencias

Antes de trabajar en un componente, ejecutar desde la raíz con el canal
estable del proyecto y un destino nuevo.

```sh
python3 -B scripts/dev/audit_dependency_versions.py --check-locks --output target/dependencies.json
```

El control compara las declaraciones, hace una resolución en seco y
verifica cada versión y checksum de crates.io de los locks. Para cada
versión atrasada intenta la estable exacta en cada lock afectado, sin
escribirlo. En `registry_versions[].constraints` figuran el primer
consumidor y el rango que Cargo identifica en cada rechazo. Revisar
`requires_adaptation` incluso si el proceso sale con código cero.
`--require-latest` incluye los controles anteriores y devuelve error
también ante incompatibilidades confirmadas. Una falla de red, un paquete
retirado, un cambio compatible o un diagnóstico desconocido dan error
en ambos modos.

Añadir `--native-inputs` para el contenedor de desarrollo, las imágenes de
prueba, LLVM y bpf-linker. Se comparan los archivos publicados de ambas
arquitecturas, la versión estable de Rust, la imagen de Ubuntu y las
imágenes de PostgreSQL para Debian y Alpine. El control sólo consulta
metadatos. La descarga y la prueba de los binarios se hacen por separado.

Añadir `--berkeleydb` para el motor opcional y
`--alpine-cache "$L400_APK_CACHE" --media-tools` para el instalador,
las imágenes o el entorno nativo Alpine. `--media-tools` ya incluye
`--native-inputs`. Repetir al cambiar las entradas.
Conservar el informe junto a los resultados de las pruebas de cada
componente. Ver [dependencias](../docs/DEPENDENCIES.md).

Para revisar dos ISO, solicitar las tres opciones juntas con
`--check-locks`. Guardar por separado el SHA-256 del informe original
y la hora del sondeo. Pasar los dos directorios de evidencia y
`--dependency-audit "$DEPS" "$DEPS_SHA"` a la
[revisión del candidato](../docs/plan/gates/README.md). El revisor usa el
historial de Git y los archivos de trabajo para comprobar la identidad de
las entradas sin consultar de nuevo a los proveedores. Las versiones que
requieren adaptación quedan pendientes incluso con una resolución de
Cargo sin cambios.

## Berkeley DB opcional

La variante nativa de desarrollo requiere un SDK privado. Se conserva
sled como motor directo predeterminado y PostgreSQL en la instalación.
El archivo fuente debe coincidir con la [versión y el SHA-256](../docs/DEPENDENCIES.md).
Usar una ruta nueva para el SDK y ejecutar desde la raíz.

```sh
python3 -B scripts/dev/audit_dependency_versions.py --check-locks --berkeleydb --output target/dependencies.json
export L400_BDB_ROOT="$PWD/target/berkeleydb-$(cat libl400/berkeleydb.version)"
python3 -B scripts/build/berkeleydb_sdk.py --archive "$BDB_SOURCE" --destination "$L400_BDB_ROOT"
python3 -B scripts/test/qualify_berkeleydb.py
cargo clippy --locked -p l400 --features berkeleydb --all-targets -- -D warnings
```

Para repetir la lectura cruzada se agregan al verificador
`--legacy-include "$BDB53_INCLUDE" --legacy-library "$BDB53_LIBRARY"`
con la carpeta de db.h y el archivo de biblioteca 5.3.28. Se crea un
Btree temporal, se modifica una copia con el adaptador actual y se vuelve
a leer la copia con 5.3.28. No se requiere una base de usuario.

La prueba selecciona el motor por proceso. El Btree nativo admite
`PF_MEMBER`, índices y FIFO simple. La adición de otro miembro, la
recepción binaria con límite y las colas con clave requieren sled.
Una base abierta mantiene un bloqueo de archivo y comparte el árbol
entre accesos del mismo propietario. Exige Linux con `/proc/self/fd`.
No se admite que otro programa modifique el archivo en paralelo.

## Validación técnica

Para un sistema instalado usá el [ensayo de carga y el diagnóstico por ronda](../docs/architecture/installed-capacity.md#diagnóstico-por-ronda).
`test_installed_capacity.py` mide sobre un disco descartable.
`capacity_report.py` verifica las evidencias de esa ejecución y muestra
en JSON los picos de cada operación, las transacciones y los recursos.

```sh
cargo fmt --all --check
cargo clippy --workspace --exclude l400-ebpf --all-targets -- -D warnings
L400_RELEASE_GATE=dev-fast bash scripts/test/test_release_rc.sh
python3 -B scripts/test/test_runtime_toolchain.py --evidence-dir "$NEW_EVIDENCE"
L400_TEST_PREBUILT=1 RUN_BUILD_USERSPACE=0 ./scripts/test/test_release_rc.sh
```

`dev-fast` verifica los contratos de comandos, instalación y empaquetado.
Incluye las pruebas locales de pedidos, la recuperación de artefactos, la
selección de Cargo y las geometrías de terminal. Requiere Git, un compilador
C, readelf y ldd para la serie completa. La prueba de los programas de
pedidos compila bibliotecas temporales sobre transporte simulado. Los ensayos
instalados verifican por separado PostgreSQL y la aplicación real.
Ejecuta las pruebas Cargo del workspace, incluida la TUI, y los nueve
proyectos independientes con sus locks. Prueba `format_file` también con
`program-config`. Usa `umask 077` dentro de la prueba
para que el servicio pueda exigir permisos privados. Para correr un test
aislado se puede usar `(umask 077 && cargo test --locked -p l400 --lib)`.

Los reportes nativos de la suite requieren `cc`, binutils, GnuCOBOL y el
paquete de desarrollo de libcob. Si están extraídos fuera del sistema, usar
`L400_COBOL_ROOT="$COBOL_ROOT"` con la raíz que contiene `usr/bin/cobc`.
`test_workspace.py` obtiene las bibliotecas y los compiladores de los recibos
de Cargo. Copia cada entrada a un directorio privado, compara su SHA-256
antes y después de copiar y rechaza nombres ambiguos. Así una compilación
posterior puede reemplazar los archivos de Cargo mientras el ensayo sigue
usando su propia selección. Comprueba la identidad del tipo compartido entre
el runtime y el frontend RPG antes de ejecutar los reportes. La validación
instalada con musl se ejecuta por separado.

Para integrar permisos, trabajos, PTF, restauración y pedidos con un UID local,
usar Linux con pidfd, PostgreSQL 19 (también se prueba la restauración con 18)
y GnuCOBOL con estructura de paquetes Debian x86_64. El ensayo de trabajos
incluye la caída de un runtime descartable y la recuperación con `RCVJOB`. Los
binarios y la biblioteca deben provenir de la misma construcción. Cada ejecución
crea un directorio de evidencia y conserva los hashes de las entradas.

```sh
cargo build --locked --release -p l400 -p clc -p c400c -p cob400c -p l400-ptf-create --lib \
  --bin l400-runtime --bin l400-bootstrap --bin l400cmd --bin l400-pg-backup \
  --bin l400-order-entry-demo --bin l400-order-close-demo --bin l400-ptf-create \
  --bin c400c --bin clc --bin cob400c
scripts/test/test_integration_local.sh target/release "$PG_BIN" "$COBOL_ROOT" "$NEW_EVIDENCE"
```

Las verificaciones `userspace` y `all` ejecutan además los nueve
generadores de prueba y comprueban con `srv400c` los paquetes e imágenes
de C, COBOL, RPG y Rust. Para retener los cinco informes de una ejecución
independiente usá un directorio nuevo. Requiere el mismo entorno C y
GnuCOBOL que `test_workspace.py` y los locks del repositorio.

```sh
python3 -B scripts/test/qualify_service_tools.py --evidence-dir "$NEW_EVIDENCE"
```

El proceso elige los binarios identificados por Cargo en esta ejecución
y compila la biblioteca RPG para puentes con `panic=unwind`. Comprueba
las huellas de las herramientas y las 76 fuentes y cabeceras generadas.
Este ensayo de compilación e inspección termina antes de la activación.
Se prueba la ejecución de programas por separado con el servicio instalado.

Para comprobar también la ejecución nativa sobre Linux GNU, elegir un
directorio de evidencia nuevo. Se requiere el mismo GnuCOBOL para
compilar, enlazar y cargar los módulos.

```sh
L400_COBOL_ROOT="$COBOL_ROOT" python3 -B scripts/test/qualify_native_languages.py \
  --evidence-dir "$NEW_EVIDENCE"
```

El ensayo reúne las funciones opcionales de registros y de servicios de
`l400`. Compara el inventario de casos con el del build ordinario, prueba
los tres casos de SQL de `cob400c` y valida los seis perfiles de compilación.
Cada prueba corre en un proceso distinto. Las dos pruebas de cuarentena
COBOL conservan una referencia al runtime hasta que termina su proceso y
se ejecutan de forma individual con `--ignored --exact`. Otra incorporación
a esa lista requiere revisión. Los casos privados del conjunto ordinario
quedan fuera de esta selección.

Cada carpeta numerada conserva la salida y los recibos del caso. El
archivo `report.json` sólo se genera si todos los controles pasan y
las herramientas y paquetes conservan sus SHA-256. El proceso no
instala componentes ni habilita endpoints del servicio.

Para verificar [trabajos y recuperación ante cancelación de SQL](../docs/architecture/D05E-batch-postgresql-probe.md),
usar un directorio de evidencia nuevo y la imagen fijada de PostgreSQL
en Docker. La base y los objetos son privados de cada ensayo. El primero
usa el límite predeterminado de 30 segundos. El segundo configura 45 sólo
en el proceso de prueba y verifica las dos salidas posteriores a los 30
segundos. Para el tercero se requiere Linux con pidfd. Comprueba la caída
del runtime y la conciliación de una entrega en una cola de datos local.

```sh
cargo build --locked --release -p l400 -p os400-tui -p clc -p c400c -p cob400c \
  --lib --bins --example runtime_client_probe
mkdir -m 700 "$NEW_EVIDENCE"
python3 -B scripts/test/test_runtime_database.py --bin-dir target/release \
  --batch --evidence "$NEW_EVIDENCE/batch.json"
python3 -B scripts/test/test_runtime_database.py --bin-dir target/release \
  --batch --long-batch --evidence "$NEW_EVIDENCE/long.json"
python3 -B scripts/test/test_rcvjob_positive_local.py --bin-dir target/release \
  --evidence "$NEW_EVIDENCE/rcvjob.json"
```

Para ejercer además las pruebas de ciclo de vida SQL marcadas como
`ignored`, construir el binario de pruebas de la biblioteca y pasarlo al
contenedor descartable. Debe estar disponible localmente la imagen de
PostgreSQL 19.0 fijada por digest en el script. Se utiliza la cuenta
`postgres` del contenedor con sus grupos, sin red ni montajes del equipo.

```sh
set -o pipefail
libtest=$(cargo test --locked -p l400 --lib --no-run --message-format=json-render-diagnostics |
  python3 -c 'import json,sys
paths=[e["executable"] for e in map(json.loads,sys.stdin) if e.get("executable") and e["target"]["name"]=="l400"]
path,=paths
print(path)')
scripts/test/test_private_pg_lifetime.sh "$libtest"
```

En Linux x86_64 con Docker, Rust estable y Python 3.11 o posterior,
`scripts/test/test_private_pg_lifetime.sh --libpq` compila las pruebas
de `sql_session` con `postgres-libpq` y la biblioteca del mismo PostgreSQL
19 que las ejecuta. Requiere tener en caché la imagen Debian fijada
en el script y los crates del lock. Comprueba el cliente y los ejecutables
por SHA-256. El servidor privado usa sólo un socket interno. La ejecución
no instala libpq en el host ni lee un DSN de trabajo.

La integración requiere Docker, toolchain C, GnuCOBOL y artefactos preconstruidos. Las pruebas entre UID usan copias ejecutables descartables: no cambian los permisos del output de Cargo aunque el umask sea 077. La integración de autoridades PostgreSQL necesita que el proceso del servicio pueda distinguir por SO_PEERCRED los UID de los clientes Docker. Un sandbox que sólo mapea un UID no permite acreditar ese escenario; ejecutar esa prueba en el laboratorio cloud autorizado fuera de ese namespace, sin modificar sus mapas ni relajar autoridades. `--toolchain-bin-dir` permite utilizar una biblioteca nativa distinta de los binarios instrumentados; `--cobol-toolchain-root` selecciona una instalación local de GnuCOBOL. Los informes y registros se guardan en el directorio indicado con `--evidence-dir` (por defecto `output/validation/`).

Elegir un directorio de evidencia nuevo por ejecución. La suite de
compiladores comprueba todos los nombres de salida antes de iniciar la
primera etapa. Los cinco ejecutores y la prueba de autoridades en un solo
dominio escriben cada informe en modo exclusivo. Se rechazan enlaces,
colisiones con resultados anteriores y resúmenes con comprobaciones
bloqueadas. La [prueba entre UID](../docs/architecture/D02-runtime-service.md#evidencia)
exige el cierre del trabajo y aislamiento de los datos retenidos.
El escenario de [pedidos D11P](../docs/architecture/D11P-postgresql19.md)
comprueba también las rutas de sus reaperturas antes de ejecutar cambios.

Para medir cobertura, ejecutar las pruebas Rust mediante `cargo llvm-cov --no-report` con los mismos paquetes y compilar los ejemplos TUI bajo el entorno de `cargo llvm-cov show-env`. Después:

```sh
python3 scripts/test/test_runtime_toolchain.py \
  --bin-dir target/llvm-cov-target/debug \
  --toolchain-bin-dir target/debug \
  --evidence-dir "$NEW_EVIDENCE" \
  --profile-dir target/llvm-cov-target
cargo llvm-cov report --json --summary-only \
  --output-path output/validation/coverage.json
```

La suite ejecuta compilación y CALL reales de CL/C/COBOL, PostgreSQL, autoridades entre UID, DDS y cursores. Las pruebas históricas de restauración por copia de archivos conservan su alcance; no certifican SAV/RST ni recuperación transaccional de PostgreSQL.

Para verificar envío DATAHEX y buffers binarios C/COBOL sobre DTAQ keyed con
herramientas ya disponibles:

```sh
python3 scripts/test/test_binary_data_queue_abi.py --bin-dir target/debug \
  --evidence output/validation/binary-queue-abi.json
```

`--cobol-toolchain-root` permite reutilizar un GnuCOBOL privado. La sonda usa el
UID actual, datos sintéticos, objetos con ID revisado y un reinicio real del
runtime; no instala herramientas. La matriz `test_authenticated_messages.py
--keyed-data-queues` añade las denegaciones/revocación con peers reales. El
accessor hexadecimal lee el resultado guardado, nunca repite el receive por un
buffer pequeño. FIFO binario consumidor y ABI CL general siguen pendientes;
ver [D05AI](../docs/architecture/D05AI-binary-queue-abi.md).

## Distribución

```sh
RUN_E2E_INSTALL=1 ./scripts/build/build_release_rc.sh
```

El pipeline produce userspace, rootfs, initramfs e ISO, y exige el smoke de instalación QEMU para un candidato de release. La evidencia se conserva en `output/rc-evidence/<VERSION>/`. `RUN_RC_GATE=0` genera un artefacto interno sin calificación de release.

Para calificar una RC se coteja el checkout limpio antes y después del
proceso. Se requieren también `RPG_TOOLCHAIN_PACKAGE`, `RPG_RUSTC_PATH`
y `L400_RPG_BUILD_RECEIPT` del candidato, y directorios de salida nuevos.

El instalador pide y confirma una clave propia de QSECOFR antes de particionar.
Para ensayar sólo una ISO ya construida se necesita un SHA-256 previamente
verificado y el commit del que provino. La prueba usa un disco virtual nuevo
sin red, instala, apaga, vuelve a iniciar desde disco dos veces y compara un
valor aleatorio de `QGPL/RCBOOT` a través de la sesión autenticada.

```sh
RUN_E2E_INSTALL=1 L400_RELEASE_GATE=install-qemu \
L400_RC_ISO_PATH="$ISO" L400_RC_ISO_SHA256="$SHA256" L400_RC_SOURCE_COMMIT="$COMMIT" \
L400_RC_EVIDENCE_DIR="$NEW_EVIDENCE" bash scripts/test/test_release_rc.sh
```

La construcción requiere kernel, herramientas de imagen y permisos adecuados. El perfil `full` requiere BPF LSM, BTF, cgroups v2 y xattrs persistentes; ZFS con `xattr=sa` es preferible. Un skip de host no acredita una prueba obligatoria.

El initramfs incluye un conjunto explícito de drivers de arranque y el cierre
de dependencias obtenido de los metadatos del kernel exacto, no todo el árbol
del host. Esto limita la memoria de descompresión del guest de 2 GiB. La prueba
de QEMU sólo califica ese hardware virtual; otros kernels, firmware y equipos
requieren sus propias verificaciones.

`test/test_ci_iso_install.py --iso <ISO> --work-dir <directorio-nuevo>
--source-commit <SHA40>` verifica el asistente actual sobre un qcow2 nuevo y
descartable de 16 GiB, y el arranque posterior sin ISO, con TCG/UEFI y sin red.
Nunca recibe un disco del host. No equivale al gate RC completo ni demuestra
recuperación de datos de usuario. La configuración opcional de una cuenta
externa está desactivada por defecto (`SETUP_MEGA_IO=0`); requiere opt-in
explícito y no forma parte de la instalación offline comprobada.

### Imagen de ejecución Docker, distinta de la ISO

Docker no arranca una ISO. `build/build_container.sh` empaqueta el rootfs Alpine
de la distribución como una imagen local `dev`/`degraded`. El `Dockerfile` de la
raíz sigue siendo el entorno de desarrollo, no esta imagen del producto.
El rootfs debe haber superado `l400_toolchain_check.py`; se vuelven a comprobar
sus hashes C/COBOL sobre el tar exacto consumido por Docker. `ROOTFS_ARCHIVE`
admite un tar numeric-owner exportado por el constructor, sin cambiar los
propietarios del rootfs original. No acepta `full`, no hace pull/login/push.

```sh
OUTPUT_DIR=/ruta/artefactos ROOTFS_ARCHIVE=/ruta/rootfs-validado.tar \
  CONTAINER_IMAGE=linux400:local-degraded ./scripts/build/build_container.sh
docker run -d --name l400 --pull=never --network=none \
  --ulimit nofile=65536:65536 linux400:local-degraded
docker exec -it -e L400_RUNTIME_SOCKET=/run/l400/runtime.sock l400 os400-tui
docker stop l400
```

Por defecto inicia el runtime autenticado y usa datos dentro del contenedor,
sin publicar puertos ni iniciar SSH. Son datos de desarrollo: eliminar el
contenedor los pierde. Las rutas montadas necesitan propietario y permisos
privados correctos de antemano; el launcher las rechaza antes del bootstrap y
no las corrige silenciosamente. No es aislamiento frente a un volumen hostil
con cambios concurrentes. El socket debe ser hijo directo de `L400_RUN_DIR`.
El límite de descriptores evita el escaneo previo a exec de Python bajo
contenedores con límites heredados de miles de millones de descriptores.

Se deben validar por separado el runtime real en Docker y el arranque de la
ISO con `test/test_ci_iso_boot.py`. Ese arranque live no acredita instalación,
persistencia ni los gates completos de un release candidate.

## Comprobación de acceso desde la ISO

En un checkout del medio, conservar fuera del directorio de prueba su
SHA-256 de referencia. La comprobación usa xorriso y la versión de
`unsquashfs` del [inventario de herramientas](../docs/DEPENDENCIES.md).

```sh
scripts/test/test_console_login_flow.sh --iso "$ISO" --iso-sha256 "$SHA256" --profile "$PROFILE"
```

La salida identifica la ISO, el SquashFS, el perfil y las dos consolas.
Se extraen los archivos de inicio en un directorio privado y se comprueban
los permisos y las rutas sin ejecutar código del medio. Se exige que el
primer arranque sea live, con instalación y rescate separados. La demo
PostgreSQL se ofrece sólo en dev y degraded. Un medio full que la ofrezca
falla este control. El instalador y el acceso con credencial
nueva se prueban al arrancar en QEMU. El control se ejecuta antes de ese
arranque en `install-qemu` y `all` con `RUN_E2E_INSTALL=1`.

Con `all` también se comprueban el arranque live normal en todos los
perfiles y la [demostración PostgreSQL](../docs/CONSOLE.md#demo-live-postgresql-aislada)
en dev y degraded. Para probarlos por separado usá directorios nuevos.
Se puede agregar `--accel kvm` para usar KVM local en lugar del TCG por
defecto. Obtené `ISO`, `SHA256` y `COMMIT` del mismo inventario de medios.

```sh
python3 -B scripts/test/test_ci_iso_boot.py --iso "$ISO" --iso-sha256 "$SHA256" \
  --source-commit "$COMMIT" --work-dir "$EVIDENCIA/live"
# Sólo en dev o degraded
python3 -B scripts/test/test_ci_iso_boot.py --iso "$ISO" --iso-sha256 "$SHA256" \
  --source-commit "$COMMIT" --work-dir "$EVIDENCIA/live-postgres" --postgres-demo
```

Para la [revisión del candidato](../docs/plan/gates/README.md) conservá
las carpetas `live` y, en degraded, `live-postgres` dentro del directorio
original de evidencias. Cada comprobación relee el registro de la sesión y
reconstruye las capturas sin arrancar una VM. El informe identifica las
huellas de los resúmenes y los registros. Las huellas permiten comparar
copias. Las comprobaciones de procedencia y las firmas se hacen aparte.

Para revisar sólo una carpeta ya preparada se usa
`scripts/test/test_console_login_flow.sh --rootfs "$ROOTFS_DIR"`.
Sin argumentos se usa `ROOTFS_DIR` o el directorio `rootfs-build` de
`OUTPUT_DIR`. Si falta este último se conserva el flujo de construcción
temporal con los requisitos de `build_alpine_base.sh`, incluidos los
permisos de construcción. La revisión de la carpeta no acredita el medio.

## Mantenimiento y recuperación

Para conservar artefactos de desarrollo detenidos sin repetir los archivos ya
respaldados, `dev/artifact_checkpoint.py` crea un incremento ZIP sobre un tar.gz
inmutable con `MANIFEST.json` y `artifacts/<ruta>`. El manifiesto enumera ruta,
bytes, modo y SHA256 de cada archivo. Se verifica el SHA externo de la base y el
contenido completo antes de reutilizarlo. El incremento conserva el inventario
final: los archivos iguales referencian la base; los nuevos o modificados se
comprimen completos; los retirados del inventario no se restauran.
`create --files-from seleccion.json` permite seleccionar rutas relativas exactas
desde un array JSON y omitir una copia raw intermedia. Sólo esos archivos forman
el inventario final; las rutas seleccionadas conservan la validación de enlaces.

```sh
python3 scripts/dev/artifact_checkpoint.py create \
  --source /ruta/snapshot-detenido --base /ruta/base.tar.gz \
  --base-sha256 "$BASE_SHA256" --output /ruta/increment.zip \
  --max-output-bytes 67108864
python3 scripts/dev/artifact_checkpoint.py restore \
  --base /ruta/base.tar.gz --base-sha256 "$BASE_SHA256" \
  --delta /ruta/increment.zip --delta-sha256 "$DELTA_SHA256" \
  --output /ruta/destino-nuevo
python3 scripts/test/test_artifact_checkpoint.py
```

Conservar la base exacta y ambos SHA fuera del destino restaurado: cada incremento
depende directamente de esa base, sin depender de incrementos anteriores. La
herramienta nunca elimina respaldos ni sobrescribe destinos. Rechaza enlaces,
miembros duplicados, rutas inseguras, corrupción y modos especiales. La reserva
predeterminada es 256 MiB; `--reserve-bytes` permite aumentarla. Un respaldo con
todos los archivos modificados puede costar tanto como uno completo. La creación
fallida no publica el ZIP; un restore interrumpido o fallido deja un directorio
nuevo incompleto y exige otro destino para repetirlo. El umask debe permitir los
modos solicitados; la herramienta no cambia permisos existentes. Los directorios
vacíos, propietarios, xattrs y fechas quedan fuera de este formato de desarrollo.
Sólo el resultado `verified: true` acredita la restauración completa. No usar
sobre archivos activos ni interpretar este flujo como backup del sistema instalado.

Antes de copiar datos, detener la actividad y establecer un procedimiento de consistencia para cada backend. La copia de `/l400` debe preservar xattrs; los datos PostgreSQL requieren además respaldo y recuperación de la base. No se debe restaurar el catálogo mientras el servicio permanece activo.

`l400-migrate`, `l400-upgrade-check` y `l400-support-report` proporcionan controles de metadata y plataforma. El downgrade de metadata no está soportado. La recuperación mediante backup y el mantenimiento firmado siguen sujetos a los contratos y pruebas del plan.

El instalador exige selección de destino y confirmación explícita antes de modificar discos. El medio incluye acceso de rescate mediante `l400.rescue=1`; la administración guiada de recuperación permanece pendiente.

## Capturas y cobertura de consola

`os400-tui/examples/classic_capture.rs` genera capturas completas y atributos de celda. `scripts/test/render_tui_capture.py` las convierte a PNG; requiere Pillow y una fuente monoespaciada.

Usar un directorio de destino nuevo para cada medición. El informe
recoge las rutas exactas de las pruebas que Cargo ejecutó, tanto en
`deps` como en la salida por unidad de compilación. Rechaza un registro
sin pruebas, binarios faltantes, perfiles sin líneas medidas y versiones
de LLVM distintas de la declarada por `rustc -vV`. Usar las herramientas
de la cadena activa o pasar `--llvm-bin` con el directorio que contiene
`llvm-profdata` y `llvm-cov`.

```bash
set -euo pipefail
umask 077
work=$(mktemp -d)
export CARGO_TARGET_DIR="$work/target" RUSTFLAGS="-C instrument-coverage"
export CARGO_INCREMENTAL=0 LLVM_PROFILE_FILE="$work/compile/%p-%m.profraw"
mkdir "$work/compile" "$work/profiles"
bin="$CARGO_TARGET_DIR/debug"
cargo build --locked -p os400-tui --bin os400-tui --example classic_capture \
    --example runtime_client_probe --example source_compilation_probe
cargo test --locked -p os400-tui --tests --lib --bins --no-run
export LLVM_PROFILE_FILE="$work/profiles/%p-%m.profraw"
cargo test --locked -p os400-tui --tests --lib --bins > "$work/test.log" 2>&1
"$bin/examples/classic_capture" "$work/screens"
python3 -B scripts/test/test_native_terminal.py --binary "$bin/os400-tui" \
    --evidence "$work/terminal.json"
python3 -B scripts/test/report_tui_coverage.py --terminal \
    --test-log "$work/test.log" --bin-dir "$bin" --profile-dir "$work/profiles" \
    --output "$work/coverage.json"
```

Para incluir los clientes reales, ejecutar antes de generar el informe
las pruebas de servicio con las dos sondas instrumentadas, junto a los
binarios del servicio que correspondan a esa revisión. Usar
`--toolchain-bin-dir` con las bibliotecas y compiladores sin instrumentar
y conservar el directorio de perfiles. La lista de objetos indica qué
archivos se usaron al calcular la cobertura. Sólo los registros de
ejecución acreditan cada recorrido. `coverage-inputs.json` conserva las
huellas de los binarios, del registro de pruebas, de los perfiles, de los datos combinados
y del informe.

La sonda `test_compiler_identity.py` incluye batch autenticado sobre los mismos artefactos: programa permanente, cola retenida, UID real, desconexión de submitter, reinicio del daemon y log del ejecutor sin credenciales administrativas. Usa exclusivamente un contenedor descartable con fixtures controlados; no certifica el perfil full ni reemplaza la aceptación F05.


### Kernel identity domains in authority tests

`test_runtime_authority_domain.py` runs the shared PostgreSQL/filesystem authority
contract with real distinct UID1, UID1001 and UID65534 in the runtime's container.
`test_runtime_unmapped_peer.py` verifies rejection before session creation in the
actual restricted Cloud receiver; it returns77 when that mapping is unavailable.
Both require prebuilt userspace artifacts and cached Docker images. Neither pulls
images, changes host mappings or qualifies an installed/full system. The main
PostgreSQL driver explicitly reports partial/exit2 when its cross-namespace peer
matrix cannot be certified, while retaining owner-only migration/data checks.
See [peer namespace admission](../docs/architecture/peer-namespace-admission.md).

### Committed PostgreSQL journal metadata

`test_runtime_database.py --journal` verifies committed observations, rollback,
bounded pages, late commits at earlier allocation sequences, dropped actor roles,
corrupt metadata rejection and runtime restart. Add `--journal` to
`test_runtime_authority_domain.py` for real cross-UID USE/CHANGE/ALL, active
revocation and restart tests. These use cached images and synthetic data only.
`L400DSPJRN FILE(QGPL/PF) FROMSEQ(1) MAXENT(128)` requires current PF `*ALL`;
images, receivers, retention, replay and recovery checkpoints remain outside this
increment. See [D04A](../docs/architecture/D04A-journal-observation.md).

Add `--journal-receivers` together with `--journal` to either PostgreSQL driver
to test sealed event copies and manual retention. The host driver exercises a
real v6 -> v7 migration, exact internal image copies, pending writers, duplicate
names, stale deletion IDs, caps, atomic capture failure, rename/copy/deletion,
runtime restart and disposable database crash. With `--call`, actual C/CL programs
exercise the shared ABI. The same-domain driver checks distinct kernel UIDs,
current authority/revocation and SQL table isolation. Source-journal purge,
automatic retention, replay and consistent backup remain unimplemented;
see [D04B](../docs/architecture/D04B-journal-receivers.md).

### Quiescent spool/writer component backup

Spool/writer quiescent component backup is available separately through
`l400-spool-backup capture|verify|restore`. It requires a stopped runtime,
reconciled/stopped writers, an explicitly reviewed SHA256, unchanged identity
domain and independently restored matching OUTQ/library catalog. Restore only
publishes a fresh `.spool`, preserves logical history and never starts writers.
External output effects and other runtime stores are outside this package;
see [D05AS](../docs/architecture/D05AS-quiescent-spool-backup.md).

### PostgreSQL component backup

`l400-pg-backup` captures the entire configured database using an exported
repeatable-read snapshot and a matching PostgreSQL18 `pg_dump`. It writes a
private, versioned, checksum-protected package without replacing existing output.
`restore` accepts an existing empty isolated database and verifies its schema,
table contents and sequence safety before reporting success. It does not create
databases, users, roles/password backups, filesystem checkpoints or replay.

```sh
mkdir -m700 /private/path/backups
l400-pg-backup capture --config /private/source.conf \
  --output /private/path/backups/snapshot --pg-dump /path/to/pg_dump
l400-pg-backup verify --input /private/path/backups/snapshot
l400-pg-backup restore --config /private/empty-target.conf \
  --input /private/path/backups/snapshot --pg-restore /path/to/pg_restore
```

The package/config must remain private. This first format requires the same
live Unix namespace/boot, UID/GID maps and unchanged NSS observations. Library
xattrs and other filesystem state must be supplied separately; startup removes
stale QTEMP and creates fresh sessions from current authority. A target failing
final validation remains unqualified and must stay isolated for inspection.
See [D04C](../docs/architecture/D04C-postgresql-backup.md).

`test_runtime_authority_domain.py --journal --journal-receivers --postgres-backup`
tests actual pg_dump/pg_restore with a pending cross-file transaction, archive
corruption, identity mismatch, occupied/live targets, private files, fresh runtime
sessions, actual distinct UIDs and authority reconstruction. PostgreSQL tools
and their musl loader/libraries are copied from the cached test image into a
private fixture and executed directly, without installing host packages or
changing host loaders/security. Synthetic packets are preserved with checksums.
These results qualify the PostgreSQL component, not an installed system backup.

### Concurrencia y cierre de ORDAPP en el sistema de la ISO

Con Docker local, xorriso, unsquashfs y GNU tar, como usuario sin privilegios,
probar una ISO propia de perfil degradado con PostgreSQL 19 y SDK completo.
Usar el SHA-256 guardado durante su construcción.

```sh
python3 -B scripts/test/test_installed_orders.py \
    --iso "$ISO" --iso-sha256 "$ISO_SHA256" --evidence-dir "$EVIDENCE"
```

El ensayo extrae la raíz del medio, usa un contenedor temporal sin red y crea
dos cuentas locales. Captura ambos jobs bloqueados en PostgreSQL, verifica
precios, saldos, duplicados y revocación en plena transacción. Retiene la cola,
reinicia PostgreSQL y el servicio, ejecuta el cierre batch, simula la pérdida
del número de spool en la tabla de recibos y comprueba la recuperación sin
otra salida. Repite el arranque de ambos servicios. No conecta impresoras.
El último paso usa el reporte paginado de ORDAPP con el writer sintético.
La prueba comprueba identidad, contenido, permisos y retención frente a una
entrega incierta. El marcador se crea de forma exclusiva dentro del invitado
de ensayo y se retira al finalizar. El ensayo requiere una raíz limpia.
El contenedor usa el kernel anfitrión. La instalación, el arranque del disco
y la persistencia en la VM se comprueban con `test_ci_iso_install.py`.

Para ejecutar el mismo cierre con un solo UID y un SDK de desarrollo se usa
`test_order_search_local.py --scenario lifecycle` desde la integración local.
