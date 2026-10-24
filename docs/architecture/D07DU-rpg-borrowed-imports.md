# D07DU — productores RPG con imports y contexto prestado

24/10/2026. R08/R09/F07, continuación de [D07DT](D07DT-borrowed-producer-imports.md).
Bloque de lenguaje RPG-FREE1: emisión de procedimientos nativos que consumen otros
servicios propios mediante el perfil `borrowed-imports-v1`. No es ABI de IBM/ILE,
un loader binario ni integración instalada.

## Productor, consumidor y asociación

`service_producer::BorrowedProgram` es un parser explícito para fuente libre con
DCL-PR y procedimientos DCL-PROC/DCL-PI. `rpg-rust --borrowed-service RUN,OBSERVE`
emite un módulo Rust para compilar/enlazar con esta misma versión de frontend y
host. Sus cuerpos ejecutan control nativo, sin interpretar AST. La fuente debe
carecer de cuerpo principal, SQL y DCL-F. Rechaza exports ausentes, duplicados o
externos, más de32 exports/imports y ciclos entre procedimientos locales,
incluso no alcanzables. El grafo de servicios conserva el rechazo de ciclos de
D07DT. Los perfiles anteriores y sus módulos reproducibles siguen vigentes.

El módulo implementa `BorrowedService`: construcción de globals privados,
firmas completas de exports/imports e `invoke_shared`. Cada llamada recibe un
`BorrowedContext` mutable prestado, que combina presupuesto y dispatcher; no crea
ControlBudget por servicio. No conserva el contexto, un Owner ni un global/TLS de
proceso. `Globals` es estado explícito de la instancia E2, no memoria compartida
entre jobs.

`binder::rpg::borrowed::registry` asocia módulos propios ya enlazados con un
descriptor2 y perfil1. Antes de construir estado verifica orden, nombres, modos,
tipos, retorno y contexto de toda la tabla. El alias local de DCL-PR puede
corresponder a otro nombre de export fijado explícitamente; nunca se descubre por
búsqueda. El perfil conserva LIB/nombre, OBJID, digest y Export completo de cada
dependencia. La receta incluye las firmas nativas (también CONST frente a VALUE)
y el payload revisado de fuente/módulo. Cambiar la receta cambia el artefacto.
Los hashes fijan integridad, no acreditan procedencia o permiso para ejecutar
bytes arbitrarios. El host registra sólo módulos propios revisados.

Los parámetros VALUE/CONST son snapshots de entrada; referencias RPG son
CopyInOut independiente, sin punteros vivos al caller. CopyOut sin entrada y
representaciones no soportadas se rechazan. Antes de modificar variables se
valida la transferencia completa y se preparan todas las conversiones. Retornos
y copias CHAR/PACKED/IND/INT16 reutilizan el contrato existente; no convierten
decimal a coma flotante. Un error posterior conserva efectos nativos previos,
pero no publica respuesta parcial al root.

## Presupuesto y A3/E2

El mismo Budget del grafo carga llamadas de servicio, pasos de sentencias,
expresiones de llamada y bucles. La profundidad1..8 ahora cuenta conjuntamente
nodos del grafo y frames locales/externos RPG. Cada entrada puede devolver sólo
sus propios frames; underflow o frames sin cerrar marcan rechazo permanente de
esa invocación. No hay reset/refund de trabajo entre importaciones, ramas o
procedimientos. Las llamadas locales no consumen el contador de *servicios*,
pero sí pasos y profundidad. El límite es cooperativo, no CPU ni aislamiento de
código arbitrario. Factories conservan el contrato previo fuera del invoke.

El adaptador entrega cada import al grafo existente: validación de pins y
permisos en entrada/aceptación, exclusión del estado y residencia privada por
job/versión. Revocar bloquea llamadas/salidas posteriores, sin interrumpir código
nativo ni revertir efectos previos. Cierre/reclaim se mantienen explícitos.
No hay credenciales nuevas, autoridad heredada del productor ni política AUTL.

## Ejecución reproducible y límites

Fixtures privados compilan realmente dos módulos RPG propios. La raíz llama dos
veces a POST de una misma hoja, consulta COUNTER y mantiene su propio contador.
Se verifican sumas exactas superiores a2^53, CHAR/INT16/IND y CONST, locales frescos,
residencia compartida de la hoja, separación de jobs y cierre. Los casos de
presupuesto parcial muestran efectos previos retenidos y buffer externo intacto;
profundidad5 rechaza la llamada a Fresh y6 permite el flujo completo. Errores
nativos, capacidad, firmas/pins incompatibles y revocación/reemplazo son rechazos
observables. No son resultados de dispatcher simulados.

La regresión del emisor conserva literalmente datos de usuario como
`'NativeService'`: la selección de perfil se hace durante emisión, nunca por
reemplazos sobre el módulo completo. Se conserva reproducción fallida y corregida.
PASS60 pruebas únicas (8 nuevas/52 regresiones),1 generador de headers ignorado;
Clippy estricto core/frontend, formato y check TUI. Resultados y comandos exactos
en el recibo D07DU; las regresiones del perfil RPG
anterior también comprueban que sus módulos generados no cambiaron.

**Código pendiente:** adaptadores/emisión C y COBOL para este perfil, conexión con
empaquetado/comandos/configuración instalados y sus consumidores. El nuevo
adaptador sólo borra tipos de módulos propios estáticamente enlazados; no adopta
imágenes de loaders C/COBOL anteriores ni provee ABI binaria entre lenguajes.
SQL/DDS dentro de estos productores requieren contrato explícito posterior.

**No ejecutado:** Session/Worker/CALL instalado, registro17/sidecars instalados,
F09 y sus cinco archivos, pools físicos, motor Db2, ISO/full/ARM64/musl/reinicio.
AUTL/retención/cuotas de recibos sin cambios. SLS/TIMI/LIC excluidos; Code for IBM i
y TN5250 permanecen futuros diferidos. Sin instalación, acceso o configuración del
host.
