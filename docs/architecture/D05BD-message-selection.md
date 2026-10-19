# D05BD — Selección explícita de mensajes

Partida a57bc62d9f10706e6b8c79ec16638410c88beac6, metadata74, mensajes9, waits1, MSGF3. Pendiente original F05/F08; no alcance v2.

DSPMSG añade MSGTYPE(*ALL|*INFO|*DIAG|*INQ), ATTENDED(*ALL|*YES|*NO), SEV(0..99) como nivel mínimo inclusivo, default ALL/ALL/0. RCVMSG comparte exactamente la selección en RMV(*NO), antes de elegir el retenido más antiguo, conservando MSGKEY explícito, espera 0..30 y reautorización en cada sondeo. Formato decimal ASCII, no signo/espacio/fracción/estrella. Filtro sólo reduce selección autorizada; no cursor ni efecto de lectura. DSPMSG MSGKEY excluido mantiene error cerrado indistinguible de inexistente; RCVMSG devuelve EMPTY/TIMEOUT como antes.

RCVMSG RMV(*YES) admite sólo selección neutra ALL/ALL/0, MSGKEY numérico y KEY explícitos; rechaza filtro no neutro antes de consultar/confirmar, también para recibos retirados. No cambia ACK, retención, digest, límites, C ABI/10 columnas RCVMSG o 9 columnas DSPMSG; sin nuevas variables de salida.

TUI analiza el mismo selector antes de leer, conserva filtros en F5/activate/detalle y revalidación previa a reply/ACK/delete; muestra selección activa. Rechaza resultado fuera de selección y purga datos como los errores existentes. Cambio concurrente de atención invalida acción preparada. Confirmaciones siguen siendo por número/origen/KEY, sin filtros en llamadas de efecto. F4 compartido conserva argumentos vía metadata75; no requiere formulario nuevo. Recorrido de menú con argumentos ya pasa por CommandLine, no hay evidencia de pérdida; corrección de observación previa registrada.

Pruebas: matriz pura de tipo/atención/umbral, rechazo estricto; servicio lectura sin cambios, igualdad DSPMSG/RCVMSG, espera por arribo coincidente, consumo/retirado rechazados sin efecto; TUI sesión compartida/refresco/revalidación; fixture nativo UID propio, C/CL/CLI/TUI/metadata y reinicio. Fullcore/fmt/clippy/Python/terminal/localRC y restauración independiente de nuevo checkpoint. No repetir batch35s/restores antiguos.

No red/GitHub/cuotas remotas/upload, instalación, contenedores, host/seguridad/credenciales ni PG/ISO/full/ARM64/foreignUID. Las obligaciones originales permanecen abiertas y los bloqueos se conservan.


Implementación local: `messaging::Selection`, filtro aplicado antes de búsqueda
en ambos comandos; TUI reutiliza parser/predicado y emite sólo argumentos no
neutros. SEV acepta una o dos cifras ASCII, ceros iniciales dentro de ese límite
se canonizan (00 neutro,09 mínimo9). Metadata75; snapshots sin cambio.

PASS1103 Rust/90Python/build/fmt/Clippy/terminal y RC local; native23 verifica
C/CL/CLI/TUI80/132, arribo concurrente/timeout y reinicio/recibos retirados.
Los fixtures sintéticos de UID distinto prueban autorización interna solamente;
no ejecución real bajo otro usuario. Incidentes/correcciones iniciales quedan
en evidencia y resume. El resto original F05–F13 y aceptación instalada siguen
abiertos; la restauración del nuevo checkpoint se registra separadamente.

Regresiones actuales PASS: severidad32, backup29, usuarios29, metadata44,
auditoría31 y política21; hashes de binarios/logs registrados sin sumar reruns.
