# D07DX — grafo multilenguaje y paquete del perfil prestado

25/10/2026. Continuación finita de [D07DT](D07DT-borrowed-producer-imports.md),
[D07DU](D07DU-rpg-borrowed-imports.md), [D07DV](D07DV-c-borrowed-imports.md) y
[D07DW](D07DW-cobol-borrowed-imports.md). Compone productores propios Rust,
C ABI2, GnuCOBOL y RPG nativo dentro del mismo grafo acíclico. No define una ABI
IBM/ILE general ni carga código a partir del paquete de datos.

## Composición tipada y ciclo de vida

`binder::mixed` proporciona constructores explícitos de registros por lenguaje.
Los constructores C/COBOL conservan sus contratos unsafe: código propio revisado
y enlazado, layout/spans/frames válidos y asociación exacta del host. Reutilizan
sus builders y callbacks; la generalización interna cambia el tipo del contexto
del grafo, no la representación de los hosts. RPG conserva la implementación
real de `BorrowedService`. Rust declara entradas propias con `Context<State>`.
No se castean funciones de otro perfil ni contextos de estados incompatibles.

`State` posee un adaptador tipado de la instancia original. Consulta y retiro
usan `Any` comprobado; un tipo incorrecto devuelve el estado intacto. No hay
`Send` implícito: un Lease COBOL sigue en el hilo de su Runtime. Cada job/versión
conserva su instancia E2; un diamante del grafo comparte la misma instancia del
callee. La exclusión, identidad/versión y revalidación A3 en entrada/aceptación
siguen en el binder/manager existentes. Una revocación retiene resultados y
errores privados, sin interrupción de código nativo ni reversión de efectos.

El grafo utiliza un presupuesto cooperativo único de trabajo, llamadas y
profundidad, incluso entre callbacks de distintos lenguajes. No es un límite de
CPU ni aislamiento de memoria frente a código nativo arbitrario.

La revisión reprodujo un defecto nuevo: un caller Rust podía capturar un unwind
del callee y publicar éxito mientras quedaban estado y stack de presupuesto
inconsistentes. El límite de entrada mixto ahora captura el unwind antes de
abandonar el lock de instancia o volver a C/COBOL, marca esa instancia inutilizable
y rechaza toda la invocación. Nuevas entradas no la reactivan; su retiro es
explícito. Las factories también convierten un unwind en error para no envenenar
el cierre del job. No hay reset, retry, rollback o recuperación de historial.
Estas pruebas son unwinds Rust controlados en proceso: no señales, terminación
de procesos ni el ensayo F09 excluido. `panic=abort`, fallos de memoria nativa y
panics de destructores quedan fuera de esta garantía.

## Paquete cerrado de datos

`mixed::Package` usa `L400MIXGRAPH1`, índice JSON canónico version1 y artefactos
exactos concatenados: 1–8 nodos, índice<=32768 bytes y total<=16MiB. El índice
fija raíz, LIB/nombre, OBJID, lenguaje, longitud y SHA256. Cada carrier
`L400MIXED1` contiene el artefacto completo del productor original, su descriptor
y perfil; el decoder exige coincidencia de ambos y marcador del lenguaje.

Valida referencias canónicas, IDs únicos, contratos completos de cada export,
dependencias presentes, hashes/longitudes, ausencia de ciclos, nodos extra y
bytes sobrantes. Rechaza versiones/esquemas desconocidos. El root también fija
OBJID/digest antes de cualquier factory: no basta su descriptor. Los pins se
revalidan en el flujo autenticado del grafo existente.

El paquete no contiene punteros serializados ni demuestra procedencia mediante
un hash. `verify_registrations` y `link` exigen los artefactos exactos de registros
que el host ya enlazó y revisó. El decoder nunca extrae archivos, crea factories,
resuelve símbolos o carga ELF. El paquete nativo anterior lo rechaza. Es un
transporte de datos cerrado para registros estáticos, no un despliegue nativo
instalable o una autorización para ejecutar bytes recibidos.

## Evidencia y límites

El fixture compila/enlaza C11, un módulo IS INITIAL GnuCOBOL con shim real y RPG
emitido por `rpg-rust`; el root Rust los invoca realmente. Rust→RPG→C,
Rust→COBOL→el mismo C y Rust→C producen contadores3/6; otro job empieza en3.
Locales valen1 por entrada, y un decimal superior a2^53 se transporta exactamente
como eco tipado (este fixture no prueba aritmética decimal). Hay14 fuentes
generadas reproducibles y cuatro fuentes propias, incluido el módulo RPG emitido.

El recorrido acepta exactamente20 unidades/6 llamadas/6 niveles. Presupuestos
menores rechazan sin copiar salida y conservan efectos previos medidos. Negativos
cubren errores de frame, capacidad, reemplazo/revocación, pins, integridad y
contratos incompatibles; el frame COBOL no cambia parcialmente al fallar.
Runtime/ModuleGuard/Lease se cierran explícitamente. Un callback COBOL→Rust con
unwind controlado confirma ausencia de copia, una sola entrada al callee afectado,
liberación del guard y retiro de ambos estados antes del cierre de libcob.

13 pruebas nuevas y47 regresiones de C/COBOL/RPG prestados, binder y grafo:
60 pruebas únicas PASS;3 generadores manuales ignorados. La evidencia local D07DX
conserva comandos, resultados y reproducción RED→GREEN del defecto de unwind.
Clippy estricto del core/tests con features nativas expandidas, formato y
`cargo check -p os400-tui` PASS; no se ejecutó toda la batería del producto.
Se conserva el aviso libcob compilado con libxml212/runtime209: XML no calificado.

Código pendiente del perfil: integrar estos carriers/grafos con compiladores,
imágenes/paquetes nativos, comandos y configuración; asociación explícita de
contextos SQL/DDS. El nuevo paquete sólo resuelve el transporte de datos de
registros estáticos. La integración instalada, Worker/CALL y aceptación quedan
separadas; F09/cinco archivos, AUTL y registro17/sidecars no se modifican.
Db2, pools físicos, ISO/full/ARM64/musl/reinicio no ejecutados por este bloque.
Code for IBM i/TN5250 siguen futuros; SLS/TIMI/LIC excluidos.
