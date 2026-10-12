# D05G — Identidad CPF exacta en MONMSG

Continuación aprobada 2026-10-10: [D05X](D05X-cl-escape-propagation.md)
implementa escape CL C, precedencia comando/programa y propagación al llamador.
El cuerpo siguiente conserva la evidencia y frontera histórica de D05G;
su decisión pendiente quedó superada para ese subconjunto, no para MSGF/colas
de escape generales ni aceptación operacional.

Prerrequisito F05/F03, 2026-10-10. Corrige el subconjunto existente de CL C;
no implementa mensajes de escape ni acepta G05/A06.

Antes, el compilador convertía MSGID a entero y usaba cero ante fallo de parseo.
CPF12AB o APP0001 podían convertirse en un monitor genérico y ocultar otro
error. Ahora MONMSG admite un identificador literal CPF seguido de cuatro
caracteres ASCII alfanuméricos, normalizado a mayúsculas. Filtros malformados,
no CPF o variables se rechazan antes de generar el ejecutable, incluso dentro
de IF/bucles. CPF0000 conserva el monitor genérico explícito existente;
los otros identificadores se comparan completos. CPF1200 no es un patrón de
familia. La corrección no afirma implementar los patrones IBM completos.

El runtime conserva la identidad completa por thread junto al estado numérico
ABI anterior. CPF alfanuméricos siguen devolviendo fallo numérico 1, pero no
coinciden con CPF0001; una identidad inválida se representa como fallo CPF0001.
Clear elimina ambos estados. La nueva función C l400_status_matches_cpf no
limpia estado, rechaza null/UTF-8 inválido/filtros inválidos y sólo compara el
estado actual. No cambia el origen autenticado, la autoridad ni la respuesta
del servicio. El compilador limpia el error sólo cuando el monitor coincide;
un error no capturado detiene el flujo posterior y devuelve fallo.

Este estado es efímero: no se persiste, reproduce ni recupera como escape.
El store durable de mensajes conserva schema3, protocolo1 y metadata36;
MSGF sólo admite INQ/INFO/DIAG. La sonda nativa ejecuta CL real con UID1001,
L400_USER falsificado, catálogo privado, revocación actual y reinicio del
servicio. Un filtro incorrecto no oculta errores del servicio ni de autoridad.
Las pruebas del store existente siguen verificando recuperación, migración y
procedencia. No hay reenvío de mensajes al recuperar un monitor.

El backend LLVM rechaza explícitamente MONMSG: su generación plana no tiene
lowering de este statement. No se certifica LLVM por las pruebas C.

Pendiente para escape real: contrato de destino/nivel de llamada, precedencia
y ámbito de monitores, propagación/consumo y ACK. D05B/D05F no especifican esa
frontera. La consulta oficial IBM de MONMSG devolvió HTTP403 en este entorno;
no se eludió ni se utiliza como evidencia semántica. Esto requiere definir el
contrato antes de añadir *ESCAPE; la corrección actual usa sólo el contrato
existente del proyecto. Sustitución/traducción, recepción general, retención,
lifecycle y demás alcance F05–F13 permanecen abiertos.

Reproducción: formato/Clippy y all-targets de l400, clc, os400-tui y
l400-ebpf-common; sonda test_authenticated_messages.py con --message-files
--msgf-send --program-probes --cpf-monitors. Resultados exactos y límites en
[checkpoint](../plan/resume.md).
