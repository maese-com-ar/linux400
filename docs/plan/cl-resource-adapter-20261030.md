# Adaptador CL a Resource Job: fuente local y calificación pendiente — 30/10/2026

El motor CL ahora es un módulo de biblioteca normal, separado de sus módulos
de tests. Se agregó el conector al `resources::Context` productivo existente;
**la ruta autenticada CALL no lo usa y sigue rechazando PARM**. El daemon
calificado continúa en 4d2e18e. Este avance queda en checkpoint local: el
conector completo aún no fue typechecked ni ejecutado en un core nuevo.

## Integración implementada

`Context::cl_frame` obtiene la identidad opaca `resource_identity` del Job real
mediante el manager existente. Antes verifica el mismo acceso Resource usado
por SQL/display: catálogo/grafo vigente, owner y préstamo de recursos, usabilidad
de la fachada SQL y cuota compartida. Un fallo marca rechazo incluso si el
productor lo captura. Scope sigue siendo sólo un token de consistencia, no
autoridad ni una aprobación nativa.

`Context::execute_cl` toma prestados ese contexto, el frame y un Host ya
autorizado. No construye Budget, Job, driver o sesión SQL. Cada checkpoint y
frontera anterior/posterior al efecto cobra la cuota de trabajo existente y
revalida identidad. La entrada CL consume una llamada y un nivel local del
mismo presupuesto; la salida libera únicamente el nivel propio, sin devolver
trabajo ni llamadas. Se preservan los límites de profundidad/calls/reentry de
los servicios que rodean al CL. Los fallos devuelven el error original de
Resource o del Host; no repiten efectos ni revierten las escrituras ya hechas.
El rechazo compartido impide aceptar una respuesta si el productor captura
ese fallo e intenta retornar éxito.

El Budget real se extrajo a un módulo pequeño para probar su implementación
productiva con bajo consumo. Sus cuatro métodos previos new/check/work/enter
conservan los mismos tokens, aparte de visibilidad y formato; no se cambiaron
límites ni condiciones. El método nuevo enter_cl comparte sus contadores. El
presupuesto ya existente es **de la invocación Resource**, compartido por las
llamadas CL/nativas de esa invocación. No se agregó una cuota global por vida
de conexión, enforcement CPU o cgroups. La creación de presupuesto en cada
nueva invocación raíz permanece como estaba.

El Host delegado conserva la obligación de verificar objeto seleccionado,
OBJID, comando y autoridad, y usar la sesión SQL del llamador. El adaptador
no fabrica esa asociación. **Falta conectar ese Host al CALL autenticado sin
préstamos incompatibles de Session y calificar los efectos reales.** El helper
de biblioteca para productores revisados no es una ruta de selección/admisión
automática; ninguna factory/dispatcher/publicación de programa lo activa aquí.
Las fuentes IBM de [declaraciones](https://www.ibm.com/docs/it/i/7.5.0?topic=commands-declaring-variables-cl-program-procedure)
y [paso de parámetros](https://www.ibm.com/docs/en/i/7.4.0?topic=procedures-passing-parameters)
siguen siendo las del mínimo previo; no se amplió su semántica o conjunto de tipos.

## Pruebas ejecutadas y límites de evidencia

PASS **37 tests aislados: 27 anteriores del motor y 10 nuevos que usan el Budget
productivo y el puente CL**. Owner/efectos se modelan en estos diez; no son el
manager ni el Context real. Cubren cuota compartida de trabajo/calls/depth,
bucles puros, alias y efectos previos a error, identidad reemplazada, rechazo
tardío, balance de frames, argumentos inválidos y fronteras del Budget previo.

Una prueba nueva reprodujo un defecto: el puente devolvía el error de preflight
sin marcar rechazo compartido si el puerto fallaba antes de hacerlo. RED:
34 PASS y 1 FAIL. La corrección marca rechazo en todas las salidas tempranas;
GREEN 35, luego 37 con dos negativos adicionales. No se ocultaron los fallos
iniciales de ubicación de módulo o Clippy: quedaron registrados y corregidos.

Clippy estricto PASS para esos componentes con tests. Otro pase de Clippy
**sin cfg(test), como biblioteca y sólo metadata**, comprobó el motor, puente
y APIs del Budget con un consumidor de biblioteca. Esto acredita que el motor
productivo ya no depende de cfg(test); **no es un build del core completo ni
typecheck del conector privado Context**. Formato de módulos nuevos y diff-check
PASS. Rust 1.99.1, perfil privado debuginfo=0/strip=symbols/embed-bitcode=no;
no se cambiaron los flags del runtime calificado.

Se escribieron **dos tests del consumidor Context/manager real**, pendientes
de ejecución en un core nuevo. Verifican identidad/cuota/alias con transacción
exterior retenida y respuesta retenida ante error capturado o calls agotadas.
Su driver y efecto de mensajes son sintéticos; incluso al pasar no calificarán
PG, el vínculo SQL del servicio o mensajes reales. El futuro registro debe
incluir `service::activation::binder::imports::budget::tests::` (10),
`service::activation::binder::imports::resources::tests::cl_adapter::` (2) y
`compiler::cl_dynamic::` (27). Fallar ante selección cero o registro antiguo.

## Capacidad y siguiente acción

Cada pase liviano mantuvo mínimo inicial 4,5 GiB, crecimiento máximo 4 MiB,
piso final 5 GiB y plazo 30 s, con tests limitados a 10 s. Pico muestreado mayor
3.817.472 B durante RED; final GREEN 1.306.624 B en 0,470 s. Mismos slots de
ejecutable/metadata para todos los pasos; sin SDK/dependencias o bundles copiados.
Los 693 archivos protegidos y la guarda global conservaron SHA. Servicio
cl_job/call y fuentes del control cerrado permanecieron sin cambios.

Disponibilidad verificada: 5.678.059.520 B, debajo de la guarda inicial completa
de 5.905.580.032 B. **No se intentó la compilación pesada ni se cambió la guarda.**
La acción pendiente es producir un único core test bajo el perfil/guardas
vigentes y ejecutar los namespaces anteriores, luego calificar el consumidor
del servicio antes de admitir parámetros. No se publica el conector no
calificado como si hubiera pasado: el remoto permanece en fe085ae y este
conjunto queda recuperable localmente. Cargo global/RPG, G06, PG, CI y daemon
nuevo no tienen PASS en esta entrega. Sin poda, permisos, fingerprints, merge
o deploy.
