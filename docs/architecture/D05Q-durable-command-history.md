# D05Q — Historial durable de comandos batch

Continuación cloud de D05P/R05/R06/R11. DSPJOBLOG conserva el resultado final
legacy y agrega una tabla/secuencia de intenciones y resultados observados de
los comandos que cruzan el servicio por la sesión batch autenticada. Cada
intención se persiste antes del despacho; el resultado se persiste después.
CALLs anidados conservan su profundidad y cada resultado refiere su intención.
SNDPGMMSG/L400SPOOL exitosos registran la referencia numérica durable devuelta.
No se duplican argumentos, claves de dedup, texto de mensaje, respuesta ni spool.
El stdout final existente de CALL sigue siendo salida del programa; no se afirma
que ese stdout esté libre de contenido privado.

## Contrato

- Archivo privado por número de job, schema1, identidad de sesión durable,
  secuencias contiguas, resultados únicos compatibles con su comando/profundidad.
- Lectura acotada a256KiB, regular, una referencia, UID del servicio y modo privado;
  sin seguir symlink/FIFO. Schema/identidad/corrupción fallan, nunca lista vacía.
- Máximo1024 eventos; cada intención reserva lugar para su resultado. Alcanzar
  capacidad rechaza despacho antes del efecto, no trunca ni borra historia.
- Escritor serializado con Mutex. Error de persistencia activa barrera batch y
  obliga Interrupted aun si el programa alcanzó salida0. No se reintenta comando.
- DSPJOBLOG usa autorización actual de job; no permite que lectura de MSGQ o
  conocimiento de PID/sesión otorgue lectura del job. Tabla aditiva y texto
  consumido por la vista Log existente; no hay ruta local ante error del servicio.
- Job activo o interrumpido con historia sin salida final es consultable. Las
  intenciones sin resultado quedan visibles; recuperación no inventa resultado,
  no borra eventos, no adopta sesión ni reproduce efectos. Logs legacy sin nueva
  historia se mantienen legibles. Historial nuevo y salida final son archivos
  separados; no representan una transacción atómica con efecto/message/spool.

## Pruebas y alcance

Regresiones: orden anidado/resultado duplicado y referencia; corrupción/identidad
cruzada/hardlink; reserva de capacidad; recorrido de envío INFO y spool por sesión
batch con referencia y ausencia de payload privado, fallo de envío y reapertura;
fallo antes del despacho sin efecto; fallo después del efecto nativo con resultado
incierto y reapertura sin replay. La sonda de mensajes --job-waits consulta el
historial activo, final y después de restart, y rechaza lectura por otro UID.
771 tests Rust/32 suites, cero fallos/ignorados; formato/Clippy estricto pasan.
134 checks nativos PASS; evidencia cloud-f05-command-history-20261010 en
output/validation y checkpoint en resume.

Avance de job logs y recorrido integrado sintético, no job log operacional
completo: eventos de comandos fuera del servicio, mensajes de escape/recepción,
catálogo diagnóstico completo, selección/severidad de logs, jobs interactivos y
aceptación externa siguen pendientes. Contratos de drivers de impresión reales,
retención automática, power-loss y plataforma full no se certifican aquí.
