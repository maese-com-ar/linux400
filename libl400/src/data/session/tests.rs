//! Port/routing fixtures, not a database implementation or engine qualification.
use super::*;
use crate::data::Error;
use std::sync::Mutex;

type Calls = Arc<Mutex<Vec<String>>>;
struct FixtureEngine {
    calls: Calls,
    fail: bool,
}
struct FixtureSession {
    calls: Calls,
    label: String,
}
fn unsupported<T>() -> Result<T> {
    Err(Error::Invalid("not implemented by port fixture".into()))
}
impl Engine for FixtureEngine {
    fn open_session(
        self: Arc<Self>,
        authority: crate::service::DataAuthority,
    ) -> Result<Box<dyn JobSession>> {
        let uid = authority.uid();
        let job_id = authority.job_id();
        let label = format!("{uid}:{job_id}");
        self.calls.lock().unwrap().push(format!("open:{label}"));
        if self.fail {
            return Err(std::io::Error::new(
                std::io::ErrorKind::ConnectionRefused,
                "fixture engine unavailable",
            )
            .into());
        }
        Ok(Box::new(FixtureSession {
            calls: self.calls.clone(),
            label,
        }))
    }
}
impl Drop for FixtureSession {
    fn drop(&mut self) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("drop:{}", self.label));
    }
}
impl CatalogLookup for FixtureSession {
    fn contains_file(&self, _: &str, _: &str) -> Result<bool> {
        unsupported()
    }
}
impl JobSession for FixtureSession {
    fn catalog_backend(&self) -> &'static str {
        "fixture-only"
    }
    fn execute_command(
        &mut self,
        command: &str,
        raw: &str,
        library: &str,
    ) -> Result<CommandOutput> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("cmd:{}:{command}:{raw}:{library}", self.label));
        if raw == "fail" {
            return Err(Error::Invalid("provider failure".into()));
        }
        Ok(format!("{}:{raw}", self.label).into())
    }
    fn manages_authority(&self, raw: &str) -> bool {
        self.calls
            .lock()
            .unwrap()
            .push(format!("route:{}:{raw}", self.label));
        raw == "provider-owned-file"
    }
    fn embedded_exchange(&mut self, _: wire::Request, _: &str) -> wire::Envelope {
        panic!("port fixture must not execute native SQL")
    }
    fn catalog_rows(&self, _: &str, _: &str) -> Result<Vec<CatalogRow>> {
        unsupported()
    }
    fn change_catalog(&mut self, _: &str, _: &str, _: i64, _: &str, _: &str) -> Result<()> {
        unsupported()
    }
    fn copy_file(&mut self, _: &str, _: &str, _: i64, _: CopyTarget<'_>) -> Result<()> {
        unsupported()
    }
    fn check_integrity(&mut self, _: &str, _: &str, _: Option<&str>) -> Result<CommandOutput> {
        unsupported()
    }
    fn enter_call(&mut self) {
        panic!("port fixture must not execute CALL")
    }
    fn leave_call(&mut self) {
        panic!("port fixture must not execute CALL")
    }
}
// Standalone port fixtures mint no Original; real SQL acceptance uses actual Session.
fn open_session(
    engine: Option<Arc<dyn Engine>>,
    uid: u32,
    job_id: &str,
) -> Result<Option<Box<dyn JobSession>>> {
    super::open_session(
        engine,
        crate::service::DataAuthority::standalone(uid, job_id)?,
    )
}
fn engine(calls: &Calls, fail: bool) -> Arc<dyn Engine> {
    Arc::new(FixtureEngine {
        calls: calls.clone(),
        fail,
    })
}
#[test]
fn absent_engine_is_not_replaced_by_a_default() {
    assert!(open_session(None, 17, "job-a").unwrap().is_none());
}
#[test]
fn configured_engine_failure_propagates_once_without_session_or_fallback() {
    let calls = Calls::default();
    let error = match open_session(Some(engine(&calls, true)), 42, "job-b") {
        Err(e) => e,
        Ok(_) => panic!("failed engine must not return session"),
    };
    assert!(matches!(error,Error::Io(ref e) if e.kind()==std::io::ErrorKind::ConnectionRefused));
    assert_eq!(*calls.lock().unwrap(), ["open:42:job-b"]);
}
#[test]
fn distinct_jobs_keep_their_own_session_and_drop_underlying_resource_once() {
    let calls = Calls::default();
    let e = engine(&calls, false);
    let mut a = open_session(Some(e.clone()), 10, "job-a").unwrap().unwrap();
    let mut b = open_session(Some(e), 11, "job-b").unwrap().unwrap();
    assert_eq!(
        a.execute_command("STRSQL", "opaque SQL 'quoted'", "QTEMP")
            .unwrap()
            .message,
        "10:job-a:opaque SQL 'quoted'"
    );
    assert_eq!(
        b.execute_command("L400RCD", "opaque record request", "QGPL")
            .unwrap()
            .message,
        "11:job-b:opaque record request"
    );
    drop(a);
    drop(b);
    assert_eq!(
        *calls.lock().unwrap(),
        [
            "open:10:job-a",
            "open:11:job-b",
            "cmd:10:job-a:STRSQL:opaque SQL 'quoted':QTEMP",
            "cmd:11:job-b:L400RCD:opaque record request:QGPL",
            "drop:10:job-a",
            "drop:11:job-b",
        ]
    );
}
#[test]
fn selected_provider_failure_is_not_replayed_or_sent_to_another_handler() {
    let calls = Calls::default();
    let mut session = open_session(Some(engine(&calls, false)), 9, "one")
        .unwrap()
        .unwrap();
    assert!(routes_command(session.as_ref(), "STRSQL", "fail"));
    let error = session
        .execute_command("STRSQL", "fail", "QGPL")
        .err()
        .unwrap();
    assert_eq!(error.detail(), "provider failure");
    assert_eq!(
        *calls.lock().unwrap(),
        ["open:9:one", "cmd:9:one:STRSQL:fail:QGPL"]
    );
}
#[test]
fn record_and_transaction_routes_do_not_infer_file_authority_or_claim_other_commands() {
    let calls = Calls::default();
    let session = open_session(Some(engine(&calls, false)), 9, "one")
        .unwrap()
        .unwrap();
    for command in [
        "L400RCD",
        "STRSQL",
        "STRCMTCTL",
        "COMMIT",
        "ROLLBACK",
        "OVRDBF",
    ] {
        assert!(routes_command(
            session.as_ref(),
            command,
            "not reparsed here"
        ));
    }
    for command in [
        "CALL",
        "RUNSQL",
        "CRTSRCPF",
        "CRTDTAARA",
        "CRTDTAQ",
        "UNKNOWN",
        "strsql",
    ] {
        assert!(!routes_command(
            session.as_ref(),
            command,
            "not reparsed here"
        ));
    }
    assert_eq!(*calls.lock().unwrap(), ["open:9:one"]);
}
#[test]
fn authority_commands_retain_explicit_provider_ownership_selection() {
    let calls = Calls::default();
    let session = open_session(Some(engine(&calls, false)), 9, "one")
        .unwrap()
        .unwrap();
    for command in ["GRTOBJAUT", "RVKOBJAUT", "DSPOBJAUT", "CHKOBJAUT"] {
        assert!(routes_command(
            session.as_ref(),
            command,
            "provider-owned-file"
        ));
        assert!(!routes_command(session.as_ref(), command, "other-object"));
    }
    let events = calls.lock().unwrap();
    assert_eq!(events.len(), 9);
    assert_eq!(
        events
            .iter()
            .filter(|s| s.ends_with(":provider-owned-file"))
            .count(),
        4
    );
    assert_eq!(
        events
            .iter()
            .filter(|s| s.ends_with(":other-object"))
            .count(),
        4
    );
}
