# Matriz de verificación

Las pruebas de esta matriz ejercitan implementaciones de
[requisitos](requirements.md). El [registro de gates](gates/README.md) separa
ensayos de desarrollo, resultados del candidato y aceptación de usuarios.
Consultar los [paquetes de trabajo](work_packages.md) para dependencias y
criterios de cierre. Las referencias D01–D10 siguen la sección de decisiones
del [plan maestro](implementation_plan.md). Los archivos de las dos tablas de
pruebas se encuentran en `scripts/test`. Los agentes instalados se ejecutan
exclusivamente en copias de laboratorio.

## Desarrollo, instalación y ejercicio de la aplicación

| ID | Responsable técnico | Decisión y código | Comprobación | Revisar antes de aceptar |
| --- | --- | --- | --- | --- |
| R01 | Terminal | D02, D08. `os400-tui/src`, `scripts/runtime/l400-session.sh` | A01, A03, A11. `terminal_client.py`, `installed_console_probe.py` | Dos geometrías, fin de sesión y pasos de usuario. |
| R02 | Catálogo | D01. `libl400/src/object.rs` y `service/catalog.rs` | A02. `installed_catalog_probe.py`, `test_named_user_jobs.py` | Homónimos, QTEMP y reglas de colisión en una sola biblioteca. |
| R03 | Seguridad | D02, D03, [D03B](../architecture/D03B-authorization-lists.md). `libl400/src/auth.rs`, `service/operations`, `l400-ebpf` | A02, A08. `installed_catalog_probe.py`, `installed_authority_probe.py`, `installed_profile_probe.py`, `test_installed_kernel.py` | Revocación en sesiones abiertas, listas, [autoridades especiales por F11](../OPERACION.md) y cobertura por vía de acceso. Verificar límites del perfil degradado. |
| R04 | CL y terminal | D06. `libl400/src/cl.rs`, `cmd.rs`, `service/command_catalog.rs` | A03, A06. `test_command_schema.py`, `test_named_user_jobs.py` | Comparar F4, prompt, CL, mensajes y niveles del [catálogo](../COMMAND_MATRIX.md). |
| R05 | Operación | D05. `libl400/src/service/batch`, `l400-loader` | A05, A06. `installed_jobs_probe.py`, `installed_kernel_probe.py`, `installed_profile_probe.py`, `runtime_batch_database_probe.py`, `test_rcvjob_positive_local.py` | Revisar reserva, contención, control de colas durante y después de SQL, fin efectivo y estado incierto. |
| R06 | Runtime | D05, D06. `libl400/src/service/messages.rs`, `data_area.rs`, `dtaq` | A05, A06. `installed_messages_probe.py`, `installed_backup_probe.py` | Respuestas privadas, espera y expiración. |
| R07 | Datos | D04, D10. `libl400/src/postgres`, `sql_session` | A04, A09. `test_runtime_database.py`, `installed_order_faults.py`, `installed_disaster_probe.py` | Comparar efectos por tipo de fallo, motor, aislamiento y durabilidad. |
| R08 | Herramientas | D07, D08. `os400-tui/src/screens`, `libl400/src/service/source` | A03. `installed_editor_probe.py`, `installed_toolchain_probe.py` | Ir al diagnóstico y [depurar los cuatro lenguajes](../architecture/D07FJ-scalar-debugger.md) desde la terminal. |
| R09 | Compiladores | D02, D07. `cl_compiler`, `c400_compiler`, `cob400_compiler`, `source_tools` | A03, A04. `installed_toolchain_probe.py`, `test_rpg_release_gate.py` | ABI, SQL, [contrato de servicio y directorio de enlace](../architecture/D07DO-service-package.md) y límites de lenguaje declarados. |
| R10 | Aplicaciones | D07, D08. `examples/order_entry`, `libl400/src/display_transport` | A04, A07. `installed_order_display.py`, `installed_order_probe.py` | Dos operadores, cancelación, formatos y totales del mismo pedido. |
| R11 | Salida | D05, D08. `libl400/src/service/spool` | A05, A07. `order_report_probe.py`, `installed_daily_probe.py`, `installed_export_probe.py` | Writer, retención, denegación y recuperación del cierre. |
| R12 | Operación | D02, D08, D09. `libl400/src/service/operations`, `scripts/runtime` | A01, A11. `installed_services_probe.py`, `installed_operations_probe.py` | Probar reversión en IPL, diagnóstico y apagado con los permisos previstos en la [guía](../OPERACION.md). |
| R13 | Recuperación | D04, D10. `libl400/src/component_backup.rs`, `service/data_area/backup`, `l400_system_image.py` | A09. `installed_save_probe.py`, `installed_file_save_probe.py`, `installed_uid_probe.py`, `installed_backup_probe.py`, `test_recovery_reference.py` | Aplicar [recuperación](../BACKUP_RESTORE.md). Revisar alcance de objetos, bibliotecas, identidades y pérdida del medio. |
| R14 | Mantenimiento | D09, D10. `l400-ptf-create`, `scripts/runtime/l400_maintenance.py` | A10. `test_ptf_maintenance.py`, `installed_ptf_probe.py`, `test_upgrade_system.py`, `test_upgrade_ipl.py`, `candidate_review.py` | Firma, rechazo, cortes y reversión del [formato PTF](../PTF_FORMAT.md). [UPDSYS](../architecture/D13G-upgrade.md) sobre un disco independiente y retorno al nivel previo en cada perfil. |
| R15 | Distribución | D09. `scripts/build`, `scripts/runtime/install_linux400.sh` | A01, A09–A11. `test_release_rc.sh`, `test_ci_iso_install.py` | Procedencia, instalación limpia y actualización de cada versión admitida. |

