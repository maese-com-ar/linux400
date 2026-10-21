# D05BO — Escape MSGF en el nivel de llamada actual

Cierra un parcial original F05/F07 de la matriz F05–F13: texto de una definición
MSGF autorizada produce un CPF capturable por MONMSG y propagable entre CALL.
La base D05X conserva el escape inline y su precedencia. No agrega destinos o
colas propias de programa, un nuevo tipo durable ni semántica IBM general.

## Forma y resultado

```
SNDPGMMSG MSGTYPE(*ESCAPE) MSGF(QGPL/DEFS) MSGID(CPF1234) ARG1(texto)
```

MSGTYPE es literal en CL; MSGF puede usar el contexto de biblioteca y valores CL.
MSGID CL debe ser literal CPF0001..CPF9999: el catálogo MSGF1..3 existente admite
exactamente tres letras y cuatro dígitos. CPF0000, IDs de aplicación y CPF con
sufijo alfanumérico no se convierten ni amplían el formato. El escape inline de
D05X conserva CPF alfanumérico y el default CPF9898; aquí MSGF/MSGID son obligatorios.
Los ARG1..8 se suministran contiguos y deben coincidir con el contrato de la
plantilla, con los mismos límites UTF8 y expansión ya existentes. Se normaliza
el ID a mayúsculas; texto/bytes del catálogo no se reescriben.

No admite MSG, SEV, TOMSGQ, KEY/KEYVAR, destino/nivel u otros keywords. Una forma
inválida falla CPF0006 antes de presentar texto o llamar al servicio desde CL.
El servicio también valida forma y aridad; denegación de autoridad, catálogo
corrupto o definición inexistente conserva el fallo CPF0001, sin fingir el CPF
pedido. Errores de transporte/cancelación mantienen el tratamiento existente,
sin reintento, reconexión de escape ni entrega durable inventada.

El decoder único MSGF1..3 expande texto autorizado. El tipo INFO/DIAG/INQ y la
severidad de la definición describen envío a cola; con *ESCAPE explícito se usan
sólo texto y parámetros, sin pregunta/espera/ACK. La respuesta tipada contiene
el CPF exacto y texto. CL/C con l400_command_keywords lo presentan una vez por comando; el buffer C
conserva su API silenciosa y guarda la respuesta consultable. Ambos conservan
el estado de llamada y reutilizan MONMSG y L400RETURNCPF privado de D05X. Sin
monitor se corta la ejecución posterior; monitor del comando precede al del
programa. Handler fallido propaga su nuevo CPF sin repetir el original.
C que deba propagar usa l400_finish_program como cualquier retorno tipado D05X.

El envío no toma el mutex ni modifica el Store de mensajes, allocator, receipts,
waits o MSGQ. Repetir explícitamente la invocación es un nuevo error de llamada,
sin key/receipt y sin crear una cola. El socket autenticado ordinario puede
solicitar su propio escape; sigue sin poder publicar L400RETURNCPF privado.

## Autoridad y metadata

Antes del texto, el servicio retiene catalog read guard, comprueba KernelGuard
y ausencia de recovery pendiente, revalida NSS/perfil/grupos del peer, exige
QSYS/SNDPGMMSG *CMD actual y *USE, y aplica *USE de biblioteca/MSGF mediante el
resolver compartido. No concede permisos ni adopta objetos. La forma encolada
conserva sus permisos, TOMSGQ y KEY obligatorios y semántica anterior.

Metadata CMD83 anuncia ambas formas. TOMSGQ/KEY pasan a requeridos condicionales
sin default: prohibidos para escape, obligatorios para cola. F4 conserva los
campos MSGTYPE/MSGF/MSGID/ARG y el servidor valida las combinaciones. El cambio
de schema no migra ni repara una instalación: CMD82/definiciones distintas fallan
cerradas; bootstrap/revisión de una raíz instalada requiere su procedimiento y
aceptación independientes. Los fixtures generan catálogos privados nuevos83.
No cambian política2.6, ABI C, gramática de invocación, MSGF1..3, mensajes9,
waits1, backup2 ni el contrato de objetos persistentes. LLVM sigue rechazando
MSGF/*ESCAPE/MONMSG explícitamente.

## Verificación y límites

Fixture nativa de UID propio con CL/C reales, dos niveles CALL, MONMSG exacto y
fallback, handler fallido, UTF8, MSGF1..3, rechazo sin texto/efectos, gates
sintéticos CMD/MSGF/LIB, catálogo corrupto y reinicio real del daemon privado.
Snapshots de bytes/xattrs del componente .messages prueban ausencia de cambios.
No certifica UID ajeno, ARM64, kernel/full, Oracle, PostgreSQL, ISO, instalación,
reinicio de máquina ni aceptación externa. Destinos generales/colas de programa,
IDs no CPF y los demás gaps de F05–F13 siguen abiertos.

Verificación local del21/10/2026: PASS1211Rust/125Python/fmt/build/Clippy/terminal,
42checks nativos y237regresiones (57política CMD MSGF,61lifecycle MSGF,
32severidad,52restore bibliotecas,23selección,12retención). RC compuesto9.524s:
core actual reutilizado con304entradas verificadas, Rustdocs y demás RC PASS;
QEMU/instalación/kernelfull no ejecutados. Evidencia externa del checkpoint
conserva logs y fallos iniciales corregidos: conversión de error Rust, expectativa
de parser de keywords duplicados, fixture C que confundía API buffer silenciosa
con keyword API. No quedó fallo de gate de producto. Respaldo incremental usa
fullae4 para fuente/fullBH para23nativos; pruebas independientes y SHA/modos
se registran en el cierre externo. No crea nueva copia completa intermedia.
