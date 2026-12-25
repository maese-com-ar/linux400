# Linux/400 command matrix

## Cómo leer el catálogo

En el sistema instalado, usá la [guía por rol](cheetsheet.md) y consultá la
definición activa con `DSPCMD CMD(WRKUSRJOB)`. Para buscar por prefijo usá
`WRKCMD CMD(WRK*)`. La ayuda y F4 comparten con el servicio los
[parámetros de los trabajos](architecture/D08C-runtime-job-metadata.md).

El número **116** identifica la versión del esquema. El arreglo compilado
[`COMMAND_METADATA`](../libl400/src/cmd.rs) contiene 190 nombres distintos.
Estos son los niveles declarados por `linux400_level()` en `0be8d35fa85e`.

| Nivel | Definiciones | Cómo interpretarlo |
| --- | ---: | --- |
| L1 | 5 | GO, SIGNOFF, STRPDM, STRSEU y PWRDWNSYS tienen funciones de terminal. Las rutas directas pueden rechazarlas. |
| L2 | 157 | Implementación parcial. Comprobar los parámetros y el ámbito del servicio. |
| L3 | 28 | Ruta operativa en su alcance documentado. Comprobar autoridad y contexto. |

Para el trabajo autenticado, el servicio ajusta nueve definiciones.
Son L400DSPSESSIONLOG, WRKSYSSTS, WRKACTJOB, WRKJOB, WRKJOBQ,
HLDJOB, RLSJOB, ENDJOB y SBMJOB. Los
[metadatos de ejecución](../libl400/src/cmd/runtime_jobs.rs) y los del
catálogo base conservan el mismo nombre. Los permisos pueden limitar las
filas de una sesión. Las opciones de menú y de rescate, como la consulta
de mantenimiento o la recuperación del disco, tienen recorridos propios.
La [matriz de verificación](plan/verification_matrix.md) identifica las
pruebas necesarias para la aceptación de cada función.

## Servicio instalado · catálogo 116

El catálogo 116 admite bibliotecas de datos con archivos, áreas y colas.
La comprobación exige todos los miembros y una huella independiente. La
recuperación de una publicación interrumpida consulta la decisión SQL.

