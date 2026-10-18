# D03 — Autoridades del servicio de datos

Estado: implementación parcial de R03. La aceptación de seguridad del sistema permanece pendiente.

## Contrato

El servicio mantiene autoridades de PF/LF por UID, grupo y público. Los perfiles se resuelven mediante NSS; los clientes no proporcionan credenciales ni pertenencia a grupos. El propietario conserva `*ALL`. Una autoridad privada precede a los grupos y al público; entre grupos se aplica la mayor autoridad concedida. Sin entrada aplicable, se deniega el acceso.

| Autoridad | Operaciones |
| --- | --- |
| `*EXCLUDE` | Sin acceso al archivo. |
| `*USE` | Lectura SQL y por registro. |
| `*CHANGE` | Lectura, inserción, modificación, eliminación de registros y bloqueo para actualización. |
| `*ALL` | Operaciones anteriores, creación de miembros, limpieza de miembros y administración de autoridades. |

Un LF requiere acceso a su PF base. QTEMP conserva aislamiento por job y no admite autoridades compartidas. Las autoridades especiales, adoptadas y las listas de autorización no forman parte de este contrato.

## Administración

```text
GRTOBJAUT OBJ(QGPL/SALDOS) OBJTYPE(*FILE) USER(OPERADOR) AUT(*USE)
GRTOBJAUT OBJ(QGPL/SALDOS) OBJTYPE(*FILE) GROUP(CONTABILIDAD) AUT(*CHANGE)
DSPOBJAUT OBJ(QGPL/SALDOS) OBJTYPE(*FILE)
CHKOBJAUT OBJ(QGPL/SALDOS) OBJTYPE(*FILE) USER(OPERADOR) AUT(*USE)
RVKOBJAUT OBJ(QGPL/SALDOS) OBJTYPE(*FILE) USER(OPERADOR) AUT(*ALL)
```

`GROUP` es una extensión Linux/400. Para revocar también admite `*GID:número`, sin depender del nombre NSS vigente. `USER(*PUBLIC)` establece la autoridad pública. GRTOBJAUT sustituye la entrada seleccionada; RVKOBJAUT admite `AUT(*ALL)` y elimina esa entrada, dejando vigentes las autoridades heredadas. Los cambios requieren control transaccional finalizado y se registran en una auditoría administrativa.

La reducción de autoridad termina las conexiones de datos de los jobs afectados, cierra cursores y revierte sus transacciones pendientes. El cliente debe iniciar una sesión nueva; no se repiten operaciones. Si la actualización administrativa falla después de terminar una conexión, el catálogo conserva su estado anterior, pero esa conexión permanece cerrada.

Los grupos se vuelven a consultar al abrir una sesión del UID. Los cambios se aplican a sus jobs existentes; las reducciones terminan sus conexiones de datos. Un cambio externo en NSS requiere una nueva conexión o reiniciar el servicio para surtir efecto.

## Aplicación y persistencia

El catálogo almacena autoridades y auditoría desde la versión 2. La versión 3 incorpora la metadata y el ciclo de vida descritos en [D01](D01-object-catalog.md). Las migraciones conservan archivos, registros y autoridades; las versiones desconocidas se rechazan. Cada principal SQL recibe sólo sus privilegios efectivos. No se conceden permisos a PostgreSQL PUBLIC: sus privilegios son aditivos y no representan una exclusión privada. Véase [PostgreSQL 18: REVOKE](https://www.postgresql.org/docs/18/sql-revoke.html).

Los comandos y SQL acceden al mismo archivo y a los mismos permisos. El rol de datos no puede modificar el catálogo administrativo ni conceder permisos SQL. La auditoría registra UID, job, objeto y autoridades anterior y posterior.

## Verificación y límites

```sh
PYTHONDONTWRITEBYTECODE=1 python3 scripts/test/test_runtime_database.py \
  --clients --authorities --evidence output/validation/runtime-database.json
```

La prueba utiliza PostgreSQL desechable y clientes con UID distintos. Comprueba lectura/escritura, precedencia de autoridades, LF, revocación con cursor y transacción abiertos, auditoría, migración y reinicio. El contenedor cliente comparte el espacio de PID del host para verificar las credenciales del servidor; sólo monta el ejecutable y el socket de servicio, sin red ni almacenamiento de datos.

La matriz entre contenedor y host requiere mapas UID/GID completos para certificar
identidades diferentes. Si no están disponibles, el driver conserva los controles
del propietario y las migraciones, informa el bloqueo y retorna partial/exit2.
`test_runtime_authority_domain.py` ejecuta el mismo contrato con propietario y
peers en el dominio del runtime. `test_runtime_unmapped_peer.py` prueba rechazo
real de credenciales ambiguas antes de NSS. Véase [admisión UID/GID](peer-namespace-admission.md).

Quedan pendientes el catálogo general, la autoridad común de bibliotecas y archivos, la integración con manifest/eBPF, las autoridades especiales y adoptadas, y la administración de perfiles desde el entorno. La precedencia de autoridades utiliza el mismo evaluador en PostgreSQL y xattrs. Los grupos xattr ya se identifican por GID, separados de las entradas de usuario; sus vínculos de propietario y usuario conservan el formato por perfil. Su administración recuperable se describe en [D10](D10-filesystem-catalog.md). Este resultado no acredita G04 ni G06.
