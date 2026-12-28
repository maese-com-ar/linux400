# Requirements and verification matrix

**Waimanu Linux® distribution**

Use the [requirements](requirements.md) for pass conditions. The links
below identify the responsible area and representative checks in this
revision. They are a test plan. Record results for each commit and profile
separately using the [qualification procedure](gates/System-qualification.md).

## Functional checks

| ID | Owner and contract | Evidence to collect | Review focus |
| --- | --- | --- | --- |
| R01 | [Terminal](../CONSOLE.md) | [Console probe](../../scripts/test/installed_console_probe.py) and [terminal client](../../scripts/test/terminal_client.py) | Both geometries, identity, exit and SSH failure |
| R02 | [Catalog](../architecture/runtime.md) | [Catalog](../../scripts/test/installed_catalog_probe.py) and [user jobs](../../scripts/test/test_named_user_jobs.py) | Type, library order, temporary objects and collisions |
| R03 | [Security](../architecture/kernel-policy.md) | [Authority](../../scripts/test/installed_authority_probe.py), [profiles](../../scripts/test/installed_profile_probe.py) and [kernel](../../scripts/test/installed_kernel_probe.py) | Revocation during use and access through each supported path |
| R04 | [Command interface](../COMMAND_MATRIX.md) | [Schema](../../scripts/test/test_command_schema.py) and [compiled definitions](../../libl400/src/cmd.rs) | Compare help, F4, CL and service parameters and diagnostics |
| R05 | [Scheduler](../architecture/jobs.md) | [Installed jobs](../../scripts/test/installed_jobs_probe.py) and [job retrieval](../../scripts/test/test_rcvjob_positive_local.py) | Pending work, dispatch, holds, restart and duplicate effects |
| R06 | [Runtime](../architecture/messaging.md) | [Messages](../../scripts/test/installed_messages_probe.py) and [backup](../../scripts/test/installed_backup_probe.py) | Inquiry ownership, data area, queue order and timeout |
| R07 | [Database](../architecture/data.md) | [Service database](../../scripts/test/test_runtime_database.py) and [order faults](../../scripts/test/installed_order_faults.py) | Transaction identity, visibility, keys, journal and rollback |
| R08 | [Source tools](../architecture/languages.md) | [Editor](../../scripts/test/installed_editor_probe.py) and [toolchain](../../scripts/test/installed_toolchain_probe.py) | Source location, compile errors, debugger and stale artifacts |
| R09 | [Compilers](../architecture/services.md) | [Installed programs](../../scripts/test/installed_toolchain_probe.py) and [RPG gate](../../scripts/test/test_rpg_release_gate.py) | ABI, language limits, links and caller resources |
| R10 | [Application](../architecture/orders.md) | [Display](../../scripts/test/installed_order_display.py) and [orders](../../scripts/test/installed_order_probe.py) | Concurrent entry, cancellation and totals of the same order |
| R11 | [Output](../architecture/messaging.md) | [Daily close](../../scripts/test/installed_daily_probe.py) and [export](../../scripts/test/installed_export_probe.py) | Writer state, private access, retention and duplicate delivery |
| R12 | [Operations](../OPERATIONS.md) | [Services](../../scripts/test/installed_services_probe.py) and [operations](../../scripts/test/installed_operations_probe.py) | Network rollback, support data and shutdown authority |
| R13 | [Recovery](../BACKUP_RESTORE.md) | [Live saves](../../scripts/test/installed_save_probe.py), [file saves](../../scripts/test/installed_file_save_probe.py), [UID reassignment](../../scripts/test/installed_uid_probe.py) and [disaster](../../scripts/test/installed_disaster_probe.py) | Missing media, restored values and owners, refusal of conflicts |
| R14 | [Maintenance](../PTF_FORMAT.md) | [Release transport](../../scripts/test/test_ptf_github.py), [installed PTF](../../scripts/test/installed_ptf_probe.py) and [upgrade](../../scripts/test/test_upgrade_system.py) | Verify independent trust, interruption, restart, removal and data retention |
| R15 | [Release engineering](../DEVELOPMENT.md) | [Install](../../scripts/test/test_ci_iso_install.py), [Full](../../scripts/test/test_installed_kernel.py) and [Degraded](../../scripts/test/test_installed_orders.py) | Two clean installations, boot, effective profile and rollback |

## System checks

| ID | Responsible area | Evidence |
| --- | --- | --- |
| N01 | Data integrity | [Order fault injection](../../scripts/test/installed_order_faults.py) and [restore decision](../../scripts/test/installed_restore_decision_probe.py) after each interruption |
| N02 | Security | [Authority](../../scripts/test/installed_authority_probe.py) and [kernel tests](../../scripts/test/test_installed_kernel.py) with matching actor, decision and audit event |
| N03 | Capacity | [Installed capacity](../../scripts/test/test_installed_capacity.py), host inventory and concurrent workload counts |
| N04 | Performance | [Capacity protocol](../../scripts/test/test_capacity_protocol.py) and [round report](../../scripts/test/capacity_report.py), with separate local and SSH figures |
| N05 | Operations | Independent replay of [installed load](../../scripts/test/test_installed_capacity.py) at `--seconds 86400` per profile, including resource growth and batch effects |
| N06 | Recovery | [Recovery reference](../../scripts/test/recovery_reference.py) with both disk identities, complete data comparison, journal, RPO and RTO |
| N07 | Product and independent users | [Workday review](../../scripts/test/workday_review.py), 32 [observations](gates/exercises.md), role coverage and independent evidence |
| N08 | Release and QA | [Dependencies](../../scripts/dev/audit_dependency_versions.py), [candidate review](../../scripts/test/candidate_review.py) and [release verification](../../scripts/build/release_attestation.py) |

Run installed probes only through their designated harness on disposable
systems. Keep skipped tests, negative evidence, first failures and reruns
visible. A unit test cannot replace an installed exercise. A generated
review records eligibility for a decision. Approval remains with its owner.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
