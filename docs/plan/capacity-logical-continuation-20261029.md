# Capacidad, lógica conocida y contratos PG/PF — 29/10/2026

Actualización posterior: [lógica conocida implementada/calificada](llvm-known-logical-20261029.md).
La propuesta de imagen recibió aprobación específica y se ejecutó:1.601.187.840B
físicos recuperados.157 Rust/47 ejecuciones nativas/92 rechazos actuales PASS;
final del bloque~5,44GiB. El inventario/diseño siguiente conserva su estado previo.

Continuación de `a9f3f166e36534034512e801d2ff2e481f4e8604`. No nueva limpieza,
compilación Cargo/C, ELF nativo, suite Rust/PG repetida o CI. El guard de
compilación4,5GiB y reserva2GiB/stop3GiB siguen intactos.

## Crecimiento6,07 →4,13GiB

Las ventanas df reconcilian2.083.602.432B de consumo neto, al corte del inventario:

| Ventana | Consumo neto |
| --- | ---: |
| CLI/fixtures LLVM y registros, descontando SQL del mismo intervalo | 190.443.520B |
| Compilación/calificación local SQL | 289.398.784B |
| Descarga de imagen PG y ciclos completos de sus fixtures, imagen conservada | 1.601.658.880B |
| Preflight, Git, documentación e inventario residual | 2.101.248B |

Son deltas temporales del volumen, no una atribución física exacta por carpeta.
Docker/vfs domina el aumento. El motor declara303.728.840B lógicos para la imagen,
pero vfs conserva copias de capas; ese número no mide su consumo físico total.
El directorio del daemon no es legible por el UID actual: Permission denied en
scandir de `/var/lib/docker`; no escalación ni colector alternativo. La recuperación
física exacta sólo podrá medirse si se autoriza retirar la imagen.

La retención LLVM nueva funcionó:21 copias recién compiladas/ejecutadas se
retiraron tras probar identidad; no se acumularon otros1.256.119.128B lógicos.
Quedan cinco pares de ELF idénticos entre sesiones, máximo314.048.512B redundantes.
Son copias actuales referenciadas/protegidas: no se retiran por igualdad de hash.
Ni quitarlas todas alcanzaría el mínimo de compilación actual, mucho menos
el margen del siguiente bloque. No se propone otra poda de ELF.

Se encontró otro punto de retención para corregir antes del siguiente bloque:
el mapa de deduplicación vive sólo durante cada invocación. El índice anterior
contenía16 hashes y no el B01 distinto recién calificado. Reutilizarlo sin
actualizarlo conservaría otra copia B01 de~63MB en la próxima regresión.
Quedó preparado y cargado/verificado un índice nuevo de17 hashes, con esa copia
actual ya retenida; no cambian índices anteriores, archivos ELF o hardlinks.
Cada cierre futuro debe incorporar sólo sus nuevos archivos distintos realmente
calificados al índice siguiente, sin duplicar el archivo para indexarlo.

## Única propuesta de espacio, pendiente de aprobación

Retirar mediante Docker, sin force/prune, **sólo** la imagen oficial nueva:

```text
docker --host unix:///var/run/docker.sock image rm sha256:57b23a0326ee442e83b3d3fa027c5a148be0a392d7c91d1ca4e1e70131ee859a
```

Corresponde al digest inmutable
`postgres@sha256:3b0ef735388b2cb097fc29b8bb421d86d57d0ddbe7aa1fbd6493e06d65028503`.
Readback: única imagen del daemon, cero contenedores/volúmenes/build cache;
nueve capas, sin otros consumidores declarados. Esto se debe revalidar antes
de cualquier acción. No borrar rutas internas de vfs, otras imágenes, fuentes,
SDK, cachés Cargo, binarios SQL/LLVM, evidencias o22 bundles conservados.

La ventana de adquisición sugiere~1,49GiB recuperables; no es una garantía de
df. Futuras pruebas PG requerirían volver a descargar las capas oficiales
(120.046.199B comprimidos) del mismo digest; manifests/checksums y toda la
calificación ya obtenida permanecen. No volver a adquirir PG en cada bloque LLVM:
agrupar su validación cuando cambie un consumidor de base de datos.

La propuesta **no está aprobada ni ejecutada**. Después de aprobación específica,
revalidar identidad/uso, ejecutar sólo ese retiro y esperar estabilidad de df/
metadatos Docker. No repetir un resultado incierto ni completar con otra poda.

Condición para el siguiente bloque: **al menos5,5GiB libres reales** antes de
iniciar. Además del guard existente, presupuesto adicional máximo512MiB para
la nueva tanda; objetivo final mínimo5GiB, sin bajar reservas. Con el ahorro
esperado se proyectan~5,62GiB iniciales y~5,12GiB al peor techo de esa tanda.
Si el ahorro real no alcanza5,5GiB, no compilar ni ampliar limpieza.

