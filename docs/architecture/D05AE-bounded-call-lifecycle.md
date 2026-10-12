# D05AE — causas de interrupción y ciclo de vida batch acotado

> Actualización D05AF: presupuesto finito optativo del host resuelve el recorrido
> batch >30s sin cambiar defaults; las limitaciones históricas siguientes describen
> este checkpoint. Ver [contrato vigente](D05AF-finite-batch-host-budget.md).

Iniciado2026-10-11, validación y cierre2026-10-12 UTC. Continúa D05AD; no habilita ejecución prolongada todavía.

## Contrato comprobado

CALL tiene deadline de ejecución de30s o el TIMEOUT1..30 de la *CLS capturada.
El deadline incluye llamadas anidadas y retención; el padre nunca se amplía.
RLIMIT_CPU1..20 segundos y RLIMIT_AS64..2048MiB se mantienen por proceso, junto a
límites de salida/descriptores, imagen sellada, canal privado y limpieza del grupo.
El cliente usa timeout de lectura40s, escritura5s; servidor lectura/inactividad300s.
Son límites distintos. Cerrar la conexión de SBMJOB no detiene el worker durable:
una nueva sesión autenticada del worker opera independientemente del peer remitente.
CALL interactivo sí cancela ante desconexión completa del llamador; half-close de
escritura permite la respuesta final. Parada del runtime cancela workers y conserva
la clasificación de interrupción para reconciliar, no reejecutar automáticamente.

`cancellation::reason` distingue cancelación explícita, deadline elapsed y pérdida
de peer, en ese orden cuando coinciden. Es observación actual, no causa exclusiva
ni evento persistente separado. `requested` conserva exactamente el predicado.
CALL informa esa causa en su error/log con advertencia sobre efectos confirmados.
No se cambia CPF, esquema del scheduler, estados ni resultado nativo: vencimiento
que mata un proceso registra Failed/Signal; ENDJOB con intención durable registra
Ended después de reaping; caída/parada incierta conserva Interrupted. No se afirma
rollback de efectos ya confirmados ni cierre transaccional completo de un job.

## Pruebas concretas

Tests unitarios distinguen las tres causas simultáneas y restauración thread-local
tras unwinding. Procesos reales sleep prueban deadline de *CLS1s, vencimiento estando
RunningHeld, ENDJOB *IMMED de worker retenido, reaping/identidad no vigente, historia
terminal conservada al reabrir y tick sin reejecución. La prueba de remitente cierra
peer y destruye su Session antes de dispatch; el worker termina Exit0.

La sonda PostgreSQL reutiliza el programa nativo de D05AD: confirma41, espera5s y
confirma42. Tres nuevas ejecuciones cierran el remitente después de SBMJOB: clase1s
termina Failed con41 visible, job independiente termina Completed con42, ENDJOB de
worker retenido termina Ended con41. WRKACTJOB excluye terminales y no publica
métricas actuales. Reinicio real del runtime conserva filas y logs, sin replay.
Fixture sintética aislada, imagen PG cacheada fijada, red desactivada; no Oracle.
Resultados medidos y límites de aceptación en resume y evidencia del bloque.
La primera corrida falló por CURLIB ausente en dos fixtures nuevas y por contención
flock de una prueba existente al coincidir con fork/exec de otra fixture. Se conserva
el log fallido; JOBD ahora incluye CURLIB/INLLIBL y la prueba de recuperación corre
completa en subprocess aislado con el helper existente, conservando todas las
fronteras y aserciones. No se deshabilitan pruebas ni se reintenta el lock del producto.
La primera sonda PG alcanzó correctamente el límite de historial de su observador
por polling25ms. Se conserva fallo y se usa observador independiente por caso,
polling200ms, mismo número de aserciones y límite del producto intacto. No se
convierte rechazo de capacidad en éxito ni se elimina historia para continuar.

## Hueco exacto para jobs largos

El contrato actual de scheduler, *CLS, routing y revisiones valida TIMEOUT1..30 y
captura esos límites antes de ejecutar. No hay definición autorizada de presupuesto
wall-clock prolongado: máximo/default por job, si hold consume presupuesto, deadline
persistente frente a reinicio, asociación entre llamadas/steps, o presupuesto CPU y
memoria agregado de descendientes/DB. Simplemente elevar un número o ignorar deadline
permitiría ejecutar bajo un contrato no definido; eliminarlo habilitaría duración
sin límite elapsed. CPU por proceso no sustituye ese presupuesto para jobs bloqueados.

Referencia IBM primaria indexada: [CRTCLS OS/400](https://public.dhe.ibm.com/systems/power/docs/systemi/v5r3/en_US/SS1-2.pdf)
describe atributos de proceso y límites de CPU/storage; [ADDJOBJS](https://www.ibm.com/docs/en/i/7.5?topic=ssw_ibm_i_75%2Fcl%2Faddjobjs.html)
identifica MAXRUN en minutos para el scheduler de ese comando. Son conceptos
separados; estos extractos no establecen equivalencia con TIMEOUT de Linux/400.
No se elude403 ni se atribuye al CALL de IBM un máximo30s por inferencia.

Ejecución prolongada, jobs interactivos completos, ISO y full/G05 siguen pendientes.
Este bloque agrega diagnóstico y evidencia del límite vigente, no acepta esos gates.
