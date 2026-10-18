# D07C — Listados de compilación retenidos (R08/F07)

## Decisiones de diseño

Contrato conservador Linux/400, versión inicial del listado1 y metadata61.
Resuelve conservar fuente y diagnósticos de la compilación catalogada existente.
No representa formato de listado IBM, debugger, dependencia incremental, RPG,
SQL embebido, módulos o PRTF. No introduce un nuevo objeto ni cambia el formato
persistente del spool. D07/F07 continúan abiertos.

CRTPGM, CRTCLPGM y CRTCBLPGM admiten OUTPUT(*NONE|*PRINT), por defecto *NONE.
*PRINT exige OUTQ(LIB/OUTQ) explícita; OUTQ con *NONE se rechaza. No hay destino
implícito, selección de ruta, owner o writer. Ejemplo con cola ya catalogada:

```text
CRTCLPGM PGM(QGPL/CALC) SRCFILE(QGPL/SOURCES) SRCMBR(CALC) REPLACE(*YES) OUTPUT(*PRINT) OUTQ(QUSRSYS/QPRINT)
WRKSPLF OUTQ(QUSRSYS/QPRINT)
DSPSPLF SPLF(123)
```

El listado siempre nace HELD, incluso si la cola es READY. No activa escritores,
imprime, exporta ni deduce retención de atributos existentes. Los controles de
lectura/cancelación/liberación conservan las autoridades del spool: productor
actual con USE para lectura, otro productor requiere ALL actual de la cola,
y USE sobre biblioteca. Crear/renombrar colas y los writers conservan sus
restricciones anteriores; este incremento usa una cola existente, como QPRINT.

El listado es inmutable y describe el resultado del compilador, **no acredita
la publicación del *PGM**. COMPILER_RESULT=ARTIFACT_READY significa que el worker
terminó y el daemon validó el ELF; ERROR cubre fallos de compilación, lanzamiento,
timeout o validación del artefacto. ARTIFACT_SHA256 corresponde a los bytes del
worker validado. PROGRAM_PUBLICATION=NOT_CERTIFIED es explícito en todos los
listados. Sólo la respuesta exitosa del comando confirma publicación completada;
si la respuesta se pierde, inspeccionar el objeto/manifiesto antes de repetir.
No se inventa atomicidad entre catálogo y spool ni exactamente una ejecución.

## Implementación

Se reutiliza Store/Actor/QueueRef del spool privado del servicio, con lease,
checksum y persistencia existentes. El daemon deriva UID/perfil/sesión/job del
llamador, sin valores suministrables. Antes de ejecutar el worker verifica
CHANGE de OUTQ, USE de biblioteca, tipo, vínculo simple e identidad del objeto,
y abre/verifica el store. La admisión vuelve a verificar la cola y su ID. Todo
ocurre bajo el guard de escritura del catálogo ya utilizado por la compilación;
no se adquiere otra vez ese guard dentro del spool.

Tras ejecutar y validar el worker, se admite el listado antes de intentar
publicar el programa. Si el compilador falla, se conserva su resultado ERROR y
se devuelve error con SPLF. Si falla la admisión, no se intenta publicar; un
fallo de persistencia puede tener resultado incierto para el listado. No hay
reserva de capacidad anticipada: un spool lleno puede rechazar después del
trabajo del compilador, antes de publicar. No se reabre un Store envenenado.
Si falla/cancela después de admitir, el listado permanece y tampoco certifica
publicación. Una cancelación observada antes de admitir no promete listado.

Contenido UTF-8 de menos de65536bytes: versión, comando, programa/fuente,
formato, longitud y SHA256 de la fuente completa, resultado y hash del artefacto,
preview de fuente hasta24KiB y diagnósticos hasta36KiB. Cada sección se trunca
en frontera UTF-8 con marcador visible; controles salvo LF/TAB se sustituyen.
El worker mantiene su límite diagnóstico previo de128KiB; el listado puede ser
más corto. El hash identifica toda la fuente leída bajo el guard, incluso si
la vista se trunca. La fuente/diagnóstico sigue siendo contenido del usuario,
no un certificado ni un protocolo para inferir publicación o confianza.

El almacenamiento continúa en .spool privado0700, snapshot0600. No se copian
listados al directorio *PGM ni al host. El mismo store sostiene consulta,
autoridades, reinicio e historial de OUTQ existentes. Una petición nueva usa
clave aleatoria privada de128bits; no se introduce deduplicación de peticiones
ni retry automático. DLTSPLF conserva su cancelación lógica; no elimina bytes ni
recupera capacidad. Retención/GC operacional y reserva de capacidad siguen pendientes. OUTPUT omitido conserva el circuito previo sin listado.

## Validación e integración

`scripts/test/test_service_compilation.py` extiende el fixture existente:
C/CL/COBOL reales, listados de éxito/error, hash de fuente/artefacto, HELD,
identidad del productor, parámetros inválidos, persistencia después de reiniciar
y fallo real de escritura en .spool del fixture por UID no root. Ese fallo debe
impedir la publicación. Las unidades verifican límites UTF-8/control, hash de
fuente completa y revocación/ID de cola/lectura privada. Las identidades de las
unidades son sintéticas; la suite de spool usa peers Unix reales separados.
Ninguna equivale a la matriz positiva host→Docker PostgreSQL bloqueada.

**Requisito de integración:** recompilar desde SRC los *PGM CL afectados por
D07B después de actualizar clc. Cambiar únicamente el ejecutable del compilador
no modifica código ya generado. El fixture actualiza un miembro CL, reemplaza
su *PGM con CRTCLPGM REPLACE(*YES) y OUTPUT(*PRINT), verifica hash diferente,
CALL en el job del llamador y efecto observable en área LGL. Comprueba
9007199254740992.03 >9007199254740992.02 y1.00 =1; repite CALL después de reiniciar.
No corrige valores ya truncados por DCL/CHGVAR ni acredita ABI numérica general.
Los600 casos Decimal de D07B se conservan como evidencia anterior, sin sumarlos
como una nueva corrida de este incremento.

Reproducción offline con binarios del árbol actual y GnuCOBOL ya disponible:

```sh
python3 scripts/test/test_service_compilation.py --bin-dir target/debug --toolchain-bin-dir target/debug --cobol-toolchain-root /ruta/sysroot --evidence /tmp/compilacion.json
python3 scripts/test/test_authenticated_spool.py --bin-dir target/debug --evidence /tmp/spool.json --writers --queue-rename --operator-ui --continuous --job-definitions --batch-identities --batch-lifecycle
```

No instala herramientas ni califica Alpine/musl/ISO, impresión real, ARM64
protegido o enforcement. Evidencia fechada y resultados finales en resume.md y
`evidence/compiler-listings-20261018/VALIDATION.json` del checkpoint local.

D07D añade fingerprints opcionales de inputs SRC declarados al listado, hasta2048bytes adicionales, conservando su límite total64KiB y la distinción entre compilación/publicación.
