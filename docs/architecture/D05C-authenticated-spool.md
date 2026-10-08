# D05C — Spool autenticado y writers sintéticos

El servicio admite contenido UTF-8 inline mediante `L400SPOOL OUTQ(LIB/OUTQ)
KEY(clave) NAME(nombre) TEXT('contenido')`. No importa archivos del spool local,
stdout ni PRTF. `.spool/state.json` privado v1 conserva número monotónico, UID,
perfil, SessionId, job opcional, identidad durable de OUTQ, clave, contenido,
SHA256, estado y receipt. Ausencia de job interactivo no fabrica un vínculo.

Cada operación vuelve a NSS y autoridades actuales bajo read lock de catálogo,
guard kernel y journal/cancelación. Biblioteca requiere *USE. Admisión requiere
*CHANGE de OUTQ; lectura propia *USE, cambios propios *CHANGE; acceso/control de
archivo ajeno y hold/release de OUTQ requieren *ALL. Son reglas del subconjunto
Linux/400, no equivalencia con todas las autoridades IBM i. La identidad peer
no admite overrides por USER, ruta, variable de entorno o token de sesión.
Sustituir el ID de OUTQ niega acceso a archivos anteriores; listados filtran lo
no autorizado y consultas directas niegan. No reparan metadata durante lectura.

`WRKSPLF` admite OUTQ/SPLF opcionales; `DSPSPLF`, `HLDSPOOL`, `RLSSPOOL`,
`CHGSPLFA STATUS(*READY|*HELD)` y `DLTSPLF CONFIRM(*YES)` usan SPLF numérico
durable. `WRKOUTQ`, `DSPOUTQ`, `HLDOUTQ`, `RLSOUTQ` exigen OUTQ explícita.
Default de admisión READY/HELD se interpreta expresamente; SAVED u otro valor
falla. Gate de cola privado es independiente de metadata histórica local.
Readers sin estado no crean almacén. Máximo 64 filas por consulta, 65536 bytes
por payload, 4096 archivos, 1024 colas/writers y snapshot 16 MiB; sin truncado,
evicción o purge automático. La clave idempotente es por cola de admisión,
UID/perfil: retry idéntico conserva origen/estado; conflicto falla; cancelado
limpia payload y no resucita con retry. SHA/clave y receipt histórico permanecen.

Wrappers FFI con runtime configurado remiten al servicio y conservan errores
sin fallback a rutas locales. CRTOUTQ/DLTOUTQ autenticados permanecen pendientes
y fallan expresamente; la ruta local no se convierte en implementación remota.
La TUI dedicada de spool todavía usa backend local; F4 genérica describe el
subconjunto y sus diferencias. No se declara integración de la vista local.

El núcleo trusted `Store` no autentica por sí mismo. Writers sólo aceptan
`Destination::Synthetic`, identificador opaco sin interpretación de ruta/red.
No hay activación remota, daemon de impresión, exportación o destino inferido.
El caller trusted configura writer/owner explícitamente. Claim monotónico
persiste Writing y liga spool/digest/destino antes de devolver contenido;
hold de cola/archivo excluye claims. Complete exige receipt exacto y persiste
Delivered con evidencia del claim; no implica prueba externa de impresión.

Reopen convierte Running/Writing a Interrupted durable antes de devolver store.
Un intento incierto bloquea todos los writers de esa OUTQ; no se adopta/reenvía
ni ofrece requeue automático. Reconcile explícito exige receipt exacto para
Delivered, o cancela y limpia contenido sin receipt. No puede deshacer una
salida externa. El fixture offline escribe un destino create-new privado,
sincroniza y abandona sin ack; otro proceso cruza digest/claim y reconcilia sin
reescribir salida. No certifica pérdida de energía ni entrega exactamente una
vez. Writer autenticado con revalidación antes de cada efecto sigue pendiente.

Almacén valida propietario/permisos privados, enlace único, no symlink, lease,
dev/inode, versión, monotonicidad, referencias, digests y receipts coherentes.
Commit atómico sincroniza archivo/directorio; error incierto en persistencia
poisoned bloquea consultas/mutaciones hasta reapertura y validación. No importa
snapshots de otro catálogo ni repara corrupción por inferencia.

F05/R11 completos conservan routing, retención, activación/reconciliación
operacional, drivers reales, consultas/exportación/impresión y UI autenticada.
Destinos reales y retención operacional requieren definición expresa. F07 PRTF,
G05/A05–A07, full/kernel/instalación e ISO final permanecen pendientes.
