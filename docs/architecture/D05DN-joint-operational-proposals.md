# D05DN — propuestas conjuntas17 sobre documentos existentes

27/10/2026 sobre `a9a2f479d314cd980445dd30e382b1177c4976ad`.
Desarrollo puro de coordinación state/sessions/pools/catálogo. No cambia formatos,
abre stores, activa un backend ni crea otro dispatcher.

## Recorrido implementado

`cohort::operational` consume/devuelve el mismo `Input` existente. Su perfil exige
schema17 explícito y payloads de catálogo presentes; rechaza conversión implícita,
catálogo omitido, duplicados JSON, excesos y versiones desconocidas. Candidate,
paquete frío/selector, pools1 y sesiones1/2 conservan sus contratos.

`validate` comprueba el Snapshot completo, device/inode de sesiones y Directory,
dominio del pool, asociaciones exactas de cola/subsistema/OBJID, contexto de cada
membresía/binding y cierre de JOBD/clases/routing. Reutiliza codecs/validadores
reales; no refresca pins. Catálogo y documentos no editados conservan sus bytes.

`transition` acepta una propuesta D05DM sólo para su preimagen lógica exacta.
`Change<T>` guarda un hash privado del Snapshot canónico de origen; la comparación
es de datos, **no Approval, autenticación, recibo de entrega ni CAS durable**.
Una edición se rechaza si deja sesiones/membresías huérfanas o políticas que ya
no corresponden a los payloads. No se verifica frescura de objetos en disco.

`bind_session` usa el mismo nuevo `Record::prepare_binding` que consume
`Bindings::bind_database_with` antes de su writer original. Conserva contexto,
queue, ID, versión y DB-context capturados. ID/contexto incompatibles o sesión
compartida entre jobs fallan. Una asociación exacta es idempotente; None sigue
siendo desconocido, no false ni true inferidos, y no se actualiza silenciosamente.

`attach_claim`, `settle` y `prepare_worker` usan los reductores extraídos de
PoolManager y su preparación de revisión/capacidad. Los puntos reales
`current_binding`, `change`, `attach_claim`, `release_launch_failure` y
`release_terminal` comparten ese código. El conversor frío comparte el checker
cruzado. Estos cambios no ejecutan ningún backend ni mueven un PID.

`prepare_worker` propone pool y sesión juntos: si falla cualquiera, no devuelve
una salida parcial. Equivale a componer los mismos reductores individuales.
No deshace fases aceptadas previamente ni cambia que el Manager instalado
mantiene sus commits separados. No ofrece atomicidad de I/O distribuido.

La preparación de settlement compara resultado e identidad de proceso capturados;
no demuestra reap, grupos vacíos o liveness. Esas obligaciones siguen en el
caller instalado existente. Un fallo conocido de launch sin proceso permite
preparar liberación lógica; Interrupted no permite attach/settlement/rebind ni
replay. Un bind exacto histórico no concede permiso para ejecutar otra vez.

## Conexión real y límites verificables

Se preservan byte por byte Scheduler y sus funciones open/recovery/health/writer,
Bindings::open y su write/poison/assign, PoolManager::new/snapshot y su tramo CAS,
FileBackend, Manager y hooks autenticados/pool físico. Las autorizaciones, bloqueo
por persistencia incierta y `require_physical_backend` no se retiran.

Sólo se ejecutaron funciones puras de los reductores nuevos y tests aislados
previamente admitidos. Los writers de sesiones/pools/scheduler se compilan y
revisan, no se invocan por un Scheduler construido manualmente u otra ruta.
No instalación, Worker/CALL, servicio/red, proceso real, SQL real ni recovery.
Los datos de PID, UID/perfil, flag DB y rutas son fixtures, no identidad/prueba
de autoridad. Hashes nunca generan Approval ni confianza nativa.

El chequeo cubre el **ámbito declarado** de los cuatro documentos, no todo Linux/400.
No inventa sesiones ausentes ni afirma que todo Running tenga recursos completos.
No compromete logs/journal/historial/objetos externos junto con esos documentos,
no transforma el paquete frío en runtime y no recupera un estado de I/O incierto.
El caller todavía debe poseer el conjunto y verificar autoridades y efectos reales.

## Verificación ampliada

[Recibo](../plan/d05dn-coordination-evidence-20261027.json) registra comandos,
fuentes y resultados actuales. Ocho casos nuevos cubren el ciclo
claim→pool/sesión→start/hold→finish→settlement, preimagen obsoleta, contexto/ID/
directorio incorrectos, políticas/catálogo incompatibles, versionado/None,
rechazo de incertidumbre, duplicados y fallo en la segunda asociación/revisión.

Se amplía la regresión de las tandas publicadas a registros y SQL caller-owned
RPG/GnuCOBOL sobre drivers sintéticos, sesión SQL abstracta default, vistas TUI y
las CLI de paquetes. Son módulos propios reales ejecutados en proceso; no motor
Db2/PostgreSQL ni JobSession instalado. Se omiten explícitamente suites que abren
Scheduler/stores, journal/recovery o procesos. libxml sigue con su advertencia
previa de versiones; no se cambia el host ni se califica XML.

## Qué no se puede cerrar por la exclusión F09

Faltan **código** del backend durable17 y su selección instalada, conexión conjunta
a los puntos reales de commit y coordinación de efectos con sesiones/pools/
catálogo/logs. Las propuestas y validación conjunta ahora existen; su persistencia
operativa no está implementada por devolver un Input ni es sólo un test pendiente.
Es posible evaluar más funciones separables sin ejecutar esa instalación.

No se puede certificar la ruta instalada de apertura, incertidumbre de I/O,
recuperación/historial/replay ni formular una repetición fiel del ensayo F09. El
único antecedente disponible dice que el servicio detuvo un ensayo de recuperación
del historial con alerta de seguridad; faltan acción/target/reason del evento
original. Las delegaciones actuales del hilo01a17287-0417-7612-9326-29f9b2203011
prohíben expresamente abrir/activar esa integración, sus writers y recovery/F09.
No hubo una nueva denegación en D05DN ni se intentó reconstruir ese evento.

Para revisar un ensayo que cruce esa frontera se necesita el registro original
más una delimitación explícita de operación/datos/entorno que permita decidir su
independencia y autorización. No se pide levantar F09 genéricamente. Db2/SDK,
fuentes DDS incompletas, confianza PTF y aceptación ISO/ARM64/musl conservan
impedimentos propios; no se atribuyen automáticamente a F09.

[Mapa del plan](../plan/development-blocks-20261027.md): desarrollo, insumos y
aceptación instalada separados. SLS/LIC/TIMI y features futuros sin ampliación.
