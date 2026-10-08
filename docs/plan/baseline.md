# Base de implementación

Fecha de revisión: 2026-10-03. Alcance: árbol de trabajo local, incluidos cambios anteriores a esta ejecución. La revisión conserva el alcance completo del plan. Ningún gate se considera aceptado por esta nota.

Estado de reanudación y resultado vigente: [Punto de reanudación](resume.md). Las secciones siguientes conservan evidencia histórica; sus cifras corresponden a cada revisión.

## Inventario

| Familia | Base reutilizable | Trabajo pendiente para aceptación |
| --- | --- | --- |
| R01 Consola | TUI, menús, prompts, editor y pantallas administrativas. | Contrato de navegación, sesiones remotas, ayuda contextual y pruebas de familiaridad con operadores. |
| R02 Objetos | Catálogo con xattrs, bibliotecas, miembros y resolución de nombres. | Identidad por biblioteca/nombre/tipo, QTEMP por job, dependencias y atomicidad entre catálogo y contenido. |
| R03 Seguridad | Autoridades, manifest, auditoría y programa eBPF. | Completar la adopción del servicio autenticado, perfiles ligados a cuentas, autoridades especiales y calificación del acceso Linux directo. |
| R04 Comandos | Metadata, dispatcher y gramática compartida por CLI, compilador y TUI. | Contrato completo de parámetros y mensajes; unificar todas las rutas de ejecución. |
| R05 Jobs | Lanzador batch, cgroups y vistas del estado. | Scheduler persistente, colas y subsistemas efectivos, transiciones verificadas y recuperación. |
| R06 Mensajes | DTAQ y mensajes básicos. | Mensajes con respuesta, data areas, espera interrumpible y semántica multiproceso. |
| R07 Datos | PF/LF sobre sled; adaptador PostgreSQL opcional con SQL/registro común, tipos exactos, locks y journal transaccional. | Catálogo y autoridades comunes, DDS, ABI de registros, cursores, migración y recuperación instalada. |
| R08 Desarrollo | C/CL, miembros fuente, editor y compilación básica. | Listados estructurados, referencias, depuración y servicio de compilación uniforme. |
| R09 Lenguajes | Frontends C/CL y adaptación inicial de GnuCOBOL con llamadas C y resultados del runtime. | RPG, adaptación completa de archivos COBOL, SQL embebido y contexto de llamada entre programas. |
| R10 Archivos externos | Pantallas administrativas y spool básico. | DSPF/PRTF definidos por programas, subfiles, validaciones y teclas. |
| R11 Salidas | Spool y output queues iniciales. | Writers efectivos, retención, autorización y recuperación. |
| R12 Operación | Vistas de sistema y scripts de soporte. | Administración completa desde comandos/menús y apagado coordinado. |
| R13 Respaldo | Prototipos y smoke de copia de archivos. | SAV/RST reales con consistencia, validación y restauración selectiva en otra VM. |
| R14 Mantenimiento | Creación, servidor y aplicación inicial de PTF. | Firma, prechecks, transacción de instalación, migraciones y reversión verificable. |
| R15 Distribución | Rootfs Alpine, kernel, initramfs, ISO e instalador. | Credenciales iniciales, arranque/persistencia/rescate, perfiles y calificación del artefacto final. |

## Correcciones incorporadas a la base