Base del presupuesto: pico previo residual CL~253MB tras descontar SQL retenido;
nuevo bloque compacto con como máximo dos C y dos LLVM distintos (~251MB
retenidos). Reemplazos de test/CLI y enlace se ejecutan en serie; regresiones
reusan oráculos C y retiran únicamente nuevos duplicados LLVM tras ejecutarlos.
Medir crecimiento/pico y parar al techo; no copiar CLI/test/SDK por checkpoint.

## TDD de composición conocida, todavía no implementada

[Vectores escritos](llvm-known-logical-tdd-20261029.json):18 decisiones con
NOT/AND/OR, precedencia/grupos,15 dígitos con signo, aliases,32 unary y64 hojas;
cuatro negativos para operandos dinámicos/decimales/excesivos ocultos por
cortocircuito. Cinco grupos Rust y dos programas nativos compactos previstos.

Se ejecutó trabajo de frontend sin compilar: el C existente generó el código de
los18 casos, capturado por un wrapper que termina deliberadamente77 antes de
invocar un compilador. No se genera objeto/ELF. Un intérprete Python de AST con
whitelist comprobó18 expresiones capturadas bajo CPF limpio y hojas enteras
exactas. **Modelo estático**, no18 ejecuciones C ni aceptación de LLVM.

Tres sondas con LLVM existente quedaron en rojo esperado: NOT/AND/OR se rechazan
en Compiler::emit_prepared por el gate de composición, antes del planner.
El primer harness esperaba el mensaje posterior del planner; se corrigió la
expectativa con el diagnóstico observado y se conservaron ambos recibos.
La futura implementación debe adaptar ese gate sólo si el planner cerrado
completo acepta el programa; no suprimirlo globalmente.

El planner deberá validar **ambos operandos antes de plegar** un booleano: usar
cortocircuito de Rust para esa validación permitiría esconder una variable o un
decimal en una rama no evaluada. La evaluación de efectos sigue la rama conocida;
preflight estático no ejecuta el operando derecho. Conservar inventarios,
CPF/MONMSG/RETURN, declaraciones y límites del parser, sin admitir *LGL,
variables/inputs/status dinámicos, nuevos tipos, bucles o módulos.
El límite32 de grupos/unary no se debe aplicar como profundidad total a una
cadena AND de64 hojas; el caso capturado demuestra la distinción. Diseñar también
un presupuesto de recorrido de AST explícito para construcciones directas,
sin relajar los límites32/256 ni inventar otra gramática.

## Contratos runtime PG/PF revisados, sin integración nueva

La revisión estática comprobó los23 métodos obligatorios de Operations y sus23
implementaciones en PostgreSQL. D04G/D07ET ya conectan el despacho autenticado a
la facade retenida del mismo Owner/job/client. STRSQL/PF/LF/contexto comparten esa
sesión; observación incierta de transacción/portales envenena su salud, sin replay
o conexión de trabajo nueva. Cursores de registros conservan archivo/miembro/
versión y contrato transaccional existentes.

La calificación67 SQL y14 motor anterior no ejecutó ese servicio integrado.
Pendientes concretos: binarios runtime/bootstrap/C/CL del head con procedencia
verificada; PF→SQL y SQL→registro sobre los mismos datos; COMMIT/ROLLBACK de
caller/callee, invalidación de cursor/lock tras COMMIT y contexto frente a handles
ya abiertos. No usar binarios basales antiguos como si fueran actuales.

El runner integral existente exige SCRAM y crea un password sintético para su
fixture. No se ejecuta con el alcance vigente de no generar credenciales, ni se
cambia SCRAM por trust para aparentar cumplimiento. La arquitectura/puertos
escritos no requieren inventar otro driver o adoptar Db2 como bloqueo actual.
F09, aceptación instalada y preliminar global siguen pendientes.

## Recuperación sin otra copia grande

Los22 bundles previos se conservan. El último delta ocupa30.185B; no se duplica
el conjunto por otra entrada documental. Para este checkpoint, usar fetch local
incremental al repositorio Git independiente y un ref nuevo, sin alternates,
auto-maintenance o poda; verificar commit/árbol/blobs/fsck. Sólo se incorporan
objetos nuevos. No otro bundle/ELF/SDK por inercia; conservar los refs históricos.

Evidencia privada de lectura/propuesta/TDD en `capacity-next-20261029/` del
almacén Cloud. Publicación sólo del diseño/recibos, no funcionalidad lógica nueva.
PR17 draft, descripción/permanentes intactas; sin merge/deploy o CI nuevo.
