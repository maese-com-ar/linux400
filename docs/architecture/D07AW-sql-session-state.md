# D07AW — Sesión parametrizada y SQLSTATE

Incremento original F07/R09 sobre D07AV. El crate autónomo sql_session implementa
despacho de una sentencia precompilada, validación de resultados y SQLSTATE.
Su núcleo depende de un Driver; PostgreSQL/libpq es un feature opcional, sin
dependencias Rust de registry ni cambios de biblioteca host.

D04D sigue siendo la decisión documentada: PostgreSQL actual, Db2 opcional.
Esta tanda no fija un destino definitivo, migra datos o certifica Db2.
Los marcadores host ahora se conservan como fragmentos SQL y slots neutrales:
el driver los renderiza. El campo query anterior es sólo un preview PostgreSQL
compatible; Session no lo usa para otros drivers. Esto no traduce automáticamente
el SQL escrito por el usuario entre dialectos.

## Contrato de sesión

Driver identifica el backend, renderiza placeholders y recibe parámetros TEXT
opcionales con metadata de tipo. Mantiene una sesión física del caller.
Session valida declaraciones de entrada/salida antes de enviar, liga parámetros
sin interpolarlos y consume sólo una respuesta completa. Los otros drivers deben
normalizar sus resultados a las representaciones del host binder, sin inferir
autoridad, nombres catalogados o identidad de job desde el texto SQL.

SELECT INTO requiere la cantidad exacta de columnas y una fila. Cero filas
devuelve 02000 y conserva hosts; más de una devuelve 21000. NULL sin indicador
devuelve 22002 local; coerción inválida, 22000. No hay modificaciones parciales.
DML exitoso devuelve 00000 y affected_rows, incluso si modifica cero filas;
no se inventa un resultado de consulta. Los fallos locales tienen origen
Session/HostBinding/Dialect, separado del backend.

SQLSTATE valida cinco bytes ASCII mayúsculos alfanuméricos, conserva códigos de
vendor sin listas PostgreSQL excluyentes y nunca analiza mensajes localizados
para inferir el código. Si el driver no tiene un código estructurado, se conserva
None. El significado de clase/código sigue la [documentación SQLSTATE](https://www.postgresql.org/docs/17/errcodes-appendix.html).

Effect distingue NotSent, Completed, ServerReported y Unknown. Completed significa
respuesta recibida, no commit de una transacción. Unknown impide enviar nuevas
peticiones por la misma sesión; no se reconecta, repite, confirma, revierte o
repara automáticamente. El caller debe inspeccionar la situación por el contrato
operativo correspondiente. No se prueban caídas ni se entra al circuito F09.

No se ejecuta todo el cuerpo RPG ni se asigna una variable SQLSTATE implícita:
el caller recibe Completion/Failure explícitos al ejecutar un plan. Las guardas
de D07AV siguen rechazando emitir un programa nativo RPG que contiene SQL.

## Driver opcional PostgreSQL/libpq

Feature postgres-libpq, calificado sólo para Linux y libpq17+ con SONAME
libpq.so.5. Puede recibir ownership exclusivo de un PGconn existente, o conectar
a una cadena explícita suministrada por el caller. No descubre destinos, genera
credenciales o arranca un servidor. connect_timeout se pasa como opción de
conexión; no representa un timeout global de ejecución de sentencias.

Verifica, al adjuntar y antes de cada despacho: conexión válida, modo bloqueante,
sin pipeline/petición en vuelo, standard_conforming_strings=on y
client_encoding=UTF8. Consulta metadata reportada por libpq; no emite SET.
Una transacción idle válida o fallida se conserva. No hay BEGIN/COMMIT/ROLLBACK
implícitos. Drop libera únicamente la conexión cliente cuyo ownership recibió;
el caller debe conservarla durante el ciclo de vida necesario.

PQsendQueryParams entrega valores separados, con resultados de texto. Se solicita
single-row mode y se espera el resultado terminal antes de ligar hosts; un error
posterior a una fila descarta los valores locales. Lee el SQLSTATE estructurado
del campo C, no del campo S de severidad. Código inválido/ausente o respuesta
inválida no se presentan como éxito ni como un error confirmado del servidor.
Referencias primarias: [parámetros](https://www.postgresql.org/docs/17/libpq-async.html),
[filas](https://www.postgresql.org/docs/17/libpq-single-row-mode.html),
[campos de error](https://www.postgresql.org/docs/17/protocol-error-fields.html),
[estado de conexión](https://www.postgresql.org/docs/17/libpq-status.html).

Límites del núcleo: 256 columnas, celda4096 bytes, resultado131072 por defecto;
configuración validada con máximos. Libpq libera cada PGresult. Al recibir una
segunda fila, columnas incompatibles, exceso o stream incompleto, deja la sesión
no utilizable, sin drenar/repetir una petición de tamaño desconocido. Los límites
se verifican al recibir la celda del cliente: no certifican cgroups, memoria
interna libpq, trabajo del servidor o duración máxima. No se envían señales,
cancelaciones o acciones a procesos del host.

## Evidencia Cloud, 23/10/2026

PASS: 49 pruebas, 13 nuevas y 36 regresiones frontend; Clippy -D warnings y
formato. Núcleo sin features compilado, sin requisito libpq por defecto.
La biblioteca host existente cargó y reportó versión cliente170011 (17.11),
sin abrir conexión. Se corrigió un hallazgo de Clippy y se reforzó la
clasificación conservadora de respuestas sin SQLSTATE/protocolo.

Los 12 casos de contrato usan un driver de respuestas predefinidas, rotulado
NO DATABASE. Comprueban renderizado por otro estilo, placeholders en literales,
tipos/NULL, cardinalidad, SQLSTATE, límites, no actualizaciones parciales y
ausencia de sentencias de transacción/reintentos ocultos. No evalúan SQL y no
son pruebas de un motor. La prueba de carga libpq tampoco es una consulta.

NO EJECUTADO: postgres_live, ignorado por defecto y por esta calificación.
No se identificó un endpoint sintético existente autorizado: psql/pg_config
ausentes de PATH, socket PG estándar de /tmp ausente y sin configuración DB
identificada en los directorios run/data relevados del proyecto. Eso no demuestra
que no exista un servidor en otra ruta. El socket del runtime F09 no se usó.
No se probaron ni cambiaron identidades/credenciales para conseguir acceso.

La prueba live requiere L400_SQL_AUTHORIZED_TEST_DSN explícito; sólo usa SELECT
de constantes/NULL, parámetros y un error SQL sintético, sin objetos persistentes.
No correrla por inferencia, sin verificar antes destino y autorización.
Db2: driver no implementado y backend NO VALIDADO. No hay prueba de consulta
PostgreSQL ni de cursores/transacciones reales en este cierre.

## Integración pendiente

Integrar un Driver sobre la conexión autorizada del job/servicio actual, sin
sustituirla por otra conexión libpq ni perder su contexto. El cliente PostgreSQL
existente del servicio no se cambió. Definir cursores, ownership, no-data,
transacciones y resultados inciertos con las reglas originales, antes de añadir
operaciones. El Driver neutral permite otros backends; no certifica traducción
de dialectos, tipos o comportamiento Db2.

Cinco archivos F09 intactos, operación previa detenida sin reintentos. Sin
runtime/historial/jobs, catálogo/CALL/ILE instalado, terminal/spool, ISO/full,
ARM64 o pruebas de interrupción. Libxml212/209 heredado sin resolver, XML no
validado. Bibliotecas host intactas; sin nuevos backups, PR editado, merge,
tags o CI externo.
