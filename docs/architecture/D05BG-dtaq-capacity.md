# D05BG — Capacidad de entradas vivas por DTAQ

Incremento local del20/10/2026 sobre `42e99d78f50ee8834ee3f62bc50e7eaf77003b63`,
tree `f30a761586eb3915e7358369c6781ab16e4c9445`,694archivos. Criterio original:
[plan F05](../plan/implementation_plan.md), completar data areas/DTAQ con límites,
y backlog R06/F05, cuotas pendientes; F11 exige validar concurrencia, autoridad,
persistencia y corrupción. Se satisface la capacidad lógica de una cola del
backend existente. F05 completo, quotas globales/perfil/bytes y G05 siguen abiertos.

El baseline aislado rechazó MAXENTRIES como parámetro desconocido tanto en FIFO
como keyed; MAXLEN sólo acotaba bytes por entrada y permitía tres entradas.
Ese baseline se conserva y no se repitió. D05BF permanece como incremento aprobado.

## Contrato de capacidad

`CRTDTAQ DTAQ(QGPL/Q) MAXENTRIES(3)` configura un máximo de tres entradas vivas,
compartido entre todas las claves y productores de esa DTAQ sled. Se combina con
SEQ/KEYLEN existentes y MAXLEN independiente. FIFO vacío ocupa un lugar; keyed
conserva su regla de payload no vacío. El rango1..4096 toma el límite de conteo ya
admitido por el backup de componente. Los límites independientes de ese backup,
8MiB lógicos/64MiB físicos, no aumentan: configurar capacidad no promete que
cualquier combinación de payloads quepa en un backup. Es un parámetro del
subconjunto Linux/400, sin equivalencia declarada con SIZE IBM.

Omisión y ausencia de `user.l400.dtaq.maxentries` conservan comportamiento legado,
incluso en colas con MAXLEN. No se añade el atributo al abrir, consultar o restaurar.
El decimal debe ser canónico. Se captura al abrir y se revalida bajo el guard de
la cola; deriva, corrupción o borrado no se adoptan por handles vivos. La
inmutabilidad corresponde a la API; no acredita protección de xattrs frente al
propietario Linux ni una migración revisada tras editar metadata externamente.
No se incorpora CHGDTAQ/resize, cola nueva, otro backend o migración de datos.
Los constructores Rust anteriores mantienen firmas/contratos y el nuevo
`crtdtaq_with_capacity` es explícito.

Bajo el mismo lock de salud que serializa envío y recepción, el conteo se deriva
del árbol observando como máximo capacidad+1 entradas, hasta4097. No hay contador
persistente separado. Se detecta sobrecapacidad antes de operar y se rechaza sin
reparar, retirar o vaciar. Si está exactamente llena, consulta/recepción siguen
permitidas y el envío falla antes de asignar ID, insertar o flush, sin poison.
No se bloquea el emisor ni se descarta una entrada. Peek, buffer insuficiente e
identidad/autoridad incorrecta no liberan un lugar; una recepción consumidora
exitosa lo hace. El contrato previo de efecto incierto/poison/no replay se conserva.

## Comandos, vista y backup

