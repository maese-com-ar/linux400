# Preparación COBOL por clave — 28/10/2026, sin calificación Rust

## Base recuperada y alcance

Este Cloud comenzó en `07226f9723f18c8327e992be8f1ae3f6d02a1912`, el main
histórico. El conector GitHub verificó el repositorio privado `1197487873`,
`maese-com-ar/linux400`, y PR17 abierto/draft hacia develop, con head
`737bbdc8020b17c60a9e330224425558c6c4988b`.

El transporte Git recibió `CONNECT tunnel failed, response 403`, también con
la opción de red habilitada. Las lecturas del conector autorizado sí funcionaron.
Se recuperaron por ese conector los objetos faltantes y se verificó cada blob
contra el SHA del árbol remoto, incluidos dos fixtures TZif binarios mediante
la opción base64. Se reconstruyeron los árboles y el objeto commit original,
verificando su SHA, sin crear un commit sustituto de la base. El checkout completo
es shallow en ese commit; no se recuperó su historia anterior. Árbol exacto:
`555350458aa5b70b3793e5637fc35433708a90a5`. `git fsck --full --no-dangling`
pasó sobre esa frontera shallow. El main inicial se conserva en otro directorio.

No se recuperó el Cloud anterior ni sus ocho cambios locales de URLs/workflow.
El checkout reproduce exclusivamente el contenido publicado. `.agents` contiene
dos workflows; no existe `.agents/skills` en esta base. Se leyeron AGENTS,
BRANCHES y el plan vigente antes de editar. No se movieron refs remotas.

## Cambio preparatorio implementado, pendiente de ejecutar

El callback de COBREC1 decodificaba el FD completo para toda operación `>=5`.
La operación5 es READ por clave y el adaptador existente sólo consume
`values[config.key]` para construir `L400RCD OP(CHAIN) ... KEYS(...)`.
Por tanto podía devolver44 antes del envío aunque RECORD KEY fuera válida,
si AMOUNT o su indicador NULL contenían bytes inválidos ajenos a la búsqueda.

`decode_key` recorre los offsets del layout validado, decodifica sólo el campo
RECORD KEY no nullable y entrega una sola entrada. WRITE/REWRITE conservan la
decodificación completa y sus indicadores. No cambian layouts de Context ABI1/2,
el bridge C, el parser, la transacción ni el adaptador de sesión.

Dos regresiones Rust nuevas cubren:

- Clave al principio y después de otro campo; almacenamiento ajeno inválido,
  decimal exacto mayor que2^53, tamaño incorrecto y clave inválida.
- Callback con FD/indicador ajenos inválidos: envío de sólo la clave, copy-out
  NULL que conserva bytes anteriores y rechazo de clave inválida sin otro envío.

`git diff --check` pasó. El intento de
`cargo test --manifest-path rpg_frontend/Cargo.toml --locked --offline cobol_records -- --test-threads=1`
terminó127: `cargo: command not found`. Tampoco hay rustc/rustfmt configurados.
Las consultas normales a static.rust-lang.org e index.crates.io recibieron403.
No se instalaron paquetes del sistema, se alteraron proxies/credenciales ni se
intentó eludirlos. Estas regresiones están escritas, **no compiladas ni ejecutadas**;
no hay PASS funcional ni Clippy/formato Rust certificado en este Cloud.

## DELETE permanece bloqueado, sin habilitar

La investigación distinguió ACCESS SEQUENTIAL de ORGANIZATION SEQUENTIAL: el
perfil existente declara ORGANIZATION INDEXED. El índice de IBM enlaza las
páginas actuales de IBM i7.5 sobre DELETE, Sequential Access Mode y FILE STATUS.
Los extractos del buscador no sustituyen sus reglas completas.

La página DELETE que ya había recibido403 no se reabrió. Las lecturas nuevas
permitidas de estas fuentes también devolvieron403; no se reintentaron:

- [READ Format3](https://www.ibm.com/docs/en/i/7.5.0?topic=statement-read-format-3-random-retrieval).
- [Guía ILE COBOL7.4](https://www.ibm.com/docs/sr/ssw_ibm_i_74/rzase/sc092540.pdf).
- [START7.6](https://www.ibm.com/docs/en/i/7.6.0?topic=statements-start-statement).
- [Sequential Access Mode7.5](https://www.ibm.com/docs/en/i/7.5.0?topic=statement-sequential-access-mode).
- [FILE STATUS7.5](https://www.ibm.com/docs/en/i/7.5.0?topic=values-file-status-key-meanings).

No se atribuye contenido de esas páginas no leídas. El contenido accesible de
IBM COBOL para Linux es otro producto y no califica el contrato IBM i. No se
habilita DELETE ni se inventan status/cursor/locking por analogía. El corte
propuesto sigue siendo DELETE archivo RECORD END-DELETE, ACCESS SEQUENTIAL,
I-O y READ exitoso previo, usando la sesión/transacción del caller.

Antes de habilitarlo faltan evidencia primaria accesible y pruebas del parser,
bridge/ABI1/2 y adaptador real con almacenamiento sintético: rollback, iteración
sin saltos, aislamiento de miembros/jobs, falta de READ, EOF, INPUT, transacción
inactiva, cancelación y resultado incierto sin replay. La operación8 sigue
rechazada y no se desarrolló una ruta alternativa de ejecución.

Los221Rust/45CLI de D05DN son históricos, no repetidos aquí. F09, aceptación
instalada, backend durable17, Db2 real, DDS/SFLCTL completo y políticas/PTF siguen
pendientes con sus restricciones originales. Sin Worker/CALL, módulos nativos,
instalación, Oracle, CI, software factory, promoción, merge o despliegue.