- Gramática CL común con rechazo de parámetros duplicados, errores de delimitación y protección de valores literales al serializar campos.
- Propagación del estado de error al código de salida de `l400cmd`; estado CPF local al hilo.
- Escritura atómica de estado con sincronización de archivo y directorio; nombres de sesión sin colisiones por sustitución de caracteres.
- Identidad del proceso obtenida del sistema operativo. `L400_USER` y `L400_GROUPS` no acreditan identidad ni pertenencia.
- Validación de componentes de nombres, creación sin truncar objetos existentes y conservación del dueño al recatalogar.
- Ejecución efectiva inicial de DSPOBJAUT, GRTOBJAUT, RVKOBJAUT y CHKOBJAUT. El UID de cuenta usa un atributo distinto del dueño del perfil.
- Diez adaptadores reales de PF/LF/miembros/DTAQ sobre el backend existente, con errores explícitos para capacidades pendientes. `RCVDTAQ` admite `WAIT(0)`; espera entre procesos y transacciones conjuntas siguen pendientes.
- Comprobación de permisos también en operaciones PF y DTAQ, incluidos handles abiertos antes de revocar autoridad. La eliminación de un mensaje se sincroniza antes de confirmar su recepción.
- SBMJOB usa el nombre de cola del catálogo, obtiene la identidad del sistema y rechaza cambios de usuario no autenticados. El proceso hijo conserva la responsabilidad de actualizar su estado.
- Prototipo de servicio autenticado con contexto propio por conexión, QTEMP privado, espera de DTAQ entre procesos y recuperación de sesiones temporales. Nueve verificaciones adicionales probaron separación entre UID dentro de un contenedor; véase [D02](../architecture/D02-runtime-service.md).
- Adaptador PostgreSQL conectado al servicio: conexión y rol por job, aislamiento de QTEMP entre sesiones del mismo UID, PF/LF tipados, miembros, journal y transacciones compartidas. Véase [D04](../architecture/D04-data-engine.md).
- Revisión del parser SQL heredado para evitar accesos fuera de rango al recibir Unicode, entradas cortas y delimitadores incorrectos.
- Clientes persistentes para la línea de comandos, SQL y DSPPFM de la TUI, API C y backend C de CL. El fallo de transporte no reconecta ni reenvía peticiones. Los errores CPF sin manejar detienen los programas CL.
- Autoridades PF/LF por usuario, grupo y público, con permisos SQL efectivos, auditoría y revocación de conexiones activas. Migración transaccional del catálogo de versión 1 a 2.
- Consulta común de objetos xattr y PF/LF, integrada con las pantallas de bibliotecas, objetos, detalle y autoridades. Texto, rename y eliminación PF/LF transaccionales, con identidad estable, dependencias y auditoría; el journal confirmado se conserva al eliminar un archivo permanente.
- Creación de bibliotecas, metadata, autoridades y operaciones de objetos xattr mediante intenciones recuperables. Identidad persistente para objetos nuevos, control de uso activo y recuperación antes de aceptar comandos. El alcance por tipo consta en D10.
- CPYOBJ integrado con la TUI: copia PF/LF transaccional, miembros y datos opcionales; copia recuperable de programas/comandos xattr. Destino con identidad nueva, propietario autenticado y autoridades privadas. Verificación de consistencia, RRN, restricciones, colisiones, permisos y reinicio.
- CHKOBJINT desde servicio y detalle TUI: revisión lógica de PF/LF, bibliotecas y contenido con manifest, sin modificar el objeto. Pruebas con fallas provocadas comprueban catálogo/tabla, vistas, acceso SQL, triggers, índices, restricciones, miembros y RRN. No certifica almacenamiento físico ni los tipos aún sin verificador.
- Autoridades de grupo xattr vinculadas a GID y separadas de usuarios homónimos. Formato 3 con metadata tipada, proyección y actualización recuperable; precedencia y persistencia verificadas con UID reales. La TUI concede ambos tipos y revoca grupos por GID en xattrs y PostgreSQL. Aplicación eBPF pendiente.
- Construcción conjunta de componentes de usuario y reutilización de binarios en los scripts funcionales.

Estas correcciones no completan R02, R03 ni R04: subsisten APIs directas, evaluación parcial de autoridades y estados que requieren un servicio dueño de los datos.

## Verificación disponible

El comando de referencia para la suite de usuario es:

```sh
cargo fmt --all --check
cargo clippy --workspace --exclude l400-ebpf --all-targets -- -D warnings
cargo test --workspace --exclude l400-ebpf --no-fail-fast -- --test-threads=1
```

La suite conjunta instrumentada aprobó 253 pruebas después de integrar autoridades de grupo xattr. La prueba real del servicio con PostgreSQL, C, CL y pantallas de TUI aprobó 114 controles; la regresión entre UID mantuvo sus nueve controles aprobados. Clippy no produjo advertencias. El perfil eBPF, ZFS, la instalación y la aceptación de operadores no están incluidos en este resultado. Las pruebas TUI existentes combinan renderizado y ejecutores simulados; no sustituyen los escenarios integrados A01–A11.

La prueba D04 aprobó 14 verificaciones de primitivas PostgreSQL; sus límites constan en [D04](../architecture/D04-data-engine.md). La cobertura medida, incluyendo la ejecución instrumentada del servicio con PostgreSQL, es 58,4% de líneas según el informe LLVM del workspace de usuario. La verificación de integridad alcanza 94,8% en PostgreSQL y 88,0% en el servicio. La copia PostgreSQL mantiene 96,6%, persistencia xattr 80,2% y catálogo común 88,6%. El evaluador de autoridades alcanza 88,9% y su pantalla TUI 72,7%. La medición es de líneas; no acredita cobertura de ramas ni aceptación funcional completa. El dispatcher FFI y la autenticación TUI conservan cobertura baja; el porcentaje global no se considera suficiente para aceptación de la distribución.

La revisión anterior aprobó nueve scripts funcionales: núcleo de objetos, objetos PF/LF/DTAQ, toolchain C/CL, workload, datos administrativos con batch/spool, modos del loader, soporte, copia/restauración de archivos y actualización de metadata. El smoke de restauración utiliza copia de archivos y no acredita los comandos SAV/RST. La evidencia está en `output/validation/`.

