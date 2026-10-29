# Continuación Cloud y bloques reales — 29/10/2026

## Publicación del incremento READ

`fd818ef0e167c96e168890ef14748021e78bb49a` se publicó mediante push HTTPS
fast-forward sobre la WIP existente, desde737bbdc8. Fetch posterior verificó
comparación local/remoto0/0. PR17 permanece OPEN/draft hacia develop; las ramas
permanentes conservan sus tips. Workflows idénticos a la base: ningún filtro,
runner o presupuesto se modificó. Para ese SHA, API informó0 statuses,0 check-runs
y0 runs de PR; ausencia de CI no es CI PASS. Los447 tests corresponden al
incremento y no completan el plan R01–R15/F01–F13.

## TDD independiente: fidelidad del fixture de cursores RPG

La [revisión anterior](../architecture/cobol-delete-review-20261028.md) identificó
un índice de lista inestable en el almacenamiento sintético RPG. Tres regresiones
por el circuito real parser/interpreter→CallerRecords→Session→JobDriver→Server
fallaron antes del arreglo: se saltaba2 tras DELETE1, se repetía1 tras insertar0
y se saltaba2 al eliminar sintéticamente3 en el LF descendente.

El fixture ahora conserva Start/Bound/At/Exhausted; At guarda valores de clave
(incluidos NULL) y RRN de la lectura, separado del current/lock. READ obtiene el
vecino estricto, SETLL conserva un límite inclusivo y CHAIN puede reposicionar.
La posición no depende de volver a encontrar una fila ya borrada ni de índices
de una lista reconstruida. El orden usa el comparador del fixture existente.

Esto reproduce el contrato local ya documentado en
[D04](../architecture/D04-record-cursors.md), cuyo backend PostgreSQL conserva
Position::At(keys,rrn) y no altera esa posición en DELETE. Sólo cambió el archivo
de tests RPG: no el backend, parser, ABI, adaptador o permisos de mutación LF.
No se presenta el defecto del fixture como un bug demostrado del motor real.

Las tres regresiones pasaron después del arreglo. La suite relacionada final
`rpg_records::` pasó16 tests, incluidos los tres nuevos; formato del archivo y
Clippy estricto core lib/tests también PASS. El caso de borrado recorre tres
filas sin CHAIN, comprueba miembro ajeno, locks retenidos hasta el rollback
explícito y restauración de las filas sin COMMIT implícito.

Una selección adicional `rpg_` pasó28 y falló1: el test de informe RPG nativo
requiere L400_NATIVE_BUILD_DIR y luego otros artefactos/configuración del runner
nativo. Falló al desenvolver esa variable ausente, antes de compilar el módulo.
Se conserva ese resultado; no se cambió el test para ocultarlo, no se preparó
un perfil nativo fuera del corte ni se declara esa selección PASS.
[Recibo de TDD y regresiones](rpg-cursor-position-evidence-20261029.json).

## Contrato IBM y próximos bloques

Las búsquedas oficiales identificaron documentación IBM i7.6 nueva, pero estas
cuatro lecturas recibieron403 y no se repitieron:

- [DELETE](https://www.ibm.com/docs/en/i/7.6.0?topic=statements-delete-statement).
- [FILE STATUS](https://www.ibm.com/docs/en/i/7.6.0?topic=values-file-status-key-meanings).
- [Lectura en secuencia de llegada](https://www.ibm.com/docs/en/i/7.6.0?topic=rdr-reading-database-records-using-arrival-sequence-access-path).
- [Operaciones RPG](https://www.ibm.com/docs/en/i/7.6.0?topic=edition-rpg-operations-be-handled).

Los extractos indexados no sustituyen sus reglas completas. El cambio del
fixture anterior usa el contrato interno existente, sin agregar semántica IBM
de páginas no leídas. DELETE COBOL permanece rechazado.

| Prioridad / bloque real | Código o evidencia pendiente | Siguiente acción concreta dentro del plan |
| --- | --- | --- |
| Lenguajes: DELETE COBOL | Contrato primario completo: sintaxis, último READ elegible, otras E/S fallidas, FILE STATUS, posición y locks. Parser/bridge/callback/adaptador todavía no implementan8. | Obtener evidencia primaria accesible y después ejecutar la matriz de la revisión existente mediante TDD, conservando la misma sesión/transacción y el rechazo actual hasta cerrar el circuito. No extrapolar desde otro producto COBOL. |
| Registros ya implementados | El fixture ahora representa posición estable; PostgreSQL/Db2 reales y entrada instalada no se probaron en esta tanda. | Reutilizar el gate de registros autorizado cuando exista el perfil real permitido. No sustituir calificación de motor con estas16 pruebas. |
| DDS/DSPF/PRTF completos | Condiciones, conectores, continuaciones, indicadores y SFLCTL fuera del subconjunto siguen faltando. | Cerrar las reglas primarias concretas de D07DG antes de diseñar más keywords o estados. |
| Db2 real | Driver/dialecto/binding y23 hooks, SDK/API/headers, hash, términos y plataformas. | Resolver los prerrequisitos documentados antes de descargar SDK, aceptar licencias o conectar. Los puertos abstractos no completan el driver. |
| Batch durable17 | Falta backend operacional coordinado con sesiones/pools/logs/procesos, no otro conversor frío. | Diseñar/integrar sobre los reductores existentes sin retirar el gate17 ni activar Scheduler/Manager, journal/recovery/F09 excluidos. |
| Seguridad/operación y mantenimiento | AUTL completo, políticas/retención/contabilidad, coordinación global/JRN y PTF firmado/apply/remove. | Respetar las dependencias y límites del mapa vigente; no crear confianza, claves, dispatcher paralelo o replay por inferencia. |
| Aplicación/distribución | Circuitos de lenguaje/pantalla/batch y aceptación ISO, persistencia/IPL, full/ARM64 siguen abiertos. | Calificar en el runtime objetivo cuando los circuitos y el ensayo estén autorizados. No promover ramas o publicar release por estos tests. |

El [mapa vigente](development-blocks-20261027.md) y el
[plan maestro](implementation_plan.md) conservan su alcance completo. No se
declaran terminados por el cierre de este fixture. Sólo Cloud; sin cambios del
host, tareas/configuraciones sustitutas, Andrex, merge, tags o despliegue.
