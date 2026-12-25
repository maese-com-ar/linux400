# D11A — Cierre de órdenes desde fuentes catalogadas

El hito F11 de una aplicación de referencia necesitaba conectar los componentes
ya calificados de F05/F07: sus pruebas aisladas no demostraban un circuito de
negocio reproducible. D11A agrega el [kit de cierre de órdenes](../../examples/order_close/README.md)
y un importador autenticado, sin ampliar otra vez la sintaxis CL.

`l400-order-close-demo` primero carga y valida las cuatro fuentes regulares,
UTF-8, de 1 a 30000 bytes, sin NUL ni enlaces finales. El modo predeterminado es
offline. `--install` exige RuntimeSession configurada; crea una biblioteca nueva,
edita miembros con revisión, compila ORDSVC y CLOSE con módulos/copybook explícitos
y crea ORDRUN al final. Un fallo conserva objetos parciales y detiene la secuencia;
una biblioteca existente no se adopta ni reemplaza. No hay fallback local.

El driver CL somete una espera DTAQ opcional y llama al main COBOL. Este valida
argumentos y cada línea mediante el módulo C, calcula importes decimales y construye
un informe completo antes del primer efecto de negocio. El módulo C publica por
L400SPOOL, registra un recibo en el joblog y actualiza LASTRUN. Sólo se aceptan
recibos Ready/Held/Delivered; estados cancelados o inciertos se rechazan. Un fallo
posterior a publicar se conserva como Failed con efecto parcial explícito.
La reparación y el reintento son deliberados; las claves deduplicadas conservan
contenido e identidad productora y no se convierten en una transacción global.

PASS local: formato, build offline, Clippy, 1302 Rust, 125 Python y terminal;
311 entradas Rust/Cargo congeladas. Los 27 artefactos anteriores conservan bytes y
modos; sólo se agrega el ejecutable importador. El ensayo nativo tiene 32 controles:
preflight, importación/compilación real, hold/restart/release/WRKACTJOB, oráculo
decimal completo, control/log, errores CPF y MONMSG, reintentos, efecto parcial,
reparación, entrega sintética con recibos, cancelación y conflicto de datos,
recompilación explícita y reinicio sin replay. Los fallos iniciales de fixture
quedan registrados: CHAR máximo 2000, MSG de SNDDTAQ, padding CHAR64 y visibilidad
de tombstones cancelados. No se relajaron contratos del servicio. PASS328controles de nueve regresiones
y RC compuesto10,849s con el core congelado.

El respaldo conserva las cadenas anteriores. La recuperación por componentes
usa seis binarios/biblioteca del ZIP D05CE, el clc D07AK ya recuperado y el nuevo
importador desde su overlay independiente. El kit se materializa desde el árbol
Git recuperado, junto con los dos scripts del gestor de artefactos: seis archivos
físicos, todos los blobs/modos/SHA del árbol verificados por el almacén independiente.
Los resultados concretos de regresión, RC y restauración se registran en el cierre
Cloud de D11A; no se contabiliza la repetición como nuevos casos.

Alcance parcial de F11/F07/F05, requisitos R09/R11 y aceptación A03/A05–A07.
Datos sintéticos en copybook, sin PF/SQL de negocio, stock, RPG, DSPF/PRTF,
ABI general, impresión externa o mantenimiento firmado. Sin cambios de protocolo,
CMD87, C ABI, políticas, límites, Cargo.lock, workflows ni rootfs. La prueba con
GnuCOBOL cacheado no certifica su presencia en la ISO instalada. ARM64 protegido,
PostgreSQL actual, Oracle, BPF/ZFS/cgroups/multiUID, IPL y soak siguen pendientes.
