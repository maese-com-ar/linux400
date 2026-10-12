# D05K — Confirmar recibido conserva historial

Criterio aprobado por Andrés2026-10-10T15:14:16.343068+00:00, «Ok» a confirmar
como atendido sin borrar historial y eliminar mediante acción administrativa
separada. No autoriza purgar datos reales, push, Actions ni cambios de permisos.
Implementa primera etapa de D05J y mantiene alcance maestro F05/gates abiertos.

```text
L400ACKMSG MSGQ(QSYS/QSYSOPR) MSGKEY(42) KEY(confirmacion-42)
```

INFO/DIAG admiten confirmación; inquiry sólo después de respuesta durable.
Pendiente no se cierra ni se simula ANSWERED. ACK mantiene texto, source MSGF/
variables, sender, respuesta y claves existentes. Lectura/wait no confirman;
el remitente aún recibe su propia respuesta tras ACK. Confirmado continúa
contando para64/cola,4096 globales/16MiB; no evicción ni capacidad ilusoria.

La autoridad de confirmar es USE+DELETE (RemoveMessage), separada de read/send/
reply. Cada intento/retry revalida NSS, librería, objeto/queue ID, grants y
kernel guard/configuración vigentes bajo lock de catálogo. Reemplazar identidad
de cola niega una confirmación antigua. No parámetros UID/perfil/job adoptables.

Snapshot MSGQ v5 agrega acknowledgement opcional con actor autenticado completo
y clave. Ausente significa no confirmado; v1..4 válidos migran al abrir sin
inventar confirmaciones. Formatos anteriores con campo futuro incluso null
fallan; pendientes con ACK, actores/claves inválidos o campos desconocidos
fallan antes de migrar. No downgrade automático. Escrita atómicamente junto al
mensaje, la confirmación es su evidencia durable de auditoría, conservada con
actor/job originales. No log separado best-effort que pudiera perder el actor.
Fallo incierto al persistir bloquea store hasta reopen/recovery.

Misma queue ID+número+UID/perfil+clave devuelve la confirmación original,
también desde otro job/sesión autorizada; nunca adopta el job nuevo. Otro actor
o clave sobre un mensaje confirmado falla sin sobrescribir evidencia. Reintentos
de envío/reply conservan comportamiento anterior y no borran ACK.

L400ACKMSG devuelve NUMBER/STATE=ATTENDED. DSPMSG conserva STATE del tipo/reply
y añade ATTENDED=YES/NO después de columnas anteriores; el cliente estricto
requiere esta columna. Metadata comandos38. Backend CL C usa puente keyword
autenticado; LLVM rechaza explícitamente la nueva forma no soportada.

UI7 «Confirm receipt» revisa una operación distinta de6 «Reply», indica que
conserva historial y no elimina. Tras confirmar revalida fila, envía una vez y
exige acknowledgement exacto; transporte incierto no reconecta/reenvía. Refresh
revocado limpia payload/modal/acciones pendientes y no oculta error posterior
con estado de éxito. Historial confirmado permanece visible en esta etapa.

Eliminación administrativa permanece separada: necesita tombstones acotados,
referencias vivas y retry/dedup de retirada verificados según D05J antes de
liberar payload. No duración elegida, purga automática ni acción delete dentro
de ACK. Este bloque no anuncia retención operacional completada.

Continuación D05L: el reader actual migra snapshots 1..5 a 6; metadata 39.
La retirada administrativa separada conserva esta decisión de ACK y evita
reenvío/readmisión mediante huellas y auditoría acotadas. Los números 5/38 y
la retirada pendiente arriba describen el checkpoint inicial de este contrato.
No cambia el criterio de confirmación ni acepta retención operacional.
