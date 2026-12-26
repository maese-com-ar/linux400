//! Authenticated service observations only; never host metrics or process sampling.
use super::{Request, Response, ResultTable, Session};
use std::io;
fn invalid(message: &str) -> io::Error {
    io::Error::other(message)
}
pub(super) fn command(session: &Session, request: &Request) -> io::Result<Response> {
    if !request.arguments.is_empty() {
        return Err(invalid(
            "WRKSYSSTS accepts no parameters in this runtime view",
        ));
    }
    super::command_catalog::authorize_compiled(session, "WRKSYSSTS")?;
    if crate::cancellation::requested() {
        return Err(invalid("System status cancelled before publication"));
    }
    let manager = session
        .batch
        .as_ref()
        .ok_or_else(|| invalid("WRKSYSSTS requires an authenticated runtime manager"))?;
    super::batch::definitions::verify(session)?;
    if let Some(binding) = &session.batch_binding {
        super::batch::verify_binding(session, binding)?;
    }
    let elapsed = super::call::elapsed_seconds(session)?;
    let (counts, failed) = manager.stored_status(session)?;
    let total: u64 = counts.values().sum();
    let mut settings: Vec<Vec<Option<String>>> = vec![];
    let mut add = |name: &str, value: Option<String>, meaning: &str| {
        settings.push(vec![Some(name.into()), value, Some(meaning.into())])
    };
    match super::system_values::status(&session.context.root) {
        Ok(observations) => {
            for (name, value, description) in observations {
                add(name, Some(value), description);
            }
        }
        Err(_) => add(
            "SYSTEM_VALUES",
            None,
            "Check WRKSYSVAL and recover the saved configuration before changing values.",
        ),
    }
    add(
        "SCOPE",
        Some("AUTHENTICATED_RUNTIME".into()),
        "Current service configuration and authorized stored job observations",
    );
    add(
        "JOB_VISIBILITY",
        Some("CURRENT_PINS_AND_USE_OWN_OR_JOBQ_ALL".into()),
        "Current queue/subsystem identities and USE; own UID/profile or queue ALL; unbound legacy jobs excluded",
    );
    add(
        "VISIBLE_STORED_JOBS",
        Some(total.to_string()),
        "Count of visible durable records; stored Running does not prove process liveness",
    );
    add(
        "BATCH_SUPERVISOR_FAILURE_RECORDED",
        Some(failed.to_string()),
        "Failure observed by this service instance; false is not full system health certification",
    );
    add(
        "BATCH_HOST_EXECUTION_SECONDS",
        Some(manager.host_execution_seconds.to_string()),
        "Actual service admission ceiling, captured separately for each submitted job",
    );
    add(
        "CURRENT_CONTEXT",
        Some(
            if session.control.is_some() {
                "BATCH"
            } else {
                "INTERACTIVE"
            }
            .into(),
        ),
        "Authenticated execution context of this request",
    );
    add(
        "CURRENT_CALL_ELAPSED_SECONDS",
        Some(elapsed.to_string()),
        "Effective finite CALL ceiling for this context; not elapsed CPU time",
    );
    add(
        "KERNEL_GUARD_CONFIGURED",
        Some(session.kernel_guard.is_some().to_string()),
        "Service binding only; ambient status files are not consulted or treated as full acceptance",
    );
    for name in [
        "HOST_CPU_LOAD",
        "HOST_MEMORY_TOTAL_BYTES",
        "HOST_MEMORY_AVAILABLE_BYTES",
        "HOST_UPTIME_SECONDS",
    ] {
        add(
            name,
            None,
            "Host measurement unavailable in this runtime view",
        );
    }
    super::command_catalog::authorize_compiled(session, "WRKSYSSTS")?;
    if crate::cancellation::requested() {
        return Err(invalid("System status cancelled before publication"));
    }
    let rows: Vec<Vec<Option<String>>> = counts
        .into_iter()
        .map(|(state, n)| vec![Some(state), Some(n.to_string())])
        .collect();
    let mut message = String::from(
        "Authenticated runtime system status\nStored job observations; host measurements unavailable.\n",
    );
    for row in &settings {
        message.push_str(&format!(
            "{}: {}\n  {}\n",
            row[0].as_deref().unwrap(),
            row[1].as_deref().unwrap_or("UNAVAILABLE"),
            row[2].as_deref().unwrap()
        ));
    }
    message.push_str("Stored states (not live process measurements):\n");
    for row in &rows {
        message.push_str(&format!(
            "  {}: {}\n",
            row[0].as_deref().unwrap(),
            row[1].as_deref().unwrap()
        ));
    }
    Ok(Response {
        tables: if request.structured {
            vec![
                ResultTable {
                    columns: ["SETTING", "VALUE", "MEANING"].map(String::from).into(),
                    rows: settings,
                },
                ResultTable {
                    columns: ["STORED_STATE", "COUNT"].map(String::from).into(),
                    rows,
                },
            ]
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
        session.batch = Some(super::super::batch::Manager::open(root.path()).unwrap());
        (root, session)
    }
    fn query(session: &mut Session, arguments: &[&str], structured: bool) -> Response {
        super::super::execute_request(
            session,
            Request {
                version: super::super::PROTOCOL_VERSION,
                command: "WRKSYSSTS".into(),
                arguments: arguments.iter().map(|s| (*s).into()).collect(),
                structured,
            },
            &std::sync::RwLock::new(()),
            None,
        )
    }
    #[test]
    fn native_system_status_host_fields_are_null_and_plain_read_is_complete_without_effects() {
        let (root, mut session) = fixture();
        let before = std::fs::read(root.path().join(".scheduler/state.json")).unwrap();
        let response = query(&mut session, &[], true);
        assert_eq!(response.code, "CPF0000", "{}", response.message);
        let unknown: Vec<_> = response.tables[0]
            .rows
            .iter()
            .filter(|row| row[0].as_deref().unwrap().starts_with("HOST_"))
            .collect();
        assert_eq!(unknown.len(), 4);
        assert!(unknown.iter().all(|row| row[1].is_none()));
        assert_eq!(response.tables[1].rows.len(), 11);
        assert!(
            response.tables[1]
                .rows
                .iter()
                .all(|row| row[1].as_deref() == Some("0"))
        );
        let text = query(&mut session, &[], false);
        assert_eq!(text.code, "CPF0000");
        assert!(text.tables.is_empty());
        assert!(text.message.contains("UNAVAILABLE"));
        assert!(text.message.contains("Stored states"));
        assert_eq!(
            std::fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            before
        );
    }
    #[test]
    fn native_system_status_parameters_missing_manager_and_stale_cmd_publish_no_rows() {
        let (root, mut session) = fixture();
        let before = std::fs::read(root.path().join(".scheduler/state.json")).unwrap();
        let invalid = query(&mut session, &["SCOPE(*HOST)"], true);
        assert_eq!(invalid.code, "CPF0001");
        assert!(invalid.message.contains("WRKSYSSTS accepts no parameters"));
        assert!(invalid.tables.is_empty());
        let cmd = root.path().join("QSYS/WRKSYSSTS");
        let version = xattr::get(&cmd, "user.l400.cmd.schema").unwrap().unwrap();
        assert_eq!(
            version,
            crate::cmd::COMMAND_METADATA_SCHEMA_VERSION
                .to_string()
                .as_bytes()
        );
        xattr::set(&cmd, "user.l400.cmd.schema", b"85").unwrap();
        let stale = query(&mut session, &[], true);
        assert_eq!(stale.code, "CPF0001");
        assert!(
            stale
                .message
                .contains("Command definition differs from current shared catalog")
        );
        assert!(stale.tables.is_empty());
        assert_eq!(
            xattr::get(&cmd, "user.l400.cmd.schema").unwrap().as_deref(),
            Some(b"85".as_slice())
        );
        xattr::set(&cmd, "user.l400.cmd.schema", &version).unwrap();
        session.batch = None;
        let missing = query(&mut session, &[], true);
        assert_eq!(missing.code, "CPF0001");
        assert_eq!(
            missing.message,
            "WRKSYSSTS requires an authenticated runtime manager"
        );
        assert!(missing.tables.is_empty());
        assert_eq!(
            std::fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            before
        );
    }
    #[test]
    fn native_system_status_current_identity_cancellation_and_unsafe_cmd_fail_closed() {
        let (root, mut session) = fixture();
        let before = std::fs::read(root.path().join(".scheduler/state.json")).unwrap();
        let profile = session.context.identity.profile.clone();
        session.context.identity.profile = "FORGED".into();
        assert!(query(&mut session, &[], true).tables.is_empty());
        session.context.identity.profile = profile;
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let stopped = crate::cancellation::scope(flag, || query(&mut session, &[], true));
        assert_eq!(stopped.code, "CPF9898");
        assert!(stopped.tables.is_empty());
        std::fs::hard_link(
            root.path().join("QSYS/WRKSYSSTS"),
            root.path().join("unsafe-command-link"),
        )
        .unwrap();
        let unsafe_command = query(&mut session, &[], true);
        assert_eq!(unsafe_command.code, "CPF0001");
        assert!(unsafe_command.tables.is_empty());
        assert_eq!(
            std::fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            before
        );
    }
}
