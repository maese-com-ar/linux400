# D08F — F4 de operador en mensajes

Partida698af172b137f0b8af4ce04581992ad480469402, metadata75/formatos9/1/3. Pendiente original F08 de convenciones F4/filtros/sesión, no alcance v2.

F4 desde la lista DSPMSG abre el CommandPrompt compartido con cola canónica, MSGKEY opcional y selección tipo/atención/mínimoSEV actual. Desde entrada de cola preserva el campo ya escrito, o usa DSPMSG sin destino implícito si vacío. Abrir/cancelar prompt no ejecuta comandos de efecto ni consulta cola por una conexión nueva. Prompt utiliza metadata compilada compartida; ejecución/lista siguiente usa autoridad y sesión actuales. No afirmar que abrir formulario está autenticando el catálogo remoto.

Bloquear F4 si hay opciones por fila aún pendientes: mensaje explícito, conservar opciones para revisar/cancelar. En detalle/reply/confirmación, F4 no interrumpe la tanda ni ofrece salida de efecto; mantener teclas actuales. Mostrar F4 en ayuda sólo donde es válido; entrada de cola no anuncia F5 inoperante. F12/Esc del prompt standalone vuelven a pantalla anterior; App conserva instancia y activate revalida lista. Enter del prompt construye DSPMSG con criterios editados y abre nueva vista por ruta ya compartida. No nuevo parser, endpoints, permisos, protocolos, ABI, formatos o metadata.

Pruebas significativas: prompt conserva cola/número/criterios; entrada vacía/parcial no lee archivos ni servicio; opciones pendientes y modal bloquean F4; App apila/restaura la misma vista y sesión y reconsulta los criterios. Native ownUID: prompt80/132, edición SEV99→40, cancelación/retorno y revalidación en misma sesión, errores/dead endpoint no fallback, bytes de mensajes sin cambio. Formato/build/Clippy/fullcore/Python/terminal/RC y checkpoint nuevo restaurado; no repetir batch35s/restores anteriores.

No red/GitHub/cuotas/upload/contenedores/instalación/host/seguridad/credenciales; PG/ISO/ARM64/full/foreignUID/Oracle no aceptados. Mantener todo original F05–F13 abierto, PostgreSQL actual y Db2 futuro.


Validación local PASS:1107 Rust distintos (694lib/76clc/9creator dentro total),
90Python/fmt/build/Clippy/terminal80x24 y RC. Cuatro unidades UI/App prueban
exportación exacta, entrada sin destino implícito, opciones/modales y stack real
al cancelar/restaurar/revalidar la misma sesión. Native11 incluye siete checks
del main real vivo, uno del main real con endpoint caído y tres del fixture/
historia; query editada muestra40/99 tras borrar MSGKEY explícitamente. Ninguna
lectura modifica bytes. Regresión de selección23 PASS, conteos separados.

Primer compile focalizado no ejecutó tests por acceso privado al helper y
Response no Clone; helper compartido pub(crate) sólo bajo cfg(test), factory de
respuestas separadas. Primer core fmt/buildPASS, Clippy señaló dos clones
innecesarios; cambiados a slice::from_ref sin relajar lint. Logs se conservan.
No nueva metadata, protocolo, permiso ni API de producto. El checkpoint nuevo
se restaura independientemente y queda registrado fuera del árbol de fuentes.
