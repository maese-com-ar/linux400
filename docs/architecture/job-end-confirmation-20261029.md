# Confirmación ENDJOB sobre estado observado actual — 29/10/2026

## Problema y comportamiento

El contrato de consola [D05](D05-durable-scheduler.md) ya exige revalidar el
trabajo capturado antes de controlarlo. Opción4 pide ENDJOB(*CNTRLD); F10 pide
ENDJOB(*IMMED). Ambas rutas ya conservaban identidad y número durable, y la
confirmación refrescaba la consulta. F11 sólo muestra detalle.

Faltaba repetir la comprobación `JobInfo::can_end()` después del refresh.
Un job elegible al abrir la confirmación podía pasar a Starting, Ending o un
estado terminal mientras el diálogo estaba abierto. La consola reconocía la
misma identidad, enviaba ENDJOB de todos modos y podía continuar con controles
de filas posteriores de la tanda.

La confirmación ahora consume la acción pendiente, comprueba el mismo `can_end`
ya utilizado al abrirla y, si el estado actualizado no lo admite, muestra ese
estado y cancela las opciones restantes sin enviar controles. No agrega estados,
comandos o permisos. Los cambios de estado todavía elegibles se aceptan: el
control usa el número durable, no el PID nuevo, y se envía una sola vez.
El acuse no se interpreta como salida del proceso; la vista mantiene el estado
de la consulta posterior. La validación/autoridad final del runtime permanece.

## TDD y regresiones

El fixture de protocolo ahora puede registrar todas las solicitudes hasta que
la pantalla cierre su conexión. Conserva límites de tiempo y16 solicitudes;
no pierde un control inesperado simplemente porque agotó un vector de respuestas.
Los helpers anteriores reutilizan la misma preparación de socket sin cambiar su
contrato de respuestas finitas.

Tres tests nuevos verifican:

- Identidad cambiada entre diálogo y Enter: sólo las dos consultas y cero
  ENDJOB, tanto con opción4 como con F10.
- Siete estados no elegibles y dos modos de finalización: cero controles; la
  tanda posterior se cancela. Los14 subcasos pertenecen a un test, no se suman.
- Transición legítima Queued→RunningHeld: consulta antes y después, un único
  ENDJOB JOB(77), opción correcta y PID1234 nunca usado como identificador.

Antes del cambio de producción, la regresión de estado falló y capturó ENDJOB
seguido de HLDJOB para la siguiente fila. Los otros cuatro tests del filtro
pasaban. Después, los cinco focalizados pasaron y la suite TUI completa pasó
**354 tests**, sin ignorados ni fallos. Formato y Clippy estricto TUI PASS.
[Recibo](../plan/job-end-confirmation-evidence-20261029.json).

Se conserva un primer intento del harness con expectativas de teclas incorrectas:
trataba F10 como controlado y F11 como finalización. Se corrigió y volvió a ejecutar
la fase roja sobre producción intacta antes del arreglo. Esos fallos del harness
no se atribuyen al producto ni se suman como bugs corregidos.

Son pruebas de la pantalla y protocolo reales con respuestas/job IDs sintéticos
y sockets Unix privados, UID1000 y escalación temporal ya autorizada. No se
controlaron procesos o jobs reales, ni Scheduler/Worker, recuperación/F09 u Oracle.
No cambia el dominio de estados del backend ni se declara aceptación instalada
de ENDJOB o cierre del plan completo.
