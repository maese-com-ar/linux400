# D05BJ — Catálogo y autoridad de comandos MSGF

Base local20/10/2026 `01a979edfca58272f2e3878b622345e494689359`, tree
`cb7e1fa39c0bb4385b1f0cd66c0bc7f06327850d`,705archivos limpio. R04/F04 requiere
contrato/catálogo único y R06/F05 políticas de mensajes. D07AG ya aplicaba el
control a comandos fuente; las familias legadas seguían parciales. El baseline
nuevo aceptó CRTMSGF/ADDMSGD/DSPMSGD con sus CMD de schema81, aunque el actual era82.

## Política implementada

Antes del dispatch de esos tres comandos, el servicio exige identidad NSS vigente,
QSYS real con tipo LIB/*USE y definición CMD actual/*USE, mediante el guard ya
existente. Se verifican schema82, texto, parámetros, autoridad declarada, estado,
identidad, carrier regular de un link y estabilidad por FD. No se adopta/repara
un CMD ausente, viejo, corrupto, enlazado o cambiado durante la lectura.

El permiso USE del CMD autoriza invocar; la autoridad del archivo/biblioteca sigue
independiente: ADDMSGD exige CHANGE del MSGF y CRTMSGF CHANGE de biblioteca,
DSPMSGD USE del MSGF. Las etiquetas de autoridad del catálogo no conceden permisos
sobre objetos. Un catálogo instalado obsoleto debe revisarse/actualizarse por el
procedimiento explícito correspondiente; este incremento no migra un root real.

Runtime, CLI/alias y C/CL compilados pasan por el mismo control en cada llamada.
No se cambia parser, defaults, catálogo82, MSGF1..3, mensajes9, tipos/policy2.6/CABI,
Cargo.lock o dependencias. SNDPGMMSG y otras familias CMD conservan sus contratos;
no se declara uniforme toda la política pendiente. El código de producción añade
el guard en el dispatch; el test mutante prepara el journal como el startup real.

## Pruebas y recuperación

- PASS1189Rust: una unidad nueva prueba rechazo previo al efecto y aceptación
  posterior a restaurar explícitamente el fixture CMD. PASS125Python, build/fmt/
  Clippy estricto y terminal.
- PASS57checks nuevos: tres comandos, esquema/metadata/ID/ausencia corruptos,
  exclusión/USE sintéticos, symlink/hardlink/FIFO/directorio/missing, QSYS
  ilegítimo/simbólico/revocado, derechos independientes de objeto/biblioteca,
  CLI minúscula, alias, CL precompilado, C ABI y reinicio sin adopción.
- PASS255regresiones: MSGF lifecycle61, fuente/política54, DTAARA79, severidad32,
  backup de mensajes29. RC local45.828sPASS; eBPF sin linker y QEMU install se
  registran no ejecutados, sin equivalencia a ISO/ARM64/full/PG/Oracle.
- 22artefactos congelados/postRC y restore independiente desde ZIP incremental
  de53732814bytes, SHA `e5dc57f9fc4eea7b7f3951f5f81b37d5acc0c7d592f82154982a86bb12d8f550`.
  Requiere full D05BH retenido SHA
  `7886539d86ec29304ed0bb46a716049bf78b0df601015431f9f78afd3e780d3b`.
  Todos22cambiaron,0reutilizados: no ahorro de payload atribuido. Selección exacta
  evita copiar261058644bytes raw intermedios. Fuente exige fullbase inmutable,
  delta nuevo, restore fresco/fsck y cada blob/modo/SHA comprobado en el cierre.

El primer gate falló sólo en el setup de la unidad nueva: el fixture anterior era
readonly y no inicializaba staging/journal para CRTMSGF. Se agregó el recovery
real al fixture, con aserciones originales y diagnóstico conservados; no cambio
adicional de producción. Gate final completo sin controles omitidos, logs previos
retenidos en `evidence/message-file-command-policy-20261020` del workspace Cloud.

## Limpieza autorizada antes de editar

Se recuperó el margen solicitado mediante14metadata rmeta de rustix1.1.5,
jiff0.2.38 ylibc0.2.190 del target antiguo. Se verificaron crate checksum/todas las
fuentes publicadas, regeneración offline y recuperación exacta previa. Leases
exclusivos por FD readonly y flock Cargo acreditaron ausencia de uso; se retiraron
sólo rutas/identidades del manifiesto, con journal.60506112bytes asignados,
60493824bytes realmente liberados. Archivo exacto retenido8901756bytes, SHA
`b423caa8869422debba95c2c373a4eced941354b1549cf8523636ad3138d5612`.
El margen workspace ganó aproximadamente49MiB netos, descontando archivo/evidencia.

También se retiraron44archivos de dos restores temporales duplicados de validación
275c, bajo leases, conservando sus logs/proofs, el full BH y su copia raw canónica;
521920512bytes recuperados en/tmp. Se descartaron31nuevas copias redundantes del
staging/recovery de esa compacción después de verificar el archivo conservado,
no evidencia única. Sus rutas de restore históricas ya no son copias activas;
la reconstrucción usa los archivos SHA verificados. Quedaron directorios vacíos.
No se borraron código, historia, bases/deltas, datos de usuario ni backups necesarios.
No se inspeccionaron procesos por /proc ni se eludieron restricciones. Sin cambios
de permisos/host/NSS/credenciales/acceso ni limpieza global.

Antes de fuentes se acreditaron80MiB:64workspace (56binario+4delta+4aux) ybuffer16;
reservas256MiBworkspace/512MiBtmp. Tmp448build+260restore+192source+32fixturesMiB,
sin raw staging.98archivos previos protegidos más incremento nativo actual,
01a/275c/5aaf/86cef/bd451, otras fuentes/índices/refs,18salidas congeladas y copias
canónicas previas preservados;54commits históricos no disponibles siguen iguales.

F05–F13 siguen parciales: recursos/registry/cgroups, políticas restantes, retención/
writers, cuotas globales/perfil/físicas, ABI/tipos/locks/transacciones/migración/
backups coordinados, lenguajes/ILE/SRVPGM/RPG/SQL/DSPF/PRTF/admin/mantenimiento e
instalación. Sin v2 ni aceptación ARM64 protegido/root0/foreignUID/full/PG actual/
ISO/Oracle/LLVM. GitHub/API/cuotas/auth/fetch/push/PR/CI suspendidos por401; cuotas
desconocidas y PATCH PR17 pendiente/no intentado. Último draft/develop verificado,
sin main/merge/force/tag/release/deploy. Todo en este mismo Codex Cloud, sin Andrex.
