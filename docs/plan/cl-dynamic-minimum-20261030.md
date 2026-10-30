# Mínimo CL dinámico interno — 30/10/2026

Se implementó el mínimo delimitado por el [análisis anterior](cl-capacity-dynamic-options-20261030.md):
argumentos tipados, frame de llamada con alias y ejecución secuencial acotada.
**Está registrado sólo bajo `cfg(test)` y no se admite en el servicio.** No se
conectó el adaptador del Resource Job real ni se calificó un daemon nuevo.

## Contrato y comportamiento implementado

El tokenizer compartido conserva la diferencia entre `'3'` (carácter), `3`
(decimal sin tipo explícito), `(3 (*INT 4))` (entero explícito) y `&N`
(referencia). No convierte el decimal por defecto a INT. El frame admite
únicamente INT firmado de 2 o 4 bytes, con anchura exacta para parámetros;
rechaza caracteres, decimales, referencias desconocidas y conversiones
implícitas. Los temporales de literales pertenecen a cada invocación.

La lista PGM debe corresponder a DCL del prefijo. Dos parámetros que reciben
la misma variable comparten la misma celda; una escritura es visible por ambos
alias inmediatamente. Los locales son nuevos por llamada, con cero por defecto.
El frame toma prestado el del llamador y no crea otro contexto SQL. Un token
opaco de consistencia vincula frame y proveedor, pero **no sustituye OBJID,
catálogo, autoridad ni identidad del Job**.

El AST valida también ramas inactivas antes de ejecutar. CHGVAR calcula y
comprueba todo el valor antes de reemplazar su destino. Condiciones y DOWHILE
leen el estado vigente; DO, IF/ELSE y RETURN conservan el orden secuencial.
Overflow dependiente de entrada ocurre en la sentencia ejecutada, después de
los efectos anteriores, y no se evalúa en ramas no seleccionadas. SQL y mensajes
siguen pasando por la ABI `cl_plan::Host` existente; los errores del Host se
devuelven sin traducir, repetir ni deshacer efectos. Los fallos locales son un
enum estructurado, sin inventar códigos CPF/MCH.

`DynamicHost` amplía esa ABI con checkpoints Enter/Statement/Expression/Exit.
El proveedor debe usar autoridad, cancelación y presupuesto del **mismo Job ya
retenido**; el motor no crea ni reinicia un presupuesto. Comprueba consistencia
antes y después de cada checkpoint, también durante expresiones y bucles sin
efectos. Además mantiene un techo local de 128 visitas ejecutadas; ese techo no
es un segundo presupuesto Resource Job. Los tests prueban este contrato con un
modelo de proveedor que conserva cuota entre llamadas. **Su implementación
contra el Resource Job de producción todavía falta.**

