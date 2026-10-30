# Opciones de calificación y mínimo CL dinámico — 30/10/2026

Se investigaron reducción de salidas/temporales y reutilización verificable sin
borrar archivos, modificar baseline, guardas, permisos o fingerprints. No hubo
build del core completo, daemon, Cargo o PG. La fuente funcional sigue en5a02877;
el daemon calificado permanece4d2e18e. Esta entrega agrega análisis, no sintaxis.

## Medido en artefactos y pruebas pequeñas

La biblioteca privada existente de171.229.870B contiene **59.568.104B de LLVM
bitcode** en .llvmbc. El perfil directo histórico no usa LTO. La documentación
[oficial de rustc](https://doc.rust-lang.org/rustc/codegen-options/index.html#embed-bitcode)
permite omitir esos datos para ese uso. Se probó con un crate mínimo:20.120B
por defecto frente a11.740B sin bitcode; ambos clientes enlazaron/ejecutaron,
incluida monomorfización genérica desde metadata. La combinación con LTO fue
rechazada al inicio, como exige el compilador. No se alteró ningún cache.

El mismo flag, conservando strip=debuginfo, produjo el ejecutable aislado de
**79 tests byte por byte idéntico** al baseline conservado. Los mismos79 tests y
su registro pasaron; no son79 pruebas nuevas ni del core real. También se probó
strip=symbols: conservó el registro, pero se descarta como opción principal por
pérdida de diagnóstico descrita por rustc. Runtime y tests mantienen símbolos
en la opción preferida.

Clippy pudo producir directamente un rlib mínimo con codegen, lint estricto y
sin bitcode; un cliente genérico lo enlazó/ejecutó. Su metadata difiere de rustc
normal: no se fingió igualdad de hashes/proveniencia. No se encontraron cfg
condicionales Clippy en los fuentes Rust de libl400 inspeccionados. Esto permite
proponer un pase productivo con Clippy para evitar otro pase que sólo genera
metadata; el core completo con ese productor todavía necesita calificación.

Sondeos livianos acumulados: pico de crecimiento muestreado3.309.568B bajo4MiB,
piso final5GiB,1,18s de ejecución. Mayor RSS individual medido en el sondeo
inicial126.908KiB; no es el pico del grupo ni del core. Un único slot propio de
análisis se reutilizó; el ejecutable aislado anterior y los artefactos reales
no se reemplazaron. No copias de SDK o bundles.

## Opción concreta para el candidato, aún sin ejecutar

Un pase Clippy con codegen y embed-bitcode=no para el core, seguido por enlace
del runtime con ese rlib fresco, evita el archivo de metadata Clippy separado.
Los tests se compilan una sola vez y se ejecutan con registro/source/hash
verificados. Orden propuesto: tests, core compacto, runtime. Conserva4d2 y los
693 originales; no reutiliza un rlib antiguo como si contuviera el código nuevo.

| Productos retenidos del candidato | Bytes de referencia/estimación |
| --- | ---: |
| Perfil histórico: rlib + runtime + tests + metadata |294.351.549 |
| Sin bitcode, manteniendo símbolos y metadata separada |234.783.445 |
| Opción de tres productos, sin pase/metadata duplicado |224.807.702 |

Los primeros datos se midieron en los archivos existentes; las variantes son
estimaciones por secciones, **no builds ni picos medidos del HEAD actual**.
El ahorro previsto69,5MB corresponde a salidas futuras, no espacio recuperado
hoy. El código nuevo y los temporales pueden cambiar esa cuenta. Se conserva
la propuesta de crecimiento≤512MiB, piso final5GiB y reloj único300s.

Una alternativa de menor alcance produce **sólo un ejecutable de core tests**:
referencia71.489.720B, pico histórico123.174.912B y22,85s para el mismo grafo
privado. Puede calificar unidades/consumidor de servicio en proceso; no crea el
daemon standalone nuevo. Evita rlib/runtime adicionales. Ese registro histórico
también exige inicial5,5GiB; no se ejecutó con una admisión distinta. Tampoco
se ejecutó el chequeo de metadata del core: aunque midió antes unos9,98MB/9,72s,
su perfil histórico tiene la misma guarda inicial.

**La guarda inicial sigue incumplida.** Disminuir salidas futuras no aumenta el
espacio libre antes de empezar. No se demostró una salida inmediata que cumpla
el mismo inicial5,5GiB sin recuperar capacidad. Un perfil de alcance/admisión
distinto necesita revisión explícita previa; no se introdujo ni se rebajó el
umbral para arrancar. No se solicita otra limpieza no verificable.

Reflink FICLONE devolvió EOPNOTSUPP95 en un archivo sintético de64KiB; no se
reintentó ni se tocaron artefactos. /tmp y /dev/shm son filesystems distintos:
no se suman sus libres al guard de workspace. /dev/shm además queda fuera de
las raíces de escritura autorizadas; no se intentó escribir allí. La cuota
mostrada de tmpfs tampoco reserva RAM: snapshot cgroup16GiB, margen directo
~332MiB y page cache recuperable, sin swap. No se infiere capacidad para un
build en RAM ni se cambian permisos/controladores.

## CL dinámico: mínimo real y trabajo que cabe en TDD liviano

El preparador actual calcula variables/control conocidos antes de ejecutar
operaciones Host. Para inputs dinámicos, validar/foldar todo por adelantado
puede cambiar el orden observable. Ejemplo de obligación futura: un mensaje
anterior a una operación que falla con el input debe seguir siendo anterior;
los cambios de parámetros por referencia previos al fallo deben conservarse.
El gate actual de parámetros sigue cerrado y no se presenta esto como defecto
del subconjunto de valores conocidos.

La ruta actual CALL devuelve valores de carácter ya decodificados. Las formas
3 y '3' llegan iguales; esa representación no puede convertirse sin más a INT.
[IBM CALL](https://www.ibm.com/docs/en/i/7.5.0?topic=c-call-program) y
[parámetros CALL/CALLPRC](https://www.ibm.com/docs/en/i/7.4.0?topic=procedures-passing-parameters)
distinguen tipos/longitudes y defaults; un número sin tipo no equivale a INT4.
Las referencias deben conservar identidad/alias y efectos observables del caller.
No se agregan conversiones o CPF adivinados para habilitarlas.

Primer conjunto interno, desarrollable con el harness liviano y gate cerrado:

1. Tokens de argumentos tipados y validación de aridad/nombres/ancho, conservando
   literal de carácter, decimal por default, entero explícito y referencia.
   Mantener la ruta legacy sin cambios; rechazar categorías no soportadas.
2. Frame local tipado INT2/4 y handles de celda validados por el caller, con
   alias explícito y copia por valor de CHGVAR. Sin punteros elegidos por el
   cliente ni almacenamiento de variables en SQL/job global.
3. AST/IR acotado y evaluación secuencial: asignación, IF/WHILE/RETURN y Host.
   Preservar límites, orden de efectos y estado anterior al fallo. El paso de
   bucle/aritmética necesita cargar el presupuesto real del mismo Resource job;
   el Host actual sólo tiene SQL/mensaje y no alcanza para controlar loops puros.

Pruebas unitarias propuestas (diseño, aún no implementado): '3' frente a3;
aridad/tipo/ancho inválidos sin efecto; dos parámetros que aliasan una celda;
copia por valor independiente; mensaje antes de fallo local; estado parcial
antes de error Host; cancelación/cuota en loop sin SQL/mensaje; RETURN anidado;
error incierto sin replay ni rollback/segundo contexto. Mapeos de errores locales
a CPF se acreditan antes de activar ejecución, sin normalizar errores Host.

Integración necesaria para habilitarlo: binding autenticado de CALL/PGM,
OBJID/proveniencia y autoridad conservados, mismo Job/Session y presupuesto,
regresión core y consumidor real. La selección mantiene su rechazo a parámetros
hasta entonces; no cambia el formato/gate por este documento. El puerto actual
de mensajes conserva su normalización y truncado128KiB; los modelos de error
de Host no redefinen ese comportamiento.

MONMSG/CPF dinámico, tipos/conversiones restantes, nested CALL y los gates de
instalación siguen pendientes de implementación/contrato/aceptación. Más
capacidad no los implementa. G06 está parcial/cerrado y requiere otra propuesta
aprobada después de calificar runtime. Cargo normal/global, perfil RPG e ISO/CI
permanecen separados. El backend de este frente es PostgreSQL; no se reintroduce
Db2 desde notas históricas.
