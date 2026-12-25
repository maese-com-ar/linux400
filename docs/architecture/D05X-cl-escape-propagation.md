# D05X — Escape CL y propagación entre CALL

Contrato aprobado por Andrés: primero monitor del comando, después monitor del
programa y propagación al llamador si ninguno captura. Reply «Ok» a la propuesta
Sentinel_9427d2e4f40c8191a41c94c4eefe1615, respuesta
Sentinel_61f950e341508191bacc7c912644f247; delegación vigente 2026-10-10.
No autoriza transferencia de ownership ni rename de OUTQ registrada.

## Subconjunto CL C

SNDPGMMSG MSG(texto) MSGTYPE(*ESCAPE) MSGID(CPFxxxx) produce estado CPF del nivel
de llamada actual; MSGID literal exacto CPF con cuatro caracteres alfanuméricos,
normalizado a mayúsculas y distinto de CPF0000. Sin MSGID usa CPF9898. MSG es
obligatorio; MSGTYPE es literal. No admite TOMSGQ, MSGF, KEY, parámetros extra,
destino/nivel suministrado ni variable MSGID. Forma inválida falla CPF0006 antes
de imprimir MSG. La forma válida imprime el mensaje una vez y fija estado,
sin envío durable, respuesta, ACK, borrado o creación de MSGQ.

MONMSG en la sección inicial PGM/DCL, antes del primer statement ejecutable,
declara monitor de programa. MONMSG inmediatamente adyacentes a un statement
ejecutable son monitores de ese comando/statement, incluido CALL. El compilador
agrupa adyacentes dentro del mismo bloque; no comparte monitores entre ramas.
Los de programa se aplican también dentro de IF y bucles. El primer monitor
coincidente en orden de declaración captura; CPF0000 mantiene el comodín
explícito existente. Una coincidencia del comando precede a cualquier monitor
de programa, incluso genérico. Sólo sin coincidencia local se evalúa programa.

Capturar limpia el estado antes de EXEC y continúa después del grupo de
monitores; no repite el comando original. EXEC usa los comandos del modelo CL
actual, sin GOTO/etiquetas ni scope IBM adicional. Un fallo del handler propaga un nuevo CPF a la frontera exterior: no vuelve a
intentar el mismo handler ni recorre sus otros monitores como si el error
original no hubiera sido capturado. En un bloque IF/bucle con monitor exterior,
el error abandona el bloque antes de ese monitor; no ejecuta el resto del cuerpo
ni vuelve a entrar al bucle.
Sin captura no se ejecutan comandos posteriores, condiciones o nuevas
iteraciones. Estos monitores también conservan el tratamiento CPF de errores
de comandos ordinarios; no se reinterpretan errores de transporte como éxito.

LLVM rechaza explícitamente *ESCAPE*/MONMSG, incluida forma sin MSGID. No se
certifica lowering LLVM ni MSGF *ESCAPE/colas propias de programa por este bloque.

## Retorno privado, sin reejecución

Cada ejecutable CL generado termina por l400_finish_program. Ante CPF no cero,
si tiene el descriptor privado heredado de CALL, publica una sola petición
L400RETURNCPF MSGID(CPFxxxx) y retorna fallo. No reconecta ni reintenta. Programa
standalone sin descriptor retorna fallo local; no publica vía socket ordinario.
La petición es control interno del broker, no comando de usuario ni metadata.
Valida versión, único keyword, CPF exacto/no cero; rechaza repetición. Después
de publicar, el broker deniega comandos posteriores de ese ejecutable.

El broker conserva el CPF sólo en esa invocación, espera/reapea el proceso y
devuelve un error tipado con ID y salida observada. CALL devuelve ese CPF exacto
al proceso llamador, que lo evalúa con sus propios monitores. Los niveles
sucesivos publican sólo si no capturan; el nivel exterior presenta fallo exacto
a la sesión. Salida de proceso no cero sin retorno tipado conserva CPF0001.
Cancelación, transporte o fallo de ejecución siguen las barreras existentes;
no inventan entrega confirmada ni replay. El retorno no es durable ni credencial,
no adopta procesos y no modifica sesión, identidad, autoridades o receipts.

Pruebas nuevas: parser de retorno privado adversarial; ejecutables C generados
con precedencia exacta/genérica, fallback y no captura; denegación de formas
escape no soportadas sin efecto. Fixture nativa con UIDs reales prueba dos
niveles CALL, captura por llamador, fallback de programa, precedencia local y
CPF alfanumérico final. Observa un solo LEAF_EFFECT, sin ejecución posterior;
socket ordinario no puede publicar retorno. Datos/objetos sintéticos en Docker
offline descartable; no destinos reales, producción, full o G05 aceptado.

Retención, mensajes/MSGF generales, logs operacionales, R11 y demás F05–F13
permanecen abiertos. La aprobación resuelve precedencia/propagación actual;
no acepta todos los destinos, ámbitos y semántica IBM posibles.

[D05BO](D05BO-msgf-escape.md) extiende después este parcial con escape basado en
MSGF1..3 en el nivel actual: CPF numérico literal, texto autorizado, sin cola ni
receipt. El contrato inline y la precedencia de este documento se conservan;
la exclusión MSGF de la sección inicial describe la base histórica D05X.
