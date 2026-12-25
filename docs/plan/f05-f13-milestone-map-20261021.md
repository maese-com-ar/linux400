# F05–F13: brechas y próximo hito usable, 21/10/2026

Contraste desde D07AK `aa00156040866a80aa1c9a9350bbf8bddd38026e` con el plan
original y el [inventario por circuitos](f05-f13-circuit-inventory-20261020.md).
Todas estas fases siguen parciales: muchas verificaciones locales no equivalen
a aceptación de una ISO completa.

D11N añade búsqueda LF C/CL optativa en fuentes, sin compilar/calificar;70pruebas
Python puras/4guards PASS. LCC ocupa franja; siguiente gate es integrar este bloque
antes de DSPF/RPG. Ver [D11N](../architecture/D11N-reference-lf-search.md).

Estado vigente22/10/2026: D11F está calificado y publicado en `6673044`.
D11M califica el circuito acotado D11G/H/I nativo release:32lifecycle,11carreras,
18cortes y3reaperturas; RC all PASS1303Rust/166,363s, sin instalación, sin push. Las notas D11A–L inferiores
son historial; F11 y la aplicación general todavía no están completos.

| Prioridad / circuito | Evidencia local vigente | Brecha relevante y siguiente paso |
| --- | --- | --- |
| 1. F11 con F07/F05: aplicación de referencia | D11F6673044 publicado; cierre C/CL/COBOL independiente. D11M: ORDAPP C/CL release con32lifecycle,11carreras,18cortes antes/después de COMMIT y3reaperturas de procesos distintos,40jobs/logs y datos/IDs exactos; RC all PASS1303Rust/166,363s, sin instalación. | D11G/H/I implementan maestros, recepción, cabecera/detalle, stock/movimientos y cancelación/cierre con replay. Calificación local acotada a SDK release/UID1000, no sistema instalado. Debug startup8s mantiene fallo documentado. D11N implementa búsqueda LF exacta/paginada y driver C/CL optativos, sin compilar ni calificar. Primero integrar ese bloque; RPG/DSPF/subfiles/COBOL/PRTF y recovery global siguen pendientes. No cierra F11/A04 generales ni autoriza push. |
| 2. F06/F09: recuperación y migración | D11F prueba snapshots de negocio/spool/IDs/jobs tras runtime orderly/kill y PG kill/reopen en fixture aislado. Captura/restauración fría de componentes ya calificada. | Falta checkpoint consistente catálogo/DB/jobs/mensajes/spool/writers, JRN/JRNRCV activo/enlaces/rotación/replay, migración y cortes internos de carga/COMMIT/spool/recibo. La reapertura de D11F no implementa ese coordinador. PostgreSQL estuvo disponible en laboratorio autorizado; no se declara disponible el servicio operativo. |
| 3. F07/F08: lenguajes e interfaz | C/CL/COBOL y módulos acotados; fuentes, terminal y vistas verificadas; cierre D11F integrado. | RPG/SQL, ABI/ILE general, módulos/servicios restantes, DSPF/PRTF con subfiles y circuitos completos de usuario siguen siendo desarrollo pendiente. Spool textual D11F no equivale a PRTF. |
| 4. F05/F10/F12/F13: operación | Límites, políticas, historial, prioridades/aging, JOBPTY/RUNPTY y administración tienen evidencia específica. | Registry operativo, políticas/retención/cuotas agregadas, contabilidad/cgroups integrada, menús por rol y mantenimiento firmado conservan pendientes de código. Separar éstos del enforcement cgroups y aceptación multiUID reales; fixtures UID actual no acreditan multiUID global. |
| Aceptación externa transversal | RC D11F y recorridos PG/nativos aislados; SignOn histórico. | ISO: autenticación, C, batch/WRKACTJOB, PostgreSQL, instalación, persistencia e IPL juntos; ARM64 con RestrictSUIDSGID real, BPF/ZFS/cgroups, soak/powerloss y roles independientes. No ejecutados ni aprobados por D11F/G; no modificar el host. |

Siguiente: revisar el checkpoint D11M y sus gates del incremento acotado §8/A04
antes de extender su alcance. D11G usa el mismo runtime/PF/SQL y otra biblioteca de
aplicación; no es un backend alternativo ni reutiliza el stock del cierre D11F.
La franja asignada permitió build y calificación nativa; el estado externo indica
si sigue en uso. No implica aceptación instalada ni autorización de publicación.

Criterio permanente: priorizar brechas de integración de la aplicación y de
persistencia/recuperación, con presupuesto y contrato verificables. No marcar F11 completa por un dataset fijo ni producir una alternativa
de almacenamiento para esquivar dependencias. No incorporar el alcance diferido
a v2. La publicación autorizada sigue en la WIP existente y PR17 draft/develop;
sin merge, tags, release, deploy ni nuevos controles CI.

Historial al implementar D11B, anterior a la calificación D11F:
[D11B](../architecture/D11B-order-close-persistence.md)
implementa un modo DB optativo con stock e informe pendiente transaccionales y
recuperación explícita de salida/control. Sólo tiene chequeos ligeros de contrato;
PostgreSQL, reinicio y compilación nativa quedan para la batería posterior.
Las entradas siguen siendo copybook sintético; F11/F06/F09 permanecen parciales.

