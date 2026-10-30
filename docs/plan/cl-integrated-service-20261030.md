# CALL CL integrado: consumidor conectado — 30/10/2026

`CRTCLPGM ... L400CTX(*JOB)` publica desde el miembro fuente autorizado un
*PGM/CLJOB1. CALL selecciona ese formato explícito y ejecuta el plan cerrado
sobre el mismo Job/Session, sin entrar en ELF legacy o abrir otro contexto SQL.
L400CTX es una extensión local de Linux/400, no un parámetro IBM ni aprobación
nativa. Su ausencia conserva el productor ELF anterior. Se aceptan únicamente
PGM/SRCFILE/SRCMBR/REPLACE/TEXT y esa opción; el plan conserva PGM/ENDPGM,
RUNSQL SQL('literal') y SNDPGMMSG MSG('literal'), con sus límites existentes.

Publicación reutiliza journal, manifiesto del constructor clc, procedencia y
revalidación de fuentes, autoridad de biblioteca y reemplazo con conservación
de OBJID/grants. Selección captura bytes/OBJID bajo catálogo. Antes de cada
operación y al aceptar, comprueba identidad real, guard kernel, catálogo/Arc,
autoridad de PGM y CMD, binding batch y bytes/OBJID. Un CLJOB1 inválido jamás
cae en ELF. DSPPGM muestra contexto explícito, OBJID y digest sin ejecutar.

RUNSQL baja al ingreso STRSQL existente y su autoridad CMD, a través de
la fachada SQL estacionada. RUNSQL no es otra definición CMD compilada; no
se modifica el catálogo para aprobarla. Se mantienen deadline/nivel CALL y
scopes de overrides. No nueva conexión, adopción de recursos, COMMIT/ROLLBACK
implícito o replay; se propagan CPF y SQLSTATE. Una respuesta de transporte
incierta sin SQLSTATE conserva esa ausencia y no se reemite en otro CALL.

La [fuente primaria IBM RUNSQL](https://www.ibm.com/support/pages/run-sql-runsql-new-command)
establece el scope del invocador/programa, el límite5000bytes y ausencia de
COMMIT/ROLLBACK implícito. El modelo local conserva esa frontera; no acredita
activation groups/ILE generales. SNDPGMMSG literal conserva la salida inmediata
acotada del CL compilado actual, con sanitización de controles; no se atribuye
entrega durable TOMSGQ o toda la semántica IBM a esa salida.

## Validación local

[Recibo resumido](cl-integrated-service-20261030.json). **74 Rust distintos PASS**:
46 host/fachada (incluidos los ocho casos nuevos),12 plan,4 CALL,4 compilación,
4 build records y4 catálogo CMD. El consumidor usa las funciones reales de
publicación y despacho, con puerto SQL sintético: conserva identidad de job,
transacción activa y cursor SQL previo, una sola fachada/STATUS y ningún
COMMIT/ROLLBACK. También verifica salida sin DB, recompilación inválida sin
alterar bytes/OBJID/grants, SQLSTATE23505, OBJID cambiado tras SQL, payload
inválido conocido, rechazo legacy bound, revocación de PGM/STRSQL/CALL antes de
SQL y ausencia de replay tras respuesta incierta. No es un motor PostgreSQL ni
una prueba de cursor PF real.

Dos pruebas Python de orden y preflight PASS. prepare_cl(integrated=True)
selecciona explícitamente el modo nuevo; se conserva el default anterior.
El runner/proposal G06v2 aprobados permanecen intactos y no se reejecutan.

Perfil privado: rustc1.99.1, núcleo default opt0/debug0, grafo e2 calificado y
dev-deps tar0.4.46/flate2_1.1.10 ya versionados en caché. No se construyen
ni sustituyen dependencias/fingerprints. Clippy directo **del núcleo de
producción**, metadata -Dwarnings, PASS; formato focal y diff check PASS.
No Cargo all-targets/global/raíz/release ni binario runtime nuevo calificado.

Fallos conservados antes de PASS: la invocación privada omitía dos dev-deps;
un nombre de constructor nuevo era rechazado (se utiliza clc + CLJOB1);
el lowering autorizaba RUNSQL como CMD inexistente (se autoriza STRSQL real);
el test incierto suponía08006 sin recibirlo (se conserva SQLSTATE ausente y
Transport/Unknown). No se relajaron verificadores ni se inventó un SQLSTATE.

Presupuesto por compilación512MiB, inicial5,5GiB/final5GiB, reserva2/stop3,
deadline300s. Última compilación22,847s, pico123.174.912B; máximo observado de
iteraciones153.468.928B, sin parada de guard. Se reutiliza una ruta de tests,
sin copiar ELF por iteración, preservando logs/recibos de fallos. Clippy9,719s
bajo64MiB. Final~5,52GiB; /tmp sin cambio.688 archivos protegidos sin cambios;
runtime anterior, SDK, cachés, guardas y copias recuperables preservados.
Sin poda, cambios de permisos/config host o nueva imagen/ventana SCRAM.

## Aceptación pendiente

Calificar un binario runtime con este código en presupuesto propio. Si se usa
el grafo Cargo aislado anterior, sigue pendiente su variante RPG1c6619;
estas pruebas privadas no la materializan ni sustituyen. Después preparar
una nueva propuesta G06 con runtime calificado y preflight CLJOB1 antes de PG,
que requiere nueva aprobación. G06v2 permanece **parcial y cerrado**, con rechazo
legacy conservado por regresión. No aceptación instalada/global, CI remota
PASS, merge, deploy o preliminar completo.

El executor se desconectó antes de la primera escritura de este documento.
Se retomó el mismo entorno, se cotejaron fuentes/binario/recibos y se confirmó
que aquella escritura no se había ejecutado. No se perdió ni reconstruyó código.
