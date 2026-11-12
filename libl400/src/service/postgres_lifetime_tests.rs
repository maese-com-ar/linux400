//! Opt-in real SQL in the owned no-network container, never a configurable user DB.
use super::*;
use ::postgres::{Client, NoTls};
use std::os::unix::fs::OpenOptionsExt;

struct Fixture {
    outer: tempfile::TempDir,
    root: PathBuf,
    name: String,
    oid: i64,
    control: Client,
    observer: Option<Client>,
    service: Option<Service>,
    session: Option<Session>,
    job: Option<Box<dyn crate::data::JobSession>>,
}
impl Fixture {
    fn new() -> Self {
        assert_eq!(
            std::env::var("L400_PRIVATE_PG_FIXTURE").as_deref(),
            Ok("original-20261112")
        );
        let source =
            fs::read_to_string("/fixture/admin.conf").expect("private container config required");
        let mut config: ::postgres::Config = source.parse().unwrap();
        assert_eq!(config.get_user(), Some("l4_fixture_admin"));
        assert_eq!(config.get_dbname(), Some("postgres"));
        assert!(
            matches!(config.get_hosts(), [::postgres::config::Host::Unix(p)] if p == Path::new("/fixture/socket"))
        );
        config.connect_timeout(Duration::from_secs(5));
        config.options("-c statement_timeout=5000 -c lock_timeout=2000");
        let mut control = config.connect(NoTls).unwrap();
        assert_eq!(
            control
                .query_one("SHOW listen_addresses", &[])
                .unwrap()
                .get::<_, String>(0),
            ""
        );
        let mut random = [0u8; 12];
        File::open("/dev/urandom")
            .unwrap()
            .read_exact(&mut random)
            .unwrap();
        let name = format!(
            "l4_original_{}",
            random
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        control
            .batch_execute(&format!("CREATE DATABASE \"{name}\""))
            .unwrap();
        let oid: i64 = control
            .query_one(
                "SELECT oid::bigint FROM pg_database WHERE datname=$1",
                &[&name],
            )
            .unwrap()
            .get(0);
        config.dbname(&name);
        let mut observer = config.connect(NoTls).unwrap();
        observer.batch_execute("CREATE TABLE public.fixture_markers(value text); GRANT SELECT,INSERT ON public.fixture_markers TO PUBLIC").unwrap();
        let outer = tempfile::tempdir().unwrap();
        let root = outer.path().join("root");
        private_directory(&root).unwrap();
        let path = outer.path().join("database.conf");
        let mut out = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)
            .unwrap();
        use std::io::Write;
        out.write_all(
            source
                .replace("dbname=postgres", &format!("dbname={name}"))
                .as_bytes(),
        )
        .unwrap();
        drop(out);
        let service = Service::bind(&root, &outer.path().join("service.sock"))
            .unwrap()
            .with_database(&path)
            .unwrap();
        let (channel, _peer) = UnixStream::pair().unwrap();
        let mut session = Session::create_with_lifetime(
            &root,
            peer_credentials(&channel).unwrap(),
            service.database.clone(),
            service.lifetime_owner.lease().unwrap(),
        )
        .unwrap();
        let job = session.database.take().unwrap();
        Self {
            outer,
            root,
            name,
            oid,
            control,
            observer: Some(observer),
            service: Some(service),
            session: Some(session),
            job: Some(job),
        }
    }
    fn sql(&mut self, sql: &str) -> crate::data::Result<CommandOutput> {
        self.job
            .as_mut()
            .unwrap()
            .execute_command("STRSQL", sql, "QGPL")
    }
    fn lease(&self) -> lifetime::Lease {
        self.session.as_ref().unwrap().lifetime.clone()
    }
    fn stop_owner(&mut self) {
        self.session.take();
        self.service.take();
    }
    fn marker_count(&mut self) -> i64 {
        self.observer
            .as_mut()
            .unwrap()
            .query_one("SELECT count(*) FROM public.fixture_markers", &[])
            .unwrap()
            .get(0)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.job.take();
        self.session.take();
        self.service.take();
        crate::storage::close_sled_under(&self.root).unwrap();
        // Cleanup is confined to this new unique fixture database/role prefix.
        // This forced fixture disposal is NEVER evidence of product close success.
        self.observer.take();
        self.control
            .batch_execute(&format!("DROP DATABASE \"{}\" WITH (FORCE)", self.name))
            .unwrap();
        let prefix = format!("l400_{}_", self.oid);
        let roles = self
            .control
            .query(
                "SELECT rolname FROM pg_roles WHERE starts_with(rolname,$1)",
                &[&prefix],
            )
            .unwrap();
        for row in roles {
            let role: String = row.get(0);
            assert!(role.starts_with(&prefix));
            self.control
                .batch_execute(&format!("DROP ROLE \"{role}\""))
                .unwrap();
        }
    }
}

