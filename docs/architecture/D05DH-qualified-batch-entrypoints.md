# D05DH — entradas de batch coherentes con el namespace

27/10/2026. R02/R05/F05, sobre `0cace65c1970ef2dba201a24d6d338964456a94d`.
Cierra los hardcodes QSYS restantes de bootstrap, lifecycle de objetos/routing,
controles de colas/subsistemas y selección de presupuestos de este recorrido.
No abre17 ni crea una entrada alternativa al scheduler.

## Conexiones reales del código

`exact_key` preserva la escritura histórica de los nombres bare en16 y el nombre
calificado completo en17. `query_key` conserva la normalización de consultas16;
`control_key` conserva el significado QSYS de controles bare y los nombres17
explícitos exactos. Se separan estas reglas para no cambiar silenciosamente el
spelling que los creadores anteriores permitían, por ejemplo `QSYS/lower`.
El selector de default JOBD usa también ese control común.

El bootstrap existente obtiene las keys de `QSYS/QBATCHSBS` y `QSYS/QBATCH` para el
formato de su snapshot, sin refrescar IDs de jobs previos. Los archivos del sistema
siguen físicamente en QSYS; una cola APPA/QBATCH no ocupa su lugar. La llamada
previa a `Scheduler::open` y su rechazo de17 se conservan.

Lifecycle usa biblioteca/objeto validados para ubicación física, autoridad actual
*USE/*CHANGE de **esa biblioteca**, revisión *ALL del objeto y pin persistente.
Sólo los nombres de bootstrap en QSYS se protegen como tales. Registro, detachment,
referencias durables y eliminación conservan sus guards existentes y usan la key
del snapshot; no hay purge, overwrite, adopción o start implícitos. El productor
routing selecciona también el subsistema con la key exacta del snapshot, antes de
sus checks existentes de SBSID, clase, secuencia y digest.

WRKJOBQ/HLDJOBQ/RLSJOBQ/CHGJOBQ y STRSBS/ENDSBS/CHGSBSD llaman el selector común,
con sus autoridades, pins y mutadores existentes. Los presupuestos de cola/SBS
usan el target calificado de17. **Los perfiles permanecen en QSYS, con key bare y
su contrato NSS/UID separado**; no se amplía ese namespace ni sus políticas.
La metadata de prompts/help permite las referencias que estas rutas validan.

## Prueba aislada y límites

[Recibo](../plan/d05dh-entrypoints-evidence-20261027.json):45 pruebas core y2 TUI
seleccionadas PASS;4 nuevas. Los preparadores reales de ubicación/autoridad/revisión
se encadenan con registro/configuración y los handlers de consulta reales sobre
catálogo propio sintético. APPA/APPB quedan independientes. La respuesta efectiva
se compara byte a byte con la entrada que consume y renderiza la consola en80/132
columnas. No socket o terminal humano. Alias, pin obsoleto, ausencia de *CHANGE,
QTEMP/selectores, scopes de perfil y límites de namespace fallan explícitamente.

La fixture sólo prepara archivos/metadata de entrada propios. Los comandos
positivos de creación/deletion/publicación por journal, cambios durables de stores,
bootstrap instalado, routing instalado y controles operativos **no se ejecutan**.
Se compilan sus llamadas reales; los ensayos usan el contrato previo a esas
mutaciones. No se construye un Manager alternativo ni se invoca Scheduler operativo.
No F09/historial/journal/recovery/señales, Worker/CALL/JobSession instalada, motor
real, Db2/SDK o controles del host. No ISO/full/ARM64/musl/XML por este cierre.

## Frontera siguiente

El recorrido de namespace del subconjunto queda conectado en código, no aceptado
como instalación17. Siguen faltando **el protocolo de provisión/selección del
cohort17 y su coordinación durable de todos los stores/sidecars**. El codec frío no
es una transacción de instalación ni una recuperación global. No alcanza con
retirar el rechazo en `Scheduler::open` o renombrar tres JSON: eso introduciría una
garantía inexistente y no está autorizado por estas pruebas. Su validación instalada
y de recuperación sigue fuera del alcance de ejecución habilitado.

Db2 real necesita SDK/hash/términos/plataforma; DDS condicionado/SFLCTL sus reglas
primarias completas; PTF firmado su envelope/trust/lifecycle estable. Esas carencias
no se reemplazan por compatibilidad supuesta, mocks o nuevas políticas del host.
