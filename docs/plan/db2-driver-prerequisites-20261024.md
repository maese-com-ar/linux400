# Db2: contrato, dependencias disponibles y límite de esta revisión

Revisión de sólo lectura del24/10/2026, desde70ca0f0. D1 queda cerrado para
las interfaces actuales de [D04G](../architecture/D04G-shared-data-orchestration.md);
no se cambia esa frontera ni se añade un driver simulado. Db2 Community no
productivo sigue siendo objetivo pendiente.

## Fuentes oficiales revisadas

El [manifiesto de ibmdb/rust-ibm_db](https://github.com/ibmdb/rust-ibm_db/blob/main/Cargo.toml)
observado declara ibm_db1.0.8 y links=db2, con odbc-safe/odbc-sys y r2d2. Es un
candidato, no una dependencia adoptada, ni una afirmación de última versión o
SDK calificado. Se leyó main mediante documentación pública, sin fijar ni ejecutar
un checkout de tercero.

Su [build.rs](https://github.com/ibmdb/rust-ibm_db/blob/main/build.rs) busca lib bajo
IBM_DB_HOME (o el directorio actual) y enlaza db2 en sistemas no Windows. El
[README](https://github.com/ibmdb/rust-ibm_db) requiere el cliente IBM CLI y propone
setup para descargarlo. No se ejecutó setup ni sus instrucciones de instalación,
configuración persistente o conexión. La licencia del crate no acredita las
condiciones del cliente/servidor IBM ni autoriza su redistribución.

La lectura completa de estas páginas nuevas de IBM respondió **HTTP403**:

| Acción denegada | Destino exacto | Resultado |
| --- | --- | --- |
| web.open | [SQLBindParameter](https://www.ibm.com/docs/en/db2/12.1.x?topic=cof-sqlbindparameter-function-bind-parameter-marker-buffer-lob-locator) | Denegada; no reintento ni otra ruta. |
| web.open | [SQLGetDiagRec](https://www.ibm.com/docs/en/db2/12.1.x?topic=cof-sqlgetdiagrec-function-get-multiple-fields-settings-diagnostic-record) | Denegada; no reintento ni otra ruta. |
| web.open | [SQLEndTran](https://www.ibm.com/docs/en/db2/12.1.x?topic=functions-sqlendtran-function-end-transactions-connection-environment) | Denegada; no reintento ni otra ruta. |

Los snippets indexados anteriores a esas respuestas no bastan para fijar ABI,
longitudes, indicadores NULL, diagnóstico, transacciones o resultado incierto.
No se reintentaron las fuentes IBM previamente denegadas de edición/plataforma.

## Inventario local acotado y conclusión

En las rutas revisadas existe `/usr/lib/x86_64-linux-gnu/libodbc.so.2.0.0`.
No se encontró `libdb2.so` en las bibliotecas revisadas, los SDK en `/opt/ibm/db2`
o `/opt/ibm/clidriver`, ni sqlcli1.h en el sysroot. Tampoco existen los headers
ODBC revisados `/usr/include/sql.h`, sqlext.h y sqltypes.h. IBM_DB_HOME no está
configurado. Los caches Cargo revisados no contienen ibm_db, odbc-sys u odbc-safe,
y el proyecto no los declara. Es un inventario de rutas/caches delimitados, no
una afirmación de inexistencia en toda máquina o almacenamiento ajeno.

El runtime unixODBC por sí solo no satisface el enlace db2 del candidato. No se
lo cargó ni se intentó conectar un DSN o sustituirlo por otro driver. Con estos
insumos no puede compilarse/calificarse el driver IBM nativo sin nuevos paquetes,
y falta el contrato API completo. No se inventan constantes FFI o garantías.

## Única lista de insumos para revisión futura

1. Paquete IBM Data Server Driver for ODBC and CLI exacto: versión, plataforma,
   libc y arquitectura; biblioteca `libdb2`, SDK/headers, procedencia y hashes.
2. License Information del paquete y condiciones revisables de uso/redistribución;
   resolverlas antes de aceptar términos o preparar/ejecutar software nuevo.
3. Contrato API completo por acceso autorizado, incluidos binding/NULL, longitudes,
   diagnóstico y transacciones; las páginas403 anteriores no se reintentan/eluden.
4. Autorización acotada para preparar carpeta privada, compilar/enlazar y ejecutar
   pruebas ABI propias sin conexión, una vez revisados1–3. No implica endpoints,
   credenciales, instalaciones del sistema o aceptación de motor real.

Ningún insumo pendiente se considera recibido ni autorizado por esta lista.
Es la referencia única para futuras revisiones; no repetir inventarios/descargas
o generar copias de SDK/backups por cada incremento independiente.

## Desarrollo y aceptación posteriores, todavía pendientes

- Implementar los23 hooks D04G y Engine/JobSession: el candidato de conectividad
   no implementa el catálogo Linux/400, PF/LF/miembros, autoridad, locks/versiones,
   journal, integridad o migración. Adaptar además el dialecto/binding y el wire
   nativo todavía identificado PostgreSQL/job, conservando precisión/NULL.
- Aceptar el motor real y sus efectos por separado, sin nuevas credenciales ni
   endpoints inferidos, sin afirmar atomicidad o durabilidad por mocks.

El bloqueo es de insumos/contrato y acceso a esas páginas; no se atribuye a cuota
GitHub ni se presenta como problema de todo Linux/400. Se continúa con el circuito
original independiente [D05CU de JOBQ](../architecture/D05CU-jobq-declared-as-console.md).
Sin instalación, licencias aceptadas, conexiones, F09 o equivalentes. SLS/TIMI
excluidos y Code for IBM i/TN5250 futuros diferidos.

## Precisión de insumos D07EF,25/10/2026

Revisión **sólo de evidencia ya disponible**, sin volver a abrir las páginas403,
descargar paquetes/documentos, instalar, ejecutar setup o aceptar términos.
La propuesta registrada el19/10 y el recibo D05CU del24/10 permiten precisar:

| Componente | Nombre/versionado acreditado por esa evidencia | Qué sigue sin acreditar |
| --- | --- | --- |
| Cliente requerido para FFI | **IBM Data Server Driver for ODBC and CLI (`clidriver`), familia12.1, Linux x86-64 GNU**. El [repositorio oficial ibmdb/python-ibmdb](https://github.com/ibmdb/python-ibmdb) fue la fuente de la nota de clidriver12.1/glibc>=2.34/x86_64-v2 citada entonces. | Fixpack/revisión exacta del archivo, nombre de descarga, hashes, SDK/headers completos y License Information. Esa nota no certifica servidor, ARM64 o Alpine/musl. No se inventa un parche concreto. |
| Binding Rust candidato | `ibm_db1.0.8`, observado en [Cargo.toml oficial](https://github.com/ibmdb/rust-ibm_db/blob/main/Cargo.toml); su [build.rs](https://github.com/ibmdb/rust-ibm_db/blob/main/build.rs) enlaza `db2`. | No adoptado, no fijado/compilado aquí y no sustituye el cliente IBM ni su licencia. No se declara última versión. |
| Servidor Community | La evidencia sólo menciona `icr.io/db2_community/db2:12.1.5.0` en una discusión IBM Community. | No es el versionado del SDK, ni imagen/digest/SPCR/términos calificados. No se hace pull ni se copia `LICENSE=accept` o un modo privileged. |

La [matriz oficial SPCR](https://www.ibm.com/support/pages/system-requirements-ibm-db2-linux-unix-and-windows)
es la referencia de plataforma por release/componente. No hay aquí matriz exacta
o aprobación de redistribución del CLI en la ISO. Se preserva la distinción entre
licencia del crate, License Information del cliente y términos del servidor.
PostgreSQL sigue siendo soporte actual, no un reemplazo elegido para este objetivo.

**Acción mínima pendiente:** identificar un archivo oficial CLI12.1 para Linux
x86-64 GNU con revisión exacta, hash, headers/biblioteca y License Information
legible. Después corresponde revisar esas condiciones concretas y pedir permiso
acotado para su preparación privada y sondas ABI propias sin conexión. Aún no hay
texto de licencia/paquete fijado para pedir una aceptación responsable: no se
solicita aceptar «la licencia Db2» en abstracto ni autorización de instalación.
Los contratos completos de binding/NULL/diagnóstico/transacción también faltan.

Solicitud precisa de insumo para el usuario o responsable de acceso: **facilitar
el paquete/revisión oficial y su License Information, o una fuente oficial legible
para fijarlos**, sin aceptar términos ni conceder acceso a una base productiva.
Eso permite preparar una solicitud de ejecución revisable posterior. No autoriza
un retry de403, nuevas credenciales o una ruta equivalente al ensayo F09.

Riesgos a revisar antes de la fase siguiente: uso no productivo y redistribución,
libc/CPU incompatibles, longitudes/indicadores y ABI64 incorrectos, pérdida de
precisión, COMMIT/resultado incierto o reutilización de identidad entre jobs.
`libodbc` solo y un mock SQL no resuelven esos puntos. No se reclama soporte Db2.

## Candidato preciso e inaccesibilidad de adquisición — D07EG,25/10/2026

El hilo coordinador aportó una verificación documental nueva, sin solicitar aquí
otra lectura ni descarga. Candidato de **cliente**, separado del servidor Community:
**IBM Data Server Driver for ODBC and CLI12.1.5.0, Mod5 FP0**, Update94858 del
02-oct-2026; PTF Linux x86 **DYN2610021552AMD64_94858**, build **s2610020852**.
Fuentes oficiales comunicadas: [tabla IBM](https://www.ibm.com/support/pages/node/7282633)
y [catálogo12.1](https://www.ibm.com/support/pages/download-db2-121-clients-and-drivers).
Esto supera la falta de identificación de candidato de la revisión anterior;
no acredita el archivo descargado, su hash o aceptación de sus términos.

**SHA256 y LI/LA/notices exactos siguen pendientes.** La revisión pública posterior
con el navegador Cloud del coordinador mostró `Site Unavailable — Unable to access
this site` para la tabla y el destino Fix Central exacto. El lector había mostrado
cache miss. No hubo login, captcha, aceptación o descarga observados: la causa es
inaccesibilidad no especificada, distinta de las denegaciones403 API del24/10.
No afirmar que hace falta cuenta, inventar otra causa, reiterar estas rutas o
buscar una vía equivalente para eludir restricciones. Este bloque no las consulta.

IBM distingue licencia especial de cliente de términos de uso/redistribución;
la indicación de que no necesita licencia especial no significa ausencia de
condiciones. IBM i/z/OS agregan consideraciones Db2 Connect, no aplicadas por
suposición al servidor GNU local. El [repositorio oficial ibmdb/node-ibm_db](https://github.com/ibmdb/node-ibm_db)
fue comunicado como fuente de Alpine no soportado. Este paquete Linux x86-64 no
acredita ARM64 ni Alpine/musl, y no autoriza cambiar la plataforma Linux/400 o
sustituir el motor. SDK/adaptador, compatibilidad de despliegue y runtime instalado
son frentes distintos.

Próximo insumo: archivo/revisión identificados con hash y License Information,
License Agreement/notices exactos accesibles de forma autorizada, más contrato
CLI completo. Sólo después se puede formular una aceptación concreta y permiso
acotado de preparación/sondas ABI sin conexión. Aquí no se descarga, instala,
acepta términos, crea credenciales, mueve plataforma ni se conecta a Db2.