#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn actual_job_executes_with_live_original() {
    let mut f = Fixture::new();
    f.sql("INSERT INTO public.fixture_markers VALUES ('committed')")
        .unwrap();
    assert_eq!(f.marker_count(), 1);
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn escaped_job_rejects_sql_after_original_owner_closes() {
    let mut f = Fixture::new();
    f.stop_owner();
    assert!(
        f.sql("INSERT INTO public.fixture_markers VALUES ('late')")
            .is_err()
    );
    assert_eq!(f.marker_count(), 0);
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn actual_database_arc_retains_original_after_all_other_owners_drop() {
    let mut f = Fixture::new();
    let retained = f.service.as_ref().unwrap().database.clone().unwrap();
    f.job.take();
    f.stop_owner();
    let held = lock_catalog_root(&f.root).is_err();
    drop(retained);
    assert!(held);
    assert!(lock_catalog_root(&f.root).is_ok());
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn actual_job_retains_original_until_its_connection_and_database_are_destroyed() {
    let mut f = Fixture::new();
    f.stop_owner();
    let held = lock_catalog_root(&f.root).is_err();
    f.job.take();
    assert!(held);
    assert!(lock_catalog_root(&f.root).is_ok());
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn foreign_scope_cannot_use_real_job() {
    let mut f = Fixture::new();
    let outer = tempfile::tempdir().unwrap();
    let root = outer.path().join("foreign");
    private_directory(&root).unwrap();
    let foreign = Service::bind(&root, &outer.path().join("s")).unwrap();
    let lease = foreign.lifetime_owner.lease().unwrap();
    assert!(
        crate::storage::with_runtime_lifetime(&lease, || f
            .sql("INSERT INTO public.fixture_markers VALUES ('foreign')"))
        .unwrap()
        .is_err()
    );
    assert_eq!(f.marker_count(), 0);
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn cancelled_scope_cannot_use_actual_admin_catalog() {
    let f = Fixture::new();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(f.job.as_ref().unwrap().catalog_rows("QGPL", "").is_err());
    });
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn cancellation_of_job_query_also_closes_administration_admission() {
    let mut f = Fixture::new();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(f.sql("SELECT 1").is_err())
    });
    assert!(f.job.as_ref().unwrap().catalog_rows("QGPL", "").is_err());
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn lock_substitution_rejects_actual_existing_job() {
    let mut f = Fixture::new();
    let lock = f.root.join(".runtime.lock");
    fs::rename(&lock, f.root.join("original.lock")).unwrap();
    fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(lock)
        .unwrap();
    assert!(
        f.sql("INSERT INTO public.fixture_markers VALUES ('changed')")
            .is_err()
    );
    assert_eq!(f.marker_count(), 0);
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn active_transaction_drop_observation_is_not_an_explicit_close_receipt() {
    let mut f = Fixture::new();
    f.sql("INSERT INTO public.fixture_markers VALUES ('committed')")
        .unwrap();
    f.sql("BEGIN; INSERT INTO public.fixture_markers VALUES ('uncommitted')")
        .unwrap();
    assert_eq!(f.marker_count(), 1);
    f.job.take();
    // PostgreSQL itself aborts uncommitted work on disconnect; no client repair.
    assert_eq!(f.marker_count(), 1);
}