```sh
cargo llvm-cov --workspace --exclude l400-ebpf --no-fail-fast \
  --no-report -- --test-threads=1
PYTHONDONTWRITEBYTECODE=1 \
LLVM_PROFILE_FILE="$PWD/target/llvm-cov-target/linux400-%p-%8m.profraw" \
  python3 scripts/test/test_runtime_database.py \
  --bin-dir target/llvm-cov-target/debug \
  --evidence output/validation/runtime-database.json
cargo llvm-cov report --json --summary-only \
  --output-path output/validation/coverage.json
```

La prueba ampliada requiere construir el ejemplo `runtime_client_probe` y ejecutar `test_runtime_database.py --clients --authorities --catalog`. Para instrumentar el ejemplo se utiliza el entorno de `cargo llvm-cov show-env`; `--toolchain-bin-dir target/debug` mantiene los programas C/CL enlazados con la biblioteca nativa. La evidencia consolidada se encuentra en `runtime-groups-summary.json`.

Los scripts funcionales comparten `scripts/test/common.sh`: compilan una vez el conjunto de ejecutables y ejemplos y exportan `L400_TEST_PREBUILT=1` a sus hijos. Esa variable exige que los artefactos ya existan; no certifica por sí sola su revisión fuente.

## Riesgos que condicionan el orden de construcción

1. Congelar identidad de objeto, sesión autenticada y catálogo antes de migrar todas las rutas.
2. Completar autoridades, formatos y ABI sobre el contrato SQL/registro común antes de ampliar lenguajes.
3. Sustituir hold/release descriptivos por control efectivo de procesos y colas.
4. Corregir operaciones de respaldo/PTF que no garantizan recuperación ni propagan todos los errores.
5. Calificar credenciales, privilegios y persistencia dentro de la distribución, antes de publicar la ISO.

La responsabilidad técnica de resolver estos riesgos corresponde a la ejecución del proyecto; la aceptación de familiaridad y operación requiere evidencia de usuarios de referencia. No se atribuye esa aceptación a pruebas unitarias.

## Política kernel v2.1 — evidencia adicional

La política de apertura, ejecución y atributos reservados fue cargada y probada en una VM KVM con kernel `7.0.0-22-generic`, BPF LSM y xattrs tmpfs. Pasaron 49 comprobaciones, incluidas autoridades, 65536 grupos suplementarios, ejecución, rechazo de cambios directos de metadata, cuenta de servicio, procesos duplicados, SIGTERM, SIGKILL y reinicio del loader. El resultado identifica kernel, loader, bytecode y sondas por SHA-256 en `output/validation/kernel-vm/result.json`.

La suite Rust instrumentada pasó 272 pruebas. También pasaron 114 comprobaciones de base de datos/clientes y nueve de identidad multiusuario. Formato y Clippy pasaron para userspace y eBPF, junto con la prueba de modos del loader. La cobertura global de líneas medida por LLVM fue 47,1%; el parser compartido alcanzó 87,4%, la relocación 98,3% y la lectura BTF 90,9%. La ejecución del kernel y del loader dentro de la VM no se incorpora a esos porcentajes. La cobertura global requiere ampliación antes de aceptar el gate de calidad.

El bytecode se construyó con `rustc 1.101.0-nightly (75a75c3e0 2026-09-26)` y `bpf-linker 0.10.2`. El enlace emitió advertencias de información de depuración y selección de LLVM; el artefacto resultante superó el verificador y las pruebas indicadas. Falta fijar y calificar la matriz de toolchain de la distribución.

Esta evidencia no acepta G04 ni el perfil `full`. Continúan pendientes los límites e integración descritos en [Política kernel](../architecture/kernel-policy.md), la instalación y el resto de capacidades del plan.

## Política kernel v2.2 — nombres de objetos

Se incorporaron controles de borrado, renombrado, reemplazo, intercambio de nombres y enlaces duros de objetos etiquetados. El loader resuelve ambas kfuncs de lectura de atributos, valida el contrato completo antes de modificar el ELF y obtiene `dentry.d_inode` del BTF del kernel.

Pasaron 274 pruebas Rust instrumentadas, 72 comprobaciones en VM KVM y 114 comprobaciones de base de datos y clientes. También pasaron formato, Clippy de userspace y eBPF, construcción del bytecode y modos del loader. La cobertura global de líneas fue 47,5%; el adaptador de relocación alcanzó 99,2% y el lector BTF 92,1%. La evidencia de esta ejecución queda en `output/validation/kernel-namespace-summary.json`.

El perfil continúa degradado. Quedan por proteger las inserciones mediante directorios padre y resolver la clasificación de inodes sin permiso nativo de lectura, además de las brechas previas. Esta ejecución no acepta G04, no acredita el perfil completo y no produce una ISO.

## Política kernel v2.3 — directorios padre

