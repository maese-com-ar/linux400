# D05I — Variables de mensajes UTF-8

Decisión explícita de Andrés,2026-10-10T14:25:30.095058Z: UTF-8; prioridad de
forma de trabajo/look and feel/UX, sin requisito binario ni interoperabilidad
IBM. Complementa D05F/D05H; F05/G05 no se aceptan por este bloque.

## Uso

```text
ADDMSGD MSGF(QGPL/APPMESSAGES) MSGID(APP0001) MSGTYPE(*INFO) PARMS(2) MSG('Pedido {1}: {2}')
SNDPGMMSG MSGF(QGPL/APPMESSAGES) MSGID(APP0001) TOMSGQ(QSYS/QSYSOPR) KEY(pedido-123) ARG1('123') ARG2('José')
```

PARMS omitido/0 conserva texto literal, incluso llaves. Con1..8, {1}..{8}
referencian variables declaradas; todas deben aparecer y pueden repetirse.
{{ y }} son llaves literales sólo en templates. No índices cero, multi-digit,
fuera de rango ni llaves sueltas. ARG1..ARG8 se suministran en orden sin gaps,
faltantes/sobrantes ni mezcla con MSG/MSGTYPE. El tipo se hereda de la definición.
Variables son texto UTF-8, máximo256 bytes cada una; admiten vacío si el mensaje
final no queda vacío. Controles salvo newline/tab fallan. Texto/template y
resultado máximo1024 bytes, sin truncar. Texto de argumento nunca se reinterpreta
como plantilla, código o comando. Errores de uso explican qué corregir sin
rutas Linux, serialización o detalles de proceso. F4/ayuda muestran PARMS y ARGn;
DSPMSGD agrega PARMS tras sus tres columnas originales. Metadata comandos37.

## Autoridad y persistencia

Permisos de crear/añadir/consultar MSGF y enviar/leer/responder MSGQ siguen D05F
y D05B. Bajo el mismo lock y contexto NSS actualizado se autoriza catálogo,
resuelve definición, expande y admite. No lectura desde el programa ni fallback
literal. Validación/fallo no admite un mensaje ni repara permisos.

Catálogo xattr v2, máximo2000 bytes/16 definiciones, definición inmutable con
parameters explícito cuando positivo. v1 sin este campo se lee como literal y
no se reescribe al consultar; al añadir se escribe v2 mediante journal. v1 con
campo futuro se rechaza. V2 PARMS0 puede omitirlo. No cambia ID/ownership.

MSGQ snapshot v4 agrega Source::DefinitionArguments con ID MSGF/MSGID y vector
exacto de argumentos. v1..3 válidos migran duramente al abrir, preservando
números, tipo, texto, sender, reply/key y referencias. v3 no admite el nuevo
source; v3/v4 requieren source explícito, v2+ kind explícito; campos/versiones
inválidos no se reparan por defaults. Error de persistencia incierta bloquea
store según contrato vigente. No downgrade automático.

Retry reautoriza catálogo/cola actuales y compara argumentos, origen, tipo y
resultado: dos vectores que expanden al mismo texto siguen siendo conflicto.
Ningún envío consume historia ni introduce ACK/purge. Límites64/cola,4096 y
16MiB permanecen; argumentos suman capacidad real codificada. Consultas normales
muestran el mensaje expandido; procedencia/schema quedan para diagnóstico
administrativo autorizado y pruebas, sin exigir conocerlos al usuario.

CL backend C admite ARGn literal o variable *CHAR por canal autenticado; LLVM
conserva rechazo explícito de comandos MSGF no soportados. No nueva autoridad,
root ni shell. SSH directo al producto es requisito posterior separado, sin
aplicación a sshd/shells/accesos reales en este bloque.
