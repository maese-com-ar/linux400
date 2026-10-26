# D07EY — aplicación RPG nativa con SQL y registros del caller

## Capacidad finita cerrada

`service::own_services::order_adjustment` es código productivo, no un callback
que sólo existe en tests. Su productor de build lee `order_adjustment.rpgle`,
valida el perfil SQL+DCL-F y genera el cuerpo Rust nativo mediante el frontend
RPG ya existente. Cargo compila/enlaza ese cuerpo en el mismo runtime. La factory
valida layout y contrato nativo antes de abrir un registro. No evalúa el cuerpo
con el intérprete durante la ejecución nativa.

La aplicación ADJUST recibe MODE, DEPT, IDENT, DELTA y AFTER; hace CHAIN por clave
completa, calcula el importe mediante SQL parametrizado sobre los valores del
registro, copia el resultado tipado al DS y hace UPDATE. Devuelve found como
0/1 y AFTER por copy-in/out. Un registro ausente conserva AFTER y no ejecuta
SQL ni UPDATE. Los DEC(18,2) mantienen precisión exacta, incluido ajuste negativo.
Es un ejemplo propio sobre el contrato lógico QGPL/STORE, miembro M1, campos
DEPT CHAR(1), ID DEC(5,0), AMOUNT DEC(18,2), no una implementación general de RPG
ni una declaración de que todo ORDAPP esté integrado.

MODE0 deja activa la transacción; MODE1 ejecuta COMMIT explícito en el propio RPG;
MODE2 ejecuta ROLLBACK explícito. Esas decisiones afectan todo el ámbito compartido del caller, no sólo este ajuste; AFTER es el importe calculado, no un recibo de persistencia. Se requiere una transacción del caller activa
antes de OPEN; no se infiere BEGIN. MODE inválido falla antes de OPEN. El CLOSE
de la ruta satisfactoria es una instrucción explícita de la aplicación sobre su
cursor ORDADJ; no es limpieza de RETURN/Drop y no libera locks de transacción.
Si hay fallo, el handle reconocido y efectos anteriores quedan para tratamiento
explícito del caller. No rollback automático, reconexión ni replay.

## Recorrido y conexiones reales

`order_adjustment::{artifact,candidate,declaration}` producen metadata y la
factory de código propio enlazado. El embedding suministra el OBJID real ya
capturado del catálogo, nunca uno derivado de un hash. El payload vincula fuente
RPG, cuerpo generado, adaptación Rust y lockfile. El carrier es el Rust enlazado
existente de ABI3, con cuerpo RPG realmente compilado; no una imagen RPG dinámica
ni una ABI nueva. La factory no carga bytes arbitrarios del catálogo.

La declaración usa el mismo `own_services::Program` y export ADJUST. El candidato
va al proveedor revisado/admisión existentes; bytes, hashes, strings o un pedido
del cliente no emiten Approval ni sustituyen la admisión administrativa. No hay
adopted authority. Los tests verifican candidato/declaración coherentes y que
USE no alcanza para admitir; el paso explícito con autoridad administrativa
existente admite el candidato sólo en el root sintético.

La entrada ya existente `JobView::invoke` y `Host::borrow_job` prestan la capacidad
L400RCD del JobDriver que ya poseen. `Host::invoke_for` la pasa al mismo Scope,
que continúa reteniendo la Session del caller. Un Host genérico sin esa capacidad
falla cerrado; no abre otro driver o sesión. No se agrega dispatcher, servidor,
endpoint, activación automática ni una selección paralela al catálogo.

El adaptador `Context::with_rpg_record_commands` consume el presupuesto compartido
y revalida A3/E2 antes/después de cada acceso SQL/registro por las puertas existentes.
Las autoridades de objeto/miembro y locks se delegan a L400RCD ya existente. Una
revocación después del SQL bloquea UPDATE/copy-out, conservando efectos previos.
La marca local de resultado incierto es fail-closed aun después de agotar trabajo
o perder autoridad: sólo reduce usabilidad, sin pedir permisos o enviar comandos.

