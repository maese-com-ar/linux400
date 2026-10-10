# Linux/400 — Estado del producto

Revisión: 2026-10-09. Linux/400 dispone de una base de ejecución y desarrollo integrada. La distribución completa permanece en construcción conforme al [plan de implementación](plan/implementation_plan.md).

## Capacidades disponibles

| Área | Alcance implementado |
| --- | --- |
| Objetos | Bibliotecas, tipos xattr, identidad persistente, descripción, autoridades, copia, rename y eliminación recuperable. Catálogo común de consulta para objetos y PF/LF. |
| Sesiones | Identidad obtenida del sistema operativo, contexto por job, QTEMP privado, biblioteca actual y lista de bibliotecas. Clientes persistentes de consola, C y CL. |
| Seguridad | Autoridades de propietario, usuario, grupo y público; revocación activa. Política eBPF sobre apertura, ejecución, metadata y operaciones de catálogo, con supervisión del loader. |
| Datos | Backend directo sled y servicio PostgreSQL opcional. PF/LF, miembros, claves compuestas y duplicadas, decimales exactos, fechas, cursores, bloqueos, SQL y transacciones sobre los mismos datos. |
| Desarrollo | Miembros fuente, PDM/SEU, DDS inicial de PF/LF y compilación CL/C/COBOL mediante el servicio. Publicación de programas que conserva la versión anterior ante errores. |
| Llamadas | CALL entre ejecutables CL, C y COBOL con contexto, cursores y transacción del llamador. Overrides por job y nivel de llamada, con fusión y limpieza al retornar. |
| Batch | Servicio con scheduler durable y admisión autenticada de CALL; prioridad/cupos de cola y subsistema, hold/release/end observados, resultado y log privado por número de job, recuperación conservadora sin retry. SBMJOB, vistas y controles TUI utilizan la sesión autenticada compartida y número durable. Definiciones JOBD/CLS y rutas *RTGE inmutables; RTGDTA optativo captura la ganadora, clase y binding revisados sin refresh ni fallback. Presupuestos optativos por JOBQ/SBS reservan límites AS declarados y conservan reservas inciertas hasta ACK; no miden RSS ni aplican cgroups. Ocurrencia única de calendario captura UTC/zona/offset con política explícita RUNONCE/SKIP y resolución DST; conserva identidad, presupuestos y routing. Recurrencia diaria/semanal finita de2–32 fechas admite todos los miembros atómicamente con ledger completo y UTC por fecha; cada miembro conserva permisos y recursos originales. Control revisado de series cambia sólo pendientes en una transacción, con *ALL actual de cola y subsistema; conserva ledger/historial y rechaza revisión obsoleta o miembros activos/inciertos. Cursor diario/semanal COUNT(*UNBOUNDED) con ventana1–32 y TZif capturado; tick autenticado acotado revalida identidad, autoridades y originales antes de materializar. Controles revisados L400DSPCUR/L400CTLCUR y ledger atómico con historial16MiB; no replay de Interrupted sin ACK. Otros calendarios, routing steps/pools, enforcement agregado delegado y semántica IBM completa siguen pendientes; ver D05. Wrappers FFI configurados remiten controles/consulta al servicio; registry y ruta directa local permanecen separados. |
| Spool | Servicio autenticado inline con OUTQ/ownership/ID revalidados, snapshot privado durable, hold/release/cancel y consulta. Writer autenticado acotado sólo en fixture explícito: owner/*ALL revalidados después del claim y antes del efecto privado, receipt exacto y reconciliación Interrupted sin replay. UI configurada consulta/controla spool por servicio y purga caché; WRKWTR administra un loop sintético ligado a sesión viva con stop/apagado unidos, sin daemon operacional independiente/destinos reales ni retención operacional. Ver D05C. |
| Data queues | Vista DSPDTAQ autenticada, binaria/no consumidora y acotada, envío/recepción revisados por ID/autoridad; sin fallback local. Confirmación de cabeza FIFO y ACK fallido sin replay. Colas keyed, migración, semántica operacional completa y full pendientes; ver D05D. |
| Data areas | Servicio autenticado `*DTAARA` con `*CHAR` fijo 1–2000 bytes ASCII: crear/cambiar rango/mostrar/recuperar, autoridades y journal común. CLVAR local *CHAR con capacidad explícita en backend C y sin truncamiento. Tipos restantes, ABI tipada general y operación integrada pendientes; ver D05A. |
| Consola | Pantallas 80×24/132×27, acceso, menús, F4/F9 y navegación con estado. PDM permite elegir archivo fuente y enviar opciones múltiples; SEU protege cambios sin guardar. Spool local presenta atributos persistidos, opciones múltiples y visor con recarga. Bibliotecas, objetos, trabajos, perfiles y autoridades procesan tandas con destinos capturados y ayuda de la operación activa; jobs, deshabilitaciones y revocaciones tienen confirmación individual. |
| Plataforma | Herramientas de userspace, rootfs, initramfs, ISO, instalación, soporte y migración. Los artefactos finales requieren calificación. |

Los contratos y límites se publican en [arquitectura](architecture/) y en la [matriz de comandos](COMMAND_MATRIX.md). Las rutas directas y las del servicio tienen alcance diferente; la existencia de un comando no acredita todas sus opciones.

## Requisitos abiertos

Mensajes F05 (metadata34): *INFO y *DIAG explícitos en SNDPGMMSG por servicio
conservan historial durable sin consumo ni respuesta; CL C y consola comparten
el contrato. Schema2 exige tipo y migra inquiries1 sin cambiar su contexto.
MSGF, escape, recepción, retención y aceptación operacional siguen abiertos;
ver [D05B](architecture/D05B-inquiries.md).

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