Se incorporó un registro por dispositivo e inode para controlar altas y movimientos en directorios catalogados. El registro se carga antes del attachment, se reserva antes de asignar una etiqueta y se libera tras retirarla correctamente. Los accesos CO-RE se compilaron con Clang 21 y se verificaron en el kernel de la VM.

Pasaron 275 pruebas Rust instrumentadas, 96 comprobaciones de kernel y 114 de base de datos y clientes. También pasaron formato, Clippy de userspace y eBPF, construcción de los artefactos y modos del loader. La cobertura global de líneas fue 47,6%; el módulo de carga del registro alcanzó 92,8%. La evidencia se encuentra en `output/validation/kernel-parents-summary.json`.

La carga exige un catálogo sin actividad concurrente. Permanecen abiertos el ciclo de vida de las marcas, su recolección tras eliminaciones físicas, la reutilización de inodes y la coordinación con el servicio. Estos límites, junto con las brechas anteriores, mantienen el perfil degradado. No se acepta G04 ni se genera una ISO con esta evidencia.

## Coordinación de carga y runtime — evidencia adicional

Runtime y loader comparten un bloqueo exclusivo por raíz de catálogo. El loader lo conserva durante el relevamiento y el attachment; el runtime lo mantiene durante toda su ejecución. La carga se rechaza si el catálogo está ocupado. El archivo se abre respecto del descriptor del directorio y se validan tipo, enlaces, permisos, propietario e identidad. Si lo crea un loader privilegiado, se asigna al propietario del catálogo.

Pasaron 278 pruebas Rust instrumentadas, 99 verificaciones en VM KVM, 114 comprobaciones de base de datos/clientes y nueve de identidad multiusuario. Se verificó la exclusión entre procesos reales, la liberación tras la carga y el acceso posterior desde UID 1001. Formato, Clippy de userspace, construcción conjunta y modos del loader pasaron. La cobertura global de líneas fue 46,9%; el módulo de bloqueo alcanzó 94,4%. La evidencia está en `output/validation/kernel-coordination-summary.json`.

Esta ejecución resuelve la exclusión de arranque entre los dos componentes. No califica escritores ajenos al protocolo, limpieza de marcas, reutilización de inodes, pérdida de enforcement durante la operación ni el perfil completo. Continúan abiertos los gates del plan y la generación de la ISO.

## Admisión del runtime con dependencia kernel

El runtime admite `--kernel-status` para vincular su operación con un reporte de root que identifique al loader vigente, la política, el UID de servicio y el dispositivo/inode del catálogo. Valida antes de recuperar datos y ejecutar solicitudes; el monitor cierra las conexiones y devuelve fallo cuando pierde la dependencia.

Pasaron 279 pruebas Rust, 111 verificaciones en VM, 114 comprobaciones de base de datos/clientes y nueve de identidad multiusuario. La VM comprobó el funcionamiento real bajo UID 0 y UID 1001, rechazo de otro catálogo o cuenta, reportes modificables o enlazados, cierre de una sesión establecida y rechazo de reinicio con estado obsoleto. Formato, Clippy de userspace, construcción conjunta y modos del loader pasaron. La cobertura global de líneas fue 46,9%; la ejecución dentro de la VM no se incluye en ese porcentaje. Evidencia: `output/validation/kernel-admission-summary.json`.

El control evita admitir trabajo nuevo con una dependencia inválida. No cancela atómicamente operaciones ya iniciadas ni certifica un límite de cierre para todos los handlers. La activación obligatoria desde el arranque de la distribución, el resto de brechas de seguridad y la ISO permanecen pendientes.

## Cancelación de esperas y consultas activas

La parada del servicio y la pérdida de su dependencia kernel configurada propagan una señal de cancelación a las sesiones. Las esperas DTAQ terminan sin retirar otro mensaje una vez observada la señal. Las consultas PostgreSQL se interrumpen sin reenvío; se cierran sus conexiones y se revierten las transacciones pendientes. Los efectos previamente confirmados no se deshacen.

Pasaron 282 pruebas Rust instrumentadas, 111 controles en VM, 117 comprobaciones de base de datos/clientes y nueve de identidad multiusuario. La VM verificó la pérdida real del loader durante una espera DTAQ bajo UID 1001. PostgreSQL verificó la parada durante dos consultas activas con timeout deshabilitado, cierre de backends y ausencia de sus inserciones pendientes después del reinicio. Formato, Clippy de userspace, construcción conjunta y modos del loader pasaron. La cobertura global de líneas fue 46,6%; requiere ampliación. Evidencia: `output/validation/kernel-cancellation-summary.json`.

La prueba SQL utiliza archivos separados para evitar que el bloqueo transaccional del asignador RRN impida iniciar la segunda consulta. No certifica un límite de cierre para operaciones de filesystem o administración interna, ni una cancelación atómica de todos los efectos. Continúan pendientes los demás requisitos del plan, el perfil completo y la ISO.

