# Features futuros R16/R17 — Code for IBM i completo y TN5250 TCP/IP real

Estado vigente D07CB, 23/10/2026: **DIFERIDOS / FUERA DE LA VERSIÓN ACTUAL**, por instrucción posterior del usuario «guardalo como un feature futura» (Sentinel_cbb31a827b7c819195c11dc670d389eb). Se conserva la intención futura del 100% y TN5250 real, no se cancela. [Backlog y prioridad](future-client-features.md). No son criterios de funcionalidad/cierre actuales y se detiene su implementación.

Análisis histórico D07CA, 23/10/2026. Base de Linux/400 inspeccionada:
`847050209b167dcf31e1cf28492b09b297adc5fa` (D07BZ). Este documento cambia los
requisitos y su trazabilidad; no certifica interoperabilidad ni activa servicios.

## Intención futura conservada y trazabilidad histórica

| ID | Fuente explícita de Andrés, 23/10/2026 | Capacidad y aceptación futuras, diferidas |
| --- | --- | --- |
| R16 | Sentinel_d9b016fdcba881918901118dd4a74362: «la solucion es funcional cuando desde vscode con el extension `ext install HalcyonTechLtd.code-for-ibmi` […] logra cubrir al 100% la funcionalidad de la extension»; referencia indicada: <https://github.com/codefori/vscode-ibmi>. | Cuando se retome R16, su meta exige que la extensión oficial real funcione al **100%**, con resultados correctos contra Linux/400. A12 futura, fuera del cierre actual; no basta un fork, demo, subconjunto, mocks, features deshabilitadas o tests de componentes. |
| R17 | Sentinel_f3f612406e5c8191bced60baeb119e09: «linux/400, debe implementar el protocolo TN5250 sobre TCP/IP, prescindiendo de winax sna/appc». | Implementar servidor/protocolo TN5250 real por TCP/IP y demostrar interoperabilidad con cliente real. A13 futura, fuera del cierre actual; sin dependencia de winax/SNA/APPC. Una TUI por SSH no lo satisface. |

R16/R17 quedan en backlog futuro, separados de R01–R15 y A01–A11 actuales.
No reabren ni condicionan ahora G07/G11/G12/G13. Cuando se retomen requerirán
requisitos/diseño propios y resolverán sus conflictos de interoperabilidad,
sin reducir el 100% a un subconjunto. Los gates actuales y requisitos ISO/full
conservan su estado real: el diferimiento tampoco convierte pruebas pendientes
de la versión actual en PASS.

No se autoriza por inferencia SLS, LIC/TIMI, compatibilidad binaria IBM, el circuito
F09 detenido ni una ruta equivalente. No se cambian SSH, permisos, autenticación,
credenciales, licencias, bibliotecas del host, puertos o servicios por registrar
estos requisitos. El trabajo y sus pruebas permanecen en Codex Cloud.

## Referencia reproducible del cliente

