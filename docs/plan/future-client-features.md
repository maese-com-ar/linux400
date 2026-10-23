# Backlog futuro: Code for IBM i completo y TN5250 TCP/IP

Estado vigente D07CB, 23/10/2026: **DIFERIDOS — FUERA DEL ALCANCE Y CRITERIO DE
CIERRE DE LA VERSIÓN ACTUAL**. No se implementan ahora. La intención futura
del 100% de Code for IBM i y del protocolo TN5250 real se conserva completa.

## Decisión y trazabilidad

1. Andrés incorporó Code for IBM i al 100% (Sentinel_d9b016fdcba881918901118dd4a74362)
   y TN5250 TCP/IP sin winax/SNA/APPC (Sentinel_f3f612406e5c8191bced60baeb119e09).
   D07CA los registró en `0ad4949bb1cee06948ea0661cb5f2e82e63884b0`.
2. Tras el aviso «Los dos requisitos de linux/400 ya quedaron publicados en
   GitHub: compatibilidad completa con Code for IBM i y TN5250 real sobre TCP/IP»
   (Sentinel_cdbc9b75cd80819187f982cd4cb2d48a), Andrés indicó:
   **«guardalo como un feature futura»**
   (Sentinel_cbb31a827b7c819195c11dc670d389eb).
3. Esa instrucción posterior difiere **ambos** features. R16/R17 y A12/A13 son
   IDs reservados para backlog/aceptación futuros. No condicionan la funcionalidad
   ni los gates de la versión actual R01–R15/A01–A11. No se canceló la meta futura
   ni se redujo el 100% a un subconjunto.

| Feature futuro | Intención preservada | Desarrollo/aceptación actuales |
| --- | --- | --- |
| R16 / A12 | VS Code con extensión oficial `HalcyonTechLtd.code-for-ibmi`: 100% de sus funciones reales contra Linux/400. Sin fork, mocks o funciones deshabilitadas para simular el 100%. | Diferido. Sólo análisis e inventario; extensión real no instalada/ejecutada y cierre semántico/runtime pendiente. |
| R17 / A13 | TN5250 real sobre TCP/IP, interoperable con cliente real, sin winax/SNA/APPC. La TUI SSH no se presenta como protocolo TN. | Diferido. No codec, servidor, listener ni aceptación de cliente implementados por estas tandas. |

## Material útil conservado

- [Análisis R16/R17 y pin oficial](client-compatibility-requirements-20261023.md):
  Code for IBM i 3.0.13, commit `371833c4322563f109beb7003ad96aa32127f48f`,
  VSIX/JAR verificados en D07CA; fecha/versión deben actualizarse antes de retomar.
- [Inventario](client-compatibility/codefori-3.0.13-inventory.json),
  [matriz futura A12](client-compatibility/codefori-3.0.13-acceptance.tsv) y
  [generador](../../scripts/plan/inventory_codefori.py). Las 2.096 filas son índice
  estructural, no porcentaje funcional ni cierre semántico.
- [Especificaciones/brechas TN5250](../architecture/TN5250-requirement-and-gaps.md)
  y [36 casos futuros A13](client-compatibility/tn5250-acceptance.tsv).
  Todos permanecen `NOT_EXECUTED`, con alcance futuro explícito.

La revisión semántica se detuvo al recibir el diferimiento. No produjo un nuevo
catálogo funcional publicable ni código de protocolo. Las notas parciales quedan
preservadas como evidencia local, sin ejecutarlas como código del producto.
Se registran estos hallazgos para evitar repetir errores al retomar:

| Hallazgo de fuente oficial fijada | Implicación para la futura matriz |
| --- | --- |
| [IFSFS](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/src/filesystems/ifsFs.ts): `copy`/`rename` no hacen operación, `watch` devuelve disposable y `delete` lanza no implementado. | No atribuir CRUD/watch completos por presencia de métodos. Los comandos reales de browser para copiar/mover/borrar son otras entradas y sí deben inventariarse. |
| [QSysFS](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/src/filesystems/qsys/QSysFs.ts): `rename`/`watch` inertes, `delete` no implementado; read/write/stat/directorios tienen lógica real. | Distinguir el límite upstream de una funcionalidad real de miembro/browser; no inventar pruebas positivas de capacidades ausentes upstream. |
| [CustomEditorProvider](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/src/editors/customEditorProvider.ts): guardar inválido falla; SaveAs/revert/backup/undo/redo no soportados. | Inventariar validación/callbacks reales y errores explícitos, sin contar cada método como feature positivo. |
| [webpack](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/webpack.config.js#L73) fija `process.env.DEV=false` en producción; harness requiere además `base_testing=true`. | No confundir comandos/fixtures de desarrollo con funcionalidad aceptada del VSIX publicado. Mantener sus condiciones trazadas, sin exclusiones arbitrarias para reducir 100%. |
| [Password API](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/src/api/password.ts): cambio de credencial usa `QSYS/QSYCHGPW` por exec directo. | Dependencia adicional que no capturaba la lista léxica CL previa; semántica/acceso requieren decisión y aprobación, sin ejecutar ni cambiar credenciales por el análisis. |

## Condiciones para retomarlos en el futuro

La planificación futura deberá cerrar el catálogo semántico completo de funciones,
precondiciones, modos/dominios, dependencias, resultado observable y pruebas reales.
El manifiesto y una búsqueda de declaraciones no prueban todo el comportamiento
dinámico del VSIX, sus callbacks, compañeros ni Mapepire/JDBC/JAR. Ninguna fila
estructural o suite sintética se usa como porcentaje de aceptación.

D11/D12 quedan como decisiones futuras: canal SSH de desarrollo frente al perfil
interactivo restringido; QSYS/IFS/CCSID y servicios Db2 **for i** (distintos de
PostgreSQL y Db2 Community/LUW); CL/toolchains/EVFEVENT/debug; codec Telnet/TN,
pantalla/campos/AIDs/modelos/encoding y sesión. TLS/autenticación, puertos,
servicios, licencias y credenciales requieren autorización específica antes de
activación. No hay calendario ni aprobación de esos cambios por este backlog.

No se reintenta la fuente IBM 403 ni se usa otra identidad/ruta para eludirla.
El 502 de otro PDF sigue registrado como fallo de transporte; no fue necesario
reintentarlo. SLS/LIC/TIMI y el circuito F09 detenido, incluidas rutas equivalentes,
continúan excluidos. Db2 conserva su estado previo como objetivo pendiente; este
diferimiento no decide el motor de la versión actual ni lo declara opcional.

## Continuidad de la versión actual

Se retoman los [R01–R15/A01–A11](implementation_plan.md) y el
[corte de alcance original](scope-cut-20261023.md), con su evidencia real.
D07BZ ya cerró los componentes locales de navegación multifuente/revisión/build;
no se repiten ni se sustituyen por otra variante. Quedan R08/G07 instalados,
depuración nativa/SQL/I/O y contratos ABI/ILE, además de los demás circuitos
parciales. Cada pendiente debe separarse por sus dependencias reales: no todos
están bloqueados por F09 y no todos son sólo pruebas externas.
