# D08G — Acceso de operador a revisión de retención

Partida96d3b660d9a592761f8831d212f3155928e8e4af. Pendiente F05/F08 original, sin v2. Metadata75, mensajes9/waits1/MSGF3, backend existente D05AP/D05AV sin cambios.

F6 desde lista DSPMSG sin opciones pendientes consulta DSPOBJD por la sesión vinculada, exige exactamente un *MSGQ con biblioteca/nombre correctos e ID persistente acotado. Proyecta sólo ID/tipo/nombre/biblioteca desde respuesta bien formada, sin fallback local. Abre CommandPrompt compartido L400RTNMSG MSGQ(actual) OP(*PLAN) OBJID(ID visto). No completa KEEP, BEFORE, PLAN, KEY ni CONFIRM y no transmite consulta de retención al abrir. Operador debe elegir cantidad/corte explícitos; backend revalida Admin/UID/NSS/cola antes de plan.

El plan afecta cola completa: filtros DSPMSG/MSGKEY no restringen retención ni se convierten en política. Ayuda F1/F6 debe explicar ese alcance y que lectura no concede Admin. Entrada de cola tiene ayuda propia F1 sin anunciar acciones de filas; F6 no está disponible en entrada, opciones pendientes ni modales. Pending options se conservan y mensaje exige revisarlas/cancelarlas. Error/resultado ambiguo/vinculo cambiado purga vista/preparados como errores actuales, no reconecta/reintenta automáticamente ni lee archivos.

El formulario genérico conserva capacidades existentes de L400RTNMSG: operador puede editar OP y proporcionar manualmente todos los campos de APPLY, que conserva requisitos exactos hash/key/confirmación del servicio. F6 sólo siembra PLAN, no aplica/revisa automáticamente ni adopta política. No cambiar backend, permisos, plazos/defaults, formato, parser, ABI o metadata. Automatismo/UI dedicada de aplicación masiva siguen pendientes.

Pruebas: exportación exacta de tres campos, ausencia de parámetros de política/efecto/filtros; respuesta de catálogo estricta/duplicados/null/tipo/ID/identidad/denegación; opciones/modales sin query adicional; ayuda por contexto; native UID propio/objeto sintético/formulario KEEP requerido/plan actual por cantidad/corte explícitos/historia inmutable, endpoint muerto/canary sin fallback. Fullcore/fmt/build/Clippy/Python/terminal/RC y restore nuevo; no repetir batch35s/restores anteriores.

Sin red/GitHub/cuotas/upload/contenedores/instalación/host/seguridad/credenciales, no PG/ISO/ARM64/full/foreignUID/Oracle aceptados. Todo F05–F13 original permanece abierto, PostgreSQL actual/Db2 futuro.


D08G amendment before implementing retention output: code inspection at cmd_line.rs::render_output shows Paragraph without wrapping/scroll and ResultTable::display horizontal rows; retention PLAN9/11 columns exceed80/132 (ID+64hex hash precede counts). This is a source-review finding, not a claimed executed FAIL. To make F6 operator review usable, add strict read-only vertical PLAN metadata projection, bounded per-number lines and paging in CommandLine only for successful L400RTNMSG OP(*PLAN). Reject ambiguous/malformed results without raw private values, preserve original CPF handling and unrelated command output/keys. No APPLY workflow change, new parser/dependency/metadata/service/storage policy. Meaningful units and actual80/132/paging checks validate full reviewed fields and long number list, with unchanged message bytes.


PASS actual local1113 Rust distintos (694lib/76clc/9creator dentro total),
90Python/fmt/build/Clippy/terminal80x24 y RC. Seis unidades UI nuevas: tres
F6/identidad/contexto (15 variantes negativas dentro de una), dos proyección
estricta/bounds (14 variantes negativas dentro de una), una paginación/F4.
Native12 (8 checks main vivo+1 muerto+3 fixture/historia) con64 mensajes/ACK
reales en namespace sintético, plan desde vista de uno, KEEP0/cutoff máximo
explícitos,80/132/hash/números completos y bytes idénticos. Regresión F4 native11
PASS. Reruns/variantes/RC no se suman. No fallos ejecutados en este incremento;
el clipping previo fue hallazgo de inspección, no un FAIL histórico inventado.

Proyección sólo para respuesta exitosa L400RTNMSG OP(*PLAN), campos9/11 exactos,
ID/KEEP/corte concordantes, hash/cuentas/números ordenados y acotados, sin dump
de valores ambiguos. Otra salida/APPLY conserva tratamiento previo y CPF del
servicio. Formulario puede editar campos existentes; no hay activación implícita.
Checkpoint nuevo restaurado/registrado separadamente; originales siguen abiertos.
