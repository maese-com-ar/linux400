# D05BP — Recuperar biblioteca privada y DTAQ fría

Parcial original F05/F09: el backup físico de una DTAQ ya captura metadata de su
biblioteca, pero hasta D05AY exige que ésta exista y coincida independientemente.
D05BP completa ese circuito cuando falta una biblioteca privada referenciada,
sin convertir un componente en SAVLIB ni inventar objetos que no se capturaron.

```
l400-dtaq-backup restore --root ROOT --input ARCHIVO --sha256 SHA --restore-library
```

La opción es explícita y sólo de restore. El API Rust equivalente es
`dtaq::backup::restore_with_library`. Sin opción permanece el requisito de
biblioteca existente exacta. Si ya existe, también con opción debe coincidir por
UID/GID/modo/xattrs; no se adopta ni reemplaza. La DTAQ siempre debe faltar.
No se reconstruyen QSYS/QTEMP; una QSYS existente sigue siendo dependencia
independiente. Para biblioteca faltante se exige modo0700, UID/GID físicos del
operador, sólo atributos user.l400, IDs durables de32hex minúsculos y distintos,
autoridades canónicas/proyección vigente y *ALL del operador. Se conserva el
mismo dominio NSS/UID/GID/boot y plataforma del componente, sin remapeo o chown.

La revisión acotada del catálogo rechaza ambos IDs si aparecen en otro nombre,
biblioteca o tipo. No sigue enlaces y falla cerrado ante carriers inseguros o
más de8192entradas. El destino raíz es privado y el runtime debe estar detenido;
se retiene su lease exclusivo. Recovery pendiente se rechaza sin repararlo, también en capture y restore con
biblioteca existente y sin opción; no se exporta o publica sobre un journal pendiente.

Se importa y valida el formato DTAQ1 existente con el mismo decoder/CRC/sled,
orden binario, capacidades y contador físico. Una biblioteca temporal privada
contiene solamente la cola seleccionada. Antes de publicación se revalidan el
inventario físico, el único hijo, atributos, FDs y sus nombres, dominio actual,
raíz y ausencia de recovery/IDs en conflicto. Una sola renameat2 NOREPLACE de
la biblioteca publica cola y envoltorio juntos; sincroniza cola/biblioteca/raíz.
No se copian archivos fuente, PGM, otras colas o áreas de datos del origen.

Una falla en la última frontera conserva staging para inspección, incluso si
contiene un hijo inesperado o se reemplazó el nombre temporal. No se borra ni
adopta material inesperado, ni se reintenta automáticamente. Si el rename ya se
confirmó y falla fsync de raíz, informa publicación con sincronización incierta
y conserva el destino completo. La garantía es cooperativa con leases y raíz
privada, sin certificar hostiles con el mismo UID ni cortes físicos/powerloss.
No hay recuperación automática de staging huérfano tras muerte del proceso.

No cambian formato DTAQ1, metadata CMD83, policy2.6, API C ni backends. No se
agrega un ejecutable o tipo de objeto. Otros componentes, transacciones de
aplicación, coordinación FS/PG/jobs/mensajes/spool y migración general siguen
pendientes. DTAARA backup fue revisado como otro candidato; no se implementa ni
se declara cubierto por este incremento.

La fixture nativa usa servicio/CLI/C/CL reales con UID propio y datos sintéticos:
FIFO/keyed/cola vaciada con allocator alto, bibliotecas ausentes/existentes,
metadatos/IDs/autoridad/catálogos negativos, consumo binario de programas y
reinicio de daemon. No se acredita UID ajeno, hardware ARM64 protegido, full,
PostgreSQL actual, Oracle, ISO, instalación, reinicio físico ni aceptación real.

Verificación local21/10/2026:PASS1215Rust/125Python/fmt/build/Clippy/terminal;
cuatro tests Rust nuevos,con cinco fallos sintéticos en la frontera (intruso,
físico alterado,destino ocupado,pending y nombre staging reemplazado).
44checks nativos y216regresiones:47DTAQbackup/75bytecapacity(incl C/CL/COBOL)/
52restoreMSGFLIB/42escapeMSGF. RC compuesto9.772sPASS,reutilizando core actual
con304entradas verificadas y ejecutando Rustdocs yfunciones restantes.
La fixture nativa descubrió un fallo real del escaneo de identidades: abría los
directorios del catálogo como archivos. Se corrigió el tipo de apertura y se
extendió la unidad positiva a una raíz poblada. Fallos de fixtures conservados:
préstamo Rust en mutación de test,paréntesis Python,marcador sintético requerido
y consulta keyed sin selección. Gates finales PASS;no fallos atribuidos a cuota.
Cierre externo registra25nativos recuperados por SHA/modos y fuente por bundle
incremental/fullae4 con Git/fsck/blobs/modos/35tests desde checkout restaurado.
No nuevo raw intermedio;las bases,cadenas ypruebas anteriores se conservan.

La primera selección heredada de23artefactos omitía CLI DTAQ y su probe. La
prueba desde restauración lo detectó antes de arrancar runtime. Se conservaron
archivo/log/prueba originales y se agregaron esos2archivos en un suplemento
incremental requerido;25en total, sin volver a copiar/comprimir los23. Restore
completo requiere fullBH+ZIP23+ZIP2, ambos incrementos fijados por SHA. La suite
se reejecuta desde la composición restaurada; no se cuentan checks duplicados.
