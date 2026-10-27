# Desarrollo vigente por bloques — 27/10/2026

Punto de partida del mapa: `56efe90c0ea8519761befa6131e86d9d6efc8964`,
[974 pruebas del corte anterior](preliminary-integrated-regression-20261026.md).
El [plan maestro R01–R15/F01–F13](implementation_plan.md) sigue siendo el alcance;
los cierres históricos no certifican familias completas ni una instalación.
La instrucción vigente es desarrollar hasta completar el plan según IBM i,
sin levantar las denegaciones, autorizar infraestructura ni ampliar los futuros.

| Orden / circuito | Estado de desarrollo y próximo cierre concreto | Evidencia y dependencia |
| --- | --- | --- |
| 1. R02/R05: registro calificado | D05DB/DC ya tienen registro y consultas. **D05DD implementa** conversión conjunta state/sessions/pools y herramienta stdin→candidato. **D05DE cierra** consultas/autoridades/decodificación de consola y comparación legacy de JOBD/routing sin alterar bytes/digests. Quedan escritores/admisión/bootstrap17 y creadores calificados/versionado de definiciones y otros sidecars; no se activa17. | Codecs y CLI reales; documentos, IDs de proceso y memberships sintéticos. La migración instalada/dispatch está excluida, distinta de este componente sin I/O de stores. [D05DD](../architecture/D05DD-coordinated-cold-registry.md) y [D05DE](../architecture/D05DE-qualified-registry-consumers.md). |
| 2. R08/R09: Context2 COBOL | **D07FI cerrado** para funciones propias enlazadas: proveedor/admisión/Registration, Host/JobLoan/grafo y callbacks tipados con presupuesto/A3E2 y caller único. No se registra un *MODULE arbitrario ni se amplía el perfil sin argumentos. |210 pruebas del corte (148 core/62 SQL), GnuCOBOL real y motor sintético. [D07FI](../architecture/D07FI-context2-resource-graph.md). El destino todavía debe aportar sus builds/funciones revisadas y admisión; ejecución instalada excluida, distinta del código ahora conectado. |
| 3. R07: motor y datos uniformes | Puertos y soporte PostgreSQL actual existen; el driver Db2 real y su aceptación aún faltan. Persistencia PF/LF/SQL tipada y garantías globales no se completan con drivers sintéticos. | Insumo esencial: SDK/cliente exacto con hash, LI/LA/notices, API y soporte de la plataforma objetivo verificables. [Lista vigente](db2-driver-prerequisites-20261024.md). No adquirir/instalar/aceptar términos o cambiar motor unilateralmente. |
| 4. R10/R11: DDS/operación de salidas | Parsers, bindings, pantallas/reportes, creadores y spool tienen perfiles finitos. Condicionamiento/opciones/indicadores/SFLCTL y operación completa de destinos/retención siguen parciales. | Faltan textos primarios completos de posiciones/conectores de condiciones, keywords condicionables y relación SFL/SFLCTL/visibilidad/limpieza/página. [Frontera DDS](../architecture/D07DG-dds-conditions-sflctl-spec.md). No inferir reglas de extractos ni reintentar403. |
| 5. R03/R05/R06/R12: autoridades y operación | Objetos, autoridades, jobs/colas, pools lógicos y mensajes tienen implementaciones por componentes. Lifecycle/precedencia AUTL, recursos físicos y políticas/retención/contabilidad operativas siguen parciales. | Diferenciar código que falta de enforcement multiUID/cgroups o administración real, que no están habilitados por esta orden. Mantener políticas existentes; ninguna fixture concede acceso. |
| 6. R13/R14: guardar/restaurar y mantenimiento | Hay componentes, inspección de contenido PTF, observación JRN y planificación. Faltan consistencia/recuperación global y PTF firmado/apply/remove operativo. | F09 permanece detenido; no se reconstruye el ensayo ni se hace equivalente. PTF necesita envelope/algoritmo/trust/lifecycle estables; una firma IBM de objetos no define el archive local. No claves/confianza/activación por inferencia. |
| 7. R01/R04/R08/R09/R15 y F10–F13: cierre preliminar/producto | Consola SSH/TUI, comandos CL, fuentes/builds/debug local y lenguajes C/COBOL/RPG/SQL/servicios funcionan en subconjuntos documentados. Más semántica/ABI/ILE general no está implementada por afirmar OS/400. | Integración de código restante se separa del set revisado del destino y de instalar→signon→aplicación/datos/pantalla→batch→persistencia/IPL. ISO/full/ARM64 y Alpine/musl requieren aceptación real, sin ejecutarla por esta orden. |

Los bloqueos de SDK/plataforma, textos DDS y operaciones denegadas impiden declarar
el plan completo; no impiden avanzar las unidades independientes con contrato.
Las pruebas de esta tanda se registran por comando/perfil sin sumar las974
históricas. SLS/LIC/TIMI permanecen en análisis, TN5250 y Code for IBM i futuros.
No cambios de host/credenciales/licencias, instalación, merge, tags, deploy o CI.
