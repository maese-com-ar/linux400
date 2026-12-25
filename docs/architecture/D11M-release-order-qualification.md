# D11M — Matriz nativa release de pedidos, 22/10/2026

El ensayo con PostgreSQL 19, el nuevo protocolo de cortes y las pruebas
de reapertura se documentan en [D11P](D11P-postgresql19.md).

Base firmada7c50aacc33b59a22902d334459935064f621b3c2 conservada. Negocio exacto
D11I d143528973012e5032fa7efadff608aa9574fe3c; sin cambios productivos, de ABI,
manifests/locks, seguridad, credenciales, permisos o servicios del host. D11F
6673044 y todos los intentos anteriores permanecen preservados. No push/merge/tag.

## Resultado nativo completo del mismo fixture

release-native1 ejecutó el wrapper original sin recortes ni instrumentación:
PASS102,135s,62 controles del wrapper;32 controles lifecycle y49 comprobaciones
del probe inicial, sin sumarlos como casos independientes. C/CL/PostgreSQL18.6
real, perfil Cargo release normal, UID/GID1000, bibliotecas nuevas ORDAPP/ORDPROBE.
No instalación/migración de una biblioteca operativa ni aceptación ISO/full.

- 11 carreras PASS: create, edit, edit-cancel, edit-close, cancel-twice,
 close-twice, opposite, receipt, scarcity, customer y article.
- 18 cortes PASS: create/edit pedido, alta/edición cliente y artículo, recepción,
 cancelación y cierre;9BEFORE y9AFTER. Cada worker propio fue observado actual,
 revalidado antes de ENDJOB y terminó Ended/Signal(9), control confirmado y sin
 ack de aplicación. BEFORE observó XID activo y conserva snapshot previo;
 AFTER observó COMMIT retornado/XID0 y conserva efecto completo. No corte en
 vuelo, ack de transporte perdido, pérdida de potencia o rollback automático.
- Tres reaperturas PASS de la cadena íntegra: orderly, runtime crash y database
 crash. Peers SO_PEERCRED710268→711786→711800→712092, UID/GID constantes. Cada PID
 es nuevo respecto de toda la historia. Ocho PF/IDs,12 objetos de probe,40 jobs,
 contexto durable y40 logs se comparan exactamente con el snapshot anterior,
 además de revalidar los11/18 casos y toda la cadena del oráculo de negocio.

Primer par nativo710744/710803, backends199/200 y blocker propio201: grafo
199→201 y200→199. Se exige grafo cerrado hacia el lock propio, dos procesos
Running/CURRENT, identidades distintas, consumo único de las liberaciones y
efecto exacto de stock/movimientos/recibos. READY solo no cuenta como carrera.
Los11 arranques medidos quedaron entre0,0134 y0,0807s. Startup8/poll50ms,
WAIT10/job30/SQL/locks/contención1,5s y MAXACT2 del laboratorio siguen intactos.

## Diagnóstico del arranque debug y candidato usado

ready-native1 falló con READY2 a8,039s, correctamente rechazado por tardío.
ready-native2 falló con READY0 y ambos Starting; los hilos consumieron8,46/9,41s
de CPU de usuario, sin major faults, antes del PID nativo. Ambos pasaron32
controles lifecycle. No se envió GO/control ni se reintentaron esos jobs.

startup-diagnostic3 pasó create y reprodujo edit3/4 Starting/READY0. Un único
attach GDB al runtime propio no se ejecutó: ptrace: Inappropriate ioctl for device.
No se reintentó ni cambió seguridad. No hay aprobación técnica pendiente para ese
attach: se abandonó esa acción y se continuó con diagnóstico del propio código.

Un runtime temporal añadió marcas de tiempo sin omitir checks ni cambiar su orden.
Parche/original/binario/log conservados; call.rs fue restaurado byte por byte
(SHA2568bacb7e5a6b94d608eb88b1b9793246143ff306d77e598a74eec7f4cc924c199).
El diagnóstico se detuvo deliberadamente tras create/edit: no es calificación.
El coste previo al spawn se concentró en verificar el checksum del ELF:1,3–5,8s
frente a milisegundos de binding/autoridades/sellado/spawn. Los PGM debug medidos
pesaban unos85MB. No se aisló la causa de toda la variabilidad de coste.

Se construyó userspace release normal, locked/offline, workspace sin eBPF,
lib/bins/examples, jobs1: PASS396,785s. Biblioteca~49MiB frente a~168MiB debug;
runtime8,1MiB.14 archivos congelados en release-sdk; el probe verifica siete
artefactos en cada fase. Hashes/modos idénticos después de integración. Se conservó
el SDK debug y se reconstruyó userspace debug original sin marcas: PASS29,291s.

La calificación nueva corresponde a estos artefactos release exactos. El fallo de
startup8s con artefactos debug queda registrado; no se presenta como corregido
para debug ni se aumentan límites para aceptarlo. Sin cambios de Cargo/perfiles.

## Gates y evidencia

PASS Clippy l400/TUI all-targets38,945s;338 pruebas Python/C offline2,124s;
formato/stubs/AST/diff y PTY real; auditoría oficial8,436s (Rust estable1.99.1,
excepción LLVM opcional conservada). RC all PASS166,363s:1303Rust, DDS/smokes,
backup/restore/metadata y eBPF sólo compilado. Userspace smoke usa target/release;
QEMU/install omitidos. No carga BPF ni aceptación full por compilarlo.

output/d11m-13t0nqhp contiene todos los intentos nuevos, recibos, manifests,
release-native1 y sus cuatro reportes faults, SDKs y diagnósticos. Respaldo/runner
y startup-diagnosis-partial.json en el punto D11B/integration-9b20aaf/
d11m-20261022T-ready-native. Bundles y evidencias D11F–L intactos.

F05–F13 y §8/A04 siguen parciales: faltan búsqueda LF/pantallas RPG/DSPF/subfiles,
COBOL/PRTF del nuevo modelo y checkpoint/recovery global coordinado, entre otros
pendientes del mapa. La aceptación instalada/ISO/IPL/ARM64/full/BPF/ZFS/cgroups/
multiUID/Oracle/powerloss no se acredita por estas pruebas. No iniciar esos
incrementos antes de revisión de este checkpoint coherente. Sin publicación.

Franja liberada y verificada22/10/2026 a las10:46:57UTC: cero procesos pesados
propios y cero contenedores runtime-database-test. Nada ajeno detenido. Sólo
cierre documental/commit/bundle/archivo ligeros después de esa verificación.
El checkpoint externo D11M-checkpoint.json registra commit, hashes y recuperación.
