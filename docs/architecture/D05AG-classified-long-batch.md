# D05AG — batch clasificado con presupuesto de ejecución extendido

2026-10-12. Continúa D05AF: permite jobs mayores a30s con JOBD/CLS explícita y
presupuesto lógico AS declarado en cola/subsistema. No acepta G05/full ni duración
ilimitada. TIMEOUT sigue siendo extensión Linux/400 de tiempo transcurrido; no es
CPUTIME ni MAXTMPSTG de IBM, ni política automática de retención por CPU.

L400CRTCLS conserva defaults CPUSEC20/MEMMB2048/TIMEOUT30 y formato v1 para
TIMEOUT<=30. Una solicitud explícita TIMEOUT31..120 produce v3. Las clases v1/v2
siguen limitadas a30; sus bytes/digests no cambian. L400REVCLS produce un objeto
nuevo v3 al extender el plazo o revisar una clase v3; conserva previous y el
objeto original inmutable. CPU1..20 y memoria64..2048MiB no se amplían.

Scheduler12 admite política de clase1..120. Migra1..11 con sus límites históricos;
rechaza sin reescritura una política>30 en esquema antiguo. El presupuesto efectivo
sigue siendo mínimo entre host capturado y clase. Subir TIMEOUT no amplía el techo
del host ni el presupuesto capturado de jobs/series ya admitidos. Metadata52
actualiza ayuda contextual; protocolo runtime1 sigue intacto.

La cola con presupuesto AS exige clase explícita en admisión y reserva MEMMB al
claim durable Starting; Queued/Held no consumen reserva activa. Libera al confirmar
salida real. Recuperación conserva política/reserva sin replay
automático de activos. Autorización, routing y revalidación de identidad permanecen.

Cuatro tests nuevos cubren versiones/defaults, revisión inmutable, recuperación y
rechazo de smuggling, admisión clasificada/reserva/liberación con proceso nativo.
La sonda PostgreSQL opta host45s y CLS45s/MEM64/CPU1, declara presupuesto de cola128,
rechaza job sin JOBD y comprueba una reserva de 64 MiB durante la
ejecución. La finalización normal devuelve el saldo reservado a cero.
Al interrumpir SQL queda reservado hasta la revisión del resultado y el
acuse explícito de un operador autorizado. Consultar la [prueba PostgreSQL](D05E-batch-postgresql-probe.md)
para el recorrido de cancelación, conciliación y reinicio.
