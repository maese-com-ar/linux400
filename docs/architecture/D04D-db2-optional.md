# D04D — PostgreSQL actual; Db2 Community opcional

Decisión vigente del usuario,19/10/2026: «ah, ok, veno que no anda en ARM64,
sigamos con postgres y pongamos eso como un feature posible» (conversación
Sentinel_fddea5fb517481918a37432ae8726c6c).

Se mantiene PostgreSQL como backend actual del servicio integrado de SQL/registro,
con configuración explícita y contratos D04/D03/D07 vigentes; sled permanece en
la ruta existente sin database-config. No se inicia desacople, instalación ni
migración Db2. Db2 Community real, para aprendizaje no productivo, queda como
posibilidad futura opcional. No se lo convierte en requisito para completar el
backlog original ni en una migración aprobada.

La frase sobre ARM64 no se registra como incompatibilidad absoluta. El hallazgo
es que no hay ruta nativa verificada para el despliegue evaluado; tampoco están
calificados Alpine/musl, la versión/edición concreta, licencia/redistribución,
recursos, driver y permisos de instalación. No se atribuyen otras limitaciones
al producto sin verificación oficial y prueba real.

Se conserva sin modificar la propuesta histórica fuera del árbol Git:
`evidence/db2-transition-proposal/PROPUESTA-DB2.md`; su versión y hash final
están en VERIFICATION.json de esa carpeta. Su estado de ejecución fue supersedido por
esta decisión: es material para una eventual evaluación, no trabajo autorizado
ahora. No se acepta ni instala una edición por el hecho de existir la propuesta.

La limpieza de una única caché antigua fue aprobada y completada separadamente;
fuentes y respaldos quedaron verificados. Ninguna limpieza adicional se infiere
de esta decisión. Continuación: brechas locales originales con presupuesto y
reserva de espacio, integración futura a develop y sin cambios GitHub/host.
