# D05BB — Severidad explícita de mensajes durables

Añade el subconjunto de severidad numérica pendiente de F05. SEV es entero0..99,
default0 según contrato local; nunca se deduce de CPF, texto ni MSGTYPE. Soporta
los mensajes durables *INQ/*INFO/*DIAG existentes. No clasifica eventos del sistema,
errores CPF/job logs ni escape CL; logging/seguridad operacionales integrales
siguen pendientes. No hay automatismo, escalation, filtro SEV ni retención por nivel.

## Definición y transporte

Metadata74. ADDMSGD acepta SEV con default0; MSGF formato3 y DSPMSGD agrega columna
SEV. Formatos1/2 válidos se leen como cero sin reescritura; una adición publica3.
Se conservan parámetros,16 definiciones y2000 bytes codificados. Campos severity
explícitos bajo formato anterior, incluso cero, se rechazan; formato3 exige rango
y tipo correctos. El límite incluye el tamaño adicional de severidad no cero.

SNDPGMMSG inline acepta SEV opcional, omitido0. Con MSGF/MSGID hereda la severidad
de la definición autorizada y rechaza cualquier override. Captura valores/texto/
identidad de origen al enviar; cambios posteriores no alteran mensajes existentes
y un reintento con severidad diferente falla, incluso si body/sourceID coinciden.
C/CL usan las rutas comunes. La lista explícita del puente inline de CL admite
SEV; formas locales, escape y override MSGF conservan error explícito. Sin efecto
sólo-local que ignore silenciosamente el nivel.

## Persistencia y compatibilidad de recibos

Mensajes formato9 admite formatos1..8 válidos, con severidad cero y migración
explícita existente al abrir. Inquiry y Retired agregan campo Rust u8severity,
default0 omitido en JSON cuando es cero. Es una adición de estructura Rust; las
signaturas binarias C y respuesta/consumo RCVMSG no cambian. MessageData tipado
permite enviar con severidad; APIs Rust anteriores siguen significando cero.

Validación ocurre antes de efectos: rango0..99, tipo entero, campos duplicados/
desconocidos y presencia de campo nuevo bajo schemas viejos se rechazan. La
migración no reasigna números/keys/actores/source, ACK timestamps, referencias,
recibos retirados ni decisiones de retención. No se interpreta null/string/float
como default. Una apertura fallida conserva bytes, no repara el snapshot.

El digest retirado de severidad cero conserva exactamente SHA256 del JSON tuple
(kind,source,body) anterior. Para no cero usa dominio
("severity-v1",severity,kind,source,body). Retired guarda el nivel y exige coincidencia
de digest/nivel en retry. Los reintentos de mensajes retirados devuelven el número
original, sin recrearlos; ACK/reply no modifican el nivel. Review de retención
incluye la cola serializada, por lo que liga severidad no cero. La serialización
cero sigue siendo la anterior, aparte del schema global9.

Antes de editar se capturaron con el runtime anterior real un snapshot8 y catálogo
MSGF2 de mensajes sintéticos privados. Fixtures exactos:
`tests/fixtures/message-severity-legacy8.json` SHA256
96418470eeb9fdfbb1b8abd0da8e3fbad85ea417581f4769207a2071fb279056 y
`tests/fixtures/message-severity-msgf2.json` SHA256
85a5953c446ff7466398ee81a989501432f56f4651edba5adbedb7ced5b6512e.
El recibo cero capturado conserva digest
77cd8d9929cd916729dcda0b522c2afe1734436d6eec696a895eda5ca427e1a0.
Son fragmentos sintéticos, no un save/restore integral de sistema o dominio NSS.

## Consulta y operador

DSPMSG agrega SEV después de los ocho campos anteriores, sin desplazar índices.
El decoder TUI exige los nueve campos/rango, muestra nivel en lista/detalle y lo
incluye al revalidar origen de una operación preparada. Datos malformados o nivel
cambiado invalidan la vista/confirmación, sin retry de efectos. RCVMSG conserva su
ABI de recepción; el nivel permanece durable/consultable por número vía DSPMSG,
sin nueva variable de salida ni política automática. No se omite o debilita
ninguna autoridad actual, identidad de cola, revocación o decisión de atención.

## Evidencia y límites

Diez unidades nuevas: seis de store/migración/digest/rango/presencia/retención,
dos MSGF con límite codificado, una consola y una de routing CL. Core final
1087Rust (681lib/75clc/9creador),90Python, fmt/build/Clippy/terminal PASS. Primera
corrida service39PASS/3FAIL por expectativas de formato/columnas antiguas,
corregidas explícitamente manteniendo ATTENDED índice7 y nuevo SEV final. Source
review encontró whitelist CL faltante; original y enmienda conservados, core
final se repitió por ese cambio. No sumar corridas duplicadas.

`test_message_severity.py` usa runtime privado same UID, reconstruye fragmentos
históricos con sus IDs durante parada, comprueba retry cero, envíos inline/MSGF,
C/CL/CLI/TUI132/80, ACK/reply/admin retirada, corrupción/reinicio y no replay.
Requiere dominio NSS coincidente con la captura para el retry histórico; no
fabrica ejecución de otra UID. 32checks nativos PASS; retención26/ACK-tiempo27/colas23/25, catálogo29/jobs44/
audit31/policy21 yRC PASS. FAILs iniciales de expected schema8 y literal CL sin
comillas preservados; son fixtures corregidos, sin relajar checks ni cambios
productivos posteriores al core final. Binarios/hashes finales coinciden.
Resultado autoritativo y regresiones en
`evidence/message-severity-20261019/VALIDATION.json`.

No contenedores/install/host/seguridad/credenciales/infra/red/GitHub/uploads,
main/tag/release en esta fase. PG actual/ISO/full/ARM64 protegido/cgroups/otraUID/
Oracle no ejecutados. PostgreSQL vigente, Db2 sólo futuro. No repetir batch35s
acreditado. F05 completo y F06–F13 originales permanecen abiertos tras respaldo.
