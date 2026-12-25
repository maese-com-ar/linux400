## 2026-12-25 · PTF en la estación de mantenimiento

La estación publica y recibe PTF firmados por
[GitHub Releases](PTF_FORMAT.md#github-releases). La instalación sigue
siendo autónoma. La copia local y el envío por TLS mutuo siguen disponibles.
Se probó el recorrido con un repositorio simulado, firma real y reversión
en un árbol instalado de prueba. Las ISO de RC18 son anteriores al cambio.

## 2026-12-25 · Recuperación de referencia de RC18

Full y Degraded recuperaron 10 GiB después de perder el medio y verificaron
los registros y el diario. También superaron la actualización y la vuelta
al nivel previo. La [calificación de RC18](plan/calificacion-rc18.md)
incluye los tiempos, la evidencia de ambos perfiles y los criterios de
aceptación todavía pendientes.

## 2026-12-25 · Actualización y recuperación de los dos perfiles

Las imágenes de laboratorio de `0885105e38a4` superaron la instalación
en disco vacío, la operación con dos sesiones, la recuperación funcional,
la actualización y el retorno a la versión anterior. El registro de
[calificación](plan/calificacion-0885105e.md) incluye el origen, las
pruebas del runtime y los lenguajes, las huellas y los
[criterios de aceptación pendientes](plan/gates/README.md).

## 2026-12-25 · Dos instalaciones desde la misma revisión

Los perfiles full y degraded de `eed3e8e666fa` completaron instalación,
actualización, retorno, mantenimiento y recuperación funcional. Los dos
alcanzaron el volumen y la concurrencia de N03. La consulta indexada
superó un segundo en ambos en la primera ronda. En la repetición se
cumplieron los seis límites de latencia de cada perfil. Consultá las
[mediciones y criterios abiertos](plan/integracion-20261225.md) antes
de usar estos medios. La aceptación del producto sigue pendiente.

## 2026-12-24 · Sistema instalado y cobertura de la entrega

La primera imagen full de laboratorio superó los arranques UEFI,
las sesiones SSH, la recuperación en otro disco y el ciclo de PTF.
Sobre esa base se ampliaron el catálogo, el manejo de perfiles y
permisos, los respaldos selectivos, la depuración en SEU y la
actualización de una instalación anterior. Las pruebas de cada revisión
se detallan en el [informe de integración](plan/integracion-20261224.md).
Para operar el sistema consultá la [guía de consola](OPERACION.md).
La [aceptación](plan/gates/README.md) requiere resultados de los dos
perfiles en una misma revisión y una jornada con usuarios independientes.

## 2026-12-23 · Integración local en desarrollo

La sesión instalada utiliza el runtime autenticado. Se comprobó en QEMU la
persistencia de un área de datos entre dos arranques desde disco. ORDAPP
usa el mismo job para SQL y llamadas nativas admitidas. Hay pruebas locales
de autoridad con cuatro UID, restauración lógica entre clústeres y firma offline de PTF.
El sistema completo aún requiere la calificación multiusuario instalada,
recuperación en otro equipo, aplicación reversible de PTF y perfil full.
[Alcance, pruebas y pendientes](plan/integracion-20261223.md).

## 2026-10-31 — typed owned-stop provenance, limited private qualification

The actual Resource Context now distinguishes its typed stop receipt from an
uncertain transport failure; the real-Context unit covers matching intent/live
peer, absent intent, peer loss and identity-validation failure. This is not actual
ENDJOB/durable-recovery or Ended acceptance. Resource boundary observations leave
SQL/Session/QTEMP completion pending; aborted work still settles Interrupted.
Selected private-default qualification:187 distinct Rust tests (seven new),
strict production Clippy, changed-file format and224 no-DB socket controls.
Fixture shutdown used its owned stdin pipe without signals; the immutable normal
daemon is preserved. 118.104/180s, peak223.19MiB;704 hash entries verified.
Normal wire stays closed. Controlled cleanup, cooperative pause, standard Cargo,
CI and wider acceptance remain pending. See [typed-stop evidence](plan/cl-typed-stop-offline-20261031.md).

## 2026-10-31 — observed CL engine interruption and busy-hold rejection E2

Real owned native fixtures now witness durable ENDJOB intent, cancellation inside
the actual CL engine, loan release and child reap before the persisted Interrupted
record. A real HLDJOB is rejected while service work is active, without a false
Held acknowledgement. This is not Ended acceptance or full cooperative pause.
The private default profile passes 204 distinct Rust tests, production Clippy and
224 socket controls. Normal wire remains closed. Typed cancellation acknowledgement,
cooperative pause/controlled cleanup, standard Cargo/CI and broader acceptance
remain pending. See [E2 evidence](plan/cl-engine-control-e2-20261031.md).

## 2026-10-30 — native launcher and service-work ownership L1

The actual sealed native launcher and a real scheduled C caller now pass local
qualification with the retained Resource Job. A failed private RPC followed by
child exit zero stays Interrupted for reconciliation. Service-work accounting
prevents a false hold acknowledgement while the daemon still executes that RPC.
The private default profile passes 197 distinct Rust tests, strict production
Clippy and 224 socket controls. Normal wire stays closed; actual ENDJOB/HLD races,
cooperative pause, full controlled cleanup, multiUID, new PostgreSQL, standard
Cargo and CI remain outside this result.
See [L1 qualification](plan/cl-native-launcher-l1-20261030.md).

## 2026-10-30 — retained private CALL broker B0

B0 now passes in the private default core/rlib profile: 189 distinct Rust tests,
including five broker cases, strict production Clippy and 224 socket controls.
The native private broker shares the authenticated caller's actual Resource Job
and uses its delivery pin and absolute response writer. Normal wire stays closed.
Standard Cargo, recursive repository formatting, CI, native launcher end-to-end,
PostgreSQL on this code, real ENDJOB and multiUID are not newly qualified.
See [B0 evidence](plan/cl-retained-broker-b0-20261030.md).

## Próximo gate operativo preparado, no ejecutado — 30/10/2026

[Propuesta ENDJOB/multiUID](plan/cl-operational-acceptance-proposal-20261030.md): el código calificado sigue en `ec83d65`.
El broker heredado aún crea un Job por RPC y no aplica la entrega retenida;
borrador privado de tres archivos preparado, sólo sintaxis/aplicabilidad verificadas.
Batch no recibe el opt-in y su control exige un proceso real; ENDJOB directo necesita
integración y testigo de ejecución, no un PID inventado. Un segundo UID también
requiere runner y autorización resueltos; la identidad in-process actual debe rechazarlo.
Nuevo bloque sugerido: broker retenido, ventana nueva medida300s/512MiB con piso5,5GiB,
sin reabrir los292,668s previos. No builds, señales, credenciales o permisos nuevos.
Wire normal cerrado; no se agregan afirmaciones de aceptación, CI o deploy.

## Ingress CL directo optativo y entrega final — 30/10/2026

[Contrato y calificación](plan/cl-direct-ingress-20261030.md): CALL INT2/4 sobre el Job real retenido,
sin callback productor, sólo con host revisado/ancla de contexto/admisión explícitos.
Programa y ancla conservan path/OBJID/bytes; QTEMP usa el destino resuelto del Job.
Autoridad, proveedor, cancelación y deadline se revalidan antes de enviar; timeout
previo más estricto se conserva y una escritura parcial no se reintenta.284 Rust
PASS, doce tests nuevos, Clippy estricto y224 controles de socket propio PASS en
3,203s incluido cierre. Siete vectores prueban cerrado el default del core nuevo.
Pico228,6MiB y292,668s incluidos fallos corregidos bajo512MiB/300s, sin poda/DB/
credenciales ni acumulación de binarios. Baseline/SDK/693 protegidos intactos.
Runtime normal sin reemplazo ni opt-in; plazo absoluto recalculado por cada avance parcial.
Rollout operativo, ENDJOB real, multiUID,
CPF general, PG nuevo-core, Cargo estándar y CI siguen pendientes. Sin merge/deploy.

## Cierre autenticado y CPF del adaptador literal — 30/10/2026

[Lifecycle y aceptación](plan/cl-wire-lifecycle-20261030.md): la sesión real presta identidad y deadline;
se verifican llamador/catálogo/autoridad antes de parsear y al cerrar. Respuesta
con Job/UID reales, constantes privadas y cuotas originales; cancelación,
peer desconectado, Job cerrado y errores capturados no aceptan salida. Conversión
CALL compartida conserva escapes tipados y CPF0001 genérico sin inferir del texto.
272 Rust distintos PASS, Clippy estricto y189 controles de socket propio PASS,
2,538s incluido cierre. Pico221,1MiB y81,497s incluido RED bajo512MiB/300s;
rutas estables reutilizadas, baseline/SDK/693 protegidos intactos, sin poda/DB.
Daemon normal sin reemplazo y wire PARM cerrado: faltan ingress directo, admisión
y entrega final. No Cargo estándar/PG nuevo-core/CI ni emulación CPF general PASS.

## Literal Request adapter sobre CL-only real — 30/10/2026

[Adaptador y consumidor](plan/cl-wire-adapter-20261030.md): Request real con INT2/4 explícitos, constantes
privadas y autoridad/cuotas del mismo Context/Job.254 tests Rust distintos PASS
(245 core,9 adicionales; un helper previo ignorado), Clippy estricto PASS.
Fixture propia sin DB152 controles PASS en2,234s incluido cierre, tres exit0 y
namespace retirado. Referencias cliente, casts implícitos, protocolo/comando y
salidas capturadas rechazan. Pico198,2MiB y56,596s bajo512MiB/300s; baseline,
SDK y693 protegidos conservados. Daemon normal sin cambios; wire PARM cerrado. Faltan
lifecycle de ingress y Response/CPF. Sin nueva PG, Cargo estándar o CI PASS.

## Préstamo CL-only real sin SQL calificado — 30/10/2026

[Implementación y consumidor](plan/cl-only-carrier-20261030.md): capacidad CL explícita para grafo Rust
revisado completo, Owner/Job/autoridad/cuotas reales, sin Driver/Session SQL ni
display ficticios.235 tests core PASS y un helper previo ignorado; Clippy PASS.
Fixture por socket120 controles PASS,1,789s incluido cierre, tres exit0 y namespace
retirado. Alias/literales INT2/4 y errores no aceptan salidas capturadas. SQL oculto,
upgrade implícito y perfil vacío rechazan. Normal daemon y wire PARM sin cambios.
Bitcode LLVM omitido sin LTO: pico271,7MiB bajo512MiB,693 protegidos intactos,
sin poda/ampliación/DB/credenciales.5,38GiB finales; no iniciar otro build bajo
mínimo inicial5,5GiB. Cargo estándar, PG nuevo-core y CI siguen pendientes.

## Fixture CL puro: fronteras verificadas, carrier no SQL pendiente — 30/10/2026

[Resultado parcial y bloqueo](plan/cl-no-sql-fixture-20261030.md): cuerpo del fixture tipado compilado
con Context real;36 controles de fronteras PASS sin DB/credenciales. CLJOB1 puro
funciona y CLJOB2 wire rechaza conservando Job/objetos. La entrada Resource pura
no ejecutó: el contrato exige SQL/display y el lifecycle toma SQL incondicionalmente.
Es una dependencia de implementación, no una nueva aprobación humana pendiente.
Esquema CL-only sin calificar guardado fuera de fuentes activas; build detenido
por guarda512MiB, pico muestreado537,3MiB, sin reinicio/poda.693 protegidos y
productos intactos,5,53GiB libres; daemon normal y wire PARM sin cambios.

## CALL tipado offline sobre marco Resource real — 30/10/2026

[API y controles](plan/cl-typed-invocation-20261030.md): Invocation conserva tipos/alias y el Context
real prepara texto sin convertir todo a cadenas ni inventar almacenamiento.
187 tests distintos y Clippy de producción PASS en grafo privado; seis tests del
parser y cuatro del consumidor real nuevos. INT2/4, autoridad, rechazo de salida
capturada y cuotas del mismo Job comprobados. Pico120,3MiB bajo512MiB;693
protegidos intactos, sin nueva PG/credencial/poda. Wire PARM y daemon normal sin
cambios. Próximo gate: host propio sin SQL con programa puro de mensajes; diseño
preparado, fixture/runner aún pendientes. No Cargo estándar/CI PASS.

## CLJOB2: integración Resource/PG cerrada PASS — 30/10/2026

[Resultado y límites](plan/cljob2-pg-result-20261030.md):60 controles PASS en94,707s incluido cierre,
sobre a3ed098, usando el host Rust propio separado. Referencias/alias, literales,
copyout, cursor y transacción compartida con COMMIT/ROLLBACK explícitos; errores
por marco ajeno, ancho,128 visitas y admisión revocada. Wire PARM sigue cerrado;
no atribuir el caller del fixture al daemon normal. Docker0/0, fixture y credencial
sintética retirados,800 fuentes/693 protegidos intactos,5,89GiB finales. Sin build,
poda ni cambio del límite512MiB. Tanda autorizada consumida; no otra PG autorizada.
Cargo completo/CI/G06 general y aceptación de wire PARM siguen pendientes.

## CLJOB2: preflight real y receta PG preparada — 30/10/2026

[Consumidor y receta](plan/cljob2-pg-acceptance-20261030.md): host Rust propio separado, sin activar proveedor en
el runtime normal.36 controles reales sin DB PASS: publicación/admisión, siete
formas de PARM rechazadas y falta de SQL configurado. Dos exit0, cierre durable y
fixture retirado. Receta exacta12min validada offline, PENDIENTE nueva aprobación;
no PG ni credencial nuevos. Compilación bajo512MiB, sin poda ni rebuild del core.
Cargo estándar sigue requiriendo `.a` para C/empaquetado; rlib-only no lo califica.

## CLJOB2 Resource y G06 cerrado — 30/10/2026

[Formato y consumidor parametrizado](plan/cl-jobparm-20261030.md):177 pruebas core, Clippy privado y45
controles del daemon sin DB PASS. Publicación explícita `L400CTX(*JOBPARM)`,
INT2/4 sobre marco real del llamador, alias/autoridad/cuotas preservados. Wire
CALL/PARM sigue cerrado. Cargo rlib-only real PASS15,097s, sin regenerar staticlib;
perfil exacto y advertencia de jobserver documentados. Baseline, SDK y693
protegidos intactos; sin poda ni ampliación de cuotas.

[G06 anterior](plan/g06-final-20261030.md) PASS40 controles en70,233s incluido cierre, sobre45e88dd y
daemon91cd7f; Docker0/0 y fixture retirado. No se atribuye al CLJOB2 posterior ni
acepta G06/F09 completo, Cargo global, CI o instalación. PR17 draft, sin merge/deploy.

## Autoridad CL por instrucción y dependencias Cargo — 30/10/2026

[Resultado y fronteras](plan/cl-authority-checkpoints-20261030.md):164 pruebas distintas del core y Clippy de producción
PASS. El Host autenticado revalida el programa/CALL también durante expresiones y
asignaciones; dos pruebas nuevas cubren alias, revocación y Job ajeno. Rlib y
runtime actualizados legítimamente;37 checks del daemon final sin DB PASS.
RPG1c y SQL025 normales compilados; Cargo global y check completos siguen
pendientes por salidas/grafo adicionales fuera de la selección acotada.
PARM continúa cerrado; receta G06 del daemon final validada offline, propuesta
sin aprobación/ejecución.693 protegidos, baseline y SDK conservados; sin poda,
PG, credenciales, merge, deploy o CI PASS.

## Enlace final completo y daemon actual sin DB — 30/10/2026

[Productos finales y cierre](plan/cl-final-link-only-20261030.md): rlib y daemon del código954210c,
incluida corrección de contexto SQL, generados legítimamente;37 checks del
binario final PASS. Dos procesos exit0 y fixture cerrado/retirado.162 tests y
Clippy previos preservados por hash, sin repetirlos. Se retiraron sólo20
archivos aprobados y se recuperaron346.128.384B;693 protegidos y SDK intactos.
Nueva fase autorizada dentro512MiB: pico333,0MiB,16,718s;sin temporales
residuales,unos6,11GiB libres. Gate PARM cerrado;sin PG/G06/Cargo global,
root-default/release/RPG/CI o instalación PASS. No merge/deploy.

## Host CL autenticado conectado a Resource — 30/10/2026

[Consumidor real, pruebas y límite final](plan/cl-authenticated-resource-host-20261030.md): selección CLJOB1 por
catálogo/OBJID/autoridad y mismo préstamo Job/Session/DB; sin parámetros.
162 Rust del core PASS (ocho nuevos autenticados), Clippy de producción PASS.
TDD reprodujo y corrigió contexto de ejecución faltante en SQL. Wire PARM
sigue rechazado; sin nuevo formato de programa o ABI de parámetros.
El daemon anterior a esa última corrección pasó37 checks sin DB y cerró su
fixture; no califica el código final. Su reenlace fue detenido por crecimiento
muestreado536,9MiB frente al umbral512MiB, sin reiniciar/bajar guardas.
Quedaron20 temporales propios (330,1MiB), inventariados sin borrar; unos5,79GiB
libres. Baseline4d2 y693 archivos intactos. Biblioteca/daemon final, G06/PG,
Cargo global/root-default/release/RPG y CI pendientes; sin merge/deploy/poda.

## Core y Context CL calificados en perfil privado — 30/10/2026

[149 tests distintos y evidencia](plan/cl-core-context-qualification-20261030.md): core actual compilado, incluidos
los dos consumidores Context/manager pendientes; Clippy de producción PASS.
Motor normal de biblioteca, identidad del Job y cuota Resource reales.
Guarda 5,5 GiB satisfecha sin cambios tras retirar sólo el instalador LLVM
aprobado; 1,11 GiB recuperados, SDK y 693 archivos protegidos intactos.
Pico 188,3 MiB y 60,1 s acumulados; ejecutable/metadata únicos del candidato.
Falta conectar el Host autenticado sin duplicar Session/SQL; PARM continúa
rechazado. Daemon calificado sigue 4d2e18e; no nuevo runtime, Cargo global,
RPG/root-default/release, PG/G06 o CI PASS. PR17 draft, sin merge o deploy.

## CL y Resource Job: adaptador local, calificación pendiente — 30/10/2026

[Integración y evidencia separada](plan/cl-resource-adapter-20261030.md): motor de biblioteca normal,
puente a identidad/cuota del Context real escrito. 37 tests aislados PASS,
10 nuevos sobre Budget productivo; Clippy con tests y metadata sin cfg(test)
PASS. Dos tests Context/manager escritos, aún no ejecutados; conector privado
sin typecheck completo. El Host autenticado del servicio aún debe conectarse.
No se habilita PARM ni CALL dinámico; daemon calificado sigue 4d2e18e.
Conjunto local recuperable, publicación retenida hasta calificación; remoto
fe085ae. Espacio 5,288 GiB bajo guarda 5,5 GiB, sin modificarla; 693 SHA intactos.
Sin PG, poda, permisos, fingerprints o build pesado; no PASS global/CI.

## Mínimo CL dinámico implementado y probado aisladamente — 30/10/2026

[Contrato, evidencia y calificación pendiente](plan/cl-dynamic-minimum-20261030.md): tokens tipados,
frame/alias y evaluación secuencial INT2/4 con checkpoints del mismo proveedor.
28 tests del consumidor PASS (27 nuevos + un smoke ABI), Clippy/formato PASS;
regresión cerrada 79 PASS. Registro sólo cfg(test), PARM sigue rechazado en
servicio. El proveedor de prueba conserva presupuesto entre llamadas; falta
adaptador al Resource Job real, productor y calificación core/daemon. Runtime
real sigue 4d2e18e. Pico final 1,01 MiB, 693 hashes intactos, espacio 5,29 GiB;
guarda completa 5,5 GiB sin modificar. Sin PG, poda, permisos o fingerprints;
no Cargo global, CI o preliminar completo.

## Capacidad y mínimo CL dinámico: análisis sin cambiar controles — 30/10/2026

[Opciones medidas y contrato mínimo](plan/cl-capacity-dynamic-options-20261030.md):59,6MB de bitcode
identificados; sondeo sin bitcode conserva79 tests y ejecutable idéntico.
Clippy→rlib probado sólo en fixture; candidato estimado224,8MB, pico real
pendiente y guarda inicial5,5GiB incumplida. No build del core/daemon ni
reducción de controles. Baseline4d2 intacto; CL dinámico necesita tokens
tipados, frame/alias, evaluación secuencial y presupuesto del Job. Diseño/TDD
delimitado, parámetros aún rechazados; sin PG, permisos, poda o fingerprints.

## CL consolidado: revisión de interacciones y pendientes separados — 30/10/2026

[Revisión y propuesta mínima](plan/cl-consolidated-review-20261030.md):79 Rust aislados PASS, ocho nuevos,
Clippy/formato PASS. Matrices de control/RETURN, asignación y fallos del Host
incluido resultado incierto sin replay. Sin cambio de semántica o sintaxis;
no defecto funcional reproducido en estas matrices. Riesgo de selección:
el filtro histórico omitiría8 tests nuevos; propuesta exige namespace/registro
y source/build/hash verificables. Mismos slots, pico1,77MiB,693 hashes intactos.
Daemon4d2 sigue sin las extensiones de fuente; build/consumidor bloqueados por
guarda, CL dinámico ausente por implementación, G06/global/instalado pendientes.
Sin build pesado, PG, poda, permisos o cambios de guardas.

## Aritmética y DOWHILE locales conocidos — 30/10/2026

[Conjunto CL e inventario/propuesta de calificación](plan/cl-known-arithmetic-loop-20261030.md):71 Rust
aislados PASS (17 nuevos; incluyen62/54 anteriores), Clippy/formato PASS.
VALUE +/−/* con intermedios INT4 comprobados y DOWHILE pretest acotado,
validación de cuerpos inactivos, RETURN y SQL sin replay. Mismo ejecutable/
metadata, pico1,63MiB,693 hashes intactos. Daemon4d2 sigue sin las extensiones
IF/ELSE/lógica/DO/INT/aritmética/bucles. Calificación core/daemon propuesta
pero no ejecutada bajo guarda5,5GiB; G06, Cargo global, CI e instalación
pendientes. Sin PG, poda, permisos o cambios de guardas.

## INT local conocido: DCL, CHGVAR y condiciones — 30/10/2026

[Subconjunto tipado e inventario/preliminar pendiente](plan/cl-known-integers-20261030.md):54 Rust
aislados PASS (siete nuevos; incluyen47 anteriores), Clippy/formato PASS.
INT firmado2/4 bytes, defaults0/4, copia por valor/ampliación y asignaciones
seleccionadas; inputs externos, aritmética, estrechamiento y otros tipos
rechazados. Mismo ejecutable/metadata, pico1,49MiB y693 hashes intactos.
Daemon real4d2e18e sigue sin IF/ELSE/lógica/DO/INT local; core/daemon actual,
G06, Cargo global, CI y aceptación instalada pendientes. Diagnóstico capacidad
cerrado; sin poda, PG, permisos o cambios de guardas.

## Lógica literal y grupos DO probados aisladamente — 30/10/2026

[Conjunto CLJOB1 e inventario separado](plan/cl-logical-groups-20261030.md):47 Rust aislados PASS
(14 nuevos; incluyen39 de la etapa lógica), Clippy/formato PASS. NOT/AND/OR,
paréntesis y DO/ENDDO con IF/ELSE anidado; validación de ramas inactivas,
RETURN local y errores SQL intactos. Binario/metadata reutilizados, pico1,25MiB,
693 hashes protegidos intactos. Daemon real4d2e18e sigue sin IF/ELSE/lógica/DO;
calificación completa, Cargo global, CI y G06 pendientes. Diagnóstico de
capacidad cerrado; sin poda, PG o cambio de guardas/permisos.

## ELSE literal probado como módulo — 30/10/2026

[ELSE de CLJOB1](plan/cl-known-else-20261030.md):33 Rust aislados PASS (siete nuevos),
Clippy/formato PASS; selección exclusiva, RETURN local y validación de ambas
ramas antes de publicar. Mismo ejecutable focal reutilizado, sin copias de SDK.
Runtime real4d2e18e sigue sin IF/ELSE; aceptación de núcleo/daemon pendiente.
G06 parcial/cerrado, Cargo global y CI pendientes. Diagnóstico de capacidad
cerrado sin selección segura, borrado, PG ni cambio de guardas.

## IF literal probado como módulo; runtime4d2 intacto — 30/10/2026

[IF cerrado y capacidad reconciliada](plan/cl-known-if-capacity-20261030.md):26 Rust aislados (siete nuevos),
Clippy del módulo/formato PASS. Comparaciones i64 y THEN de un comando, validación
incluso en ramas falsas y presupuesto128. Runtime real calificado4d2e18e sigue
intacto y **no incluye IF**; falta recalificar el nuevo núcleo/daemon.693 archivos
protegidos sin cambios. Guarda global4,5 y monolítica5,5 intactas; focal≤4MiB.
Déficit327MiB previo explicado:111,5MiB anteriores +215,6MiB de calificación.
Borrador de cuatro candidatos~1,16GiB, sin autorización ni borrado y con límites
de visibilidad de uso. G06 parcial/cerrado; receta anterior tiene pins de fuente
obsoletos y no debe ejecutarse ni actualizar hashes sin nueva calificación.

## Runtime real sin DB y RETURN local PASS — 30/10/2026

[Runtime actual y control local](plan/cl-runtime-return-20261030.md): nuevo núcleo/runtime en perfil privado
rustc1.99.1 default/opt0/debug0, grafo existente sin reconstruir dependencias.
78 Rust de regresión y26 comprobaciones del daemon Unix real PASS; Clippy estricto
de producción y formato focal PASS. RETURN conserva job/tx/cursor del llamador
y omite operaciones posteriores, validando antes toda la fuente.688 protegidos
intactos, pico388,9MB bajo512MiB, final~5,31GiB. G06 parcial/cerrado; nueva receta
PG sólo propuesta, sin aprobación/ejecución y con déficit~325MiB para su guarda.
No Cargo global/raíz/release/CI o instalación calificados, ni otra poda/credencial.

## CALL CL conectado y consumidor local PASS — 30/10/2026

[Publicación, selección y Job/Session reales](plan/cl-integrated-service-20261030.md): CRTCLPGM L400CTX(*JOB)
produce CLJOB1 con autoridad/OBJID; CALL usa la misma fachada mediante STRSQL.
74 Rust distintos (ocho casos nuevos incluidos),2 Python y Clippy directo del
núcleo de producción PASS. Puerto SQL sintético, sin PG real. Rechazo legacy
conservado; G06v2 parcial/cerrado.688 protegidos intactos, final~5,52GiB.
No runtime nuevo/Cargo global/raíz/release/CI calificados ni poda/SCRAM nuevos.
Mismo entorno recuperado tras desconexión; fuentes y recibos cotejados.

## Preparación CL integrada y siguiente gate Cargo — 30/10/2026

[Plan CL cerrado y validado localmente](plan/cl-integrated-preparation-20261030.md):15 Rust (11 nuevos/4 gramática),
Clippy directo estricto y5 Python PASS. RUNSQL/mensaje literales sobre host
prestado; todavía sin publicar/seleccionar/ejecutar CALL integrado del servicio.
Script6ea compilado; generadores no ejecutados. Cargo101 al gate anterior a
RPG1c6619; presupuesto96MiB, pico14MB, piso5,5GiB preservado. Runtime0f4 y G06v2
parcial/cerrado conservados, sin PG/poda adicional. Pendiente autoridad/OBJID,
adaptador Job/Session y consumidor antes de nueva aceptación live.

## G06 v2 real parcial y restauración RPG — 30/10/2026

[28 comprobaciones reales](plan/g06-v2-and-rpg-recovery-20261030.md): preflight CL,
PG/SCRAM, datos, COMMIT/ROLLBACK, SQLSTATE y record OPEN/READ. Tanda cerrada73,7s;
G06 no pasó: CALL legacy rechaza segunda conexión bajo fachada bound, sin bypass.
Todos sus recursos/secretos propios retirados. Cargo restauró RPG70833 CL/dev;
3 pruebas del guard PASS, siguiente build script detenido antes de compilar.
Sin PASS global Cargo/raíz/release, sólo runtime CL/dev anterior conservado.
Final~5,60GiB, sin otra poda. Contrato CL/resource-aware y preliminar pendientes.

## SQL: cursores mixtos y límites de transacción, unidad local — 30/10/2026

[65 contratos Rust locales](plan/sql-mixed-cursor-units-20261030.md), tres nuevos:
COMMIT/ROLLBACK, SQLSTATE fallido y COMMIT incierto sobre typed/raw compartidos.
Driver de protocolo; no motor/PG real o nueva aceptación G06. Producción intacta.
Perfil privado rustc con deps existentes, Clippy directo estricto PASS; sin PASS
root-default/release. Final~5,65GiB. Nueva ventana G0612min sólo propuesta, con
preflight nativo antes de imagen y datos/transacciones antes de CALL. Sin nueva
poda/credencial/imagen o CI; el preliminar sigue parcial.

## Runtime/PG/PF real: calificación parcial — 30/10/2026

[Ensayo actual con SCRAM/Unix](plan/g06-current-partial-20261030.md): siete vectores
SQL/PF y cinco controles de infraestructura PASS con runtime Cargo CL/dev.
**G06 no pasó**: publicación CRTSRCPF rechazada después de activar SQL; CALL y
transacciones no alcanzados. Gate intacto; fixture corregido para publicar antes
del primer SQL, pendiente de prueba live. Dos regresiones Python TDD PASS.
Tres intentos cerrados en399s del mismo plazo; recursos/secretos propios retirados,
final~5,66GiB, sin otra poda. Root-default/release y aceptación global siguen abiertos.

## Runtime actual: build Cargo acotado calificado — 30/10/2026

[Cargo con grafo existente](plan/runtime-cargo-selection-20261030.md): selección
l400+clc/llvm filtrada al runtime corrige variante RPG ausente sin reconstruir
bibliotecas. Cargo CL-workspace/dev PASS;136 artefactos/sólo runtime nuevo,
reuso caliente136 fresh y tres pruebas Python TDD PASS. Help0; no califica perfil
raíz/release o servicio/G06. Índice250 archivos/16 dirs conserva dependencias.
Final~5,19GiB; propuesta agrupada para capacidad y fixture PG/PF/SQL/CALL CL con
SCRAM efímero pendiente de aprobación. Sin nueva poda/descarga/servicio o CI.

## LLVM22: composición lógica entera conocida — 29/10/2026

[*NOT/*AND/*OR cerrados](plan/llvm-known-logical-20261029.md) con preflight de ambos
operandos y scopes C existentes:157 Rust,47 ejecuciones nativas,92 rechazos;
Clippy/formato PASS. No variables/*LGL/inputs/status dinámicos o aceptación global.
Imagen PG exacta retirada con aprobación; pico del bloque253MB dentro512MiB y
final~5,44GiB. Retención/index18 y recuperación Git incremental, sin otra poda/bundle.

## PostgreSQL/SQL: calificación actual acotada — 29/10/2026

[67 Rust SQL y14 controles separados de motor](plan/pg-sql-revalidation-20261029.md)
PASS, con libpq17.11 real y PostgreSQL18.6 en fixtures nuevos descartables.
Parámetros/NULL/SQLSTATE/cursor/transacciones y primitivas de motor/crash;
no nueva aceptación integral runtime/G06, powerloss o CI. PostgreSQL sigue activo.
Compilación siguiente detenida por guard4,5GiB: libre final~4,13GiB, sin otra poda.

## LLVM22: IF de bloque/ELSE conocido — 29/10/2026

[THEN(DO)/ELSE cerrado y monitores según C](plan/llvm-block-else-20261029.md):
151 Rust,17 Python,43 ejecuciones nativas y79 rechazos CLI; Clippy/formato PASS.
Preflight de ambas ramas, alcance de CPF/MONMSG y RETURN del PGM preservados.
Retención por identidad tras compilar/ejecutar cada LLVM nuevo evita duplicados
de trabajo; limpieza histórica limitada a los50 ELF específicamente aprobados.
Inputs/status dinámicos, LLVM general y aceptación del preliminar siguen abiertos.

## LLVM22: IF entero inline anidado — 29/10/2026

[Anidación cerrada en THEN y MONMSG](plan/llvm-nested-if-20261029.md) según C:
144 Rust, ocho Python,39 ejecuciones nativas y71 rechazos CLI, Clippy estricto PASS.
Conserva límite parser32, CPF, RETURN y validación de código falso/no alcanzado.
Bloques/ELSE/inputs/status dinámicos siguen excluidos. Sin poda/rebuild; capacidad
para la siguiente regresión insuficiente con guards vigentes, diseño sólo escrito.
El preliminar y aceptación global permanecen abiertos.

## LLVM22: handlers MONMSG condicionales cerrados — 29/10/2026

[EXEC(IF entero conocido THEN simple)](plan/llvm-handler-if-20261029.md) según C:
139 Rust, ocho Python,35 ejecuciones nativas y61 rechazos CLI, Clippy estricto PASS.
Conserva CPF, primer monitor y RETURN del PGM; falso no cae en otro handler.
Sin anidación, bloques o inputs/status dinámicos. No nueva poda/rebuild de dependencia;
el preliminar y aceptación global permanecen abiertos.

## LLVM22: IF inline con predicado entero cerrado — 29/10/2026

[IF de enteros conocidos y THEN simple](plan/llvm-closed-if-20261029.md) calificado
según C: 135 Rust, ocho Python, 27 ejecuciones nativas,53 rechazos CLI y Clippy
estricto PASS. Mantiene preflight de ramas falsas, CPF y RETURN del PGM completo.
No admite entradas/estado dinámicos, bloques/ELSE/anidación o handlers IF.
Mismo perfil y oráculos reutilizados, sin recompilar dependencias ni nuevas podas.
El preliminar y LLVM general siguen abiertos.

## LLVM22: RETURN cerrado y monitores — 29/10/2026

[RETURN sin operandos en PGM y MONMSG](plan/llvm-closed-return-20261029.md)
calificado según C: 129 Rust, ocho Python, 19 ejecuciones de calificación nativa
y 43 rechazos CLI entre RETURN/CPF/literal, Clippy estricto PASS. Conserva CPF
previo no manejado y preflight de código no alcanzado. Inputs/status dinámico,
IF/bucles/módulos y el preliminar completo siguen abiertos. Sin nueva poda.

## LLVM22: errores CHAR conocidos y MONMSG — 29/10/2026

[CPF0006 y monitores cerrados](plan/llvm-cpf-monmsg-retention-20261029.md) según C:
124 Rust, ocho Python, consumidor real y Clippy estricto PASS. No habilita status/
inputs/control dinámicos, tipos o CALL. Se calificó una ruta CLI estable y fixtures
sin DWARF, con oráculos C reutilizados; sólo la limpieza92 aprobada. El preliminar,
LLVM23 y aceptación instalada siguen abiertos.

## LLVM22: copias conocidas y capacidad CHAR — 29/10/2026

[Copias DCL/CHGVAR y LEN1..2000](plan/llvm-char-copy-len-20261029.md) calificadas
en programas cerrados según C:120 Rust, tres ELF compactos y36 rechazos CLI.
Sin padding/truncamiento ni entradas/control/errores runtime. Se mantuvieron
locks, dependencias, reserva2GiB y guards; no otra poda ni fixtures nuevos en/tmp.
El plan, LLVM23 y aceptación global siguen abiertos.

## LLVM22: asignaciones literales CHAR cerradas — 29/10/2026

[CHGVAR VALUE/VAL/vacío](plan/llvm-literal-assignment-20261029.md) sigue el
contrato C en programas cerrados: 113 Rust, tres ELF compactos y 28 rechazos CLI
aprobados. Copias/inputs/control y aceptación global siguen pendientes. La
validación separada se detuvo por margen temporal; la compacta posterior pasó
sin otra poda ni cambio de dependencias o guards anteriores.

## LLVM CHAR conocido, presupuesto específico — 29/10/2026

[Inicialización CHAR cerrada y mensajes](plan/llvm-closed-character-20261029.md)
según el contrato C existente:109 Rust y consumidor real calificados. No amplía
a variables mutables/inputs/control ni al resto de los lenguajes o runtime.
El bloque reutilizó LLVM/dev con cache verificado, reserva2GiB y abort de rebuild;
sin nuevas podas. El plan completo, LLVM23 y aceptación instalada siguen abiertos.

## Capacidad recuperada y LLVM posicional — 29/10/2026

[Perfil literal nombrado/posicional LLVM22](plan/llvm-positional-capacity-20261029.md)
calificado con104 pruebas Rust,5 ELF y15 rechazos; Cargo Clippy all-targets PASS.
C predeterminado y las funcionalidades restantes mantienen sus límites.
Se recuperó capacidad quitando sólo15 outputs inventariados y se sincronizó el
original con el trabajo publicado, preservando pruebas y backups. Un bloque
LLVM/dev supervisado mantuvo la reserva2GiB; no se autoriza otra poda ni un
build nuevo sin presupuesto. El preliminar y la aceptación global siguen abiertos.

## LLVM informativo acotado — 29/10/2026

[Primer lowering LLVM de mensajes literales](plan/llvm-literal-info-20261029.md):
ABI real y consumidor privado calificados,230 pruebas focalizadas PASS. C sigue
predeterminado; el resto de lowering y la aceptación global permanecen abiertos.
Capacidad de workspace agotada; no continuar compilaciones ni ampliar limpieza
sin resolverla. Recibo distingue pruebas locales, lint de unidad y CI remota.

## Estado reconciliado del preliminar — 29/10/2026

[Requisitos, fases, no funcionales y aceptación](plan/preliminary-reconciliation-20261029.md)
conciliados con código/recibos actuales. Preliminar incompleto: integración durable17,
datos/Db2, contratos IBM, recuperación/PTF e instalación/aceptación siguen abiertos
en sus alcances respectivos. LLVM22 sólo califica un programa sin operaciones;
SLS y clientes futuros se distinguen del alcance obligatorio actual.
Fix funcional SEU `300a0e1`: setup/ayuda recortan al búfer visible, evitando panic;
dos regresiones nuevas y52 pruebas relacionadas PASS. No nueva suite global,
aceptación instalada o CI remota PASS.

## D05DL — captura, prepublicación y conjunto externo integrados, 27/10/2026

## D05DN — coordinación operacional pura17 — 27/10/2026

Sobre `a9a2f479d314cd980445dd30e382b1177c4976ad`: propuestas conjuntas sobre el
Input existente con snapshot, sesiones, pools y catálogo; preimagen, preparación
pool/sesión conjunta y settlement de recibos. Reductores compartidos con los
métodos reales; no formato nuevo, writer/activación ni recovery/F09.
221 Rust PASS (147 core/nativos, 62 SQL abstracto, 12 TUI; 8 nuevas),
45 controles CLI y Clippy estricto PASS; formato focalizado.
[Contrato](architecture/D05DN-joint-operational-proposals.md) y
[recibo](plan/d05dn-coordination-evidence-20261027.json) distinguen ejecución sintética/nativa de aceptación instalada.


## D05DM — decisiones operativas puras16/17 — 27/10/2026

Sobre `b51048e3f7464d4d218b6c3a2005f3e4302cc885`: núcleo compartido de admisión,
controles pendientes, vencimiento/reserva y recibos normales de ejecución.
Conectado a métodos reales de Scheduler, probado sólo en memoria/fixtures.
Mantiene gate17, bloqueo incierto, dos fases, permisos y persistencia originales.
No activa backend17 ni ejecuta Scheduler/Manager/writers/recovery/F09.
82 Rust PASS (80 core/2 TUI, 9 nuevas), 45 controles CLI y Clippy estricto PASS;
formato limitado a módulos nuevos y métodos editados.
[Contrato](architecture/D05DM-pure-operational-state.md) y
[recibo](plan/d05dm-operational-evidence-20261027.json) separan código, pruebas y frontera instalada.


Captura catalogada con *USE/identidad efectiva actual, preflight puro compartido
con el publisher y conjunto externo batch observado completo (bytes y metadata)
quedan coordinados en el mismo paquete/selector. No Session, writers instalados,
recovery o F09. La CLI real permite captura y reemplazo revisado, conserva formatos
anteriores y rechaza drift, faltantes, desconocidos y degradación de alcance.
73 Rust PASS (71 core/2 TUI, 8 nuevas), 45 controles CLI PASS (10 nuevos/35 de
regresión), build y Clippy estricto core/TUI PASS; formato focalizado.
[Contrato y límites](architecture/D05DL-complete-cohort-prepublication.md), [recibo](plan/d05dl-cohort-evidence-20261027.json) y
[mapa consolidado R01–R15](plan/development-blocks-20261027.md).

El manifiesto3 opcional es necesario para comprometer el inventario/blobs con
los demás componentes; Candidate/logs no cambian de formato. Es un artefacto frío,
no backend vivo17, backup global, restore de grants o prueba de quiescencia.
El siguiente código crítico requiere coordinar estados activos/inciertos con
el runtime; no retirar el gate o crear un dispatcher paralelo. Db2/DDS/PTF y
aceptación instalada conservan sus insumos/exclusiones, separados de código.
Base y 45 piezas/F09/.a.gz/únicos/reserva protegidos; nuevo delta incremental.
Sin hostsecurity, credenciales/SDK/licencias, CI/Oracle, merge/tags/deploy.

## D05DK — validador puro y consumidor17 del componente batch, 27/10/2026

Header y páginas comprometidas comparten ahora decoder/ensamblado con el lector
real. Candidate17 valida los bytes suministrados contra su asociación durable de
job/sesión y el cohort completo, sin filesystem, adopción, replay ni nuevo formato.
65 Rust PASS (63 core/2 TUI), 4 nuevas puras; Clippy estricto core/TUI y
formato focalizado PASS. [Contrato](architecture/D05DK-committed-batch-sidecar-validation.md) y
[recibo](plan/d05dk-sidecars-evidence-20261027.json). La conexión del lector se compila; no se ejecuta instalada.

No se modifican escritores, publicación ni verificación de páginas no referenciadas;
su código y tests operativos previos se preservan byte a byte. La validación pura
no certifica captura viva, metadata/autoridad ni coordinación durable de archivos
externos. Estas conexiones y el consumidor/mutadores instalados siguen pendientes,
separadas de la lógica de lectura ahora compartida y comprobable sin recuperación.
F09/cinco archivos, base y 44 piezas, .a.gz, únicos y reservas protegidos.
Sin instalación, recuperación, hostsecurity, Db2/SDK, CI, merge o deploy.

## D05DJ — definiciones exactas coordinadas con el cohort, 27/10/2026

El paquete existente incluye opcionalmente payloads JOBD/CLS/routing con sus
referencias exactas. Reusa los validadores y comprueba dependencias/ancestros,
colas/subsistemas y políticas de todos los jobs/cursores antes de seleccionar.
Los bytes de payload se conservan; no se inventan pins ni autoridades. El catálogo
comparte generación/selector durable; no puede omitirse silenciosamente después.
El formato anterior sin catálogo conserva sus bytes/alcance. [Contrato](architecture/D05DJ-cohort-catalog-coordination.md)
y [recibo](plan/d05dj-catalog-evidence-20261027.json).

61 Rust PASS (59 core/2 TUI), 7 nuevas; 35 controles CLI (10 nuevos/25 de
regresión), build y Clippy estricto core/TUI PASS; formato focalizado. Datos
propios sintéticos, distintos de catálogo
instalado. Los logs externos siguen fuera: su lector incluye historial y checking
de publicación parcial, que no se ejecuta ni se reproduce por otra ruta. Faltan
extracción/publicación instalada con metadata/autoridad, coordinación externa y
consumidor/mutadores17. No se abrió Scheduler ni se activó recovery/F09.
Base y 43 piezas, F09/.a.gz/únicos y reserva de 256 MiB protegidos; un nuevo delta.
Sin instalación, Db2, hostsecurity, CI, merge o deploy.

## D05DI — provisión y selección durable del candidato, 27/10/2026

Paquete propio de generaciones canónicas: state/sessions/pools se validan y
sincronizan antes de cambiar un selector único, con revisión+generación exactas.
El consumidor devuelve el conjunto completo/Registry validado. CLI real new,
replace e inspect; se conserva --cold-candidate. 54 Rust PASS (52 core/2 TUI),
7 nuevas; 12 controles CLI nuevos y 13 regresiones. Clippy estricto core/TUI PASS. [Contrato](architecture/D05DI-cohort-candidate-provision.md) y
[recibo](plan/d05di-provision-evidence-20261027.json). No journal/recovery, rollback/replay ni reapertura tras error.

Es provisión de candidatos de datos, no instalación o admisión de runtime. El
rechazo de Scheduler17 sigue intacto. Faltan consumidor instalado, mutaciones y
coordinación completa de definiciones/sidecars externos. No se confunde selección
con quiescencia/procedencia/Approval. Base y 42 piezas/F09/.a.gz/únicos protegidos y
un nuevo delta; reservas de 256 MiB/1 GiB. Sin host/Db2/instalación/merge/Actions.

## D05DH — entradas batch calificadas, 27/10/2026

Bootstrap, lifecycle de objetos/routing, controles y presupuestos del recorrido
usan ahora el namespace de su snapshot. Se conserva el spelling de escritores16,
la normalización histórica de controles y la exactitud17. Autoridades y pins
existentes, protección de bootstrap sólo en QSYS; perfiles permanecen en QSYS/NSS.
47 Rust PASS (45 core y 2 TUI), 4 nuevas; Clippy y formato focalizados.
[Contrato](architecture/D05DH-qualified-batch-entrypoints.md) y [recibo](plan/d05dh-entrypoints-evidence-20261027.json).

Código conectado y validación previa a mutaciones sobre fixtures propios; no se
activó17 ni se ejecutaron publicación/journal/controles/bootstrap instalados.
Falta el protocolo de provisión/selección del cohort17 y coordinación durable de
todos los stores/sidecars. No basta quitar el gate de Scheduler::open. Db2, DDS,
PTF y F09 conservan fronteras e insumos separados. Preservar41 piezas/base/.a.gz/
únicos y el nuevo delta, reservas256MiB/1GiB; sin instalación/merge/Actions.

## D05DG — productor/default JOBD calificado, 27/10/2026

El productor real de JOBD y su lector/contexto/consulta soportan payload local5:
cola permanente calificada con ID obligatorio y clase exacta;1–4 se conservan.
SBMJOB usa ahora el selector de namespace16/17 y pin del default antes de los
checks/admisión existentes. El cálculo de revisión preserva5; no se ejecutó su
publicación por journal ni la rama instalada de SBMJOB. 43 Rust PASS (41 core/2 TUI),
6 nuevas, Clippy y formato focalizados. Datos/archivos propios sintéticos, sin SQL.
[Contrato](architecture/D05DG-qualified-jobd-producer.md) y [recibo](plan/d05dg-jobd-evidence-20261027.json).

Quedan bootstrap/selección17, routing/creadores no-QSYS y coordinación durable de
sidecars, además de aceptación instalada. No F09/journal/recovery/Worker/CALL o
nuevos permisos/SDK. Preservar40 piezas/base/.a.gz/únicos y el nuevo delta;
no se activa17 ni se acredita ISO/full/ARM64/musl/XML.

## D05DF — configuración calificada compartida, 27/10/2026

Scheduler y Registry comparten ahora los escritores de settings/hold/max y la
validación de targets de presupuesto16/17. Referencias exactas, asociación fijada,
rechazo de incertidumbre y validación integral antes de sustituir el candidato.
El recorrido configuración→consulta autenticada→decoder/render TUI se ejecuta en
fixtures finitos;37 Rust y13 controles CLI PASS,5 pruebas nuevas.
[Contrato](architecture/D05DF-qualified-configuration-writers.md) y [recibo](plan/d05df-configuration-evidence-20261027.json).

Es desarrollo de código/en proceso; no se activa17, escribe un store instalado o
ejecuta un job. Quedan bootstrap/selección/admisión17 y productores/versionado de
JOBD/routing calificados, más coordinación/activación durable. Db2/SDK, DDS, PTF y
F09 conservan sus insumos/exclusiones. Preservar39 piezas/base/.a.gz/únicos y el
nuevo delta de este corte, reservas256MiB/1GiB; sin instalación/merge/Actions.

## D05DE — consultas y referencias calificadas, 27/10/2026

Conectados los consumidores reales de subsistemas/colas: resolución exacta de
biblioteca/OBJID, autoridades existentes, handlers L400WRKSBS/L400DSPSBS y decoder
más renderizado de consola. Homónimos entre bibliotecas permanecen separados;
legacy16 mantiene QSYS. Routing y dependencias JOBD reconocen esa referencia antigua
sin reescribir sus bytes, digests o identidades, ni refrescar políticas.
[Contrato y frontera](architecture/D05DE-qualified-registry-consumers.md) y [recibo](plan/d05de-registry-evidence-20261027.json).

26 Rust PASS (24 core/2 TUI),9 nuevos; Clippy y formato focalizados. Catálogo,
handlers y renderizador reales con archivos/autoridades sintéticos en raíz privada;
consola en80/132 columnas sin sockets. Runtime instalado, F09 y motor real NOT_RUN.
Sigue faltando código de escritores/admisión/bootstrap17 y creadores/versionado de
definiciones calificadas; no se activa17 ni se convierte ningún store instalado.
Preservar38 piezas anteriores/base/.a.gz/F09 y el delta de este corte. Db2, DDS,
PTF/trust y aceptación ISO/ARM64/musl conservan sus fronteras e insumos separados.

## D07FI — Context2 COBOL al grafo y embedding, 27/10/2026

Conectado el candidato propio enlazado al proveedor/admisión/Registration y
Host/JobLoan/grafo existentes. SCANSQL y EDITSQL ejecutan cuerpos GnuCOBOL reales
con el mismo caller, locks y TX; callbacks consumen presupuesto y revalidan A3/E2.
Sin otra Session o lookup de símbolos. El constructor unsafe exige revisión exacta
del build/función: metadata/hashes/configuración no crean aprobación ni admisión.
[Contrato y fronteras](architecture/D07FI-context2-resource-graph.md) y
[recibo](plan/d07fi-context2-evidence-20261027.json).

210 Rust PASS (148 core en un proceso y62 Session SQL/default),9 nuevos. Clippy
estricto core/tests/SQL/all-targets y tipos TUI/default PASS. Cancelación cooperativa,
A3 tardía, presupuesto, caller ajeno y resultado incierto retienen copy-out sin
replay ni rollback implícito. XML conserva su aviso y sigue NOT_RUN.

Este perfil sin parámetros enlazado queda cerrado en código/en proceso; no enlaza
un *MODULE arbitrario, crea trust, instala o ejecuta Worker/CALL. Proveer el set
propio revisado del destino y aceptar el runtime instalado sigue pendiente. La
operación calificada del registro/JOBD/routing/otros sidecars permanece como próximo
frente de código; Db2/SDK, DDS y PTF conservan insumos esenciales separados.
F09/host/futuros intactos. Preservar37 piezas/base/.a.gz y un único delta de este corte.

## D05DD — registro y sidecars coordinados, 27/10/2026

Implementado el candidato frío conjunto state17/sessions/pools: valida referencias,
OBJID, contextos, directorio y membresías antes de producir las tres salidas.
`l400-job-registry --cold-candidate` usa ese mismo código desde stdin; no abre ni
migra stores, activa formato17 o despacha jobs. Conserva IDs/versiones y rechaza
conjuntos inconsistentes; los hashes no conceden autoridad ni prueban quiescencia.
[Contrato](architecture/D05DD-coordinated-cold-registry.md),
[plan vigente por bloques](plan/development-blocks-20261027.md) y
[recibo de pruebas](plan/d05dd-registry-evidence-20261027.json).

20 pruebas Rust PASS (5 nuevas),13 controles CLI reales PASS, Clippy estricto y
formato focalizado PASS. Documentos/procesos/locks son sintéticos; no motor real.
La regresión974 anterior sigue siendo evidencia histórica, no se suma ni repite.
Quedan escritores/servicios del registro, definiciones JOBD/routing/otros sidecars
y la unión Context2 al embedding revisado con presupuesto/A3E2. Db2 necesita
SDK/términos/API/plataforma verificables; DDS y PTF conservan sus insumos pendientes.
F09/instalación/host no se ejecutaron ni rodearon. Base,36 piezas,.a.gz y únicos
preservados; un único delta nuevo con reconstrucción independiente al cerrar.

## Regresión integrada final del bloque — 26/10/2026

Sobre **fe579fa8b4da6e7b1b7d2aa23a400b592539e8bc**: **974 pruebas Rust PASS**,
182 del core en un único proceso con Context2, recursos compartidos y vistas
calificadas. CLI COBOL: dos módulos Context2 inspeccionados/diez rechazos; CLI PTF:
doce controles readonly PASS. [Matriz final, comandos y pendientes](plan/preliminary-integrated-regression-20261026.md).
Se corrigió únicamente un test de frontend: BrokenPipe por rechazo temprano de
flags ahora conserva/revisa el status del hijo; paquete completo 294 y Clippy PASS.
Código productivo sin cambios, ningún contrato o capacidad nuevos.

Candidato GNU x86-64 calificado aisladamente; SQL/datos/locks sintéticos. Construir
objetos CLI, ejecutar módulos propios enlazados y despachar instalados son etapas
separadas. Siguen faltando la unión Context2 al embedding instalado revisado y la
operación/migración integral del registro17; Db2/SDK/plataforma y DDS/PTF generales
son impedimentos distintos. Instalación, F09 y host no ejecutados ni reformulados.
La tanda termina aquí, sin otro frente. Reserva 256 MiB, 35 piezas previas/base/.a.gz
preservadas, más un único delta fuente verificado; sin merge, tags, deploy o Actions.

## D05DC — consultas calificadas JOBQ/SBS readonly (26/10/2026)

Registry → proyecciones → tablas/decoders → preview WRKJOBQ implementado para
biblioteca/nombre+OBJID, sin confundir colas homónimas ni anteponer QSYS a una
referencia ya calificada. [Contrato y límites](architecture/D05DC-qualified-job-views.md).
El preview explícito no crea sesión/transporte ni habilita controles; F5 sólo
redibuja el snapshot. El comando normal y las tablas legacy siguen sin cambios.
12 pruebas focalizadas PASS (cinco nuevas), con codec y render reales en memoria.
No se activó formato17, migraron sidecars ni despacharon jobs; no Scheduler::open,
F09, runtime instalado, Db2/SDK o hostsecurity. La integración operativa/migración
del registro completo y la aceptación física siguen pendientes.

## D07FH — entrada COBOL Context2 aislada (26/10/2026)

Selector de módulo/descriptor → Runtime libcob → Job::with_sql → Context2 y
retorno lógico implementados, con revalidación de propietario/job/versión al
entrar y devolver. Mismos recursos y TX del caller, sin otra conexión ni replay.
[Contrato, pruebas y frontera instalada](architecture/D07FH-cobol-context-entry.md).

105 casos únicos PASS, cinco nuevos; GnuCOBOL real y SQL/datos sintéticos.
Clippy estricto, formato focalizado y compilación TUI PASS. El API exige función
propia enlazada revisada por el embedding; ningún descriptor/hash emite Approval.
Falta unir este perfil al set revisado/provisto del embedding de destino y a su
selector instalado; no se activó otra ruta CALL ni se ejecutó runtime instalado.
F09/Db2/SDK/host intactos, XML no calificado. Reserva 256 MiB y cadena preservadas.

## Regresión integrada de la preliminar — 26/10/2026

**944 pruebas Rust y 12 controles CLI PASS** sobre el código acumulado hasta
8ce10de5779a7d7bf5bb2b8798d94c3da4989f37, con un ajuste offline de lock DDS.
[Matriz conciliada y reproducción](plan/preliminary-integrated-regression-20261026.md).
Ejecución nativa real de imágenes/cuerpos propios C/RPG/COBOL y libcob; datos,
SQL y locks sintéticos. No es aceptación instalada, ISO/full/ARM64/musl ni XML.
La matriz distingue entrada Context2 COBOL aún ausente de conexiones de host/
transporte ya escritas, y separa SDK/driver Db2, desarrollos generales y pruebas
externas. F09 intacto y no ejecutado; sin nuevas capacidades, instalación, cambios
de host, formato global, merge ni Actions. Reserva ycadena de recuperación intactas.

## D04C — observación JRN validada de backend a CLI/consola (26/10/2026)

El query anterior validaba sólo MAXENT y omitía la fila adicional usada para
HAS_MORE. Reproducción unitaria FAIL antes y PASS después: ahora se valida el
resultado completo antes de truncar. Un modelo compartido conserva las tablas
D04A y rechaza envelopes inconsistentes en CLI/consola, con pager/F4 existentes.
[Contrato, reproducción y frontera](architecture/D04C-journal-page-validation.md).

14 pruebas focalizadas PASS, Clippy estricto, formato y build CLI PASS.
Se conserva NEXT_FROMSEQ=última visible+1, con advertencias sobre asignación,
commits tardíos, nombres actuales y actor SQL sin identidad Unix. Sin watermark,
recuperación ni cambio de autoridad/TX del job. Modelo, formateador CLI y render
se probaron con metadatos sintéticos; query PostgreSQL y main/IPC instalados no
se ejecutaron. PTF firmado carece de algoritmo/envelope/trust metadata definidos;
no se inventaron, y AUTL/F09 siguen intactos. Reserva256MiB,31 piezas/base/.a.gz y
ajenos preservados; sólo un delta fuente nuevo con reconstrucción independiente.

## D13F — contenido completo del staging PTF (26/10/2026)

El verificador conserva ahora nombre, destino completo, modo observado, tamaño y
SHA256 de cada payload después de verificar el archive entero. Inventario, CLI
readonly y consola consumen esos datos reales. F4 abre revisión desplazable sin
truncar destinos; corrupción tardía no expone resultados parciales, y recarga/error
descarta el visor viejo. [Contrato y fronteras](architecture/D13F-ptf-content-review.md).

32 pruebas Rust y12 controles CLI PASS; Clippy estricto y formato focalizado PASS.
La fixture canónica propia llega al inspector nativo y a TestBackend; no se mockea
el verificador ni se ejecutan payloads. UNSIGNED/UNVERIFIED/NOT_AUTHORIZED siguen
explícitos; F6/F7/Enter no aplican mantenimiento. No firma, confianza, inventario
instalado ni apply/recovery; D13C/AUTL/JRN/F09 intactos. Sin dependencias nuevas,
instalación, claves, hostsecurity, Oracle o Actions. Reserva256MiB,30 piezas/base,
.a.gz y ajenos preservados; un único delta fuente con restauración independiente.

## D07FG — constructor catalogado de Context2 COBOL (26/10/2026)

CRTCBLMOD conecta RCDSRCFILE/RCDSRCMBR a COBRECSQL1, con snapshot privado de
sesión, origen/propietario/revisión de ambos miembros y contrato completo. El
compilador existente recibe la configuración canónica y revalida antes de
publicar o exponer diagnósticos. El descriptor distingue Context2/ABI2 y rechaza
el enlace como programa estático; no se convierte un hash en Approval.
[Contrato, recorrido y frontera](architecture/D07FG-cobol-context-construction.md).

34 pruebas focalizadas PASS: ocho nuevas y 26 regresiones, incluido COBOL nativo
real sobre SQL/datos sintéticos. Un módulo nuevo se construye/inspecciona desde
los miembros capturados; no se invoca su cuerpo en ese ensayo. Clippy estricto,
formato focalizado y compilación TUI PASS. Identidad real del proceso en catálogo
privado, sin fingir otros usuarios; no calificación SignOn ni revocación multiUID.
Falta **código** de entrada/selección instalada que preste Context2 del caller a
libcob y preserve el retorno lógico; SQLPREFIX/run_v1 siguen ABI1. Worker/CALL,
publicación instalada, F09, motor real/Db2, ISO/full/ARM64/musl/XML NOT_RUN. Se
preservan reserva256MiB, base/29 piezas/.a.gz/F09 y ajenos; un único delta fuente
nuevo con restauración independiente, sin limpieza ni instalación.

## D07FF — SQL y registros en un mismo cuerpo COBOL (26/10/2026)

COBRECSQL1 combina SELECT/FD y EXEC SQL por el productor genérico y un contexto
ABI2 explícito, conservando ABI1 independientes y servicios ABI2. Dos fuentes
GnuCOBOL nuevas ejecutan cursor SQL+LF y SELECT/UPDATE+PF con NULL, FILE STATUS,
locks y transacciones explícitas del mismo caller. No intérprete COBOL, otra
sesión ni replay. [Contrato, evidencia y embedding](architecture/D07FF-cobol-shared-sql-records.md).

377 pruebas Rust PASS (frontend completo293, sesión completa60, runtime focalizado24),
dos módulos CLI y diez rechazos; Clippy estricto de cuatro componentes, formato y
compilación TUI PASS. Backend SQL/datos/locks/recibos sintéticos, lenguaje nativo
real. El lock autónomo se alinea offline con paquetes ya fijados en el workspace.
El siguiente gap de código es snapshot/config y descriptor autenticados, más
entrada instalada sobre el préstamo existente; SQLPREFIX/run_v1 no admiten este
Context2. No se ejecutó instalación, Worker/CALL, F09, motor real/Db2, ISO/full,
ARM64/musl/XML. Reserva256MiB y base/28 piezas/.a.gz/F09 conservados, sin limpieza;
se añade únicamente un delta fuente con restauración independiente.

## D07FE — COBOL SELECT/FD y FILE STATUS sobre el caller (26/10/2026)

COBREC1 añade un productor genérico de módulos nativos: SELECT/FD validado,
OPEN INPUT/I-O, READ secuencial/por clave, WRITE/REWRITE y CLOSE. Usa PF/LF,
miembro, locks y transacción de la sesión prestada; no otra conexión ni replay.
CHAR/DECIMAL y NULL explícito tienen validación y copy-out atómico. Dos programas
propios distintos se compilaron y ejecutaron realmente con GnuCOBOL3.2.
[Contrato, retorno INITIAL y límites](architecture/D07FE-cobol-caller-records.md).

312 pruebas Rust seleccionadas PASS: frontend completo290 y runtime focalizado22.
CLI: dos módulos enlazados/inspeccionados y nueve rechazos; Clippy estricto,
formato focalizado y compilación TUI PASS. SQL/almacenamiento/locks sintéticos,
no aceptación de motor. Se corrigió el retorno borrado por INITIAL mediante
confirmación explícita, sin tocar GnuCOBOL/host. Faltan composición COBREC1+COBSQL2,
entrada/contexto y despacho instalados de este perfil, y lenguaje/tipos fuera del
subconjunto. Runtime instalado, F09, Db2, ISO/full/ARM64/musl/XML siguen NOT_RUN.
Se mantienen reserva256MiB, base/27 piezas y .a comprimida; sólo se añade un delta
fuente con restauración independiente. No limpieza, instalación, merge ni Actions.

## D07FB — registros RPG nullable (26/10/2026)

El productor genérico y el puerto del caller transportan NULL con máscara
explícita y miembros INT(5) del DS. Lectura NULL conserva el dato; WRITE/UPDATE
envían None real a L400RCD. Dos programas propios cubren LF nullable y PF con
SQL/locks/transacciones compartidos, sin conversión silenciosa ni replay.
[Contrato y evidencia](architecture/D07FB-nullable-rpg-records.md).

333 pruebas seleccionadas, lint y compilación focalizados PASS. Dos ELFs
enlazados/inspeccionados sin ejecutar main.
Pruebas de almacenamiento/SQL sintéticos, no persistencia real. Main instalado,
F09 y Db2 no ejecutados. Continúan claves nullable/parciales, tipos y lenguaje
fuera del perfil, además de provisión y aceptación instalada/plataforma. Las
24 piezas previas, base, fuentes y F09 se preservan; limpieza propia verificable.

## D07FA — cursores SQL y NULL explícito junto con registros (26/10/2026)

El productor genérico acepta DECLARE/OPEN/FETCH/CLOSE junto con DCL-F, con
handles de la misma Session del caller, SQLSTATE CHAR(5) opt-in e indicadores
NULL signed INT(5). Dos fuentes distintas ejecutan total nullable y ajuste PF
condicionado a no NULL. Corrige OPEN de cursor sin INTO; sin otra conexión,
conversión silenciosa de NULL o replay. [Contrato y límites](architecture/D07FA-rpg-shared-sql-cursors.md).

327 pruebas seleccionadas, lint y compilación focalizados PASS; CLI enlaza dos
ELFs y prueba su rechazo local artifact-only.
Motor/almacenamiento/locks de las pruebas son sintéticos; main positivo y
runtime instalado no se ejecutan. El rechazo local artifact-only del main se
califica separado. Falta representación nullable para buffers de registros,
tipos/claves fuera del perfil y aceptación instalada/Db2/plataforma. No se
presenta NULL SQL como soporte PF/LF nullable. F09 intacto, sin ampliar alcance.

## D07EZ — CRTRPGPGM genérico con DCL-F y SETLL (26/10/2026)

El perfil explícito RPGREC1 conecta configuración autorizada y snapshot,
productor genérico rpg400c, cuerpo nativo y entrada heredada del caller. Dos
fuentes distintas se generan por la misma ruta: barrido LF con SETLL/%EQUAL y
actualización PF con SQL parametrizado y COMMIT/ROLLBACK explícitos. No otra
conexión física ni replay. [Contrato, uso y evidencia](architecture/D07EZ-generic-rpg-record-program.md).

315 pruebas seleccionadas PASS con SQL/almacenamiento/locks sintéticos. CLI real
enlaza e inspecciona dos ELFs distintos; su main instalado NO EJECUTADO.
Clippy focalizado y compilación estática TUI PASS. Quedan cursores SQL combinados,
NULL/otros tipos, claves parciales y lenguaje fuera del perfil; aceptación
instalada/motor real/Db2/ISO/full/ARM64/musl/XML siguen pendientes separados.
F09 intacto; sin instalación, nuevos permisos ni features diferidas.

## D07EY — aplicación nativa RPG SQL+registros (26/10/2026)

ADJUST ya tiene fuente RPG propia, productor de build, cuerpo nativo enlazado,
factory y declaración para el proveedor/admisión existentes, fuera de fixtures.
CHAIN→SQL parametrizado→UPDATE comparte la Session y transacción del caller;
COMMIT/ROLLBACK son instrucciones explícitas. JobView/Scope conectan la capacidad
existente y Context revalida A3/E2 por operación. [Flujo y límites](architecture/D07EY-rpg-shared-record-application.md).

La aplicación finita se ejecuta aislada con almacenamiento/SQL/locks sintéticos;
la entrada instalada sólo compila. Falta productor CRTRPGPGM general para DCL-F,
cursores SQL combinados, SETLL y más tipos/indicadores. Provisión/admisión real y
aceptación instalada/Db2/ISO/full/ARM64/musl/XML permanecen separados. F09 intacto;
ninguna nueva instalación, sesión, autoridad o feature diferida activada.

## D07EX — RPG y registros en la sesión del caller (26/10/2026)

Intérprete y cuerpo RPG nativo comparten un puerto tipado de registros conectado
al L400RCD existente por la misma Session. CHAIN/READ/READE/WRITE/UPDATE/DELETE,
PF/LF/miembros, metadata exacta del OPEN y transacciones explícitas del caller;
sin snapshot de datos, otra conexión, COMMIT automático ni replay. La unión
JobView está escrita y compilada. [Contrato, evidencia y fronteras](architecture/D07EX-rpg-caller-records.md).

Pruebas en proceso con SQL/almacenamiento/locks sintéticos, no persistencia real
calificada. Falta desarrollo de productor/configuración/entrada instalada DCL-F,
SQL y registros prestados en el mismo cuerpo, SETLL/indicadores y tipos ampliados.
No se presenta ese código ausente como sólo falta de aceptación. Rust native IO2
requiere regenerar módulos IO1; ABI2 y recursos C ABI3 conservan sus contratos.
F09 intacto, Db2/SDK e instalación/ISO/full/ARM64/musl/XML pendientes separados.

## D07EW — preliminar aislada C/RPG/COBOL calificada

El candidato concreto283661c ejecutó imágenes propias C/RPG y COBOL con libcob
vivo, importando el STEP productivo sobre SQL sintético. Dos ensayos PASS de
tipos, estado por job, transacciones explícitas, incertidumbre y lifecycle;
composición COBOL real cerrada por Bound::finish. [Resultado y frontera](architecture/D07EW-concrete-native-qualification.md).
No cambia código productivo ni acredita runtime instalado, Db2, ISO/full/ARM64/
musl/XML. Pendientes de destino/admisión/SDK/plataforma y aceptación enumerados
en esa matriz. F09 permanece excluido.

## D07EV — embedding preliminar concreto (26/10/2026)

STEP/contratos/fuentes y construcción C/RPG/COBOL ya son código de producción.
C/RPG generan un factory namespace-pinned y programas con identidades capturadas,
recibiendo revisión opaca y manteniendo admisión explícita separada. COBOL tiene
la unión escrita para un Runtime vivo, sin simular su generación ni activarlo.
[Detalle, calificación y pendientes](architecture/D07EV-concrete-preliminary.md).
No hay ejecución instalada ni motor Db2, ISO/full/ARM64 aceptados por este cierre.

## D07EU — preparación de preliminar (26/10/2026)

Kit de fuentes/recetas fijadas y bootstrap con plan/inspección readonly ya disponible.
Construcción/enlace/inspección C/RPG-FREE1/COBOL probada como datos; sin activar
runtime ni emitir Approval. [Matriz y mínimo paso siguiente](plan/preliminary-kit-20261026.md).
El set de despliegue concreto sigue faltando: STEP/constructor son de tests,
contratos y referencias de las variantes difieren y los pins son sintéticos.
No se convierte la revisión de fuentes de fixture en admisión instalada.
Db2/SDK/plataforma y aceptación instalada permanecen separados.

## D07ET — datos y contexto caller compartidos (26/10/2026)

STRSQL/RUNSQL textual y PF/LF/registros/contexto de biblioteca ya están conectados
a la misma sesión del caller y los servicios ABI3. Se conservan autoridades,
handles y transacciones explícitas; no segunda conexión, reconexión, replay ni
limpieza al retornar. El ciclo explícito COMMIT; BEGIN invalida cursores viejos
sin adoptar portales ajenos. [Contrato y estado de la preliminar](architecture/D07ET-shared-data-context.md).

Recorrido funcional probado con SQL/PF/LF sintéticos y componentes reales en
proceso; backend/entrada instalada compilados, no ejecutados. Provisión del set
revisado, Db2/SDK/términos/plataforma y aceptación instalada/ISO/ARM64/full siguen
pendientes separados. No se declara I/O RPG persistente, DDS/ABI IBM general,
F09 ni producto completo por esta conexión. Ver el cierre vigente en resume.

## D07EM — CLI perfil3 C/RPG/COBOL (25/10/2026)

Completados check-config, compile, inspect, build-image e inspect-image para RPG
y COBOL, con la misma interfaz C existente y language desde la Config. Comandos
reales compilan y enlazan fuentes propias; inspección sin compilador. Publicación
a destino nuevo, validación exacta de contratos/pins/recursos antes del constructor
y conservación de archivos/enlaces. No carga, aprobación de ejecución o catálogo.
[Contrato CLI y código pendiente del host](architecture/D07EM-resource-language-cli.md).

**PASS:**31 pruebas distintas/10 nuevas (9 de CLI multilenguaje y1 parser), Clippy
estricto, formato focalizado y compilación TUI. Incluye13 casos C anteriores,
4 parsers y5 paquetes;2 preparadores ignored no ejecutados. Setup inicial
corregido: Path.parent y frontend abort del build sustituido por el rlib unwind
exacto de cargo test compiler-artifact. La ayuda explicita ese requisito; no se
cambiaron herramientas ni configuración del host.

CLI RPG/COBOL perfil3 ya no es código pendiente. **Sí falta:**contexto caller con
Session única prestada y puerto del motor; configuración/admisión/registro y
composición de carriers ABI3; adaptadores terminal↔job al DSPF1 existente. El
JobDriver actual es PostgreSQL específico, no Db2 ni selección neutral. Decoders,
planes, ownership y adaptadores finitos pueden desarrollarse/revisarse sin activar
runtime. Approval no se obtiene de un hash o booleano del cliente.

**NOT_RUN en esta tanda:**carga/invocación de imágenes, JobSession/Worker/CALL y
registro instalados, espera humana/F09/equivalentes, motor real/Db2, ISO/full/
ARM64/musl/XML y TUI completo. La carga aislada C/RPG/COBOL conserva sus cierres
anteriores D07EI/EK/EL, sin contarlos como pruebas nuevas. ABI2, cinco archivos F09,
ajenos, base, nueve bundles previos y reservas preservados. Formato global no
aprobado; SLS/TIMI excluidos y TN5250/Code for IBM i futuros diferidos.

## D07EL — COBOL fuente→objeto→imagen→recursos ABI3 (25/10/2026)

Cerrado el recorrido aislado con GnuCOBOL3.2.0 existente: fuente propia IS INITIAL
RESRUN/RESCOUNT→objeto real→paquete→imagen ELF→loader→invocación COBOL nativa con
imports fijados a Session SQL sintética y Exchange DSPF finito. Una revisión de
fuente suma20 frente a1 y produce COUNT0→20 frente a0→1; otro job empieza en0.
No módulo COBOL estático en el host ni wrapper presentado como ejecución del
lenguaje. [Contrato y frontera](architecture/D07EL-cobol-resource-image.md).

**PASS:**58 pruebas distintas/8 nuevas, Clippy estricto con feature, formato de13
archivos Rust modificados y compilación TUI. Cuatro casos basales ignored no se
ejecutaron: corrupción nativa deliberada y tres generadores de fixtures. ABI2
conserva formatos/entradas; sus8 regresiones COBOL ejecutables pasan. Nuevos
casos: CF/CA/cancelación, tipos exactos, scopes/budget/A3, SQL incierto sin salida
parcial/replay, versiones, módulo ocupado, drain y dos generaciones reales de
libcob con estado nuevo. La construcción comprueba libcob inactivo antes/después.

Host3 COBOL y L400COBSVC3 propios, sin reinterpretar host2/C. Estado privado por
job/versión, Runtime/Lease y módulos existentes, init/dispose/drain/tidy explícitos.
NODELETE implica cierre **lógico**, no descarga física del código. Se usaron
bibliotecas ya disponibles; ninguna instalación o cambio de host. El aviso
conocido libxml212/209 permanece y XML sigue NOT_RUN.

**Código pendiente:**CLI RPG perfil3 y CLI COBOL perfil3 (`srv400c resources`
sigue C-only); puente JobSession↔Scope/puerto SQL, provisión Registry/manifiestos/
configuración y registro/load en host instalado; transporte terminal↔job con
ownership DSPF y cancelación. Los adaptadores de lenguaje C/RPG/COBOL ejecutados
en proceso no implementan automáticamente ese host.

**NOT_RUN:**runtime instalado/Worker/CALL/espera humana/F09 o equivalentes, motor
real/Db2, ISO/full/ARM64/musl/XML y TUI completo. Sólo fuentes propias y fixtures
privados; sin red, credenciales o permisos nuevos, cambios de seguridad o datos
personales. Cinco archivos F09, ajenos, ocho bundles previos y base exacta
preservados; nuevo respaldo incremental. Formato global no aprobado; SLS/TIMI
excluidos y Code for IBM i/TN5250 futuros diferidos.

## D07EK — RPG fuente→objeto→imagen→invocación ABI3 (25/10/2026)

Cerrado el recorrido aislado RPG-FREE1: el frontend del proyecto emite cuerpos
nativos, Rustc produce el ET_REL, el nuevo productor lo enlaza con entradas C ABI3
y el loader existente mapea la imagen e invoca RUN/COUNT e imports de recursos.
Dos revisiones de fuente demuestran COUNT0→1 y20→21, con otro job aislado en20.
No se atribuye al objeto la ejecución del Service estático de D07EJ: esta feature
no lo enlaza. [Contrato, evidencia y frontera](architecture/D07EK-rpg-resource-image.md).

**PASS:**42 pruebas distintas/5 nuevas, Clippy estricto con feature, formato de9
archivos Rust modificados y compilación TUI. Flujo real en proceso: RPG cargado→
import Rust fijado→misma Session SQL sintética/Exchange DSPF finito del caller.
CF/CA/cancelación, packed18/CONST/REFERENCE/indicador, tipos/budget/scope,
A3 tardío/SQL incierto sin salida parcial/replay, versiones y lifecycle. La
regresión ABI2 falló inicialmente por exigir libm residente no requerida por la
imagen; corregido el fixture para capturar su clausura real, luego7/7PASS, sin
cargar bibliotecas nuevas ni relajar admisión. ABI2 conserva formatos/validador.

Perfil administrado Rust/RPG existente: runtime ya residente verificado,
RTLD_NOW/LOCAL/NODELETE, estado privado por job/versión y cierre **lógico**, no
promesa de descarga de código Rust. Hashes/pins no autorizan binarios arbitrarios;
Approval exige revisión propia explícita. No cambios de host ni dependencias.

**Código pendiente:**CLI perfil3 RPG (srv400c resources sigue siendo C-only),
adaptador ABI3 COBOL, puente JobSession↔Scope/puerto SQL, provisión/configuración
Registry/manifiestos y registro/carga en host instalado, transporte terminal↔job
con ownership DSPF/cancelación. Son faltantes de desarrollo, distintos de pruebas.
GnuCOBOL disponible queda siguiente: no se compiló/ejecutó COBOL en esta tanda.

**NOT_RUN:**runtime instalado/Worker/CALL/espera humana/F09 o equivalentes, motor
real/Db2, ISO/full/ARM64/musl/XML y TUI completo. Sólo fuentes propias y fixtures
privados con objetos/xattrs sintéticos; sin red/credenciales/políticas del host.
Cinco archivos F09, ajenos, cadena y reserva256MiB preservados. Formato global no
aprobado; SLS/TIMI excluidos y Code for IBM i/TN5250 futuros diferidos. Db2 separado
sin nueva adquisición, consultas o términos. Respaldo únicamente incremental.

## D07EJ — RPG nativo estático con recursos del perfil3 (25/10/2026)

Implementados adaptador tipado RPG-FREE1→imports Rust→misma Session SQL sintética/
Exchange DSPF y productor/empaquetado de objeto nativo. El frontend existente
emite cuerpos de procedimiento Rust que Rustc compila y se ejecutan enlazados en
el host de tests; no intérprete de AST ni wrapper C presentado como RPG.
La misma fuente produce un ET_REL real con Config, firmas/modos y hashes fijados.
**Ese objeto empaquetado no se cargó/ejecutó ni tiene entrada C ABI3**: su imagen,
thunk y loader siguen pendientes. [Contrato y faltantes de host](architecture/D07EJ-rpg-resource-adapter.md).

**PASS:**31 pruebas distintas/8 nuevas, Clippy estricto con feature, formato
focalizado y compilación TUI. Casos nuevos: CF/CA/cancelación, packed18 exacto,
indicador/CONST/REFERENCE, jobs/versiones/reclaim, referencia obsoleta, tipos/
scopes/budget, A3 tardío y SQL incierto sin salida parcial/replay. El fallo inicial
identificó selección ambigua del rlib y una comparación de firmas incompleta;
se corrigió con compiler-artifact de Cargo y contraste completo fuente↔Config
antes del compilador. ABI2 válido conserva representación; perfil2 vacío junto a
descriptor2 se rechaza explícitamente. No se cuentan repeticiones ni emisión de
fuente/compilaciones como pruebas extra. Formato global sigue no aprobado.

**COBOL ABI3 NOT_RUN y sin implementar aquí:**cobc GnuCOBOL3.2.0 existente responde
--version, sin instalar nada; no hubo compilación ni ejecución de programa COBOL.
Faltan host/frames/copybooks, shims y lifecycle libcob propios del perfil3; no se
atribuyen a C o RPG. Para el host instalado del perfil3 falta código JobSession↔
Scope/puerto SQL, provisión/configuración Registry/manifiestos y registro/carga de
objetos, además del transporte terminal↔job; la lista distingue esto de pruebas.

**No ejecutado:**runtime instalado, Worker/CALL, espera humana, F09/equivalentes,
Db2 real, ISO/full/ARM64/musl/XML y TUI completo. Sólo roots/objetos/xattrs y drivers
sintéticos, sin red/credenciales/cuentas/políticas del host. Cinco archivos F09,
ajenos, cadena y reserva256MiB preservados. SLS/TIMI excluidos, Code for IBM i/
TN5250 futuros; Db2 separado sin nuevas consultas/SDK/términos. Respaldo incremental.

## D07EI — loader C ABI3 ejecutado en proceso (25/10/2026)

Implementados Approval explícito de fuente propia, mapping y asociación de
símbolos ABI3, registro del grafo, estado nativo privado por job/versión y
lifecycle explícito sobre el Resident existente. El circuito construye imagen
propia→ROOT C→STEP Rust fijado→misma Session SQL sintética/Exchange DSPF del
caller→copy-out exacto. Las imágenes se cargaron y sus callbacks/entradas se
**ejecutaron realmente**, dentro del ensayo aislado expresamente delimitado.
[Contrato, auditoría y límites](architecture/D07EI-resource-c-loader.md).

**PASS:**34 pruebas distintas/7 nuevas, Clippy estricto con la feature, formato
focalizado y compilación TUI. Los7 casos nuevos cubren CF/CA/cancelación, jobs y
versiones con buffers distintos, referencia obsoleta, drain/dispose/unload,
expectativas/staging inválidos, scopes ajenos, argumentos/presupuesto, A3 tardío
y SQL incierto sin salida parcial/replay. La primera compilación detectó acceso
privado del helper de tests y un import sobrante; corregidos antes del ensayo.
La auditoría con hashes precede a cada versión ejecutada del test. No se cuentan
repeticiones, compilaciones ni generadores como pruebas nuevas. Formato global
sigue no aprobado; TUI completo/gates instalados no ejecutados.

**Frontera conservada:**solamente fixture.c/image-shim.inc y generador propios,
SQL sintético y Screen finito. Session local con database/interactive_log y
gestores de runtime None; no data::JobSession, red/sockets/servidor, Worker/CALL,
espera humana, señales, caídas inducidas, historial/recuperación F09 o equivalentes.
Sólo raíces, objetos y xattrs sintéticos; ninguna cuenta, credencial o política
del host modificada. ABI2 y cinco archivos F09 intactos. No es sandbox C.

**Código aún pendiente:**asociación/configuración del host instalado y transporte
interactivo, registro/load de objetos instalados y adaptadores COBOL/RPG ABI3.
Este resultado no certifica Db2 ni aceptación instalada/ISO/full/ARM64/musl/XML.
Db2 sigue separado con hash/términos/adquisición pendientes, sin consultas nuevas.
SLS/TIMI excluidos, Code for IBM i/TN5250 futuros. Cadena previa y reserva256MiB
preservadas; nuevo respaldo sólo incremental, sin duplicar bundles completos.

## D07EH — imagen C ABI3 y preflight del loader (25/10/2026)

Implementado el paso paquete→shim ABI3→imagen ELF enlazada→Bundle canónico→
inspección/preflight contra Config y Receipt fijados. La CLI añade build-image e
inspect-image, sin reemplazos ni catalogación. Preserva todo el contrato SQL/DSPF,
pins, firmas y estado; verifica metadata/exportaciones/ELF y rechaza dependencias,
inicializadores y perfiles cruzados. ABI2 separado; no soporte COBOL/RPG inferido.
[Contrato, frontera y próximo paso](architecture/D07EH-resource-c-images.md).

**PASS:**28 pruebas distintas/13 nuevas (15 Rust y13 Python), Clippy estricto,
formato focalizado y compilación TUI. C y enlace de imagen reales; validación
puramente en proceso, sin cargar ni ejecutar las imágenes ni callbacks. El test
inicial no compiló por nombre de campo erróneo del fixture; corregido, recibo
conservado. No se repiten las60 pruebas nativas D07EF ni se hereda su calificación.
Formato global sigue no aprobado; TUI completo y gates instalados no ejecutados.

**Desarrollo pendiente:**loader ejecutor ABI3 (mapping/símbolos, lifecycle de
estado y enlace con host revisado), adaptadores COBOL/RPG. El Admission actual
es sólo datos verificados, no autorización nativa ni recursos resueltos.
**NOT_RUN y fuera del alcance actual:**dlopen/callbacks/calls de imágenes,
JobSession/Worker/CALL instalados, espera humana y F09/equivalentes. El documento
separa el ensayo aislado mínimo propuesto, riesgo y comando aún no implementado;
no se presume aprobación ni se reintenta la operación denegada desconocida.
Db2 mantiene hash/términos/adquisición pendientes, sin consultas a rutas fallidas.
ISO/full/ARM64/musl/XML no calificados; SLS/TIMI excluidos, Code for IBM i/TN5250
futuros. Reserva256MiB, cadena previa y cinco archivos F09 conservados; respaldo
sólo delta de código, sin copias completas.

## D07EG — productor/paquete/CLI C ABI3 de recursos (25/10/2026)

Cerrado el recorrido de construcción aislada: configuración versionada completa,
headers/bindings reales D07EF, compilación C11 y enlace parcial, paquete canónico
separado y CLI `srv400c resources check-config/compile/inspect`. Verifica requisitos
SQL/DSPF, pins, firmas, estado, hashes y símbolos fuertes ELF del target antes de
aceptar el artefacto. Rechaza contratos cruzados y preserva destinos existentes;
no ejecuta el módulo, resuelve recursos ni lo registra como programa/servicio.
ABI2 conserva formato y productor válidos; se corrige su rechazo de profile2
indebidamente etiquetado ABI2. [Contrato y flujo reproducible](architecture/D07EG-resource-c-artifacts.md).

**PASS:**15 pruebas distintas (7 Rust y8 Python;14 nuevas), Clippy estricto,
formato focalizado y compilación TUI. Compilador C real/CLI real; módulo sólo
construido e inspeccionado. Los fallos iniciales de prefijos reservados y del
fixture ABI2 sin `<stddef.h>` se corrigieron y conservaron como evidencia local;
no se cuentan repeticiones ni el generador de datos como pruebas adicionales.
Formato global sigue no aprobado, sin reformatear ajenos. Sin dependencias nuevas.

**Pendiente de desarrollo:**imágenes/loaders ABI3 y asociación con el host revisado,
adaptadores COBOL/RPG. **Aceptación separada:**JobSession/Worker/CALL/terminal
instalados/espera humana y F09 siguen excluidos, sin operaciones equivalentes;
Db2 real e ISO/full/ARM64/musl/XML no calificados. Db2: candidato preciso CLI12.1.5.0
Mod5 FP0/Update94858 aportado por coordinación; adquisición inaccesible con causa
no especificada, hash/LI/LA/notices aún pendientes, sin inferir login ni descargar.
GNUx86 no acredita Alpine/ARM. Véase [insumo Db2](plan/db2-driver-prerequisites-20261024.md).
Reserva256MiB, fuentes únicas y cadena de código conservadas; sólo delta incremental.
SLS/TIMI excluidos y Code for IBM i/TN5250 futuros diferidos.

## D07EA — imágenes RPG-FREE1 prestadas,25/10/2026

## D07EF — primer adaptador nativo C del perfil3 (25/10/2026)

Implementado y ejecutado C ABI3→imports fijados de proveedores Rust→Session SQL/
Exchange DSPF del caller→C. Conserva datos exactos CF/CA/cancelación, transacción
compartida explícita caller/callee, A3/E2, presupuesto y copy-out conjunto. ABI2
mantiene header/representación; no cast, credenciales, nueva conexión ni callback
raw SQL/DDS. [Contrato y camino crítico](architecture/D07EF-native-resource-c.md).

**PASS:**60 pruebas distintas/9 nuevas, Clippy estricto, formato focalizado y
compilación TUI. SQL sintético declarado, C real enlazado en proceso; no motor ni
runtime instalado. Formato global sigue no aprobado y no se reformatearon ajenos.
Faltan productores/empaquetado/CLI/loaders del perfil3 y adaptadores COBOL/RPG,
distintos de JobSession/Worker/CALL/terminal instalados todavía excluidos.
F09/cinco archivos intactos, sin reconstruir ni repetir su operación. Db2: revisión
sólo de evidencia existente precisa CLI12.1Linuxx86-64GNU, fixpack/paquete/términos
sin fijar; no descargas ni aceptación. ISO/full/ARM64/musl/XML no calificados;
SLS/TIMI excluidos y Code for IBM i/TN5250 futuros. Cadena previa y reservas preservadas.

## D07EE — referencia PRTF verificada antes del productor (25/10/2026)

Corregida una aceptación errónea reproducida: pedir ORDAPP/REPORT admitía un
snapshot canónico de OTHER/REPORT. Ahora referencia solicitada y modelo recibido
deben coincidir, preservando case/espacios y resolución LIBL existente. El fixture
real de catálogo/OUTQ confirma rechazo antes del productor y sin salida; el flujo
válido conserva páginas, totales exactos y consulta del spool. No nueva capacidad.
[Contrato, evidencia y frontera hacia preliminar](architecture/D07EE-prtf-request-identity.md).

**PASS:**28 pruebas distintas/3 nuevas, Clippy estricto, formato de archivos
modificados y compilación TUI. Reproducción anterior FAIL conservada; formato global
sigue no aprobado, sin reformatear ajenos. GNU1.99.0 persistente, sin instalaciones.
JobSession/Worker/CALL/terminal instalados y F09 no ejecutados ni reformulados;
Db2 sigue pendiente de SDK/términos, no sustituido por PG. ABI3 nativa aún ausente;
ISO/full/ARM64/musl/XML no calificados. Preservación de fuentes/cadena previa y
reserva256MiB; respaldo de código sólo delta sobre D07ED, sin copias completas.

## D07ED — recursos caller-owned SQL/DSPF en servicios Rust (25/10/2026)

Implementado el préstamo versionado de la misma Session y del DSPF autorizado del
caller en el grafo de servicios propios. Un servicio anidado consulta SQL,
presenta el resultado y devuelve la edición CF; CA conserva datos originales y
cancelación no copia cambios. Caller/callee controlan explícitamente la misma
transacción: no COMMIT reservado a la raíz, limpieza al retornar ni replay.
A3/E2, fijación de identidad/versión, presupuesto compartido, aislamiento de jobs
y rechazo tras resultado incierto permanecen efectivos en proceso.

Detalle, fuentes IBM, contrato y fronteras: [D07ED](architecture/D07ED-borrowed-caller-resources.md). Descriptor3/perfil2
son explícitos; ABI2 y productores nativos anteriores no se reinterpretan.
Checkout recuperado desde objetos publicados en `afde1b20`, con1037 inputs
anteriores comprobados y otros worktrees/cinco archivos F09 intactos.

**PASS local:**12 casos funcionales y127 regresiones afectadas; Clippy estricto,
formato de archivos modificados y compilación TUI. SQL usa driver sintético
expresamente declarado, no motor real. Toolchain GNU persistente Rust1.99.0:
el1.99.1 privado usado anteriormente no sobrevivió al reinicio de `/tmp`; no se
instaló ni ejecutó un reemplazo descargado. No se presenta como upgrade completado.
**Formato global no aprobado:** wrapper intenta home de rustup no escribible;
entrada directa detecta diferencias ajenas y módulo loader no materializado.
No se reformateó código ajeno para ocultar ese límite. TUI suite completa no
repetida; se compiló el consumidor sin cambios propios.

**Pendiente:**adaptador instalado de `data::JobSession`/host y transporte interactivo,
no aceptar el fixture como instalación ni prometer atomicidad PF/LF con un motor.
F09/Worker/CALL/espera humana, Db2 real y fuentes403 no ejecutados. Faltan transporte
nativo de este perfil y grupos/definiciones múltiples; ISO/full, ARM64, musl y XML
no se califican aquí. AUTL y registro17/sidecars intactos; SLS/TIMI excluidos,
TN5250/Code for IBM i futuros. Publicación sólo WIP/PR17 draft contra develop;
no merge, tags, Actions ni despliegue.

## D07EC — CLI/configuración de artefactos prestados (25/10/2026)

`srv400c borrowed` conecta los cuatro productores existentes con configuración
versionada, `check-config`, `compile --emit package|image` e `inspect`. Construye
desde fuentes propias y verifica datos; no carga imágenes, resuelve targets ni
activa/cataloga servicios. La entrada estática COBOL/RPG anterior se conserva.
Detalle: [D07EC](architecture/D07EC-borrowed-artifact-cli.md).

El circuito de desarrollo CLI queda separado de integración instalada y contextos
SQL/DDS aún sin contrato de transporte definido en este perfil. A3/E2 y presupuesto
son contratos transportados; F09/Worker/CALL, AUTL y registro17 no cambian. Db2 sigue
pendiente; no se afirma ISO/full/ARM64/musl/XML. Nuevo cierre local, sin reintento
de GitHub tras el401; respaldo incremental y fuentes anteriores preservados.

## D07EB — imágenes propias Rust con contexto prestado (25/10/2026)

Se completa el productor Rust y su consumo nativo en grafos RPG↔Rust del perfil
local acíclico ya definido; los cuatro productores C/COBOL/RPG/Rust tienen ahora
construcción de imágenes propias bajo fixtures. Firmas, referencias fijadas,
A3/E2, estado privado y presupuesto cooperativo compartido conservados. Se corrige
el rechazo sticky de imports no declarados capturados y se verifica retiro del
estado tras unwind controlado, sin deshacer efectos previos. No ABI IBM general.
Detalle: [D07EB](architecture/D07EB-borrowed-rust-images.md).

Código y calificación local separados de CLI/contextos SQL/DDS e integración
instalada aún pendientes. F09/Worker/CALL/equivalentes excluidos; AUTL/registro17
intactos. Db2 pendiente SDK/términos; ISO/full/ARM64/musl/XML no calificados.
Los cuatro checkpoints desde el último remoto conocido permanecen locales por
HTTP401 previo; no se reintentó GitHub ni se transfirieron nuevos respaldos.

[Contrato D07EA](architecture/D07EA-borrowed-rpg-images.md) completa compilación,
paquete, imagen y consumidor RPG propios con DCL-PR fijados. El bridge C2 mantiene
objetos/allocators Rust dentro de la imagen, comparte presupuesto del host y
preserva A3/E2, estados privados y cierre lógico NODELETE. Requiere frontend y
dependencias exactos compatibles con unwind; preparación sólo en target privado,
sin cambiar perfiles del repo. Rechazos de esquema/ABI/prototipos, límites,
capacidad y revocación tardía son explícitos; no copia parcial ni rollback.
55 pruebas únicas PASS (8 nuevas/47 regresiones),1 generador no ejecutado;
Clippy core/frontend, formato y check TUI PASS.
Falta productor nativo de fuente Rust, comandos/configuración y contextos SQL/DDS.
F09/cinco archivos, AUTL y registro17 intactos. Sin Worker/CALL instalado, Db2,
pools físicos ni aceptación ISO/full/ARM64/musl/XML. Sólo Cloud local; commits
pendientes de publicación, sin reintentar GitHub tras401. Futuros diferidos fuera.

## D07DZ — imágenes nativas COBOL prestadas,25/10/2026

[Contrato D07DZ](architecture/D07DZ-borrowed-cobol-images.md) cierra generación,
paquete e imágenes GnuCOBOL propias con imports prestados. Dos imágenes ejecutan
productor/consumidor real con decimal exacto, A3/E2, estados privados y presupuesto
único. Runtime residente/ops/generación explícitos; guards, records y leases
validados, retiro/dispose y cierre lógico sin prometer unload físico. El puente
local COBOL ABI2 no castea C/ABI1 ni adopta callbacks por nombre del proceso.
78 pruebas únicas PASS (9 nuevas/69 regresiones); un caso de quarantine ejecutado
aparte,3 casos manuales no ejecutados. Clippy estricto, formato y check TUI
PASS. XML212/209 sigue sin calificar. Falta código de imágenes
prestadas RPG/Rust, comandos/configuración y contextos SQL/DDS; aceptación
instalada separada. F09/cinco archivos, AUTL y registro17 intactos; sin Worker/CALL,
Db2, pools físicos, ISO/full/ARM64/musl. Desarrollo local; GitHub no se reintentó
sin acceso renovado después del401. Futuros diferidos fuera.

## D07DY — imágenes nativas C ABI2 del perfil prestado,25/10/2026

[Contrato D07DY](architecture/D07DY-borrowed-c-images.md) cierra compilación,
paquete, imagen y consumo en proceso de productores C propios del perfil
prestado. Dos ELF cargados con aprobación explícita ejecutan imports fijados en
el grafo mixto; preservan A3/E2, presupuesto único y estado privado. Carrier y
contrato se validan antes del mapping. Reutiliza residencia/leases/drain/dispose
y unload anteriores; errores no prometen rollback ni limpieza nativa en Drop.
59 pruebas únicas PASS (9 nuevas/50 regresiones),2 casos manuales ignorados;
Clippy estricto, formato y check TUI PASS; aceptación instalada separada.
Faltan imágenes/empaquetado prestados COBOL/RPG/Rust, comandos/configuración y
contextos SQL/DDS; sus adaptadores estáticos siguen disponibles. F09/cinco
archivos, AUTL y registro17/sidecars intactos; integración instalada separada,
sin Worker/CALL, Db2 ni pools físicos. XML/ISO/full/ARM64/musl sin calificar;
futuros diferidos y SLS/TIMI/LIC fuera del bloque.

## D07DX — grafo multilenguaje del perfil prestado,25/10/2026

[Contrato D07DX](architecture/D07DX-mixed-borrowed-graph.md) compone productores
propios Rust/C/COBOL/RPG en un único grafo fijado/acíclico, con A3/E2, estados
tipados privados, presupuesto compartido y Runtime/Lease explícitos. Un paquete
cerrado de datos valida todos los artefactos/contratos y el pin de raíz antes de
factories; sólo enlaza registros ya revisados, sin cargar binarios. El fixture
nativo mixto ejecuta un diamante con callee C compartido. Un defecto de unwind
Rust reproducido/corregido impide publicar éxito y exige retiro explícito de la
instancia afectada, incluso vía callback COBOL; sin rollback prometido.
60 pruebas únicas PASS (13 nuevas/47 regresiones),3 generadores ignorados.
Clippy estricto, formato y check TUI PASS.
Faltan imágenes/empaquetado nativos y comandos/configuración del perfil,
contextos SQL/DDS e integración instalada. F09/cinco archivos, AUTL y registro17/
sidecars intactos; sin Worker/CALL instalado, Db2 o pools físicos. Aviso libxml
212/209 conservado; XML e ISO/full/ARM64/musl no calificados. Futuros fuera.

## D07DW — productores COBOL con imports prestados,25/10/2026

[Contrato D07DW](architecture/D07DW-cobol-borrowed-imports.md) completa generación
de shims/copybooks, host y frames explícitos del perfil prestado con el
Runtime/Lease existente. Productor/consumidor GnuCOBOL reales ejecutan imports
fijados/acíclicos, presupuesto compartido y A3/E2, estado privado por job/versión
y locales reinicializados. Aceptación del frame íntegro bajo el guard; errores
no copian parcialmente ni revierten efectos previos. Valida estado, módulos,
leases y cierre explícito. El contrato anterior conserva sus fuentes generadas.
50 pruebas únicas PASS (10 nuevas/40 regresiones), Clippy estricto, formato y
check TUI en el recibo;
aviso libxml2.12/2.9 conservado y XML sin calificar. Faltan mezcla de productores,
empaquetado/comandos/configuración instalados y contextos SQL/DDS del perfil.
F09/cinco archivos, AUTL y registro17/sidecars intactos; no Worker/CALL instalado,
Db2, pools físicos ni aceptación ISO/full/ARM64/musl. Futuros diferidos fuera.

## D07DV — productores C con imports prestados,24/10/2026

[Contrato D07DV](architecture/D07DV-c-borrowed-imports.md) completa headers y
adaptador C ABI2 explícito para descriptor2/contexto prestado. Productor y
consumidor C propios enlazados realmente llaman el mismo grafo con dependencias
fijadas, A3/E2, estado privado y presupuesto compartido. Valida tablas completas,
inputs y copias antes de publicar; errores/capacidad conservan efectos previos,
sin rollback prometido. ABI1 se conserva y sus headers rechazan el perfil nuevo.
45 pruebas únicas PASS (10 nuevas/35 regresiones),2 generadores ignorados;
Clippy estricto, formato y check TUI en el recibo. No ABI IBM general ni sandbox C.
COBOL prestado, mezcla de productores y empaquetado/integración instalados aún
requieren código. F09/cinco archivos, AUTL y registro17/sidecars intactos;
sin Worker/CALL, ISO/full/ARM64/musl, Db2 o pools físicos. Futuros diferidos fuera.

## D07DU — productores RPG con imports prestados,24/10/2026

[Contrato D07DU](architecture/D07DU-rpg-borrowed-imports.md) completa el primer
bloque de lenguaje del perfil D07DT: parser explícito, emisión nativa RPG y
adaptador de productor/consumidor con firmas y dependencias fijadas. Pasos,
llamadas de servicio y profundidad local/externa comparten presupuesto; no se
reinicia por servicio. Conserva A3/E2, copias completas validadas y estado por
job/versión. Dos módulos RPG propios compilados ejecutan importaciones reales,
con decimal exacto, parámetros/retornos, límites y efectos previos retenidos.
60 pruebas únicas PASS (8 nuevas/52 regresiones); Clippy estricto core/frontend y
check TUI en el recibo. Un caso de literal reproducido y corregido evita reescribir
datos de usuario durante emisión. El perfil anterior conserva módulos idénticos.
Faltan C/COBOL prestados e integración/empaquetado instalados de este perfil;
no ABI IBM general ni SQL/DDS implícitos. F09/cinco archivos, AUTL y registro17/
sidecars instalados intactos; sin Worker/CALL. Aceptación ISO/ARM64/musl, Db2,
pools físicos y futuros diferidos siguen separados.

## D07DT — imports acíclicos de productores Rust propios,24/10/2026

[D07DT](architecture/D07DT-borrowed-producer-imports.md) añade descriptor2/ABI
borrowed-imports-v1, entradas nativas tipadas con contexto prestado y perfil1
incluido en el artefacto. Grafo explícito de dependencias fijadas por nombre/ID/
digest/export completo, validado antes de factories; sin ciclos/reentrada,
autoload o globals implícitos. Estado A3/E2 del manager existente, verificación
del grafo en entrada/aceptación y presupuesto cooperativo compartido de trabajo,
llamadas y profundidad durante una invocación. Agotamiento capturado no publica
salidas; revocación retiene también errores privados, efectos anteriores quedan.
Productores Rust compilados propios ejecutan raíz→intermedio→hoja y una ruta
directa a la misma hoja. PASS40 pruebas únicas (9 nuevas/31 regresiones), Clippy
estricto expandido y formato; check TUI en el recibo. No es ABI binaria IBM ni
emisión C/COBOL/RPG de este perfil: esos adaptadores/contextos siguen pendientes.
Registro17 instalado/sidecars, F09/cinco archivos, AUTL y recibos sin cambios;
sin instalación/Worker/CALL, Db2/pools físicos ni futuros diferidos.

## D05DB — registro calificado de jobs, componente en frío, 24/10/2026

[D05DB](architecture/D05DB-qualified-job-registry.md) añade el codec de estado
calificado biblioteca/nombre+OBJID y conversión explícita16→17 en bytes. Conserva
jobs/resultados, contexto, referencias JOBD/CLS, routing, series, cursores y
presupuestos; mismos nombres en bibliotecas distintas no colisionan. Registro y
consulta exactos comparten decisiones existentes, sin reemplazo de IDs.
El formato16 se lee como QSYS sin escritura/recovery. Sólo se serializa la
conversión con estado sin claims activos o incertidumbre sin reconocer; ese
predicado NO acredita quiescencia física. El caller de estos fixtures aporta
inputs offline propios. El runtime instalado rechaza17 antes de recovery: no
migración instalada, sesiones/pools/logs externos ni dispatcher alternativo.
PASS17 pruebas únicas (5 nuevas/12 regresiones), Clippy estricto, formato y
check TUI; límites en el contrato; F09/cinco archivos intactos, AUTL y
caducidad/cuotas de recibos sin cambios, Db2/pools físicos y futuros fuera.

## D13E — inventario readonly PTF de staging, 24/10/2026

[Contrato y límite](architecture/D13E-ptf-staging-inventory.md) conecta archives .tar.gz/.tgz del formato D13A/B
con biblioteca y pantalla de inventario. Reutiliza el verificador acotado, conserva
metadatos y muestra integridad de staging sin firma o rechazo explícito. No
extrae/instala payloads ni deduce estado instalado de un log. F6/F7 no lanzan
mantenimiento; D13C intacto.27 pruebas dirigidas PASS; Clippy estricto y formato
PASS. Imports dentro de productores siguen pendientes de
perfil de contexto explícito; no se amplía context:none ni se rodea F09.
ISO/full/ARM64/musl, firmas/instalación, Db2 y pools físicos continúan separados.

## D07DS — imports RPG desde BNDDIR local, 24/10/2026

[Contrato y frontera](architecture/D07DS-directory-service-imports.md) conecta el consumidor RPG nativo con servicios
propios seleccionados explícitamente por firma completa y directorio fijado.
Valida tabla/registros antes de construir, revalida dependencias antes de entrar y
aceptar respuestas/errores, sin carga automática ni rollback de efectos nativos.
A3/E2 y lifecycle existentes; API con Owner autenticado, sin exponer sesiones.
Cliente compilado consume COBOL y RPG reales bajo fixtures privados.9 pruebas
focalizadas PASS (4 nuevas +5 regresiones), Clippy estricto/formato/TUI check PASS. Imports de
productores, dependencias binarias generales e integración instalada siguen
pendientes; no se ejecuta ni reformula F09/Worker/CALL. Aceptación ISO/ARM64/musl,
Db2, pools físicos y funcionalidades futuras conservan sus límites.

## D07DR — loader local COBOL/RPG y bindings SRVIMG, 24/10/2026

[Contrato y límites](architecture/D07DR-managed-service-images.md) completa construcción/carga de artefactos propios
COBOL/RPG con ABI C, firmas completas y revisión explícita de procedencia y runtime
residente, sin autenticar por hash. Estado A3/E2, scope libcob y disposición
explícitos; cierre gestionado lógico con código residente hasta salir el proceso.
CRTSRVPGM/DSPSRVPGM y BNDDIR reconocen SRVIMG como datos y fijan imagen/paquete/
contrato sin activar código ni adoptar runtime (CMD101).82 pruebas únicas PASS; Clippy
estricto y formato de archivos afectados PASS. Fixtures compilan y
consumen procedimientos nativos propios; integración instalada y loader operativo
siguen pendientes. F09/Worker/CALL y sus cinco archivos intactos; Db2, pools
físicos, ISO/full/ARM64 y XML sin calificar. Futuros diferidos sin cambios.

## D07DQ — loader C local en proceso, 24/10/2026

[Contrato y frontera](architecture/D07DQ-local-c-image-loader.md) añade carga real de imágenes C propias freestanding,
con recibo revisado por el host, integridad y firmas completas, estado privado
por job/versión, disposición y descarga explícitas. A3/E2 existentes; no autentica
por hash ni carga recibos externos automáticamente. Rechaza dependencias/imports,
init/fini, TLS, IFUNC y relocaciones dinámicas.69 pruebas únicas PASS en fixtures
propios; no equivale a aceptación instalada. Loader COBOL/RPG y conexión de
imagen con comandos/catálogo/BNDDIR siguen como código pendiente; no hay dispatcher
alternativo ni ejecución de F09/Worker/CALL. Otros bloqueos y futuros sin cambios.

## D07DP — paquetes SRVPGM COBOL/RPG y BNDDIR local, 24/10/2026

[Contrato y límites](architecture/D07DP-language-service-packages-bnddir.md) completa los modos de construcción de servicios COBOL
libres y RPG del subconjunto nativo, con recetas de estado/firmas exactas y hashes.
CRTSRVPGM/DSPSRVPGM admiten sus paquetes; CRTBNDDIR/DSPBNDDIR y L400BNDSRV fijan y
revalidan referencias, OBJID, artefactos y contratos. El directorio es un *FILE/BNDDIR
local inmutable, no ABI/BNDDIR IBM general. CMD100; A3/E2 intactos.
Los fixtures consumen los objetos propios exactos preenlazados; no cargan bytes
del catálogo. Loader, imports generales y activación instalada siguen pendientes;
no se ejecutan F09, Worker/CALL, Db2 ni pools físicos. Aceptación ISO/full/ARM64
separada; funcionalidades futuras diferidas.

## D07DO — paquete SRVPGM C y catálogo local, 24/10/2026

[Paquete local](architecture/D07DO-service-package.md) añade `c400c --srvpgm`, declaración C forzada y exigencia
de símbolos en enlace parcial. Produce un `*FILE/SRVPKG` no ejecutable, con
receta/hashes y contrato completo; CRTSRVPGM lo convierte en servicio privado
nuevo, DSPSRVPGM lo consulta y L400BNDSRV valida el contrato fijado por digest.
El fixture consume ese paquete con entradas C ya enlazadas y binder A3/E2 real;
ningún módulo del catálogo se carga ni ejecuta. CMD99, autoridades y publicación
normal existentes, sin reemplazo ni nueva recuperación/historia.
Modos SRVPGM COBOL/RPG, BNDDIR, loader e integración instalada siguen ausentes.
No ABI IBM general ni aceptación ISO/full; F09/Worker-CALL, Db2 y pools físicos
intactos. Las funcionalidades futuras siguen diferidas.

## D07DN — consumidor RPG nativo DCL-PR, 24/10/2026

[Imports RPG](architecture/D07DN-rpg-service-client.md) completa productor y consumidor RPG compilados sobre el
binder A3/E2: prototipos escalares explícitos, llamadas desde cuerpo/procedimientos,
retornos tipados/void y copy-out conjunto bajo guard final. Referencias externas
usan snapshots; aliases de salida se rechazan antes de despachar. No AST ni
loader. El consumidor real verifica estado por job y errores/revocación sin
revertir efectos previos del productor ni copiar respuestas rechazadas.
El subconjunto DCL-PR queda implementado; modos/comandos SRVPGM, empaquetado y
loader siguen ausentes. No RPG/ABI IBM general ni aceptación instalada. F09,
Worker-CALL, Db2 y pools físicos intactos; funcionalidades futuras diferidas.

## D07DM — procedimientos RPG nativos de servicio local, 24/10/2026

[Exports RPG](architecture/D07DM-rpg-service-adapter.md) genera entradas directas de procedimientos y sus firmas,
con globales privados por job/versión y locales nuevos por llamada. VALUE/CONST
son entradas; referencias escalares usan COPY_IN_OUT independiente, sin alias
externos. CHAR/PACKED/IND/INT16 y retornos tipados/void se validan exactamente.
Consumidor C compilado y consumidor Rust llaman los procedimientos RPG reales
mediante el binder A3/E2; revocación tardía bloquea copy-out/diagnóstico, sin
revertir efectos nativos. No AST ni invocador de globales del main como export.
D07DN añade imports/consumidor RPG local DCL-PR; modos SRVPGM/comandos y loader
siguen sin implementar. No ABI IBM general ni aceptación instalada/ISO/ARM64/Alpine.
F09/Worker-CALL, Db2 y pools físicos intactos. Features futuras siguen diferidas.

## D07DL — servicios COBOL nativos y libcob explícita, 24/10/2026

[Adaptador COBOL](architecture/D07DL-cobol-service-adapter.md) genera copybooks/shims formales, conserva firma completa y estado
L400TXT1 privado y conecta consumidor/procedimientos GnuCOBOL reales al binder A3/E2.
Runtime propio del hilo: init/tidy explícitos, módulos distintos anidados, sin
reentrada al mismo, tidy sólo tras disponer todas las instancias/calls; registros
viejos no adoptan otro ciclo. Sin init/cleanup nativos en Drop ni loader del catálogo.
Dos jobs y dos ciclos reales; revocación y VALUE alterado rechazan frame completo,
con efectos previos conservados.6tests nuevos +39regresiones PASS (45);2generadores
ignored. Modelos de lifecycle separados del escenario nativo. Aviso libxml212/209
conservado; XML sin validar. CHAR>255/contextos no soportados se rechazan.
Pendientes: RPG de servicio; modos SRVPGM c400c/cob400c, registro/paquetes/comandos,
loader operacional e integración instalada F09. No ABI IBM/ISO/full/ARM64/musl.

## D07DK — adaptador C de servicios, 24/10/2026

[Adaptador C](architecture/D07DK-c-service-adapter.md) conecta productor y consumidor C reales con firmas/binder y A3/E2:
headers generados, spans formales canónicos, estado residente privado y un guard
final de autoridad antes de escribir bytes/longitudes C. No carga código del catálogo.
POST/READ nativos comparten total/contador por job; ECHO transporta decimal exacto
mayor que2^53 e indicador. Errores de contrato/capacidad/solapamiento/metadata nativa
rechazados sin copy-out ni reversión de efectos previos. Feature de fixture explícita.
PASS:8pruebas nuevas +31regresiones (39); generador ignored, no contado como producto.
En el corte D07DK faltaban COBOL/RPG de servicio; D07DL/D07DM añaden sus
productores/adaptadores locales, sin afirmar ABI IBM general. Loader/CRTSRVPGM/BNDDIR e integración instalada aún pendientes; F09 intacto.

## D07DJ — exports y binder estático local, 24/10/2026

[Binder local](architecture/D07DJ-static-service-binder.md) conecta manifiesto/artefacto autorizado, firma completa de import/export,
resolución explícita y parámetros formales VALUE/COPY_OUT/COPY_IN_OUT al Manager
A3/E2 residente. Valida tipos exactos y salida/retorno conjuntos; versiones
registradas del mismo provider coexisten sin adoptar estado. Consumidor nativo
Rust POST/READ real bajo fixtures, no un wrapper del main/global API RPG.
No carga ni ejecuta bytes del catálogo: payload completo debe coincidir con el
registro estático del host, sin atestación por hash. No ABI IBM ni adaptadores
multilenguaje/loader ELF generales; esos siguen siendo desarrollo ausente.
F09/Worker-CALL instalados, Db2 y pools físicos intactos; aceptación real aparte.
PASS focalizado: 11 pruebas nuevas del binder y regresión de las20 de residencia;
Clippy estricto de biblioteca y compilación TUI, sin aceptación instalada.

## D07DI — servicios residentes A3 + E2, 24/10/2026

[D07DI](architecture/D07DI-service-residence-a3-e2.md) implementa el diseño aprobado por Andrés a las 13:42:30 UTC:
Owner del Session/peer existente, autoridad/NSS y versión en entrada/copy-out,
estado residente por job/imagen, contención/reentrada Busy y cierre explícito
en drenaje sin interrumpir código ni revertir efectos. Handles antiguos no se
reviven por reemplazo/rollback; no hay reconstrucción/replay automáticos.
Consumidor RPG nativo generado, estado COUNT1→2 y decimal exacto; otro job aislado.
Fixtures usan catálogo/autoridades reales del peer actual, sin dispatcher/historial.
No nuevo loader/exports/ABI general o ejecución instalada: provider/imagen son
asociación explícita del host confiable, no atestación por hash. F09/Db2/pools
físicos/credenciales/host intactos; futuros y SLS/TIMI fuera. Cierre libera estado
al host; no certifica limpieza de recursos externos ni aceptación ISO/ARM64/full.

PASS focalizado: 20 pruebas nuevas, Clippy estricto, check TUI y formato/diff.
No aceptación instalada o ABI multilenguaje general por estos resultados.

## D07DH — propuesta ABI local de servicios y consistencia CL, 24/10/2026

Cierre de opciones: autoridad A1 construcción/A2 activación/A3 por invocación y
copy-out; estado E1 por llamada/E2 privado por job-versión/E3 grupos nombrados.
Registro histórico D07DH: se recomendó **A3 + E2** antes de la decisión del
usuario. La aprobación y el núcleo implementado posteriores están en D07DI arriba.
La propuesta incluye efectos/riesgos y la matriz de insumos de otros frentes;
no se identificó otro circuito sustantivo cerrable con los contratos actuales.
Este cierre sólo documenta opciones; no repite tests o cambia la política.

[D07DH](architecture/D07DH-local-service-abi-proposal.md) delimita representación, firmas/versiones,
referencias frente a copy-out, contexto/lifecycle y riesgos de un binder local.
Reutiliza contratos existentes sin afirmar ABI IBM/ILE o servicios implementados.
En ese corte autoridad/revocación y estado requerían decisión; D07DI implementa
el diseño aprobado después. El documento histórico no añade comandos o loaders.
Se corrigió un defecto del decoder administrado CL: source debe coincidir con
input_0_source, como los produce CRTCLMOD. Reproducido FAIL antes; 8 pruebas
focalizadas PASS después (1 nueva), Clippy estricto y check TUI. ABI/entry/versiones
sin cambios; sólo se rechaza metadata contradictoria, no se publica ni ejecuta
Worker/CALL. F09/Db2/pools físicos intactos; DDS sigue bloqueado en fuentes403.
La propuesta y sus pruebas futuras no son aceptación instalada ni ABI general.

## D07DG — DDS condicionado/SFLCTL: contrato pendiente, 24/10/2026

[D07DG](architecture/D07DG-dds-conditions-sflctl-spec.md) contrasta parser/modelos/bindings reales y fuentes primarias.
Las dos páginas nuevas IBM Condition 7–16 y SFLCTL devolvieron HTTP403; no se
reintentaron ni se usaron versiones/API/PDF alternativos. Las cuatro páginas
SFLSIZ/SFLPAG/SFLDSP/SFLDSPCTL denegadas en D07BU tampoco se solicitaron.
La especificación fija evidencia parcial, gramática abierta, indicadores/evaluación,
relación control/subfile, cambios de código necesarios y pruebas futuras, separando
propuestas locales de reglas IBM aún no leídas. Falta semántica suficiente para
un subconjunto funcional: no se modifica código, no hay wrappers o éxito simulado.
Requiere texto oficial autorizado completo de condiciones/continuidad y operaciones
SFL; no ampliar accesos. Sólo validación documental; pruebas de implementación
no ejecutadas. No es un bloqueo F09: ese circuito instalado permanece separado.

## D07DF — transporte DSPF de bytes, 24/10/2026

[D07DF](architecture/D07DF-dspf-byte-transport.md) implementa ambos roles sobre un canal Read/Write suministrado,
con framing existente de 1 MiB, job/op/secuencia fijados, imagen/eventos acotados,
cierre explícito y fallo terminal sin replay/reconexión. JobTransport es el
Transport real de Exchange; TerminalTransport devuelve Frame reales. Fixtures
recorren bytes fragmentados, Session/Exchange y consumidor RPG interpretado.
PASS: 15 pruebas nuevas y Clippy estricto; TUI compilada, formato/diff verificados.
No activa servicio, terminal o Worker/CALL. La provisión autenticada del canal,
asignación de operation, event loop y cancelación asíncrona siguen ausentes.
Conectar serve_connection/execute_request toca historial F09: esa integración
queda excluida, sin dispatcher alternativo ni cambios a sus cinco archivos.
Autoridad D07DE intacta; no aceptación instalada/ISO/full ni DDS/ABI general.

## D07DE — autoridad y lifecycle DSPF en proceso, 24/10/2026

[D07DE](architecture/D07DE-dspf-authority-lifecycle.md) une D07DD al L400DSPDSP/catálogo/autoridades actuales. Operación
preparada de un uso, ID/digest/manifiesto y job/UID/perfil fijados; revalidación
antes de cada present/read y de aceptar Enter/CF/CA. Staging externo sólo se
publica tras el check final, sin adoptar reemplazos, nuevo contexto o reintentos.
Preserva el CPF realmente recibido. El handler actual envuelve sus errores como
CPF0001; protocolo/modelo/identidad/canal/driver siguen errores locales sin
inventar equivalencias CPF. No cambia CPF global ni caché FFI. Consumidor RPG
interpretado real recibe el wire autorizado y calcula decimales exactos.
Sin dispatcher/historiador, Worker/CALL, terminal instalada, nueva credencial/grant,
roles host, Db2/pools/writers o fuentes denegadas. No cierre DDS/ABI general ni
aceptación ISO/ARM64/full; F09/cinco archivos intactos. CMD98/wire previos sin cambios.

PASS focalizado: 13 pruebas nuevas, 11 regresiones Exchange y 44 checks C;
Clippy estricto y check de TUI. Aceptación instalada/ISO/full no ejecutada.

## D07DD — intercambio DSPF del programa en proceso,24/10/2026

[Contrato D07DD](architecture/D07DD-dspf-program-exchange.md) fija ownership, ciclo present/read, copia de registros,
CA/cancel/EOF y errores usando Session/DisplayPlan y L400TXT1/L4DRSP1 existentes.
API Rust Exchange con driver explícito: Enter/CF válidos publican el conjunto
completo; CA y cualquier salida sin éxito conservan los registros del programa.
Límite de eventos y preflight antes del driver; sin reconexión o reintento.
PASS24 Rust distintos/11 nuevos y44 controles C reales; core/componente Clippy,
formato y check TUI. Consumidor C aporta SDK, recibe CF/CA real y cálculo decimal
exacto; no respuesta mock. Grafo de fixture sin libl400/historial.
Matriz distingue referencias IBM indexadas disponibles (páginas403/PDF502 no
reintentados) de decisiones locales; sin copiar código propietario o prometer
compatibilidad DDS/EXFMT general. Job/terminal instalado, contexto/autoridad y
mapping CPF siguen sin contrato operacional/código completos: no sólo tests.
F09/cinco archivos, Worker/CALL, Db2/pools/writers/host intactos; futuros diferidos.

## D05DA — traslado autorizado de spool pendiente,24/10/2026

[D05DA](architecture/D05DA-spool-routing.md) completa `CHGSPLFA SPLF(n) OUTQ(LIB/OUTQ)` para Ready/Held.
Conserva número, productor, contenido/digest, clave/cola original de admisión y
hold individual; origen *CHANGE (otro productor *ALL), destino *CHANGE vigente.
No vuelve a admitir, ejecutar ni imprimir. Repetir clave original revalida *USE
sobre la ubicación actual antes de devolverla; revocación no revela destino.
STATUS/OUTQ son excluyentes, destino explícito, CMD98/F4; modo local rechaza OUTQ.
El [corte reconciliado](plan/development-cut-20261024.md) distingue los cierres de esta noche de desarrollo
faltante y aceptación instalada. No se extiende el perfil de reportes cerrado.
F09/cinco archivos, Db2 y pools físicos intactos; sin writer/Worker/CALL/host.

## D07DC — reportes RPG nativos,24/10/2026

[Perfil nativo RPG PRTF](architecture/native-rpg-reports.md) completa productor `rpg400c`, configuración
PRTFPGM2, main generado, traslado de SRC autorizado y metadata CMD97.
Reutiliza PRTF/catalogación/autoridades y spool existentes. El subconjunto free
puro calcula una cabecera DS opcional y una lista ordenada explícita de DS detalle;
no implementa WRITE dinámico, SQL/I/O de archivos, RPG general ni ABI ILE.
La configuración y PARMVAR deben coincidir; RESULTVAR no se combina con reportes.
El main recibe clave y parámetros tipados y sólo usa el canal heredado del job.
C/COBOL mantienen el esquema PRTFPGM1. Fixture nativo en proceso:4filas/2páginas,
NETSUM exacto9007199254740992.20/QTYSUM10; argumentos1.25/3 producen3.82/12.
Entradas inválidas/desbordamiento no admiten spool. Main ELF compilado e
inspeccionado, nunca ejecutado. Worker/CALL, aceptación instalada, ISO/ARM64/Alpine,
Db2 e integración transaccional SQL/PF/spool siguen pendientes; F09 intacto.

## D07DB — configuración y main de programas PRTF,24/10/2026

[D07DB](architecture/D07DB-prtf-program-main.md) completa el perfil nativo PRTFPGM1 C/COBOL:
configuración JSON desde SRC autorizado, pin de contenido PRTF/plan, bindings,
main generado y export de registro de contexto en el runtime. CRTPGM/CRTCBLPGM
transportan RPTSRCFILE/RPTSRCMBR, registran referencia/ID/hashes y revalidan antes
de publicar; frontends reciben --prtf-config en artifact-only. CMD96.
El main exige una clave explícita y sólo usa el canal autenticado heredado.
C/COBOL del mismo objeto enlazado ejecutados en proceso hasta DSPSPLF real bajo
fixture:4filas/2páginas/9007199254740992.20. Main ELF compilados e inspeccionados,
NO ejecutados; Worker/CALL e integración instalada siguen sin calificar.
PASS60 Rust distintos/14 nuevos, Clippy estricto runtime/frontends, formato,
builds y check TUI/binario. Se corrigieron límites/versiones, default F4 *NONE,
firma C y colisión del nombre de entrada; fallos anteriores conservados.
Este perfil C/COBOL ya no carece de main/config/registro/traslado de SRC. Falta
aceptación instalada con runtime/frontend/CMD96 actualizados y autoridades reales.
RPG nativo PRTF, combinación SQL/PF/spool y ABI general no forman parte del perfil:
siguen como desarrollo aparte. F09/cinco archivos, Db2/pools físicos intactos.

## D07DA — preparación de entrada PRTF y enlace,24/10/2026

[D07DA](architecture/D07DA-report-program-entry.md) cierra una pieza separable de entrada/glue PRTF:
ReportPlan::validate y el colector rechazan contratos estructurales antes de
invocar al productor. CatalogedPrinter::run_native presta el ABI1 C/COBOL y sólo
retorna un informe completo; el envío posterior sigue siendo explícito.
Se corrigió una ausencia de build: el helper C ahora integra el runtime default,
y C/COBOL enlazan ese artefacto. libl400.a contiene su símbolo público verificado.
PASS65 Rust distintos/6 nuevos, Clippy estricto core+PRTF, rustfmt, check TUI/binario
y build GNU del runtime. Native C/COBOL ejecutados; RPG interpretado en regresión.
No es main/contexto instalado: aún falta selección/configuración PRTF y registro
de contexto en entradas de programas, dependencias/versiones y uso por el job.
Worker/CALL, activación, terminal e impresión física no ejecutados. Validar el
layout no anticipa datos, overflow o límites finales: se siguen comprobando al
producir/cerrar. F09/cinco archivos, Db2 y pools físicos intactos; XML no calificado.

## D07CZ — creadores DSPF/PRTF y lifecycle mínimo,24/10/2026

[D07CZ](architecture/D07CZ-format-creators.md) implementa CRTPRTF/CRTDSPF desde miembros SRC autorizados:
validación DDS real, colisiones, *CMD/*LIB vigentes, publicación normal *FILE con
ID nuevo y *PUBLIC *EXCLUDE, sin REPLACE. L400DSPDSP añade snapshot DSPF;
DSPOBJD muestra ambos atributos. CMD95, mismo payload L400FMTFILE1.
Circuitos aislados crear/consultar/consumir: PRTF hasta DSPSPLF con 2páginas y
NETSUM9007199254740992.20; DSPF hasta edición y envío de entrada en memoria.
C/COBOL nativos y RPG interpretado ahora usan CRTPRTF en sus fixtures reales.
PASS26 Rust distintos/6 nuevos, Clippy estricto core, rustfmt y check TUI/binario.
Sin fallos en esta tanda; no aceptación instalada/ISO/ARM64 ni pruebas de recovery.
DDS no usa XML. Aviso libxml212/209 sólo en runtime COBOL existente, sin cambiar
bibliotecas host ni afirmar XML validado. F09/cinco archivos, Db2 y pools intactos.
Faltan glue/entrada y uso instalado de pantallas/reportes; DDS condicionado/SFLCTL
requiere contrato respaldado. Reemplazo/borrado con referencias no calificados.

## D07CY — productores de lenguajes y PRTF catalogado,24/10/2026

[D07CY](architecture/D07CY-language-prtf-catalog.md) conecta colector L400TXT1, contexto prestado C/COBOL ABI1 y
adaptador de Execution RPG con PRTF real y spool. L400DSPPRT lee el payload
canónico L400FMTFILE1 de *FILE reales con NSS/USE/Read; L400PRTF revalida
ID/digest y OUTQ vigente antes de admisión. CMD94, sin nuevo formato o permisos.
C y GnuCOBOL nativos y RPG interpretado ejecutados bajo fixture hasta DSPSPLF:
4filas/2páginas/NETSUM9007199254740992.20/QTYSUM10. Público RuntimeSession real
con transporte privado a handlers reales; no daemon instalado ni historial.
PASS20 Rust distintos/9 nuevos:6 flujos de lenguaje/catálogo,9 API/colector,
2 regresiones del spool y3 metadata. Clippy estricto core,rustfmt y check
TUI/binario PASS; calificación aislada, no aceptación instalada.
Fallos iniciales de build y SIGSEGV del loader conservados; runtime COBOL retenido
hasta fin del proceso arregla la corrida conjunta. Aviso libxml212/209 intacto, XML
no validado. Creadores/publicación PRTF y glue/entrada/CALL instalados aún faltan;
no se confunden con la lectura catalogada probada. F09/Db2/pools intactos.

## D07CX — registros PRTF al spool existente,24/10/2026

[D07CX](architecture/D07CX-prtf-spool-integration.md) conecta buffers L400TXT1 con CompiledFile/renderer PRTF
reales y L400SPOOL por RuntimeSession prestada. Valida el informe entero antes de
enviar; conserva páginas/FF y totales exactos, limita bytes y verifica recibo
OUTQ/actor/estado/longitud/digest. Un intento por objeto, sin replay automático.
Circuito real bajo fixture hasta WRKSPLF/DSPSPLF Ready/Held; sin writer/worker,
CALL, recuperación/historiador global o F09. API Rust/glue, no nueva ABI general.
PASS8 pruebas Rust nuevas:6 API y2 integración de spool, sin fallos.
Clippy estricto core,rustfmt y check completo TUI/binario PASS.
Uso instalado multilenguaje/PRTF catalogado/impresión e ISO siguen pendientes.
Pools, Db2 y cinco archivos F09 intactos; futuros diferidos y SLS/TIMI fuera.

## D05CZ — decisiones capturadas de mensajes vigentes,24/10/2026

[D05CZ](architecture/D05CZ-message-decision-detail.md) cubre un hueco R06 independiente: L400DSPMDE/F8 en detalle
muestra origen MSGF y actores de envío/respuesta/confirmación ya almacenados,
con severidad original y fecha ACK sólo si fue registrada. Snapshot único,
autoridad Read/NSS/IDs/CMD93 actuales, sin writes ni consulta de retirados.
Severidad/filtros ya estaban implementados; no se rehacen. No es un nuevo log,
historial o recuperación; log operacional integral sigue parcial y F09 intacto.
PASS43 Rust distintos/8 nuevos:5 servicio,35 UI y3 metadata. Clippy estricto
core/TUI,rustfmt y check de TUI/binario PASS; sólo calificación aislada.
Pools cerrados no se reabren, Db2 sin insumos, futuros diferidos y SLS/TIMI fuera.

## D05CY — consola de pools y revisión conjunta,24/10/2026

[D05CY](architecture/D05CY-pool-console-reconciliation.md) cierra administración lógica desde WRKPOOL/F4/menú: árbol,
caps/rutas, revisión de ambos stores y cambios confirmados con autoridades actuales.
Reconciliación sólo de LaunchError sin proceso/contexto y binding exactos; resto
retenido, sin replay ni escrituras del scheduler. Gate físico previo a claim intacto,
aun con configuración vacía: join/enforcement todavía ausentes.63Rust/12nuevos,
Clippy core/TUI,formato/checkTUI PASS. JSON/servicio reales en fixtures, recibos
sintéticos y TestBackend; sin worker/CALL/F09/host/terminal instalado.
Incluye corte R01–R15 que separa código faltante de aceptación/entorno; siguiente
frente independiente a delimitar: log operacional/eventos/severidad, sin F09.
Db2 objetivo pendiente, D1 cerrado, futuros diferidos y SLS/TIMI excluidos.

## D05CX — pools persistentes conectados al batch autenticado,24/10/2026

[D05CX](architecture/D05CX-persistent-authenticated-pools.md) añade store de metadata v1 y conecta SBMJOB,
materialización de cursores, asociación previa a CALL y settlement/reap del owner.
Autoridades/NSS y pins existentes, sin credenciales/permisos nuevos. CAS persistente
bloquea acceso tras resultado incierto; no reintenta ni adopta metadata externa.
PASS22Rust/10nuevos,Clippy estricto/rustfmt/checkTUI. Servicios/hooks y JSON reales
en fixtures; imagen C compilada sólo para admisión, executor/PID sintéticos,
sin *PGM/worker/historial/F09 ejecutados. La apertura posterior prueba metadata,
no recuperación de scheduler activo o reboot. Gate físico explícito antes de
claim: configuración presente requiere backend join/enforcement aún no implementado.
Administración completa en consola, efectos físicos y aceptación instalada siguen
pendientes. D1/Db2/F09 excluidos, sin reintentos403; sólo Cloud y futuros diferidos.

## D05CW — gestión jerárquica de pools y membresía en fixture,24/10/2026

[D05CW](architecture/D05CW-pool-hierarchy-membership.md) conecta un manager de pools al Scheduler real:
árbol/caps agregados, referencias con generación, rutas JOBQ/SBS fijadas,
asociación de claims Starting y retiro ante LaunchError conocido sin proceso.
Backend incluido en memoria con CAS atómico; rechazo completo de sobreasignación,
ciclos, rutas/encarnaciones obsoletas y cambios sobre membresías ocupadas.
No se modifica decoder D05CV, admisión del scheduler, JSON/schema16, autoridad
o runtime. Caps/configuración y asociaciones lógicas, no reserva física ni PID
movido: persistencia de pools, launch/reap y pertenencia/enforcement reales siguen
pendientes. Sin cgroups/servicios/instalación/host/F09/cinco archivos/equivalentes.
Db2 sin reintentos403; D1 cerrado, futuros diferidos fuera.
PASS16Rust/12nuevos,Clippy estricto/rustfmt/checkTUI; sólo fixtures propios.

## D05CV — contrato físico de pools y decoder real,24/10/2026

[D05CV](architecture/D05CV-physical-pool-contract.md) conecta parámetros QINTER/QBATCH con límites
acotados ya existentes y valida antes de escrituras del prototipo. Corrige el
getter que convertía `io.weight` no numérico y datos inválidos en defaults:
lectura tipada, `max` y overrides conservados; conversión legacy incompatible
falla explícitamente.15Rust/9nuevos,Clippy estricto/formato/checkTUI/SBMJOB PASS.
No cgroups/procesos/servicios reales: decoder/contrato funcionales, política
sólo propuesta hasta provisión y membresía/efectos verificados. Pools completos,
capacidad, jerarquía y runtime autenticado siguen pendientes; WRKSYSSTS host NULL
sin cambios. F09/cinco archivos y equivalentes intactos; Db2 insumos pendientes,
sin reintentos403. D1 cerrado, sin instalación/Andrex/features futuros.

## D13D — planificación lógica de versiones PTF,24/10/2026

[D13D](architecture/D13D-ptf-version-planning.md) completa el componente puro R14 de cadenas explícitas
origen→destino: revisión de aplicación ordenada, IDs activos únicos y retiro del
último nivel; planes obsoletos rechazados, sin mutar el escenario recibido.
PASS15Rust/11nuevos,Clippy estricto/formato y check de TUI/consumidor PTF existente.
Sólo valores en memoria: no inventario instalado, firma, payload o rollback de
datos; APYPTF/RMVPTF/precheck siguen no disponibles por D13C. F09/cinco archivos
y equivalentes intactos. No servicios, instalación, procesos, cgroups o SDK.
D1 cerrado; [lista única de insumos Db2](plan/db2-driver-prerequisites-20261024.md) pendiente,
sin reintentos403. Recursos físicos/pools, mantenimiento operacional y aceptación
instalada/ISO/ARM64/full siguen pendientes; futuros diferidos fuera del alcance.

## D05CU — presupuesto declarado de JOBQ en consola,24/10/2026

[D05CU](architecture/D05CU-jobq-declared-as-console.md) conecta WRKJOBQ opción4 a consulta,
edición/revisión/confirmación y retiro del presupuesto AS existente; ID fijado,
reservas y jobs conservados, sin métricas físicas o reenvíos. PASS32Rust/13nuevos,
Clippy/core/TUI,formato/checkTUI; scheduler/JSON y paneles reales en proceso,
sin ejecutores/servicio/terminal. Aceptación instalada y recursos físicos pendientes.
D1 sigue cerrado. [Revisión Db2](plan/db2-driver-prerequisites-20261024.md): CLI/SDK/crates ausentes
en rutas/caches revisados y3API oficiales HTTP403 sin reintentos. Driver real,
paquete/términos/plataforma/contrato y aceptación pendientes; ningún Db2 simulado.
F09/cinco archivos/equivalentes intactos; sin instalación/conexiones/seguridad.

## D04G — orquestación/modelos comunes y listado D1 cerrado,24/10/2026

[D04G](architecture/D04G-shared-data-orchestration.md) cierra el listado finito del contrato
integrado actual: FileDefinition/nombres/texto comunes,Operations con23 hooks
obligatorios y frontend CL/DDS compartido; API PG anterior delegada y SQL intacto.
PASS52Rust/13nuevos,Clippy/formato/checkCL/C/COBOL/TUI. No quedan interfaces de
este listado aplazadas a otro refactor: el proveedor Db2 debe implementarlas y
aceptarlas contra el motor real. R07/F06/migración y aceptación instalada siguen
pendientes; no soporte Db2 por fixtures. F09/cinco archivos intactos y excluidos.

## D04F — motor y sesión por puertos internos,24/10/2026

[D04F](architecture/D04F-data-engine-session-ports.md) conecta el servicio interactivo/batch,
SQL/registros, catálogo e integridad a Engine/JobSession, con adaptador delegado
PostgreSQL. Apertura y ownership por job,23 rutas y SQL/DDL existentes conservados.
PASS37Rust/6nuevos,Clippy/formato y checkCL/C/COBOL/TUI; fixtures de contratos,
ningún motor o sistema instalado. D1 sigue parcial dentro del proveedor;
Db2 real pendiente. F09/cinco archivos intactos y sin ejecución/equivalentes.

## D04E — frontera común de datos,24/10/2026

[D04E](architecture/D04E-data-provider-boundary.md) separa tipos/errores y el puerto de
colisiones del proveedor, ya usado por DDS, fuentes, áreas de datos y mensajes.
Conserva JSON/NULL/DEC63 y dialecto/consultas PostgreSQL; no instala ni conecta
Db2. PASS39Rust/11nuevos,Clippy/formato y checkCL/C/COBOL/TUI. D1 sigue parcial:
Job/motor/SQL/PF-LF/journal aún tienen acoplamientos PG; driver Db2 y aceptación
real siguen pendientes. F09/cinco archivos intactos, sin equivalentes ni ejecución.

## D07CU — productor COBOL SQL nativo,24/10/2026

[D07CW](architecture/D07CW-cobol-authenticated-job-sql.md) implementa el adaptador SQL
parametrizado al canal heredado del job y la entrada/contexto del programa COBSQL2.
cob400c y CRTCBLPGM/F4 ya transportan SQLPREFIX y enlazan un programa final.
Pruebas del driver en proceso y COBOL nativo con transporte en memoria; no motor
SQL real ni aceptación instalada/Db2. Es código desarrollado, con aceptación
real todavía pendiente; F09 y sus cinco archivos permanecen excluidos.

[D07CV](architecture/D07CV-cobol-sql-module-integration.md) integra el productor COBSQL2
en cob400c, el transporte/registro del worker CRTCBLMOD y la selección explícita
Ctrl+F4 en PDM/SEU. Compone un módulo ET_REL con su puente y contexto ABI1;
rechaza usarlo como programa sin caller SQL. El adaptador parametrizado a la
sesión autenticada del job todavía requiere desarrollo; SQL real/Db2 e
instalación/ISO/ARM64 siguen pendientes. F09 intacto y sin ejecución.

[D07CU](architecture/D07CU-cobol-sql-native-producer.md) compila fuentes COBSQL2 arbitrarios a archivo nativo
con fuente original/generada, puente/header y contrato conjunto, logs y BUILD_OK
sólo tras validar objetos/símbolos/miembros. Sin registro o ejecución instalada.
Expone ABI1 existente: entry por dirección del puntero, callback por valor.
PASS273Rust/8nuevos,Clippy/formato; GnuCOBOL/C real, SQL sintético. Falta integrar
productor/contexto en cob400c/worker/PDM/SEU y aceptar motor/Db2/sistema instalado.
F09/cinco archivos/equivalentes intactos, musl cerrado, features futuros diferidos.

## D05CT — consola operativa de JOBQ,24/10/2026

[D05CT](architecture/D05CT-job-queue-dispatch-console.md) conecta WRKJOBQ y GO CMDSYS7 a consulta tipada,
confirmación de hold/release y edición del cupo existente. OBJID opcional en
controles protege la cola revisada; metadata89, scheduler16/ABI/wire intactos.
Conserva jobs/políticas, no detiene activos, no reenvía controles inciertos y
rechaza cola reemplazada. Componentes reales en proceso y CL/C con transporte
sintético; falta aceptación de CMD89/sesión/roles/terminal/jobs instalados.
PASS35Rust/25nuevos,Clippy/formato; F09/cinco archivos/equivalentes intactos,
sin servicios/instalación/activación.
Recursos físicos/pools, Db2, integración y PTF operacional siguen incompletos;
musl cerrado, SLS/TIMI excluidos y features futuros diferidos.

## D05CS — prioridad de despacho de jobs pendientes,24/10/2026

[D05CS](architecture/D05CS-pending-dispatch-priority.md) completa CHGJOB JOB(número) JOBPTY(1..99) para envíos
ordinarios Queued/Held: API, servicio autenticado, metadata, CLI/CL y aliases de
build. Conserva número/FIFO, RUNPTY/política/límites/holds y aging ganado acotado;
rechaza miembros de series/cursors y jobs activos/finales antes del ejecutor.
PASS 22 Rust/14 nuevos, Clippy/formato y sintaxis build; scheduler/JSON y CL
nativo con transporte sintético. No se activan servicios ni catálogo. Aceptación instalada, ISO/ARM64/full pendientes.
F09/cinco archivos/equivalentes excluidos; musl cerrado, Db2 pendiente,
SLS/TIMI fuera y Code for IBM i/TN5250 futuros diferidos.

## D07CR — depurador local accesible desde SEU,24/10/2026

[D07CR](architecture/D07CR-seu-local-debug-dialog.md) conecta F22 al debugger puro del buffer actual,sin guardar ni
compilar. Formato FREE/COLUMN explícito,F5 inicia una vez,pasos/breakpoints/ayuda,
EOF/UI error y retorno con estado del editor intacto.88Rust/18nuevos,Clippy/formato
PASS;GNU previo,panels en proceso,root vacío. App/eventos compilados;terminal y
PDM/SEU instalados no ejecutados. F09/cinco archivos/equivalentes excluidos.

No sólo faltan pruebas:inputs externos de este driver,SQL/I/O instalado,ABI/ILE,
Db2,pools/recursos físicos,journal/recovery y apply/rollback PTF siguen parciales
o ausentes. Hay código de instalador/ejecución;falta integración/aceptación general,
no se declaran inexistentes. Musl D07CQ cerrado,futuros diferidos,SLS/TIMI fuera.

## D07CQ — componentes native-musl calificados,24/10/2026

[D07CQ](architecture/D07CQ-native-musl-component-qualification.md) aplica la aprobación agrupada de8d4ba168:metadata,enlace y
387tests aislados PASS en siete componentes,42ejecutables propios inspeccionados,
4macros musl dinámicas. Corregidos nombre estable del linker,libgcc privado y
orden de búsqueda que causaba SIGSEGV del compilador;fallos/evidencia conservados.
70archivos cacheados/3756fuentes verificados,offline/unjob,766.34MiBobservados,
reservas intactas. Host base GNU,no Alpine/rootfs/release ni motor SQL real.

F09/cinco archivos/equivalentes,worker/CALL/catálogo/audit/history instalados,
activación/instalación y lecturas denegadas siguen fuera. Grupo aprobado completado;
no permiso inferido para runtime/release. Db2/ARM64/ISO/full pendientes,futuros
diferidos,SLS/TIMI excluidos. Misma WIP/PR17draft/develop,sin editar PR/merge/tags/Actions.

## D07CP — COBOL SQL y propuesta musl agrupada, 23/10/2026

[D07CP](architecture/D07CP-cobol-sql-boundaries-musl-proposal.md) corrige el terminador COBSQL2 después de comentarios de bloque,
conservando consultas/hosts y rechazos explícitos. Fallo antes reproducido;
PASS322Rust(246frontend,19GnuCOBOL/recursos,57Session),4nuevos,Clippy/formato.
Compilación/control GnuCOBOL real,SQL sintético;advertencia libxml intacta,XML no
calificado. Sólo toolchain GNU previa para estas pruebas.

Propuesta musl agrupada preparada, pendiente y no ejecutada: lanzadores privados,
metadata,enlace y pruebas propias aisladas/offline;2GiBtmp/32MiBworkspace,unjob,
reservas512/256MiB. No incluye F09/equivalentes,instalación/activación,CALL/worker,
servicios/credenciales/host ni lecturas denegadas. Ninguna ejecución musl adicional
a las dos versiones ya aprobadas. F09 intacto,futuros diferidos,Db2 pendiente.

## D07CO — buffer fuente acotado y versiones musl, 23/10/2026

[D07CO](architecture/D07CO-source-budget-native-versions.md) completa el contrato original de65536bytes/NUL-free en lectura,
edición y guardado SEU: cuenta UTF-8/LF antes de cambiar texto/cursor/undo,
conserva OVR/borrado y rechaza entradas sin truncar. PASS32Rust/9nuevos,
Clippy/formato; handlers sin render, root sintético vacío, no QHST nuevo.

Aprobación de Andrés aplicada exactamente: toolchain/runtime privados ensamblados
(154 archivos,2enlaces); rustc1.99.1 hostx86_64-musl y Cargo1.99.1 exit0 por loader
privado. No builds,linker,otros binarios nuevos o instalación del sistema.
Siguiente sonda metadata-only preparada pero no autorizada/ejecutada; release,
procesos hijos y aceptación instalada pendientes. F09 intacto, futuros diferidos.

## D07CN — carga de fuentes SEU y firmas APK, 23/10/2026

[D07CN](architecture/D07CN-seu-load-and-apk-signatures.md) corrige un defecto R08/F07 reproducido: una carga de texto
fallida ya no se convierte en un buffer vacío editable/guardable. Error persistente,
guards y recarga explícita conservan buffer/undo y read-only. PASS26Rust locales,
5 nuevos, Clippy/formato; TestBackend/fixtures, no ejecución instalada.

Firmas RSA del índice oficial y ambos APK musl/libgcc PASS con OpenSSL existente;
cadena índice→control→payload y rechazos de alteraciones verificados. Bootstrap
por clave oficial HTTPS, sin keyring/offline anchor previo acreditado. Propuesta
privada sigue esperando aprobación: no instalación ni nuevos comandos ejecutados.
F09/cinco archivos intactos, Db2/ISO/full/ARM64 pendientes, futuros diferidos.

## D07CM — depuración RPG/SQL y preparación musl, 23/10/2026

[D07CM](architecture/D07CM-rpg-sql-debugger.md) completa el debugger en proceso de los perfiles SQL ya existentes:
sitios EXEC SQL, pasos/breakpoints, hosts locales/NULL, errores tipados y vista
SQLRPGLE, con Session/SQLSTATE y registros de trabajo explícitos. Sin SQL de
cleanup, reintentos ni atomicidad inventada. PASS467Rust/15nuevos, Clippy/formato
y check TUI; driver SQL sintético, regresiones nativas GNU, no aceptación instalada.

Preparación musl autorizada completada: tres archivos Rust oficiales y dos
runtime APK Alpine, hashes/control/payload/rutas/ELF inspeccionados; nada nuevo
instalado o ejecutado. Loader/libc/libgcc identificados y propuesta privada con
argv exactos para aprobación de instalación/diagnósticos. Firma APK no validada.
F09/cinco archivos intactos, Db2/ISO/full/ARM64 pendientes, futuros diferidos.

## D07CH — productor input/output y enlace RPG real, 23/10/2026

[D07CL](architecture/D07CL-working-record-debugger.md) completa depuración RPG de registros de trabajo en memoria:
InputSession::debug e IoDebugger/View con sitios I/O, pasos/breakpoints, scopes,
variables y flags de archivo. Mismo Engine/codec/CRUD; no nuevo store ni runtime.
PASS344Rust(237frontend+107SourceTools),10nuevos; ejemplo real,Clippy/formato y
check de integración TUI. No aceptación instalada/SQL/nativa/persistente.
Musl oficial1.99.1 revalidado; no instalado aquí. Propuesta de obtención/inspección
155.06MiB pendiente de aprobación, sin descargar archivos de software ni cambiar
acceso. F09 y cinco archivos intactos; Code for IBM i/TN5250 futuros.


[D07CK](architecture/D07CK-rpg-native-musl-release-gate.md) implementa receta native-musl/release offline, recibos Cargo y
gate de artefactos con inspección ABI real sin ejecutar ELF. RC parcial/interna
ya no se anuncia como release calificada; evidencia anterior se preserva.
PASS24Python y281 inputs de producción verificados. Una fixture GNU release
real fue rechazada por ABI; no califica Linux/400 ni musl. Este Cloud sólo tiene
Rustc GNU y carece de std musl (E0463 real): build/gate musl bloqueados por insumos,
sin nuevos permisos/descargas. F09 e integración instalada siguen excluidos.


[D07CJ](architecture/D07CJ-rpg-toolchain-package.md) añade paquete RPG offline con pins/inventario completo,
tar determinista, provisión nueva verificada y config candidata sin activación.
Hooks opcionales userspace/Alpine rechazan target incompatible. PASS28Python y
11 controles reales;5 programas ligados, ninguno ejecutado;163 payloads GNU.
GNU→musl rechazado correctamente; native-musl/release y hito instalado pendientes.
F09/cinco archivos intactos y excluidos; fronteras por circuito documentadas.


[D07CI](architecture/D07CI-rpg-authenticated-compiler.md) integra el productor RPG con configuración opcional cerrada,
descriptor compartido, staging/argv del worker existente, metadata88 CRTRPGPGM
y despacho RPGLE PDM/SEU. Conserva controles de autoridad, revisión y reemplazo.
Pruebas puras y enlace real local son distintos de activación/publicación/CALL
instalados, no ejecutados. F09 sigue excluido; futuros y gates reales pendientes.
PASS:7 contratos puros Root,4 despacho TUI,103 SourceTools;17 comprobaciones
de transporte/enlace real y14 de regresión del productor; build,Clippy y formato.
Se corrigió un prefijo incompatible detectado en el enlace real; cero fallos
pendientes. Ningún ELF final, worker instalado, publicación o CALL ejecutado.


Base publicada `10f0c130f289e6d5192415ca09fd8dde706c4c5b` (D07CG).
[D07CH](architecture/D07CH-rpg-compiler-producer.md) cierra la parte independiente R08/R09/F07 del productor:
rpg400c acepta input/output y bindings explícitos L400RPGARGV1 ligados al SHA256
del fuente. Libraries con pins; imports de FFI reales verificados por Rustc,
ELF final y salida nueva sin overwrite. Nada de contexto, broker o runtime falso.

La biblioteca antigua real tenía Rust1.99.0 y faltaba finish_program. Se construyó
la actual offline con Rust1.99.1, sólo biblioteca desde fuentes publicadas, sin
código F09 pendiente ni ejecución del servicio. Lock raíz corregido únicamente
en source_tools→sha2; no cambió ningún paquete/versión/checksum registry.
PASS:231 frontend +103 source_tools/5 nuevos;15 controles productor,17 objeto y22
archive, Clippy/formato. ELF FREE1862280/COLUMN1871048 bytes con FFI reales y
entrypoint; no ejecutados, sin atributos de catálogo. Runtime viejo rechazado
por Rustc sin salida; source/pins/bindings obsoletos rechazados.

El bloqueo de biblioteca/enlace quedó resuelto. Próximo código: Toolchain/worker
para paths/pins confiables, descriptor desde miembro/revisión autorizados,
argumentos privados, registro/metadata/comando y despacho PDM/SEU. No se activó
ni modificó ese registro. Luego aceptación instalada de publicación/versiones/
autoridad/listados/CALL/contexto/CPF; aún no ejecutada. G07/A03 sigue abierto,
F09/cinco archivos intactos sin equivalente; PF/LF tipados, Db2/ISO/full/ARM64
pendientes. SLS/TIMI excluidos y Code for IBM i/TN5250 futuros fuera del cierre.
Misma WIP/PR17 draft/develop; sin PR edits/merge/tags/Actions, nuevos backups,
credenciales/permisos/host o Andrex.

## D07CG — entrada RPG y objeto ELF de enlace, 23/10/2026

Base publicada `c71ff4743d2d5c884905ac6d00fc118f2793f305` (D07CF).
[D07CG](architecture/D07CG-rpg-entry-object.md) implementa la parte independiente R08/R09/F07 de entrada:
bindings explícitos de argv/globales y resultados tipados, INZ/defaults,
validación completa antes del cuerpo y emisión de main que declara las FFI
existentes. Sin cliente/broker/job/contexto alternativo. `--artifact entry-object`
produce ELF ET_REL real, sin enlace final ni ejecución; no es *PGM/*MODULE aceptado.
El predicate de header ELF se comparte moviendo su lógica sin cambios y
reexportando los mismos nombres; archivo/autoridad/catálogo/versiones intactos.

PASS:231 Rust/8 nuevos,17 controles de objetos y22 del modo archive con callers C
puros, Clippy/formato. ELF FREE77808/COLUMN82448 bytes x86_64, main y export C
presentes; cuatro FFI reales sin resolver, sin reemplazos ficticios. Bindings
puros verifican25.00/18014398509481984.06, orden, límites, defaults y rechazos.
La fixture inicial sobrepasaba el tope original de almacenamiento CHAR; se
corrigió sin ampliarlo. No se ejecutó main nuevo/FFI ni runtime instalado.

Próximo hito: miembro catalogado → PDM/SEU compilar/corregir → CALL sin shell.
Falta enlace real con toolchain/frontend/stdlib/runtime compatibles y validación
del ELF final/contexto/CPF. Después, adaptar productor input/output y transporte
de bindings, registro/metadata y despacho; se mantienen desactivados para no
presentar el relocatable como programa listo. Revisión/autoridad/versión,
publicación/listados/CALL instalados aún no ejecutados. No hay libl400 provista/
verificada para ese enlace en las rutas acotadas revisadas, sin afirmar ausencia
global ni construir una sustituta. F09/cinco archivos intactos sin equivalente,
PF/LF tipados/atomicidad y Db2/ISO/full/ARM64 pendientes; SLS/TIMI excluidos y
Code for IBM i/TN5250 futuros fuera del cierre. Misma WIP/PR17 draft/develop;
sin editar PR/merge/tags/Actions, backups, host/credenciales/permisos o Andrex.

## D07CF — error, localización y corrección de build RPG, 23/10/2026

Base publicada `6a25ea231d94682067b81c3d86240dc35e81eeff` (D07CE).
[D07CF](architecture/D07CF-rpg-compile-diagnostics.md) cierra el circuito local R08/F07: el driver emite diagnóstico
con alias/línea/columna compatible con el parser PDM/SEU existente; el F21 ya
integrado en SEU permite Enter al error, sin referencias parciales y tras
verificar el buffer completo. Unicode/tabs conservan localización sólo por línea;
fuente modificada invalida el salto. STRSEU sólo cambia su texto de estado.

Circuito real PASS: error6:7/offset190 → Frame/F21 → edición localizada → Rustc →
linker/caller C con18014398509481984.06. Una recompilación inválida conserva
los hashes del artefacto anterior, que sigue siendo llamable.223 frontend +98
source_tools,8 tests nuevos y2 existentes del parser puro;22 controles del driver,
Clippy/formato. Dos expectativas antiguas sobre Enter en error se actualizaron;
regresión final sin fallos. Sin cambios de dependencias/locks; build offline.

Próximo hito de producto: miembro catalogado → compilar/corregir → CALL desde
PDM/SEU sin shell. Dependencias exactas: artefacto/entrada/contexto ELF RPG (la
staticlib no sirve al importador actual), registro de compilador/metadata,
revisión/autoridad/catálogo/versiones y validación instalada de publicación/CALL/
listados. No se inventaron esos contratos ni se suplió el runtime por otra ruta.
G07/A03 siguen abiertos; PF/LF tipados/atomicidad y Db2 real, ISO/full/ARM64 siguen
pendientes. F09/cinco archivos intactos sin equivalente, SLS/TIMI excluidos,
Code for IBM i/TN5250 futuros fuera del cierre actual. Misma WIP/PR17 draft/develop;
sin editar PR, merge/tags/Actions, backups, cambios de host/acceso ni Andrex.

## D07CE — fuente RPG a artefacto nativo reutilizable, 23/10/2026

Base publicada `634402e4b7dd3cbb7ce011cd805b25a94fbdd77c` (D07CD).
[D07CE](architecture/D07CE-rpg-native-compiler.md) cierra la construcción ordinaria pendiente de R09/F07:
`rpg-compile` toma una fuente arbitraria FREE1/COLUMN1 y genera biblioteca estática
nativa + header C del mismo programa, sin editar la fixture Cargo. Toolchain/
rlib/deps explícitos; valida antes de crear salida, rechaza overwrite y preserva
logs de fallo sin BUILD_OK. No descarga, instala ni ejecuta el programa.

PASS:22 controles del driver/Rustc/linker/callers C reales,220 Rust del frontend,
Clippy all-targets -D warnings y formato, offline/deps sin cambios. Procedimiento
con DS local y decimal exacto18014398509481984.06; columnas con loops/RETURN y
error en línea22. Entradas/overflow conservan salidas. Warning inicial de Clippy
corregido. No se repitieron regresiones ajenas ni se suman cifras históricas.

PF/LF tienen CRUD persistente real en db.rs; no todo es F09. Puente con RPG sigue
pendiente: schema KEY/DATA vs L400TXT1 tipado, autoridades/catálogo y atomicidad
PF→LF/migración/recuperación sin contrato suficiente. No se agregó otra store ni
se extrajo una ruta que eluda F09. El compilador independiente no acepta por sí
solo R07/R08/R09/G07: *PGM/*MODULE/PDM/SEU/CALL instalados, ABI/ILE general,
debug nativo/SQL/I/O, Db2 real, ISO/full/ARM64 siguen pendientes. F09/cinco archivos
intactos sin equivalente, SLS/TIMI excluidos, Code for IBM i/TN5250 futuros fuera
del cierre actual. Misma WIP/PR17 draft/develop, sin editar PR/merge/tags/Actions,
backups ni cambios de host/credenciales/acceso.

## D07CD — buffers de registros privados RPG, 23/10/2026

Base publicada `041becc2975571da86accb5bfa89e02fdb7ae476` (D07CC).
[D07CD](architecture/D07CD-rpg-local-record-buffers.md) cierra el enlace original R09/F07 entre I/O por registro
y estructuras locales: prototipo léxico explícito con bind_file_scoped, ámbitos
validados antes de ejecutar y buffers privados por llamada/recursión. Reutiliza
las siete operaciones, codec, índices y backends existentes; posición del archivo
compartida, buffer de cada rutina independiente. Referencias y navegador R08
usan identidad procedimiento/DS, sin mezclar homónimos.

PASS: 290 Rust/12 nuevos (220 frontend,56 nativo,14 navegador), Clippy all-targets
-D warnings y formato. Registros en memoria reales y código generado compilado:
grupos duplicados 2 filas/5.00; CRUD y recursión 4 filas/21.25. Paridad de efectos y
errores bajo 32 budgets. SQL con respuestas sintéticas conserva scope local y
separa ROLLBACK SQL de filas en memoria; **no motor/Db2 ni persistencia PF/LF**.
Correcciones de metadata/expectativas de tests conservadas en evidencia.

R09/R08/G07 y aceptación instalados siguen parciales: ABI/ILE/prototipos, driver/
autoridad/revisión PDM/SEU, debug nativo/SQL/I/O, Db2/ISO/full/ARM64 pendientes.
F09/cinco archivos intactos sin equivalente, SLS/TIMI excluidos y fuentes denegadas
sin reintento. **Code for IBM i/TN5250 siguen futuros**, fuera del cierre actual,
sin cambios en sus artefactos. Misma WIP/PR17 draft/develop, sin PR edits/merge/
tags/Actions/backups o cambios de host/credenciales/acceso.

## D07CC — estructuras calificadas locales RPG, 23/10/2026

Base publicada `748014217728669b2c4d00e1b646893c6854118a` (D07CB).
[D07CC](architecture/D07CC-rpg-local-structures.md) cierra una brecha original R09/F07: DCL-DS QUALIFIED
local antes del cuerpo, con los mismos tipos/INZ, almacenamiento automático por
llamada y campos para expresiones/REF/CONST/retornos. Metadata y referencias por
ámbito; debugger puro y navegador real muestran/ubican los campos. No se filtran
a globales; recursión y estructuras homónimas entre procedimientos son privadas.
Hosts SQL locales mantienen el scope vivo; I/O por registro conserva buffers
globales y rechaza DS local. No se agrega ABI/ILE ni almacenamiento alternativo.

PASS: 213 frontend +52 nativo +21 navegador =286 Rust,11 nuevos; Clippy all-targets
-D warnings y formato, locks/deps sin cambios, builds offline. Rust compila y
ejecuta módulos generados: mismos resultados/errores que intérprete. SQL usa
respuestas sintéticas sobre contratos existentes, **no motor real/Db2**.
Reproducción previa de rechazo LocalDS conservada y corregida; un error inicial
del test de SqlInstruction/SqlPlan se corrigió antes de esa reproducción.

R09/R08/G07 instalados, ABI/ILE/debug nativo/SQL/I/O y aceptación general siguen
pendientes. **R16/R17 y A12/A13 permanecen futuros**, fuera del cierre actual;
no codec/TN/Codefori nuevo. F09/cinco archivos intactos sin equivalente, SLS/TIMI
excluidos, fuentes denegadas sin reintento, Db2/ISO/full/ARM64 pendientes. Misma
WIP/PR17 draft/develop, sin PR edits/merge/tags/Actions/backups o cambios de acceso.

## D07CB — features de cliente diferidos por el usuario, 23/10/2026

Base publicada `0ad4949bb1cee06948ea0661cb5f2e82e63884b0` (D07CA).
Decisión posterior de Andrés: «guardalo como un feature futura»
(Sentinel_cbb31a827b7c819195c11dc670d389eb). **R16/R17 y A12/A13 quedan fuera
del alcance y criterio de cierre de la versión actual**. Se preservan íntegros
el objetivo futuro 100% Code for IBM i oficial y TN5250 real TCP/IP sin winax/
SNA/APPC, pin, inventario, referencias, análisis y matrices; no se cancelan.
[Backlog futuro](plan/future-client-features.md) distingue intención futura de los R01–R15/A01–A11 actuales.

Se detuvo la nueva implementación relacionada: no se agregó codec, servidor,
listener ni cambio de SSH/auth/servicios. La revisión semántica sólo produjo
notas parciales preservadas; no se declara cierre semántico o aceptación real.
Matrices A12/A13 siguen NOT_EXECUTED con scope futuro explícito. Los controles
documentales no sustituyen pruebas del producto. Se retoma revisión de pendientes
originales independientes; F09/cinco archivos intactos, sin equivalente, fuentes
denegadas sin reintento, SLS/TIMI excluidos, Db2/ISO/full pendientes.

## D07CA — registro histórico, diferido posteriormente por D07CB

El alcance obligatorio de esta entrada histórica fue reemplazado por el diferimiento D07CB.

Base publicada `847050209b167dcf31e1cf28492b09b297adc5fa` (D07BZ).
[R16/R17 y A12/A13](plan/client-compatibility-requirements-20261023.md) incorporan dos instrucciones explícitas:
**100% de la extensión oficial Code for IBM i** contra Linux/400 y **TN5250
real sobre TCP/IP sin winax/SNA/APPC**. D07CA los había incorporado al cierre; D07CB los difirió
por instrucción posterior. El objetivo futuro 100% se conserva completo. Referencia oficial 3.0.13/`371833c4322563f109beb7003ad96aa32127f48f`,
VSIX y Mapepire verificados por digest/manifiesto, sin instalar ni ejecutar.
Inventario completo del manifiesto (150 comandos/32 acciones), índice de fuente,
dependencias/servicios, brechas y pruebas A12/A13 trazados y regenerables.
2.096 filas estructurales **no son porcentaje funcional**; cierre semántico/runtime
pendiente. A12/A13 reales **NOT_EXECUTED**; TN5250 no implementado.

Decisiones abiertas propias: SSH exec/SFTP requerido vs perfil interactivo que
lo rechaza; Mapepire/JDBC/servicios **Db2 for i** distintos de PG o Db2 LUW;
IFS/QSYS/CCSID, toolchains/debug y servidor/codec TN. Db2 objetivo pendiente,
no supuesto opcional. TLS/auth/puertos/licencias/acceso requieren aprobación
específica antes de activación. No se cambió seguridad ni abrió servicios.
F09/cinco archivos intactos sin equivalente; SLS/TIMI excluidos. A01–A11,
aceptación instalada/ISO/full y R08/G07 generales siguen abiertos. Trabajo sólo
Cloud, misma WIP/PR17 draft/develop, sin editar PR/merge/tags/Actions/backups.

[D07BZ](architecture/D07BZ-build-source-navigation.md) cierra navegación multifuente
con snapshots/revisión y asociación verificable de inputs/outputs explícitos:
L400BUILD1/SHA256, verificación completa antes de salto/vuelta, CLI y Frame real.
PASS:89Rust/17nuevas, Clippy/formato/sintaxis; compiladores reales/RecordBuild,
22archivos/850filas/217mapeadas/633no disponibles. HEADER378:14→CGEN141:11→vuelta;
Python/hashlib verifica digests y revisión; cambios/missing/unmapped rechazados.
Regresión de función global clasificada como static corregida. Los dos componentes
locales están cubiertos; R08/G07 siguen parciales: integración/autoridad/revisión
instaladas, debugger nativo/SQL/I/O y ABI/prototipos generales pendientes. Sin
causalidad de build/autoridad/cierre de headers sistema ni runtime aceptados.
F09 intacto sin equivalente, fuentes denegadas sin reintento, SLS/TIMI excluidos,
Db2/ISO/full pendientes; sin aceptación instalada por estas pruebas locales.

[D07BY](architecture/D07BY-source-prototypes.md) conecta prototipos y llamadas
de fuente observados por GCC con candidatos nativos, sin nueva ABI/autoridad ni
fuente original supuesta. PASS: 72 Rust tools/12 nuevas, Clippy/formato/sintaxis;
compiladores reales producen134sitios/665declaraciones. COBOL caller externo OC
sin prototipo conservado; header C→RPG NC; GCC rechaza caller incompatible.
No ejecución de runtime ni aceptación instalada. R08/G07 parcial: navegación
multifuente/revisión, metadata build, contratos generales de prototipos/ILE y
resolver/SEU instalados pendientes; no todos dependen de F09. F09/cinco archivos
intactos sin equivalente, fuentes denegadas sin reintento, SLS/TIMI excluidos,
Db2 e ISO/full pendientes; warning libxml212/209/XML sin calificar.

[D07BX](architecture/D07BX-native-symbol-references.md) implementa referencias
externas de objetos nativos mediante observaciones readelf explícitas, nombres
exactos, candidatos/ambigüedad y frontera no resuelta. PASS: 60 Rust (13 nuevas),
Clippy/formato y observaciones reales COBOL→C→RPG de la fixture multilenguaje
existente (13 checks C/paridad/2 páginas). No es resolver instalado, validación
ABI/autoridad/procedencia ni grafo de llamadas. R08/G07 parcial: referencias de
fuente/prototipos entre lenguajes, catálogo/versiones/autoridad y enlace al editor,
driver SEU/debug nativo/SQL/I/O y aceptación instalada pendientes. F09 intacto
sin equivalente, DDS denegadas sin reintento, SLS/TIMI excluidos y Db2 pendiente;
warning libxml212/209 conservado, XML sin calificar.

[D07BW](architecture/D07BW-visual-rpg-debugger.md) implementa la vista de
depuración R08/F07 sobre el intérprete puro: fuente/variables/globales/pila,
breakpoints previos y pasos reales, sin replay/continuación. PASS: 252 Rust,
14 nuevas, Clippy/formato y Frame real + intérprete; N3 y TOTAL9007199254740992.05.
Foco de error en expresión corregido con reproducción antes/después. Componente
en proceso; faltan entrada/driver SEU instalado, autoridad/revisión compilada,
depuración nativa/SQL/I/O y referencias externas/multilenguaje. R08/G07 parcial.
F09/cinco archivos intactos sin equivalente, DDS403 sin reintento, SLS/TIMI
excluidos y Db2 pendiente; sin aceptación instalada ni gate general cerrado.

[D07BV](architecture/D07BV-source-tools-sql-io.md) conecta perfiles SQL/I/O RPG
al navegador source_tools: elección explícita, símbolos/FILE/CURSOR con filtro
por identidad, páginas y salto validado al buffer actual. RPGLE/SQLRPGLE aceptados
sin inferir perfil. PASS: 33 Rust, 13 nuevas, Clippy/formato y Frame real sobre
buffer sintético sin guardar. FETCH59:28 → row58/column27; fuente intacta. Sólo
componente en proceso, no aceptación de SEU/PDM/terminal instalado. R08 conserva
depuración visual, referencias externas/multilenguaje e instalación pendientes.
F09/cinco archivos intactos sin equivalente, fuentes DDS403 sin reintento,
SLS/TIMI excluidos y Db2 pendiente; ningún gate general cerrado.

[D07BU](architecture/D07BU-rpg-sql-io-references.md) añade referencias tipadas
SQL/I/O RPG: hosts/NULL y ámbitos, cursores con enlace diferido, DCL-F/operaciones/
status y DS completas, con posiciones físicas y recursos separados de símbolos.
API/CLI de análisis sin ejecutar fuente; PASS: 255 Rust, 15 nuevas, Clippy/formato
y regresión nativa default. SQL sintético/registros en memoria; no motor real o
integración instalada. DDS condicionado/SFLCTL queda pendiente de contrato:
cuatro lecturas IBM nuevas403, sin reintento ni alternativas. Próximo desarrollo
independiente: perfiles/recursos en source_tools. F09/cinco archivos intactos sin
equivalente; SLS/TIMI excluidos, Db2 pendiente; ningún gate general cerrado.

[D07BT](architecture/D07BT-dds-application-validation.md) conecta validación de
aplicación C/GnuCOBOL/RPG interpretado/nativo antes de cerrar CF: un veredicto por
principal/fila, recorrido completo, mensajes1..256, errores validados antes de
aplicarse. Conserva borradores/foco/página ante fallos; CA y tipos inválidos no
llaman al programa. PASS298Rust/17nuevos, Clippy/formato, compiladores C/COBOL/RPG
reales y foco A3/página3 tras corrección. En proceso, no aceptación instalada.
Faltan DDS general/condicionamiento/SFLCTL y más integración; contratos propios
pendientes sin reintentar fuentes denegadas. F09/cinco archivos intactos sin
equivalente, SLS/TIMI excluidos, Db2 pendiente; libxml212/209/XML no calificado.

[D07BS](architecture/D07BS-rpg-dds-response-build.md) completa el binding de
respuesta DDS para RPG interpretado/nativo y soporte de build: control/principal/
fila tipados, CF/CA, selección, manifiesto con contrato de teclas y CLI; reutiliza
L4DRSP1/L400TXT1/L400RPGCALL1. PASS279Rust/14nuevos, Clippy/formato y puentes C
con/sin subfile (mínimo120controles); registros idénticos al intérprete. No EXFMT,
*IN o aceptación instalada. Próximo faltante real: validación de aplicación
multilenguaje por campo/fila antes de cerrar CF. F09 y cinco archivos intactos,
PDM/SEU completo excluido, SLS/TIMI excluidos y Db2 pendiente.

[D07BR](architecture/D07BR-dds-response-language-bindings.md) entrega el binding
SDK de respuestas CF/CA para C/COBOL: principal, filas, selección e indicador,
codec L4DRSP1/L400TXT1 y validación común; CA no transporta datos. PASS64Rust/
13nuevos, Clippy/formato y41controles de consumidores C/GnuCOBOL reales. La sesión
real produce A2/QTY15; COBOL transforma9007199254740992.03→.04 exactamente.
API en proceso, generación header/COPY; no aceptación instalada o de R09/R10
completos. Quedan RPG/validación multilenguaje/build, DDS general/EXFMT/WRITE y
terminal/runtime. PDM/SEU completo y F09 intactos/excluidos, sin ruta equivalente;
SLS/TIMI excluidos y Db2 pendiente. Libxml212/209, XML no calificado.

[D07BQ](architecture/D07BQ-dspf-declared-function-keys.md) implementa el faltante
R10/F07 de CF/CA declaradas en DSPF: datos validados para CF, respuesta sin datos
para CA, indicadores01..99, rechazo de teclas no declaradas y teclado F1..24.
PASS137Rust/21nuevos, Clippy/formato de cinco componentes, manifiestos y Buffer
Ratatui reales. CF17 conserva9007199254740992.03 exacto; CA12 no transmite datos.
Sólo modelo en proceso, sin TUI/PDM/SEU completo ni terminal/EXFMT/WRITE instalados.
Condicionamiento DDS y protocolo general pendientes; dos páginas IBM403 no
reintentadas. F09 intacto/sin equivalente, SLS/TIMI excluidos y Db2 pendiente.

[D07BP](architecture/D07BP-seu-rpg-symbol-navigation.md) conecta referencias
RPG del buffer a SEU F21/Shift+F9: formato explícito, selección/páginas, filtro
léxico y salto validado, también sobre cambios sin guardar y lectura. Modelo y
widget/Frame reales sin servicio: PASS20Rust (18nuevos+2teclado), Clippy/formato.
F7 guardado intacto. Hook TUI revisado/formateado, binario completo no compilado
ni ejecutado por F09 excluido; integración instalada/R08/ISO/full sin aceptar.
SQL/I/O/otros lenguajes rechazados, sin efectos de ejecución inferidos. Db2
objetivo pendiente, PostgreSQL soporte actual; SLS/TIMI y F09 intactos/excluidos.

[D07BO](architecture/D07BO-rpg-symbol-references.md) añade referencias cruzadas
simbólicas de RPG desde AST: ámbitos, declaraciones/tipos, lecturas/escrituras,
llamadas y parámetros, coordenadas físicas y CLI TSV/filtro exacto. PASS177Rust
frontend/13nuevos, Clippy/formato/ejemplo; fixture BrokenPipe corregido. No ejecución
del análisis ni inferencia de efectos transitivos, referencias instaladas o
aceptación R08/F07 general. SQL/I/O y PDM/SEU pendientes; otras suites sin cambios
no repetidas. F09/SLS/TIMI intactos/excluidos. Db2 objetivo pendiente hasta cotejo,
PostgreSQL soporte actual, sin suponer opcionalidad.

[D07BN](architecture/D07BN-rpg-source-debugger.md) añade depuración de fuente al
intérprete RPG: breakpoints/pasos, stack y variables exactas/ref/CONST/locales/
globales, CLI y mismos presupuestos. PASS285Rust/15nuevos, Clippy/formato/core;
paridad de valores con RPG compilado. No debugger instalado/nativo ni SQL/I/O,
ISO/full o F09. Dos PG live ignorados; SQL de regresión sintético.
[Revalidación Db2](plan/db2-decision-source-review-20261023.md): cita posterior
registrada en D04D, conversación primaria no disponible. Hasta confirmarla,
PostgreSQL soporte actual y DB2 Community no productivo objetivo pendiente;
no asumir opcionalidad, instalar o migrar por conveniencia. F09 intacto/excluido.

[D07BM](architecture/D07BM-rpg-format-build-references.md) añade referencias de
formatos recargables para construir el perfil RPG de registros: fuente exacta,
DS→formato, DDS reales, CLI capture/check/emit y generación conjunta del módulo/
header usados por C/COBOL→RPG. PASS292Rust/12nuevos, Clippy/formato/core de cuatro
crates y script GnuCOBOL/C real:13controles, dos páginas y NET9999999899000000.21.
Datos en memoria; dos PG live ignorados y SQL sintético. No manifiesto del *PGM
instalado, identidad/procedencia o aceptación general R08/F07/ISO/full. PostgreSQL
vigente por D04D; Db2 opcional. F09 y sus cinco archivos intactos/excluidos.

[D07BL](architecture/D07BL-cobol-sql-resources.md) amplía COBOL SQL a COBSQL2:
DECLARE metadata, cursores forward-only WITHOUT HOLD y transacciones explícitas
sobre Session/Embedded. NULL/EOF/SQLSTATE, handles devueltos sin cleanup implícito
e invalidación por fin transaccional. PASS262Rust (142frontend,55sesión,65nativo;
14 nuevos), Clippy/formato/core. Diez tests nuevos GnuCOBOL/C reales, SQL sintético,
total exacto9007199254740992.13; dos PG live ignorados. No motor real/Db2 ni
atomicidad compartida PF/LF; COBOL SQL general, integración instalada e ISO/full
pendientes. F09/cinco archivos intactos, sin operación equivalente ni ensayos.

[D07BK](architecture/D07BK-cobol-embedded-sql.md) añade el primer perfil COBOL SQL:
precompilación y cuerpo GnuCOBOL real, SELECT INTO/INSERT/UPDATE/DELETE,
hosts X/COMP-3/COMP-5, NULL/SQLSTATE y Session parametrizada compartida.
PASS248Rust (138frontend,55sesión,55nativo;19 nuevos), Clippy/formato/core.
Compilador COBOL/C real y SQL sintético; dos PG live ignorados. Cursores y
transacciones del frontend COBOL, más tipos, Db2/motor real y binding instalado
siguen pendientes; no cierra R09/F07/ISO/full. F09 intacto/excluido,
libxml212/209 sin cambio y XML no calificado.

[D07BJ](architecture/D07BJ-rpg-column-frontend.md) añade el frontend explícito
RPG-COLUMN1: C fijo y declaraciones/sentencias libres de columnas, coordenadas
físicas y comprobador/AST/backend existentes. Compilación nativa de registros,
DSPF/PRTF y bucles; mismos valores/errores/diez límites que el intérprete.
PASS229Rust (129frontend,54sesión,46nativo;once nuevos), Clippy/formato/core.
D tradicional y RPG fijo general siguen pendientes; HTTP403 de referencias de
detalle no se reintentó ni se sustituyó por inferencia. SQL/DCL-F y construcciones
no admitidas se rechazan. Dos PG live ignorados; no aceptación instalada/ISO/full,
motor SQL/Db2 o F09. Sus cinco archivos permanecen intactos.

[D07BI](architecture/D07BI-cross-language-record-bridge.md) publica el
[corte R01–R15/F05–F13](plan/scope-cut-20261023.md): todas las familias siguen
parciales; distingue componentes completos, desarrollo ausente y pruebas reales.
Cierra el adaptador reutilizable SDK C/COBOL→RPG nativo sobre ABI existentes,
sin offsets/IDs manuales ni cambios parciales de salida. GnuCOBOL3.2 real,
registros iguales byte a byte al intérprete y dos páginas DSPF/PRTF con
NET9999999899000000.21. PASS218Rust/51controles C nuevos, Clippy/formato/core y
script nativo. Dos PG live ignorados. R09/R10 general e integración instalada
siguen abiertas; no motor SQL/Db2/ISO/full/ARM64/rootfs. F09 intacto/excluido.

[D07BH](architecture/D07BH-rpg-sql-record-integration.md) une SQL e I/O RPG en
un mismo cuerpo interpretado o compilado: perfil/enlace explícitos al programa
exacto, dispatcher y registros en memoria. Fuente RPG con referencia/CONST,
CHAIN/UPDATE, cursor NULL/EOF, WRITE y scan produce cinco filas/22.50 mediante
SDK/PRTF real; SQL usa protocolo sintético. PASS:214 tests (118 frontend,54 sesión,
42 nativo;10 nuevos), Clippy/formato/core/ejemplos. Prefijos de efectos, consultas,
recursos y36 combinaciones de límites coinciden. SQL ROLLBACK conserva los registros
en memoria: persistencia/transacción compartida PF/LF/SQL, locks e integración
instalada siguen pendientes. Dos PG live ignorados; no motor real/Db2/ISO/full.
F09 y sus cinco archivos permanecen intactos y excluidos.

[D07BG](architecture/D07BG-native-rpg-record-io.md) conecta I/O RPG al cuerpo
nativo: CHAIN/SETLL/READ/READE/WRITE/UPDATE/DELETE y estados sobre los mismos
registros en memoria del intérprete. Emisión --input, descriptor de programa
exacto, celdas/ámbitos compartidos, límites y prefijo de efectos coincidentes.
PASS:204 tests (115 frontend,54 sesión,35 nativo;10 nuevos), Clippy/formato/core
y ejemplos. Fuentes generadas/compiladas comparan CRUD, cursores, errores,
procedimientos,99 combinaciones de límites y copia entre archivos sin/con clave;
SDK/PRTF real conserva5.00/17.50 y6.00/13.00. Dos PG live ignorados. PF/LF persistente,
locks/transacciones, mezcla SQL, ABI C I/O y catálogo/instalación siguen pendientes.
No califica SQL real/Db2/ISO/full ni F09; sus cinco archivos siguen intactos.

[D07BF](architecture/D07BF-rpg-record-mutations.md) amplía USAGE y agrega
WRITE/UPDATE/DELETE actual sobre los registros en memoria de D07BE. Valida el
registro completo/clave/capacidad e índice candidato antes de cambiar datos;
identidad estable, elegibilidad de lectura y marcas de posición independientes.
Ejemplo modifica/elimina/agrega y cambia clave; subtotal6.00/total13.00 en PRTF.
PASS:194 tests (114 frontend,54 sesión,26 nativo;17 nuevos), Clippy/formato/core
y dos ejemplos. Dos PG live ignorados. API exporta buffers propios y conserva
prefijo ante error. Persistencia PF/LF, locks/transacciones, I/O nativo y mezcla
SQL pendientes; F09 intacto. Atomicidad de validación por operación, sin afirmar
durabilidad ante caídas o integración instalada.

[D07BE](architecture/D07BE-rpg-record-input.md) implementa el perfil DCL-F
USAGE(*INPUT), CHAIN/SETLL/READ/READE y %FOUND/%EQUAL/%EOF por archivo sobre
snapshots L400TXT1 tipados. Claves compuestas/completas, orden decimal exacto,
duplicados estables, formatos antes de efectos y prefijo de ejecución conservado.
Fuente RPG suma dos duplicados a5.00 y cuatro registros a17.50; SDK/PRTF producen
una página. PASS:177 tests (97 frontend,54 sesión,26 nativo;16 nuevos), Clippy,
formato/core/ejemplo. Corregido KEYED duplicado. Escritura, I/O nativo, PF/LF
persistente y mezcla SQL pendientes; datos sintéticos en memoria, sin integración
instalada calificada. Dos PG live ignorados; F09 intacto.

[D07BD](architecture/D07BD-native-rpg-sql-dispatch.md) conecta el cuerpo RPG
compilado a SQL explícito sobre el mismo dispatcher/Session: emisión --sql,
metadata exacta, ámbitos/alias/CONST y prefijo conservado ante error. Seis módulos
generados/compilados; Total25.00, NULL/EOF, SQLSTATE y llamadas SQL en expresiones.
PASS:161 tests (81 frontend,54 sesión,26 nativo;12 nuevos), Clippy/formato/core.
27 combinaciones de límites coinciden con intérprete; caller C existente PASS.
Dos live ignorados: SQL real/Db2 no calificados. DCL-F/I/O RPG e integración
instalada pendientes; F09 intacto. Inventario y límites documentados en D07BD.

[D07BC](architecture/D07BC-rpg-reference-expression-local-sql.md) implementa
referencia mutable/CONST con alias en vivo, temporales exactos y llamadas dentro
de expresiones, coherentes en intérprete y Rust nativo. Hosts SQL e indicadores
locales se ligan a su activación; salidas por referencia, NULL/EOF y SQLSTATE
explícito sobre Session. Ejemplo sintético Total25.00 y global homónimo N100;
no motor SQL. PASS:149 tests (79 frontend,54 sesión,16 nativo;17 nuevos), Clippy,
formato y core sin features. Dos live ignorados; caller C compilado conservado.
SQL nativo/real, Db2, I/O RPG, prototipos/ABI/ILE e integración instalada siguen
pendientes; F09 intacto. Orden de evaluación propio explícito, no garantía IBM.

[D07BB](architecture/D07BB-rpg-typed-procedures.md) implementa VALUE, locales
por activación y retornos tipados, además de backend Rust nativo para bucles y
procedimientos sin SQL. Paridad compilada de recursión/lexical scope/errores/límites
y caller C existente PASS; ejecución SQL sólo mediante Session interpretada.
PASS:132 tests (69 frontend,49 sesión,14 nativo;13 nuevos), Clippy/formato/check.
Dos live ignorados. Referencia/CONST, llamadas de expresión, hosts SQL locales,
SQL nativo/real, Db2/ILE/instalación pendientes; F09 intacto.

[D07BA](architecture/D07BA-rpg-loop-procedure.md) añade DOW/DOU, LEAVE/ITER y
procedimientos internos void sin argumentos al perfil interpretado. Presupuesto
compartido100000 pasos/profundidad32; errores sin control transaccional implícito.
Ejemplo con DOW→ReadLine→Accumulate consume cursor hasta EOF y Total25.00.
PASS:110 tests (13 nuevos), Clippy/formato/check default. Respuestas sintéticas;
dos live ignorados. Nativo de estas construcciones rechazado y pendiente, motor
real/Db2/integración instalada sin calificar; F09 intacto.

[D07AZ](architecture/D07AZ-rpg-sql-body.md) ejecuta el cuerpo interpretado del
perfil RPG existente con EXEC SQL sobre Session: asignaciones/IF reales, sólo
SQL alcanzado y errores con ubicación/prefijo conservado. SQLSTATE CHAR(5) opt-in
permite decidir por EOF sin crear variables o control transaccional implícitos.
Ejemplo: Total25.00, NULL y EOF mediante bindings reales y respuestas sintéticas.
PASS:97 tests (13 nuevos), Clippy/formato/check default; dos live ignorados.
NO motor real, Db2, nativo SQL o job instalado calificado; F09 intacto.

[D07AY](architecture/D07AY-rpg-exec-resources.md) añade sintaxis EXEC SQL de
cursores/transacciones y enlace a la sesión por instrucción explícita. DECLARE
sin despacho, OPEN con parámetros y FETCH INTO tipado, sin ejecutar ramas o
asignaciones RPG automáticamente. PASS:84 tests Rust (19 nuevos), Clippy/formato
/check sin features. Dos live ignorados; NO SQL de motor real ni job instalado
calificado. El cuerpo RPG SQL completo y Db2 siguen pendientes; F09 intacto.

[D07AX](architecture/D07AX-sql-cursor-transaction.md) añade cursores de avance
por fila y BEGIN/COMMIT/ROLLBACK explícitos en la API de sesión. Parámetros al
abrir, handles por sesión/transacción, NULL/EOF y confirmación de command tag;
sin operaciones implícitas. PASS:29 tests de contrato/regresión/carga, Clippy,
formato y core sin features. Dos live ignorados: driver PG compilado, NO SQL real
calificado; Db2 pendiente. Parsing de las nuevas órdenes en RPG e integración
con la conexión del job siguen abiertos; cinco archivos F09 intactos.

[D07AW](architecture/D07AW-sql-session-state.md) añade adaptador de sesión
parametrizada, slots neutrales por driver y SQLSTATE con origen/efecto explícitos.
Driver PostgreSQL/libpq opcional, sin control transaccional o reconexión implícitos.
PASS: 49 pruebas de contrato/regresión/carga, Clippy y formato; biblioteca cliente
existente17.11 cargada. Una prueba live ignorada: NO hubo conexión/ejecución SQL
real ni validación Db2. La sesión del job instalado, cursores y transacciones
siguen pendientes. F09 permanece intacto; no se eligió otro backend definitivo.

[D07AV](architecture/D07AV-sql-host-null.md) añade precompilación SQL y binding
host/NULL separados de ejecución. Extrae INTO, prepara parámetros TEXT tipados y
aplica una fila provista con asignación conjunta; distingue NULL/vacío y preserva
host al recibir NULL. INT(5) lógico firmado se prueba en intérprete/nativo/C.
PASS: 45 tests Rust, 95 asserts C sin SQL, CLI, Clippy y formato. NO ejecuta SQL
real; no certifica gramática completa, cursores/transacciones o integración
instalada. Falta adaptador parametrizado de la sesión PostgreSQL; F09 intacto.

[D07AU](architecture/D07AU-rpg-c-abi.md) añade llamada C a RPG nativo por
argumentos de texto tipados, contrato estructural completo y salidas por
referencia sin cambios parciales ante errores. El caller C real genera 934 bytes
de registros que SDK/DSPF/PRTF muestran en dos páginas con NET9999999899000000.21.
PASS: 30 tests Rust, 88 asserts C, consumidor C enlazado con staticlib, CLI,
Clippy y formato. ABI local v1, no DCL-PI/ILE/CALL instalado o SQL embebido.
NULL/cursores/transacciones SQL siguen por definir/implementar; F09 intacto.

[D07AT](architecture/D07AT-rpg-native-backend.md) compila RPG-FREE1 mediante un
backend Rust con locales tipadas y control de flujo nativo, sin interpretar el
AST durante la función generada. El ejemplo enlazado transforma buffers reales
DSPF/PRTF y produce dos páginas con NET9999999899000000.21. PASS: 26 pruebas
(10 nuevas y 16 regresiones), CLI, ejemplo, Clippy y formato. No acredita *PGM
catalogado, ABI C/ILE, SQL embebido o integración instalada. F09 permanece
detenido; libxml212/209 heredado sigue sin resolver y XML no está validado.

[D07AS](architecture/D07AS-rpg-record-frontend.md) añade frontend RPG-FREE1,
AST tipado y evaluación en memoria con declaraciones, estructuras, cálculo
decimal y condiciones; bindings estructurales con registros DSPF/PRTF. Fuente RPG
real conduce dos páginas de pantalla/informe con NET9999999899000000.21. PASS:
19 pruebas nuevas, Clippy/formato, CLI y ejemplo. No emite *PGM nativo ni ejecuta
SQL, I/O RPG, servicio/CALL/jobs/historial/spool o terminal instalada. Backend
nativo, resto de RPG/SQL e integración siguen abiertos; F09 permanece detenido.

[D07AR](architecture/D07AR-cobol-format-bindings.md) genera copybooks COBOL de
registros DSPF/PRTF con metadata, layout y helpers en memoria. Caso nativo real
GnuCOBOL3.2/C/SDK: cálculo COMP-3, registros modificados y dos páginas de pantalla
e informe, NET=9999999899000000.21. PASS: 11 Rust afectados, 46 controles C más
checks COBOL, compilación -Werror, Clippy/formato. Se conserva aviso libxml2.12/2.9
del toolchain privado; XML no calificado. No servicio/CALL/jobs/historial/spool,
terminal instalada, rootfs, ARM64 o ISO; F07 sigue parcial y F09 detenido.

[D07AQ](architecture/D07AQ-dspf-tui-adapters.md) adapta KeyEvent Crossterm a los
eventos DSPF existentes y pinta Frame en Buffer Ratatui real, conservando campos,
cursor y estilos. Reutiliza el normalizador de teclas; no duplica edición ni
validación. PASS: 14 pruebas nuevas/2 compartidas, Clippy/formato y ejemplo;
recorrido ORDAPP por teclas y buffers con QTY=15/NET=15.55. No abre TTY/backend
ni integra event loop instalado, runtime/F09, CALL, catálogo o spool.

[D07AP](architecture/D07AP-compiled-format-files.md) reúne los modelos DSPF/PRTF
y contratos de registros en archivos compilados con nombre calificado, tipo *FILE
y atributo DSPF/PRTF. Manifiestos con fuente exacta, carga por recompilación y
preflight de referencias contra catálogo candidato en memoria. PASS: 18 tests,
Clippy/formato y ejemplo; manifiestos cargados conducen pantalla e informe reales
en proceso. No registra objetos/comandos ni ejecuta runtime/F09, jobs, historial,
spool, terminal o aceptación instalada. F07/G07 permanecen parciales.

[D07AO](architecture/D07AO-generated-c-records.md) genera declaraciones C11 y
accesores por formato DSPF/PRTF compilado, eliminando offsets escritos a mano.
CLI acotado por stdin, headers deterministas, buffers sin truncado y validación
completa compartida con Rust. PASS: 21 tests Rust, Clippy/formato y 78 controles
C nativos; rechazo esperado de namespace incompatible. No modifica los modelos
DSPF/PRTF ni ejecuta runtime/F09, catálogo, jobs, historial, spool o terminal.
Quedan modelos de archivos compilados, transporte e integración instalada;
F07/A04/A07 y aceptación ISO/full continúan parciales.

[D07AN](architecture/D07AN-format-record-bindings.md) implementa registros
tipados DSPF/PRTF y binding C independiente del runtime. Descriptores, esquema
versionado, buffers completos y decimales exactos; conserva espacios finales y
rechaza incompatibilidades antes de copiar resultados. PASS: 13 tests del binding,
35 DSPF, 33 PRTF y 23 controles de un consumidor C real en Linux x86_64.
No integra c400c/CALL, catálogo, CRTDSPF/CRTPRTF, historial, spool ni terminal.
F09 sigue detenido; continúan tareas separables de modelos/interfaces/adaptadores.

[D11O](architecture/D11O-ordapp-memory-ui-report.md) compone DSPF y PRTF reales
en un recorrido ORDAPP con catálogo sintético en memoria: búsqueda exacta,
subfile, cantidades editables y reporte consistente. Validación de aplicación
antes del cierre conserva borradores; coeficientes decimales compartidos sin
float. PASS: 15 integración, 35 DSPF y 33 PRTF, Clippy/formato y demostración.
Siete coincidencias en tres páginas; cinco líneas, QTY 15, NET 15.55 y dos páginas
PRTF. No integra terminal, catálogo, productores nativos, SQL, jobs, historial o
spool. CRTDSPF/CRTPRTF/transporte/bindings faltan; F09 sigue detenido sin ejecutar.

[D07AM](architecture/D07AM-dspf-subfiles.md) incorpora formatos DSPF aislados,
campos I/O/B, borradores validados, imágenes 24×80/27×132 y subfiles por ID con
selección, páginas, foco y entrada de datos. Reutiliza parser/tipos/decimales PRTF;
29 pruebas nuevas y 31 regresiones PRTF, Clippy/formato y ejemplo PASS. La tabla
administrativa Rust existente permanece igual. Los planes y eventos son API
Linux/400, no SFLCTL/EXFMT/CF/CA de IBM. No integra catálogo, productores, terminal,
jobs, historial ni spool: F07/A04 siguen parciales y F09 continúa detenido.

[D07AL](architecture/D07AL-prtf-layout.md) implementa el parser/modelo DDS-PRTF y
renderizado aislado de informes de texto: formatos A/S, constantes/PAGNBR,
cabecera repetida, bloques paginados y totales decimales exactos hasta 31 dígitos.
Biblioteca Rust independiente sin dependencias; 31 tests, Clippy y formato PASS.
Ejemplo DDS de tres formatos: 10 filas de 0.10, dos páginas y total 1.00. Subconjunto
explícito, no compatibilidad DDS/WRITE general. No integra CRTPRTF/catálogo,
productores multilenguaje, spool/jobs/historial ni instalación; F07/A07 siguen
parciales. Los cinco archivos F09 detenidos no se ejecutaron ni modificaron.

[D11N](architecture/D11N-reference-lf-search.md) califica SEARCH/FINDRUN y tres LF
ORDAPP en Cloud release:1303Rust/378offline (incluye17C/RPC),build/Clippy/formato/PTY
PASS y RC compuesto4,503s. C/CL/PostgreSQL17.11:35controles iniciales/once casos,
41por reapertura orderly/runtimecrash/databasecrash, siete artefactos congelados,
8PF/21IDs y cuatro peers distintos. Páginas20+lookahead/AFTER, quoting/duplicados,
cursor y transacción del llamador conservados. No se recontó D11M11races/18cuts
ni se certificó PG18.6 aquí. Fixture Rust corrige frontera de cierre durable antes
de SIGKILL; crash durante publicación interactiva sigue abierto. No ISO/full,
debug8s/ARM64/Oracle/multiUID o recovery global. Sin nuevo bundle o copia SDK.

[D11A](architecture/D11A-order-close-application.md) agrega un kit de cierre de
órdenes e importador autenticado desde cuatro fuentes catalogadas. Compila C,
COBOL con copybook explícito y driver CL, ejecuta batch y publica informe decimal
exacto (63,17 + 6,32 = 69,49), con control, CPF, recibos y reparación/reintento
sin duplicar efectos. PASS1302Rust/125Python/formato/buildoffline/Clippy/terminal y
32controles nativos; 328controles de nueve regresiones y RC10,849s PASS.
Recuperación por componentes en cierre Cloud.
Nuevo importador; SDK27/CMD87/ABI/formatos/lockfile intactos. El
[mapa F05–F13](plan/f05-f13-milestone-map-20261021.md) prioriza integración de
persistencia/recuperación tras este parcial F11/F07/F05. Dataset sintético, sin
base PF/SQL de negocio, stock transaccional, RPG/DSPF/PRTF o aceptación ISO/full.

[D07AK](architecture/D07AK-cl-inline-conditionals.md) compila IF inline recursivos
en THEN y MONMSG EXEC, conservando predicados/CPF, tipos y ámbito de transferencias.
Inventario recursivo y límite32 rechazan instrucciones ocultas inválidas antes de
reemplazar objetos. PASS1302Rust/125Python/40nativos (siete retiros de PGM sintéticos);
438controles de doce regresiones y RC11,869s PASS. Recuperación SDK6 y fuente por todos los blobs del
Git independiente más checkout sparse de dos archivos para35tests, sin otra copia
completa de fuentes. CMD87/ABI/formatos/lockfile intactos; ISO/full y CL completo pendientes.

[D07AJ](architecture/D07AJ-cl-loop-control.md) implementa LEAVE/ITERATE sin
operandos en el DOWHILE/DOUNTIL léxicamente más interno, incluidos IF/DO y MONMSG.
Ámbito/operandos inválidos se rechazan con CPF0006/línea antes de reemplazar
objetos; errores no manejados y continuidad C/módulo se conservan. PASS1298Rust,
125Python y32controles nativos (cinco retiros de PGM sintéticos),406controles de
once regresiones y RC11,101s. Recuperación por componentes en cierre Cloud; clc1+coldbase5, no SDK27 físico
adicional. CMD87/ABI/formatos/lockfile intactos. CL completo y aceptación ISO/full pendientes.

[D07AI](architecture/D07AI-cl-return.md) implementa RETURN sin operandos como
salida local del PGM o módulo CL text-v1 actual, también en IF/bucles/MONMSG.
El llamador C continúa y conserva CPF; operandos/RTNVAL inválidos se rechazan
antes de sustituir objetos. PASS: 1294 Rust, 125 Python, 38 controles nativos
(incluidos ocho retiros de PGM sintéticos), 368 controles de diez regresiones;
RC compuesto 10,583 s; recuperación por componentes en el cierre Cloud. Sólo clc cambia: nuevo
clc1 más cinco dependencias restauradas del ZIP anterior, sin otra copia SDK27.
CMD87/ABI/formatos/lockfile intactos. CL completo, LLVM y aceptación ISO/full pendientes.

[D05CE](architecture/D05CE-batch-quota-isolation.md) evita que un rechazo de
intent por cuota del historial, validado antes del efecto, pierda el resultado
CALL reservado y bloquee todo el supervisor batch. Sólo ese rechazo interno
conocido permite continuar; corrupción/I/O/resultado incierto mantienen el bloqueo.
C real con frontera sintética termina Failed/Exit7 y el siguiente C completa;
otra raíz corrupta sigue Interrupted. PASS: 1290 Rust, 125 Python, 19 controles
nativos, 361 controles/12 regresiones y RC 10,526 s. Recuperación por componentes
en el cierre Cloud. Cuota/CMD87/formatos/ABI/límites intactos; no aceptación ISO/full.

[D05CD](architecture/D05CD-batch-history-pages.md) permite que trabajos batch
finitos crucen el antiguo límite de 1024 eventos: páginas inmutables enlazadas a
job/sesión, resultados reservados y consulta DSPJOBLOG con FROM/MAXENT acotados.
CMD87 exige definición actual, sin truncar ni repetir efectos. PASS: 1287 Rust,
125 Python, 25 controles nativos C520/CL/CLI y 1261 controles de 31 regresiones;
RC compuesto 10,275 s. SDK27 y recuperación fuente por componentes en cierre local;
no segundo clon completo. GitHub revalidado tras el 401 histórico; publicación sólo
a WIP draft/develop con cuotas/divergencias/SHA comprobados. Retención integral,
recursos/cgroups físicos y aceptación ISO/full continúan pendientes.

[D05CC](architecture/D05CC-interactive-history-cli.md) completa la consulta de
historiales propios desde CLI: muestra IDs del inventario y filas del ID elegido.
Sólo formatea una respuesta exitosa cacheada; errores y otros comandos conservan
salida. Biblioteca/servicio/ABI/CMD86 intactos. PASS: 1281 Rust, 125 Python, 23 controles
nativos, 147 de cinco regresiones y RC en 10,571 s. Respaldo CLI1 independiente con SDK26 reutilizado
y fuente verificada en cierre local; no segunda restauración completa del SDK.

[D05CB](architecture/D05CB-interactive-history-triage.md) integra diagnóstico de
historiales propios: descubrir por CLASS, seleccionar sesión y consultar los
mismos eventos. Filtra antes de paginar; agrega CLASS/MATCHES conservando las seis
columnas anteriores. Autoridad/identidad actuales, integridad física y ausencia
de filas parciales se mantienen. PENDING/OPEN son observaciones, no recibos o
procesos vivos. Sin parámetros, CMD86 o formatos nuevos. PASS: 1279 Rust,
125 Python, 28 controles nativos C/CL/CLI, 657 de 15 regresiones y RC en 11,027 s.
SDK restaurado: mismos 28 controles PASS; fuentes verificadas en el cierre local.
Retención operacional, multiusuario completo y aceptación instalada siguen abiertas.

[D05CA](architecture/D05CA-native-system-status.md) corrige CPF9898 de
`WRKSYSSTS` por falta de despacho autenticado. C/CL configurado y SystemPanel
ligado usan el servicio, conservan CPF y descartan datos previos ante errores.
La vista informa configuración y estados guardados autorizados; las métricas
del host son NULL, sin colector ni muestreo de procesos. CMD86/NO_PARAMS intactos.
PASS: 1276 Rust, 125 Python, 26 controles nativos, 631 controles de 14 regresiones
y RC en 10,273 s. Los 27 artefactos restaurados repiten los mismos 26 controles
PASS; fuentes y respaldo se verifican en el cierre local. Métricas host,
WRKSYSSTS/G08 completos, ISO y full continúan pendientes.

[D05BZ](architecture/D05BZ-interactive-session-inventory.md) completa el
descubrimiento de historiales interactivos propios tras reconectar mediante
L400DSPSESSIONLOG SESSION(*ALL),128filas/ordinal fresco yselección deID existente.
UID/perfil actual,definiciónCMD86 yautoridad fresca,validación decontenedor/páginas,
sin tabla parcial oadopción.OPEN no certifica proceso vivo ni resuelve intenciones.
PASS1268Rust/125Python/28nativos/1121checks26regresiones yRC10.523s.
SDK27 restaurados con el mismo28PASS; cierre fuente independiente.
Historia1/2,scheduler16,CABI/policy sin cambios. Retención,registry multiusuario
completo,recursos físicos yaceptación instalada siguen abiertos.

[D05BY](architecture/D05BY-active-catalog-contention.md) corrige contención
transitoria de catálogo con C activo, recepción DTAQ con WAIT y asociación batch.
La adquisición consume el presupuesto único; fuente/objeto espera hasta1s antes
de ejecutar una sola vez. Revalidación tras guard, cancelación/poison/deadline
cerrados, sin replay incierto ni ampliar host/CLS/WAIT. Reproducción vieja con
CPYOBJ64miembros registra CPF3202; corrección1263Rust/125Python/36nativos y
771checks/17regresiones PASS. RC10.525s y SDK27
recuperados con el mismo circuito activo36PASS; cierre fuente independiente.
Fixture CL libera outputs de uso único comprobados sin omitir51checks. Persisten
límites de contención sostenida/fairness, recursos físicos y aceptación instalada.

[D05BX](architecture/D05BX-idle-catalog-dispatch.md) evita acceso innecesario al
catálogo del sondeo batch sin candidato o con capacidad llena. Comparte un
chequeo previo perezoso con la elegibilidad real; claim revalida reloj/identidad/
límites. Mantiene vencimientos, barrera incierta y aging sin escrituras previas.
Metadata85/scheduler16/CABI/policy intactos. PASS1252Rust/125Python/35nativos,
442regresiones/10suites yRC compuesto9.771s;
contención durante trabajo real, recursos completos y aceptación instalada abiertos.

[D05BW](architecture/D05BW-profile-active-attempt-limit.md) completa el tope
explícito de intentos batch activos por perfil entre JOBQ/SBS, compuesto con AS.
Control keep/clear, hold e intentos inciertos conservan reservas; claim atómico,
revisión UID/OBJID/*ALL, reducción sin escritura y compatibilidad F4 para JOBQ.
Scheduler16 migra1..15;metadata85/CABI/policy2.6 sin otros cambios. PASS1247Rust,
125Python,33checks nativos,1085regresiones/25suites y RC compuesto11.029s.
Calificación de recuperación independiente en el cierre local.
Cantidad de procesos/hilos, CPU/RSS/cgroups, sesiones interactivas y aceptación
multiUID/full/ISO continúan abiertas.

[D05BV](architecture/D05BV-profile-resource-budget.md) agrega un presupuesto
lógico de AS declarada por perfil NSS y objeto *USRPRF revisados, compuesto con
JOBQ/SBS. La reserva atraviesa colas/subsistemas, hold e intentos inciertos;
control explícito con UID/OBJID/*ALL, sin adoptar identidades reemplazadas.
Scheduler15 migra1..14 y metadata84; ABI C/policy2.6 intactos. PASS1242Rust,
125Python,24checks nativos,1085regresiones/25suites y RC compuesto9.773s.
Respaldo incremental y recuperación independiente en el cierre local. RSS/CPU,
cgroups físicos, multiUID real e ISO instalada siguen pendientes.

[D05BU](architecture/D05BU-spool-library-restore.md) completa la recuperación de
contenedores privados de biblioteca ausentes con sus OUTQ capturadas y spool
quiescente mediante una opción adicional explícita. El journal publica cada
biblioteca con sus colas y luego el spool, conservando historial y writers
detenidos; no crea QSYS ni objetos no capturados y no es SAVLIB. PASS1235Rust,
125Python,31checks nativos,571regresiones yRC compuesto; aceptación instalada
y coordinación integral abiertas.

[D05BT](architecture/D05BT-spool-queue-restore.md) recupera explícitamente las
OUTQ ausentes capturadas con el spool/writers frío mediante el journal existente.
Bibliotecas yobjetos existentes deben coincidir;carriers privados,currentUID/GID,
metadata/IDs/grants exactos,sin overwrite niinicio/replay dewriters. Move publica
colas antes delspool yrecupera interrupciones por identidad física;material no
aceptado se conserva fuera de limpieza automática. PASS1231Rust/125Python,
27checks nativos,544regresiones yRC compuesto. Recuperación instalada,catálogo
completo,destinos reales ycoordinación decomponentes siguen pendientes.

[D05BS](architecture/D05BS-spool-publication-boundary.md) corrige un defecto
reproducido del backup frío de spool/writers: capture publicaba con recuperación
de catálogo pendiente. Capture/restore ahora rechazan pending sin reparar y
revalidan generaciones, FDs/nombres, bytes e inventario justo antes de publicar.
Conservan staging inesperado y estado publicado con sync incierto. PASS1226Rust,
125Python,24checks writer/historial/no replay/reinicio,297regresiones y RC
compuesto9.519sPASS. Recuperación independiente en el cierre. No aceptación ISO/ARM64/full ni
checkpoint coordinado o efectos externos. Cierre local sin reintentos GitHub.

[D05BR](architecture/D05BR-data-area-library-restore.md) permite recuperar una
biblioteca privada ausente junto con su único DTAARA CHAR/LGL/DEC capturado,
mediante `--restore-library` explícito. Publica el subárbol por un solo rename
NOREPLACE, valida identidades/inventario/grants/pending y conserva staging
inesperado. El modo estricto anterior se mantiene. El circuito ya no necesita
una DTAQ auxiliar: recuperación, C/CL, edición y reinicio local. PASS1222Rust,
125Python,32checks nativos,264regresiones y RC compuesto9.267sPASS. Restauración
independiente y SHA en el cierre. No SAVLIB, migración, checkpoint coordinado ni aceptación ISO/ARM64/full.
GitHub permanece sin reintentos tras el GET PR17HTTP401; cierre local.

# Linux/400 — Estado del producto

[D05BQ](architecture/D05BQ-cold-data-area-component.md) añade componente frío
`l400-dtaara-backup capture/verify/restore` de un área CHAR/LGL/DEC canónica:
payload/IDs/fechas/grants exactos,biblioteca independiente coincidente,NSS/UID
actuales,sin overwrite/adopción/remap. Valida ambas proyecciones de autoridad,
conserva staging inesperado y reutiliza codecs eIDscan común con DTAQ.
PASS1219Rust/125Python,42checks CLI/C/CL/DTAQLIB/reinicio,222regresiones y RC9.517s.
CMD83/ABI/valores1..3 sin cambio;paquete nuevo1,cold/privado/sameboot. F05–F13,
backup coordinado/migración/ISO siguen parciales. Esta tanda es local:PR17GET401
no se reintenta;push514c previo ya confirmado y borrador de descripción preservado.

[D05BP](architecture/D05BP-dtaq-library-restore.md) completa la recuperación fría
DTAQ cuando falta su biblioteca privada capturada: `restore --restore-library`
publica sólo cola y envoltorio juntos, conserva bytes/allocator/capacidades y
rechaza aliases,staging alterado o recovery pendiente. Default/bibliotecas
existentes siguen exactos;sin QSYS/QTEMP/SAVLIB ni objetos no capturados.
PASS1215Rust/125Python,44checks nativos,216regresiones y RC compuesto9.772s.
CMD83/DTAQ1/ABI sin cambio. F05–F13 y aceptación real siguen parciales;todo Cloud.

[D05BO](architecture/D05BO-msgf-escape.md) integra escape MSGF1..3 autorizado en
el nivel actual de CL/C y MONMSG/CALL: CPF numérico literal, texto expandido una
vez por keyword API, sin MSGQ/receipt/espera. CMD83/F4 anuncia campos condicionales;
CMD82 falla cerrado sin reparación automática. PASS1211Rust/125Python,42checks
nativos,237regresiones y RC compuesto9.524s. El buffer C conserva respuesta
silenciosa; el inline D05X conserva su CPF alfanumérico. Destinos generales,
F05–F13 y aceptación ISO/ARM64/full/PG/Oracle siguen parciales. GitHub WIP/develop
requiere cuota/remoto frescos; sin merge/tags/deploy. Todo este Codex Cloud.

[D05BN](architecture/D05BN-message-library-restore.md) añade `--restore-libraries`:
reconstruye bibliotecas privadas referenciadas ausentes con sólo MSGQ/MSGF capturados
y seleccionados explícitamente, luego mensajes por journal. QSYS independiente;
existentes/objetos ajenos intactos. No SAVLIB ni contenido no capturado inventado.
PASS1208Rust/125Python,52checks nativos,223regresiones y RC compuesto9.770s;
23artefactos restaurados. F05–F13 e ISO/ARM64/full/PG/Oracle siguen parciales.
GitHub ya funcionó; publicación WIP/develop requiere revisión fresca de cuota y
remoto. Todo este Cloud; bases/cadenas/evidencia preservadas, sin Andrex.

[D05BM](architecture/D05BM-message-queue-restore.md) añade `restore --restore-msgq`,
combinable con `--restore-msgf`: recupera MSGQ referenciadas ausentes con carrier
vacío acreditado y publica mensajes al final del journal. Existentes exactos se
conservan; no se inventan bytes ni se adopta un ID encontrado en otro nombre/tipo.
Bibliotecas y otros componentes siguen independientes. PASS1204Rust/125Python,
62checks nativos,161regresiones y RC compuesto9.774s;23artefactos recuperados.
F05–F13 e ISO/ARM64/full/PG/Oracle siguen parciales. GitHub401,cuotas desconocidas,
integración develop;todo este Cloud. Bases/cadenas y evidencia preservadas.

[D05BL](architecture/D05BL-integrated-message-restore.md) añade `restore --restore-msgf`:
recupera MSGF referenciados ausentes y publica mensajes al final de un intento
recuperable del journal. Catálogo existente exacto,UID/GID actuales,carrier0600;
no overwrite,adopción ni importación de metadata de seguridad. PASS1201Rust/125Python,
44checks nativos,244regresiones y RC compuesto9.521s;23artefactos restaurados.
MSGQ/bibliotecas y backup coordinado general siguen pendientes en F09. No aceptación
ISO/ARM64/full/PG/Oracle. GitHub401,cuotas desconocidas,develop;todo este Cloud.

[D05BK](architecture/D05BK-message-definition-backup.md) incorpora al checkpoint
las definiciones y atributos exactos de MSGF usados por mensajes vivos. Restore
rechaza catálogo ausente/cambiado; mantiene el requisito de restaurarlo de forma
independiente. Formato1 sigue soportado con cobertura explícita incompleta.
PASS1197Rust/125Python,34checks nativos,191regresiones y RC local compuesto10.530s,
con doc tests Rust;23artefactos recuperados por SHA/modo. Limpieza recuperable
previa conservó código,historia,bases,cadenas y evidencia. F05–F13 y aceptación
ISO/ARM64/full/PG/Oracle siguen parciales;GitHub401,cuotas desconocidas,develop.

[D07AH](architecture/D07AH-source-project-clone.md) cierra el circuito parcial de
copia completa de un proyecto SRC:identidad privada independiente,bytes/metadata
exactos,integridad,PDM/SEU,C/CL/GnuCOBOL con includes explícitos,edición aislada,
CALL,recompilación fallida que conserva el PGM y reinicio/journal. PASS43checks y
336regresiones;1194Rust/125Python aprobados reutilizados sin cambios de entradas,
fmt/build/Clippy/terminal y RC local compuesto restantes9.019sPASS. Probe antiguo
corregido para restaurar CMD capturado;incremento de1archivo evita duplicar22.
[Inventario por circuitos](plan/f05-f13-circuit-inventory-20261020.md):F05–F13 siguen
parciales. Sin aceptación ISO/ARM64 protegido/full/PG actual/Oracle. GitHub401,
cuotas desconocidas,integración develop;todo en este Cloud.

[D05BJ](architecture/D05BJ-message-file-command-policy.md) exige CMD QSYS vigente
schema82 y *USE para CRTMSGF/ADDMSGD/DSPMSGD antes del dispatch, conservando
permisos independientes de MSGF/biblioteca. Catálogo obsoleto/corrupto se rechaza
sin repair/adopción. PASS1189Rust/125Python,57checks nuevos y255regresiones;
RC45.828sPASS y22artefactos con restore incremental. Limpieza autorizada antes de
editar recuperó aproximadamente49MiB netos de workspace, con recovery exacto;
código/historia/cadenas/evidencias preservados. F05–F13 siguen parciales; no
ISO/ARM64/full/PG/Oracle. GitHub401, cuotas desconocidas, integración develop.

[D05BI](architecture/D05BI-message-file-lifecycle.md) añade CPYOBJ y CHKOBJINT
para MSGF existentes1..3: copia exacta privada independiente y verificación de
metadata/autoridad/definiciones sin mostrar texto ni reparar/migrar. PASS1188Rust/
125Python,61checks nuevos y140regresiones; RC46.360sPASS,22artefactos restaurados.
Checkpoint incremental por selección exacta evita copia raw intermedia; conserva
base requerida y todas las cadenas. F05–F13 y aceptación ISO/ARM64/full/PG/Oracle
siguen parciales. GitHub suspendido por401,cuotas desconocidas,develop.

La [herramienta de checkpoints de desarrollo](../scripts/README.md) conserva
incrementos por archivo sobre una base inmutable verificada, con reserva de
espacio y restore por SHA/modo. PASS121Python y recuperación independiente de
22artefactos; checkpoint1539bytes reutiliza sus binarios sin cambios. Es una
mejora del flujo local bajo espacio limitado; backup instalado y F05–F13 siguen
parciales. Limpieza autorizada de16metadata Rust recuperó95,1MiB reales, con copia
exacta/regeneración offline y código/historia/respaldos preservados. GitHub sigue
suspendido por401, cuotas desconocidas, integración develop.

[D05BH](architecture/D05BH-dtaq-byte-capacity.md) añade MAXBYTES por DTAQ sled,
compartido entre claves/productores, con MAXENTRIES explícito que acota el conteo.
Deriva payload vivo y rechaza antes del efecto; sólo consumo libera bytes. Legado
sin adopción/migración. Metadata82,TUI y backup de componente preservan el límite.
PASS1183Rust/90Python,75checks nuevos,216regresiones; RC46.059sPASS/22artefactos/restore en
cierre, con presupuesto62MiB previamente acreditado. Cuotas físicas/globales/perfil
y F05–F13 siguen parciales; ISO/ARM64/full/PG/Oracle no aceptados. GitHub suspendido
por401,cuotas desconocidas,integración develop.


[D05BG](architecture/D05BG-dtaq-capacity.md) añade MAXENTRIES opcional por DTAQ
sled FIFO/keyed, compartido entre claves y productores. Llena rechaza antes del
efecto; recepción libera lugar; legado permanece sin atributo ni migración.
Metadata81, TUI y backup de componente conservan capacidad. PASS1176Rust/90Python,
73checks nuevos y216regresiones; RC43.560sPASS/22artefactos/restore independiente en cierre.
Cuotas globales/perfil/bytes y F05–F13 siguen parciales, sin aceptación ISO/ARM64/
full/PG/Oracle. GitHub suspendido por401, cuotas desconocidas, integración develop.


[D05BF](architecture/D05BF-dtaq-entry-limit.md) añade el límite opcional
CRTDTAQ MAXLEN por entrada en FIFO/keyed sled: rechazo previo al efecto, definición
canónica revalidada y preservación en el backup de componente. Omisión conserva
legado sin adoptar/migrar. Metadata80; TUI muestra el límite. PASS local1169Rust/
90Python,69checks nuevos y435regresiones, con C/CL/GnuCOBOL y restore sintético.
RC45.310sPASS y respaldo recuperado; restore independiente en el cierre.
Cuotas globales/otros backends/
transacciones/backups coordinados y F05–F13 siguen parciales. Sin aceptación
ISO/ARM64/full/PG/Oracle; GitHub suspendido por401, cuotas desconocidas, develop.


[D05BE](architecture/D05BE-data-area-lifecycle.md) integra CPYOBJ y CHKOBJINT
para los formatos CHAR/LGL/DEC ya existentes. Copia valor/texto exactos a un
objeto independiente privado; verifica metadata/autoridad/payload sin mostrar
valor ni reparar/adoptar. Cierra ese parcial R02/R06/F05 y lo prueba según F11.
PASS local1162Rust/90Python,79checks nuevos,227regresiones y RC44.313s; backup y
restore independiente. ABI/backups coordinados/migración/F05–F13 siguen parciales;
ISO/ARM64/full/PG/Oracle no aceptados. GitHub suspendido por401, cuotas desconocidas,
integración develop. Sin tipos ni variantes nuevos.

[D07AG](architecture/D07AG-source-command-policy.md) completa el control de
catálogo vigente y *USE de los nueve comandos registrados de fuentes. Conserva
permisos de archivos, revisiones y journal; L400SRC interno mantiene su contrato.
Baseline de copia por nombre con CMD obsoleto o excluido queda rechazado.
PASS local1159Rust/90Python,54checks nuevos,282regresiones y RC42.801s; backup y
restore independiente. Otras familias CMD y F05–F13 siguen parciales; sin datos
existentes migrados ni aceptación ISO/ARM64/full/PG/Oracle. GitHub suspendido por401,
cuotas desconocidas, integración develop.

[D07AF](architecture/D07AF-source-first-member.md) implementa CPYSRCF
FROMMBR(*FIRST): un miembro por orden léxico canónico, con autoridad/CMD vigente,
revisión y journal existentes; no afirma orden físico IBM ni cambia nombres
exactos. PASS local1158Rust/90Python,46checks nuevos,236regresiones y RC41.289s.
Tras recuperación del workspace con /tmp vacío se reconstruyó offline sólo para
completar pendientes, preservando PASS previos. Otros selectores, campos editables,
migración y F05–F13 siguen parciales; ISO/ARM64/full/PG/Oracle no aceptados.
GitHub suspendido por401, cuotas desconocidas, PR17 draft/develop pendiente.

[D07AE](architecture/D07AE-seu-record-view.md) integra F20=Dates en SEU para
consultar fechas UTC/Unknown y secuencias ordinales de la revisión cargada.
Navega/localiza con revalidación, preserva editor al cancelar y limpia datos ante
error; sólo lectura, sin guardar/compilar/migrar. PASS local1155Rust/90Python,
34checks nativos nuevos y regresiones. Edición/numeración estable/migración
in-place y demás F05–F13 siguen parciales; ISO/ARM64/full/PG/Oracle no aceptados.
GitHub suspendido por401, cuotas desconocidas, integración develop.

[D07AD](architecture/D07AD-source-records.md) persiste fechas observadas por
registro en miembros nuevos y copias explícitas, con secuencia ordinal y consulta
por spans. Legados conservan fechas desconocidas; no se infieren de mtime.
Contenido y metadata se publican juntos y fallan cerrados ante corrupción o límite.
PASS local1151Rust/90Python,49checks nativos y regresiones. Vista/edición de esos
campos en SEU, numeración editable/migración in-place y F07/F05–F13 siguen
parciales; no acepta ISO/ARM64/full/PG/Oracle. Sólo local por401, develop.

[D07AC](architecture/D07AC-source-references.md) añade F7 en PDM/SEU para
referencias directas capturadas: compara FILE_ID/SHA actual, muestra MATCH/CHANGED/
PRIOR_FILE y cobertura parcial por registros inaccesibles o sin snapshots.
Revalida fuente/revisión/CMD/acceso y limpia filas ante error; no recompila.
Los constructores autenticados C/CL/CBL simples ahora capturan main y revalidan
antes de publicar como los bound/module. PASS local1145Rust/90Python,37checks
nativos nuevos y regresiones; backup/restore independiente. Fecha/secuencia,
símbolos/referencias transitivas, depurador y resto original F05–F13 siguen
pendientes; no certifica ARM64/full/PG/ISO/Oracle. Sólo local por401 de GitHub,
cuotas desconocidas y PR17 draft/develop pendiente de publicación/actualización.

[D07AB](architecture/D07AB-source-compile-options.md) integra F4 de PDM/SEU con
el prompt compartido: includes, binding MODULE, listados OUTPUT/OUTQ y formato
COBOL existentes. Protege el fuente y revalida catálogo/revisión/acceso antes de
guardar y compilar una vez; cancelar conserva el editor. Corrige la clasificación
de descripciones con comas como enums. F14 mantiene su comportamiento; F07 parcial.

[D07AA](architecture/D07AA-seu-line-commands.md) añade F6 en SEU para insertar,
eliminar, repetir, copiar y mover rangos del buffer. Valida operación completa y
tamaño antes de aplicar; conserva UTF8, undo y guardado con revisión/autoridad.
Complementa columnas y diagnósticos, sin guardar ni compilar automáticamente.
Opciones restantes, registros fecha/secuencia, depuración y F07 siguen parciales.

[D07Z](architecture/D07Z-seu-fixed-columns.md) cubre edición acotada por columnas
en SEU: INS/OVR, borrado sin desplazar el sufijo ASCII, posicionamiento y regla.
F8 selecciona *FREE/*FIXED COBOL para F14 en ese editor, con guardado autorizado
y revisión vigente. PDM conserva su formato predeterminado; opciones generales,
comandos de línea, registros con fecha/secuencia y F07 completo siguen parciales.

[D07Y](architecture/D07Y-compiler-source-diagnostics.md) añade diagnósticos
acotados de los compiladores C/CL/COBOL, con miembro/ID/SHA y línea/columna,
y navegación F15/F18 desde PDM/SEU en la misma sesión autenticada. Revalida
fuentes y acceso, rechaza contenido modificado o desconexión y conserva el
programa anterior ante fallos. Sin nueva ABI ni metadata; G07/depurador y F07
completo siguen pendientes. Incremento local únicamente tras el 401 de GitHub.

[D07X](architecture/D07X-catalog-cobol-modules.md), metadata79, añade
`CRTCBLMOD` autenticado con fuentes/COPY/formatos capturados y binding estático
C/CL/COBOL explícito en `CRTCBLPGM`, con referencias fuente canónicas también
para entrada en minúsculas. Revalida identidad, autoridad, descriptor,
fuentes y destino; conserva la generación anterior ante fallos. ABI nativa
GnuCOBOL acotada, sin cerrar ABI general/ILE/SRVPGM/activación ni F07 completo.

[D07W](architecture/D07W-native-cobol-modules.md) añade `cob400c --module`:
relocatable PIC `*MODULE/CBL` privado, validado y no ejecutable. La integración
nativa C→COBOL→runtime prueba referencias enteras/decimales exactas y CPF
explícito; admisión autenticada COBOL, ABI general/ILE y SRVPGM siguen pendientes.

[D07V](architecture/D07V-cobol-artifact-validation.md) valida el archivo producido
por COBOL antes de catalogar/publicar y unifica las nuevas salidas como `CBL`.
Conserva lectura de constructores históricos `cob400c/ELF` sin relabel ni reparación.
Compilación/CALL/reemplazo/listados/reinicio reales pasan con el toolchain cacheado;
no constituye aceptación de rootfs instalado ni protección real ARM64.

[D07U](architecture/D07U-program-bindings-view.md), metadata78, añade consulta
autenticada `DSPPGM ... DETAIL(*BINDING)` para versiones y dependencias
registradas. Exige *ALL del PGM, verifica bytes/registro y mantiene los snapshots
estáticos sin consultar ni adoptar dependencias actuales. Sin fuente/payload
ni reparación; no equivale a firma, ABI completo o aceptación instalada.


[D07T](architecture/D07T-catalog-cl-modules.md), metadata77, añade `CRTCLMOD`
autenticado y binding C/CL explícito, con ABI/entry capturados por el servicio.
Revalida fuente, permisos, identidad, bytes y descriptor antes de publicar;
reemplazo journaled conserva la generación anterior ante fallos. Contrato
text-v1 acotado, sin cierre de F07/ILE/byref/SRVPGM ni aceptación instalada.


[D07S](architecture/D07S-native-cl-modules.md) añade `clc --module --entry`
para módulos CL text-v1 nativos no ejecutables y enlace estático con C. Retorno
CPF separado del cierre de CALL, parámetros UTF8 acotados y locales frescas.
D07T incorpora ahora módulos CL autenticados; ILE/byref/SRVPGM y F07 siguen abiertos.


D11A corrige el gate RC para conservar los ejecutables de probes ya probados.
29 grupos/1116 tests y smokes PASS; seis probes y cinco salidas principales
conservan sus hashes, sin cambio de código productivo ni reducción de tests.


Revisión: 2026-10-20. Linux/400 dispone de una base de ejecución y desarrollo integrada. La distribución completa permanece en construcción conforme al [plan de implementación](plan/implementation_plan.md).

[Corrección de alcance Cloud](plan/cloud-validation-scope-correction-20261019.md):
los gates heredados UID/mensajes usaron Docker pese a la restricción de esta fase.
Se preservan sus resultados y se corrigen las afirmaciones de «sin contenedores»;
la validación actual excluye esos drivers. No aceptación instalada/full.

[D07R](architecture/D07R-catalog-c-modules.md), metadata76, integra CRTCMOD
y CRTPGM con fuente principal y MODULE explícitos. Worker/catálogo propios,
source/include/dependency IDs y hashes, autoridad actual y generación destino
revalidados antes de publicar; reemplazo conserva identidad/grants y errores
conservan PGM anterior. Módulos no ejecutables, copy/rename/delete journaled,
CL/C/CLI, listados y reinicio verificados.1116 Rust/90Python y native34 PASS;
regresiones/RC/helper cache5 completados20/10 tras recuperación de Cloud, sin
repetir core-v2/native-v3. No binder sin fuente, SRVPGM/byref/ILE/ISO integral.

[D07Q](architecture/D07Q-native-c-modules.md) implementa módulos C relocatables
y enlace estático explícito con snapshots privados y fingerprints ordenados.
Nuevo tipo *MODULE no ejecutable; política compartidav2.6, sin prueba kernel real.
1114 Rust/90Python, native29/regC18/soporte33/RC/helper cache5 PASS. Primer FAIL
de orden de manifiesto corregido y conservado; CRTCMOD/binding autenticado,
service programs/ABI general/aceptación instalada siguen pendientes originales.

[D07P](architecture/D07P-cl-output-publication.md) resuelve el mismo FAIL real
al enlazar CL. El AST se valida una sola vez conservando diagnóstico situado;
CLI usa intermedios privados, destino nuevo y metadata completa antes de publicar.
No altera lenguaje ni CRTCLPGM REPLACE.1113 Rust/90Python/native22/lógicos59 y
RC/helper cache5 PASS. CLI ya no escribe sidecars vecinos. Sin aceptación LLVM/
instalada/full; sólo edge tempfile cacheado, versiones sin cambio.

[D07O](architecture/D07O-c400-output-publication.md) corrige un FAIL real de
c400c: un fallo de enlace eliminaba el ejecutable anterior. Ahora construye en
privado y publica sin reemplazo, con metadata completa y sync; CRTPGM del
servicio conserva REPLACE explícito.1113 Rust/90Python/native18 y RC/helper5
cacheados PASS. CLI directo requiere destino nuevo; sólo edge tempfile ya
existente en lock, sin cambiar versiones. No aceptación instalada/full.

[D08G](architecture/D08G-message-retention-prompt.md) añade F6 desde DSPMSG:
consulta identidad actual por el servicio y abre revisión L400RTNMSG con sólo
cola/PLAN/ID, sin elegir cantidad o corte. La revisión abarca cola completa,
independiente de filtros visibles. Resultados PLAN se presentan en campos
paginables con hash/capacidad/números completos; F4 reabre consulta exacta.
1113 Rust/90Python/native12+F4reg11 y RC local PASS. Sin política/timer nuevo,
aplicación automática ni cierre de retención/F05/F08/ISO.

[D08F](architecture/D08F-message-operator-prompt.md) conecta F4 de DSPMSG al
prompt compartido, conserva cola/número/criterios y sesión, bloquea opciones
pendientes y mantiene modales/confirmaciones. Cancelar restaura pantalla y
revalida; entrada de cola no inventa destino ni anuncia F5 inoperante. Sin nuevo
parser/metadata/ABI/formatos.1107 Rust/90Python y native11/selección23, RC
local/terminal PASS; no aceptación instalada ni F08 integral.

[D05BD](architecture/D05BD-message-selection.md), metadata75, añade selección
compartida por tipo/atención/severidad mínima inclusiva en DSPMSG y RCVMSG no
consumidor. La TUI conserva criterios al refrescar y revalidar acciones; confirma
siempre por recibo explícito sin filtros de efecto. Formatos9/1/3 y ABI previos
se conservan.1103 Rust,90 Python,23 checks nativos propios y RC local PASS;
no cierre de mensajería/F05/ISO.

[D05BC](architecture/D05BC-quiescent-message-backup.md) agrega captura/verificación/
restore quiescente del componente de mensajes y esperas, con UID/NSS/catálogo/
autoridad actuales, límites y destino ausente. Preserva bytes/digests/números;
restore explícito actualiza el vínculo físico de esperas sin relanzar nada.
Backups coordinados de sistema/PG/jobs/MSGF, migración de dominio e instalación
siguen pendientes; resultados locales se registran en el checkpoint.

[D05BB](architecture/D05BB-explicit-message-severity.md), metadata74, agrega SEV0..99
explícita a mensajes inline y definiciones MSGF, conserva nivel en reply/ACK/retiro
y liga reintentos/digests. Formatos mensajes9/MSGF3 con lectura/migración de
anteriores cero; recibos cero históricos sin cambio. DSPMSG/TUI muestran nivel,
C/CL usan servicio; ABI C de recepción se conserva. No clasificación CPF/eventos,
escape/retención por severidad ni logging integral o F05 completo.

[D08E](architecture/D08E-authenticated-runtime-policy.md), metadata73, implementa
DSPPOLICY SCOPE(*RUNTIME): configuración actual del servicio y límites CALL
compartidos con el código que los aplica, guard ligado al runtime y loader facts
UNKNOWN si no está configurado. La pantalla elimina confianza ambiental y
expectedv1.0 obsoleto, conserva sesión/F4/F5 y errores sin fallback. Sin políticas
nuevas ni aceptación agregada/cgroups/full; el resto original sigue abierto.

[D08D](architecture/D08D-authenticated-catalog-history.md), metadata72, implementa
DSPAUD SCOPE(*CATALOG) sobre cambios completados del namespace: UID autenticado,
ALL con QSYS*ALL actual, filtros/páginas, proyección lógica sin valores privados y
rechazo íntegro de corrupción. CLI/CL/C y vista TUI ligada a la misma sesión con
F4/F5 verificados. No auditoría de denegaciones/usuarios, journal de datos,
retención/inmutabilidad ni F05/F08 integral; continúan los pendientes originales.

[D05BA](architecture/D05BA-durable-primary-batch-output.md) conserva stdout/stderr
del CALL batch principal en un archivo síncrono privado ligado al job/sesión antes
del spawn. DSPJOBLOG consulta salida activa/interrumpida y mantiene resultado
real, límites y autoridad. Crash/reap/reinicio, ACK sin replay y nested C/CL sin
duplicados verificados; resuelve el FAIL de stdout encontrado en D05AZ. Retención,
recursos/logging integrales y aceptación instalada siguen abiertos.

[D05AZ](architecture/D05AZ-native-interrupted-reconciliation.md) verifica RCVJOB
positivo con crash real del runtime privado, C/reap propios, efecto DTAQ revisado,
confirmación y backlog sin replay (20 checks). Binarios/core anteriores sin cambio.
El recorrido inicial registró FAIL de stdout en temporal CALL; D05BA lo atiende
con salida durable del principal. Historial de comandos y F05 integral siguen
separados; la fase continúa abierta.

[D05AY](architecture/D05AY-quiescent-dtaq-backup.md) agrega captura/verificación/
restore físico de una DTAQ sled FIFO/keyed quiescente, preservando mensajes e ID
allocator incluso vacía. Salud incierta/handles/locks impiden captura; mismo
catálogo/NSS/boot/plataforma, destino ausente y publicación sin clobber. CLI/C/CL
y reinicio same UID verificados; no backup coordinado ni migración entre hosts/DB.

[D08C](architecture/D08C-runtime-job-metadata.md), metadata71, proyecta F4/ayuda
y catálogo autenticado para números de job durables, conserva contratos legacy y
expone ocho controles ya existentes. SBMJOB hereda cola/prioridad de JOBD sin
sobreponer defaults del prompt. DSPJOBLOG distingue cancelación anterior al arranque
sin inventar salida. Native C/CL y controles/reinicio verificados; RCVJOB positivo,
políticas/recursos agregados y operación instalada siguen pendientes.

[D05AX/D08B](architecture/D05AX-named-user-jobs.md), metadata70, integra jobs por
perfil NSS con UID actual y autoridad previa intacta, catálogo/F4/CLI/CL/TUI.
DSPCMD/WRKCMD ya consultan definiciones QSYS compiladas por servicio con autoridad
actual y metadata estricta, sin reparación/ejecución. Comandos dinámicos, metadata
por contexto y aceptación operacional permanecen pendientes. [Continuación
F05–F13 viable en Cloud](plan/cloud-local-f05-f13-continuation-20261019.md).

[D05AW](architecture/D05AW-classified-long-local.md) revalida el batch largo
existente: C autenticado de35s, observación real tras30s, RUNPTY99/nice19,
desconexión/hold/release, deadline de clase y reinicios con menor techo sin replay.
Quince checks locales; reserva AS declarada desde Starting. Sin cambio de runtime,
PostgreSQL actual ni aceptación instalada/recursos agregados.

[D13A](architecture/D13A-ptf-package-construction.md) corrige construcción PTF:
destinos/modos exactos, fuentes completas, staging privado, checksums y archive
reproducible sin clobber. Native CLI verificado; produce staging sin firma.
Firma/trust/apply/rollback/recovery y mantenimiento instalado siguen pendientes.
[D13B](architecture/D13B-ptf-staging-integrity.md) añade inspección local acotada
de staging canónico: inventario/hashes/headers/CRC, sin extracción ni efectos.
Éxito sigue siendo sin firma y sin autorización de aplicación; los consumidores
operacionales heredados y su verificación antes de efectos permanecen pendientes.
[D13C](architecture/D13C-ptf-before-effects.md) elimina el camino inseguro de las
APIs PTF heredadas: apply/rollback/check retornan error antes de archivos/scripts
cuando faltan confianza e inventario recuperable. Se conservan las firmas API;
confirmar o verificar integridad sin firma no habilita instalación. Mantenimiento
operacional sigue pendiente, con consumidor nativo y canarios sin efectos.

[D05AU](architecture/D05AU-keyed-bounded-receive.md), metadata68, añade recibo
keyed HEX/MAXLEN antes del efecto y espera cooperativa con NSS/permisos/ID por
poll. Legacy conserva formato; C/COBOL/CL, cancelación, catálogo/restart verificados.
[D07M](architecture/D07M-cl-keyed-projection.md) añade salidas locales typed
HEXVAR/KEYVAR/LENVAR en CL C: un RPC acotado, staging completo y preservación
de los tres valores ante error. Native SRC/CALL/restart y canarios verificados;
ABI general y aceptación instalada permanecen abiertas.

[D05AT](architecture/D05AT-dtaq-health-lifetime.md) conserva el bloqueo por
persistencia incierta de DTAQ entre requests aunque se descarte el último handle.
Cierre quiescente controla la frontera de recuperación y rechaza usuarios vivos;
regresión de núcleo falla antes/pasa después, C/COBOL/CL y waits regresan PASS.
No recuperación integral, IO fault real, exactly-once ni aceptación instalada.

[D08A](architecture/D08A-trusted-support-diagnostics.md) corrige el diagnóstico
de soporte obsoleto: consulta readonly del loader con política/hooks actuales,
confianza root0, proceso vivo y catálogo exacto. Metadata sin confianza no
habilita enforcement/full. Cgroup presente se distingue de recursos de jobs no
integrados. Pruebas readonly/negativas/smokes verificadas; no certificación full. El
camino básico `--status` comparte lectura segura, cuatro campos y errores ante
metadata inválida; attachment global se distingue de enforcement por catálogo.

[D05AS](architecture/D05AS-quiescent-spool-backup.md) añade backup quiescente del
componente spool/writers y restore explícito fresco con SHA256, catálogo e
identidad/autoridades/NSS iguales. Conserva historia/counters/actores/recibos,
reancla sólo el directorio nuevo y no inicia writers ni reproduce entregas.
CLI nativo con writer sintético y reinicio verificados; no backup del root,
efectos externos, coordinación de stores, migración entre boots/hosts ni ISO.

Continuación CL C: [D05X](architecture/D05X-cl-escape-propagation.md) implementa
*ESCAPE* al nivel actual, con monitor del comando antes del programa y CPF exacto
propagado al llamador si no se captura, sin reejecutar el comando. No incluye
MSGF/colas de escape generales, LLVM ni aceptación operacional; ownership de
writer permanece inmutable. [D05Y](architecture/D05Y-ibm-outq-ownership-rename.md) añade transferencia directa de propiedad de OUTQ y renombre de cola registrada vacía con recuperación conjunta; operación completa sigue pendiente.

[D05Z](architecture/D05Z-keyed-data-queue-equality.md) añade DTAQ persistente por clave exacta (sled), read consumidor y peek no consumidor; [D05AA](architecture/D05AA-keyed-data-queue-console.md) añade vista dedicada EQ. [D05AB](architecture/D05AB-keyed-data-queue-orders.md) implementa las seis comparaciones con menor clave binaria calificante y FIFO entre iguales. [D05AC](architecture/D05AC-keyed-data-queue-operator-console.md) integra operadores en TUI y consolida aceptación cloud acotada. Colación IBM equivalente, ABI general y aceptación siguen pendientes.

[D05AD](architecture/D05AD-active-job-process-observation.md) separa vista activa de historial y añade observaciones de CPU/memoria ligadas a identidad del proceso, probadas en batch PostgreSQL cloud. No enforcement agregado ni jobs largos.

[D05AN](architecture/D05AN-runtime-priority.md), metadata63/scheduler13: RUNPTY
optativo de CLS se captura en JOBD/routing y se aplica al hijo como nice0..19,
sin elevar prioridad heredada ni cambiar el daemon. Revisiones/clear conservan
pins y lineage. JOBPTY/FIFO/holds se verificaron con jobs reales.
[D05AO](architecture/D05AO-dispatch-aging.md), metadata64/scheduler14: AGESTEP de
JOBD mejora prioridad efectiva por oportunidades elegibles perdidas, con crédito
persistente, captura inmutable y vista/TUI tipada. C/DTAQ confirman orden, holds,
restart y RUNPTY preservado. Recursos agregados y operación completa siguen
abiertos. No aceptación instalada/full.

[D05AP](architecture/D05AP-reviewed-message-retention.md), metadata65/mensajes7:
retención explícita KEEP de historial atendido con plan/confirmación, retiro de
lote atómico, entregas protegidas y ledger/dedup sin expiración. CLI/CL nativos
verifican stale/retry/restart. No política temporal/automática ni cierre de F05;
[D05AQ](architecture/D05AQ-message-queue-creation.md), metadata66, añade CRTMSGQ
persistente privado, creación journaled por CLI/CL, colas aisladas y reinicio con
IDs/historia conservados. Administración restante de colas sigue pendiente.
[D05AV](architecture/D05AV-ack-time-retention.md), metadata69/mensajes8, registra
fecha del primer ACK nuevo y añade corte BEFORE explícito con KEEP, revisión y
retiro atómico. Legacy sin fecha permanece desconocido/protegido en modo temporal;
CLI/CL/retry/restart verificados. Automatismo y operación integral siguen abiertos.

[D05AR](architecture/D05AR-unreferenced-message-queue-deletion.md), metadata67:
DLTMSGQ revisado exige cola sin referencias, *ALL/*CHANGE actuales e ID exacto.
Readback de persistencia incierta bloquea el store hasta reopen y evita
sobrescribir historia desconocida. Native CLI/CL/race/restart verificados;
rename con referencias y administración operacional completa permanecen abiertos.

[D07L](architecture/D07L-cl-logical-scalars.md) añade *LGL escalar CL C con dominio
exacto0/1, condiciones bare tipadas, asignaciones/entry protegidos y recibo completo
de área lógica que conserva valor ante error. Controles no implementados ya no
descartan ramas silenciosamente. ABI/lenguajes generales y aceptación instalada
siguen abiertos; el catálogo histórico104 se conserva con enmiendas explícitas.

[D07N](architecture/D07N-cl-logical-values.md) extiende las expresiones lógicas
a DCL/CHGVAR VALUE/VAL con destino *LGL, evaluación exacta/cortocircuito y copia
del resultado sólo sin CPF. Los handlers conservan contexto numérico y errores
sin mutación; SRC/CALL/restart verificados. ABI/lenguajes generales siguen abiertos.

Continuación Cloud 2026-10-18: recuperación de fuentes respaldada y restaurada
independientemente. El historial interactivo utiliza páginas privadas inmutables,
con secuencias globales y consultas FROM acotadas; conserva compatibilidad legacy
y rechaza capacidad agotada antes del efecto. Ver [contrato](architecture/interactive-history-pages.md)
y [checkpoint](plan/resume.md). Esto no implementa retención operacional ni
certifica journaling/recuperación de efectos o aceptación ISO.

[D07B](architecture/D07B-cl-numeric-conditions.md) corrige condiciones numéricas
CL del backend C: igualdad y orden exactos sobre operandos almacenados, con
CPF0006/monitores antes de cualquier rama ante datos inválidos. Requiere
recompilar programas; no cambia DCL/ABI general. El [contraste del backlog](plan/backlog-review-20261018.md)
separa capacidades existentes, brechas originales y límites de entorno/diseño.

[D07C](architecture/D07C-compiler-listings.md), metadata61: la compilación
catalogada C/CL/COBOL admite listados explícitos retenidos en OUTQ, con fuente y
diagnósticos acotados, hashes y resultado del compilador separado de publicación.
La integración debe recompilar los *PGM CL desde SRC con clc actualizado; el
fixture verifica reemplazo, ambas correcciones numéricas y CALL tras reiniciar.
D07/F07, ABI general y aceptación instalada permanecen abiertos.

[D07D](architecture/D07D-cataloged-compile-inputs.md), metadata62: C/COBOL
pueden compilar con1..8 miembros SRC seleccionados como headers/copybooks,
con snapshots autorizados y fingerprints históricos en programa/listado. No
implementa un grafo completo, rebuild automático o sandbox hermético del worker.

Decisión19/10: [D04D](architecture/D04D-db2-optional.md) confirma PostgreSQL
como arquitectura actual; Db2 Community es una opción futura. No hay ruta
ARM64 nativa verificada para la propuesta; no se declara incompatibilidad absoluta.

[D05AM](architecture/D05AM-cl-decimal-receipt.md) añade RTVDTAARA hacia CL
local *DEC con precisión/escala explícitas idénticas, valor completo y CPF antes
de cualquier copia parcial. No amplía el resto del almacenamiento o ABI CL.
PostgreSQL/DDS110 PASS en RAM califica caída real del proceso PostgreSQL, sin
acreditar persistencia en disco/reinicio del contenedor ni aceptación ISO.

[D07E](architecture/D07E-cl-assignment-bounds.md) corrige autocopia y
truncamiento silencioso en DCL/CHGVAR/argumentos del backend C de CL. Exceso de
capacidad devuelve CPF0006, sin valor parcial ni efectos posteriores del
programa. Sigue pendiente la ABI general; el transporte CALL no amplía buffers CL.

[D07F](architecture/D07F-cl-parameter-binding.md) impide que DCL sobrescriba
argumentos suministrados. Preserva texto/decimales exactos/vacíos y defaults de
los ausentes; rechaza firmas ambiguas antes de artefactos. ABI tipada general
y validación de todos los valores de entrada permanecen pendientes.

[D07G](architecture/D07G-cl-relational-validation.md) rechaza operadores
relacionales desconocidos/dinámicos en IF/WHILE/UNTIL con diagnóstico ubicado.
Evita tratarlos como falso o como un operador estático; conserva las seis
comparaciones y18 spellings previos. Una recompilación inválida conserva el *PGM.

El [inventario CL/ABI](plan/cl-abi-static-review-20261019.md) separa circuitos
implementados, contratos técnicos pendientes y calificación de plataforma.
[D07H](architecture/D07H-cl-variable-targets.md) cierra el rechazo de targets
DCL/CHGVAR inválidos antes de artefactos, sin cambiar tipos, LEN o ABI general.

[D07I](architecture/D07I-cl-scalar-declarations.md) implementa declaraciones
escalares explícitas en el backend C: capacidad UTF-8 para CHAR, precisión/escala
DEC y rangos INT exactos, entrada/asignación con CPF0006 sin copia parcial,
símbolos y diagnósticos ubicados. Conserva formas legacy sin LEN y contratos
de recibos particulares. Los104 casos v0.1 tienen ejecución propia; la ABI
in/out y los demás circuitos generales siguen abiertos.

[D07J](architecture/D07J-cl-logical-conditions.md) implementa composición de
condiciones con grupos, *NOT/*AND/*OR, precedencia y cortocircuito. Conserva CPF
antes de ramas/cuerpos si falla una comparación ejecutada y diagnostica símbolos
anidados o gramática inválida antes de artefactos.

[D07K](architecture/D07K-cl-exact-arithmetic.md) implementa expresiones VALUE/VAL
con suma/resta/producto/división exactos, grupos y signos, sin redondeo/truncamiento.
Conserva destino/CPF y default omitido; registra la enmienda S06 al catálogo previo.
Referencia/salida/registros, otros lenguajes y los demás circuitos originales siguen abiertos.

## Capacidades disponibles

[D05AJ](architecture/D05AJ-fifo-binary-receive.md), metadata58, añade recepción
FIFO binaria explícita RCVFMT(*HEX) con MAXLEN comprobado antes de consumir,
entrada vacía diferenciada de cola vacía y proyección CL acotada HEXVAR/LENVAR.
C/COBOL extraen bytes del recibo guardado sin recibir otra entrada. Envío y
recepción serializan secuencia/efecto; pérdida de respuesta sigue siendo incierta,
sin deduplicación ni promesa de exactly-once. Formatos1/2 y texto legacy siguen
vigentes; ABI CL general, otros backends y aceptación instalada permanecen abiertos.

R07/F06, metadata54: [L400DSPJRN](architecture/D04A-journal-observation.md)
consulta metadata confirmada por PF PostgreSQL permanente con autoridad actual
`*ALL`, límites explícitos y snapshot por llamada. No devuelve imágenes ni
infiere identidades Unix históricas. Secuencia de asignación no equivale a orden
de commit ni checkpoint. Administración JRN/JRNRCV y recovery siguen abiertos.

Metadata55/catalog7: [receivers sellados](architecture/D04B-journal-receivers.md)
por PF conservan eventos e imágenes internas mediante captura transaccional
acotada. Retención manual exige nombre/ID revisados y confirmación, con historial
durable y *ALL actual. El journal original permanece intacto. No implementa
objetos *JRN/*JRNRCV, cambio activo de receiver, replay o backup consistente.

[D04C](architecture/D04C-postgresql-backup.md) añade backup lógico consistente
del componente PostgreSQL mediante snapshot exportado y restauración verificada
en una base vacía aislada. Reconstruye permisos desde el catálogo, sin trasladar
credenciales de jobs. Formato inicial limitado al mismo namespace/boot y NSS
sin cambios; no incluye filesystem, migración de identidad, backup de sistema
o replay. La calificación instalada y los objetivos G09/RPO/RTO siguen abiertos.

[D07A](architecture/D07A-distribution-toolchain.md) hace obligatorias las
herramientas del rootfs, incorpora GnuCOBOL y pg-backup y añade comprobación
nativa C/COBOL antes de declarar la construcción lista. Staging y herramientas
nativas Cloud están probados; instalación Alpine/chroot e ISO permanecen sin
calificar. La ausencia de apk produce fallo antes de reemplazar el rootfs.

[D05AI](architecture/D05AI-binary-queue-abi.md), metadata57, añade envío DATAHEX
y extracción exacta de campos hex en buffers C/COBOL, sin padding ni truncamiento.
El resize vuelve al resultado guardado, sin repetir RCVDTAQ. Recibo keyed
binario existente; recepción FIFO legacy, ABI CL general y operación completa
siguen pendientes.

| Área | Alcance implementado |
| --- | --- |
| Objetos | Bibliotecas, tipos xattr, identidad persistente, descripción, autoridades, copia, rename y eliminación recuperable. Catálogo común de consulta para objetos y PF/LF. |
| Sesiones | Identidad obtenida del sistema operativo, contexto por job, QTEMP privado, biblioteca actual y lista de bibliotecas. Clientes persistentes de consola, C y CL. |
| Seguridad | Autoridades de propietario, usuario, grupo y público; revocación activa. Política eBPF sobre apertura, ejecución, metadata y operaciones de catálogo, con supervisión del loader. |
| Datos | Backend directo sled; PostgreSQL es el backend del servicio configurado compartido por SQL/PF/LF según D04D. PF/LF, miembros, claves compuestas y duplicadas, decimales exactos, fechas, cursores, bloqueos, SQL y transacciones sobre los mismos datos. Db2 permanece opción futura. |
| Desarrollo | Miembros fuente, PDM/SEU, DDS inicial de PF/LF y compilación CL/C/COBOL mediante el servicio. Publicación de programas que conserva la versión anterior ante errores. |
| Llamadas | CALL entre ejecutables CL, C y COBOL con contexto, cursores y transacción del llamador. Overrides por job y nivel de llamada, con fusión y limpieza al retornar. |
| Batch | Servicio con scheduler durable y admisión autenticada de CALL; prioridad/cupos de cola y subsistema, hold/release/end observados, resultado y log privado por número de job, recuperación conservadora sin retry. SBMJOB, vistas y controles TUI utilizan la sesión autenticada compartida y número durable. Definiciones JOBD/CLS y rutas *RTGE inmutables; RTGDTA optativo captura la ganadora, clase y binding revisados sin refresh ni fallback. Presupuestos optativos por JOBQ/SBS reservan límites AS declarados y conservan reservas inciertas hasta ACK; no miden RSS ni aplican cgroups. Ocurrencia única de calendario captura UTC/zona/offset con política explícita RUNONCE/SKIP y resolución DST; conserva identidad, presupuestos y routing. Recurrencia diaria/semanal finita de2–32 fechas admite todos los miembros atómicamente con ledger completo y UTC por fecha; cada miembro conserva permisos y recursos originales. Control revisado de series cambia sólo pendientes en una transacción, con *ALL actual de cola y subsistema; conserva ledger/historial y rechaza revisión obsoleta o miembros activos/inciertos. Cursor diario/semanal COUNT(*UNBOUNDED) con ventana1–32 y TZif capturado; tick autenticado acotado revalida identidad, autoridades y originales antes de materializar. Controles revisados L400DSPCUR/L400CTLCUR y ledger atómico con historial16MiB; no replay de Interrupted sin ACK. Otros calendarios, routing steps/pools, enforcement agregado delegado y semántica IBM completa siguen pendientes; ver D05. Wrappers FFI configurados remiten controles/consulta al servicio; registry y ruta directa local permanecen separados. |
| Spool | Servicio autenticado inline con OUTQ/ownership/ID revalidados, snapshot privado durable, hold/release/cancel y consulta. Writer autenticado acotado sólo en fixture explícito: owner/*ALL revalidados después del claim y antes del efecto privado, receipt exacto y reconciliación Interrupted sin replay. UI configurada consulta/controla spool por servicio y purga caché; WRKWTR administra un loop sintético ligado a sesión viva con stop/apagado unidos, sin daemon operacional independiente/destinos reales ni retención operacional. Ver D05C. |
| Data queues | Vista DSPDTAQ autenticada, binaria/no consumidora y acotada; envío MSG/DATAHEX y recepción revisados por ID/autoridad, sin fallback local. Keyed admite seis comparaciones y recibo exacto, accesible en buffers C/COBOL mediante D05AI. FIFO ofrece texto legacy o recibo binario explícito acotado mediante D05AJ; D05AL añade WAIT0..30 cooperativo por servicio, revalida identidad/autoridad por intento y libera catálogo durante vacío, con cancelación y sin replay; migración, ABI general, semántica operacional completa y full siguen pendientes. |
| Data areas | Servicio autenticado `*DTAARA` con `*CHAR` fijo 1–2000 bytes ASCII, `*LGL` textual 0/1 de longitud explícita1 y `*DEC` exacto con precisión1..63/escala explícita: crear/cambiar/mostrar/recuperar, autoridades y journal común. CLVAR local *CHAR con capacidad explícita en backend C y sin truncamiento. LGL cambia sólo el valor completo y conserva el formato CHAR anterior; ver [D05AH](architecture/D05AH-logical-data-areas.md). [D05AK](architecture/D05AK-decimal-data-areas.md) añade decimal canónico completo sin flotantes/redondeo, valor/metadata exactos y nuevo formato separado; CHAR/LGL no se convierten. ABI tipada general, Unicode y operación integrada pendientes. |
| Consola | Pantallas 80×24/132×27, acceso, menús, F4/F9 y navegación con estado. PDM permite elegir archivo fuente y enviar opciones múltiples; SEU protege cambios sin guardar. Spool local presenta atributos persistidos, opciones múltiples y visor con recarga. Bibliotecas, objetos, trabajos, perfiles y autoridades procesan tandas con destinos capturados y ayuda de la operación activa; jobs, deshabilitaciones y revocaciones tienen confirmación individual. |
| Plataforma | Herramientas de userspace, rootfs, initramfs, ISO, instalación, soporte y migración. Los artefactos finales requieren calificación. |

Los contratos y límites se publican en [arquitectura](architecture/) y en la [matriz de comandos](COMMAND_MATRIX.md). Las rutas directas y las del servicio tienen alcance diferente; la existencia de un comando no acredita todas sus opciones.

## Requisitos abiertos

La base histórica de mensajes metadata34/schema2 ya fue extendida por MSGF,
escape, recepción y retención en subconjuntos documentados en D05B/D05X/D05AP/
D05AV. No se vuelven a declarar completamente ausentes. Políticas/retención
automática, logs/ABI generales y aceptación operacional continúan abiertos.

- Completar scheduler operacional: comandos/admisión, job descriptions/classes, recursos, jobs largos, planificación periódica y reconciliación de workers. Mensajes con respuesta, data areas, spool autenticado y writers.
- Identidad general por biblioteca/nombre/tipo, ciclo completo de perfiles y autoridades especiales.
- DDS completo, administración de journal, migración productiva y recuperación instalada.
- RPG, adaptación de archivos COBOL, SQL embebido, parámetros por referencia, módulos, service programs y depuración.
- DSPF y PRTF definidos por aplicaciones, subfiles y aplicación de aceptación multiusuario.
- Administración integral desde consola; backup y restore consistentes, mantenimiento firmado y reversión.
- Instalación, IPL, rescate, aceptación operacional y calificación de la ISO final.

Estos requisitos mantienen abiertos los gates del plan. Las pruebas técnicas parciales no sustituyen la aceptación operacional.

## Validación

```sh
cargo fmt --all --check
cargo clippy --workspace --exclude l400-ebpf --all-targets -- -D warnings
cargo test --workspace --exclude l400-ebpf --no-fail-fast -- --test-threads=1
```

La integración real del servicio se ejecuta con `scripts/test/test_runtime_toolchain.py` sobre artefactos preconstruidos. Incluye compiladores nativos, separación entre UID, datos PostgreSQL, DDS y CALL anidado. Véase [construcción y pruebas](../scripts/README.md).

Los resultados reproducibles se conservan en `output/validation/`; el [registro de implementación](plan/baseline.md) identifica alcance y evidencia. La cobertura medida es de líneas y debe interpretarse junto con las pruebas funcionales. La calificación de instalación y perfil `full` requiere pruebas propias sobre la distribución.

Mensajes F05: subconjunto durable de inquiries/respuesta única, transporte autenticado y autoridades granulares opt-in, espera propia, integración CL/C y consola DSPMSG de operador. Revalida permisos, origen y queue ID, separa lectura de respuesta y recupera decisiones persistidas sin adoptar ni relanzar procesos. Planes de migración durables explícitos no se activan al arrancar. L400DSPGRANT inspecciona grants y L400AUTPLAN prepara/consulta propuestas inmutables mediante identidad y autoridad revalidadas; no permite activar ni editar derechos. El worker persiste correlación tipada número de job/sesión antes del CALL; se recupera como historia sin adopción y su consulta revalida acceso. No hay migración real/QSYSOPR ni aceptación operacional completa; La espera efectiva batch se registra y recupera conservadoramente; L400DSPWAIT y la pestaña Wait de WRKJOB revalidan contexto y derechos sin exponer payload. RCVMSG/MSGF, tipos/retención, espera interactiva operacional y reconciliación de workers continúan pendientes. Contratos y evidencia: [D05B](architecture/D05B-inquiries.md) y [checkpoint](plan/resume.md).

Actualización F05 cloud 2026-10-08: loop de writer sintético ligado a sesión viva
L400STARTWTR/L400ENDWTR, revalidación antes de cada efecto, apagado unido y reopen
Interrupted sin adopción/replay. WRKWTR ofrece opciones múltiples/reconciliación
revisada sobre runtime y distingue sesión histórica de supervisor vivo. D05C y
checkpoint contienen evidencia/límites. No califica writers operacionales,
destinos reales, retención o gates full/F05–F13.

Continuación F05: CRTOUTQ/DLTOUTQ autenticados publican/eliminan sólo OUTQ sintéticas
con journal, identidad exacta y autoridad actual. Registro durable de cola, spool
o writer impide borrar; DLTOBJ/RNMOBJ no eluden ese lifecycle. WRKWTR F6 revisa
OUTQ/ID y configura writer Stopped, sin efecto ni owner suministrado. La operación
real, destinos/retención y job descriptions/classes siguen pendientes.

JOBD/CLS WIP: definiciones privadas journaled e inmutables, defaults por SBMJOB
JOBD explícita y política capturada en scheduler v3. Dispatch/CALL revalidan
NSS/autoridad/ID/SHA; procesos hijos observan CPU/AS acotados y deadline efectivo.
No identidad desde definición ni adopción tras sustitución. Recursos agregados,
cgroups/routing/classes por subsistema y políticas completas permanecen abiertos.

Integración ISO WIP (2026-10-10): live default Sign On/menú TCG real success.
Demo PostgreSQL opt-in empaquetada, pero initdb falla como postgres por acceso
/dev/null; el recorrido C/SBMJOB/WRKACTJOB/SQL en guest no está aceptado. Ajuste
null efímero propuesto, sin aplicar bajo restricción de seguridad. No identidad
GitHub bloqueada ni cambios de runtime a root; ver checkpoint y D05E. Persistencia,
instalación/reboot, perfil full y alcance maestro siguen pendientes.

Catálogo MSGF WIP (2026-10-10): CRTMSGF privado, ADDMSGD inmutable y DSPMSGD
autenticados, límites y journal del namespace; metadata35 y tipo compartido
*MSGF. Transporte desde definición todavía pendiente. No bootstrap de QCPFMSG,
migración real de autoridades ni gates aceptados. [D05F](architecture/D05F-message-files.md).

Envío MSGF WIP: servicio y CL C resuelven definición autorizada actual y copian
texto/tipo con procedencia durable en schema3. Retry compara catálogo/MSGID y
no adopta reemplazos. Migra historia1/2 sin atribuir origen inventado. No
sustitución, escape, recepción/retención ni nuevo gate aceptado. Ver D05F.

MONMSG en CL C compara ahora el CPF completo, conserva CPF0000 genérico y
rechaza filtros inválidos antes de compilar. El runtime mantiene el ABI
numérico y una identidad efímera por thread; el escape real y su ámbito de
llamada siguen pendientes. [Contrato D05G](architecture/D05G-cpf-monitors.md).

El contrato actual de mensajes retiene todos los estados, sin consumo ni
evicción automática. La validación de saturación y recuperación se amplía sin
nuevos endpoints. Sustitución, recepción/ACK y política de retención necesitan
las decisiones enumeradas en [propuesta D05H](architecture/D05H-message-next-contract.md);
la propuesta no está aprobada ni habilitada y no resuelve la demo PostgreSQL.

Decisión de producto2026-10-10: UTF-8 en mensajes y prioridad de experiencia
AS/400 coherente sin requisito binario/interoperabilidad IBM. D05I especifica
variables explícitas conservando literales y autoridades. SSH directo a terminal
del producto sin fallback shell queda como requisito posterior, sin configuración
de accesos reales autorizada. ISO sigue pendiente por CDN; commits nuevos locales
sin Actions/push, no gates aceptados.

Entrada SSH del template: preflight anterior a perfiles/rescate, exec directo
a la TUI y cierre en salida/fallo, sin shell fallback. Ocho tests PTY locales;
no servidor SSH real ni configuración aplicada. Identidad/autorización runtime
existentes. E2E SSH y gates permanecen pendientes.

E2E SSH/TUI (2026-10-10): 23 comprobaciones en contenedor sin red externa,
loopback22222 no publicado, UID1001/claves sintéticos descartados. Sign On
y entrada usable80x24/132x27, F3, desconexión y SIGTERM cierran y restauran
terminal sin shell. No servidor host/Oracle modificado, ISO/deployment ni login
posterior de perfil/runtime certificados. Tres regresiones de dependencias y
ocho de entrada pasan; artefactos Rust existentes reutilizados.

ACK aprobado e implementado (2026-10-10): L400ACKMSG marca atendido con
historial/actor/clave durables, sin consumo de reply ni liberación de capacidad.
UI7 revisión distinta de6 respuesta; permisos de lectura/respuesta/confirmación
se revalidan. SnapshotMSGQ6, metadata39; migración conserva registros previos.
Pruebas Rust y sondas nativas documentadas en resume. Eliminación
administrativa separada implementada según D05L: sólo atendidos, *ALL actual,
decisiones acotadas sin payload y bloqueo de entrega viva. Libera slots vivos
sin readmisión, TTL ni purga automática. D05M permite observación histórica inactiva
de waits tras retirada; retención operacional completa sigue pendiente. WIP/gates abiertos, sin
push/Actions; evidencia y alcance vigente en resume.

Reconciliación F05 ampliada (D05N/D05O): joins de writers siguen supervisados,
Running huérfano se interrumpe sin replay, fallo batch no desaparece al retirar
handle y cierre propaga panic/finalización incierta. Conexiones se unen y su
cupo se libera al fallar. Se conserva revisión/autoridad vigente, retención manual
sin TTL inventado y alcance completo; evidencia/pendientes G05 en resume.

Pasada acotada D05P: creación de thread fallida queda LaunchError sin ejecución,
reserva/publicación batch se serializan y pérdida de log después del efecto
bloquea supervisión/replay. Cuatro regresiones nuevas cierran ventanas de
lanzamiento/binding/log y concurrencia; no certifican G05 ni destinos reales.
Lista finita cloud/aceptación externa y evidencia en D05P/resume.

D05Q añade historial durable y acotado de comandos por job/sesión batch:
intención antes del despacho, resultado posterior y referencias a mensajes/spool,
sin copiar argumentos o payload privado. DSPJOBLOG lo presenta durante ejecución
y tras interrupción; fallo de historia bloquea/requiere revisión, no replay.
Continúan pendientes el job log operacional completo, recepción/escape general,
drivers/destinos reales y aceptación externa G05; evidencia vigente en resume.

D05R añade RCVMSG no consumidor (llegada, no espera de reply), reautorización de
cola/NSS y salidas CL C; ACK/reply/removal siguen separados. Writer sintético usa
interfaz privada de driver con claim/actor y recibo exactos; mocks no activan
ningún destino. Consumo/escape general, salida real y G05 permanecen pendientes.

D05S integra WRKSPLF JOB y la pestaña Spool de WRKJOB: número, SessionId y origen
históricos exactos con autoridad actual de job/OUTQ. Vista de metadatos, sin
fallback. Recorrido nativo une job/log/spool y writer sintético con restart;
job logs completos, consumo/escape general, full/destinos reales y G05 pendientes.

D05AE agrega diagnóstico de causa de interrupción y pruebas de ciclo de vida batch,
conservando límites actuales. Jobs largos no están habilitados: ver
[contrato y pendientes](architecture/D05AE-bounded-call-lifecycle.md).

D05AF separa ejecución batch durable y espera del cliente mediante presupuesto
finito del host capturado en admisión, default30s intacto y opt-in de integración.
ENDJOB *IMMED cancela también espera SQL del worker; CPU/RSS de proceso no se
presentan como recursos agregados. [Contrato/limitaciones](architecture/D05AF-finite-batch-host-budget.md).

D05AG permite TIMEOUT Linux explícito31..120 en CLS v3, con scheduler12 y
reserva AS declarada. Defaults y clases v1/v2<=30 permanecen.
[Contrato y límites](architecture/D05AG-classified-long-batch.md).