El catálogo 115 admite [colas FIFO y con clave](BACKUP_RESTORE.md#colas-de-datos-con-el-servicio-activo)
en `SAVOBJ`, `DSPSAVF` y `RSTOBJ`. La cola debe estar desocupada.

El catálogo 114 incluye [autoridades especiales](OPERACION.md#autoridades-especiales)
para la sesión interactiva. F11 en WRKUSRPRF permite revisar y sustituir la
lista con control de UID y revisión global.

El catálogo 113 incorpora [cambio explícito de UID](BACKUP_RESTORE.md#recuperar-permisos-de-un-perfil-que-cambió-de-uid)
en `DSPSAVF`, `RSTOBJ` y `RSTLIB` para un permiso privado del mismo perfil.

Esta tabla distingue las rutas autenticadas de las entradas históricas de
`l400cmd`. Los niveles describen la ruta indicada. [Guía del operador](OPERACION.md).

| Comando | Ruta, autoridad y límite | Prueba en los perfiles instalados |
| --- | --- | --- |
| `CRTAUTL`, `DSPAUTL`, `DLTAUTL` | L2. [Lista privada en QSYS o PostgreSQL](architecture/D03B-authorization-lists.md), `DOMAIN(*DATABASE)` para PF y LF, revisión confirmada para el borrado sin destinos. | `installed_catalog_probe.py` |
| `ADDAUTLE`, `CHGAUTLE`, `RMVAUTLE` | L2. Miembros por perfil y UID. `GRTOBJAUT` y `RVKOBJAUT` con AUTL enlazan y separan objetos. | `installed_catalog_probe.py`, `installed_authority_probe.py` |
| `SAVOBJ`, `DSPSAVF`, `RSTOBJ` | L2. Un área permanente, cola desocupada o PF en un archivo privado. Administrador interactivo con autoridad y SQL inactivo. *SAVSYS permite verificar sólo con identidad original. SHA-256 y restauración confirmada sin reemplazo. [Procedimiento](BACKUP_RESTORE.md#área-de-datos-con-el-servicio-activo). | `installed_save_probe.py`, `installed_file_save_probe.py`, `installed_uid_probe.py` |
| `SAVLIB`, `RSTLIB` | L2. Una [biblioteca de datos](BACKUP_RESTORE.md#archivos-y-bibliotecas-de-datos) con PF, LF, áreas y colas. Requiere el contenedor original vacío al restaurar. | `installed_file_save_probe.py`, `installed_restore_decision_probe.py` |
| `DSPUSRPRF`, `CRTUSRPRF` | L2. Mostrar por USRPRF o crear por WRKUSRPRF F6 y F10. Se exige QSECOFR y *ALL sobre el comando, WRKUSRPRF y L400OPS. *SECADM permite consultar un operador por nombre. | `installed_services_probe.py`, `installed_profile_probe.py` |
| `CHGUSRPRF`, `DLTUSRPRF` | L2. USRPRF, UID y CONFIRM(*YES). Cambiar STATUS(*DISABLED/*ENABLED), contraseña por F7 o SPCAUT y REVISION por F11. La baja lógica permanente exige un perfil previamente deshabilitado. Se conservan jobs, titularidad e historial. | `test_profiles.py`, `installed_profile_probe.py`, `installed_services_probe.py` |
| `WRKUSRPRF` | L2. Lista o `USRPRF(nombre)` para el administrador interactivo con *ALL sobre WRKUSRPRF y L400OPS. En la consola de QSECOFR, F6 y F10 crean un operador local con grupo opcional. La contraseña viaja por un canal privado fuera del comando. | `installed_services_probe.py`, `installed_profile_probe.py`, `terminal_client.py` |
| `WRKSYSVAL`, `CHGSYSVAL` | Consulta L3. Cambio L2 con autoridad, revisión vigente y trabajo SQL inactivo. | `installed_operations_probe.py`, `installed_console_probe.py` |
| `L400OPS`, `DSPLOG` | L2. Estado para operadores. Consultas delegables de historial, diagnóstico y red. Cambios de SSH y prueba de red para la consola autorizada. Un segundo IPL descarta una prueba sin confirmar. | `installed_services_probe.py`, `installed_operations_probe.py` |
| `PWRDWNSYS` | Acción de terminal instalada. Requiere la sesión local de QSECOFR y *ALL sobre el comando. El supervisor revalida la sesión al confirmar. | `test_ci_iso_install.py`, `terminal_client.py` |
| `CPYSPLF`, `CHGSPLFA` | L2. La exportación exige acceso al spool y al PF de destino. La retención impide la eliminación antes del vencimiento. | `installed_export_probe.py` |


Metadata78/D07U: `DSPPGM PGM(LIB/PGM) DETAIL(*BINDING)` consulta fuentes y
módulos capturados con versiones/IDs/hashes, sin resolución actual. Requiere
*ALL del PGM y *USE de biblioteca/CMD, nivelL2/partial; sin cambios/reparación.
[Contrato](architecture/D07U-program-bindings-view.md).


Metadata77/D07T: `CRTCLMOD MODULE(...) SRCFILE(...) SRCMBR(...) ENTRY(...)`
crea módulos CL text-v1 por el worker autenticado; `CRTPGM` conserva fuente C
principal y admite MODULE explícitos C/CL. Nivel L2/partial, descriptor sin
autoridad/firma propia, permisos e identidad actuales y revalidación previa
a publicación. [Contrato](architecture/D07T-catalog-cl-modules.md).


Metadata70/D05AX/D08B: WRKUSRJOB USER(*CURRENT|*ALL|perfil) selecciona por UID NSS
actual sin conceder autoridad, integra catálogo/F4/CLI/CL/TUI. DSPCMD/WRKCMD por
servicio consultan readonly el catálogo QSYS compilado vigente con autoridad
actual y metadata estricta; no ejecución ni comandos dinámicos. La etiqueta AUTH
filtra requisito declarado, no grants. [Contrato](architecture/D05AX-named-user-jobs.md).

Metadata68/D05AU: RCVDTAQ keyed admite RCVFMT(*HEX)/MAXLEN0..64512 con comprobación
antes de peek/retiro, sin skip de entrada grande. Waits keyed legacy/binarios
liberan catálogo entre polls y refrescan binding NSS/permisos/ID; recibo legacy9
campos intacto, binario agrega MAXLEN. [Contrato](architecture/D05AU-keyed-bounded-receive.md).

Metadata57/D05AI: SNDDTAQ admite exactamente uno de MSG o DATAHEX, este último
1–64512 bytes binarios. C/COBOL extrae DATA_HEX/KEYHEX mediante
l400_result_hex_field desde el resultado guardado, sin nuevo receive ni retry.
Recibo keyed exacto; FIFO conserva recepción legacy lossy. [Contrato](architecture/D05AI-binary-queue-abi.md).

Metadata55/catalog7: `L400JRNRCV` crea, lista, consulta historial y retira por
nombre/ID confirmado receivers sellados del PF. `L400DSPJRN RCVID(id)` consulta
su metadata con *ALL actual. [Contrato](architecture/D04B-journal-receivers.md).
Extensión L2/partial: no purga el journal fuente ni acredita replay/backup.

Metadata54/R07: `L400DSPJRN FILE(lib/pf) FROMSEQ(1) MAXENT(128)` es extensión
Linux/400 L2/partial: sólo metadata confirmada, PF permanente PostgreSQL y `*ALL`
actual. [Contrato](architecture/D04A-journal-observation.md). No es `DSPJRN`
IBM ni administración de receivers/retención/replay/checkpoints.

Continuación 2026-10-11, metadata45: [D05Y](architecture/D05Y-ibm-outq-ownership-rename.md) incorpora CHGOBJOWN directo y RNMOBJ OBJTYPE(*OUTQ) NEWOBJ(...) para colas sintéticas vacías, incluidas registradas. Nivel partial: ACL legacy conservadora, mismo LIB, recuperación conjunta; sin destinos reales ni gate aceptado. L400RNMOUTQ conserva OBJID/CONFIRM revisados.

Continuación metadata46: [D05Z](architecture/D05Z-keyed-data-queue-equality.md) añade CRTDTAQ SEQ(*KEYED)/KEYLEN, KEYHEX en send/read/display, EQ y PEEK explícito. Partial sled, sin conversión, comparaciones restantes/UI específica pendientes; no gate aceptado.

Metadata47/D05AA: DSPDTAQ estructurado keyed distingue atributos sin selección y filas EQ con KEYLEN/KEYHEX/KEYORDER. Consola F8 selecciona clave y conserva el filtro revisado en efectos. NE/LT/LE/GT/GE continúan pendientes de regla de selección multi-key verificada.

D05AB/metadata48: RCVDTAQ admite EQ/NE/LT/LE/GT/GE con menor clave binaria calificante, FIFO entre iguales y respuesta estructurada con clave elegida. Vista EQ preservada; ABI general/colación IBM y gates pendientes.

Metadata49/D05AC: DSPDTAQ estructurado acepta seis operadores y filas con clave real para relacionales; TUI F8/Tab conserva umbral, confirma primera actual y valida recibo. Matriz cloud parcial, G05 completo abierto.

Metadata50/D05AD: vistas de jobs incluyen observación de proceso verificada por PID/boot/start, CPU acumulada y RSS estimado; TUI conserva comando activo/histórico. No recursos agregados ni aceptación full.

## Inventario histórico de las rutas directas

La tabla siguiente conserva la clasificación de las rutas de desarrollo
y las referencias de la fase inicial. Para confirmar la disponibilidad en
la terminal instalada consultá las secciones anteriores y la
[guía de operación](OPERACION.md).

Fuente: `libl400/src/cmd.rs`, `libl400/src/bin/l400cmd.rs`, `libl400/src/ffi_commands.rs`, TUI y scripts de test; continuaciones verificadas en `docs/plan/resume.md` hasta2026-10-18.

Niveles: L0 `planned`, L1 `stub-visible`, L2 `partial`, L3 `operational`, L4 `ibmi-shaped`, L5 `release-gated`.

Regla de fase 0: ningun comando V1 puede devolver `CPF0000` desde placeholder. Los gaps quedan como L1/L2 y deben fallar con `CPF9898`, `CPF0001` u otro CPF claro.

Referencias IBM i 7.6 usadas por las etiquetas de `ibm_source`:

- Objects and libraries: https://www.ibm.com/docs/en/i/7.6.0?topic=language-objects-libraries
- Library lists: https://www.ibm.com/docs/en/i/7.6.0?topic=libraries-library-lists
- IBM i commands / interacting with the system: https://www.ibm.com/docs/en/i/7.6.0?topic=i-interacting-system
- Command catalog: https://www.ibm.com/docs/en/i/7.6.0?topic=product-i-commands
- Object security: https://www.ibm.com/docs/en/i/7.6.0?topic=libraries-security-considerations-objects
- Work management: https://www.ibm.com/docs/en/i/7.6.0?topic=setup-i-work-management
- Printer output: https://www.ibm.com/docs/en/i/7.6.0?topic=operations-working-printer-output
- Data queues: https://www.ibm.com/docs/en/i/7.6.0?topic=procedures-using-data-queues
- Database files: https://www.ibm.com/docs/en/i/7.6.0?topic=concepts-database-files

| Command | ibm_source | linux400_level | implemented_path | tui_path | test_gate | owner |
| --- | --- | --- | --- | --- | --- | --- |
| L400JRNRCV | Linux/400 extension | L2 partial | authenticated service -> sealed catalog event copies / explicit retention | generic command/F4 and structured tables | PostgreSQL/authority drivers `--journal --journal-receivers` | data/recovery |
| L400DSPJRN | Linux/400 extension | L2 partial | authenticated service -> PostgreSQL committed metadata snapshot | generic command/F4 and structured result tables | `test_runtime_database.py --journal`, `test_runtime_authority_domain.py --journal` | data/recovery |
| WRKSYSSTS | Interacting with the system | L3 operational | `l400cmd` -> `l400_wrksyssts` | System panel/status | `cargo test -p l400`, `test_release_rc.sh` | work-management |
| WRKACTJOB | Work management | L3 operational | `l400cmd` -> `l400_wrkactjob_spec` | Jobs | `cargo test -p l400`, `cargo test -p os400-tui` | work-management |
| WRKJOB | Work management | L3 operational | `l400cmd` -> `l400_wrkjob` | Job detail | `cargo test -p l400` | work-management |
| WRKJOBQ | Work management | L3 operational | `l400cmd` -> `l400_wrkjobq` | Jobs | `cargo test -p l400` | work-management |
| HLDJOB | Work management | L3 operational | `l400cmd` -> `l400_hldjob` | Jobs | `cargo test -p l400` | work-management |
| RLSJOB | Work management | L3 operational | `l400cmd` -> `l400_rlsjob` | Jobs | `cargo test -p l400` | work-management |
| ENDJOB | Work management | L3 operational | `l400cmd` -> `l400_endjob` | Jobs | `cargo test -p l400` | work-management |
| WRKSYSVAL | Interacting with the system | L3 operational | Authenticated runtime, operator clock, storage and revision | GO DEFINE, option 1 | `installed_operations_probe.py`, `cargo test -p os400-tui` | runtime |
| CHGSYSVAL | Interacting with the system | L2 partial | Interactive service owner and command *ALL, explicit revision | WRKSYSVAL with F10 review | `cargo test -p l400 service::system_values`, `installed_console_probe.py` | runtime |
| DSPLOG | Job message queues / logs | L3 operational | `l400cmd` -> `l400_dsplog` | Logs | `cargo test -p os400-tui` | runtime |
| DSPCMD | IBM i commands | L3 operational | `l400cmd` -> `l400_dspcmd` | Command prompt/System panel | `cargo test -p l400` | command-surface |
| WRKCMD | IBM i commands | L3 operational | `l400cmd` -> `l400_wrkcmd_spec` | Command prompt/System panel | `cargo test -p l400`, `test_no_v1_silent_stubs.sh` | command-surface |
| CRTCMD | IBM i commands | L2 partial | `l400cmd` -> `l400_crtcmd` | Command prompt | `cargo test -p l400` | command-surface |
| WRKUSRPRF | User profiles | L1 stub-visible | `l400cmd` -> `l400_wrkusrprf` emits `CPF9898` in this FFI path | Users screen has separate basic flows | `test_no_v1_silent_stubs.sh` | security |
| WRKSPLF | Printer output | L3 operational | `l400cmd` -> `l400_wrksplf`; normalizes spool files as `*SPLF` with metadata/auth manifest | Spool | `cargo test -p os400-tui`, `test_phase1_object_core.sh` | spool |
| WRKOUTQ | Printer output | L3 operational | `l400cmd` -> `l400_wrkoutq` | Spool/outq | `cargo test -p os400-tui` | spool |
| CRTOUTQ | Printer output | L3 operational | `l400cmd` -> `l400_crtoutq` | Spool/outq | `cargo test -p l400` | spool |
| DLTOUTQ | Printer output | L2 partial | `l400cmd` -> `l400_dltoutq` | Spool/outq | `cargo test -p l400` | spool |
| DSPSPLF | Printer output | L3 operational | `l400cmd` -> `l400_dspsplf`; displays formal `*SPLF` metadata | Spool | `cargo test -p os400-tui`, `test_phase1_object_core.sh` | spool |
| CHGSPLFA | Printer output | L2 partial | `l400cmd` -> `l400_chgsplfa`; updates `*SPLF` status metadata | Spool | `cargo test -p os400-tui` | spool |
| DLTSPLF | Printer output | L2 partial | `l400cmd` -> `l400_dltsplf` | Spool | `cargo test -p os400-tui` | spool |
| PWRDWNSYS | Interacting with the system | L1 stub-visible | `l400cmd` -> `l400_pwrdwnsys` guarded/dry-run path, FFI fallback emits `CPF9898` | Power down screen | `test_no_v1_silent_stubs.sh` | runtime |
| SBMJOB | Work management | L3 operational | `l400cmd` -> `sbmjob` | Submit job | `test_workload_demo.sh` | work-management |
| WRKOBJ | Objects and libraries | L3 operational | `l400cmd` -> `l400_wrkobj` over `object.rs` and library-list resolver | Object browser | `test_phase1_object_core.sh` | object-runtime |
| DLTOBJ | Objects and libraries | L3 operational | `l400cmd` -> `l400_dltobj` with authority and confirm | Object browser delete | `test_phase1_object_core.sh` | object-runtime |
| CPYOBJ | Objects and libraries | L3 operational | `l400cmd` -> `l400_cpyobj` over `object.rs` | Object browser copy action | `test_phase1_object_core.sh` | object-runtime |
| DSPOBJD | Objects and libraries | L3 operational | `l400cmd` -> `l400_dspobjd` with metadata display | Object detail | `test_phase1_object_core.sh` | object-runtime |
| CHGOBJD | Objects and libraries | L3 operational | `l400cmd` -> `l400_chgobjd` updates text/attribute | Object browser/detail action | `test_phase1_object_core.sh` | object-runtime |
| DSPOBJAUT | Security considerations for objects | L2 partial | Displays object authorities with a runtime authority check | Object authority screen has separate read flow | `libl400/tests/command_contract.rs`; integration qualification pending | security |
| GRTOBJAUT | Security considerations for objects | L2 partial | Grants explicit/public authority and maintains the manifest and UID projection | Object authority gap | `libl400/tests/command_contract.rs`; integration qualification pending | security |
| RVKOBJAUT | Security considerations for objects | L2 partial | Revokes an explicit/public grant with an administrative authority check | Object authority gap | `libl400/tests/command_contract.rs`; integration qualification pending | security |
| CHKOBJAUT | Security considerations for objects | L2 partial | Checks a named profile against the existing authority evaluator | Object authority gap | `libl400/tests/command_contract.rs`; integration qualification pending | security |
| CHKOBJINT | Objects and libraries | L3 operational | `l400cmd` -> `l400_chkobjint` validates type/auth manifest/core metadata, `REPAIR(*YES)` recatalogs | Object detail gap | `test_phase1_object_core.sh` | object-runtime |
| DSPPOLICY | Current QSYS/CMD *USE | L2 partial | Authenticated SCOPE(*RUNTIME), live service and CALL child limits, bound loader metadata only | Bound-session F4/F5 policy view; no ambient full claim | `test_runtime_policy_view.py`, policy/guard Rust units | F05/F08 complete policies/enforcement remain open |
| DSPAUD | Current actor UID; ALL requires QSYS *ALL | L2 partial | Authenticated SCOPE(*CATALOG), completed namespace metadata, filters/cursor and bounded fail-closed reader | Bound-session audit F4/F5 | `test_catalog_audit_view.py`, audit reader units | Full security/denial/user/data journal and retention remain open |
| CRTLIB | Objects and libraries | L3 operational | `l400cmd` -> `l400_crtlib` creates `*LIB` with owner, public auth, `CRTAUT` metadata | Library screen create | `test_phase1_object_core.sh` | object-runtime |
| WRKLIB | Objects and libraries | L3 operational | `l400cmd` -> `l400_wrklib` | Library screen | `test_phase1_object_core.sh` | object-runtime |
| DSPLIB | Objects and libraries | L3 operational | `l400cmd` -> `l400_dsplib` | Library detail | `test_phase1_object_core.sh` | object-runtime |
| DLTLIB | Objects and libraries | L2 partial | `l400cmd` -> `l400_dltlib` with authority | Library screen gap | `cargo test -p l400` | object-runtime |
| ADDLIBLE | Library lists | L3 operational | `l400cmd` -> `l400_addlible`, runtime session/job store plus env contract | Session library list UI | `test_phase1_object_core.sh` | library-list |
| RMVLIBLE | Library lists | L3 operational | `l400cmd` -> `l400_rmvlible`, runtime session/job store plus env contract | Session library list UI | `test_phase1_object_core.sh` | library-list |
| CHGLIBL | Library lists | L3 operational | `l400cmd` -> `l400_chglibl`, runtime session/job store plus env contract | Session library list UI | `test_phase1_object_core.sh` | library-list |
| DSPLIBL | Library lists | L3 operational | `l400cmd` -> `l400_dsplibl` | Session library list UI | `test_phase1_object_core.sh` | library-list |
| CHGCURLIB | Library lists | L3 operational | `l400cmd` -> `l400_chgcurlib`, runtime session/job store plus env contract | Session current library UI | `test_phase1_object_core.sh` | library-list |
| RNMOBJ | Objects and libraries | L3 operational | `l400cmd` -> `l400_rnmobj` with authority | Object browser rename | `test_phase1_object_core.sh` | object-runtime |
| CRTPGM | Program objects | L2 partial | Configured service compiles C source members; direct legacy path emits `CPF9898`. This is a Linux/400 extension, not module binding. | Module binding pending | `test_service_compilation.py` | toolchain |
| CRTCLPGM | CL commands/toolchain | L3 operational | Configured service compiles CL members; legacy direct compiler remains available | PDM/SEU save, compile and replace | `test_service_compilation.py`, `test_toolchain_v1_demo.sh` | toolchain |
| CRTCBLPGM | COBOL toolchain | L2 partial | Configured service invokes `cob400c` for free/fixed source members | Copybook members, listings and embedded SQL pending | `test_service_compilation.py`, `test_compiler_identity.py` | toolchain |
| CALL | Program objects | L2 partial | Service executes a sealed native image; nested CL/C/COBOL calls share the calling job, cursors and transaction | Character parameters; by-reference parameters and activation groups pending | `test_runtime_database.py --call`, `test_compiler_identity.py` | toolchain |
| GO | Interacting with the system | L1 stub-visible | `GO MAIN` can launch TUI; fallback emits `CPF9898` | Main menu | `cargo test -p os400-tui` | tui |
| SIGNOFF | Interacting with the system | L1 stub-visible | terminal shell close best-effort; fallback emits `CPF9898` | Signoff | `cargo test -p os400-tui` | tui |
| STRPDM | PDM | L1 stub-visible | `l400cmd` -> `l400_strpdm` emits `CPF9898` | PDM screen exists | `cargo test -p os400-tui` | tui |
| STRSEU | SEU | L1 stub-visible | `l400cmd` -> `l400_strseu` emits `CPF9898` | SEU screen exists | `cargo test -p os400-tui` | tui |
| STRSQL | Database files | L2 partial | `l400cmd` -> SQL runner | SQL screen | `test_admin_data_demo.sh` target, currently blocked by PF command exposure | database |
| WRKMBRPDM | Database files/PDM | L1 stub-visible | `l400cmd` -> `l400_wrkmbrpdm` emits `CPF9898` | PDM member screen exists | `test_no_v1_silent_stubs.sh` | database |
| DLTMBR | Database files | L1 stub-visible | `l400cmd` -> `l400_dltmbr` emits `CPF9898` | PDM gap | `test_no_v1_silent_stubs.sh` | database |
| CPYMBR | Database files | L1 stub-visible | `l400cmd` -> `l400_cpymbr` emits `CPF9898` | PDM gap | `test_no_v1_silent_stubs.sh` | database |
| CHGMBRD | Database files | L1 stub-visible | `l400cmd` -> `l400_chgmbrd` emits `CPF9898` | PDM gap | `test_no_v1_silent_stubs.sh` | database |
| CRTPF | Database files | L2 partial | Creates a PF through `data_commands`; KEY/DATA schema, CHAR/NUM, validated lengths | PF viewer depends on existing objects | `libl400/tests/command_contract.rs`; integration qualification pending | database |
| CRTLF | Database files | L2 partial | Creates an LF over an existing PF; arbitrary key definitions remain unsupported | PF/LF views depend on existing objects | `libl400/tests/command_contract.rs`; integration qualification pending | database |
| DSPPFM | Database files | L2 partial | Reads an existing PF member with authority checks; missing members fail | PF viewer exists | `libl400/tests/command_contract.rs`; integration qualification pending | database |
| CLRPFM | Database files | L2 partial | Clears an existing PF member with Change authority and CONFIRM(*YES) | PF gap | `libl400/tests/command_contract.rs`; integration qualification pending | database |
| ADDPFM | Database files | L2 partial | Adds a named member to the current PF backend | PF gap | `libl400/tests/command_contract.rs`; integration qualification pending | database |
| WRTPFM | Database files | L2 partial | Writes KEY/DATA to an existing PF member with validation and Change authority | PF gap | `libl400/tests/command_contract.rs`; integration qualification pending | database |
| CRTDTAQ | Data queues | L2 partial | Creates a queue in an authorized library through the current backend | DTAQ viewer depends on existing objects | `libl400/tests/command_contract.rs`; integration qualification pending | data-queue |
| SNDDTAQ | Data queues | L2 partial | Authenticated Change authority; exactly one MSG or DATAHEX; optional OBJID pins reviewed target | F6 text draft/Enter once/F12 cancel; explicit DATAHEX binary input through commands | `test_authenticated_messages.py --keyed-data-queues`, `test_binary_data_queue_abi.py`; operational qualification pending | data-queue |
| RCVDTAQ | Data queues | L2 partial | FIFO legacy text and keyed exact DATA_HEX receipt; reviewed OBJID supports WAIT(0), authority/identity revalidated | F7 confirms current head/match; cached binary extraction does not replay receive | `test_authenticated_messages.py --data-queue-ui --keyed-data-queues`, `test_binary_data_queue_abi.py`; general ABI/lifecycle/full pending | data-queue |
| DSPDTAQ | Data queues | L2 partial | Non-consuming authenticated binary structured display, 1024 entries/128KiB payload bound | Same-session viewer, cache purged on errors, F4/F5/F21 | `test_authenticated_messages.py --data-queue-ui`, strict decoder/bounded reader unit tests; operational qualification pending | data-queue |

## Known phase-0 gaps

- `libl400` has real PF/LF/DTAQ/auth modules, but several `l400cmd` FFI paths outside the object/library core are still L1. That is intentionally represented as "module backend exists" rather than "operational command".
- Library-list commands persist through `L400_RUN_DIR/sessions/<job-or-session>.session`; TUI sets `L400_JOB_ID`, and non-interactive commands can use `L400_SESSION_ID` or the default session.
- `CALL` is no longer a silent placeholder: it attempts native execution and reports CPF failure on authority, missing executable, or non-zero exit.
- `WRKCMD STATUS(*ALL)` shows both `LEVEL` and `STATUS`; filters accept either maturity status or level code.

## Servicio de datos PostgreSQL

Revisión: 2026-10-03. Esta ruta se activa mediante `l400-runtime --database-config` y se consume con una sesión persistente. Con `L400_RUNTIME_SOCKET`, la línea de comandos, SQL y DSPPFM de la TUI comparten una sesión. `l400cmd` remite cada invocación al servicio; C y el backend C de CL mantienen una conexión por proceso. Las rutas directas restantes conservan el alcance de la tabla anterior. Todas las capacidades permanecen en L2 hasta completar autoridades, catálogo común y adopción por TUI/compiladores.

| Comando | Función disponible | Evidencia |
| --- | --- | --- |
| CRTPF | Campos CHAR/INT/DEC/DATE/TIME/TIMESTAMP, claves duplicadas o únicas y primer miembro; DDS inline o desde SRCFILE/SRCMBR, con campos anulables y claves de dirección mixta. | `test_runtime_database.py --dds` |
| CRTLF | Índice del PF y vista SQL; claves compuestas y duplicadas; DDS con PFILE y direcciones de clave independientes. | `test_runtime_database.py --dds` |
| DSPFFD | Formato, campos, tipos, nulabilidad, claves, direcciones y textos DDS, con autoridad de uso. | `test_runtime_database.py --dds --authorities` |
| CRTSRCPF, WRKMBRPDM | Creación de archivos SRC y listado de miembros autorizado; ADDPFM agrega miembros con tipo y texto. | `runtime_service.rs`, `test_runtime_database.py --clients --dds --authorities` |
| CPYSRCF, CHGPFM, RMVM | Copia, cambio de tipo/texto y eliminación de un miembro SRC exacto; revisiones y acciones desde PDM. CPYMBR/CHGMBRD/DLTMBR se conservan como extensiones. | `runtime_service.rs`, `test_runtime_database.py --clients --authorities` |
| ADDPFM | Miembro independiente con RRN propio; requiere `*ALL`. | `test_runtime_database.py` |
| DSPFD, DSPDBR | Atributos PF/LF, claves, formatos, miembros, recuentos de la transacción y dependencias autorizadas; salida interactiva. | `test_runtime_database.py --catalog --authorities` |
| OVRDBF, DLTOVR, DSPOVR | Overrides de archivo/miembro por job y nivel de CALL, consulta fusionada y eliminación; aplicados a aperturas de cursores. | `test_runtime_database.py --records --authorities --cobol --call` |
| WRTPFM | Inserción o actualización por RRN, con conversión tipada. | `test_runtime_database.py` |
| DSPPFM | Lectura de PF/LF por miembro; opción de bloqueo para actualización. | `test_runtime_database.py` |
| CLRPFM | Eliminación transaccional de los registros de un miembro; requiere `*ALL`. | `test_runtime_database.py` |
| STRSQL, RUNSQL | SQL PostgreSQL sobre los mismos datos y transacción del job. | `test_runtime_database.py` |
| CRTLIB | Publicación recuperable de biblioteca xattr, con propietario autenticado y autoridad sobre QSYS. | `runtime_service.rs`, `test_runtime_database.py --authorities` |
| Autoridades y metadata xattr | GRTOBJAUT/RVKOBJAUT/DSPOBJAUT/CHKOBJAUT con usuarios, grupos tipados y público; CHGOBJD mediante el servicio; rename/delete para tipos autocontenidos definidos en D10. | `runtime_service.rs`, `test_runtime_database.py --authorities` |
| WRKLIB, WRKOBJ, DSPOBJD | Catálogo común de consulta, filtros, bibliotecas y QTEMP por job; usado por las pantallas TUI. | `test_runtime_database.py --catalog` |
| CHKOBJINT | Revisión lógica PF/LF y xattr con autoridad, identidad y errores explícitos. Sin reparación; opción 9 en detalle. Alcance y límites en D01. | `runtime_service.rs`, `test_runtime_database.py --clients --authorities --catalog` |
| CPYOBJ | Copia transaccional PF/LF y publicación recuperable de programas/comandos xattr; destino privado e identidad nueva. Opción 6 en objetos. | `runtime_service.rs`, `test_runtime_database.py --clients --authorities --catalog` |
| CHGOBJD, RNMOBJ, DLTOBJ | Texto y ciclo de vida PF/LF transaccionales, con autoridades, dependencias, identidad y auditoría. | `test_runtime_database.py --catalog` |
| GRTOBJAUT, RVKOBJAUT | Autoridades de usuario/grupo/público; revocación efectiva en jobs abiertos. RVKOBJAUT admite `AUT(*ALL)` y `GROUP(*GID:número)` para retirar la identidad almacenada. | `test_runtime_database.py --authorities` |
| DSPOBJAUT, CHKOBJAUT | Consulta estructurada y verificación de autoridad de un perfil. | `test_runtime_database.py --authorities` |
| STRCMTCTL, COMMIT, ROLLBACK | Inicio, confirmación y reversión de la transacción común. | `test_runtime_database.py` |

La interfaz interna `L400RCD` ofrece cursores por job, lectura en ambas direcciones, límites por clave/RRN y actualización con bloqueo. Se utiliza desde la API de lenguajes y no se presenta como comando operativo IBM. Su contrato y restricciones figuran en [Acceso por registro](architecture/D04-record-cursors.md).

Las respuestas estructuradas conservan campos nulos y caracteres de separación. La edición de registros de la TUI usa temporalmente la representación JSON de `VALUES`; los formularios de campos y la metadata de prompts requieren completar D06/D08.

Los parámetros admitidos y las diferencias se documentan en [D04](architecture/D04-data-engine.md). La prueba integrada no sustituye la aceptación de los comandos conforme a su contrato completo.

## Ruta batch autenticada — 2026-10-08 (L2 partial)

La tabla histórica anterior describe rutas directas y no acredita el nuevo scheduler. En servicio, SBMJOB acepta únicamente CMD(CALL PGM(...)), JOB, JOBQ y JOBPTY. HLDJOB/RLSJOB/ENDJOB, WRKJOB y DSPJOBLOG usan número durable, no PID. WRKACTJOB presenta intentos activos autorizados. WRKUSRJOB conserva historial del UID autenticado por defecto; USER(*ALL) amplía únicamente a jobs ya autorizados. HLDJOBQ/RLSJOBQ/CHGJOBQ(MAXACT) y STRSBS/ENDSBS/CHGSBSD(MAXACT) gobiernan despacho persistente; ENDSBS conserva trabajos existentes. RCVJOB CONFIRM(*YES) reconoce interrupciones sin retry tras revisión. Parámetros fuera de este alcance fallan explícitamente. Detalles, límites y dependencias pendientes: [D05](architecture/D05-durable-scheduler.md). Las vistas y controles TUI comparten sesión y número durable. Los wrappers FFI WRKACTJOB/WRKJOB/HLDJOB/RLSJOB/ENDJOB configurados remiten al servicio y almacenan CPF/resultados estructurados; ENDJOB exige CONFIRM(*YES) antes del envío. Una conexión ya vinculada sigue siendo autenticada aunque se quite la variable de configuración; fallo terminal nunca habilita fallback local. No hay aceptación G05 ni migración del registry histórico.

## Data areas autenticadas — subconjunto F05

CRTDTAARA, CHGDTAARA, DSPDTAARA y RTVDTAARA usan namespace/autoridades y journal del servicio. TYPE(*CHAR), LEN 1–2000, bytes ASCII imprimibles y rangos POS/LEN con padding, sin truncamiento. Metadata56 añade TYPE(*LGL) con LEN(1) explícito, default0 y VALUE exacto0/1, sin conversiones ni cambios parciales; ver [D05AH](architecture/D05AH-logical-data-areas.md). La respuesta identifica el tipo y conserva espacios CHAR; RTVDTAARA CLVAR en backend C asigna a una variable local *CHAR con LEN literal 1–2000, preserva padding y rechaza truncamiento/alias; CLVAR no se reenvía al servicio. Estado L2 parcial; ruta directa local y ABI tipada no se infieren. Contrato inicial y límites: [D05A](architecture/D05A-data-areas.md). No acepta G05 ni full.

### Cursor diario/semanal durable — 2026-10-09

| Comando | Alcance userspace verificado | Límite |
| --- | --- | --- |
| SBMJOB | COUNT(*UNBOUNDED) exige WINDOW1..32 y calendario explícito; *ALL actual de JOBQ/SBS originales; ledger atómico con TZif capturado | Historial16MiB, horizonte/TZif acotados; no calendario arbitrario ni gate completo |
| L400DSPCUR | Vista privada revisada del cursor y autorización original actual | *ALL actual en ambos originales; no credencial reutilizable |
| L400CTLCUR | Hold/release/cancel confirmado de cursor revisado y miembros pendientes | Rechaza miembros activos/inciertos; no señales, purge ni replay |

## Catálogo estático MSGF — prototipo F05

CRTMSGF, ADDMSGD y DSPMSGD usan servicio autenticado y metadata35 (L2 parcial).
Definiciones inmutables *INQ/*INFO/*DIAG, MSGID AAA0000, UTF-8 literal, máximo16
entradas/2000 bytes codificados. Autoridad de biblioteca y objeto vigente en
cada petición; creación privada y journal persistente. No envío desde MSGF,
sustitución, escape, traducción ni lifecycle general. [Contrato D05F](architecture/D05F-message-files.md).

SNDPGMMSG metadata36 admite TOMSGQ/KEY más MSGF/MSGID como alternativa exclusiva
a MSG/MSGTYPE. Lookup autorizado actual, texto/tipo copiados y source durable
schema3; retry no adopta catálogo reemplazado. KEYVAR CL C recibe número.
Sin sustitución/escape/retención ni aceptación de gates; ver D05F.

Metadata51 mantiene protocolo1 e incorpora presupuesto de ejecución Linux en tablas
de jobs. Scheduler11 captura/migra límites del host; no añade parámetros IBM ni
acepta campos de presupuesto en SBMJOB. Ver D05AF en arquitectura.

D05BD, metadata75: DSPMSG y RCVMSG RMV(*NO) comparten MSGTYPE(*ALL|*INFO|*DIAG|*INQ),
ATTENDED(*ALL|*YES|*NO), SEV(mínimo inclusivo0..99). Defaults neutros conservan
selección anterior. TUI conserva criterios/MSGKEY en F5 y revalidación previa a
acciones. RCVMSG RMV(*YES) rechaza selección no neutra antes de efecto; no cambio
al ABI/columnas ni retención/digest. [Contrato](architecture/D05BD-message-selection.md).
