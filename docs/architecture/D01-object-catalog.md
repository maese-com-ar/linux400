# D01 — Catálogo de objetos

Estado: integración parcial. G04 y G06 permanecen abiertos.

## Interfaz común

El servicio ofrece WRKLIB, WRKOBJ y DSPOBJD sobre bibliotecas y objetos del sistema de archivos y PF/LF PostgreSQL. Las respuestas estructuradas incluyen biblioteca, nombre, tipo, atributo, texto, propietario, autoridad pública, tamaño, fechas, backend e identidad persistente cuando está disponible.

Las bibliotecas se presentan como objetos `QSYS/biblioteca`. QTEMP se resuelve en el job solicitante. Se admiten `*LIBL`, `*CURLIB`, `*ALL` y `*ALLUSR`, selección exacta y prefijos terminados en `*`. Las consultas requieren autoridad de uso de biblioteca y objeto. Los objetos sin autoridad no se incluyen en los listados. Un resultado superior a 1.000 objetos requiere una selección más específica.

Las pantallas de bibliotecas, objetos y detalle utilizan esta interfaz cuando se configura `L400_RUNTIME_SOCKET`. La pantalla de autoridades utiliza los comandos del [servicio de datos](D03-data-authorities.md). Un error del servicio se presenta al operador sin ejecutar una ruta directa alternativa.

## Resolución por tipo y por trabajo

El contexto del trabajo determina el orden de búsqueda. Para `*LIBL` se
recorre primero la biblioteca actual y luego la lista sin repetirla.
`*CURLIB` restringe la búsqueda a la actual. Una biblioteca calificada
nunca se sustituye por otra. QTEMP se resuelve en el espacio de ese trabajo.

La resolución de un objeto existente selecciona la primera coincidencia de
nombre y tipo. Antes de usarla se aplican las autoridades del comando, de la
biblioteca y del objeto. La denegación sobre esa coincidencia detiene la
operación. Un enlace simbólico, tipo no reconocido, atributo ausente o error
del proveedor tampoco autoriza continuar. La creación usa una ruta de
destino separada. La ocupación de una misma ruta física por dos tipos sigue
rechazada, incluida la colisión con un PF activo en el catálogo PostgreSQL.

En `scripts/test/installed_catalog_probe.py`, TOPCAT contiene una cola TOTAL
y MIDCAT y LOWCAT contienen áreas TOTAL. Dos perfiles usan distinto orden de
búsqueda. Se cambia el texto, se verifica el catálogo y se otorga y revoca
autoridad sin calificar el nombre con una biblioteca fija. El ensayo comprueba
la selección por tipo, el evento de cambio de catálogo con `DSPAUD` y el
código de error del llamador con `L400DSPSESSIONLOG`. El historial no incluye
el valor del área. Los resultados observados por el trabajo y la confirmación
de cambios persistentes se consultan por separado.

## Operaciones PF/LF

```text
CHGOBJD OBJ(QGPL/SALDOS) OBJTYPE(*FILE) TEXT('Saldos de clientes')
RNMOBJ OBJ(QGPL/SALDOS) OBJTYPE(*FILE) NEWNAME(SALDOSACT)
DLTOBJ OBJ(QGPL/SALDOSACT) OBJTYPE(*FILE) CONFIRM(*YES)
```

Estas operaciones requieren `*ALL` sobre el archivo, `*CHANGE` sobre su biblioteca y ausencia de una transacción de aplicación activa. Catálogo, vista SQL y auditoría cambian en una sola transacción administrativa. El uso SQL concurrente puede impedir una operación; el fallo conserva el estado anterior.

RNMOBJ conserva identidad, registros, miembros, autoridades y LF dependientes. DLTOBJ rechaza un PF con LF dependientes y no elimina objetos en cascada. La eliminación conserva el journal confirmado y registra la descripción del objeto eliminado. Los recursos temporales y su journal se retiran al finalizar el job.

Las pantallas envían `OBJID` para impedir que una confirmación antigua afecte a un archivo eliminado y recreado con el mismo nombre. El servicio también comprueba la identidad entre resolución y modificación. `OBJID` y `CONFIRM` son extensiones Linux/400.

## Copia de objetos

```text
CPYOBJ OBJ(QGPL/SALDOS) TOOBJ(QGPL/SALDOSCOP) DATA(*YES)
CPYOBJ OBJ(QGPL/SALDOS) TOOBJ(QTEMP/ESTRUCTURA) DATA(*NO)
```

CPYOBJ requiere `*USE` sobre el origen y su biblioteca, y `*CHANGE` sobre la biblioteca de destino. No reemplaza objetos existentes. El destino recibe identidad nueva, propiedad del solicitante y autoridad pública `*EXCLUDE`; no hereda concesiones privadas. Un nombre sin biblioteca usa `TOLIB`, cuyo valor predeterminado es `*CURLIB`. La opción 6 de la pantalla de objetos solicita el destino y copia con datos.

