# D05CT — operación de despacho de JOBQ desde la consola (24/10/2026)

## Brecha original y criterio de cierre

R05/F05 exige operar job queues y sus límites; R12/F08 exige hacerlo desde el
ambiente. El backend ya implementaba HLDJOBQ/RLSJOBQ/CHGJOBQ, pero WRKJOBQ sólo
retornaba texto, no tenía ruta/pantalla propia y no transportaba una identidad
revisada para controlar una cola mostrada anteriormente.

Este incremento cierra consulta de configuración → revisión/confirmación →
hold/release/cambio de máximo → consulta posterior, por la misma ruta autenticada.
Es operación de despacho de una cola registrada, no un nuevo sistema de auditoría
ni un WRKJOBQ IBM completo. No incluye lista general de todas las colas/jobs,
contabilidad CPU/RSS, pools físicos ni administración de cgroups.

## Desarrollo implementado

- `JobQueueView` proyecta nombre/ID de JOBQ y SBS, holds, estado del SBS y ambos
  cupos desde el mismo snapshot. El servicio ejecuta antes las comprobaciones
  actuales de autoridad y binding. No se proyectan jobs ajenos, usuarios, PID,
  métricas del host, histories ni logs. El decoder exige una tabla/fila exacta,
  identidad esperada, flags, IDs y límites canónicos completos; no parsea texto
  ni acepta una respuesta parcial o de otra cola.
- La API `Scheduler::change_reviewed_queue` comprueba el ID dentro de la mutación
  existente, cambia sólo hold o máximo y conserva todos los jobs, números,
  políticas, bindings, presupuestos y asociaciones. Snapshot/escritura existentes,
  sin campos/esquema nuevos de scheduler ni recuperación/replay.
- HLDJOBQ/RLSJOBQ/CHGJOBQ admiten `OBJID` opcional. Un ID presente vacío o distinto
  se rechaza antes del efecto. Sin ese parámetro se conserva el camino previo.
  Autoridades actuales intactas: *USE para consultar JOBQ, *ALL para cambiar,
  catálogo y binding actuales. No se agregan permisos, grants o cuentas.
- WRKJOBQ conserva su mensaje de texto y agrega la tabla tipada. Los clientes
  anteriores siguen recibiendo el texto; la pantalla nueva rechaza un runtime
  anterior sin tabla. Protocolo wire, scheduler16 y ABI C sin cambios.
- La metadata pasa de88 a89 por el nuevo parámetro de tres comandos existentes.
  Las operaciones existentes que verifican definiciones QSYS/*CMD requerirán
  bootstrap89 explícito; la autorización *CMD no es global y este incremento
  no agrega ni simula ese gate para controles previos. No se ejecuta bootstrap
  ni se introduce actualización/adopción automática. No se califica instalación.

```cl
WRKJOBQ JOBQ(QBATCH)
HLDJOBQ JOBQ(QBATCH) OBJID('id-exacto-capturado')
CHGJOBQ JOBQ(QBATCH) MAXACT(2) OBJID('id-exacto-capturado')
RLSJOBQ JOBQ(QBATCH) OBJID('id-exacto-capturado')
```

El ID opaco se cita para conservar mayúsculas/minúsculas; no se infiere de un
nombre. CL sin comillas normaliza símbolos según su contrato previo. La pantalla
serializa el valor con el codec CL compartido. MAXACT conserva el contrato positivo
u32 existente (1..4294967295), no un rango IBM inventado. El SBS también limita el
nuevo despacho; retener/cambiar cupo no suspende o termina jobs ya activos.

## Flujo de usuario

Desde la TUI, `WRKJOBQ` o la opción7 de GO CMDSYS/GENERAL abre QBATCH por defecto. JOBQ acepta
un nombre plano registrado; se rechazan *ALL, nombres calificados, posicionales,
parámetros desconocidos/duplicados y comando vacío sin consultar.

2 edita máximo, 3 revisa hold, 6 revisa release. Enter valida/revisa y luego
confirma; F12 cancela/vuelve, F5 descarta una revisión y consulta, F1 muestra ayuda.
La pantalla no usa el listado local como fallback. El ID capturado acompaña cada
control y no se adopta una cola reemplazada al refrescar: requiere cerrar/reabrir.

La revisión se consume antes de enviar una acción. Respuesta de error, versión
incompatible o fallo de transporte limpia la vista/acción; no hay reenvío
automático. Una desconexión informa resultado incierto y exige F5 para consultar.
Si se confirmó el comando pero falló su consulta posterior, se muestran ambos
resultados; no se interpreta el fallo de lectura como permiso de repetir el cambio.
Campos numéricos fuera de rango o demasiado largos no se confirman truncados.
Revisión y confirmación requieren pulsaciones distintas: Enter repetido/liberado
no confirma un cambio. Fallo reproducido antes de corregir el manejo del evento.

## Calificación y límites

PASS:35 pruebas Rust distintas,25 nuevas:2 scheduler,3 DTO,6 metadata,14 modelo/
paneles,1 ruta,1 menú,1 contrato de keywords,2 CL/C y5 regresiones de navegación.
Clippy estricto core/TUI/CL y formato de16 archivos Rust. Falta de ruta reproducida antes del cambio y panic de entrada vacía corregido;
logs intermedios conservados. El transporte nativo verifica el ID citado sin
cambiar la normalización previa de símbolos CL.

Prueba inicial: la ruta interactiva WRKJOBQ estaba ausente, reproducida antes del
cambio. Tests posteriores usan el modelo/pantalla reales, codec y scheduler real
en directorios sintéticos nuevos; el adaptador del test está en proceso, sin NSS,
autenticación, sockets, servicios, workers ni procesos del producto. Los controles
modifican el estado real de ese scheduler y su JSON; no se simulan sus resultados.
También se verifica el rechazo por ID viejo sin escrituras parciales.

Paneles renderizados con TestBackend a80x24,132x27 y40x12; no terminal real ni
App::run. CL se compila/ejecuta con el C existente y un transporte de keywords
sintético; prueba ID citado, máximo u32 y compatibilidad sin OBJID. No es prueba
contra un servicio autenticado instalado ni de recursos físicos.

Aceptación pendiente: bootstrap de CMD89 por procedimiento autorizado, sign-on,
GO CMDSYS7/WRKJOBQ, roles con *USE/*ALL, cola retenida con jobs reales, cupos entre
JOBQ/SBS y cambio desde otra sesión; terminal y persistencia/ISO/ARM64/full.
Hay código para ese flujo y para instalación/runtime, pero no aceptación instalada.

Desarrollo general aún incompleto: registry/sesiones y políticas integrales,
contabilidad/enforcement físico CPU/RSS/pools, datos/ABI multilenguaje/Db2,
JRN/JRNRCV operacional y recovery global, mantenimiento firmado aplicar/revertir.
No se atribuyen esos faltantes a una única prueba bloqueada.

F09 y sus cinco archivos/ensayos/equivalentes siguen excluidos. No instalación,
activación, servicios, nuevos accesos/credenciales, bibliotecas del host, señales
ni lecturas denegadas. Musl D07CQ cerrado, GNU previo/offline/un trabajo; SLS/TIMI
excluidos y Code for IBM i/TN5250 futuros diferidos. Sin PR edits/merge/tags/Actions.