## Contrato combinado y compatibilidad

`SqlProgram::bind_record_port` valida todos los layouts y sitios de I/O antes de
ejecutar. El intérprete y `NativeSqlProgram` comparten un préstamo exclusivo breve
del mismo puerto; SQL y registros siguen el control de flujo y presupuesto del
mismo cuerpo, sin snapshots de PF/LF. Los perfiles anteriores de registros en
memoria conservan su semántica separada de las transacciones SQL.

Este perfil combinado acepta sentencias SQL y control transaccional explícito;
rechaza DECLARE/OPEN/FETCH/CLOSE SQL antes de efectos, incluso si son inalcanzables.
No crea un segundo mapa de cursores SQL. SETLL no es necesario para ADJUST y sigue
rechazado hasta disponer de los indicadores adecuados. NULL, claves parciales,
otros tipos e I/O SQL con cursores no quedan declarados soportados por esta unidad.

El layout Rust de SqlContext cambia: contrato interno
`RPG-FREE1-NATIVE-SQL-2`, con rechazo de módulos SQL1 antes de entrar. Se deben
regenerar esos módulos con el mismo frontend. Native IO2, el ABI2 de servicios y
el C ABI3 de recursos mantienen sus descriptores y no se reinterpretan.

## Referencia y evidencia

La semántica de ámbito caller/compromiso/retorno sigue las fuentes primarias IBM
ya leídas en [D07ED](D07ED-borrowed-caller-resources.md); datos y posicionamiento
siguen [D04](D04-record-cursors.md) y [D07EX](D07EX-rpg-caller-records.md). La
representación del puerto, ejemplo ADJUST y política de CLOSE satisfactorio son
decisiones técnicas locales del subconjunto, no equivalencia general IBM i.
No se reintentaron las lecturas IBM403 ni se dedujo semántica de páginas no leídas.

Se ejecuta el cuerpo RPG generado/compilado, la factory/registro, declaración,
admisión sintética y la entrada Host/Scope/Context, con Session, JobDriver y wire
Server reales. SQL, almacenamiento PF/LF, recibos transaccionales y locks son
**sintéticos**; no un motor real. Los casos prueban ajuste exacto, registro ausente,
COMMIT/ROLLBACK explícitos, locks hasta decisión caller, falta de capacidad,
revocación previa/tardía, resultado incierto/malformado sin UPDATE/copy-out/replay
y rechazo previo de perfiles/frames/contratos viejos.

## Lo que sigue pendiente

La aplicación finita tiene productor y entrada conectados en código. Quedan el
productor/configuración de aplicaciones RPG DCL-F arbitrarias para CRTRPGPGM,
los cursores SQL combinados, SETLL y tipos/indicadores adicionales. No se presentan
esos faltantes de código como simples pruebas pendientes.

Para usar este candidato en destino todavía faltan su provisión real de objetos,
configuración del embedding con OBJID reales y admisión administrativa explícita,
y aceptación instalada. Nada de ello se ejecutó. El JobView/data::JobSession/
Worker/CALL instalado sólo se compila; no sockets/servidores de red, espera humana,
F09/historial/journal/recuperación, motor real/Db2, SDK/términos, hostsecurity o
nuevas credenciales. ISO/full/ARM64/musl/XML no se califican. SLS/TIMI excluidos;
TN5250 y Code for IBM i siguen diferidos.

Recibos locales: `evidence/d07ey-rpg-sql-record-application-20261026/qualification.json`.

**Calificación:**332 pruebas distintas PASS (11 nuevas), cero ignored en las suites seleccionadas; Clippy estricto core/tests y frontend/native all-targets, formato focalizado y compilación estática TUI PASS. Se conservaron los fallos iniciales corregidos de préstamos/tipos, expectativa del SQL sintético y lint. No calificación de formato global ni aceptación instalada.
