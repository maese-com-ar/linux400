# F05–F13: brechas y próximo hito usable, 21/10/2026

Contraste desde D07AK `aa00156040866a80aa1c9a9350bbf8bddd38026e` con el plan
original y el [inventario por circuitos](f05-f13-circuit-inventory-20261020.md).
Todas estas fases siguen parciales: muchas verificaciones locales no equivalen
a aceptación de una ISO completa.

| Prioridad / circuito | Ya cerrado localmente | Brecha relevante y siguiente paso |
| --- | --- | --- |
| 1. F11 con F07/F05: aplicación de referencia | Fuentes catalogadas; C/CL/COBOL, módulos/copybooks; jobs, CPF, DTAQ/DTAARA y spool sintético probados por separado. D07AI–AK completan controles CL concretos. | **D11A elegido:** cierre de órdenes reproducible desde fuentes, compilación real, aritmética decimal, batch y recibos, reparación/reintento y reinicio. Aporta un circuito usable, sin otra ampliación de sintaxis secundaria. Es un subconjunto de la aplicación clientes/artículos/pedidos/stock del plan §8; D11B/C implementan entradas PF/SQL y stock/informe transaccionales, aún sin calificación nativa. Antes de ampliar clientes/artículos/cabecera-detalle-stock generales, integrar y corregir ese circuito. |
| 2. F06/F09: recuperación y migración | Captura/restauración fría independiente de mensajes, DTAQ, DTAARA, spool/writers y envoltorios de catálogo. | Falta checkpoint consistente catálogo/DB/jobs/mensajes/spool/writers, journaling y replay coordinados, migración y prueba de fallo/powerloss. Desarrollar el contrato entre componentes; los ensayos con PostgreSQL actual requieren su servicio autorizado disponible. No sustituirlo por una base privada. |
| 3. F07/F08: lenguajes e interfaz | C/CL/COBOL y módulos acotados; edición de fuentes, terminal y vistas de trabajo verificadas localmente. | RPG/SQL, ABI/ILE general, módulos/servicios restantes, DSPF/PRTF y circuitos de usuario completos. El informe D11A es spool textual autenticado, no una implementación PRTF. |
| 4. F05/F10/F12/F13: operación | Límites, políticas, historial, prioridades/aging, JOBPTY/RUNPTY y administración tienen parciales con fixtures y evidencias específicas. | Recursos/cgroups reales, registry/políticas/retención integral, multiusuario/roles independientes, menús/administración y mantenimiento firmado requieren completar sus contratos y aceptación. No extender fixtures UID actual a una afirmación multiUID. |
| Aceptación externa transversal | SignOn histórico; core Rust/Python y circuitos nativos privados. | ISO: autenticación, C, SBMJOB/WRKACTJOB, PostgreSQL, instalación, persistencia e IPL juntos; ARM64 con RestrictSUIDSGID real, BPF/ZFS/cgroups, soak y powerloss. No ejecutados aquí por hardware/acceso; no modificar el host ni trasladar pruebas a Andrex. |

Tras D11A, priorizar una brecha de integración de persistencia/recuperación que
acerque la aplicación de referencia al hito original, con presupuesto y contrato
verificables. No marcar F11 completa por un dataset fijo ni producir una alternativa
de almacenamiento para esquivar dependencias. No incorporar el alcance diferido
a v2. La publicación autorizada sigue en la WIP existente y PR17 draft/develop;
sin merge, tags, release, deploy ni nuevos controles CI.

Continuación Andrex: [D11B](../architecture/D11B-order-close-persistence.md)
implementa un modo DB optativo con stock e informe pendiente transaccionales y
recuperación explícita de salida/control. Sólo tiene chequeos ligeros de contrato;
PostgreSQL, reinicio y compilación nativa quedan para la batería posterior.
Las entradas siguen siendo copybook sintético; F11/F06/F09 permanecen parciales.

[D11C](../architecture/D11C-order-close-pf-input.md) incorpora ORDERS por batch,
lectura PF/SQL antes del cálculo COBOL y una sola unidad hasta stock/informe.
44 chequeos ligeros con transporte simulado; PostgreSQL y toolchain real siguen
sin calificar. Límite de tres filas, clientes/artículos/pedidos generales y
recuperación coordinada aún abiertos: no cierra F11/F06/F09.

[D11D](../architecture/D11D-order-close-recovery-evidence.md) exige proceso peer
nuevo antes de atribuir recuperación a un reinicio y prepara dos cierres batch
solapados con oráculos de efecto/recibo. 41 pruebas de evidencia offline PASS;
concurrencia y recuperación PostgreSQL NO EJECUTADAS. La franja de build pertenece
a RENT; siguiente dependencia: integrar D11C y pasar el gate rápido antes de push.

Actualización21–22/10: [D11E](../architecture/D11E-andrex-native-integration.md)
califica el subconjunto secuencial PF/SQL/COBOL y sus reaperturas en un laboratorio
PG autorizado nuevo, sin sustituir aceptación del sistema instalado. Concurrencia
no observada, deadline batch y RC completo abiertos; no push ni cierre F11/F06/F09.
El checkpoint D11D anterior ya no describe el estado actual de las pruebas PG.

[D11F](../architecture/D11F-concurrency-batch-rc.md)22/10 califica concurrencia PG
real del cierre (dos backends bloqueados/efecto único/jobs persistentes), corrige
el oráculo batch1s y pasa RC completo sin instalación. Cierra los blockers D11E;
F11/F06/F09 siguen parciales. Siguiente trabajo original: cortes internos y contrato
de recuperación coordinada, luego ampliar clientes/artículos/cabecera-detalle-stock
generales y restantes lenguajes/interfaz/operación, sin sumar sintaxis secundaria.
