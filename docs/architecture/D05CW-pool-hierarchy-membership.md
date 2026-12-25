# D05CW — gestión de pools conectada al scheduler con backend de fixture

## Circuito original R05/F05 y R12/F08 desarrollado

D05CV completó parámetros físicos y readback. Faltaba gestionar su jerarquía,
capacidad y relación con jobs. `scheduler::pools::PoolManager` ahora posee un
`Scheduler` real y un backend explícito de configuración. No es otro decoder:
reutiliza `cgroup::pools::PoolPolicy` sin modificarlo ni sus límites.

El incremento permite crear un árbol, configurar caps, revisar capacidad,
asociar colas fijadas a hojas, incorporar claims Starting y retirar membresía
ante fallo de lanzamiento conocido sin proceso. El backend incluido es
`FixtureBackend`, un store en memoria con compare/exchange bajo Mutex; no existe
adaptador cgroup/servicio instalado en esta tanda.

## Reglas de capacidad y jerarquía

* Un root por árbol y hasta128 pools. Nombres con el validador de objetos
  existente, como etiquetas sin paths. Cada creación recibe una generación de
  configuración monotónica: un nombre eliminado/recreado no adopta referencias
  anteriores. No son objetos de catálogo nuevos, credenciales ni autoridad.
* Hijos referencian una encarnación de padre existente. Se rechazan referencias
  obsoletas, raíces múltiples y ciclos mediante recorridos iterativos acotados.
* Política conservadora explícita del componente: suma de caps de CPU, memoria
  máxima y tareas de los hijos directos no supera el cap del padre. El período
  CPU es el ya fijado por Limits; pesos relativos y memory.high no se suman.
  No se afirma que Linux exija esta política ni que los caps reserven recursos.
* Capacidad muestra configurado/asignado a hijos/sin asignar. Un nieto se cuenta
  dentro del cap de su padre, sin duplicarlo en el abuelo. El root es capacidad
  declarada: no RAM/CPU físicos observados ni inventario validado del host.
* Sólo hojas no root reciben rutas/membresías. Una hoja con ruta no se convierte
  en nodo interno. Subárbol con membresías debe drenarse antes de cambiar caps;
  hijos/rutas/membresías impiden borrar un pool. La eliminación exige quitar
  primero las referencias existentes, sin borrado en cascada.

## Conexión con jobs reales del scheduler, sin executor

`route_queue` exige el QueueBinding actual completo (JOBQ/SBS y ambos IDs),
no una cola homónima ni un fallback. `attach_claim(number)` usa el único
scheduler poseído: exige Starting sin proceso/resultado, binding fijado y ruta
explícita vigente. Conserva número, contexto completo (UID/GID/grupos/perfil/
library list), binding y pool. No mueve PID, no crea worker ni cambia el job.

Un job tiene como máximo una membresía; reattachment se rechaza. Rerouting o
eliminación de ruta ocupada se rechaza antes de commit. Un contador separado
muestra asociaciones de jobs por subárbol: **jobs no son tareas/PIDs**, y la
memoria AS de clase no se transforma en RSS o memoria física reservada.

`release_launch_failure` requiere Failed/LaunchError sin proceso y la misma
identidad/contexto capturados. Libera sólo la asociación, no borra el job ni sus
resultados. Un registro pendiente, desconocido, ocupado o diferente no se da por
terminado. No se añade recuperación de intentos interrumpidos, historial o F09.
Terminación/reap/detach de workers reales siguen pendientes de otro contrato.

PoolManager vincula el backend al directorio absoluto de su scheduler y rechaza
otro dominio. Es una clave lógica para este owner, no prueba kernel/inodo ni
identidad durable tras sustitución/restauración del root. No se provee guardar/
reabrir el backend ni reconciliación automática de roots, memberships o procesos.

## Atomicidad real del backend de fixture y fronteras

Cada operación carga/valida el estado, prepara una copia completa, valida reglas
y confirma una revisión exacta. Backend exige que un error no cambie el store;
FixtureBackend implementa eso, rechaza CAS obsoleto y overflow, sin reintentos.
El contrato es de **configuración**, no una transacción de escrituras del kernel.

Las operaciones de pools no escriben Scheduler JSON. Claim/finish pertenecen
al scheduler existente; no hay transacción conjunta de dos stores ni despacho
automático integrado. Si falla attach, el claim Starting sigue igual: el caller
debe resolverlo mediante el flujo permitido, nunca lanzar por inferencia.
No se cambia admisión/prioridad/aging ni el contrato de autoridades existente.

Los tests usan el backend incluido y scheduler/JSON reales en directorios
sintéticos nuevos. Cubren capacidad anidada, tres dimensiones de sobreasignación,
hojas ocupadas, rutas/encarnaciones obsoletas, ciclo/segunda raíz, hasta128 pools,
overflow/CAS/fallo precommit y membresía con contexto conservado. El fallo de
lanzamiento es dato sintético explícito; no se ejecuta ningún programa o PID.
**PASS16 pruebas Rust distintas,12 nuevas**, Clippy estricto, rustfmt y check
del binario TUI. Las4 regresiones afectan controles de colas y la política
acotada reutilizada; no se vuelve a desarrollar o calificar todo el decoder.
Se corrigieron2 advertencias Clippy de condicionales redundantes y se verificó
otra vez el código final. Logs previos conservados, sin inflar el conteo.

Queda **funcional bajo fixture** la gestión del árbol, sus reglas y el circuito
de asociación al scheduler. Caps y membresías siguen siendo configuración/
asociaciones lógicas respecto del kernel. Pendientes: fuente autoritativa de
capacidad, provisión y lifecycle/autoridad autenticados, persistencia del store,
admisión/launch/reap integrados y pertenencia/efectos físicos reales con manejo
de errores parciales. No se declara pool físico operativo o aceptación instalada.

Sin `/sys`/`/proc`, cgroups/controladores, procesos/señales, servicios/instalación,
F09/cinco archivos/equivalentes o Db2/403. D1 cerrado, SLS/TIMI excluidos;
Code for IBM i/TN5250 futuros. Sólo Cloud, reservas preservadas, sin Andrex,
Space, merge, tags, Actions o cambios de acceso/seguridad.
