# Linux/400 0.2.0 RC18 · Jornadas de aceptación

QA coordina dos jornadas en `full` y las repite en `degraded`. Usá una
sola planilla para los 32 recorridos. Esta guía prepara la evaluación N07.
La aceptación requiere la calificación técnica G11 y el acta de los usuarios.

## Antes de empezar

1. Abrí `jornada.html` generado en la [revisión del candidato](README.md#procedimiento-de-verificación-técnica).
   Compará el commit y las huellas SHA-256 de ambas ISO con el inventario
   verificado. Si cambia un medio, archivá la planilla y generá otra.

   | Identidad | Valor de RC18 |
   | --- | --- |
   | Commit | `0be8d35fa85ec0d3b7a2bfa0f52511b8db216c21` |
   | full | `c550c11199ebabbd8d64d9af4c7a2710c0d0b8c75d8d891b8a15214330b9c989` |
   | degraded | `144333de249dd6cfd3b20dddcc65f3851028cc4b889072f1229012415d4f2b51` |

2. Reservá un laboratorio aislado con terminales 80×24 y 132×27, dos
   sesiones simultáneas, datos descartables, respaldo verificado y un
   segundo destino vacío. Ensayá las pérdidas y cortes sólo en réplicas.
3. Asigná al menos tres participantes distintos por perfil. Usá códigos
   como `P001` y verificá experiencia en AS/400 o IBM i e independencia
   del desarrollo de los recorridos. Registrá ambas declaraciones y los
   roles antes de asignar tareas. El mismo equipo puede cubrir los dos perfiles.

## Dos jornadas por perfil

Seguí las [consignas de cada recorrido](README.md#jornada-a01a11-y-cinco-incidentes)
en la planilla. Confirmá el perfil efectivo en el menú. Asigná un responsable
por fila, incluso si participan varias personas.

| Rol de la planilla | Jornada 1 · Operación normal | Jornada 2 · Incidentes |
| --- | --- | --- |
| `operacion` | A01, A05, A07, A09, A11 | A05-bloqueo, A09-perdida |
| `seguridad` | A02, A08, A10 | A08-denegacion, A10-corte |
| `programacion` | A03, A04, A06 | A06-error |

- **Jornada 1.** Empezá con la instalación en blanco. Completá A01 a A11
  en orden. Conservá el respaldo de A09 y registrá el último cambio confirmado
  antes de apagar.
- **Jornada 2.** Partí de un estado conocido para cada incidente. Registrá
  el diagnóstico y comprobá el resultado de la recuperación, los permisos
  y la ausencia de cambios parciales o duplicados donde corresponda.

Por recorrido anotá pasos, segundos, consultas de ayuda, pasos inesperados
y errores. Respondé si terminó, recibió ayuda del desarrollador, usó shell
y reconoció conceptos y teclas. Registrá también los fallos. Al finalizar
cada jornada elegí **Guardar borrador** y verificá la descarga. Para continuar
usá **Abrir borrador** con la última copia. La página no guarda los cambios.

## Evidencias y cierre

1. Preservá los originales en privado. En un directorio aparte prepará
   un archivo depurado por recorrido, sin extensión, con nombre
   `<perfil>-<caso>`, por ejemplo `degraded-A08-denegacion`. Incluí código
   del participante, geometría, teclas, resultado observable y diferencias.
   Retirá datos personales, contraseñas y claves.
2. Con 32 filas completas, elegí **Exportar registro**. En la
   [verificación técnica](README.md#procedimiento-de-verificación-técnica)
   usá la descarga `jornada-0be8d35fa85e.json` en `--form` y el directorio de
   los 32 archivos en `--files`. Entregá la copia con huellas a
   `candidate_review.py` mediante `--workday` y el mismo directorio mediante
   `--workday-files`.
3. Revisá cada perfil por separado. Deben completarse los 16 recorridos
   sin shell y con reconocimiento de conceptos y teclas. Al menos 15 de 16
   deben completarse sin asistencia del desarrollador. Se admite la ayuda
   integrada. Conservá los fallos y documentá las repeticiones por separado.
4. QA coteja las 32 evidencias con los participantes. Producto y usuarios
   registran la decisión por rol y las brechas pendientes. El informe
   automático comprueba coherencia. La autorización de publicación es independiente.