## COBOL y resultados del runtime

Se incorporó `cob400c` como adaptador de GnuCOBOL, con fuentes libres/fijas, copybooks, enlace con C y publicación de programas catalogados sin reemplazo de objetos existentes. La API de comandos ahora permite recuperar campos y diagnósticos mediante buffers de longitud explícita. COBOL y C comparten la conexión del proceso, QTEMP y transacciones; los decimales se intercambian como texto exacto.

Pasaron 285 pruebas Rust instrumentadas y 124 comprobaciones de base de datos/clientes, incluidas siete de COBOL. Se verificaron cálculo decimal, llamada a C, lectura de campos, NULL, buffer insuficiente, commit, rollback y limpieza al terminar. También se probaron formato fijo, diagnóstico de sintaxis y conservación de un objeto existente. Una ejecución adicional instrumentada repitió 43 controles del motor y COBOL; no se suman como controles independientes. Formato, Clippy, construcción de userspace y sintaxis de scripts pasaron.

La cobertura global de líneas fue 46,8%; `cob400c` alcanzó 84,4% y el módulo de resultados 88,0%. La evidencia identifica GnuCOBOL 3.2.0, paquetes, fuentes y artefactos en `output/validation/cobol-abi-summary.json`. [D07](../architecture/D07-languages-abi.md) documenta la interfaz y los pendientes: adaptación de archivos, SQL embebido, pantallas/reportes, desarrollo integrado, herencia de contexto y RPG. La integración inicial no cierra R09 ni G02. La distribución instalable continúa pendiente.

## Cursores de registros

El servicio PostgreSQL incorpora cursores privados por job, con miembro fijo, claves compuestas, prefijos, duplicados, NULL y posicionamiento secuencial. WRITE, UPDATE y DELETE comparten la transacción SQL; las modificaciones del registro leído comprueban transacción, bloqueo y versión de fila. La lectura por LF y DSPPFM ordena las claves numéricas antes de convertir sus valores a texto. El contrato está en [Acceso por registro](../architecture/D04-record-cursors.md).

Pasaron 285 pruebas Rust y 154 comprobaciones de integración, con formato, Clippy y construcción conjunta aprobados. Se verificaron un recorrido de 1.005 registros, lectura CHAIN desde COBOL, aislamiento entre jobs, permisos entre UID, revocación, límite de cursores, miembros, claves y rollback. También se comprobó que READE no salta claves distintas y que un rollback a savepoint no permite sobrescribir una modificación concurrente desde una lectura obsoleta.

La cobertura global de líneas fue 48,2%; el módulo de cursores alcanzó 96,1%. La evidencia está en `output/validation/record-cursors-summary.json`. Continúan pendientes lectura inversa, posición por RRN, DDS, adaptación automática de archivos de lenguajes, RPG y la calificación completa de datos y distribución. No se cierran G06, R09 ni la entrega de la ISO.

## Definiciones DDS de PF/LF

Se incorporó `l400-dds`, con análisis de posiciones fijas, campos de caracteres y decimales, nulabilidad, claves y archivos lógicos con PFILE. El servicio verifica la definición y publica fuente y estructura en una misma transacción. DSPFFD expone formato, campos y descripciones con control de autoridad. La copia conserva la fuente y la verificación de integridad detecta diferencias con el esquema. El catálogo versión 4 migra las versiones 1, 2 y 3 sin perder datos ni autoridades. Alcance: [DDS](../architecture/D07-dds.md).

Pasaron 289 pruebas Rust, 172 comprobaciones de integración y 51 casos del compilador sin servicio. Formato, Clippy, construcción de userspace y sintaxis de scripts pasaron. Se verificaron decimales exactos y NULL desde SQL y cursores, rechazo sin publicación, conservación de objetos existentes y persistencia tras reinicio. Los casos de límites detectaron y permitieron corregir la omisión de tabulaciones en líneas vacías. La cobertura de líneas del analizador DDS alcanzó 99,3%; la consulta de campos, 95,9%; el ejecutable del compilador, 92,3%. La cobertura global fue 47,8% y requiere ampliación. Evidencia: `output/validation/dds-summary.json`.

Permanecen pendientes miembros de fuente, compilación desde PDM/SEU, selección/omisión, formatos adicionales, DSPF/PRTF e integración completa de lenguajes. Esta evidencia no cierra G07 ni la calificación de la distribución. La ISO instalable continúa pendiente.

## Fuentes, PDM y SEU mediante el servicio

