# Contraste del backlog original —2026-10-18

Continuación posterior: [D05AN](../architecture/D05AN-runtime-priority.md)
implementa RUNPTY acotado de clase y verifica JOBPTY/FIFO/holds nativos. Las filas
inferiores describen su base histórica; aging y recursos agregados siguen abiertos.

Base verificada: e0f4dd8e289414d7364579fde5e0d51195d9c5c3. Se contrastaron el
maestro R01–R15/F05–F13, PROJECT y los contratos D04/D05/D07 con el código;
existencia de un comando o una prueba Cloud no equivale a aceptación instalada.
Este inventario no posterga obligaciones originales ni incorpora ampliaciones v2.

| Requisito | Implementado y reutilizable | Brecha original real | Naturaleza del pendiente/bloqueo |
| --- | --- | --- | --- |
| R01/R04/R12 | Sign-on, consola, gramática compartida, comandos/monitores; terminales80/132 y SSH en fixtures | Ayuda/administración integradas, procedimientos por rol y operación instalada | Desarrollo Cloud parcial viable; faltan circuitos operativos y calificación instalada/QA independiente |
| R02/R03 | Catálogo, bibliotecas/QTEMP, ownership, grants y peer real; guard de namespace | Lifecycle general de perfiles, autoridades especiales y enforcement/full instalado | No cambiar seguridad/NSS/mapas; matriz positiva PG entre namespaces con mapa1000 0 1 bloqueada. Un fixture con todos los peers en un namespace no la sustituye |
| R05/F05 | Scheduler durable, JOBPTY, presupuestos de admisión, JOBD/CLS, routing, calendarios y observación | RUNPTY/aging, recursos/cgroups efectivos, registry/logs y reconciliación operacionales | Desarrollo local aún posible; enforcement requiere delegación/perfil/plataforma apropiados. Reservar AS no mide RSS ni certifica cgroups |
| R06/F05 | Mensajes/inquiries/receipts, áreas CHAR/LGL/DEC y DTAQ FIFO/keyed; espera binaria cooperativa | Escape/selecciones generales, retención operacional, ABI general, otros backends, cuotas y migración/backups | Retención/recovery necesitan política explícita; texto/keyed legado no queda certificado por el modo binario |
| R07/F06 | PF/LF/SQL compartidos, miembros, locks, tipos exactos, DDS, DSPFD/DSPFFD/DSPDBR, integridad y receivers sellados | JRN/JRNRCV operacionales, vínculo activo/rotación/replay/recovery y migración completas | Implementación pendiente; no convertir secuencias o receivers sellados en un checkpoint/replay inventado |
| R08/R09/F07 | Fuentes/compilación catalogadas, C/CL/GnuCOBOL y CALL con contexto/cursores/transacción | CL tipado completo, RPG, SQL embebido, módulos/SRVPGM/binding, ABI por referencia, depuración/listados IBM (listado retenido Linux/400: D07C) | Frontend/ABI/subconjunto de esos circuitos por especificar; no instalar LLVM ni otro compilador. Fallo numérico CL ya reproducible con backend C disponible |
| R10/R11 | Spool/OUTQ y writers sintéticos autenticados | DDS DSPF/PRTF, formatos por programa, paginación/totales, destinos reales y retención | Faltan ABI de pantalla/reporte y contratos de destino/retención. Capturar stdout o una TUI fija no cumple esos requisitos |
| R13/R14 | Backup lógico PG del mismo dominio vivo, restore en destino vacío y checksum/provenance | Save/restore coordinado FS/servicios/DB, otra máquina, PTF firmado y rescate integrados | Quiesce/checkpoint y remapeo necesitan diseño explícito; no ampliar dominios/credenciales ni confundir checksum con firma de confianza |
| R15/F10–F13 | Scripts/rootfs/preflight y chequeo nativo C/GnuCOBOL; perfiles parciales | ISO con autenticación/C/batch/PG, instalación/persistencia/reboot, ARM64 protegido y aceptación independiente | apk ausente en entorno calificado; Alpine/musl/metadata estable sin calificar. Sign-on previo no certifica el circuito; no alterar host ni fingir hardware/enforcement |