## Calidad y revisión independiente

| ID | Responsable | Evidencia a reproducir | Alcance pendiente de aceptación |
| --- | --- | --- | --- |
| N01 | Datos | D04, D10. `test_runtime_database.py`, `installed_order_faults.py`, `installed_backup_probe.py` | Caída, desconexión y errores de almacenamiento. RPO de servicio cero para lo confirmado. |
| N02 | Seguridad | D02, D03. `test_runtime_authority_domain.py`, `installed_authority_probe.py`, `test_installed_kernel.py` | Revisar denegaciones, registros y credenciales en los dos perfiles con A08. |
| N03 | QA de plataforma | D05. `installed_capacity_probe.py` y `test_installed_capacity.py` | Comprobar hardware y simultaneidad en cada perfil según [protocolo](../architecture/installed-capacity.md). |
| N04 | Terminal y datos | D04, D08. `test_capacity_protocol.py` y `terminal_client.py` | Conservar p95 por operación, tamaño y transporte. |
| N05 | Operación | D05, D10. `test_installed_capacity.py --seconds 86400` | 24 horas por perfil, uso de memoria/disco, transacciones y efectos batch. |
| N06 | Recuperación | D10. `test_ci_iso_install.py --recovery-reference` y `recovery_reference.py` | 10 GiB por perfil, comparación completa tras pérdida del disco, RPO y RTO. |
| N07 | Producto y usuarios | D06, D08. `workday_review.py` vía `candidate_review.py` | Dos jornadas por perfil, roles y [formulario](gates/README.md). |
| N08 | Release y QA | D01–D10. `test_release_rc.sh`, `candidate_review.py`, `scripts/dev/audit_dependency_versions.py` | Confrontar hashes, licencias, migración y [dependencias](../DEPENDENCIES.md). |

## Interpretación

Una prueba aislada de Rust o Python comprueba su contrato local. Una sesión
instrumentada permite observar datos y fallos que una pantalla no expone.
La consola y el cliente SSH aportan evidencia del recorrido y de la identidad
de cada trabajo. Conservar por separado los resultados de cada clase. Una
omisión, una prueba ignorada o un resultado de otra revisión no se computa
como cumplimiento del requisito.