Metadata80→81 añade únicamente MAXENTRIES INT opcional sin default. Se usa la
constante existente COMMAND_METADATA_SCHEMA_VERSION; la primera edición parcial
había esperado un nombre incorrecto y se detuvo por assert antes de compilar.
Se conservó y verificó un resguardo de esos cuatro archivos. La creación con
MAXENTRIES requiere CMD CRTDTAQ vigente/*USE, igual que MAXLEN; las comprobaciones
de biblioteca/objeto siguen independientes. No se declara política CMD uniforme
de todas las familias. Dieciséis fixtures ajustan sólo su versión vigente
esperada, conservando aserciones/negativos; no se modifica catálogo real existente.

DSPDTAQ añade MAX_ENTRIES al final del encabezado sólo en una cola configurada,
después de MAX_ENTRY_LENGTH si existe. COUNT sigue siendo filas seleccionadas;
no se presenta como utilización global en un filtro keyed. TUI valida extensión
completa/canónica y que las filas no superen capacidad; muestra Max entries en
80/132 columnas, separado del límite de bytes. El probe anterior acepta una
capacidad esperada opcional: no se agrega otro artefacto al conjunto de22.

El manifest1 de backup conserva el atributo dentro del catálogo existente.
Captura/verificación/restore validan representación y cantidad real de entradas,
incluso con checksum exterior recalculado. Restore es fresco, mismo boot/dominio
NSS/plataforma, preserva ID/bytes/allocator/capacidad; el legado queda sin atributo.
No se promete validación de este atributo por herramientas antiguas, migración
entre hosts, backup coordinado o recuperación de power-loss. FIFO1/keyed2,
manifest1, política2.6, tipos, CABI, Cargo.lock y dependencias no cambian.

## Evidencia

`evidence/dtaq-capacity-20261020/VALIDATION.json` y la prueba de restore del
checkpoint registran comandos, logs, bytes/modos/SHA y límites del cierre local.

- PASS1176Rust,90Python,fmt/build offline/Clippy estricto/terminal. Siete pruebas
  nuevas: seis core y una TUI; las demás corresponden al árbol actual completo.
- PASS73checks nuevos: FIFO/keyed, capacidad sola/combinada con MAXLEN, vacío,
  permisos/OBJID/CMD, metadata corrupta/sobrecapacidad, CLI/alias,C/CL/GnuCOBOL,
  rendering80/132, reinicio y cold backup/restore. Ocho sesiones autenticadas
  compiten160envíos por7lugares:7aceptados/153rechazos sin saltos de secuencia;
  una recepción libera exactamente un lugar. C comprueba resultado invalidado
  tras rechazo y receipt cacheado con canary tras una única recepción.
- PASS216regresiones aplicables: recepciónFIFO35/espera40/keyed43/proyecciónCL51/
  backup47. No se repitió el native69 de D05BF ni su baseline.
- PASS RC local43.560s;22artefactos antes/después y copia comprimida/extracción fresca,
  tar53720706bytes,SHA256 `22f584d9cb0951c8a0a745ac2d310572e53a28d638a2c12728484cd7737216ba`.
  Commit y restore fullbase+delta/fsck/blobs/modos/SHA constan en el cierre.
  No son instalación/ISO ni aceptación full.

No hubo gate final fallido previo a estos PASS; el assert inicial fue de la
edición parcial, antes de nuevos builds. Se preserva su estado conocido y el
resguardo; no se disimula como prueba ejecutada ni denegación del entorno.

Antes de editar se acreditó presupuesto64MiB (60MiB tar binario+4MiB fuentes/
evidencia) con130MiB de margen. Reservas256MiBworkspace/512MiBtmp se verifican
durante gates y empaquetado. Se preservan42e99/86cef/7afd/bd45189,81archivos de
historia/77checkpoints previos,101copias físicas,sets19/20/21recuperados,
21FIRST/21sourcepolicy/21DTAARA/22D05BF,18salidas congeladas y otroscheckouts/refs.
54commits originales faltantes siguen faltantes. Sin limpieza adicional.

Pendientes originales: cuotas globales/perfil/bytes, recursos/cgroups/registro
interactivo/políticas, recuperación operacional, mensajes/retención/writers,
tipos/ABI/locks/transacciones/backup coordinado/migración; resto F05–F13 y
lenguajes/ILE/SRVPGM/RPG/SQL/DSPF/PRTF/aplicación/admin/mantenimiento firmado.
No v2 ni datos reales migrados. No ejecutado ARM64 protegido/root0/UID ajeno real/
BPF/LSM/ZFS/cgroups/full,PG actual,ISO auth/C/jobs/PG/install/persist/reboot,
Oracle y LLVM opcional. GitHub/API/auth/cuotas/fetch/push/PR/CI suspendidos tras
GET PR17 HTTP401 anterior; cuotas desconocidas, PATCH descripción pendiente/no
intentado, último draft/develop. Sin credenciales/compras/acceso/instalación/
contenedores/host/seguridad/Andrex/main/merge/force/tag/release/deploy/Oracle dispatch.
