# D07CQ — calificación privada native-musl de componentes

Autorización de Andrés `Sentinel_87b34768ce448191ae3ab37b68c3670e`,24/10/2026
00:05:15UTC,para la propuesta agrupada publicada en `8d4ba168`. Se completó en
el mismo Cloud,sin red en Cargo/tests,un job y hasta2GiB adicionales en `/tmp`.
El [recibo reproducible](../plan/native-musl-qualification-20261024.json) contiene
argv,hashes,fuentes exactas de los lanzadores/fixtures y límites.

## Resultado técnico comprobado

Rust1.99.1 **host x86_64-unknown-linux-musl**,Cargo y rust-lld oficiales usan el
loader/runtime privados ya verificados;no se sustituyen por GNU. Metadata con
stdlib,enlace self-contained,smoke main y3tests propios PASS. Los siete manifests
independientes pasan check/test de biblioteca;33targets de pruebas de API en
proceso se revisaron y seleccionaron individualmente. No se ejecuta el workspace,
los ejemplos nativos instalados ni tests CLI/subprocesos/entry.

| Componente | Pruebas finales PASS |
| --- | ---: |
| format_file |23|
| prtf_compiler |36|
| dspf_compiler |52|
| format_bindings |45|
| rpg_frontend |105|
| sql_session |57|
| source_tools |66|
| Fixtures propios std |3|
| Total sin duplicar rondas preliminares |387|

0fallos finales/0ignorados. Los harnesses con0tests no cuentan como pruebas.
42ejecutables propios se inspeccionaron antes de ejecutarse:ELF64x86_64 estáticos,
sin interpreter/NEEDED GNU. Cuatro macros compiladas son DSOs musl dinámicas y se
usaron en el compilador. Se verificaron SHA256 de70 `.crate` cacheados contra
Cargo.lock y3756archivos extraídos coincidentes;ningún archivo faltante ni nuevo
download.19targets especiales revisados incluyen opcionales no ejecutados;no se
afirma ejecutar todos. El host base sigue GNU/Linux;no es aceptación de Alpine.

## Fallos encontrados y correcciones

1. La receta `linker-flavor=gnu-lld` exige una opción inestable en este Rust estable.
   Se usa la grafía estable `ld.lld`,mismo linker,sin `-Z` ni bootstrap.
2. Una macro no encontraba `-lgcc_s`. Se añadió únicamente un alias privado
   `libgcc_s.so` hacia la biblioteca musl ya verificada y rutas privadas del linker.
3. El compilador terminó con SIGSEGV al usar rustversion desde castaway. Las macros
   producidas sólo necesitaban libgcc_s:el orden de búsqueda elegía libc.a del
   sysroot antes de libc compartida privada. Se anteponen los `-L` privados;las
   macros ahora necesitan libc.musl y libgcc_s y el chequeo/pruebas pasa. La causa
   interna del compilador no se depuró:la interferencia de libc estática es una
   inferencia respaldada por ELF y el antes/después,no una traza interna.

Se conservaron logs/hashes/ELF de fallos ordinarios. Se retiraron sólo3DSOs propios
regenerables para reconstruirlos,con comandos terminados y lock exclusivo. No se
enviaron señales ni se ejecutó un ensayo de recuperación;F09 no participó.
No cambió ninguna dependencia,biblioteca del host,credencial,permiso global o
configuración del sistema. Los154archivos originales y2links siguen verificables.

Máximo observado entre comandos:803565568bytes(766.34MiB),no muestreo continuo ni
límite de memoria/cgroup. Workspace creció menos de32MiB y se conservaron reservas
512MiB/tmp y256MiB/workspace. Se conservan pruebas/hashes y lanzadores pequeños;
sólo targets/binarios propios regenerables se retiran al cierre verificado.

## Lo que este resultado no acepta

SQL usa interfaces/driver sintéticos,no PostgreSQL/Db2 real. DDS/archivos/source
views son modelos y render en proceso,no catálogo persistente,terminal o spool
instalado. No C/GnuCOBOL nuevos,XML,rootfs/ARM64/full/ISO o release calificados.
Los387 no se suman a históricos GNU ni convierten R01–R15/F05–F13 en cerrados.

F09 y sus cinco archivos/ensayos/equivalentes siguen denegados/excluidos. No worker
instalado,publicación de objetos,CALL/*PGM instalado,audit/history interactivos,
instalación/activación administrativa o lecturas denegadas. SLS/TIMI excluidos;
Code for IBM i/TN5250 futuros. Db2 y aceptación integrada siguen pendientes.
Se puede reutilizar el soporte privado dentro del grupo aprobado;la construcción
completa/release/runtime no fue habilitada por esta aprobación. Sin merge,tags,
Actions,despliegue,Andrex o nuevos backups.