Se inspeccionó el código oficial y la [release 3.0.13](https://github.com/codefori/vscode-ibmi/releases/tag/3.0.13),
última release GitHub no preliminar observada en esta revisión:

| Elemento | Referencia fijada |
| --- | --- |
| Extensión | `HalcyonTechLtd.code-for-ibmi`; publisher del manifiesto `halcyontechltd` |
| Fuente oficial | Tag `3.0.13`, commit `371833c4322563f109beb7003ad96aa32127f48f` |
| VSIX publicado | `code-for-ibmi-3.0.13.vsix`, 4.242.385 bytes |
| SHA256 VSIX | `3681be914274d675bc1ccf26f78b1072a1f00556bed8563fbbd14b904bec6cae` |
| VS Code declarado | `engines.vscode = ^1.90.0`; versión/plataforma efectivamente usadas deben registrarse al aceptar |
| Mapepire empaquetado | `mapepire-server-2.3.5.jar`, SHA256 `41b1cfa67778ac204426f1dda0b51bd3f45fe3b89c91121d968660140acc0876` |
| Licencia observada en fuente | MIT; observación documental, sin cambiar licencias del proyecto ni instalar/distribuir dependencias |

Se compararon identidad, versión, engines y contribuciones del VSIX con el tag;
coinciden. El digest descargado coincide con el asset de la release y el JAR con
la firma del código. No se instaló, activó ni ejecutó el VSIX/JAR. La página de
[Marketplace](https://marketplace.visualstudio.com/items?itemName=HalcyonTechLtd.code-for-ibmi)
confirma la identidad, pero su versión actual no quedó acreditada por la página
extraída. Antes de A12 se registra la versión realmente instalada. Si difiere de
3.0.13, se actualizan pin, inventario, diferencias y pruebas: fijar una referencia
no autoriza congelar una versión vieja para ignorar funcionalidades posteriores.

## Inventario completo del manifiesto y trazabilidad del código

- [JSON detallado](client-compatibility/codefori-3.0.13-inventory.json): manifiesto,
  comandos, condiciones, menús/vistas/teclas/lenguajes, configuraciones/esquemas,
  registros de providers/eventos, declaraciones públicas, dependencias, comandos
  remotos, tipos de objetos, rutas y módulos con SHA256 y enlaces al commit oficial.
- [Matriz A12 por entrada](client-compatibility/codefori-3.0.13-acceptance.tsv): ID
  estable, función/declaración, familia, prueba, estado y brecha. Todos los estados
  son `NOT_EXECUTED`. Cada ID enlaza el detalle/condiciones/evidencia en el JSON.
- [Generador de lectura estática](../../scripts/plan/inventory_codefori.py): exige
  checkout limpio del commit y VSIX exactos, sin ejecutar código upstream.

Se enumeran las **150 contribuciones command**, 339 demás contribuciones,
122 entradas de esquema, 32 acciones por defecto y 10 plantillas de acciones
locales. Se indexan 113 módulos TypeScript (92 de producción), 276 sitios de
registro/eventos, 216 sitios de operaciones remotas, 23 identificadores SQL/API,
48 comandos CL confirmados por plantillas/QSYS, 91 códigos de tipo de objeto y
47 entradas de dependencias npm de runtime fijadas por el lock. Los 62 tokens CL
léxicos incluyen observaciones, no son todos comandos ejecutados. Cinco comandos
de comparación registrados dinámicamente se expandieron desde su lista finita;
los 150 comandos declarados tienen registro trazado.

Las **2.096 filas estructurales no son 2.096 funcionalidades independientes ni
un denominador de porcentaje**: incluyen tipos, campos de interfaces, eventos,
declaraciones internas, duplicaciones y referencias de test. El generador no es
un AST TypeScript ni prueba de alcance dinámico. Conserva firmas, condiciones,
expresiones dinámicas y hashes de todos los archivos para revisión de cierre.
El inventario es exhaustivo sobre las contribuciones del manifiesto y sirve de
índice de fuente; el cierre semántico/runtime de APIs, condiciones, callbacks y
dependencias aún requiere revisión y ejecución real del VSIX. Esa tarea sigue
abierta en A12, sin rebajar el 100% solicitado ni declarar exhaustividad semántica
por una expresión regular. Los tests upstream indexados tampoco son aceptación.

## Funciones, contratos remotos y brechas

Enlaces de fuente siguientes fijados todos al commit anterior. Cada fila comprende
**todas** sus entradas/variantes del JSON, no sólo el ejemplo de esta tabla.

| Familia y superficie funcional | Dependencias/protocolos observados | Linux/400 actual y brecha para A12 |
| --- | --- | --- |
| Conexiones, perfiles, login, password/key/agent, SecretStorage, URI open/sandbox, reconexión/cancelación, configuración remota/local y eventos | [IBMi](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/src/api/IBMi.ts), node-ssh: autenticación SSH, exec/shell/SFTP, home/temp, bootstrap PASE y SQL; handlers `src/uri` | `scripts/runtime/l400-session.sh` rechaza exec/argumentos/SFTP y exige PTY para TUI. La sesión interactiva existente no es un endpoint compatible. Decisión de canal/autoridad pendiente; no se relaja aquí. |
| SQL, jobs SQL y componentes, consultas/catálogos | [Mapepire](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/src/api/components/mapepire/index.ts), [SSHSQLJob](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/src/api/components/mapepire/sshSqlJob.ts): Java/JAR, JSON-lines por SSH exec en modo single o modo servidor HTTP de mapepire-js; conexión JDBC `technique: tcp` | No endpoint Mapepire/JDBC-IBM-i/QSYS2/SYSTOOLS calificado. PostgreSQL soportado y el objetivo Db2 Community pendiente no equivalen a **Db2 for i**. Db2 LUW no incorpora automáticamente sus servicios/objetos. No forzar PG ni declarar Db2 opcional. |
| Object browser, filtros, LIBL/CURLIB/IASP, bibliotecas, objetos, miembros y acciones/atributos | [IBMiContent](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/src/api/IBMiContent.ts), `Objects.ts`, servicios SQL/CL, 91 códigos de objetos | Catálogo/tipos de Linux/400 son componentes aprovechables; no implementan todo el universo IBM ni las consultas/respuestas del cliente. Autoridad, orden, paginación, atributos y cambios remotos no aceptados. |
| Editar/crear/copiar/renombrar/borrar fuente, fechas/secuencias, registros, CCSID, miembros protegidos/read-only | [QSysFs](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/src/filesystems/qsys/QSysFs.ts), extendedContent/sourceDateHandler: provider `member:`, `/QSYS.LIB`, aliases SQL/overrides, source PF/members, iconv/CCSID | Modelos de fuentes/compiladores locales no proporcionan el provider con semántica IBM observable. Faltan representación, codificación/fechas/longitudes/autoridad y aceptación editar→guardar→reabrir contra target. |
| IFS browser/provider streamfile, CRUD, stat/watch, copia/rename, symlinks/case, compare/diff/download/upload | [ifsFs](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/src/filesystems/ifsFs.ts), SFTP/SSH/PASE, CCSID/attr/setccsid, transferencias y errores | Tener filesystem Linux no acredita el contrato IFS ni el canal SFTP; CRUD/metadata/encoding y errores del cliente reales pendientes. |
| Acciones de compile/run, variables/substituciones, entornos, diagnósticos, listados y joblog/spool | [CompileTools](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/src/api/CompileTools.ts), `actions.ts`, 32 defaults y 10 `LocalLanguageActions`: ILE/QSH/PASE, `QSYS2.QCMDEXC`, EVFEVENT | C/CL/COBOL y RPG locales no aceptan por sí solos CRT/CL/SQL/ILE de las acciones. Cada plantilla requiere fixture positiva compilable, outputs y error navegable reales; rechazar siempre no pasa. Joblog/spool/F09 excluido no se implementa por otra ruta. |
| Deploy local/remoto y Git, ramas, ignore, archivos cambiados/todos, tar/zip, limpieza y compile asociado | [deployment](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/src/filesystems/local/deployment.ts), deployTools/git/env, workspace VS Code y filesystem remoto | No aceptación real con Git/transferencia/delete/deploy desde la extensión. Pruebas sólo con datos sintéticos autorizados; no endpoints ni repos ajenos/productivos. |
| Búsquedas/filtros/results, navegar fuente, comparar, snippets compartidos y lenguaje/actions completion | [SearchTools](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/src/api/SearchTools.ts), grep/pfgrep, miembros/IFS y encodings, views/editor/providers | ORDAPP/source_tools locales cubren componentes distintos. Faltan resultados de búsqueda remota y navegación/edición reales, caracteres, opciones/cancelación y dependencias de lenguajes/snippets. |
| Debug batch/SEP, configuración, certificados, breakpoints/steps/variables, managed debug y vistas | [debug](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/src/debug/index.ts), compañero `IBM.ibmidebug`, IBM i Debug Service, Java, `/QIBM/ProdData/IBMiDebugService`, config/certs/puertos | Debugger RPG puro no equivale al servicio/protocolo IBM ni a su extensión. Arquitectura/licencias/acceso y aceptación pendientes. No instalar certificados, ejecutar setups privilegiados ni iniciar servicios por esta revisión. |
| Terminal PASE y 5250, reset/attention/backspace, tamaño/modelo/mapa/nombre/conexión | [Terminal.ts](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/src/ui/Terminal.ts#L211): SSH `requestShell(xterm)`, luego `/QOpenSys/pkgs/bin/tn5250`, `map=`, `env.TERM`, `env.DEVNAME`, conexión por defecto `+uninhibited localhost` | Se necesitan **cliente tn5250 remoto + servidor TN5250 TCP real**: su salida ANSI viaja por SSH pero el tramo cliente-servidor es TN5250. La TUI actual por SSH no lo sustituye. A12 terminal depende de A13 y de una política de canal aprobada. |
| Menús, keybindings, webviews/editors, configuración/esquemas, ayudas, API pública y eventos para consumidores | [extension.ts](https://github.com/codefori/vscode-ibmi/blob/371833c4322563f109beb7003ad96aa32127f48f/src/extension.ts), instantiate/Instance/CustomUI; 13 entradas API retornadas en activate; condiciones de contexto | El cliente aporta UI, pero sus resultados/callbacks target-dependent deben funcionar contra Linux/400. No basta que aparezca un menú. Dominios/configuraciones/estados condicionales no se excluyen para cerrar el 100%. |

Los 23 identificadores SQL/API observados son: `QSYS.QAFDPHY`, `QSYS.QLICOBJD`,
`QSYS2.ACTIVE_JOB_INFO`, `DATA_AREA_INFO`, `ENVIRONMENT_VARIABLE_INFO`,
`GROUP_PTF_INFO`, `JOBLOG_INFO`, `JVM_INFO`, `LIBRARY_INFO`, `OBJECT_STATISTICS`,
`PARTITION_STATISTICS`, `PROGRAM_EXPORT_IMPORT_INFO`, `QCMDEXC`, `QSQLIBL`,
`QSYUSRINFO`, `SET_PASE_SHELL_INFO`, `SPOOLED_FILE_INFO`, `SYSCOLUMNS`, `SYSFILES`,
`SYSROUTINES`, `SYSTEM_VALUE_INFO`, `USER_INFO_BASIC` (todos con prefijo QSYS2
salvo los dos primeros), y `SYSTOOLS.SPOOLED_FILE_DATA`. `QSYS.LIB` es un espacio
de nombres IFS, no se cuenta como servicio SQL. El código/argumentos y CL exactos
están enumerados en el JSON; esta búsqueda estática no prueba que sea todo SQL
generado dinámicamente en dependencias/JAR. Eso requiere cierre de protocolo real.

Dependencias obligatorias del manifiesto: `barrettotte.ibmi-languages`,
`halcyontechltd.vscode-ibmi-walkthroughs`, `vscode.git`. Debug añade el compañero
condicional `IBM.ibmidebug`, que no puede omitirse para aceptar debug. Los 13 npm
directos, sus 47 entradas de runtime/resolved/integrity y Mapepire están fijados
en el inventario. No se instalaron ni se ejecutaron sus scripts. El JSON conserva la atribución/aviso MIT del índice derivado; no relicencia Linux/400. Los probes `remoteApps` de `IBMi.ts` enumeran setccsid/iconv/attr/tar/ls/uname, openssl, git/grep/tn5250/pfgrep/md5sum/sha256sum/bash/chsh/stat/sort/find y startDebugService.sh en sus rutas IBM, además de probes Java80/11/17/21/OpenJDK11. Son dependencias observadas, no herramientas verificadas en el host ni permiso para instalarlas. Las dependencias
transitivas/servicios son obligaciones de integración y revisión de licencias,
no permiso para generar accesos o aceptar licencias por el usuario.

## A12 futura: ejecución y evidencia previstas

1. Cerrar semánticamente el índice: revisar todos los módulos de producción,
   bindings dinámicos, APIs/export público efectivo, callbacks y comportamiento
   del VSIX empaquetado. Relacionar cada función, condición y dominio soportado
   con su prueba, sin convertir campos/tipos repetidos en porcentaje funcional.
2. Registrar VS Code/OS/arquitectura, extensiones/versiones/digests realmente
   instalados, target/commit/perfil, servicios/puertos y política aprobados.
   Usar únicamente instancia aislada autorizada y datos sintéticos, nunca
   endpoint productivo inferido. Cambios de acceso/seguridad/licencias pendientes
   se resuelven antes de activar esas pruebas.
3. Ejecutar cada comando/contribución/API con precondiciones reales y variantes
   declaradas: vistas/menús/teclas, connected/disconnected, read-only/protected,
   cancelación, error, Unicode/CCSID, nombres/longitudes/IASP, miembros/IFS,
   configuraciones/profiles/envs y rutas locales/remotas. Cubrir particiones
   semánticas y límites definidos; unos valores de muestra no acreditan el dominio.
4. Verificar UI **y** estado independiente en target: bytes/fechas/CCSID de fuente,
   tipos/atributos/objetos, diagnóstico con ubicación, resultados SQL/transacciones,
   deploy/Git, jobs/logs/spool y debug. Para cada acción default/local usar fixture
   de éxito y de error de su lenguaje/comando real. Un stub de respuesta, captura
   o error honesto permanente no pasa una capacidad obligatoria.
5. Ejecutar terminal PASE y 5250 desde la extensión oficial. Capturar negociación
   TN/flujo real además de evidencia visual, teclas y resultado de aplicación.
   Enlazar cada prueba terminal con A13; no atribuir protocolo a un Frame Ratatui.
6. Guardar por ID: procedimiento/fixture, versiones/config, registro y resultado,
   expected/actual independiente, defecto, retest y responsable. `PASS`, `FAIL`,
   `NOT_EXECUTED` y `BLOCKED` deben distinguirse; blocked/no ejecutado no pasa.
   Mantener evidencia mínima única, sin secretos ni copias completas repetitivas.
7. F11 revisa cierre completo y F12 acepta con usuarios independientes. En el futuro R16 completo, cualquier
   función faltante impedirá aceptar ese feature; hoy A12 no condiciona G12/G13. Una
   actualización de extensión reabre diferencias y aceptación afectada. Ningún
   conteo estático, test sintético o subconjunto sustituye el 100% real.

## Decisiones y límites actuales

| Decisión pendiente | Por qué es necesaria / trabajo permitido ahora |
| --- | --- |
| Canal SSH de desarrollo y frontera de autoridad | Incompatibilidad directa exec/SFTP/shell con contrato interactivo actual. Diseñar sin activar/relajar `l400-session.sh`; requerir aprobación específica antes de cambiar acceso. |
| Endpoint IBM-i-facing y motor | Elegir representación QSYS/IFS, servicios Db2 for i, CL/ILE/CCSID, Java/Mapepire y JDBC. Db2 Community pendiente no se declara opcional ni se confunde LUW con for i. No fingir uname/SQL o éxito para conformar al cliente. |
| Toolchains, objetos y debug | Definir interoperabilidad de las acciones reales, EVFEVENT y servicio/compañero de debug, ABI y licencias. Los contratos locales son insumos, no compatibilidad general certificada. |
| Sesión TN5250, modelos, datos y seguridad | [R17 y matriz A13](../architecture/TN5250-requirement-and-gaps.md). Separar codec/protocolo de activación de listener, identidad, TLS y certificados. |
| Dependencias de F09 y aceptación instalada | Joblog/spool/ejecución o recuperación que toquen la operación detenida siguen excluidos y bloqueados. No extraer ni reformular una ruta equivalente. Documentar brecha no la resuelve. |

Estado D07CB: **features diferidos por el usuario**, con registro/análisis D07CA conservados; comprobación estática de
pin/VSIX/inventario **PASS**. A12/A13 reales **NOT_EXECUTED**; R16/R17 no implementados/aceptados y fuera del cierre actual.
No se atribuye todo bloqueo a F09: faltan servidor TN, transporte/codec, servicios
IBM, política de acceso y debug por razones arquitectónicas propias. SLS/TIMI
permanecen excluidos. Db2 y aceptación instalada/ISO/full permanecen pendientes.
