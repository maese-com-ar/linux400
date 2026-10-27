# D05DL — captura catalogada, prepublicación y conjunto externo batch

27/10/2026, R02/R05/F05 sobre `26fcf3ebf20a1498c2263c18d152f12214b8f069`.
Un solo recorrido integra las tres partes pendientes de D05DK. No es activación
instalada ni otra familia de conversores: reutiliza Candidate, validadores de
objetos/definiciones, lector de batch y el paquete/selector D05DI–DK.

## Recorrido que ahora existe

`Capture::from_root(ROOT, Input)` recibe una raíz absoluta explícita y el envelope
ya existente de state/sessions/pools/catalog opcional. No descubre L400_ROOT,
crea Session, abre Scheduler, configura un servicio o acepta identidad del cliente.
Obtiene la identidad del UID/GID efectivos actuales mediante el resolver NSS
existente. `definitions::path_for` es la misma comprobación de biblioteca/objeto y
*USE usada ahora por el lector normal de definiciones y la captura.

La captura recoge todas las definiciones *CLS/*JOBD/*RTGE del catálogo persistente
suministrado, además de *JOBQ/*SBSD fijados por el registro y metadata de sus
bibliotecas. No empaqueta programas para ejecutarlos, perfiles/credenciales,
DB/PF/SQL ni todo el filesystem. Los validadores reales comprueban payloads,
ancestros, default de cola, clase/routing y las políticas de jobs/cursores. Si se
suministró un catálogo revisado, el cierre debe coincidir, sin refrescar pins.
Se preservan hashes de las entradas revisadas y bytes originales de los payloads.

El reader de fuente usa descriptores de sólo lectura, NOFOLLOW, límites existentes
para definiciones y controles de tipo/owner/link/modo. Conserva device/inode,
UID/GID, modo, tamaño, links, mtime/ctime y atributos `user.l400.*` como datos.
No copia ACL/SELinux/ZFS u otras metadata del host ni aplica esos atributos como
autoridades. Atributos Linux/400 no representables no se omiten silenciosamente.
Los checks de *USE siguen vivos durante cada reobservación; una captura previa
no permite leer después de una retirada de autoridad.

El directorio externo `.scheduler/logs` se enumera **completo** para este ámbito:
headers, páginas, `.log` y `.native-output` con número/sesión exactos. Desconocidos,
temporales, aliases, páginas sin header o referencias no asociadas fallan antes de
publicar un candidato. No se purgan ni ignoran. Se reutiliza la comparación pura
de la única copia de página retenida que el lector existente ya admite; se conserva
como archivo observado, sin añadirla a las referencias comprometidas ni replay.
La extracción respeta también el límite original de índices de página del reader.

Se preservan bytes binarios completos de salida nativa, sin usar el prefijo
sanitizado del visor como backup. Límites locales explícitos: 4096 entradas,
16MiB de contenido total, metadata representable y manifiesto64KiB; `.log` conserva
su límite256KiB. Los límites de bytes/metadata se aplican mientras se recoge el conjunto, antes
de acumular el siguiente archivo; se prueba con dos salidas sintéticas dispersas
de9MiB. Un exceso se rechaza sin truncar o ampliar cuotas del runtime.
La ausencia de un log sigue siendo ausencia observada, no un historial vacío
fabricado ni una garantía de que todos los jobs tengan historial completo.

La raíz de bibliotecas puede conservar lectura/ejecución pública (por ejemplo,
0755); se exige ownership y ausencia de escritura group/other, y scheduler/logs
privados. No se pide chmod/chown del origen.

Se comparan dos observaciones completas de bytes/metadata y se revalida antes de
preparar/escribir y antes del selector. Esto detecta divergencias observadas; no
es un snapshot atómico de un origen vivo o prueba física de quiescencia. El owner
debe aportar el origen offline/controlado. Tampoco protege frente a un adversario
que controle el mismo UID/árbol privado o cambie datos fuera de las observaciones.

## Prepublicación compartida, sin ejecutar el publisher

`filesystem::prepublication::Payload::prepare` separa cálculo/validación de ruta
relativa normal y tipo de objeto de cualquier staging. El writer real
`create_catalog_payload` consume ahora ese resultado antes de crear archivos;
conserva payload, atributo/texto, autoridad privada de creación y commit existentes.
La captura usa el mismo preflight sin llamar al writer. No cambia grants, AUTL,
identidad, confianza o adopted authority. No se ejecutaron create_catalog_payload,
su staging/commit, append/write/publish de logs, recovery o writers instalados.

## Un selector para todo el artefacto

Un paquete de sólo tres documentos sigue en manifiesto1; con catálogo,2. Sus bytes
cuando se omite la extensión siguen compatibles. La captura completa necesita
**manifiesto3 del mismo paquete**, con inventario opcional `source` y un directorio
`source-blobs` fijado por SHA256. Es la extensión mínima necesaria para que el
selector comprometa metadata y todos los archivos observados junto con los tres
stores y catálogo. No crea otro formato de log, candidato3, contenedor paralelo,
ABI, journal o mecanismo de restore. Candidate sigue1/2, logs1/2 y páginas1.

Los blobs originales se conservan y deduplican por bytes dentro de la generación.
Cada archivo y directorio se sincroniza antes del reemplazo único del selector.
La lectura valida el conjunto exacto, hashes, límites, metadata y todos los
componentes; no devuelve un snapshot parcial. Generaciones anteriores se conservan.
No se permite degradar silenciosamente una selección completa a una sin fuente.
El paquete debe estar fuera de la raíz capturada; la CLI lo comprueba antes de crear.

`Selected::source` sólo muestra metadata histórica/data. Leer un paquete no abre
la raíz registrada ni restaura grants/owner o autoriza ejecutar código. No cambia
el gate17 de Scheduler::open. Un error de confirmación bloquea la instancia según
D05DI; no se promete poison persistente entre procesos, rollback o recuperación.
No hubo ensayos de fallo eléctrico/caídas, reinicio o reapertura tras error.

```sh
l400-job-registry --package-capture NUEVO_PAQUETE_ABSOLUTO RAIZ_ORIGEN_ABSOLUTA < input.json
l400-job-registry --package-replace-capture PAQUETE REVISION GENERACION RAIZ_ORIGEN_ABSOLUTA < input.json
l400-job-registry --package-inspect PAQUETE
```

## Verificación integrada y alcance

[Recibo](../plan/d05dl-cohort-evidence-20261027.json): 73 Rust PASS (71 core/2 TUI,
8 nuevas) y 45 controles CLI PASS (10 nuevos/35 de regresión), build, Clippy
estricto core/TUI y formato focalizado PASS. Rust y CLI reales sobre
catálogo/archivos **sintéticos propios**, con metadata y checks reales. Se prueba
captura→preflight→generación→selector→consulta autónoma, transición2→3,
preservación del origen y generación anterior, bytes no UTF-8, autoridad retirada,
pin cambiado, drift, desconocidos/aliases, prefijo retenido, cuotas de página,
blobs extra/corruptos y rechazo de downgrade. La consulta del paquete sigue
funcionando sobre los datos archivados cuando el origen cambia después.

El código del publisher/log writer y los puntos de llamada operativos se compilan
y revisan; sus operaciones no se ejecutan por estos tests. No Manager/Scheduler
operativo, Worker/CALL, espera humana, DB real/Db2, host/cgroups, journal/recovery/
F09, señales o fallos inducidos. No ISO/ARM64/musl/XML ni aceptación instalada.
No SLS/TIMI/LIC o features futuras TN5250/Code for IBM i.

## Pendiente esencial del camino, no otro conversor

El recorrido offline definido arriba está implementado. Faltan **código** del
backend/consumer y mutaciones operativas17. El Store actual exige estado frío;
no se convierte en scheduler vivo quitando ese check. Hay que preservar una sola
sesión, asociaciones de procesos/logs/pools y commit de efectos en operaciones
activas/inciertas, usando el protocolo operacional existente. `Scheduler::open`
aún rechaza17 y después contiene recuperación; `Manager` coordina writers,
launch/reap y stores independientes. Un dispatcher o writer paralelo eludiría
esa frontera y no se implementa como sustituto.

La operación excluida es activar/ejecutar esa conexión instalada y su
journal/historial/recovery, no desarrollar cualquier función pura. El evento F09
original con acción/target/reason no está disponible y no se reconstruyó. Antes
de ejecutar ese camino hace falta una delimitación revisada que no repita la
operación denegada; esta orden no la autoriza. El riesgo concreto es adoptar un
estado incierto o duplicar efectos bajo otra ruta. Tampoco se declara aceptada la
publicación/restauración instalada de metadata porque el paquete conserva datos.

El [mapa consolidado R01–R15](../plan/development-blocks-20261027.md) separa otros
faltantes de código, insumos y aceptación. No se hereda el cierre de una familia
completa por el número de pruebas ni se declara agotado todo el roadmap.
