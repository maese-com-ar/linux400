# D07BA — Bucles y procedimientos RPG internos

Base 41c25b0f572371ae02b98ee216ee8ee8f1c3aef8, mismo linux400 Codex Cloud,
23/10/2026. Continúa F07/R09 del [plan original](../plan/implementation_plan.md):
control de flujo y llamadas útiles en el perfil RPG interpretado existente.
No define compatibilidad completa de IBM i, ILE ni RPG.

## Subconjunto y semántica

DOW condición; ... ENDDO; evalúa antes de cada vuelta: si es falsa no entra.
DOU condición; ... ENDDO; ejecuta al menos una vuelta y sale si la condición
es verdadera al final. LEAVE termina el bucle más interno. ITER salta el resto
del cuerpo y va al control de ENDDO: en DOU también evalúa la condición final,
no la salta. IF/ELSE anidados propagan ese control al bucle correcto.

Referencias primarias públicas de IBM consultadas por índice, sin reintentar
lecturas403 previas: [DOW](https://www.ibm.com/docs/en/i/7.6.0?topic=codes-dow-do-while),
[DOU](https://www.ibm.com/docs/en/i/7.6.0?topic=codes-dou-do-until),
[ITER](https://www.ibm.com/docs/en/i/7.4.0?topic=codes-iter-iterate),
[LEAVE](https://www.ibm.com/docs/en/i/7.4.0?topic=codes-leave-leave-dofor-group).
Esto guía el subconjunto; no acredita ejecutar esos fuentes en IBM i.

Procedimientos internos: DCL-PROC Nombre; [DCL-PI *N; END-PI;] cuerpo; END-PROC;.
Se llaman como Nombre(); con resolución de nombres anticipada, incluyendo llamadas
entre procedimientos y recursión acotada. No tienen parámetros, resultado de
valor, declaraciones locales, exportación o prototipos externos. Trabajan sobre
los globales tipados del programa. La interfaz vacía es opcional; se rechazan
tipos/argumentos o sintaxis adicional en vez de ignorarlos. RETURN; termina el
procedimiento actual; en el cuerpo principal termina esa ejecución. No se permite
LEAVE/ITER fuera de un bucle de ese mismo cuerpo: una llamada no puede salir del
bucle del caller. No hay caída secuencial del cuerpo principal a las definiciones.

Referencias de sintaxis y alcance de la interfaz:
[DCL-PROC](https://www.ibm.com/docs/en/i/7.6.0?topic=specifications-free-form-procedure-statement),
[DCL-PI](https://www.ibm.com/docs/ssw_ibm_i_74/rzasd/freeinterface.htm),
[interfaz opcional](https://www.ibm.com/docs/en/i/7.5.0?topic=cycle-subprocedure-definition).
El subconjunto publicado es más estrecho que esos lenguajes completos.

Se validan nombres únicos/no coincidentes con variables o estructuras, llamadas
conocidas, máximo32 procedimientos y anidamiento estático32. Los límites de
fuente/tokens/2048 sentencias y256 sentencias SQL siguen compartidos por main y
procedimientos. No se incorporan FOR, EXSR/subrutinas, parámetros, retorno de valor,
locales, procedimientos en expresiones, CALL/ILE o I/O de archivos.

## Ejecución y límites

ExecutionLimits comparte un presupuesto en el cuerpo principal, bucles y llamadas:
por defecto100000 pasos y profundidad de llamada32. Cada sentencia alcanzada y
cada prueba de control del bucle consume un paso, incluso en bucles vacíos. Los
límites explícitos sólo permiten1..100000 pasos y1..32 niveles y se validan antes
de efectos. El límite se informa con ubicación como diagnóstico RPG, conservando
el prefijo/estado del caller. No se envían cierres, commits, rollbacks o retries.
Son límites del intérprete, no de tiempo de consulta, cgroups o recursos del host.

Program::execute_with_limits y SqlProgram::execute_with_limits exponen el contrato.
Embedded añade execute_body_with_limits y execute_body_with_status_and_limits;
las entradas anteriores usan los defaults. Todas las llamadas comparten el mismo
HostFrame y Session de esa ejecución; un procedimiento no crea una conexión,
identidad, contexto de job o transacción. Los errores SQL conservan la ubicación
del fuente dentro del procedimiento y detienen el recorrido.

El colector de instrucciones incluye SQL en bucles y en todos los procedimientos,
aunque no se llamen. Por ello siguen activas las guardas contra ejecución ordinaria
parcial de SQL. La emisión nativa de las nuevas construcciones está pendiente y
se rechaza explícitamente antes de bajar el AST; no se omite un bucle, llamada o
RETURN al emitir un programa. El subconjunto nativo anterior no se amplía aquí.

## Circuito y evidencia

[sql_procedures.rpgle](../../rpg_frontend/examples/sql_procedures.rpgle) abre un
cursor, usa DOW y ReadLine() hasta02000, y llama Accumulate() para calcular el
Total. Se conserva Price al recibir NULL y se evita acumular esa fila. Con las
respuestas sintéticas declaradas del fixture produce Total25.00, NullFlag=-1 y
Done=*ON; CLOSE y COMMIT aparecen explícitamente en el fuente. Se ejecutan los
componentes reales de parser, intérprete, binding y Session. Las respuestas son
protocolo predefinido: NO es prueba de un motor SQL ni de persistencia.

PASS:110 tests Rust,62 frontend y48 sesión;13 nuevos (10 control y3 integración).
Cubren pre/post test, ITER/DOU, LEAVE anidado, llamadas anticipadas/RETURN, decimal,
rechazos, recursión/pasos, guardas nativas/SQL oculto, cursor hasta EOF y fallos
sin control transaccional agregado. Clippy all-targets -D warnings en ambos crates
(sesión all-features), formato y core sin features PASS. No dependencias nuevas.

NO EJECUTADO: dos pruebas live PostgreSQL ignoradas, motor SQL real y Db2.
No se buscan endpoints, leen credenciales o crean servidor/roles. Driver PG sigue
opcional, libpq17.11 cargada sin conexión; no se certifica integración del job,
PF/LF/SQL, aislamiento/locks o aplicación instalada. Nativo con bucles/procedimientos
y nativo SQL pendientes; no se confunden con el cuerpo interpretado aprobado.

F09 y sus cinco archivos intactos: sin ensayo/código excluido o ruta equivalente.
No runtime/jobs/historial/spool/terminal/ISO/full/ARM64 ni cambios de bibliotecas,
permisos o seguridad. Aviso libxml212/209 heredado y XML sin calificar. PR17 permanece
draft/develop sin editar; no merge, tags, despliegue, CI externo o backups nuevos.
Evidencia mínima: evidence/d07ba-rpg-loop-procedure-20261023 del scratch persistente
Cloud, con hashes/presupuesto/logs y verificación de publicación/recuperación por
blobs. Sólo el target Cargo propio se retira al finalizar su uso.
