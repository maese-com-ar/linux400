//! Actual service configuration and CALL child limits, never ambient loader claims.
use super::{Request, Response, ResultTable, Session, call};
use std::io;
fn invalid(message: &str) -> io::Error {
    io::Error::other(message)
}
fn safe(value: &str) -> String {
    value
        .chars()
        .take(256)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}
pub(super) fn command(session: &Session, request: &Request) -> io::Result<Response> {
    crate::cl::validate_arguments(&request.arguments).map_err(io::Error::other)?;
    let fields = crate::cl::parse_fields(&request.arguments.join(" ")).map_err(io::Error::other)?;
    if fields.keys().any(|k| k != "SCOPE")
        || !fields
            .get("SCOPE")
            .map_or("*RUNTIME", String::as_str)
            .eq_ignore_ascii_case("*RUNTIME")
    {
        return Err(invalid("DSPPOLICY supports SCOPE(*RUNTIME) only"));
    }
    super::command_catalog::authorize_compiled(session, "DSPPOLICY")?;
    let manager = session
        .batch
        .as_ref()
        .ok_or_else(|| invalid("DSPPOLICY requires a live runtime service manager"))?;
    super::batch::definitions::verify(session)?;
    if let Some(binding) = &session.batch_binding {
        super::batch::verify_binding(session, binding)?;
    }
    let elapsed = call::elapsed_seconds(session)?;
    let nice = session
        .batch_policy
        .as_ref()
        .and_then(|p| p.run_priority)
        .map(crate::scheduler::priority::linux_nice)
        .transpose()?;
    let mut rows: Vec<Vec<Option<String>>> = vec![];
    let mut add = |setting: &str, value: String, meaning: &str| {
        rows.push(vec![
            Some(setting.into()),
            Some(value),
            Some(meaning.into()),
        ])
    };
    add(
        "SCOPE",
        "*RUNTIME".into(),
        "Current authenticated service configuration and CALL child limits",
    );
    add(
        "BATCH_ADMISSION_HOST_SECONDS",
        manager.host_execution_seconds.to_string(),
        "Finite current host ceiling; admission captures it for each new batch job",
    );
    add(
        "BATCH_CAPTURED_HOST_SECONDS",
        session
            .batch_host_execution_seconds
            .map_or("NOT_A_BATCH_JOB".into(), |v| v.to_string()),
        "Current job capture; retained separately from current host configuration",
    );
    add(
        "CALL_ELAPSED_SECONDS",
        elapsed.to_string(),
        "Deadline for CALL, min(captured host,class) in batch; not CPU time",
    );
    add(
        "CALL_CPU_SECONDS",
        call::cpu_seconds(session).to_string(),
        "Per native program RLIMIT_CPU soft=hard; not aggregate CPU quota",
    );
    add(
        "CALL_ADDRESS_BYTES",
        call::address_bytes(session).to_string(),
        "Per native program RLIMIT_AS soft=hard; not resident memory usage",
    );
    add(
        "CALL_FILE_BYTES",
        call::CHILD_FILE_BYTES.to_string(),
        "Per native program RLIMIT_FSIZE soft=hard",
    );
    add(
        "CALL_OPEN_FILES",
        call::CHILD_OPEN_FILES.to_string(),
        "Per native program RLIMIT_NOFILE soft=hard",
    );
    add(
        "RUNPTY_NICE_TARGET",
        nice.map_or("INHERIT".into(), |n| n.to_string()),
        "Configured Linux fair nice target; attempts to raise inherited priority fail",
    );
    add(
        "AGGREGATE_BUDGET_KIND",
        "DECLARED_CLASS_AS_ONLY".into(),
        "Application reservations; this view does not certify RSS/CPU/cgroup enforcement",
    );
    if let Some(group) = session.worker_group()? {
        let observed = group.current()?;
        add(
            "WORKER_CGROUP",
            session.job_id.clone(),
            "Per-job cgroup v2 for native programs and compiler children",
        );
        add(
            "WORKER_CPU_MAX",
            observed.cpu_max,
            "Quota and period in microseconds",
        );
        add(
            "WORKER_MEMORY_MAX",
            observed.memory_max,
            "Aggregate worker memory limit in bytes",
        );
        add(
            "WORKER_PIDS_MAX",
            observed.pids_max,
            "Aggregate worker task limit",
        );
    }
    add("QSYS_AUTHORITY_MODEL",if super::authority::active(&session.context.root.join("QSYS")).map_err(io::Error::other)? {"GRANULAR_AND_LEGACY"}else{"LEGACY"}.into(),"Current QSYS authority representation; not a global grant for other objects");
    add(
        "EXPECTED_KERNEL_POLICY",
        l400_ebpf_common::L400_POLICY_VERSION.into(),
        "Compiled expected policy version, not evidence of an attachment",
    );
    add(
        "EXPECTED_KERNEL_HOOKS",
        l400_ebpf_common::L400_POLICY_HOOKS.into(),
        "Compiled expected hooks, not observed attached hooks",
    );
    if let Some(guard) = &session.kernel_guard {
        let status = guard.current()?;
        add(
            "KERNEL_GUARD",
            "BOUND_CURRENT".into(),
            "Trusted live status revalidated against this runtime/catalog and original loader instance",
        );
        add(
            "LOADER_REPORTED_POLICY",
            safe(status.policy_version.as_deref().unwrap_or("UNKNOWN")),
            "Observed trusted bound loader policy",
        );
        add(
            "LOADER_HOOKS_MATCH_EXPECTED",
            (status.attached_hooks.as_deref() == Some(l400_ebpf_common::L400_POLICY_HOOKS))
                .to_string(),
            "Observed hook metadata comparison; existing kernel guard semantics unchanged",
        );
        add(
            "LOADER_REPORTED_PROFILE",
            safe(status.effective_profile()),
            "Loader-reported profile; installed/full acceptance is a separate gate",
        );
        add(
            "LOADER_REPORTED_GAPS",
            safe(status.known_gaps.as_deref().unwrap_or("UNKNOWN")),
            "Loader-reported gaps; absent metadata stays unknown",
        );
    } else {
        add(
            "KERNEL_GUARD",
            "NOT_CONFIGURED".into(),
            "Runtime has no bound kernel guard; ambient loader metadata is ignored",
        );
        add(
            "LOADER_REPORTED_POLICY",
            "UNKNOWN".into(),
            "No bound trusted loader status",
        );
        add(
            "LOADER_HOOKS_MATCH_EXPECTED",
            "UNKNOWN".into(),
            "No bound trusted loader status",
        );
        add(
            "LOADER_REPORTED_PROFILE",
            "UNKNOWN".into(),
            "No bound trusted loader status",
        );
        add(
            "LOADER_REPORTED_GAPS",
            "UNKNOWN".into(),
            "No bound trusted loader status",
        );
    }
    let mut message = String::from("Configured runtime policy\n");
    for row in &rows {
        message.push_str(&format!(
            "{}: {}\n  {}\n",
            row[0].as_deref().unwrap(),
            row[1].as_deref().unwrap(),
            row[2].as_deref().unwrap()
        ));
    }
    Ok(Response {
        tables: if request.structured {
            vec![ResultTable {
                columns: ["SETTING", "VALUE", "MEANING"].map(String::from).into(),
                rows,
            }]
        } else {
            vec![]
        },
        ..Response::status("CPF0000", message)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, Session) {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        super::super::private_directory(&root.path().join(".jobs")).unwrap();
        super::super::filesystem::recover(root.path()).unwrap();
        let manager = super::super::batch::Manager::open(root.path()).unwrap();
        let mut session = Session::create(
            root.path(),
            super::super::PeerCredentials {
                pid: std::process::id() as i32,
                uid: unsafe { libc::geteuid() },
                gid: unsafe { libc::getegid() },
            },
            None,
        )
        .unwrap();
        session.batch = Some(manager);
        (root, session)
    }
    fn query(session: &Session, args: &str) -> io::Result<Response> {
        command(
            session,
            &Request {
                version: super::super::PROTOCOL_VERSION,
                command: "DSPPOLICY".into(),
                arguments: crate::cl::tokenize(args).unwrap(),
                structured: true,
            },
        )
    }
    fn value(response: &Response, key: &str) -> String {
        response.tables[0]
            .rows
            .iter()
            .find(|r| r[0].as_deref() == Some(key))
            .unwrap()[1]
            .clone()
            .unwrap()
    }
    #[test]
    fn current_manager_and_shared_call_limits_report_without_ambient_loader_trust_or_effects() {
        let (root, mut session) = fixture();
        let before = std::fs::read(root.path().join(".scheduler/state.json")).unwrap();
        let response = query(&session, "").unwrap();
        for (key, expected) in [
            ("BATCH_ADMISSION_HOST_SECONDS", "30"),
            ("CALL_ELAPSED_SECONDS", "30"),
            ("CALL_CPU_SECONDS", "20"),
            ("CALL_ADDRESS_BYTES", "2147483648"),
            ("CALL_FILE_BYTES", "8388608"),
            ("CALL_OPEN_FILES", "128"),
            ("KERNEL_GUARD", "NOT_CONFIGURED"),
            ("LOADER_REPORTED_PROFILE", "UNKNOWN"),
        ] {
            assert_eq!(value(&response, key), expected);
        }
        assert_eq!(
            value(&response, "EXPECTED_KERNEL_POLICY"),
            l400_ebpf_common::L400_POLICY_VERSION
        );
        assert_eq!(
            std::fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            before
        );
        session.batch = None;
        assert!(query(&session, "").is_err());
    }
    #[test]
    fn stale_identity_command_and_unsupported_scope_return_no_policy() {
        let (root, mut session) = fixture();
        for args in [
            "SCOPE(*ALL)",
            "SCOPE(*RUNTIME) SCOPE(*RUNTIME)",
            "USER(*ALL)",
            "STATUS(/tmp/fake)",
        ] {
            assert!(query(&session, args).is_err());
        }
        let path = root.path().join("QSYS/DSPPOLICY");
        xattr::set(&path, "user.l400.cmd.schema", b"72").unwrap();
        assert!(query(&session, "").is_err());
        assert_eq!(
            xattr::get(&path, "user.l400.cmd.schema").unwrap().unwrap(),
            b"72"
        );
        xattr::set(
            &path,
            "user.l400.cmd.schema",
            crate::cmd::COMMAND_METADATA_SCHEMA_VERSION
                .to_string()
                .as_bytes(),
        )
        .unwrap();
        session.context.identity.profile = "FORGED".into();
        assert_eq!(
            query(&session, "").unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }
    #[test]
    fn captured_class_identity_is_revalidated_before_describing_limits() {
        let (_root, mut session) = fixture();
        let reference = crate::scheduler::DefinitionRef {
            spec: "QGPL/ABSENT".into(),
            id: "absent".into(),
            digest: "a".repeat(64),
        };
        session.batch_policy = Some(crate::scheduler::ExecutionPolicy {
            jobd: reference.clone(),
            class: reference,
            cpu_seconds: 3,
            memory_mb: 64,
            elapsed_seconds: 5,
            run_priority: Some(99),
            aging_step: Some(2),
            routing: None,
        });
        assert_eq!(call::cpu_seconds(&session), 3);
        assert_eq!(call::address_bytes(&session), 67108864);
        assert_eq!(call::elapsed_seconds(&session).unwrap(), 5);
        assert!(query(&session, "").is_err());
    }
    #[test]
    fn command_authority_is_current_and_private_configuration_never_has_a_fallback() {
        let (root, session) = fixture();
        let path = root.path().join("QSYS/DSPPOLICY");
        xattr::set(&path, crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
        for profile in [&session.context.identity.profile, "*PUBLIC"] {
            crate::auth::grant_object_authority(
                &path,
                profile,
                crate::auth::L400Authority::Exclude,
            )
            .unwrap();
        }
        assert_eq!(
            query(&session, "").unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }
    #[test]
    fn native_system_status_dispatch_is_read_only_and_exposes_runtime_scope() {
        let (root, mut session) = fixture();
        let before = std::fs::read(root.path().join(".scheduler/state.json")).unwrap();
        let response = super::super::execute_request(
            &mut session,
            Request {
                version: super::super::PROTOCOL_VERSION,
                command: "WRKSYSSTS".into(),
                arguments: vec![],
                structured: true,
            },
            &std::sync::RwLock::new(()),
            None,
        );
        assert_eq!(response.code, "CPF0000", "{}", response.message);
        assert_eq!(value(&response, "SCOPE"), "AUTHENTICATED_RUNTIME");
        assert_eq!(
            std::fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            before
        );
    }
}