Límites del subconjunto: fuente 64 KiB sin NUL, 64 argumentos de hasta 4096 B,
128 celdas por frame, 128 visitas de preparación, profundidad de grupos 16, 256 unidades
por expresión y profundidad de grupos/unarios 32; mensajes literales 4096 B y
SQL literal no vacío de hasta 5000 B. Aritmética +/−/* usa intermedios INT4
comprobados. Estrechamiento INT4→INT2, aritmética en COND, división, funciones,
otros tipos, parámetros con VALUE, nested CALL, MONMSG y operandos dinámicos
SQL/mensaje siguen rechazados. No es CL general ni una ABI de parámetros nativos.

Las reglas se apoyan en las fuentes IBM ya contrastadas: [declaración CL](https://www.ibm.com/docs/it/i/7.5.0?topic=commands-declaring-variables-cl-program-procedure),
[CALL](https://www.ibm.com/docs/en/i/7.5.0?topic=c-call-program) y
[paso de parámetros](https://www.ibm.com/docs/en/i/7.4.0?topic=procedures-passing-parameters),
además de los contratos de IF/DO/DOWHILE del conjunto cerrado anterior. Los
límites y rechazos indicados son del subconjunto Linux/400, no límites generales
de IBM i. El mapeo de fallos locales a mensajes del sistema sigue sin acreditar.

## Evidencia local y perfil exacto

TDD: cuatro fallos de comportamiento iniciales en tokens; Frame y Template
tuvieron RED de API ausente, seguido de GREEN. El cierre ejecutó **28 tests del
consumidor aislado: 27 nuevos tests del repositorio y un smoke privado de ABI y
gramática**. Cubren alias, llamadas repetidas, overflow después de mensajes,
RETURN anidado, cuotas en medio de expresiones, bucles puros, revocación/cambio
de scope, errores originales sin replay, fuente inactiva y límites negativos.
Clippy estricto del mismo consumidor y formato de los módulos nuevos pasaron.

El consumidor importa los fuentes nuevos directamente y enlaza la biblioteca
calificada de 4d2e18e para usar su Host y gramática reales. Rust 1.99.1,
`--test -D warnings`, debuginfo=0, embed-bitcode=no y **strip=symbols sólo para
este consumidor privado**. El registro conserva 28 tests; se pierden símbolos
nativos de diagnóstico. No se aplicó ese perfil al runtime/core ni se presentó
la biblioteca antigua como si contuviera el módulo nuevo.

El ejecutable final ocupa 2.464.664 B. Pico muestreado de la compilación final:
1.056.768 B, 0,427 s; el smoke inicial alcanzó 2.965.504 B. Cada pase tuvo guarda
inicial 4,5 GiB, crecimiento máximo 4 MiB, piso final 5 GiB y plazo 30 s; tests
con timeout 10 s. Se reutilizaron los mismos slots de ejecutable/metadata, sin
copias de SDK, dependencias o bundles. La regresión del control cerrado reutilizó
su ejecutable conservado y pasó **79 tests**, con hashes de fuentes y ejecutable
verificados; son pruebas anteriores, no 79 nuevas pruebas dinámicas.

Los 693 archivos protegidos y la guarda global conservan sus hashes; Host y
servicio no cambian. Espacio al cierre de verificación: 5.682.196.480 B. El build
completo sigue sin cumplir su guarda inicial de 5,5 GiB (5.905.580.032 B).
No se redujo ese umbral ni se ejecutó un core/daemon completo, Cargo global,
PG, poda, permisos nuevos, fingerprints o CI. JSON adyacente fija los hashes de
fuente y del consumidor; los logs RED/GREEN se preservan en la recuperación
privada incremental.

## Estado y próxima calificación

| Capa | Estado comprobado | Pendiente |
| --- | --- | --- |
| Control cerrado en fuente | 79 tests aislados y fuente verificada | Core y daemon actuales |
| CL dinámico nuevo | 27 tests nuevos + smoke ABI, Clippy aislado | Core tests con su namespace real |
| Servicio/daemon | Sigue en 4d2e18e; PARM rechazado | Adaptador Resource Job, productor/publicación y consumidor |
| SQL integrado | Evidencia anterior conservada; G06 parcial y cerrada | Nueva aceptación real autorizada |

Para calificar, fijar el árbol y las fuentes, acreditar espacio bajo las guardas
existentes y producir una única variante de core tests. Comprobar el registro
antes de seleccionar: incluir `compiler::cl_dynamic::` (27 tests),
`compiler::cl_plan::` y la gramática; fallar ante namespace incorrecto o selección
cero. El ejecutable core antiguo no contiene los tests dinámicos. Después,
implementar el adaptador que tome prestado el Job/Session existente y cobre su
cuota real, preservando `Selected::check`, OBJID y autoridad; calificar errores
y consumidor antes de admitir parámetros. El token Scope y el modelo de estos
tests no habilitan esa admisión. Mantener rechazadas las rutas no implementadas.

Cargo normal/root/release, la variante RPG pendiente, mensajes de fallo locales,
integración de parámetros, G06 y aceptación instalada permanecen abiertos. Esta
entrega no declara completo el preliminar. Publicación sólo en WIP/PR17 draft,
sin editar su descripción, merge o deploy.