[D11C](../architecture/D11C-order-close-pf-input.md) incorpora ORDERS por batch,
lectura PF/SQL antes del cálculo COBOL y una sola unidad hasta stock/informe.
44 chequeos ligeros con transporte simulado; PostgreSQL y toolchain real siguen
sin calificar. Límite de tres filas, clientes/artículos/pedidos generales y
recuperación coordinada aún abiertos: no cierra F11/F06/F09.

[D11D](../architecture/D11D-order-close-recovery-evidence.md) exige proceso peer
nuevo antes de atribuir recuperación a un reinicio y prepara dos cierres batch
solapados con oráculos de efecto/recibo. 41 pruebas de evidencia offline PASS;
concurrencia y recuperación PostgreSQL NO EJECUTADAS. La franja de build pertenece
a RENT; siguiente dependencia: integrar D11C y pasar el gate rápido antes de push.

Actualización21–22/10: [D11E](../architecture/D11E-andrex-native-integration.md)
califica el subconjunto secuencial PF/SQL/COBOL y sus reaperturas en un laboratorio
PG autorizado nuevo, sin sustituir aceptación del sistema instalado. Concurrencia
no observada, deadline batch y RC completo abiertos; no push ni cierre F11/F06/F09.
El checkpoint D11D anterior ya no describe el estado actual de las pruebas PG.

[D11F](../architecture/D11F-concurrency-batch-rc.md)22/10 califica concurrencia PG
real del cierre (dos backends bloqueados/efecto único/jobs persistentes), corrige
el oráculo batch1s y pasa RC completo sin instalación. Cierra los blockers D11E;
F11/F06/F09 siguen parciales. Siguiente trabajo original: cortes internos y contrato
de recuperación coordinada, luego ampliar clientes/artículos/cabecera-detalle-stock
generales y restantes lenguajes/interfaz/operación, sin sumar sintaxis secundaria.

[D11G](../architecture/D11G-reference-order-entry.md) desarrolla el siguiente bloque
original de aplicación: alta/edición cabecera-detalle-stock-movimientos con maestros
activos y revisión explícita. No se agregan sintaxis secundaria ni servicios.
26 métodos C/RPC PASS; prueba PG secuencial/reapertura preparada, NO ejecutada.
La tabla superior es el inventario vigente; integración/reinicio/concurrencia nuevos
siguen pendientes y no heredan automáticamente las pruebas del modelo D11F.

[D11H](../architecture/D11H-reference-masters-stock.md) completa dependencias de
maestros/entrada de existencias para artículos nuevos. Las21 pruebas ligeras del
C nuevo no califican PostgreSQL; contrato PG ampliado v2 preparado. Se distingue
el código que falta (ciclo pedido/interfaz/batch/recovery) de los gates aún no
hechos sobre D11G/H. Sin nuevo push antes de controles obligatorios.

[D11I](../architecture/D11I-reference-order-lifecycle.md) implementa cancelación y
cierre de estado del nuevo pedido, conserva detalle/stock/movimientos y reconoce
reintentos explícitos por acción/base original. Consolidación G/H/I:72 contratos
ligeros PASS; wrapper PG --order-entry y tres reaperturas preparados, NO ejecutados.
Primero calificar/corregir este circuito antes de pantallas o recovery más amplios.

[D11J](../architecture/D11J-reference-fault-preparation.md): preparación cerrada de
concurrencia y cortes BEFORE/AFTER COMMIT sobre negocio exacto d143528. No resultado
integrado. Reaperturas encadenan peers distintos y validan todos los efectos/jobs/
logs/IDs y hashes; no prueba in-flight/powerloss. Próximo paso es la batería del
mismo candidato al liberar LCC y RENT; no ampliar pantallas/recovery antes.

Coordinación vigente04:38UTC22/10: RENT ocupa la franja pesada. D11J cierra
sólo preparación ligera; la batería espera su liberación explícita.

[D11K](../architecture/D11K-native-order-integration.md) califica32controles nativos
secuenciales y un prefijo real11carreras/16cortes, con RC all PASS1303Rust,323offline
y SDK inmutable. Matriz V2/reaperturas aún NO calificadas: arranque edit3/4 sin
READY y sin estados por predicado corregido; causa no demostrada. No cerrar F11
ni publicar. Corregir/ensayar sólo dentro de este circuito antes de ampliar UI.

Checkpoint D11K: franja liberada a LCC sin procesos pesados propios; siguiente
ensayo nativo espera nueva asignación. No publicación mientras integración incompleta.

## Cierre D11N en Cloud22/10

Búsqueda LF real de la aplicación de referencia calificada sobre PG17.11 y SDK
release propio, no sólo sintaxis: tres LF, default7/with-search9, grupos exactos,
páginas/AFTER y unidad/cursor del llamador;35controles/once casos conservados en
3reaperturas con peers distintos.1303Rust/378offline y RC compuesto PASS.
Los siete escritores D11M siguen exactos; no recontar11races/18cuts de18.6 como
ensayo Cloud nuevo. El próximo faltante de integración sigue siendo recuperación
coordinada y experiencia RPG/DSPF, no otra variante de búsqueda. Registrar además
la brecha F09 observada al cortar durante publicación de historial interactivo:
el fixture ahora exige cierres durables para sus cortes quiescentes; el runtime
conserva rechazo de entradas inesperadas, no hay reparación/adopción automática.
ISO/full/ARM64/multiUID/Oracle/debug8s y demás filas continúan abiertas.
