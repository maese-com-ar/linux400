# D04 — Servicio de datos

Estado: integración PostgreSQL disponible mediante configuración explícita. G02 y G06 permanecen abiertos.

Decisión vigente: [D04D](D04D-db2-optional.md) mantiene PostgreSQL y deja Db2
Community como posibilidad futura, sin migración/desacople en curso y sin
afirmar incompatibilidad absoluta con ARM64.

R07/F06, metadata54: [observación administrativa](D04A-journal-observation.md)
con `L400DSPJRN`, limitada a metadata confirmada de PF permanente y autoridad
actual `*ALL`. No cambia RLS de SQL ni implementa receivers o recuperación.

El [incremento D04B](D04B-journal-receivers.md), metadata55/catalog7, añade
receivers sellados de eventos, consulta por ID y retención manual autenticada.
Conserva el journal de origen y sus transacciones; rotación activa, retención de
origen, *JRN/*JRNRCV, replay y backup/restore consistentes siguen pendientes.

[D04C](D04C-postgresql-backup.md) implementa el subconjunto PostgreSQL: snapshot
único bajo actividad, checksums/inventario y restore en base vacía aislada,
seguido de reapertura del runtime y reconstrucción de autoridades. Su dominio
de identidad sigue siendo el mismo namespace/boot/NSS; no acredita checkpoint
coordinado con filesystem o servicios ni recuperación por replay.

## Arquitectura

El servicio de ejecución utiliza una conexión PostgreSQL por job. SQL y las operaciones por registro comparten tablas, bloqueos y transacciones. Una conexión administrativa separada mantiene el catálogo y ejecuta DDL; los comandos SQL del usuario nunca utilizan esa conexión.

Cada UID tiene un rol de autoridades sin acceso de inicio de sesión. Cada job recibe un rol exclusivo que hereda sus permisos, sin facultad de asumir el rol padre. Los objetos de QTEMP se conceden exclusivamente al rol del job. La conexión local requiere un archivo de configuración privado, propiedad del servicio. El socket de PostgreSQL debe quedar accesible únicamente al servicio y al administrador de la base.

Esta separación utiliza las [opciones de membresía de PostgreSQL](https://www.postgresql.org/docs/18/sql-grant.html). Las vistas SQL operan con los permisos del invocador mediante [security_invoker](https://www.postgresql.org/docs/18/sql-createview.html).

## Contrato disponible

| Elemento | Comportamiento |
| --- | --- |
| PF | Tabla tipada, miembros independientes y RRN asignado por el servidor. Las claves admiten duplicados; `UNIQUE(*YES)` exige unicidad por miembro. |
| LF | Vista del PF e índice mantenido por PostgreSQL en la misma transacción. Las claves admiten duplicados. |
| Cursores | Lectura secuencial y por clave compuesta, posicionamiento, duplicados, miembro fijo y actualización con bloqueo. Contrato en [Acceso por registro](D04-record-cursors.md). |
| Campos | Texto de longitud variable, enteros de 64 bits y decimal exacto de hasta 63 dígitos. Los valores nativos se transfieren como texto, sin coma flotante; NULL se distingue de texto vacío. |
| DDS | Definiciones iniciales PF/LF con campos anulables, claves y fuente persistida; consulta DSPFFD. Alcance en [DDS](D07-dds.md). |
| Campos temporales | DATE, TIME y TIMESTAMP sin zona, con rangos persistentes y texto nativo estable. Contrato en [Campos temporales](D04-temporal-fields.md). |
| Decimales | Precisión y escala declaradas. PostgreSQL aplica su redondeo NUMERIC; se rechazan NaN y valores fuera de rango. El formato decimal externo de los lenguajes continúa pendiente. |
| SQL | Sintaxis PostgreSQL; nombres `biblioteca.archivo`. Las vistas de archivo exponen el primer miembro. Los demás miembros se seleccionan mediante las operaciones por registro. |
| DSPFD, DSPDBR | Atributos, acceso, formatos, miembros y dependencias autorizadas. Contrato en [Descripción de archivos](D04-file-descriptions.md). |
| CHKOBJINT | Verificación lógica de catálogo, tabla, vista, índices, triggers, miembros y RRN en una instantánea de sólo lectura. No repara. |
| CPYOBJ | Instantánea confirmada de PF, con estructura y miembros; datos opcionales. LF conserva su PF base. Publicación transaccional con identidad y propietario nuevos. |
| Transacciones | `STRCMTCTL`, `COMMIT`, `ROLLBACK` y control transaccional SQL. Los cambios de catálogo requieren que no exista una transacción activa. |
| Journal | Imágenes anterior y posterior, operación, miembro, RRN, transacción y rol de sesión. El journal se confirma o revierte con los datos. La consulta ordinaria muestra las entradas de la sesión SQL actual. |
| Bloqueos | Bloqueos de escritura y lectura con actualización. Tiempo inicial de espera de lock: 2 segundos. |
| Límites | Solicitudes al motor: 30 segundos, independientemente de `statement_timeout`. Resultados: 1.000 filas y 512 KiB de contenido acumulado. El exceso termina la conexión de datos. |
| Terminación | Cerrar el job desconecta su sesión de PostgreSQL y revierte su transacción pendiente. El rol, el esquema y los objetos ya confirmados de QTEMP quedan retenidos y aislados después del cierre y del reinicio. |

La [política de retención](../plan/retainonly-reimplementation-20261110.md) impide deducir que el cierre del cliente autoriza el borrado físico. La acumulación de roles y objetos consume recursos. El sondeo de COBOL verifica que el backend anterior terminó y conserva la identidad del archivo y su importe exacto. Comprueba además que otro job no puede abrir ese archivo ni consultar el esquema anterior, incluso tras reiniciar el servicio y PostgreSQL.

El límite de salida se aplica durante la lectura del resultado. No constituye un límite estricto de memoria: el driver puede recibir una fila grande antes de comprobarla. Los errores de timeout o exceso de salida no autorizan a repetir escrituras automáticamente; una operación en autocommit puede haber terminado antes del error de entrega.

El catálogo PostgreSQL contiene por ahora sólo PF/LF. La consulta común con objetos xattr y las operaciones de PF/LF se describen en [D01](D01-object-catalog.md); la identidad general permanece pendiente. Las autoridades de archivos permanentes por propietario, usuario, grupo y público se aplican al acceso SQL y por registro; su contrato y límites constan en [D03](D03-data-authorities.md). La unificación con el catálogo general permanece pendiente.

## Configuración y uso

El archivo de conexión contiene una cadena PostgreSQL con socket Unix, base y usuario administrativo explícitos. Debe tener permisos `0600`. La base debe estar dedicada a Linux/400.

```sh
l400-runtime --root /l400 --socket /run/l400/runtime.sock \
  --database-config /etc/l400/database.conf
l400-session --socket /run/l400/runtime.sock
```

Ejemplo dentro de una sesión persistente:

```text
CRTPF FILE(QGPL/SALDOS) FIELDS(ID:CHAR:12,SALDO:DEC:15:2) KEY(ID) UNIQUE(*YES)
STRCMTCTL
WRTPFM FILE(QGPL/SALDOS) VALUES('{"ID":"A001","SALDO":"125.50"}')
STRSQL SELECT id,saldo FROM qgpl.saldos
COMMIT
```

`VALUES` es una extensión Linux/400 para el adaptador de registros. Los comandos disponibles son CRTPF, CRTLF, ADDPFM, WRTPFM, DSPPFM, DSPFFD, CLRPFM y los de control transaccional indicados. Los parámetros no implementados se rechazan. DTAQ sigue usando el backend existente y no participa en estas transacciones.

Sin `--database-config`, el servicio mantiene el backend sled. No hay selección automática por objeto ni migración implícita. La línea de comandos, SQL y DSPPFM de la TUI y el backend C de CL pueden usar el servicio mediante `L400_RUNTIME_SOCKET`. La adopción del resto de clientes y de batch sigue pendiente.

## Verificación

```sh
python3 scripts/test/test_database_architecture.py \
  --evidence output/validation/database-architecture.json
python3 scripts/test/test_runtime_database.py --clients --authorities --catalog --records --dds \
  --evidence output/validation/runtime-database.json
```

La evidencia registra los controles aprobados y la versión efectiva de PostgreSQL. La primera prueba verifica primitivas del motor. La segunda ejecuta el binario del servicio y clientes reales sobre una instancia PostgreSQL desechable, sin red ni puertos publicados. Comprueba acceso SQL/registro, decimales, miembros, claves duplicadas, transacciones entre archivos, journal, bloqueos, aislamiento de QTEMP, permisos SQL, límites y recuperación. Las imágenes de prueba se fijan por digest y la evidencia registra su versión efectiva.

Las pruebas de caída de procesos no equivalen a un corte de energía del almacenamiento. La suite no acredita aún rendimiento, autoridades completas, migración, compiladores ni instalación en VM.

## Pendientes de aceptación

- Catálogo tipado común, autoridades completas y migración verificada desde sled.
- DDS completo, ABI de registros y nulos de cada lenguaje, CCSID, ordenamiento y formatos externos.
- Rangos completos, paginación de vistas y límites por perfil; completar el alcance de comandos de archivos y overrides.
- Administración y retención de journal, respaldo consistente y restauración.
- Medición de carga, empaquetado y recuperación en la distribución instalada.