Se incorporaron CRTSRCPF, miembros SRC con tipo y descripción, consulta autorizada y guardado con revisión. PDM consulta bibliotecas y archivos mediante el catálogo del servicio; PDM y SEU mantienen el job autenticado para listar, editar y compilar DDS desde SRCFILE/SRCMBR. SEU conserva el buffer y permanece abierto si el guardado falla. La publicación utiliza el journal de catálogo y conserva la generación anterior hasta confirmar la nueva. El contrato figura en [Fuentes](../architecture/D07-source-members.md).

Pasaron 294 pruebas Rust, 180 controles de integración y 51 casos del compilador DDS. Formato, Clippy, construcción de userspace, sintaxis de scripts y control de stubs pasaron. Se verificaron permisos y revocación entre UID, revisión obsoleta, sustitución del miembro, enlaces, límites, QTEMP, recuperación de cada etapa del guardado y persistencia tras reinicio. Las pantallas reales comprobaron selección desde PDM, compilación PF, guardado concurrente y recarga; el servicio comprobó compilación PF/LF. También se corrigió la altura del área de mensajes de SEU y la conservación del código CPF en errores. Evidencia: `output/validation/source-members-summary.json`.

La cobertura del módulo de fuentes fue 91,1%; la cobertura global, 47,5%, requiere ampliación. Permanecen pendientes registros de fuente con secuencia/fecha, administración completa de miembros, compilación de los demás lenguajes mediante el servicio, listados, referencias y depuración. No se cierran R08, G07 ni la calificación de la distribución. La ISO continúa pendiente.

## Administración de miembros de fuente

Se incorporaron CPYSRCF, CHGPFM y RMVM sobre archivos SRC. La copia admite reemplazo o agregado, conserva o transfiere tipo y texto, y verifica revisiones opcionales de origen y destino. La eliminación exige autoridad `*ALL`; la modificación y el destino de copia requieren `*CHANGE`. Las extensiones CPYMBR, CHGMBRD y DLTMBR conservan sus contratos. PDM incorpora las opciones 3, 4 y 7 con confirmación, cancelación y revisión de la selección. Las operaciones utilizan el journal de catálogo y registran el comando ejecutado.

Pasaron 298 pruebas Rust, 183 controles de integración y 51 casos DDS. Formato, Clippy, construcción de userspace, sintaxis de scripts y control de stubs pasaron. Se verificaron copia exacta, agregado, metadata, colisiones, límites, revisiones obsoletas, permisos entre UID, persistencia y recuperación de cada etapa de una eliminación interrumpida. Las pantallas reales comprobaron las operaciones, su cancelación y el rechazo de una selección modificada por otro editor. Evidencia: `output/validation/member-lifecycle-summary.json`.

La cobertura del servicio de fuentes fue 92,3%; la cobertura global, 47,9%. El contrato disponible se limita a miembros SRC exactos. Permanecen pendientes las selecciones generales, otros tipos de miembros, registros de fuente con secuencia/fecha, integración de los demás compiladores y herramientas de desarrollo. R08, G07 y la distribución instalable continúan abiertos.

## Navegación de registros en ambas direcciones

La interfaz de cursores incorpora READP, READPE, SETGT y límites explícitos de inicio/final. CHAIN permite seleccionar un RRN exacto dentro del miembro de un PF; SETLL/SETGT por RRN operan sobre PF sin claves. La lectura inversa conserva el orden tipado, los duplicados, los valores nulos y los controles de autoridad, transacción y versión de fila. El contrato figura en [Acceso por registro](../architecture/D04-record-cursors.md).

Pasaron 298 pruebas Rust, 211 controles de integración y 51 casos DDS. Formato, Clippy, construcción de userspace, sintaxis de scripts y control de stubs pasaron. Se verificaron recorridos de 1.005 registros en ambas direcciones, límites inclusivos/exclusivos, cambios de dirección, miembros, LF, huecos por eliminación, permisos entre UID, bloqueos y rollback. READPE no omite claves intermedias ni bloquea un candidato que no coincide. Evidencia: `output/validation/record-navigation-summary.json`.

La cobertura del módulo de cursores fue 96,8%; la cobertura global, 47,9%. Permanecen pendientes claves declaradas descendentes, overrides e integración completa de archivos de lenguajes. Esta entrega no cierra G06 ni R09. La calificación de la distribución y la ISO instalable continúan pendientes.

## Claves de dirección mixta

DDS admite DESCEND por campo clave en PF/LF. El catálogo versión 5 conserva esa dirección; DSPFFD la expone y los índices, DSPPFM y cursores utilizan el mismo orden tipado. Los límites SETLL/SETGT y las lecturas en ambas direcciones respetan cada componente. CPYOBJ conserva direcciones y restricciones únicas; CHKOBJINT verifica concordancia entre fuente, metadata e índices.

