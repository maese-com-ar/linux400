# D05CS — cambiar prioridad de despacho pendiente (24/10/2026)

## Requisito y cierre de desarrollo

R05/F05 ya implementa envío batch, colas/subsistemas, clases, JOBPTY, RUNPTY,
aging y recurrencias. Faltaba cambiar JOBPTY después del envío. Este incremento
cierra ese cambio para un job batch ordinario todavía pendiente, con API del
scheduler, comando autenticado, metadata/help, CLI y transporte CL. No agrega
pools físicos ni modifica el contrato de ejecución de procesos.

```cl
CHGJOB JOB(123) JOBPTY(10)
```

`JOB` es el número durable, nunca un PID. Ambos parámetros son obligatorios;
JOBPTY acepta dígitos decimales 1..99 según el contrato existente Linux/400.
Menor número significa mayor prioridad. No es una implementación completa del
CHGJOB de IBM i ni adopta su rango de prioridades u orden de reencolado.

## Contrato implementado

- Sólo `Queued` o `Held`, sin resultado/proceso y sin membresía de serie/cursor.
  Los miembros conservan el contrato de prioridad de sus plantillas; todos los
  estados activos, finales e interrumpidos se rechazan antes de control de procesos.
- Cambian únicamente JOBPTY y, si hay aging, el crédito que exceda el máximo de
  la nueva prioridad. Crédito nuevo = mínimo(crédito ganado, límite nuevo).
  No se otorga crédito ni se reinicia el contador. RUNPTY, CLASS/JOBD capturados,
  ruta, identidad, comando, límites, horario AT, bindings, número y holds se conservan.
- Empates siguen FIFO por número de envío original. Cambiar prioridad no libera
  holds, no habilita SBS/colas ni salta horario/cupos/presupuestos existentes.
- La API usa la mutación validada y escritura existente del scheduler. No agrega
  campos, esquema, formato persistente, protocolo de recuperación o replay.
  Un rechazo no escribe ni cambia el snapshot.
- Servicio: misma autenticación vigente, definición QSYS/*CMD y *USE, y control
  propio o *ALL de JOBQ actual que HLDJOB/RLSJOB. Verifica binding antes del cambio,
  mantiene el lock durante éste y retorna sin entrar al ejecutor activo.
- CLI requiere runtime configurado; no ofrece fallback local. CL usa el transporte
  de keywords existente y propaga CPF, incluido MONMSG; sin runtime falla CPF9898.

## Metadata y distribución

La nueva definición es aditiva; esquema de metadata 88 sin cambios en las
entradas anteriores. El chequeo existente exige la definición exacta para cada
comando: faltar QSYS/CHGJOB no habilita bypass ni bootstrap automático. Las listas
de aliases de userspace/rootfs incluyen CHGJOB. No se ejecutó instalación,
bootstrap, activación de catálogo, worker o servicio en este incremento.

## Evidencia y límites

PASS: 22 pruebas Rust distintas (14 nuevas): 8 scheduler, 5 metadata, 1 contrato
de despacho, 3 CL nativo/transporte sintético, 1 rechazo CLI y 4 regresiones aging.
Clippy estricto de core/CLI/CL, formato de 9 archivos Rust y sintaxis de ambos
scripts de build PASS. El lanzador genérico de Clippy falló al intentar preparar
Rustup de sólo lectura; no se reintentó esa preparación. El Clippy existente
invocado directamente pasó, sin modificar el host. Logs fallidos conservados.

Prueba inicial: falta de CHGJOB reproducida antes de implementar. Las pruebas
nuevas usan el scheduler real en directorios sintéticos nuevos, verifican snapshot
completo y JSON guardado, orden, aging, holds, fecha/cupo y rechazo sin escrituras.
No reabren estado, recuperan fallos, lanzan jobs ni observan/señalizan procesos.
CL se compila realmente con el C existente y ejecuta un transporte de keywords
sintético en proceso; no es aceptación del servicio autenticado instalado.
La prueba CLI llama sólo el rechazo sin runtime. Regresiones de aging seleccionadas
no ejecutan los ensayos históricos de recuperación ni procesos.

Pendiente de aceptación: QSYS/CHGJOB instalado, sesión autenticada multiusuario,
comando desde terminal/CL contra el runtime y efecto en despacho de jobs reales.
Pendiente de desarrollo general: contabilidad/enforcement físico CPU/RSS,
pools de memoria, contratos/lifecycle de datos completos, integración Db2,
ABI/ILE/SQL/I/O instalado, journaling/recuperación integral y PTF aplicar/revertir.
No se atribuyen todos esos faltantes al ensayo F09 excluido.

F09 y sus cinco archivos permanecen intactos; no se ejecutan sus ensayos ni rutas
equivalentes. SLS/TIMI excluidos, Code for IBM i y TN5250 futuros diferidos.
ISO/ARM64/full no calificados. Sólo toolchain GNU previa, offline/un trabajo;
la calificación musl D07CQ sigue cerrada y no se amplía.

Referencia conceptual oficial indexada: [IBM Change job priority](https://www.ibm.com/docs/en/i/7.5.0?topic=tasks-moving-job-up-in-priority).
La lectura completa devolvió HTTP403: no reintentada ni sustituida por otra ruta.
El snippet sólo respalda CHGJOB/JOBPTY; el contrato acotado se fundamenta en el
scheduler/aging Linux/400 existente, sin inferir semántica IBM no leída.