La copia de PF conserva descripción, campos, restricciones, claves y sus direcciones, miembros y fuente DDS cuando existe. `DATA(*YES)`, valor predeterminado, copia una instantánea confirmada, incluidos RRN y próximos números por miembro. `DATA(*NO)` conserva la estructura y reinicia los contadores. Los índices de LF del origen no se duplican como índices del nuevo PF. Una copia de LF crea su propia vista e índice sobre el mismo PF base; no copia sus datos y continúa sujeta a la autoridad sobre ese PF. Un LF permanente no puede depender de un PF de QTEMP.

Catálogo, contenido, permisos, journal inicial y auditoría se confirman en una sola transacción. La operación se rechaza durante una transacción de aplicación activa. La copia de programas y comandos xattr utiliza publicación recuperable conforme a [D10](D10-filesystem-catalog.md).

## Verificación de integridad

```text
CHKOBJINT OBJ(QGPL/SALDOS) OBJTYPE(*FILE) REPAIR(*NO)
```

La opción 9 de detalle de objeto ejecuta la misma verificación. Se requiere `*USE` sobre biblioteca y objeto; un LF también exige uso de su PF base. La selección debe identificar un objeto exacto. `OBJID` permite rechazar una pantalla anterior a la recreación del objeto.

| Backend | Controles disponibles |
| --- | --- |
| PF/LF PostgreSQL | Identidad, propietario, metadata de campos y claves, concordancia con la fuente DDS cuando existe, dependencia de LF, tabla física, tipos y nulabilidad, restricciones decimales, índices de RRN/claves, definición y seguridad de la vista, acceso SQL de lectura del job, activación y argumentos de triggers, miembros y próximos RRN. |
| Programas y comandos xattr | Identidad, tipo, propietario, fechas, versión, concordancia de autoridades y proyección UID, tamaño y checksum del manifest de toolchain. El manifest es obligatorio para verificar contenido. |
| Biblioteca xattr | Metadata, autoridades y existencia del directorio. Los objetos contenidos se verifican por separado. |

La revisión PostgreSQL utiliza una instantánea de sólo lectura y no admite una transacción de aplicación activa. La comprobación no repara, recataloga ni cambia fechas. Devuelve el primer diagnóstico encontrado con estado de error; una revisión satisfactoria incluye una tabla de controles. `REPAIR(*YES)` y los tipos sin verificador de contenido se rechazan expresamente.

La consulta de índices y triggers utiliza los catálogos [pg_index](https://www.postgresql.org/docs/18/catalog-pg-index.html) y [pg_trigger](https://www.postgresql.org/docs/18/catalog-pg-trigger.html). La definición SQL se coteja con la representación de PostgreSQL 18 utilizada por el servicio. Esta revisión lógica no certifica bloques físicos, integridad criptográfica, historial completo de journal, todas las concesiones SQL ni almacenamiento ZFS/eBPF. La reparación y la cobertura de los demás tipos permanecen pendientes.

## Persistencia

El catálogo versión 6 reconoce tipos temporales y conserva las direcciones de clave, la fuente DDS y los datos administrativos. La migración desde las versiones 1 a 5 conserva datos, autoridades y las direcciones de clave. Las fechas históricas no disponibles se presentan vacías. Los nuevos objetos reciben fechas de creación y modificación. Las versiones desconocidas se rechazan.

La identidad PostgreSQL permanece estable al renombrar y cambia al recrear un objeto. Los objetos del sistema de archivos conservan su metadata xattr y una identidad persistente propia. Su creación, modificación y recuperación se describen en [D10](D10-filesystem-catalog.md). La identidad general común sigue pendiente.

## Verificación y pendientes

```sh
PYTHONDONTWRITEBYTECODE=1 python3 scripts/test/test_runtime_database.py \
  --clients --authorities --catalog \
  --evidence output/validation/runtime-database.json
```

La prueba comprueba ambos backends en un listado, autoridades, selección, aislamiento de QTEMP, migraciones, descripción, colisiones de nombres, bloqueos SQL, rename con LF, eliminación, conservación de journal, auditoría e identidad al recrear. La copia verifica instantáneas confirmadas, miembros, RRN, restricciones, LF, autoridades, rollback por colisiones tardías y persistencia tras reinicio. El cliente TUI ejecuta las pantallas reales contra el servicio. La consulta del catálogo sin PostgreSQL se verifica mediante la suite Rust.

CRTLIB y la descripción de bibliotecas están disponibles mediante el servicio. Quedan pendientes la identidad común de todos los tipos, rename y eliminación de bibliotecas, copia, integridad y ciclo de vida de los demás tipos, DDS completo, migración desde sled y recuperación instalada. El catálogo común de consulta no sustituye esas obligaciones.
