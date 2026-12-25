# Capacidad recuperada y LLVM literal posicional — 29/10/2026

Checkpoint histórico fc26667. El incremento posterior
[a4543cd](llvm-closed-character-20261029.md) añade inicializadores CHAR conocidos
y un presupuesto específico informado, conservando este guard/baseline de6GiB.

`fc266677661fb699714438ba9d4af5dbca4208ab` admite también
`SNDPGMMSG 'literal'` en el perfil LLVM22. Es la forma de un único literal
posicional que el backend C ya implementa y prueba. No cambia la ABI ni el
backend predeterminado. [Recibo](llvm-positional-capacity-20261029.json).

**104 pruebas Rust actuales PASS**:94 C/frontend y10 específicas LLVM, incluidas
dos nuevas. Consumidor real:5 ELF privados exit0 y15 rechazos CLI. Cargo Clippy
all-targets estricto, rustfmt y diff-check PASS;13 locks byte-idénticos. No se
suman las corridas repetidas ni se atribuyen a este head las230 pruebas del
checkpoint anterior o la regresión global762. No hay CI remota PASS inferida.

## Forma admitida y fronteras

El contrato C existente es `sndpgmmsg_plain_and_literal_info_preserve_output`
y la rama de `generate_command_call` para un solo parámetro posicional.
Además de esa prueba, el C conservado compiló y ejecutó realmente los literales
posicionales normal y vacío antes de ampliar LLVM.

La ampliación acepta exactamente `[Positional(StringLiteral)]`, sin NUL, para
SNDPGMMSG. Reutiliza la misma función C `void l400_sndpgmmsg(const char*)`,
constantes terminadas en NUL, orden de llamadas y retorno0 de main. No añade
aliases, un transporte de operador o semántica IBM deducida de fuentes bloqueadas.

MSG nombrado con *INFO opcional conserva su contrato. La forma posicional no
admite parámetros adicionales, ni siquiera MSGTYPE(*INFO); C tampoco admite esa
mezcla. Se rechazan múltiples posicionales, variables, identificadores sin
comillas y NUL. Siguen rechazados routing/inquiry/escape, MSGF/MSGID/TOMSGQ,
declaraciones/control/CALL/módulos/parámetros PGM y el resto del lowering ausente.
El preflight completo, comparación commands/statements y preservación de un
objeto anterior se mantienen. LLVM23 sigue pendiente; no se cambiaron pins/SDK.

TDD:8 PASS/2 FAIL antes,10 PASS después. Las dos nuevas pruebas recorren parser
real→IR verificado con ambas formas intercaladas y fuente→Compiler→objeto ELF.
El conjunto negativo se amplía para evitar que aceptar un literal termine
aceptando valores dinámicos, múltiples o formas mixtas por accidente.

## Calificación del consumidor

El [runner](../../scripts/dev/validate_llvm_literal_candidate.py) ahora compara
programas nombrados y posicionales/intercalados usando compiladores calificados
y el archive runtime real conservado. Comprueba vacío, UTF-8, comillas,
apóstrofo/backslash, repetición y orden exacto. El banner histórico del C se
verifica por separado: coinciden los mensajes del programa, no todo el stdout.
Cinco ELF:dos formas por dos backends y vacío LLVM. Quince casos negativos
comprueban ausencia de publicación/residuos, incluido módulo.

Se reutilizó el compilador C preservado, cuyo SHA no cambió; no se reconstruyó
otro grafo C. El CLI LLVM se obtuvo con Cargo rustc/dev y salida explícita en el
directorio de evidencia. Se usó el ELF real de nombre adaptado por rustc, sin
confiar en una ruta antigua anunciada por Cargo. Fuente/recibo y samples nuevos
quedan en almacenamiento persistente; los ELF posicionales C/LLVM se archivaron
comprimidos y se verificaron sus hashes al leerlos del archive.

## Limpieza exacta y recuperación

Se cotejaron identidad, bytes, mtime, nlink1 y SHA256 de los15 archivos del
manifiesto; no había builds ni usos abiertos/mapeados en procesos inspeccionables.
Los únicos procesos fuera de visibilidad de FDs eran los daemons de infraestructura
dockerd/containerd. La limpieza se limitó a esos15 archivos, sin glob/directorios,
otros caches, SDK, registry offline o archivos de origen. Sus perfiles históricos
necesitarán recompilación si vuelven a usarse; no son un backup binario perdido
que pueda recuperarse sólo a partir del hash.

- Ganancia física:6.801.240.064 bytes.
- df disponible:0→6.641.741.824 bytes; la reserva del filesystem explica que
  disponible y bloques físicos recuperados sean magnitudes diferentes.
- Inmediatamente después:1803 fuentes versionadas,58 ejecutables/archives y11
  bundles conservaron sus hashes. El desarrollo posterior cambia sólo lo indicado.

El cambio local de codegen coincidía exactamente con1438701. Se preservó en
stash, patch y copia de fuente antes del avance fast-forward del checkout original
a ese commit. No se descartó trabajo ajeno ni se modificó la rama basal work.
Se persistieron115 archivos pequeños, el bundle literal anterior y un archive
comprimido de111.943.211 bytes con el CLI/ELF LLVM calificado. El estado recuperable
ya no depende de la copia temporal; las copias originales siguen presentes.

## Presupuesto medido del bloque

Se abrió **una sesión LLVM/dev** con6.528.348.160 bytes disponibles, superior
al mínimo6GiB. Todos los Cargo usaron el mismo manifest, features, perfil dev,
Rust1.99.1, locked/offline, un job e incremental0. No se habilitó otro perfil ni
se prepararon paquetes/toolchains. Tests, CLI y Clippy pertenecen a ese bloque.

El supervisor muestreó df cada0,1s y controló sólo sus propios grupos de procesos.
La reserva exigida era2GiB; el umbral de parada se adelantó a3GiB para absorber
ráfagas de escritura. Ante cruce debía terminar su hijo con TERM/KILL; no se
modifican límites ni controles del host. Esa parada no se activó, y no se declara
probada por un ensayo de agotamiento.

Consumo máximo muestreado de sesión:457.392.128 bytes, incluyendo persistencia
de prueba. Mínimo observado/final:6.070.956.032 bytes, muy por encima de la reserva.
El Cargo Clippy ahora fue all-targets real, no el replay aislado del checkpoint
con ENOSPC. El recibo conserva métricas por comando; son mediciones de este
bloque y no un límite garantizado para otra configuración.

La sesión quedó cerrada. Antes de otro bloque hay que comprobar nuevamente el
espacio y dimensionar sus artefactos:el disponible actual es inferior al umbral
inicial6GiB. No se elimina nada adicional ni se reutiliza la aprobación como
permiso de futuras podas. No reconstruir grafos enteros por cambiar flags/perfil.

## Plan pendiente y rollback

El [mapa preliminar](preliminary-reconciliation-20261029.md) sigue abierto.
Esta ampliación aporta a R04/R09, sin cerrar instalación, aplicación integrada,
datos/Db2, durable17, recuperación/PTF o aceptación. No se desbloquean DELETE/DDS
sin contrato ni se inicia SLS/clientes futuros. No hubo BPF/kernel/VM/servicios,
permisos, merge de PR o deploy.

Rollback funcional:revert de fc26667. La limpieza de caché fue irreversible sobre
esos bytes; su recuperación es recompilación del perfil correspondiente a partir
de fuentes/locks/toolchains conservados, con presupuesto nuevo. Se preservan
bundles/refs archivales y la estructura develop/testing/main con PR17 draft.
