# Calificación privada del core y Context CL — 30/10/2026

El core actual compiló y pasó **149 pruebas pertinentes distintas**, incluidas
las dos del conector Context/manager que estaban pendientes. Clippy de
producción del core completo, con metadata fresca, también pasó. El motor es
un módulo normal de biblioteca; sólo sus tests están bajo cfg(test).

Esto resuelve el bloqueo de typecheck del conector local a Resource Job, no
la admisión de parámetros en CALL. El Host autenticado aún debe enlazarse al
puerto único del llamador dentro del préstamo Resource. No se agregó ese
enlace ni se habilitó una ruta nueva. El daemon calificado sigue en 4d2e18e;
no se construyó ni ejecutó un daemon nuevo en esta tanda.

## Evidencia del candidato

Se produjo un ejecutable nuevo desde todos los fuentes actuales de libl400;
su registro contiene 1466 tests. Se seleccionaron y ejecutaron los siguientes
149, sin contar dos veces el módulo Context incluido en la suite Resource:

| Selección | Tests PASS |
| --- | ---: |
| Context/manager CL real | 2 |
| Motor dinámico | 27 |
| Budget productivo y puente | 10 |
| Control cerrado CL | 75 |
| Gramática CL | 4 |
| Otros Resource | 12 |
| Imports/budget compartido previo | 10 |
| CALL CL autenticado existente | 9 |

Los dos consumidores Context comprueban la identidad del Job real, alias,
trabajo/calls/depth compartidos y retención de la transacción exterior. Un
productor que captura un error del Host o agota calls no puede publicar
copy-out. Su driver SQL y efecto de mensajes siguen siendo sintéticos; no
acreditan PG ni el futuro vínculo de efectos al servicio.

Los nueve tests del CALL existente incluyen revocación de autoridad del
programa/STRSQL/CALL antes de SQL, reemplazo de OBJID después del efecto,
rechazo de payload inválido y ELF legacy ligado, RETURN y transacción/cursor
del mismo llamador, errores SQLSTATE y resultados inciertos sin replay. Son
tests del handler compilado actual, con puertos de datos sintéticos. No son
aceptación de un daemon instalado ni de CALL dinámico.

Perfil exacto: Rust 1.99.1 directo, default feature/opt0/debug0,
strip=debuginfo, grafo e2 previamente calificado y archivo PRTF existente.
Se verificaron hashes de dependencias y generados antes de reutilizarlos;
sin recompilación de dependencias, Cargo o fingerprints. **No es PASS de
Cargo global, root-default, release, la variante RPG pendiente o CI.**

Hubo dos compilaciones en el mismo slot: la primera pasó typecheck completo;
un check de formato detectó orden de declaraciones de módulos, se corrigió
y se regeneró el ejecutable antes de los tests finales. No se retuvo una
copia de cada variante. Formato de archivos tocados y diff-check PASS.

El ejecutable final ocupa 72.365.272 B; metadata de producción 10.167.373 B.
El manifiesto privado ata 580 archivos de fuente a los productos y al registro;
los hashes de productos y fuentes cambiados quedan en el JSON adyacente.
Las 1466 entradas del registro no equivalen a 1466 pruebas ejecutadas.

## Capacidad, preservación y continuidad

El retiro del único instalador LLVM redundante aprobado recuperó
1.190.068.224 B físicos. El SDK instalado conservó su hash auditado y respondió
clang 23.1.4; no se tocó el runtime ni otro archivo de limpieza. La limitación
de visibilidad de procesos ya informada no se presentó como una comprobación
global de falta de uso.

La calificación empezó con 6.866.305.024 B disponibles y terminó con
6.783.610.880 B en la verificación. Pico de crecimiento muestreado
197.488.640 B, 60,072 s acumulados de comandos. Se respetaron la guarda inicial
5,5 GiB, crecimiento total máximo 512 MiB, piso final 5 GiB, reserva 2 GiB y
plazo acumulado 300 s; no se reinició el presupuesto entre compilaciones.
Los 693 archivos protegidos, SDK, fuentes y guarda global conservaron hash.

Se conservan baseline y recuperación independiente. La rama WIP existente
puede recibir este conjunto tras revisión; PR17 sigue draft, sin cambios de
descripción, promoción, merge o deploy. No hubo otra poda, PG, credenciales,
permisos o modificación de seguridad. G06 continúa parcial y cerrada.

Siguiente trabajo funcional: conectar un único Host autorizado a la selección
CL y al préstamo Resource sin duplicar Job/Session ni SQL, con pruebas de
autoridad/revocación/OBJID y fallos posteriores al efecto. Luego calificar el
productor y el consumidor del servicio antes de admitir parámetros. Una
comprobación de Scope o un Host arbitrario no reemplazan Selected::check.
Las capacidades actuales, rechazos y límites del [adaptador](cl-resource-adapter-20261030.md)
siguen vigentes; el preliminar no está completo.