Pasaron 298 pruebas Rust, 243 controles de integración y 57 casos DDS. Formato, Clippy, construcción de userspace, sintaxis de scripts y control de stubs pasaron. Se verificaron claves mixtas con duplicados y NULL, límites, copias PF/LF, unicidad, SQL con orden explícito, corrupción de dirección y persistencia tras reinicio. Las versiones 1 a 4 del catálogo migraron conservando datos y autoridades; el archivo con claves de versión 4 retuvo su orden ascendente. Evidencia: `output/validation/descending-keys-summary.json`.

La cobertura de DDS fue 99,3%; cursores, 96,8%; metadata de campos, 96,3%; copias, 95,6%. La cobertura global fue 48,0% y requiere ampliación. Continúan pendientes el resto de DDS, los adaptadores de lenguajes y los demás requisitos del plan. No se cierran G06, G07 ni la entrega de la ISO.

## Overrides de archivos por job

OVRDBF, DLTOVR y DSPOVR permiten registrar, retirar y consultar sustituciones de archivo y miembro con ámbito explícito de job. Las aperturas de cursores resuelven el destino con el contexto vigente y comprueban sus autoridades. Los cursores abiertos mantienen su vínculo; COMMIT y ROLLBACK no retiran overrides. El contrato figura en [Overrides de archivos](../architecture/D04-file-overrides.md).

Pasaron 298 pruebas Rust, 268 controles de integración y 57 casos DDS. Formato, Clippy, construcción de userspace, sintaxis de scripts y control de stubs pasaron. Se verificaron destino y miembro diferidos, lista de bibliotecas, QTEMP, posición inicial, reemplazo y eliminación, rollback, límites, aislamiento entre jobs, errores sin cambios y permisos entre UID. Un programa COBOL compilado abrió mediante override un archivo escrito por C en el mismo job. Evidencia: `output/validation/file-overrides-summary.json`.

La cobertura del módulo de overrides fue 94,4%; la cobertura global, 48,2%. Permanecen pendientes ámbitos de llamada y activation group, comprobación de formatos, miembros múltiples, opciones adicionales e integración automática de archivos de lenguajes. No se cierran G06, G07 ni la distribución instalable; la ISO continúa pendiente.

## Descripción y relaciones de archivos

DSPFD consulta atributos PF/LF, claves, formato DDS, miembros y recuentos; DSPDBR presenta accesos lógicos dependientes autorizados. Los recuentos utilizan la transacción del job. Las dependencias conservan su identidad ante renombres y excluyen QTEMP ajeno, incluso para jobs del mismo UID. El contrato figura en [Descripción de archivos](../architecture/D04-file-descriptions.md).

Pasaron 298 pruebas Rust, 294 controles de integración y 57 casos DDS. Formato, Clippy, construcción de userspace, sintaxis de scripts y control de stubs pasaron. Se verificaron miembros vacíos, huecos RRN, cambios pendientes y rollback, claves mixtas, copias, renombres, límites, permisos entre UID y persistencia tras reinicio. Evidencia: `output/validation/file-descriptions-summary.json`.

La cobertura del módulo de descripciones fue 95,6%; la cobertura global, 48,4%. El alcance se limita a PF/LF exactos y salida interactiva. Permanecen pendientes otros tipos de archivo, selecciones genéricas, impresión/OUTFILE y relaciones de formatos compartidos. G06 y la distribución instalable continúan abiertos; la ISO sigue pendiente.

## Campos de fecha, hora y timestamp

PF/LF incorporan DATE, TIME y TIMESTAMP mediante FIELDS y DDS L/T/Z. Los valores se almacenan con tipos temporales y restricciones de rango compartidas por SQL y acceso nativo. La salida por registros conserva su formato ante cambios de DateStyle y TimeZone; los cursores comparan valores tipados. CPYOBJ conserva restricciones y CHKOBJINT verifica tipos, precisión y límites. El catálogo versión 6 reconoce los nuevos tipos. Contrato: [Campos temporales](../architecture/D04-temporal-fields.md).

Pasaron 298 pruebas Rust, 310 controles de integración y 67 casos DDS. Formato, Clippy, construcción de userspace, sintaxis y control de stubs pasaron. Se verificaron límites, calendario, NULL, claves, microsegundos, rollback, copia, LF, restricciones SQL, detección de corrupción y persistencia tras reinicio. Las versiones 1 a 5 del catálogo migraron conservando datos y autoridades. Evidencia: `output/validation/temporal-fields-summary.json`.

La cobertura de líneas del módulo temporal fue 100%; DDS, 99,4%; global, 48,6%. Permanecen pendientes formatos externos adicionales, defaults DDS, zonas horarias y adaptación automática de registros de lenguajes. Esta evidencia no cierra G06/G07 ni la calificación de la distribución. La ISO instalable continúa pendiente.

## Compilación de miembros CL, C y COBOL

