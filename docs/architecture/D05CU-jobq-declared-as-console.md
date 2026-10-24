# D05CU — presupuesto declarado de AS desde WRKJOBQ

## Brecha original cerrada en desarrollo

R05/F05 y R12/F08 requieren operar recursos desde la consola. Los límites lógicos
de [D05BV](D05BV-profile-resource-budget.md) ya existían en scheduler/CLI, pero
[WRKJOBQ D05CT](D05CT-job-queue-dispatch-console.md) sólo permitía cupos y hold/release.
La opción4 conecta consulta/edición del presupuesto declarado de AS de JOBQ al
mismo flujo. No introduce un pool físico, otra política o cambios de permisos.

Desde WRKJOBQ,4 abre el presupuesto de la cola revisada. Muestra límite MiB o
*NONE, suma de caps de clase reservados y número de intentos sin clasificar.
2 edita64..1048576MiB o *NONE; Enter revisa y otro Enter distinto confirma.
F12 cancela/vuelve; F5 descarta la revisión y consulta; F3 sale de WRKJOBQ.
La ayuda explica que no es RSS, CPU quota ni memoria física y que no detiene jobs.

## Integración implementada

* JobQueueBudgetView conserva exactamente la tabla existente de7 columnas,
  NULL para límite ausente, contadores u64 y KIND=DECLARED_CLASS_AS_ONLY.
  La proyección no autoriza: el servicio mantiene antes sus controles actuales
  de NSS, *ALL, catálogo y binding. No cambia schema91, wire1 o scheduler16.
* El decoder exige una tabla/fila completa, versión/CPF correctos, scope JOBQ,
  objeto QSYS/cola e ID esperado, cantidades canónicas y el significado declarado.
  No transforma una respuesta faltante, perfil/SBS, otro ID o RSS en presupuesto.
* El panel toma el ID ya revisado por WRKJOBQ y usa L400DSPBUD/L400CHGBUD existentes.
  El ID se cita con el codec CL compartido. Consulta y cambio de presupuesto
  siguen requiriendo la autoridad *ALL anterior; WRKJOBQ básico sólo necesita USE.
* La confirmación envía ASMB y CONFIRM(*YES), consumiendo antes la vista revisada.
  Enter repetido/liberado no confirma y una entrada inválida/excesiva no se acepta
  como su prefijo truncado. No hay fallback local ni reenvío de cambios.
* Un resultado incierto, CPF fallido o respuesta incompatible limpia la vista.
  F5 sólo consulta. Un cambio confirmado seguido de error de consulta conserva
  ambos resultados. Una cola reemplazada no se adopta al refrescar: cerrar/reabrir.
* El servicio sigue usando las mismas mutaciones de presupuesto. Jobs, números,
  holds, cupos y reservas no se eliminan al cambiar/quitar el límite. SBS/perfil
  y sus límites aún pueden impedir el despacho. La política física no cambia.

Ejemplo de contrato enviado por el panel, **sin aceptación instalada**:

```
L400DSPBUD SCOPE(*JOBQ) OBJ('QSYS/QBATCH') OBJID('id-revisado')
L400CHGBUD SCOPE(*JOBQ) OBJ('QSYS/QBATCH') OBJID('id-revisado')
           ASMB(128) CONFIRM(*YES)
```

El backend sigue siendo autoritativo si otro operador cambia el presupuesto;
la API existente no aporta comparación de versión del valor ASMB. El panel no
inventa atomicidad optimista ni nuevas facultades de administración.

## Evidencia y límites

PASS32 pruebas Rust distintas,13 nuevas:4 DTO y9 de panel/circuito; regresiones de
WRKJOBQ, selectores y controles del scheduler. Clippy estricto de core/TUI,
formato y check del binario TUI PASS. Se corrigieron fixtures que asumían Clone
y un constructor público de Response; no se amplió la API para acomodarlas.

La prueba de integración usa scheduler real en directorios sintéticos nuevos,
con transporte de comandos en proceso: reserva64MiB, mantiene un segundo job
pendiente y, tras confirmar128 desde el panel, permite su admisión. Verifica jobs
previos y JSON guardado, sin reabrir estado. No lanza ejecutores o procesos.
También verifica rechazo del límite inferior a las reservas sin cambiar snapshot,
quitar presupuesto conservando las reservas, cancelación, entrada excesiva,
respuestas inciertas y fallo de lectura después del acuse de cambio.
Paneles reales TestBackend a80x24,132x27 y40x12, sin terminal/App::run.

No se certifica autenticación real/*ALL, CMD instalado, sesiones, terminal,
workers, procesos/cgroups/CPU/RSS, pools físicos, ISO/ARM64/full o reinicio.
La modificación de presupuesto ya está desarrollada en este circuito; lo anterior
requiere aceptación, y recursos físicos/pools siguen necesitando desarrollo.
No se ejecutan F09/cinco archivos/equivalentes, servicios o instalación.

D1 permanece cerrado; [Db2](../plan/db2-driver-prerequisites-20261024.md) tiene
insumos/API pendientes, sin driver real añadido ni soporte simulado. SLS/TIMI
excluidos y Code for IBM i/TN5250 futuros diferidos. Sólo Cloud/GNU previo,
pruebas offline/un trabajo; sin Andrex, Space, merge, tags o CI nuevo.
