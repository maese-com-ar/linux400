# D13D — planificación lógica de versiones PTF

## Requisito y cierre finito

R14/F09 requiere comprobar versiones/dependencias y reversión antes de efectos.
D13A/B construyen e inspeccionan staging; D13C rechaza mantenimiento mientras
falten firma, inventario instalado y recuperación. Faltaba una lógica reutilizable
para revisar la cadena explícita `origin_version` → `version` del manifest actual.

`l400::ptf::planning` implementa ese componente puro con `PtfPackage` existente.
No lee caché, host, historial, paquetes o inventario instalado. No cambia las
barreras D13C, no ejecuta scripts y no aplica/revierte payloads. No toca el ensayo
de historial F09 excluido ni construye recuperación equivalente.

## Contrato implementado

* `Scenario::new(base)` declara una versión base; no descubre ni certifica el
  sistema. Base, ID y versiones siguen los tokens ASCII1..128 del creador.
* `preview_apply` y `preview_apply_chain` revisan cada edge en orden: origen
  explícito igual a la versión actual, alias `version`/`target_version` iguales,
  origen distinto de destino e ID ausente de los niveles activos. No reordenan,
  completan huecos ni aceptan una parte de una cadena inválida.
* Origen omitido es staging permitido por el creador, pero insuficiente para
  este plan. Se rechaza con `MissingOrigin`; no significa «cualquier versión».
* `preview_remove(id)` sólo permite retirar el último edge. Un nivel anterior
  sigue siendo requisito de los posteriores de la cadena declarada. Se conserva
  el resto y vuelve exactamente a su origen; vacío/ID desconocido se rechaza.
* `Plan` expone estado anterior/posterior y lista ordenada de cambios para revisión.
  Sus estados internos son privados. `project` devuelve otro valor en memoria
  sólo si el escenario completo revisado aún coincide; nunca muta el recibido.
  Revisión u64 aumenta por plan, incluso al retirar el último nivel: volver a
  la misma versión no revive un plan viejo. Overflow se rechaza sin proyección.
* Un error conserva íntegro el escenario del caller. No hay writes, persistencia,
  journal, concurrencia distribuida, confirmaciones operacionales o efectos.

Las versiones son tokens opacos, **no SemVer**. El componente no decide orden
upgrade/downgrade ni compatibilidad de datos, ABI o archivos. Sólo modela edges
explícitos. No hay formato de dependencias generales definido/admitido aquí:
requisitos entre productos, ramas, conflictos, IPL y migraciones siguen pendientes.
IDs retirados no son un historial instalado ni una prohibición durable de
reaplicación. Nombre/fecha/descripción no acreditan identidad del payload.

## Recorrido en proceso

Con metadatos sintéticos existentes `PTF1:A→B` y `PTF2:B→C`:

```rust,ignore
let base = l400::ptf::planning::Scenario::new("A")?;
let review = base.preview_apply_chain(&[ptf1, ptf2])?;
assert_eq!(review.after().current_version(), "C");
let projected = review.project(&base)?; // sólo valor lógico, sin instalación
let previous = projected.preview_remove("PTF2")?.project(&projected)?;
assert_eq!(previous.current_version(), "B");
// Retirar PTF1 antes de PTF2 se rechaza; APYPTF permanece no disponible.
```

Un plan válido **no declara paquete listo ni autoriza mantenimiento**. Firmas,
contenido/modos, autoridad, destinos, capacidad y reversibilidad real deben
verificarse de forma independiente antes de un eventual executor. D13C sigue
retornando error aun después de proyectar un escenario válido.

## Calificación y pendientes

Las pruebas aisladas cubren aplicación/retiro de cadena completa, huecos, orden,
ID duplicado/reasignado, alias incompatibles, origen ausente, tokens/límites,
plan obsoleto con misma versión o revisión, retorno a la base, overflow y
conservación de los valores anteriores. Una cadena de32 niveles se retira
en orden inverso. Las cuatro regresiones D13C siguen incluidas; ningún script
o payload se ejecuta. **PASS15 Rust distintos,11 nuevos**, Clippy estricto del
núcleo, rustfmt y check del binario TUI/ejemplo consumidor PTF existente.
Sólo GNU previo offline/un trabajo; sin tests instalados o de recuperación.

Esto completa planificación de versiones del subconjunto, no PTF operacional.
Siguen pendientes: confianza firmada, inventario instalado, dependencias generales,
apply/remove de contenido recuperables, migraciones/rollback de datos y aceptación
instalada/reboot/rescate. No se hace pasar simulación por mantenimiento real.
Recursos físicos/pools también siguen pendientes; no se inventa un modelo ni
se activan cgroups para esta tanda.

El único listado de [insumos Db2](../plan/db2-driver-prerequisites-20261024.md)
queda centralizado allí; D1 cerrado, sin SDK/driver/conexión nuevos ni reintentos
403. Sólo Cloud, GNU previo y tests offline; reservas conservadas, sin instalación,
servicios, F09 excluido, Andrex, Space, merge, tags, Actions o features diferidos.