El servicio incorpora CRTPGM desde fuente C, CRTCLPGM y CRTCBLPGM con compiladores configurados por el administrador. PDM/SEU guardan, compilan y reemplazan programas mediante la misma sesión. La ejecución del compilador utiliza credenciales sin privilegios administrativos, entorno mínimo y límites de recursos; el servicio publica los bytes mediante el journal y conserva propietario y autoridades al reemplazar. Contrato: [Compilación de fuentes](../architecture/D07-source-compilation.md).

Pasaron 303 pruebas Rust, 310 controles de integración de datos, 24 controles de compilación, 7 controles de identidad del compilador y 67 casos DDS. Formato, Clippy, construcción de userspace, sintaxis y control de stubs pasaron. Se verificaron C, CL y COBOL reales, formatos COBOL libre/fijo, pantallas PDM/SEU, errores sin reemplazo, integridad, reinicio y separación de credenciales con un servicio root. Evidencia: `output/validation/source-compilation-summary.json`.

La cobertura del módulo de compilación fue 84,0%; la selección de compilador de PDM/SEU, 100%; global, 50,0%. Continúan pendientes CALL dentro del job, aislamiento completo del ejecutor, fuentes de inclusión, listados, dependencias, módulos/service programs, RPG y los demás requisitos del plan. No se cierran G07 ni la calificación de la distribución. La ISO instalable continúa pendiente.

## CALL y overrides por nivel

CALL entre CL, C y COBOL conserva el job, QTEMP, cursores y transacción. Los overrides se aplican desde el nivel actual hacia sus antecesores y finalmente el job; las entradas locales se retiran al retornar, incluso por error. Contratos: [CALL](../architecture/D07-program-calls.md) y [Overrides](../architecture/D04-file-overrides.md).

Pasaron formato, Clippy, 310 pruebas Rust, 445 verificaciones de integración real y nueve scripts funcionales con binarios reutilizados. La prueba DTAQ ajustada pasó diez repeticiones. Cobertura de líneas: global 51,2%; overrides 96,0%; CALL 83,7%; compilación 84,6%. Evidencia: `output/validation/program-calls-summary.json`.

Permanecen abiertos los requisitos completos del plan y la calificación de la distribución. La ISO final continúa pendiente.

## PDM/SEU, opciones múltiples y spool local — reanudación

PDM presenta todos los archivos SRC accesibles antes de abrir miembros. Conserva la selección por nombre y cancela la tanda si desaparece un miembro pendiente. SEU confirma el descarte, conserva el salto de línea final y reinicia Undo después de guardar o recargar. Spool local utiliza los atributos persistidos y el directorio prioritario de WRKSPLF; conserva la selección por ruta y permite opciones múltiples, confirmación de borrado y visor con recarga y paginación. Ayuda y teclas se adaptan a la operación activa. Las listas sin Opt muestran la fila seleccionada y el cursor.

Pasaron formato, Clippy de TUI, 142 pruebas de TUI y 155 verificaciones reales de runtime, clientes, catálogo y autoridades. Se revisaron capturas de PDM/SEU y spool en 80×24 y 132×27. Se agruparon cambios y sólo se reconstruyeron TUI y sus ejemplos, reutilizando runtime, biblioteca y toolchain. No se recalculó cobertura instrumentada. Evidencia: `output/validation/pdm-resume-summary.json` y `pdm-resume-display/`.

Este bloque no acredita spool en el servicio autenticado ni writers. Permanecen abiertas la generalización de opciones múltiples y ayuda a las demás listas, scheduling persistente, servicios F05 y el resto del plan. No se cierra ningún gate ni se genera la ISO final.

## Continuación Cloud: CI paralelo y listas de catálogo

El 2026-10-08 se retomó el rescate `335b45a` en la rama WIP, conservando la base anterior. Se reprodujo la carrera entre fixtures que cambiaban el entorno global de spool/SQL/PDM y se aisló cada escenario en un proceso propio. Se conservan aserciones, permisos y autenticación; la suite general sigue paralela. Pasaron sus 133 pruebas y cinco repeticiones con ocho hilos.

WRKLIB/WRKOBJ incorporan tandas por orden de fila, continuación al volver de pantallas, confirmación individual, cancelación del resto ante error o cambio de destino y ayuda por operación. Las 18 pruebas nuevas usan catálogo local real, incluyendo sustitución de objetos durante la confirmación y ambos formatos de pantalla. La suite userspace pasó 349 pruebas, build congelado, formato, Clippy y scanner de stubs. Pasaron además 24 controles de compilación autenticada CL/C/COBOL y 67 casos DDS.

Evidencia y siguiente pendiente: [checkpoint Cloud](resume.md). PostgreSQL/Docker y pruebas entre UID no se ejecutaron por timeout al descargar la imagen; tampoco se recalificaron kernel/ZFS, cobertura ni ISO. El push fue rechazado por permisos del proxy GitHub y la publicación/restauración Cloud sigue sin verificar. No se acepta ningún gate del plan.