La corrección elegida es R09/F07: condiciones numéricas CL ya admitidas que
toman una rama incorrecta. El backend usa atof para orden y strcmp para igualdad.
Dos binarios de la base fallaron con9007199254740992.03 frente a9007199254740992.02,
y1.00 frente a1. Es un defecto del circuito existente, no una nueva sentencia
aritmética ni una preferencia de presentación. Ver [D07B](../architecture/D07B-cl-numeric-conditions.md).

No se priorizan como obligaciones el retoque visual sin circuito, repetir suites
históricas sin cambios, ni HA/LPAR, compatibilidad binaria IBM, EBCDIC/SNA general
o5250 estricto. No reemplazan recuperación de un nodo, operación, lenguajes y
aceptación que sí son originales. Ningún gate cambia de estado por este inventario.

El próximo incremento debe elegir otro circuito verificable con contrato suficiente;
si falta, registrar la decisión/bloqueo concreto en vez de fabricar equivalencia.

Siguiente circuito R08/F07: [D07C](../architecture/D07C-compiler-listings.md)
propone e implementa listados de compilación retenidos sobre el spool existente,
con fuente/diagnósticos y resultado independiente de publicación. El requisito
de recompilar CL para D07B queda incluido en su regresión de servicio. Es una
porción verificable, sin declarar completos lenguajes o listados IBM.

R08/F07, continuación D07D: selección de headers C/copybooks COBOL desde miembros
SRC con snapshots autorizados y fingerprints históricos. Se ejecutan cambios
reales de header/COPY y reconstrucción explícita, sin declarar cerrados grafo
completo, debug/binding/ABI o sandbox del compilador. JOBPTY ya estaba
implementado; RUNPTY/aging no se sustituyen por esta mejora de toolchain.
R06/F05 y R09/F07, continuación2026-10-19: [D05AM](../architecture/D05AM-cl-decimal-receipt.md)
implementa RTVDTAARA hacia CL local *DEC con descriptores idénticos, lectura
completa y rechazo sin valor stale. Es una porción de tipos CL; DCL/CHGVAR,
parámetros/referencias y ABI general permanecen pendientes. PostgreSQL/DDS110
PASS en RAM levanta el bloqueo anterior para esos casos funcionales y caída
del postmaster; no acredita durabilidad en disco ni la matriz entre namespaces.
La decisión [D04D](../architecture/D04D-db2-optional.md) mantiene PostgreSQL;
Db2 Community queda como posibilidad opcional fuera del backlog obligatorio.

R09/F07, continuación D07E: se reproducen y corrigen autocopia corrupta y
truncamiento silencioso de asignaciones/argumentos CL. La comprobación usa la
capacidad real del almacenamiento C y CPF0006 antes de copiar; no equivale a
LEN/tipos generales ni ABI por referencia. Es otro defecto verificable del
circuito existente, con pruebas locales sin contenedor PostgreSQL. RUNPTY/aging,
recursos y retención siguen pendientes de contrato/calificación propios.

R09/F07, continuación D07F: se reproduce y corrige la pérdida de argumentos
al aplicar DCL. Los suministrados conservan sus bytes, incluidos vacíos; los
ausentes mantienen los defaults anteriores. Firmas ambiguas ya no desplazan
la asociación de posiciones. No cierra tipos generales, coerción/referencias
o ABI completa; es otra corrección del contrato CALL existente sin contenedor.

R04/R09/F07, continuación D07G: el requisito explícito de diagnóstico de
elementos no soportados se aplica a operadores relacionales. Se reproducen
ramas/bucles alterados por el fallback falso y &EQ interpretado como EQ estático.
El parser rechaza esos casos con CPF0006/ubicación antes de artefactos; aliases
conocidos y programa previo tras recompilación fallida quedan verificados.
No se añaden operadores, expresiones compuestas ni ampliaciones v2.

Revisión estática de continuidad: [inventario CL/ABI](cl-abi-static-review-20261019.md)
contrasta declaraciones, expresiones, firmas, buffers, llamadas, registros,
lenguajes, módulos, herramientas y plataformas. D07H cierra sólo el target
DCL/CHGVAR ya definido. Tipos/LEN/aritmética y ABI por referencia requieren
contrato técnico; el inventario propone el siguiente paso sin inventar esas reglas.
