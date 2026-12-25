# D05BA — Salida durable del CALL batch principal

Requisito original F05 de job logs. Base80b0be230064361e27b22ff6cfe5fb3a86574485,
árbolb42169f3278b1faeaa54a5e5fda3cf344e1422d9,602 entradas. Contrato previo en
evidence/batch-durable-stdout-20261019/CONTRACT.md. Atiende el FAIL real de stdout
descubierto en D05AZ; no se cierra F05 ni se traslada alcance a v2.

## Comportamiento

El único CALL principal de un batch prepara antes del spawn un archivo nativo
privado ligado a número de job y SessionId durable. Se exige Manager/Control
propios, estado Starting, asociación exacta a sesión/UID/perfil/contexto y binding
catalogado, sin intento ya lanzado. En el directorio existente de logs se crea
exclusivo mediante descriptor,0600/NOFOLLOW/NONBLOCK/CLOEXEC/O_APPEND/O_DSYNC,
con fsync de archivo y directorio antes de ejecutar. Colisión o falla no trunca
ni adopta bytes previos y marca la salud del worker fallida antes del efecto.

Stdout/stderr reciben ese descriptor. Lo que el programa escribe/flush al kernel
queda en su root de jobs antes de terminar CALL; no se depende del temporal para
conservarlo tras SIGKILL del daemon. Buffers todavía no escritos por la aplicación
no se convierten en salida durable. Es un stream controlado por el programa,
separado del historial confiable de comandos; no una auditoría antimanipulación.
El hijo conserva el hard RLIMIT_FSIZE8MiB existente y su demás política/identidad.
No obtiene permisos de catálogo/host nuevos ni se hace chown.

Una sola salida por intento: llamadas anidadas e interactivas conservan su ruta
previa de temporales/retornos. El CALL principal devuelve el prefijo128KiB con
truncación explícita como antes. Al completar se publica el log final formateado
y se asienta resultado mediante la lógica existente. No se duplica el stream
cuando una llamada interna devuelve texto al llamador.

DSPJOBLOG conserva el log final cuando existe. Una señal o una interrupción
pueden terminar CALL antes de que éste lea la salida. En esos casos se
consulta además la salida ligada al intento y se muestra una sola vez,
con el resultado registrado. El mensaje final tiene prioridad dentro de
los 256 KiB. Si el resto admite una parte de la salida, se recorta sin
partir caracteres UTF-8 y se indica el recorte. Los datos del programa no
se incorporan a los eventos de comando estructurados ni se escriben en
el historial al consultar. Después de la conciliación se conserva el
diagnóstico original y la vista refleja `InterruptedAcknowledged`.

Si falta el log final, DSPJOBLOG consulta el archivo nativo por
la asociación inmutable existente, sin seguir symlink/FIFO/hardlink ni aceptar
archivo público/ajeno. Devuelve prefijo128KiB, marca truncado y sanea controles
como CALL; el crecimiento vivo es esperado. Muestra estado/resultado registrados:
ACTIVE no es Completed; Interrupted/Acknowledged no inventa salida final ni se
llama “final result not yet recorded” cuando ya hay un resultado conocido.
Legacy sin archivo nativo conserva fallback; cancelación antes del spawn conserva
su explicación sin crear salida. Autoridad propia/*ALL de JOBQ y NSS se mantienen.

No hay schema/protocolo/metadata/ABI/dependencias/lock nuevos. El archivo auxiliar
no se borra/rota/reintenta automáticamente. Retención/cuotas agregadas, backup
coordinado de jobs y logging operacional completo siguen obligatorios y abiertos.

## Verificación

Cuatro unidades nuevas: creación síncrona privada/no-clobber y estado intacto;
sesión/control incorrecto antes del efecto; lectura acotada/saneada sin alterar
bytes; rechazo de symlink/hardlink/mode público. Regresiones CALL existentes pasan.

28 checks nativos con C/CL desde SRC y UID real: conserva los20 de reconciliación,
verifica fd principal y flags/modo/binding, salida visible antes de retornar CALL,
SIGKILL sólo del daemon propio, hijo terminado por PDEATHSIG y recogido por el
harness, bytes/inode visibles al reiniciar y después de ACK explícito sin replay.
Se agregan nested C/CL sin duplicados, un archivo principal por job y200KiB reales
con prefijo/truncación en consulta y bytes restantes conservados dentro del límite.
Flag subreaper sólo del proceso de prueba0/1/0; limpieza sólo de su cwd temporal
cerrado/identificado, salida sintética conservada en evidencia/root del fixture.

FAILs iniciales conservados: unidad tomó referencia de Snapshot después de soltar
mutex (compilación), literal Python/C con comillas (syntax antes de ejecutar) y
fixture esperó RUNNING en vez del label ACTIVE ya existente. La primera ejecución
ya mostraba stdout live; no fue un fallo del sink. Correcciones sin ocultar el
FAIL previo de D05AZ. Core final:1063 Rust (661lib/74clc/9creador),90 Python, formato/build/Clippy y
terminal80x24 PASS; cuatro unidades nuevas dentro del total. Gates/RC/regresiones
y hashes posteriores en VALIDATION.json. RC local PASS; prioridad30 y aging36
checks de regresión pasan con mismos artefactos. No nuevo rerun de native28.

## Límites

Sólo cloud mismo UID/boot con root privado. No power-loss/reinicio físico, full/
ARM64 protegido/cgroups/otra UID/PG/ISO/Oracle ni destinos externos certificados.
No contenedores/instalación/host/seguridad/credenciales/infra/red/GitHub/uploads/
main/tag/release. PostgreSQL vigente, Db2 futuro. Preservar49 archivos/45checkpoints,
bd45189 y reserva256MiB. Continuar restantes originales F05–F13 después del delta.
